# 工作流：Mac 为主 + Windows Vivado 2019.2 最小化

目标：日常 80% 的写代码、检查、仿真在 Mac 上完成；只在需要生成 `.bit`、使用 Xilinx IP 或 ILA 时才去 Windows 上的 Vivado 2019.2。

## 1. 每个实验的推荐目录

```
labs/<实验名>/
├── rtl/            # 可综合 Verilog（Verilog-2001），如 top.v 及各子模块
├── tb/             # 仿真 testbench，如 tb_top.v（可使用 SystemVerilog）
├── xdc/            # 管脚/时序约束，如 nexys4ddr.xdc（只保留用到的行，并取消注释）
├── scripts/        # build.tcl 等脚本（从 ../../templates/ 复制）
├── build/          # 生成物：.vvp、.vcd、.bit、报告（可随时删除）
├── Makefile        # 从 ../../templates/Makefile 复制
└── README.md       # 实验目标、端口说明、验证结果（可选）
```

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
5. **Windows 上生成 `.bit`**（Vivado 2019.2）：
   - 把实验目录拷到 Windows（U 盘、网盘或 Git）。
   - 在实验目录打开命令行，执行：
     ```bat
     vivado -mode batch -source scripts/build.tcl
     ```
   - 查看 `build/timing_summary.rpt` 是否有时序违例，`build/utilization.rpt` 查看资源占用。
   - 需要 IP 核向导或 ILA 时再打开 Vivado 图形界面。
6. **烧录验证**：
   - 开发板接在 Mac 上：把 `build/top.bit` 拷回 Mac，执行 `make flash`（等价于 `openFPGALoader -b nexys_a7_100 build/top.bit`）。
   - 开发板接在 Windows 上：也可以直接用 Vivado Hardware Manager 烧录。
7. **发现问题**：回到第 2 步在 Mac 上修改、重新仿真。

## 3. Vivado 2019.2 兼容性注意点

- `rtl/` 使用 **Verilog-2001** 写法，避免 SystemVerilog 语法（`logic`、`always_ff`、`always_comb`、`interface`、`package` 等），除非已确认可用。
- 文件如果保存为 `.sv`，Vivado 会按 SystemVerilog 解析；普通 Verilog 文件用 `.v`。
- 组合逻辑：`always @(*)` + 阻塞赋值 `=`，所有分支（包括 `default`）都要赋值，避免生成锁存器。
- 时序逻辑：`always @(posedge clk)` + 非阻塞赋值 `<=`；同一个信号不要在多个 always 块中赋值。
- 复位方式（同步/异步、高/低有效）要与实验要求一致，testbench 中也保持一致。
- 分频、计数器位宽要写清楚，避免位宽截断警告。
- 约束文件中的端口名必须与顶层模块端口名完全一致（区分大小写）。
- 路径中尽量不要包含中文或空格；如果 Vivado 批处理因中文路径出错，可把实验目录复制到纯英文路径（如 `C:\fpga\lab1`）再运行。
- Mac 上 iverilog 仿真通过 ≠ 可综合或时序满足，最终仍以 Vivado 的综合结果和时序报告为准。

## 4. 烧录名称提醒

本机 openFPGALoader 1.2.0 中，Nexys 4 DDR 的开发板名是 `nexys_a7_100`（没有 `nexys4DDR`）。详见 [toolchain.md](toolchain.md)。
