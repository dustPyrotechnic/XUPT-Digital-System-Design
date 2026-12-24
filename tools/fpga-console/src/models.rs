use std::path::PathBuf;
use std::time::{Duration, SystemTime};

/// Core pipeline targets that receive prominent primary controls in the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CoreAction {
    Lint,
    Sim,
    Wave,
    Bit,
    Flash,
    FlashQspi,
    Clean,
}

impl CoreAction {
    pub const ALL: [CoreAction; 7] = [
        CoreAction::Lint,
        CoreAction::Sim,
        CoreAction::Wave,
        CoreAction::Bit,
        CoreAction::Flash,
        CoreAction::FlashQspi,
        CoreAction::Clean,
    ];

    pub fn make_target(self) -> &'static str {
        match self {
            CoreAction::Lint => "lint",
            CoreAction::Sim => "sim",
            CoreAction::Wave => "wave",
            CoreAction::Bit => "bit",
            CoreAction::Flash => "flash",
            CoreAction::FlashQspi => "flash-qspi",
            CoreAction::Clean => "clean",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            CoreAction::Lint => "Lint",
            CoreAction::Sim => "Sim",
            CoreAction::Wave => "Wave",
            CoreAction::Bit => "Bit",
            CoreAction::Flash => "临时烧录",
            CoreAction::FlashQspi => "固化安装",
            CoreAction::Clean => "Clean",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            CoreAction::Lint => "静态检查",
            CoreAction::Sim => "编译仿真",
            CoreAction::Wave => "查看波形",
            CoreAction::Bit => "综合位流",
            CoreAction::Flash => "SRAM",
            CoreAction::FlashQspi => "QSPI Flash",
            CoreAction::Clean => "清理产物",
        }
    }

    pub fn from_target_name(name: &str) -> Option<Self> {
        match name {
            "lint" => Some(CoreAction::Lint),
            "sim" => Some(CoreAction::Sim),
            "wave" => Some(CoreAction::Wave),
            "bit" => Some(CoreAction::Bit),
            "flash" => Some(CoreAction::Flash),
            "flash-qspi" => Some(CoreAction::FlashQspi),
            "clean" => Some(CoreAction::Clean),
            _ => None,
        }
    }
}

/// Risk level for a Make target; `Dangerous` targets trigger a confirmation modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetSafety {
    Normal,
    ConfirmRecommended,
    Dangerous,
}

/// A target discovered from a lab's `Makefile`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MakeTarget {
    pub name: String,
    pub core: Option<CoreAction>,
    pub safety: TargetSafety,
    pub description: Option<String>,
}

/// Clock domain timing summary parsed from `build/report.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct ClockFmax {
    pub name: String,
    pub achieved_mhz: f64,
    pub constraint_mhz: f64,
}

impl ClockFmax {
    pub fn met(&self) -> bool {
        self.constraint_mhz <= 0.0 || self.achieved_mhz >= self.constraint_mhz
    }

    /// Ratio of achieved frequency to constraint (clamped nicely for display bars).
    pub fn ratio(&self) -> f32 {
        if self.constraint_mhz <= 0.0 {
            1.0
        } else {
            (self.achieved_mhz / self.constraint_mhz) as f32
        }
    }
}

/// Single FPGA resource utilization entry.
#[derive(Debug, Clone, PartialEq)]
pub struct ResourceUsage {
    pub label: String,
    pub used: u64,
    pub available: u64,
}

impl ResourceUsage {
    pub fn ratio(&self) -> f32 {
        if self.available == 0 {
            0.0
        } else {
            (self.used as f64 / self.available as f64).clamp(0.0, 1.0) as f32
        }
    }

    pub fn percent(&self) -> f32 {
        self.ratio() * 100.0
    }
}

/// Parsed summary of `build/report.json`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReportSummary {
    pub clocks: Vec<ClockFmax>,
    pub resources: Vec<ResourceUsage>,
    pub critical_path_ns: Option<f64>,
    pub modified: Option<SystemTime>,
}

/// Parsed summary of `build/status.log` from `openFPGALoader --read-register STAT`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StatRegister {
    pub raw_value: Option<String>,
    pub done: Option<bool>,
    pub eos: Option<bool>,
    pub crc_ok: Option<bool>,
    pub id_ok: Option<bool>,
    pub modified: Option<SystemTime>,
}

impl StatRegister {
    pub fn all_ok(&self) -> bool {
        self.done == Some(true)
            && self.eos == Some(true)
            && self.crc_ok != Some(false)
            && self.id_ok != Some(false)
    }
}

/// Metadata and latest artifact status for a single lab directory under `labs/`.
#[derive(Debug, Clone)]
pub struct LabInfo {
    pub name: String,
    pub path: PathBuf,
    pub has_makefile: bool,
    pub targets: Vec<MakeTarget>,
    pub bit_exists: bool,
    pub bit_modified: Option<SystemTime>,
    pub report: Option<ReportSummary>,
    pub stat: Option<StatRegister>,
    pub last_outcome: Option<TaskOutcome>,
}

