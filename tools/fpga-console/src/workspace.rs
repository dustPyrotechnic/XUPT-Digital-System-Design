use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::Deserialize;

use crate::models::{
    BoardStatus, ClockFmax, CoreAction, FileGroup, LabInfo, MakeTarget, ProjectFile, ReportSummary,
    ResourceUsage, SourceLanguage, StatRegister, TargetSafety,
};

/// Walk upward from the current working directory and executable path to find
/// the repository root containing a `labs/` subdirectory.
pub fn detect_default_workspace() -> Option<PathBuf> {
    if let Ok(cwd) = std::env::current_dir() {
        if let Some(root) = find_labs_ancestor(&cwd) {
            return Some(root);
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            if let Some(root) = find_labs_ancestor(parent) {
                return Some(root);
            }
        }
    }

    None
}

fn find_labs_ancestor(start: &Path) -> Option<PathBuf> {
    for ancestor in start.ancestors() {
        if ancestor.join("labs").is_dir() {
            return Some(ancestor.to_path_buf());
        }
    }
    None
}

pub(crate) fn validate_lab_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("请输入工程名称");
    }
    if name.len() > 255 || name.chars().count() > 64 {
        return Err("工程名称最多 64 个字符、255 字节");
    }
    if name.starts_with('-') {
        return Err("工程名称不能以短横线开头");
    }
    if !name.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-')) {
        return Err("工程名称只能包含中文、字母、数字、下划线和短横线");
    }
    Ok(())
}

const STARTER_FILES: &[(&str, &str)] = &[
    ("Makefile", include_str!("../../../templates/Makefile")),
    ("rtl/top.v", include_str!("../../../templates/rtl/top.v")),
    ("tb/tb_top.sv", include_str!("../../../templates/tb/tb_top.sv")),
    ("xdc/nexys4ddr.xdc", include_str!("../../../templates/xdc/nexys4ddr.xdc")),
    ("scripts/build.tcl", include_str!("../../../templates/build.tcl")),
    ("scripts/load.sh", include_str!("../../../labs/adder/scripts/load.sh")),
    ("scripts/flash-qspi.sh", include_str!("../../../scripts/flash-qspi.sh")),
];

pub(crate) fn create_lab(root: &Path, name: &str) -> Result<(), String> {
    use std::io::{ErrorKind, Write};

    validate_lab_name(name)?;
    let labs = root.join("labs");
    match labs.symlink_metadata() {
        Ok(meta) if meta.is_symlink() => return Err("labs 不能是符号链接".into()),
        Ok(meta) if !meta.is_dir() => return Err("labs 不是目录".into()),
        Ok(_) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {
            fs::create_dir(&labs).map_err(|e| format!("无法创建 labs：{e}"))?;
        }
        Err(e) => return Err(format!("无法访问 labs：{e}")),
    }

    let lab = labs.join(name);
    fs::create_dir(&lab).map_err(|e| match e.kind() {
        ErrorKind::AlreadyExists => format!("labs/{name} 已存在"),
        _ => format!("无法创建工程：{e}"),
    })?;

    // Never recursively remove a visible lab on failure: it may now contain user files.
    for dir in ["rtl", "tb", "xdc", "scripts", "build"] {
        fs::create_dir(lab.join(dir)).map_err(|e| format!("工程未建完，无法创建 {dir}：{e}"))?;
    }
    for &(path, content) in STARTER_FILES {
        fs::File::create_new(lab.join(path))
            .and_then(|mut file| file.write_all(content.as_bytes()))
            .map_err(|e| format!("工程未建完，无法写入 {path}：{e}"))?;
    }
    Ok(())
}

/// Scan `<workspace_root>/labs/` for lab subdirectories, sorted alphabetically by name.
pub fn scan_labs(workspace_root: &Path) -> Vec<LabInfo> {
    let labs_dir = workspace_root.join("labs");
    let entries = match fs::read_dir(&labs_dir) {
        Ok(entries) => entries,
        Err(_) => return Vec::new(),
    };

    let mut labs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(|s| s.to_string()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }

        let mut lab = LabInfo {
            name,
            path,
            has_makefile: false,
            targets: Vec::new(),
            bit_exists: false,
            bit_modified: None,
            report: None,
            stat: None,
            last_outcome: None,
        };
        refresh_lab(&mut lab);
        labs.push(lab);
    }

    labs.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.name.cmp(&b.name))
    });
    labs
}

