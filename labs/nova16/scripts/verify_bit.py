import json
import re
import subprocess
from pathlib import Path

build = Path('build')
bit = subprocess.check_output(['file', str(build / 'top.bit')], text=True).strip()
print(bit)
if 'for xc7a100tcsg324-1 ' not in bit:
    raise SystemExit('目标器件不符')

report = json.loads((build / 'report.json').read_text())
clocks = report['fmax']
# The single BUFG output can be named after any flattened clk alias.
if len(clocks) != 1:
    raise SystemExit(f'预期唯一的板载时钟：{clocks}')
net, clock = next(iter(clocks.items()))
if clock['constraint'] != 100:
    raise SystemExit(f'{net} 的频率约束不是 100 MHz')
if not clock['achieved'] >= clock['constraint']:
    raise SystemExit(f'未收敛到 100 MHz：{clock}')

xdc = Path('xdc/nexys4ddr.xdc').read_text()
rows = re.findall(r'PACKAGE_PIN\s+(\w+)\s+IOSTANDARD\s+(\w+)\s+\} \[get_ports \{ (\S+) \}\]', xdc)
ports = {name for pin, standard, name in rows}
pads = {pin for pin, standard, name in rows}
log = (build / 'nextpnr.log').read_text()
if 'Derived frequency constraint of 100.0 MHz for net ' not in log or "IO port 'CLK' driven by IBUF" not in log:
    raise SystemExit(f'未找到 {net} 的时钟约束传播记录')
placed = dict(re.findall(r"Constraining '([^']+)' to pad '([^']+)'", log))
if len(rows) != 65 or len(pads) != 65 or len(ports) != 65 or set(placed) != ports or len(set(placed.values())) != 65:
    raise SystemExit(f'端口与 PAD 并非一一对应：XDC={len(rows)}，差异={ports ^ set(placed)}')
for pin, standard, name in rows:
    if standard != ('LVCMOS18' if name in ('SW[8]', 'SW[9]') else 'LVCMOS33'):
        raise SystemExit(f'{name} 电压标准错误：{pin} {standard}')
print('PASS: 65/65 distinct pads, CLK %.2f MHz >= 100 MHz (nextpnr)' % clock['achieved'])