impl LabInfo {
    pub fn has_target(&self, name: &str) -> bool {
        self.targets.iter().any(|t| t.name == name)
    }

    pub fn custom_targets(&self) -> Vec<&MakeTarget> {
        self.targets.iter().filter(|t| t.core.is_none()).collect()
    }
}

/// Nexys 4 DDR board detection status from `openFPGALoader -b nexys_a7_100 --detect`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoardStatus {
    Unknown,
    Probing,
    Online {
        model: String,
        idcode: Option<String>,
        detail: String,
    },
    Offline {
        reason: String,
    },
}

/// Severity level for a line of task output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Stage,
    Pass,
    Warn,
    Error,
}

/// Single line captured from a running task.
#[derive(Debug, Clone)]
pub struct LogEntry {
    pub level: LogLevel,
    pub text: String,
    pub elapsed_secs: f32,
}

/// Filter options for the log viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFilter {
    All,
    WarnAndError,
    ErrorOnly,
}

impl LogFilter {
    pub const ALL: [LogFilter; 3] = [
        LogFilter::All,
        LogFilter::WarnAndError,
        LogFilter::ErrorOnly,
    ];

    pub fn label(self) -> &'static str {
        match self {
            LogFilter::All => "全部",
            LogFilter::WarnAndError => "警告+",
            LogFilter::ErrorOnly => "仅错误",
        }
    }

    pub fn matches(self, level: LogLevel) -> bool {
        match self {
            LogFilter::All => true,
            LogFilter::WarnAndError => matches!(level, LogLevel::Warn | LogLevel::Error),
            LogFilter::ErrorOnly => matches!(level, LogLevel::Error),
        }
    }
}

/// Final outcome of a completed command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskOutcome {
    Success { duration: Duration },
    Failed { code: Option<i32>, duration: Duration },
    Cancelled { duration: Duration },
}

/// Events streamed from background runner threads to the UI thread.
#[derive(Debug, Clone)]
pub enum RunnerEvent {
    Log {
        task_id: u64,
        entry: LogEntry,
    },
    Finished {
        task_id: u64,
        lab_name: String,
        target: String,
        outcome: TaskOutcome,
    },
    BoardProbed(BoardStatus),
}

/// Logical grouping of source files inside a lab directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileGroup {
    Rtl,
    Testbench,
    Constraints,
    Scripts,
    Other,
}

impl FileGroup {
    pub const ALL: [FileGroup; 5] = [
        FileGroup::Rtl,
        FileGroup::Testbench,
        FileGroup::Constraints,
        FileGroup::Scripts,
        FileGroup::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FileGroup::Rtl => "RTL 源码",
            FileGroup::Testbench => "仿真测试",
            FileGroup::Constraints => "引脚约束",
            FileGroup::Scripts => "脚本与工具",
            FileGroup::Other => "工程文件",
        }
    }
}

/// Detected language for syntax highlighting in the code viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceLanguage {
    Verilog,
    SystemVerilog,
    Xdc,
    Makefile,
    Shell,
    Python,
    Cpp,
    Web,
    Markdown,
    Plain,
}

impl SourceLanguage {
    pub fn label(self) -> &'static str {
        match self {
            SourceLanguage::Verilog => "Verilog",
            SourceLanguage::SystemVerilog => "SystemVerilog",
            SourceLanguage::Xdc => "XDC 约束",
            SourceLanguage::Makefile => "Makefile",
            SourceLanguage::Shell => "Shell",
            SourceLanguage::Python => "Python",
            SourceLanguage::Cpp => "C/C++",
            SourceLanguage::Web => "Web",
            SourceLanguage::Markdown => "Markdown",
            SourceLanguage::Plain => "文本",
        }
    }

    pub fn from_path(path: &std::path::Path) -> Self {
        if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
            let lower = name.to_ascii_lowercase();
            if lower == "makefile" || lower == "gnumakefile" || lower.ends_with(".mk") {
                return SourceLanguage::Makefile;
            }
        }
        match path
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .as_deref()
        {
            Some("v" | "vh") => SourceLanguage::Verilog,
            Some("sv" | "svh") => SourceLanguage::SystemVerilog,
            Some("xdc" | "tcl" | "pcf" | "lpf" | "sdc") => SourceLanguage::Xdc,
            Some("sh" | "bash" | "zsh" | "command") => SourceLanguage::Shell,
            Some("py") => SourceLanguage::Python,
            Some("c" | "cc" | "cpp" | "cxx" | "h" | "hpp") => SourceLanguage::Cpp,
            Some("html" | "htm" | "css" | "js" | "ts" | "json") => SourceLanguage::Web,
            Some("md" | "markdown") => SourceLanguage::Markdown,
            _ => SourceLanguage::Plain,
        }
    }
}

/// A viewable text/source file discovered inside a lab directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFile {
    pub rel_path: String,
    pub abs_path: PathBuf,
    pub name: String,
    pub group: FileGroup,
    pub lang: SourceLanguage,
    pub size_bytes: u64,
}