/// Reload Makefile targets, `.bit` status, `report.json`, and `status.log` in-place
/// while preserving `last_outcome`.
pub fn refresh_lab(lab: &mut LabInfo) {
    let makefile_path = lab.path.join("Makefile");
    if makefile_path.is_file() {
        lab.has_makefile = true;
        lab.targets = fs::read_to_string(&makefile_path)
            .map(|content| parse_makefile_targets(&content))
            .unwrap_or_default();
    } else {
        lab.has_makefile = false;
        lab.targets.clear();
    }

    let bit_path = find_bitstream_path(&lab.path);
    lab.bit_exists = bit_path.is_some();
    lab.bit_modified = bit_path.and_then(|p| file_modified_time(&p));

    let report_path = lab.path.join("build/report.json");
    lab.report = if report_path.is_file() {
        let modified = file_modified_time(&report_path);
        fs::read_to_string(&report_path)
            .ok()
            .and_then(|content| parse_report_json(&content, modified))
    } else {
        None
    };

    let status_path = lab.path.join("build/status.log");
    lab.stat = if status_path.is_file() {
        let modified = file_modified_time(&status_path);
        fs::read_to_string(&status_path)
            .ok()
            .and_then(|content| parse_status_log(&content, modified))
    } else {
        None
    };
}

fn find_bitstream_path(lab_path: &Path) -> Option<PathBuf> {
    let primary = lab_path.join("build/top.bit");
    if primary.is_file() {
        return Some(primary);
    }

    let build_dir = lab_path.join("build");
    let entries = fs::read_dir(&build_dir).ok()?;
    let mut candidates: Vec<(Option<SystemTime>, PathBuf)> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().and_then(|ext| ext.to_str()) == Some("bit"))
        .map(|p| (file_modified_time(&p), p))
        .collect();

    candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    candidates.into_iter().next().map(|(_, p)| p)
}

fn file_modified_time(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok().and_then(|m| m.modified().ok())
}

/// Parse Make targets from a `Makefile`.
///
/// Extracts `.PHONY:` declarations (with `\` line continuations) and explicit rules
/// `target:`, ignoring file paths, variables, and `all`. Orders core targets per
/// `CoreAction::ALL` first, followed by custom targets in declaration order.
pub fn parse_makefile_targets(content: &str) -> Vec<MakeTarget> {
    let mut discovered: Vec<(String, Option<String>)> = Vec::new();
    let mut index_by_name: HashMap<String, usize> = HashMap::new();
    let mut prev_comment: Option<String> = None;
    let mut in_phony = false;

    let mut record_target = |name: &str, desc: Option<String>| {
        if !is_valid_target_name(name) {
            return;
        }
        if let Some(&idx) = index_by_name.get(name) {
            if discovered[idx].1.is_none() && desc.is_some() {
                discovered[idx].1 = desc;
            }
        } else {
            let idx = discovered.len();
            index_by_name.insert(name.to_string(), idx);
            discovered.push((name.to_string(), desc));
        }
    };

    for raw_line in content.lines() {
        let line = raw_line.trim_end_matches('\r');

        if in_phony {
            let (segment, continues) = strip_comment_and_continuation(line);
            for token in segment.split_whitespace() {
                record_target(token, None);
            }
            in_phony = continues;
            prev_comment = None;
            continue;
        }

        // Recipe lines start with a tab and are never target declarations.
        if line.starts_with('\t') {
            prev_comment = None;
            continue;
        }

        let trimmed = line.trim();
        if trimmed.is_empty() {
            prev_comment = None;
            continue;
        }

        if let Some(comment_body) = trimmed.strip_prefix('#') {
            let cleaned = comment_body.trim();
            prev_comment = if cleaned.is_empty() {
                None
            } else {
                Some(cleaned.to_string())
            };
            continue;
        }

        if let Some((lhs, rhs)) = trimmed.split_once(':') {
            // Skip variable assignments like `:=`, `::=`, `?=`, `+=`, `=`.
            if rhs.starts_with('=') || rhs.starts_with(":=") || lhs.contains('=') {
                prev_comment = None;
                continue;
            }

            if lhs.trim() == ".PHONY" {
                let (segment, continues) = strip_comment_and_continuation(rhs);
                for token in segment.split_whitespace() {
                    record_target(token, None);
                }
                in_phony = continues;
                prev_comment = None;
                continue;
            }

            let comment_for_rule = prev_comment.take();
            for token in lhs.split_whitespace() {
                record_target(token, comment_for_rule.clone());
            }
        } else {
            prev_comment = None;
        }
    }

    let mut targets = Vec::with_capacity(discovered.len());

    // Emit core targets first in canonical CoreAction::ALL order.
    for core in CoreAction::ALL {
        let target_name = core.make_target();
        if let Some(&idx) = index_by_name.get(target_name) {
            let (name, description) = &discovered[idx];
            targets.push(MakeTarget {
                name: name.clone(),
                core: Some(core),
                safety: classify_target_safety(name),
                description: description.clone(),
            });
        }
    }

    // Emit remaining custom targets in declaration order.
    for (name, description) in discovered {
        if CoreAction::from_target_name(&name).is_none() {
            let safety = classify_target_safety(&name);
            targets.push(MakeTarget {
                name,
                core: None,
                safety,
                description,
            });
        }
    }

    targets
}

