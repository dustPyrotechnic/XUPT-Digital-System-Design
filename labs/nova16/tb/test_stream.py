import sys
import unittest
from contextlib import nullcontext, redirect_stdout
from io import StringIO
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'scripts'))
from scope import Decoder, History, Receiver, check, vcd


def packet(seq=0xffff):
    data = bytearray([1, seq & 255, seq >> 8, 0xdc, 0x5a, 0x80, 0x51, 90, 0xfc, 5, 63])
    data.extend(bytes.fromhex('21436587a9cbed0f 0102040810204080 214365'))
    check = 0
    for byte in data:
        check ^= byte
    return b'NV16' + data + bytes([check])


class StreamTest(unittest.TestCase):
    def test_split_frame_and_signed_axes(self):
        p = packet()
        for i in range(len(p)):
            decoder = Decoder()
            self.assertEqual(list(decoder.feed(b'noiseNV' + p[:i])), [])
            sample, = decoder.feed(p[i:])
            self.assertEqual(sample['seq'], 65535)
            self.assertEqual((sample['mode'], sample['speed'], sample['ready'], sample['auto']), (4, 3, True, True))
            self.assertEqual(sample['xyz'], [-4, 5, 63])
            self.assertEqual(sample['sw'], 0x805a)
            self.assertEqual((sample['btn'], sample['pattern'], sample['rule']), (17, 2, 90))
            self.assertEqual(sample['led'], '0fedcba987654321')
            self.assertEqual(sample['seg'], '8040201008040201')
            self.assertEqual(sample['rgb'], '654321')

    def test_bad_frame_resync_and_sequence_rollover(self):
        decoder = Decoder()
        bad = bytearray(packet(3))
        bad[12] ^= 1
        samples = list(decoder.feed(packet() + packet(0) + bad + packet(2)))
        self.assertEqual([s['seq'] for s in samples], [65535, 0, 2])
        self.assertEqual(decoder.errors, 1)
        history = History(2)
        for sample in samples:
            history.add(sample)
        self.assertEqual(history.dropped, 1)
        data = vcd(history.frames)
        before, _, gap = data.partition('#10\n')
        missing, _, after = gap.partition('#20\n')
        self.assertIn('bx s\n', missing)
        self.assertIn('xa\n', missing)
        for valid in (before, after):
            self.assertIn('b11111100 x\n', valid)
            self.assertIn('b1000000001011010 s\n', valid)
            self.assertIn('1a\n', valid)

    def test_reset_does_not_invent_minutes_of_lost_data(self):
        for prev in (400, 50000):
            with self.subTest(prev=prev):
                history = History()
                for s in Decoder().feed(packet(prev - 2) + packet(prev) + packet(1) + packet(2)):
                    history.add(s)
                self.assertEqual(history.dropped, 0)
                self.assertEqual([(s['seq'], s['ms'], s['id']) for s in history.frames],
                                 [(1, 0, 3), (2, 10, 4)])

    def test_plausible_rollover_preserves_missing_samples(self):
        for prev, seq, elapsed in ((65535, 0, 0), (65535, 1, 0), (65534, 0, 0), (65336, 0, 2)):
            with self.subTest(prev=prev, seq=seq):
                history = History()
                with patch('scope.time.monotonic', side_effect=[0, elapsed]):
                    for s in Decoder().feed(packet(prev) + packet(seq)):
                        history.add(s)
                delta = 65536 + seq - prev
                self.assertEqual(history.dropped, delta - 1)
                self.assertEqual([s['ms'] for s in history.frames], [0, 10 * delta])

    def test_check_needs_120_samples_from_one_session(self):
        chunks = iter([range(400, 460), range(1, 61), range(61, 121)])

        def receive(fd, decoder):
            return decoder.feed(b''.join(map(packet, next(chunks))))

        output = StringIO()
        with patch('scope.serial_port', nullcontext), patch('scope.receive', receive), \
                patch.object(Path, 'write_text'), redirect_stdout(output):
            check()
        self.assertIn('120 frames, seq 1..120, 1190 ms', output.getvalue())

    def test_disconnect_removes_stale_frames_without_reusing_ids(self):
        board = Receiver()

        def receive(fd, decoder):
            if board.history.count:
                board.exit.set()
                raise OSError('disconnected')
            return decoder.feed(packet(9) + packet(11))

        with patch('scope.serial_port', nullcontext), patch('scope.receive', receive), \
                redirect_stdout(StringIO()):
            board.run()
        self.assertFalse(board.history.frames)
        self.assertEqual(board.history.dropped, 0)
        board.history.add(next(Decoder().feed(packet(12))))
        sample, = board.history.frames
        self.assertEqual((sample['ms'], sample['id']), (0, 3))


if __name__ == '__main__':
    unittest.main()
