# 工作流：Mac 原生开发 Nexys 4 DDR

本机已验证 [流水灯与数码管工程](../labs/board_test/Makefile) 可从 Verilog 直接构建并烧录。配套的 openXC7 与 OSS CAD Suite 均为 `2026-12-20` 版（`darwin-arm64`），安装根目录 `OPENXC7` 默认为 `~/.local/opt/openxc7-2026-12-20`。

- `$(OPENXC7)/oss-cad-suite/bin/yosys`：综合。
- `$(OPENXC7)/bin/`：`nextpnr-xilinx` 布局布线并估算时序，`fasm2frames` 和 `xc7frames2bit` 生成位流。
- 工具启动脚本按自身目录定位依赖。使用 Makefile 中的完整路径，不要单独软链启动脚本。迁移安装目录后可用 `make bit OPENXC7=/实际安装目录` 指定新位置。

## 1. 每个实验的推荐目录

```
labs/<实验名>/
├── rtl/            # 可综合 Verilog（Verilog-2001），如 top.v 及各子模块
├── tb/             # 仿真 testbench，如 tb_top.v（可使用 SystemVerilog）
├── xdc/            # 管脚/时序约束，如 nexys4ddr.xdc（只保留用到的行，并取消注释）
├── scripts/        # 需要 Vivado 时从 templates/ 复制 build.tcl
├── build/          # 生成物：.vvp、.vcd、.bit、报告（可随时删除）
├── Makefile        # templates/Makefile 支持检查、仿真、波形、位流构建和烧录
└── README.md       # 实验目标、端口说明、验证结果（可选）
```

在 FPGA Console 中按 `⌘N`，输入工程名即可创建上述目录。新工程带 SW0 控制 LED0 的最小示例、测试平台、引脚约束和烧录脚本。先运行 `make lint sim`，再用 `make bit` 构建位流。

不要把 Vivado 自动生成的 `.cache/`、`.runs/`、`.sim/`、`.hw/` 目录当作源码保存或同步。

## 2. 步骤

1. **读题与规划**：查看实验指导书（如果本目录已有课程资料），确定顶层端口、时钟、复位方式。
2. **在 Mac 上写代码**：编写 `rtl/` 和 `tb/`，testbench 写成自检形式。
3. **Mac 检查与仿真**：
   ```bash
   make lint    # verilator --lint-only -Wall
   make sim     # iverilog -g2012 + vvp
   make wave    # surfer 打开波形
   ```
   逻辑、状态机和边界情况全部在 Mac 上调通后，再进入下一步。
4. **写约束**：在 `xdc/` 中按开发板手册或官方 Nexys 4 DDR Master XDC 填写用到的管脚，并添加 100 MHz 时钟约束。
5. **本机构建**：在实验目录执行 `make bit`。用 `file build/top.bit` 确认器件为 `xc7a100tcsg324-1`，核对 `build/nextpnr.log` 中的管脚约束。检查 `build/report.json` 的 `fmax`：每个目标时钟都要有正确的约束且 `achieved ≥ constraint`。例如 `board_test` 的 `fmax.CLK.constraint` 应为 100 MHz。
6. **用户要求上板时**：执行 `openFPGALoader -b nexys_a7_100 --detect`，确认识别到 `xc7a100`，再执行 `make flash` 写入 SRAM。若 JTAG 正被其他实验占用，先协调释放，不强行终止进程。
7. **验证运行**：检查 `openFPGALoader -b nexys_a7_100 --read-register STAT` 的启动状态和错误位，再通过板上现象或只读采样核对实际功能。JTAG 主机驱动的灯效不代表 FPGA 已独立运行。

## 3. Vivado 2019.2 例外与兼容性

按 [项目入口](../AGENTS.md) 的例外条件使用 Vivado 时，在 Windows 实验目录执行 `vivado -mode batch -source scripts/build.tcl`，查看 `build/timing_summary.rpt` 和 `build/utilization.rpt`。需要专有 IP 向导或 ILA 时再打开图形界面。

- `rtl/` 使用 **Verilog-2001** 写法，避免 SystemVerilog 语法（`logic`、`always_ff`、`always_comb`、`interface`、`package` 等），除非已确认可用。
- 文件如果保存为 `.sv`，Vivado 会按 SystemVerilog 解析；普通 Verilog 文件用 `.v`。
- 组合逻辑：`always @(*)` + 阻塞赋值 `=`，所有分支（包括 `default`）都要赋值，避免生成锁存器。
- 时序逻辑：`always @(posedge clk)` + 非阻塞赋值 `<=`；同一个信号不要在多个 always 块中赋值。
- 复位方式（同步/异步、高/低有效）要与实验要求一致，testbench 中也保持一致。
- 分频、计数器位宽要写清楚，避免位宽截断警告。
- 约束文件中的端口名必须与顶层模块端口名完全一致（区分大小写）。
- 路径中尽量不要包含中文或空格；如果 Vivado 批处理因中文路径出错，可把实验目录复制到纯英文路径（如 `C:\fpga\lab1`）再运行。

## 4. 烧录名称提醒

本机 openFPGALoader 1.2.0 中，Nexys 4 DDR 的开发板名是 `nexys_a7_100`（没有 `nexys4DDR`）。详见 [toolchain.md](toolchain.md)。