fn strip_comment_and_continuation(s: &str) -> (&str, bool) {
    let without_comment = s.split('#').next().unwrap_or(s);
    let trimmed_end = without_comment.trim_end();
    if let Some(before_slash) = trimmed_end.strip_suffix('\\') {
        (before_slash, true)
    } else {
        (trimmed_end, false)
    }
}

fn is_valid_target_name(name: &str) -> bool {
    if name.is_empty() || name == "all" || name == "build" {
        return false;
    }
    if name.contains('/') || name.contains('.') || name.contains('$') || name.contains('%') {
        return false;
    }
    !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn classify_target_safety(name: &str) -> TargetSafety {
    let lower = name.to_ascii_lowercase();
    if lower == "flash-qspi" || lower.contains("qspi") || lower.contains("write-flash") {
        TargetSafety::Dangerous
    } else if lower == "clean" {
        TargetSafety::ConfirmRecommended
    } else {
        TargetSafety::Normal
    }
}

#[derive(Debug, Deserialize)]
struct RawReport {
    fmax: Option<BTreeMap<String, RawFmax>>,
    utilization: Option<HashMap<String, RawResource>>,
    critical_paths: Option<Vec<RawCriticalPath>>,
}

#[derive(Debug, Deserialize)]
struct RawFmax {
    achieved: Option<f64>,
    constraint: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct RawResource {
    used: Option<u64>,
    available: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct RawCriticalPath {
    path: Option<Vec<RawPathStep>>,
}

#[derive(Debug, Deserialize)]
struct RawPathStep {
    delay: Option<f64>,
}

/// Parse `nextpnr-xilinx` `report.json` timing and utilization metrics.
pub fn parse_report_json(content: &str, modified: Option<SystemTime>) -> Option<ReportSummary> {
    let raw: RawReport = serde_json::from_str(content).ok()?;
    if raw.fmax.is_none() && raw.utilization.is_none() && raw.critical_paths.is_none() {
        return None;
    }

    let mut clocks = Vec::new();
    if let Some(fmax_map) = raw.fmax {
        for (name, entry) in fmax_map {
            if let Some(achieved_mhz) = entry.achieved {
                clocks.push(ClockFmax {
                    name,
                    achieved_mhz,
                    constraint_mhz: entry.constraint.unwrap_or(0.0),
                });
            }
        }
    }

    let mut resources = Vec::new();
    if let Some(util_map) = raw.utilization {
        const RESOURCE_ORDER: [(&str, &str, bool); 7] = [
            ("SLICE_LUTX", "LUT", false),
            ("SLICE_FFX", "FF", false),
            ("PAD", "IO PAD", false),
            ("CARRY4", "CARRY4", false),
            ("RAMB36E1", "BRAM36", true),
            ("RAMB18E1", "BRAM18", true),
            ("DSP48E1", "DSP48", true),
        ];

        for (key, label, only_if_nonzero) in RESOURCE_ORDER {
            if let Some(entry) = util_map.get(key) {
                let available = entry.available.unwrap_or(0);
                let used = entry.used.unwrap_or(0);
                if available > 0 && (!only_if_nonzero || used > 0) {
                    resources.push(ResourceUsage {
                        label: label.to_string(),
                        used,
                        available,
                    });
                }
            }
        }
    }

    let critical_path_ns = raw
        .critical_paths
        .and_then(|paths| paths.into_iter().next())
        .and_then(|cp| cp.path)
        .filter(|steps| !steps.is_empty())
        .map(|steps| steps.into_iter().map(|s| s.delay.unwrap_or(0.0)).sum());

    Some(ReportSummary {
        clocks,
        resources,
        critical_path_ns,
        modified,
    })
}

/// Parse `openFPGALoader --read-register STAT` output into a [`StatRegister`].
pub fn parse_status_log(content: &str, modified: Option<SystemTime>) -> Option<StatRegister> {
    let mut stat = StatRegister {
        modified,
        ..Default::default()
    };

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        if let Some(rest) = strip_key_prefix(line, "Register raw value:") {
            if !rest.is_empty() {
                stat.raw_value = Some(rest.to_string());
            }
        } else if let Some(rest) = strip_key_prefix(line, "Done") {
            stat.done = parse_hex_bit(rest);
        } else if let Some(rest) = strip_key_prefix(line, "EOS") {
            stat.eos = parse_hex_bit(rest);
        } else if let Some(rest) = strip_key_prefix(line, "CRC Error") {
            stat.crc_ok = Some(rest.to_ascii_lowercase().contains("no crc error"));
        } else if let Some(rest) = strip_key_prefix(line, "ID Error") {
            stat.id_ok = Some(rest.to_ascii_lowercase().contains("no id error"));
        }
    }

    if stat.raw_value.is_none()
        && stat.done.is_none()
        && stat.eos.is_none()
        && stat.crc_ok.is_none()
        && stat.id_ok.is_none()
    {
        None
    } else {
        Some(stat)
    }
}

fn strip_key_prefix<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(key)?;
    if rest.is_empty() || rest.starts_with(char::is_whitespace) {
        Some(rest.trim())
    } else {
        None
    }
}

fn parse_hex_bit(val: &str) -> Option<bool> {
    let token = val.split_whitespace().next()?;
    match token.to_ascii_lowercase().as_str() {
        "0x1" | "1" => Some(true),
        "0x0" | "0" => Some(false),
        _ => None,
    }
}

/// Parse `openFPGALoader -b nexys_a7_100 --detect` output into a [`BoardStatus`].
pub fn parse_detect_output(output: &str, success: bool) -> BoardStatus {
    let mut model: Option<String> = None;
    let mut idcode: Option<String> = None;
    let mut family: Option<String> = None;

    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(raw_key) = parts.next() else {
            continue;
        };
        let key = raw_key.trim_end_matches(':').to_ascii_lowercase();
        let Some(val) = parts.next() else {
            continue;
        };
        match key.as_str() {
            "model" => model = Some(val.to_string()),
            "idcode" => idcode = Some(val.to_string()),
            "family" => family = Some(val.to_string()),
            _ => {}
        }
    }

    if success && (model.is_some() || idcode.is_some()) {
        let model_name = model.unwrap_or_else(|| "xc7a100".to_string());
        let mut detail_parts = vec![model_name.clone()];
        if let Some(fam) = family {
            detail_parts.push(fam);
        }
        if let Some(ref id) = idcode {
            detail_parts.push(id.clone());
        }
        return BoardStatus::Online {
            model: model_name,
            idcode,
            detail: detail_parts.join(" · "),
        };
    }

    let reason = extract_offline_reason(output);
    BoardStatus::Offline { reason }
}

