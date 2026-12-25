# Nexys 4 DDR 轻量化 Rust 桌面控制台设计方案（`tools/fpga-console`）

> 日期：2026-12-22  
> 状态：已确认进入实现

## 1. 目标与边界

为 XUPT 数字系统课程设计（Mac 原生 openXC7 + iverilog + verilator + surfer + openFPGALoader 工作流）构建一个**纯 Rust、零前端/Node 依赖、单二进制**的轻量化桌面控制台。

- **定位**：轻量级构建、仿真、烧录与状态观测控制台。
- **核心原则**：以各实验目录的 `Makefile` 为唯一构建真相来源，不重写或覆盖现有实验定制参数（如 `adder` 的多 testbench 循环、`nova16` 的 `--seed 16 --tmg-ripup` / `verify_bit.py` / `scope`）。
- **明确不做**：不内置代码编辑器、波形渲染器或原理图查看器（波形直接调用 `surfer`）。

## 2. 技术选型

- **GUI 框架**：`eframe` / `egui`（纯 Rust 即时模式 GUI，高帧率适合仪表盘与万行实时日志）
- **子进程控制**：`std::process::Command` + Unix 独立进程组（`process_group(0)` + `killpg` 干净终止 `make` 及其所有子进程）
- **文件选择**：`rfd`（原生 macOS 目录选择弹窗，用于切换工作区）
- **序列化解析**：`serde` + `serde_json`（解析 `build/report.json`）

## 3. UI 视觉与动效设计

### 3.1 视觉系统（`src/theme.rs`）
- **深色工程仪器主题**：4 级深空灰阶表面（侧栏 `#0F1218` → 主画布 `#141820` → 卡片 `#1A1F2B` → 日志终端槽 `#0C0F14`），配合 1px 低对比度微光描边与 `4px/8px` 间距网格。
- **双字体排版**：自动加载 macOS 系统 `SF-Pro-Text` + `Hiragino Sans GB`（回退 `Arial Unicode`）用于中文与界面排版；`SFNSMono` / `Menlo` 用于等宽数值、目标名与日志。
- **克制语义色**：运行中（天蓝 `#38BDF8`）、通过/在线（翠绿 `#34D399`）、警告（琥珀 `#FBBF24`）、失败/违例（珊瑚红 `#F87171`）。

### 3.2 空间布局（`src/app.rs`）
- **左侧栏（220px）**：工作区切换、`labs/` 实验列表（带状态点与 `.bit` 就绪标志、弹簧滑动选中胶囊）、底部固定 Nexys 4 DDR 在线状态卡与刷新按钮。
- **右上控制与仪表盘**：
  - 核心流水线按钮组（`Lint` / `Sim` / `Wave` / `Bit` / `Flash` / `Clean`）+ 运行中中止按钮 + 自动识别的自定义 `Makefile` 目标胶囊。
  - 三张状态卡片：时序余量（`fmax`）、资源占用（`LUT`/`FF`/`CARRY4`/`BRAM`/`DSP`/`IO`）、上板状态（`STAT` 的 `Done`/`EOS`/`CRC`/`ID`）。
- **右下实时日志槽**：虚拟滚动（`ScrollArea::show_rows`）、级别分段筛选（全部 / 警告 / 错误）、关键字过滤、自动吸底锁、一键复制与清屏。

### 3.3 自建动效引擎（`src/motion.rs` + `src/widgets.rs`）
- **零空闲功耗**：仅在动画活跃或任务运行时请求重绘，静止时 0% CPU 占用。
- **临界阻尼弹簧（`Spring1D`）**：用于侧栏实验选中指示条、日志筛选分段滑块，快速切换可携带动量平滑折返。
- **微按压与悬停反馈**：按钮按下微收（等效 `scale(0.97)`）+ 边框提亮（`120–160ms`）。
- **平滑数据补间**：切换实验或构建刷新指标时，时序与资源进度条 `~220ms` 平滑过渡。
- **运行态生命力**：执行中按钮呈现流动扫描光带（shimmer）+ 呼吸状态点 + 毫秒级耗时显示。
- **危险操作确认**：`flash-qspi` 等写 Flash 目标弹出居中确认框（从 `0.95` 缩放 + 淡入，绝不从 `0` 弹出）；支持“减少动态效果”开关。

## 4. 模块划分

```
tools/fpga-console/
├── Cargo.toml
└── src/
    ├── main.rs        # 程序入口、窗口配置、CLI 参数
    ├── lib.rs         # 模块导出
    ├── models.rs      # 共享领域模型与事件定义
    ├── workspace.rs   # 实验扫描、Makefile 解析、report.json / status.log / detect 解析
    ├── runner.rs      # 独立进程组任务执行、流式日志、取消控制、板卡探测
    ├── motion.rs      # Spring1D / ExpLerp / ColorLerp 动效内核
    ├── theme.rs       # 视觉 Token 与 macOS 中英/等宽字体加载
    ├── widgets.rs     # 自定义精绘控件（微按压按钮、弹簧分段器、指标卡、状态灯、确认框）
    └── app.rs         # 主应用状态机、三区布局、虚拟滚动日志与快捷键
```

## 5. 测试与验证计划

- **单元测试**：
  - `workspace`：`Makefile` 目标解析（验证 `board_test` / `adder` / `nova16` 真实文件）、`report.json` / `status.log` / `detect` 解析与异常兜底。
  - `runner`：流式输出、退出码传递、日志级别着色分类、进程组整树终止。
  - `motion`：弹簧收敛、打断保留动量、静止态不触发重绘、减少动效模式。
- **编译与静态检查**：`cargo test`、`cargo clippy --all-targets`、`cargo build --release`。
- **实机验证**：运行 release 二进制，确认窗口拉起、加载真实 `labs/` 工程无报错。
