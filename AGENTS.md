# AGENTS.md — 数字系统课程设计（XUPT）Agent 入口

> 本文件是所有编程 Agent（OMP / Claude Code / Codex CLI / Grok Build 等）进入本目录时的**唯一入口**。
> `CLAUDE.md` 是指向本文件的符号链接，修改规则只改本文件。

## 1. 项目与硬件

| 项目 | 内容 |
| --- | --- |
| 课程 | 西安邮电大学（XUPT）数字系统课程设计 |
| 开发板 | Digilent **Nexys 4 DDR**（后改名 Nexys A7-100T） |
| FPGA 型号 | Artix-7 `xc7a100tcsg324-1` |
| 板载调试 | Digilent / FTDI USB-JTAG（openFPGALoader 用 `-c digilent`） |
| 系统时钟 | 100 MHz（管脚以官方 Master XDC 或实验指导书为准） |
| 其他启动方式 | 板上 JP1 跳线可选择从 MicroSD / U 盘加载 |
| 课程指定软件 | **Xilinx Vivado 2019.2**（只能在 Windows 上运行，Mac 上没有 Vivado） |

## 2. 分工：Mac 做什么，Windows 做什么

- **Mac（本机）**：写 Verilog、静态检查、功能仿真、看波形；拿到 `.bit` 后用 openFPGALoader 烧录。
- **Windows（Vivado 2019.2）**：综合、布局布线、时序分析、生成 `.bit`；Xilinx 专有 IP 核（Clocking Wizard / PLL、Block RAM、FIFO 等）；ILA 在线调试。
- **不要假设 Mac 上装了 Vivado**，也不要在 Mac 上调用 `vivado` 命令。

## 3. 本机已安装工具（macOS，Apple Silicon）

| 工具 | 版本 | 路径 | 用途 |
| --- | --- | --- | --- |
| `iverilog` | 13.0 | `/opt/homebrew/bin/iverilog` | 编译 Verilog（仿真用） |
| `vvp` | 13.0 | `/opt/homebrew/bin/vvp` | 运行 iverilog 编译结果 |
| `verilator` | 5.054 | `/opt/homebrew/bin/verilator` | `--lint-only` 静态检查 |
| `surfer` | 0.7.0 | `/opt/homebrew/bin/surfer` | 查看 `.vcd` / `.fst` 波形 |
| `openFPGALoader` | 1.2.0 | `/opt/homebrew/bin/openFPGALoader` | 把 `.bit` 烧进 Nexys 4 DDR |

> ⚠️ 本机 openFPGALoader 1.2.0 的开发板列表里**没有** `nexys4DDR`，Nexys 4 DDR 对应的名字是 **`nexys_a7_100`**。

命令细节见 [docs/toolchain.md](docs/toolchain.md)。

## 4. 目录索引

```
数字系统课程设计/
├── AGENTS.md            ← 本文件（Agent 入口）
├── CLAUDE.md            ← 符号链接 → AGENTS.md
├── docs/
│   ├── toolchain.md     ← iverilog / vvp / verilator / surfer / openFPGALoader 命令手册
│   └── workflow.md      ← Mac 为主 + Windows Vivado 最小化的完整流程、实验目录规范、兼容性注意点
└── templates/
    ├── Makefile         ← Mac 仿真/检查/烧录模板（make lint / sim / wave / flash）
    └── build.tcl        ← Windows Vivado 2019.2 非工程模式批处理构建脚本
```

- 建立本体系时，本目录中**没有任何课程资料文件**。之后如果放入实验指导书、课件、官方 XDC 等资料，可新建 `docs/materials-index.md` 登记，并在本节补充索引。
- 课程目录以外的相关文件（仅供参考，**不要移动或修改**）：
  - `~/Downloads/Vivado.rar`（约 28 GB，Vivado 安装包）
  - `~/Downloads/XUPT/各种考试题目/XUPT-Exam-Collection/verilog/`（Verilog 期末/期中复习题图片与答案，不是本课程设计资料）

## 5. Agent 必须遵守的规则

1. **不改动用户已有的课程文件**：不重命名、不移动、不删除、不覆盖实验指导书、课件、报告等原始资料。新建实验工程放到独立子目录（如 `labs/<实验名>/`），除非用户另有要求。
2. **源码与仿真分离**：可综合代码放 `rtl/`，测试平台放 `tb/`，约束放 `xdc/`，脚本放 `scripts/`，所有生成物放 `build/`（不提交、可随时删除）。
3. **完成前必须验证**：至少依次运行
   - `verilator --lint-only -Wall ...`（rtl 部分零 error；warning 要逐条说明或修复）
   - `iverilog -g2012 ...` 编译
   - `vvp ...` 运行**自检** testbench（用断言/期望值比较自动判断 PASS/FAIL，而不是只靠肉眼看波形）
   并在回复中如实报告结果；没跑过就不要说“已通过”。
4. **Vivado 2019.2 兼容**：
   - `rtl/` 默认写 **Verilog-2001**（`always @(*)`、`always @(posedge clk)`），不要依赖 SystemVerilog 特性（`logic`、`always_ff`/`always_comb`、`interface`、`package`、结构体、`unique/priority case` 等），除非确认 Vivado 2019.2 支持且用户同意。
   - SystemVerilog 只用于 `tb/` 中的仿真代码（iverilog 用 `-g2012`）。
   - 避免 Vivado 不支持或行为不一致的仿真专用写法出现在 `rtl/`（`initial` 赋初值以外的用法、`#` 延时、`$display` 等）。
   - 组合逻辑用阻塞赋值 `=` 且所有分支赋值完整（避免意外锁存器）；时序逻辑用非阻塞赋值 `<=`。
   - 模块名与文件名一致；顶层端口名与 `xdc/` 中约束一致。
5. **不要假设 Vivado 在 Mac 上**：生成 `.bit`、IP 核、时序报告都属于 Windows 步骤。Agent 只能准备好 `rtl/`、`xdc/`、`scripts/build.tcl`，并说明需要在 Windows 上执行 `vivado -mode batch -source scripts/build.tcl`。
6. **烧录**：只在用户要求且开发板已连接时执行 openFPGALoader；默认烧 SRAM（断电丢失），写 Flash 需用户明确要求。
7. **回复语言**：使用简体中文。