fn extract_offline_reason(output: &str) -> String {
    let lines: Vec<String> = output
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect();

    let preferred = lines
        .iter()
        .find(|l| {
            let lower = l.to_ascii_lowercase();
            lower.contains("unable")
                || lower.contains("not found")
                || lower.contains("error")
                || lower.contains("fail")
                || lower.contains("cannot")
                || lower.starts_with("no ")
        })
        .or_else(|| {
            lines
                .iter()
                .find(|l| !l.to_ascii_lowercase().starts_with("jtag frequency"))
        })
        .or_else(|| lines.first());

    match preferred {
        Some(line) => {
            const MAX_LEN: usize = 120;
            if line.chars().count() > MAX_LEN {
                let truncated: String = line.chars().take(MAX_LEN - 1).collect();
                format!("{truncated}…")
            } else {
                line.clone()
            }
        }
        None => "未检测到开发板".to_string(),
    }
}

/// Format an elapsed `SystemTime` relative to now in concise Chinese.
pub fn format_relative_time(time: SystemTime) -> String {
    let Ok(elapsed) = SystemTime::now().duration_since(time) else {
        return "刚刚".to_string();
    };
    let secs = elapsed.as_secs();
    if secs < 60 {
        "刚刚".to_string()
    } else if secs < 3600 {
        format!("{} 分钟前", secs / 60)
    } else if secs < 86_400 {
        format!("{} 小时前", secs / 3600)
    } else {
        format!("{} 天前", secs / 86_400)
    }
}

/// Format file size in human-readable units.
pub fn format_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Recursively scan a lab directory for viewable engineering source files,
/// excluding `build/`, hidden entries, and binary artifacts.
pub fn scan_lab_files(lab_dir: &Path) -> Vec<ProjectFile> {
    let mut files = Vec::new();
    collect_lab_files(lab_dir, lab_dir, 0, &mut files);

    files.sort_by(|a, b| {
        a.group
            .cmp(&b.group)
            .then_with(|| is_priority_top_file(&b.rel_path).cmp(&is_priority_top_file(&a.rel_path)))
            .then_with(|| a.rel_path.to_ascii_lowercase().cmp(&b.rel_path.to_ascii_lowercase()))
            .then_with(|| a.rel_path.cmp(&b.rel_path))
    });
    files
}

fn is_priority_top_file(rel_path: &str) -> u8 {
    match rel_path {
        "rtl/top.v" | "rtl/top.sv" => 2,
        "Makefile" => 1,
        _ => 0,
    }
}

fn collect_lab_files(root: &Path, dir: &Path, depth: usize, out: &mut Vec<ProjectFile>) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = entry.file_name().to_str().map(|s| s.to_string()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            if matches!(name.as_str(), "build" | "obj_dir" | "target" | "__pycache__" | "node_modules") {
                continue;
            }
            collect_lab_files(root, &path, depth + 1, out);
            continue;
        }
        if !path.is_file() || is_skipped_binary_file(&path) {
            continue;
        }

        let rel = path
            .strip_prefix(root)
            .ok()
            .and_then(|p| p.to_str())
            .map(|s| s.replace('\\', "/"))
            .unwrap_or_else(|| name.clone());

        let group = classify_file_group(&rel);
        let lang = SourceLanguage::from_path(&path);
        let size_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);

        out.push(ProjectFile {
            rel_path: rel,
            abs_path: path,
            name,
            group,
            lang,
            size_bytes,
        });
    }
}

