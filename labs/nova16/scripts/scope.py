"""NOVA-16: passively decode the board's 115200 8N1 stream on FTDI channel B."""
import argparse
import collections
import contextlib
import fcntl
import functools
import glob
import http.server
import itertools
import json
import operator
import os
from pathlib import Path
import select
import struct
import termios
import threading
import time
import urllib.request
import webbrowser

ROOT = Path(__file__).resolve().parents[1]
ADDRESS = ('127.0.0.1', 8616)
URL = 'http://%s:%d/' % ADDRESS
HEADER = b'NV16'
FRAME_MS = 10
FRAME_BYTES = 35
READ_BYTES = 4096
# Allow a full UART read of queued samples, including a partial frame.
BUFFERED_FRAMES = (READ_BYTES + FRAME_BYTES - 1) // FRAME_BYTES


class Decoder:
    def __init__(self):
        self.buffer = bytearray()
        self.errors = 0

    def feed(self, chunk):
        self.buffer.extend(chunk)
        while True:
            pos = self.buffer.find(HEADER)
            if pos < 0:
                del self.buffer[:-3]  # header might straddle two USB packets
                return
            if pos:
                del self.buffer[:pos]
            if len(self.buffer) < FRAME_BYTES:
                return
            payload = self.buffer[4:34]
            if payload[0] != 1 or functools.reduce(operator.xor, payload) != self.buffer[34]:
                self.errors += 1
                del self.buffer[0]
                continue
            del self.buffer[:FRAME_BYTES]
            seq, status, sw, keys, rule, x, y, z = struct.unpack_from('<HBHBBbbb', payload, 1)
            mode, speed = status & 7, (status >> 3) & 7
            if mode > 4 or not 1 <= speed <= 5:
                self.errors += 1
                continue
            yield dict(seq=seq, mode=mode, speed=speed, auto=bool(status & 64),
                       ready=bool(status & 128), sw=sw, btn=keys & 31, pattern=keys >> 5,
                       rule=rule, xyz=[x, y, z], led=payload[11:19][::-1].hex(),
                       seg=payload[19:27][::-1].hex(), rgb=payload[27:30][::-1].hex())


class History:
    def __init__(self, size=3000):
        self.frames = collections.deque(maxlen=size)
        self.dropped = 0
        self.count = 0  # SSE cursor, monotonic across board sessions
        self.received = 0

    def clear(self):
        self.frames.clear()
        self.dropped = 0

    def add(self, frame):
        now = time.monotonic()
        t = 0
        if self.frames:
            prev = self.frames[-1]
            delta = (frame['seq'] - prev['seq']) & 0xffff
            if not delta:
                return
            # Only treat a backwards step as rollover if the board could
            # have generated that many samples since the previous read.
            if frame['seq'] < prev['seq'] and delta > BUFFERED_FRAMES + (now - self.received) * 1000 / FRAME_MS:
                self.clear()
            else:
                self.dropped += delta - 1
                t = prev['ms'] + FRAME_MS * delta
        self.received = now
        self.count += 1
        self.frames.append(dict(frame, ms=t, id=self.count))


def vcd(samples):
    fields = [('s', 'SW', 16), ('b', 'BTN', 5), ('m', 'mode', 3), ('p', 'speed', 3),
              ('a', 'autoplay', 1), ('r', 'imu_ready', 1), ('x', 'axis_x', 8),
              ('y', 'axis_y', 8), ('z', 'axis_z', 8), ('l', 'led_levels', 64),
              ('d', 'segments', 64), ('c', 'rgb_levels', 24)]
    lines = ['$timescale 1ms $end', '$scope module nova16 $end']
    for key, name, bits in fields:
        width = f' [{bits-1}:0]' if bits > 1 else ''
        lines.append(f'$var wire {bits} {key} {name}{width} $end')
    lines += ['$upscope $end', '$enddefinitions $end']
    last = None
    for f in samples:
        ms = f['ms'] - samples[0]['ms']
        if last and ms > previous_ms + FRAME_MS:
            lines.append(f'#{previous_ms + FRAME_MS}')
            for key, _, bits in fields:
                lines.append(f'x{key}' if bits == 1 else f'bx {key}')
            last = None  # restore even signals unchanged across the gap
        previous_ms = ms
        values = (f['sw'], f['btn'], f['mode'], f['speed'], int(f['auto']), int(f['ready']),
                  *f['xyz'], int(f['led'], 16), int(f['seg'], 16), int(f['rgb'], 16))
        lines.append(f'#{ms}')
        for index, (key, _, bits) in enumerate(fields):
            if last and values[index] == last[index]:
                continue
            value = values[index] & ((1 << bits) - 1)
            lines.append(f'{value}{key}' if bits == 1 else f'b{value:0{bits}b} {key}')
        last = values
    return '\n'.join(lines) + '\n'


@contextlib.contextmanager
def serial_port():
    # On the Digilent dual-channel bridge, 0 is JTAG. Never probe that port.
    device = os.getenv('NOVA_UART')
    if not device:
        devices = glob.glob('/dev/cu.usbserial-*1')
        if len(devices) != 1:
            raise OSError('请连接一块 Nexys 4 DDR，或用 NOVA_UART 指定串口 B')
        device = devices[0]
    fd = os.open(device, os.O_RDONLY | os.O_NONBLOCK | os.O_NOCTTY)
    try:
        fcntl.ioctl(fd, termios.TIOCEXCL)
        old = termios.tcgetattr(fd)
        attr = termios.tcgetattr(fd)
        attr[:6] = [0, 0, termios.CS8 | termios.CREAD | termios.CLOCAL, 0,
                    termios.B115200, termios.B115200]
        attr[6][termios.VMIN] = 0
        attr[6][termios.VTIME] = 0
        termios.tcsetattr(fd, termios.TCSAFLUSH, attr)
        try:
            yield fd
        finally:
            with contextlib.suppress(termios.error):
                termios.tcsetattr(fd, termios.TCSANOW, old)
    finally:
        os.close(fd)


