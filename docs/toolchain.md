# 工具命令手册（macOS 本机）

本页列出的仿真和烧录工具通过 Homebrew 安装在 `/opt/homebrew/bin/`。Mac 原生综合、布局布线与位流生成见 [工作流](workflow.md)。

| 工具 | 版本 | 路径 |
| --- | --- | --- |
| iverilog / vvp | 13.0 | `/opt/homebrew/bin/iverilog`、`/opt/homebrew/bin/vvp` |
| verilator | 5.054 | `/opt/homebrew/bin/verilator` |
| surfer | 0.7.0 | `/opt/homebrew/bin/surfer` |
| openFPGALoader | 1.2.0 | `/opt/homebrew/bin/openFPGALoader` |

以下命令在实验目录下执行。新实验参考 [board_test 的 Makefile](../labs/board_test/Makefile)，其中 `make bit` 只构建，`make flash` 会在需要时构建并写入 SRAM。

## 1. verilator — 静态检查

```bash
mkdir -p build
verilator --lint-only -Wall --top-module top rtl/*.v
```

- `--lint-only`：只做语法/可综合性检查，不生成代码。
- `-Wall`：打开全部警告（位宽不匹配、未使用信号、意外锁存器等）。
- `--top-module top`：指定顶层模块名。
- 只检查 `rtl/`，不要把 `tb/` 加进去（testbench 里的延时、initial 等会被当作不可综合）。
- 常用：`-Wno-fatal` 让警告不导致非零退出；`-Wno-<NAME>` 屏蔽某一类警告（需说明原因）。

## 2. iverilog / vvp — 编译与运行仿真

```bash
iverilog -g2012 -Wall -o build/tb_top.vvp -s tb_top -I rtl rtl/*.v tb/*.v
vvp build/tb_top.vvp
```

- `-g2012`：启用 SystemVerilog-2012（testbench 可用）。
- `-o`：输出文件；`-s tb_top`：指定仿真顶层（testbench 模块）。
- `-I rtl`：`\`include` 搜索路径。
- `-D NAME=VALUE`：定义宏。

### 在 testbench 中导出波形（VCD）

```verilog
initial begin
    $dumpfile("build/tb_top.vcd");
    $dumpvars(0, tb_top);
end
```

自检 testbench 建议在结束时打印结果，例如：

```verilog
if (errors == 0) $display("PASS");
else             $display("FAIL: %0d errors", errors);
$finish;
```

## 3. surfer — 查看波形

```bash
surfer build/tb_top.vcd
```

支持 `.vcd`、`.fst`、`.ghw`。也可以直接把波形文件拖到 Surfer 窗口。

## 4. openFPGALoader — 烧录 Nexys 4 DDR

> ⚠️ 本机 openFPGALoader 1.2.0 **不认识** `-b nexys4DDR`。Nexys 4 DDR 即 Nexys A7-100T，请使用 **`-b nexys_a7_100`**，或使用 `-c digilent`（按板载 FTDI 调试器选择）。
> 可用 `openFPGALoader --list-boards | grep -i nexys` 查看。

先确认开发板已通过 USB 连接并上电：

```bash
openFPGALoader -b nexys_a7_100 --detect
```

临时烧写到 FPGA 内部 SRAM（断电后丢失，做实验最常用）：

```bash
openFPGALoader -b nexys_a7_100 build/top.bit
```

固化到板载 QSPI Flash（断电不丢，上电自动加载）：

```bash
openFPGALoader -b nexys_a7_100 -f build/top.bit
```

- `-b, --board`：开发板名称。
- `-c, --cable`：调试器类型，Nexys 4 DDR 可用 `digilent`。
- `-f, --write-flash`：写入 Flash 而不是 SRAM。
- `--detect`：检测已连接的 FPGA。
- 固化到 Flash 后，需要板上启动模式设置为从 QSPI 启动，并重新上电或按 PROG 键加载。
