# FPGA Console (`fpga-console`)

面向 XUPT 数字系统课程设计（Nexys 4 DDR + Mac 原生 openXC7 / iverilog / verilator / surfer / openFPGALoader）的轻量化纯 Rust 桌面控制台。

## 特性

- **自动发现实验工程**：自动向上定位包含 `labs/` 的工作区目录，动态解析各实验 `Makefile` 中的核心流水线与自定义目标（如 `verify`、`restore`、`probe`、`scope`）。
- **新建工程**：点击左侧「+ 新建工程」或按 `⌘N`，输入名称后按回车，在当前工作区的 `labs/` 下创建并选中独立工程。支持中文、字母、数字、下划线和短横线，不覆盖已有目录。默认示例用 SW0 控制 LED0，可以直接运行 `Lint`、`Sim` 和 `Bit`，从 `rtl/top.v` 开始修改。
- **临时烧录（SRAM）**：`⌘5` 只执行 `make flash`，断电丢失，不覆盖启动程序。
- **固化安装（QSPI Flash）**：连接 Nexys 4 DDR，将 JP1 设为 QSPI，刷新板卡检测后选择实验并确认覆盖。课程实验和新建工程的 `make flash-qspi` 会先将原始 Flash 备份至工作区根目录 `build/qspi-backups/`，再写入、校验并检查启动状态。请勿断电、拔线或按 PROG；完成后重新上电验证实验功能。
- **硬件与构建仪表盘**：实时解析 `build/report.json`（时序余量 `fmax`、关键路径与资源占用）和 `build/status.log`（`Done` / `EOS` / `CRC` / `ID`），支持一键检测 Nexys 4 DDR 连接状态。
- **内置工程代码查看器**：按 `RTL 源码`、`仿真测试`、`引脚约束`、`脚本与工具`、`工程文件` 自动分组浏览源码，支持专业 **Verilog / SystemVerilog / XDC / Makefile 语法高亮**（跨行块注释、综合属性、`20'd1000000`/`8'b10xx_zz00`/`1ns` 字面量、`.port(sig)` 端口绑定与中文注释）、行号槽、文件内搜索（`⌘F`）、字号缩放、复制/外部打开，以及点击构建日志报错行直接跳转源码。
- **高流畅实时终端日志**：虚拟滚动支持万行构建日志，支持级别分段筛选、关键字搜索、自动吸底、一键复制与语义着色。
- **物理动效与零空闲功耗**：基于临界阻尼弹簧与指数缓动的微交互与平滑过渡，静止时 0% CPU 重绘，内置“动效：完整/精简”切换开关。

## 构建与运行

```bash
cd tools/fpga-console
cargo run --release
```

指定其他工作区目录：

```bash
./target/release/fpga-console --workspace /path/to/course-repo
```

## 常用快捷键

- `⌘1` ～ `⌘5`：依次触发当前实验的 `lint` / `sim` / `wave` / `bit` / `flash`
- `⌘E`：切换「控制台」与「工程代码」视图
- `⌘F`：在工程代码视图中聚焦文件内查找（`Enter` / `Shift+Enter` 跳转上下匹配）
- `⌘R`：刷新实验列表与开发板状态
- `Esc`：关闭确认弹窗，或中止普通任务；固化开始后不可中止

## 运行测试

```bash
cargo test
cargo clippy --all-targets
```