def receive(fd, decoder):
    if not select.select([fd], [], [], 1)[0]:
        raise TimeoutError('未收到遥测，请确认已加载 NOVA-16')
    chunk = os.read(fd, READ_BYTES)
    if not chunk:
        raise OSError('串口连接中断')
    return decoder.feed(chunk)


def check():
    decoder = Decoder()
    history = History()
    frames = history.frames
    with serial_port() as fd:
        start = time.monotonic()
        while len(frames) < 120 and time.monotonic() - start < 4:
            for frame in receive(fd, decoder):
                history.add(frame)
    if len(frames) < 120 or decoder.errors or history.dropped:
        raise SystemExit(f'FAIL: frames={len(frames)} invalid={decoder.errors} lost={history.dropped}')
    last = frames[-1]
    if not last['ready'] or not any(any(s['xyz']) for s in frames):
        raise SystemExit('FAIL: ADXL362 未通过身份与三轴测量检查')
    (ROOT / 'build' / 'live.vcd').write_text(vcd(frames), encoding='ascii')
    print(f"PASS: {len(frames)} frames, seq {frames[0]['seq']}..{last['seq']}, "
          f"{last['ms']} ms; lost=0 invalid=0; ADXL362 XYZ={last['xyz']} "
          f"scene={last['mode']+1} SW={last['sw']:04X} BTN={last['btn']:02X}; "
          f"LED={last['led']} SEG={last['seg']} RGB={last['rgb']}")


class Receiver:
    def __init__(self):
        self.history = History()
        self.changed = threading.Condition()
        self.exit = threading.Event()
        self.error = '等待 FPGA 数据'
        self.errors = 0

    def run(self):
        while not self.exit.is_set():
            try:
                with serial_port() as fd:
                    decoder = Decoder()
                    seen = time.monotonic()
                    while not self.exit.is_set():
                        frames = list(receive(fd, decoder))
                        if not frames:
                            if time.monotonic() - seen > 1:
                                raise OSError('无法同步 NV16 帧，请检查当前位流')
                            continue
                        seen = time.monotonic()
                        with self.changed:
                            if self.error:
                                print('NOVA-16 UART online · 115200 8N1', flush=True)
                            self.error = ''
                            self.errors = decoder.errors
                            for f in frames:
                                self.history.add(f)
                            self.changed.notify_all()
            except (OSError, termios.error) as e:
                with self.changed:
                    self.history.clear()
                    self.error = str(e)
                    self.changed.notify_all()
                self.exit.wait(1)


class Scope(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def reply(self, content_type, body, status=200):
        self.send_response(status)
        self.send_header('Cache-Control', 'no-store')
        self.send_header('Content-Type', content_type)
        self.send_header('Content-Length', str(len(body)))
        self.send_header('X-Content-Type-Options', 'nosniff')
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        if self.headers.get('Host') != f'{ADDRESS[0]}:{ADDRESS[1]}':
            return self.send_error(403)
        if self.path == '/id':
            return self.reply('text/plain', HEADER)
        assets = {'/': ('index.html', 'text/html; charset=utf-8'), '/scope.css': ('scope.css', 'text/css'),
                  '/scope.js': ('scope.js', 'text/javascript')}
        if self.path in assets:
            name, mime = assets[self.path]
            return self.reply(mime, (ROOT / 'scope' / name).read_bytes())
        board = self.server.board
        if self.path == '/nova16.vcd':
            with board.changed:
                frames = list(board.history.frames)
            if not frames:
                return self.send_error(409, 'No data')
            return self.reply('application/octet-stream', vcd(frames).encode('ascii'))
        if self.path != '/stream':
            return self.send_error(404)
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Cache-Control', 'no-store')
        self.end_headers()
        last = 0
        try:
            while not board.exit.is_set():
                with board.changed:
                    history = board.history
                    board.changed.wait_for(lambda: history.count >= last + 4 or board.exit.is_set(), 1)
                    start = max(0, len(history.frames) - min(history.count - last, 1500))
                    batch = list(itertools.islice(history.frames, start, None))
                    payload = dict(frames=batch, lost=history.dropped, invalid=board.errors, error=board.error)
                    last = history.count
                self.wfile.write(b'data:' + json.dumps(payload, separators=(',', ':')).encode() + b'\n\n')
        except (BrokenPipeError, ConnectionResetError):
            return


def serve(launch):
    try:
        server = http.server.ThreadingHTTPServer(ADDRESS, Scope)
    except OSError:
        if launch and urllib.request.urlopen(URL + 'id', timeout=1).read(5) == HEADER:
            webbrowser.open(URL)
            return
        raise
    with server:
        server.board = Receiver()
        reader = threading.Thread(target=server.board.run, daemon=True)
        reader.start()
        print(f'{URL}   Ctrl+C 关闭仪表，不影响 FPGA', flush=True)
        if launch:
            webbrowser.open(URL)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass
        finally:
            server.board.exit.set()
            reader.join(2)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true')
    parser.add_argument('--open', action='store_true')
    options = parser.parse_args()
    try:
        check() if options.check else serve(options.open)
    except (OSError, termios.error) as failure:
        raise SystemExit(str(failure))