fn classify_file_group(rel_path: &str) -> FileGroup {
    if rel_path.starts_with("rtl/") {
        FileGroup::Rtl
    } else if rel_path.starts_with("tb/") {
        FileGroup::Testbench
    } else if rel_path.starts_with("xdc/") || rel_path.ends_with(".xdc") {
        FileGroup::Constraints
    } else if rel_path.starts_with("scripts/") {
        FileGroup::Scripts
    } else {
        FileGroup::Other
    }
}

fn is_skipped_binary_file(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some(
            "bit"
                | "bin"
                | "zip"
                | "rar"
                | "tar"
                | "gz"
                | "vvp"
                | "vcd"
                | "fst"
                | "wdb"
                | "dcp"
                | "frames"
                | "fasm"
                | "png"
                | "jpg"
                | "jpeg"
                | "gif"
                | "pdf"
                | "o"
                | "a"
                | "dylib"
                | "so"
                | "pyc"
        )
    )
}

/// Extract a `(relative_file_path, 1_based_line_number)` reference from tool log lines
/// (e.g. Verilator `%Warning-WIDTH: rtl/top.v:12:5:` or iverilog `tb/tb_top.sv:18: syntax error`).
pub fn parse_log_file_reference(line: &str) -> Option<(String, usize)> {
    const EXTENSIONS: [&str; 9] = [
        ".svh", ".sv", ".vh", ".v", ".xdc", ".tcl", ".py", ".sh", ".cpp",
    ];

    for token in line.split_whitespace() {
        let cleaned = token.trim_matches(|c: char| {
            matches!(c, '"' | '\'' | '(' | ')' | '[' | ']' | ',' | ';')
        });
        // Match `<path>:<line>[:<col>][:]`
        let Some((path_part, rest)) = cleaned.split_once(':') else {
            continue;
        };
        if !EXTENSIONS.iter().any(|ext| path_part.ends_with(ext)) {
            continue;
        }
        let line_digits = rest.split(':').next().unwrap_or("");
        if let Ok(line_no) = line_digits.parse::<usize>() {
            if line_no > 0 {
                let normalized = path_part.trim_start_matches("./").to_string();
                return Some((normalized, line_no));
            }
        }
    }
    None
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::time::Duration;

    const BOARD_TEST_MAKEFILE: &str = r#"# Nexys 4 DDR：make lint sim | make bit | make flash（SRAM）
TOP      ?= top
BUILD    ?= build

.PHONY: all lint sim wave bit flash flash-qspi clean
.DELETE_ON_ERROR:

all: lint sim

# 静态检查（只检查可综合代码）
lint:
	verilator --lint-only -Wall --top-module $(TOP) $(RTL)

# 编译并运行仿真
sim: $(VVP)
	vvp $(VVP)

$(VVP): $(RTL) $(TB_SRC) | $(BUILD)
	iverilog -g2012 -Wall -o $@ -s $(TB)

# 打开波形（testbench 需用 $$dumpfile("$(VCD)") 导出）
wave: sim
	surfer $(VCD)

bit: $(BUILD)/$(TOP).bit

$(BUILD)/$(TOP).bit: $(RTL) $(XDC) Makefile | $(BUILD)
	yosys -p 'synth_xilinx'

# 传输完成不代表芯片已启动，回读配置状态确认。
flash: $(BIT)
	openFPGALoader -b $(BOARD) -m $(BIT)

# 固化到板载 QSPI Flash（断电不丢）
flash-qspi:
	openFPGALoader -b $(BOARD) -f $(BIT)

$(BUILD):
	mkdir -p $(BUILD)

clean:
	rm -rf $(BUILD)
"#;

    const ADDER_MAKEFILE: &str = r#"OPENXC7 ?= $(HOME)/.local/opt/openxc7-2026-12-20
.DELETE_ON_ERROR:
.PHONY: verify lint sim wave bit flash

verify: lint sim

lint:
	verilator --lint-only -Wall --top-module top $(RTL)

sim: | build
	vvp build/tb_top.vvp

wave: sim
	surfer build/tb_top.vcd

build:
	mkdir -p build

bit: build/top.bit
	file $<

build/top.json: $(RTL) Makefile | build
	yosys

build/top.bit: build/top.fasm
	xc7frames2bit

flash: bit
	bash scripts/load.sh $(BOARD) build/top.bit
"#;

    const NOVA16_MAKEFILE: &str = r#"# NOVA-16 / Nexys 4 DDR
.DELETE_ON_ERROR:
.PHONY: verify lint sim \
	wave bit flash \
	restore probe check scope

verify: lint sim
	python3 -B tb/test_stream.py

lint:
	verilator --lint-only -Wall --top-module top $(RTL)

sim: | build
	vvp build/tb_top.vvp

wave: sim
	surfer build/nova.vcd

bit: build/top.bit
	python3 -B scripts/verify_bit.py

# Never pass -f. Restoring the previous lab does not rebuild or change its files.
flash: bit
	bash scripts/load.sh $(BOARD) build/top.bit

restore: | build
	bash scripts/load.sh $(BOARD) ../board_test/build/top.bit

build/pads: scripts/pads.cpp | build
	g++ -o $@ $<

probe: build/pads
	./build/pads

scope:
	python3 -B scripts/scope.py --open
"#;

    #[test]
    fn parse_board_test_makefile() {
        let targets = parse_makefile_targets(BOARD_TEST_MAKEFILE);
        let names: Vec<&str> = targets.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["lint", "sim", "wave", "bit", "flash", "flash-qspi", "clean"]
        );

        let lint = targets.iter().find(|t| t.name == "lint").unwrap();
        assert_eq!(lint.core, Some(CoreAction::Lint));
        assert_eq!(lint.safety, TargetSafety::Normal);
        assert_eq!(
            lint.description.as_deref(),
            Some("静态检查（只检查可综合代码）")
        );

        let clean = targets.iter().find(|t| t.name == "clean").unwrap();
        assert_eq!(clean.core, Some(CoreAction::Clean));
        assert_eq!(clean.safety, TargetSafety::ConfirmRecommended);

        let qspi = targets.iter().find(|t| t.name == "flash-qspi").unwrap();
        assert_eq!(qspi.core, Some(CoreAction::FlashQspi));
        assert_eq!(qspi.safety, TargetSafety::Dangerous);
        assert_eq!(
            qspi.description.as_deref(),
            Some("固化到板载 QSPI Flash（断电不丢）")
        );

        assert!(!names.contains(&"all"));
        assert!(!names.iter().any(|n| n.contains("top.bit") || n.contains('$')));
    }

    #[test]
    fn parse_adder_makefile() {
        let targets = parse_makefile_targets(ADDER_MAKEFILE);
        let names: Vec<&str> = targets.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, vec!["lint", "sim", "wave", "bit", "flash", "verify"]);
        assert!(!names.contains(&"build"));
        assert!(!names.contains(&"build/top.bit"));
        assert!(!names.contains(&"build/top.json"));

        let verify = targets.iter().find(|t| t.name == "verify").unwrap();
        assert_eq!(verify.core, None);
        assert_eq!(verify.safety, TargetSafety::Normal);
    }

    #[test]
    fn parse_nova16_makefile_with_continuations() {
        let targets = parse_makefile_targets(NOVA16_MAKEFILE);
        let names: Vec<&str> = targets.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "lint", "sim", "wave", "bit", "flash", "verify", "restore", "probe", "check",
                "scope"
            ]
        );
        assert!(!names.contains(&"build/pads"));

        let flash = targets.iter().find(|t| t.name == "flash").unwrap();
        assert_eq!(
            flash.description.as_deref(),
            Some("Never pass -f. Restoring the previous lab does not rebuild or change its files.")
        );
    }

    #[test]
    fn parse_valid_report_json() {
        let json = r#"{
            "critical_paths": [
                {
                    "from": "posedge CLK",
                    "path": [
                        { "delay": 0.35, "type": "clk-to-q" },
                        { "delay": 1.25, "type": "routing" },
                        { "delay": 0.40, "type": "setup" }
                    ],
                    "to": "posedge CLK"
                }
            ],
            "fmax": {
                "sys_clk": { "achieved": 125.0, "constraint": 100.0 },
                "CLK": { "achieved": 218.2, "constraint": 100.0 }
            },
            "utilization": {
                "SLICE_LUTX": { "available": 63400, "used": 78 },
                "SLICE_FFX": { "available": 126800, "used": 29 },
                "CARRY4": { "available": 15850, "used": 11 },
                "RAMB36E1": { "available": 135, "used": 2 },
                "RAMB18E1": { "available": 270, "used": 0 },
                "DSP48E1": { "available": 240, "used": 0 },
                "PAD": { "available": 210, "used": 33 }
            }
        }"#;

        let summary = parse_report_json(json, None).expect("valid report");
        assert_eq!(summary.clocks.len(), 2);
        assert_eq!(summary.clocks[0].name, "CLK");
        assert!((summary.clocks[0].achieved_mhz - 218.2).abs() < 1e-6);
        assert_eq!(summary.clocks[1].name, "sys_clk");

        let labels: Vec<&str> = summary.resources.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, vec!["LUT", "FF", "IO PAD", "CARRY4", "BRAM36"]);
        assert_eq!(summary.resources[0].used, 78);
        assert_eq!(summary.resources[4].used, 2);

        let cp = summary.critical_path_ns.expect("critical path");
        assert!((cp - 2.0).abs() < 1e-6);
    }

    #[test]
    fn parse_malformed_report_json_returns_none() {
        assert!(parse_report_json("{bad json", None).is_none());
        assert!(parse_report_json("{}", None).is_none());
    }

    #[test]
    fn parse_healthy_status_log() {
        let log = r#"
Jtag frequency : requested 6.00MHz    -> real 6.00MHz
Register raw value: 0x40107dfc
CRC Error       No CRC error
EOS             0x1
Release Done    0x1
Done            0x1
ID Error        No ID error
"#;
        let stat = parse_status_log(log, None).expect("valid stat");
        assert_eq!(stat.raw_value.as_deref(), Some("0x40107dfc"));
        assert_eq!(stat.done, Some(true));
        assert_eq!(stat.eos, Some(true));
        assert_eq!(stat.crc_ok, Some(true));
        assert_eq!(stat.id_ok, Some(true));
        assert!(stat.all_ok());
    }

    #[test]
    fn parse_error_and_empty_status_log() {
        let err_log = r#"
Register raw value: 0x00000010
CRC Error       CRC error
EOS             0x0
Release Done    0x1
Done            0x0
ID Error        ID error
"#;
        let stat = parse_status_log(err_log, None).expect("parsed error stat");
        assert_eq!(stat.done, Some(false));
        assert_eq!(stat.eos, Some(false));
        assert_eq!(stat.crc_ok, Some(false));
        assert_eq!(stat.id_ok, Some(false));
        assert!(!stat.all_ok());

        assert!(parse_status_log("", None).is_none());
        assert!(parse_status_log("unrelated output only\n", None).is_none());
    }

    #[test]
    fn parse_detect_online_and_offline() {
        let online = r#"
Jtag frequency : requested 6.00MHz    -> real 6.00MHz
index 0:
	idcode 0x13631093
	manufacturer xilinx
	family artix7
	model  xc7a100
	irlength 6
"#;
        assert_eq!(
            parse_detect_output(online, true),
            BoardStatus::Online {
                model: "xc7a100".to_string(),
                idcode: Some("0x13631093".to_string()),
                detail: "xc7a100 · artix7 · 0x13631093".to_string(),
            }
        );

        let offline = "unable to open ftdi device: -3 (device not found)\n";
        assert_eq!(
            parse_detect_output(offline, false),
            BoardStatus::Offline {
                reason: "unable to open ftdi device: -3 (device not found)".to_string(),
            }
        );

        assert_eq!(
            parse_detect_output("", false),
            BoardStatus::Offline {
                reason: "未检测到开发板".to_string(),
            }
        );
    }

    #[test]
    fn format_relative_time_ranges() {
        let now = SystemTime::now();
        assert_eq!(format_relative_time(now - Duration::from_secs(10)), "刚刚");
        assert_eq!(
            format_relative_time(now - Duration::from_secs(3 * 60)),
            "3 分钟前"
        );
        assert_eq!(
            format_relative_time(now - Duration::from_secs(2 * 3600)),
            "2 小时前"
        );
        assert_eq!(
            format_relative_time(now - Duration::from_secs(3 * 86_400)),
            "3 天前"
        );
    }

    pub(crate) struct TestWorkspace(pub(crate) PathBuf);

    impl TestWorkspace {
        pub(crate) fn new() -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};

            static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!("fpga-console-{}-{id}", std::process::id()));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }

    impl Drop for TestWorkspace {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn create_lab_is_discoverable_in_an_empty_workspace() {
        let root = TestWorkspace::new();
        let name = "实验_1-LED";
        create_lab(&root.0, name).unwrap();

        let labs = scan_labs(&root.0);
        assert_eq!(labs.len(), 1);
        let lab = &labs[0];
        assert_eq!(lab.name, name);
        assert!(lab.path.join("build").is_dir());
        for target in ["lint", "sim", "wave", "bit", "flash", "flash-qspi"] {
            assert!(lab.has_target(target), "missing {target}");
        }
        let files = scan_lab_files(&lab.path);
        for path in [
            "Makefile",
            "rtl/top.v",
            "tb/tb_top.sv",
            "xdc/nexys4ddr.xdc",
            "scripts/build.tcl",
            "scripts/load.sh",
            "scripts/flash-qspi.sh",
        ] {
            assert!(files.iter().any(|f| f.rel_path == path && f.size_bytes > 0), "{path}");
        }
    }

    #[test]
    fn create_lab_preserves_existing_entries() {
        let root = TestWorkspace::new();
        let labs = root.0.join("labs");
        create_lab(&root.0, "demo").unwrap();
        let top = labs.join("demo/rtl/top.v");
        fs::write(&top, "my design").unwrap();
        assert!(create_lab(&root.0, "demo").is_err());
        assert_eq!(fs::read_to_string(top).unwrap(), "my design");

        fs::create_dir(labs.join("empty")).unwrap();
        assert!(create_lab(&root.0, "empty").is_err());
        assert!(fs::read_dir(labs.join("empty")).unwrap().next().is_none());
        fs::write(labs.join("notes"), "keep").unwrap();
        assert!(create_lab(&root.0, "notes").is_err());
        assert_eq!(fs::read_to_string(labs.join("notes")).unwrap(), "keep");
    }

    #[test]
    fn create_lab_rejects_invalid_names_before_writing() {
        let root = TestWorkspace::new();
        for name in [
            "", ".", "..", ".hidden", "../escape", "a/b", "a\\b", "-flag", " a", "a ", "a b",
            "a\tb", "a\nb", "a;b", "a.b",
        ] {
            assert!(create_lab(&root.0, name).is_err(), "{name:?}");
        }
        assert!(validate_lab_name(&"测".repeat(64)).is_ok());
        assert!(create_lab(&root.0, &"测".repeat(65)).is_err());
        assert!(fs::read_dir(&root.0).unwrap().next().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn create_lab_rejects_symlinks() {
        use std::os::unix::fs::symlink;

        let root = TestWorkspace::new();
        let labs = root.0.join("labs");
        let other = root.0.join("other");
        fs::create_dir(&other).unwrap();
        symlink(&other, &labs).unwrap();
        assert!(create_lab(&root.0, "demo").is_err());
        assert!(labs.is_symlink());
        fs::remove_file(&labs).unwrap();

        fs::create_dir(&labs).unwrap();
        symlink(&other, labs.join("demo")).unwrap();
        assert!(create_lab(&root.0, "demo").is_err());
        assert!(labs.join("demo").is_symlink());
        assert!(fs::read_dir(other).unwrap().next().is_none());
    }

    #[test]
    fn scans_real_course_workspace_labs() {
        let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let Some(repo_root) = find_labs_ancestor(&crate_dir) else {
            return;
        };
        let labs = scan_labs(&repo_root);
        let names: Vec<&str> = labs.iter().map(|l| l.name.as_str()).collect();
        assert!(names.contains(&"board_test"), "missing board_test: {names:?}");
        assert!(names.contains(&"adder"), "missing adder: {names:?}");
        assert!(names.contains(&"nova16"), "missing nova16: {names:?}");

        let board = labs.iter().find(|l| l.name == "board_test").unwrap();
        assert!(board.has_makefile);
        assert!(board.has_target("lint"));
        assert!(board.has_target("bit"));
        assert!(board.has_target("flash"));
        for lab in &labs {
            if !matches!(lab.name.as_str(), "adder" | "board_test" | "nova16") {
                continue;
            }
            let qspi = lab.targets.iter().find(|t| t.name == "flash-qspi").unwrap();
            assert_eq!(qspi.core, Some(CoreAction::FlashQspi));
            assert_eq!(qspi.safety, TargetSafety::Dangerous);
            let sram = lab.targets.iter().find(|t| t.name == "flash").unwrap();
            assert_eq!(sram.core, Some(CoreAction::Flash));
            assert_eq!(sram.safety, TargetSafety::Normal);
        }
        if let Some(report) = &board.report {
            assert!(!report.clocks.is_empty());
            assert!(!report.resources.is_empty());
        }
        if let Some(stat) = &board.stat {
            assert!(stat.all_ok());
        }

        let adder = labs.iter().find(|l| l.name == "adder").unwrap();
        let adder_files = scan_lab_files(&adder.path);
        assert!(adder_files.iter().any(|f| f.rel_path == "rtl/top.v"));
        assert_eq!(adder_files[0].rel_path, "rtl/top.v");
        assert!(adder_files.iter().any(|f| f.rel_path == "xdc/nexys4ddr.xdc"));
        assert!(!adder_files.iter().any(|f| f.rel_path.starts_with("build/")));
    }

    #[test]
    fn parse_log_file_reference_handles_verilator_and_iverilog() {
        assert_eq!(
            parse_log_file_reference("%Warning-WIDTH: rtl/top.v:42:12: Operator ADD expects 4 bits"),
            Some(("rtl/top.v".to_string(), 42))
        );
        assert_eq!(
            parse_log_file_reference("tb/tb_top.sv:18: syntax error"),
            Some(("tb/tb_top.sv".to_string(), 18))
        );
        assert_eq!(
            parse_log_file_reference("ERROR: xdc/nexys4ddr.xdc:7: unknown port"),
            Some(("xdc/nexys4ddr.xdc".to_string(), 7))
        );
        assert_eq!(parse_log_file_reference("PASS: 0 errors"), None);
    }
}
