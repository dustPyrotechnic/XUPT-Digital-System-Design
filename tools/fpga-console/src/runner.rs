use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::models::{BoardStatus, CoreAction, LogEntry, LogLevel, RunnerEvent, TaskOutcome};

/// Metadata describing the currently executing task.
#[derive(Debug, Clone)]
pub struct ActiveTaskInfo {
    pub task_id: u64,
    pub lab_name: String,
    pub target: String,
    pub started_at: Instant,
}

impl ActiveTaskInfo {
    pub(crate) fn is_programming_flash(&self) -> bool {
        self.target == CoreAction::FlashQspi.make_target()
    }
}

/// Internal handle for a live background command managed by [`TaskRunner`].
#[derive(Debug)]
pub struct RunningTask {
    pub info: ActiveTaskInfo,
    cancelled: Arc<AtomicBool>,
    #[cfg(unix)]
    pgid: libc::pid_t,
}

/// Manages single-flight background command execution, log streaming, cancellation,
/// board detection, and Finder integration.
pub struct TaskRunner {
    event_tx: Sender<RunnerEvent>,
    on_event: Arc<dyn Fn() + Send + Sync>,
    next_task_id: AtomicU64,
    active: Arc<Mutex<Option<RunningTask>>>,
}

impl TaskRunner {
    pub fn new(event_tx: Sender<RunnerEvent>, on_event: Arc<dyn Fn() + Send + Sync>) -> Self {
        Self {
            event_tx,
            on_event,
            next_task_id: AtomicU64::new(1),
            active: Arc::new(Mutex::new(None)),
        }
    }

    /// Returns `true` if a Make or shell command is currently running.
    pub fn is_busy(&self) -> bool {
        self.active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
    }

    /// Returns metadata for the active task, if any.
    pub fn active_task(&self) -> Option<ActiveTaskInfo> {
        self.active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|task| task.info.clone())
    }

    /// Spawns `make <target>` inside `lab_dir`, streaming stdout and stderr line-by-line.
    pub fn run_make(
        &mut self,
        lab_name: String,
        lab_dir: PathBuf,
        target: String,
    ) -> Result<u64, String> {
        let target_arg = target.clone();
        self.run_command(lab_name, lab_dir, target, "make", &[target_arg.as_str()])
    }

    /// Spawns `sh -c <script>` inside `work_dir`, streaming stdout and stderr line-by-line.
    pub fn run_shell_command(
        &mut self,
        lab_name: String,
        work_dir: PathBuf,
        target: String,
        script: &str,
    ) -> Result<u64, String> {
        self.run_command(lab_name, work_dir, target, "sh", &["-c", script])
    }

    /// Spawns an arbitrary command inside `work_dir` in its own process group.
    pub fn run_command(
        &mut self,
        lab_name: String,
        work_dir: PathBuf,
        target: String,
        program: &str,
        args: &[&str],
    ) -> Result<u64, String> {
        let mut active_guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
        if active_guard.is_some() {
            return Err("已有任务正在运行，请先等待完成或中止".into());
        }

        let mut cmd = Command::new(program);
        cmd.args(args)
            .current_dir(&work_dir)
            .env("PATH", enhanced_path())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(unix)]
        cmd.process_group(0);

        let mut child = cmd
            .spawn()
            .map_err(|err| format!("启动 `{program}` 失败: {err}"))?;

        let task_id = self.next_task_id.fetch_add(1, Ordering::Relaxed);
        let started_at = Instant::now();
        let cancelled = Arc::new(AtomicBool::new(false));
        #[cfg(unix)]
        let pgid = child.id() as libc::pid_t;

        *active_guard = Some(RunningTask {
            info: ActiveTaskInfo {
                task_id,
                lab_name: lab_name.clone(),
                target: target.clone(),
                started_at,
            },
            cancelled: Arc::clone(&cancelled),
            #[cfg(unix)]
            pgid,
        });
        drop(active_guard);

        let stdout_handle = child.stdout.take().map(|stdout| {
            spawn_log_reader(
                stdout,
                task_id,
                started_at,
                self.event_tx.clone(),
                Arc::clone(&self.on_event),
            )
        });
        let stderr_handle = child.stderr.take().map(|stderr| {
            spawn_log_reader(
                stderr,
                task_id,
                started_at,
                self.event_tx.clone(),
                Arc::clone(&self.on_event),
            )
        });

        let active_arc = Arc::clone(&self.active);
        let tx = self.event_tx.clone();
        let on_event = Arc::clone(&self.on_event);
        std::thread::spawn(move || {
            let wait_result = child.wait();

            if let Some(handle) = stdout_handle {
                let _ = handle.join();
            }
            if let Some(handle) = stderr_handle {
                let _ = handle.join();
            }

            let duration = started_at.elapsed();
            let outcome = if cancelled.load(Ordering::SeqCst) {
                TaskOutcome::Cancelled { duration }
            } else {
                match wait_result {
                    Ok(status) if status.success() => TaskOutcome::Success { duration },
                    Ok(status) => TaskOutcome::Failed {
                        code: status.code(),
                        duration,
                    },
                    Err(err) => {
                        emit_event(
                            &tx,
                            &on_event,
                            RunnerEvent::Log {
                                task_id,
                                entry: LogEntry {
                                    level: LogLevel::Error,
                                    text: format!("等待进程结束失败: {err}"),
                                    elapsed_secs: duration.as_secs_f32(),
                                },
                            },
                        );
                        TaskOutcome::Failed {
                            code: None,
                            duration,
                        }
                    }
                }
            };

            {
                let mut guard = active_arc.lock().unwrap_or_else(|e| e.into_inner());
                if guard.as_ref().is_some_and(|t| t.info.task_id == task_id) {
                    *guard = None;
                }
            }

            emit_event(
                &tx,
                &on_event,
                RunnerEvent::Finished {
                    task_id,
                    lab_name,
                    target,
                    outcome,
                },
            );
        });

        Ok(task_id)
    }

    /// Cancels the active task's entire process group (`SIGTERM`, then `SIGKILL` after 300ms).
    pub fn cancel_active(&mut self) -> bool {
        let guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
        let Some(task) = guard.as_ref() else {
            return false;
        };

        // Killing the loader after erase can leave the board without a boot image.
        if task.info.is_programming_flash() {
            return false;
        }

        task.cancelled.store(true, Ordering::SeqCst);
        let task_id = task.info.task_id;

        #[cfg(unix)]
        {
            let pgid = task.pgid;
            if pgid > 0 {
                let rc = unsafe { libc::killpg(pgid, libc::SIGTERM) };
                if rc != 0 {
                    let is_gone = std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
                    if !is_gone {
                        unsafe {
                            libc::kill(pgid, libc::SIGKILL);
                        }
                    }
                }

                let active_arc = Arc::clone(&self.active);
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(300));
                    let still_running = active_arc
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .as_ref()
                        .is_some_and(|t| t.info.task_id == task_id);
                    if still_running {
                        unsafe {
                            libc::kill(-pgid, libc::SIGKILL);
                        }
                    }
                });
            }
        }

        true
    }

    /// Probes the connected FPGA board in the background via `openFPGALoader -b <board> --detect`.
    pub fn probe_board(&self, board: String) {
        let tx = self.event_tx.clone();
        let on_event = Arc::clone(&self.on_event);
        std::thread::spawn(move || {
            let mut cmd = Command::new("openFPGALoader");
            cmd.args(["-b", &board, "--detect"])
                .env("PATH", enhanced_path())
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());

            let status = match cmd.output() {
                Ok(output) => {
                    let stdout = String::from_utf8_lossy(&output.stdout);
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    let combined = match (stdout.is_empty(), stderr.is_empty()) {
                        (true, true) => String::new(),
                        (false, true) => stdout.into_owned(),
                        (true, false) => stderr.into_owned(),
                        (false, false) => format!("{stdout}\n{stderr}"),
                    };
                    crate::workspace::parse_detect_output(&combined, output.status.success())
                }
                Err(err) => BoardStatus::Offline {
                    reason: format!("无法启动 openFPGALoader: {err}"),
                },
            };

            emit_event(&tx, &on_event, RunnerEvent::BoardProbed(status));
        });
    }

    /// Opens `path` in macOS Finder without blocking the UI thread.
    pub fn open_in_finder(path: &Path) {
        let mut cmd = Command::new("open");
        cmd.arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Ok(mut child) = cmd.spawn() {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
    }
}

fn emit_event(
    tx: &Sender<RunnerEvent>,
    on_event: &Arc<dyn Fn() + Send + Sync>,
    event: RunnerEvent,
) {
    let _ = tx.send(event);
    on_event();
}

fn spawn_log_reader<R: Read + Send + 'static>(
    reader: R,
    task_id: u64,
    started_at: Instant,
    tx: Sender<RunnerEvent>,
    on_event: Arc<dyn Fn() + Send + Sync>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut buf_reader = BufReader::new(reader);
        let mut buf = Vec::with_capacity(256);

        loop {
            buf.clear();
            match buf_reader.read_until(b'\n', &mut buf) {
                Ok(0) => break,
                Ok(_) => {
                    while matches!(buf.last(), Some(b'\n' | b'\r')) {
                        buf.pop();
                    }
                    let raw = String::from_utf8_lossy(&buf);
                    let text = strip_ansi(&raw);
                    let level = classify_log_line(&text);
                    let elapsed_secs = started_at.elapsed().as_secs_f32();
                    emit_event(
                        &tx,
                        &on_event,
                        RunnerEvent::Log {
                            task_id,
                            entry: LogEntry {
                                level,
                                text,
                                elapsed_secs,
                            },
                        },
                    );
                }
                Err(_) => break,
            }
        }
    })
}

fn enhanced_path() -> OsString {
    let existing = std::env::var_os("PATH").unwrap_or_default();
    let mut paths: Vec<PathBuf> = std::env::split_paths(&existing)
        .filter(|p| !p.as_os_str().is_empty())
        .collect();

    for dir in ["/opt/homebrew/bin", "/usr/local/bin"] {
        let candidate = PathBuf::from(dir);
        if !paths.contains(&candidate) {
            paths.push(candidate);
        }
    }

    std::env::join_paths(paths).unwrap_or(existing)
}

/// Strips ANSI CSI/OSC/escape sequences without altering UTF-8 text.
pub fn strip_ansi(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let mut last = 0;

    while i < bytes.len() {
        if bytes[i] == 0x1b {
            out.push_str(&input[last..i]);
            i += 1;
            if i < bytes.len() {
                match bytes[i] {
                    // CSI: ESC [ <params/intermediates 0x20..=0x3F>* <final 0x40..=0x7E>
                    b'[' => {
                        i += 1;
                        while i < bytes.len() && (0x20..=0x3F).contains(&bytes[i]) {
                            i += 1;
                        }
                        if i < bytes.len() && (0x40..=0x7E).contains(&bytes[i]) {
                            i += 1;
                        }
                    }
                    // OSC: ESC ] ... (BEL or ST)
                    b']' => {
                        i += 1;
                        while i < bytes.len() {
                            if bytes[i] == 0x07 {
                                i += 1;
                                break;
                            }
                            if bytes[i] == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                                i += 2;
                                break;
                            }
                            i += 1;
                        }
                    }
                    // Charset selection: ESC ( X, ESC ) X, etc.
                    b'(' | b')' | b'*' | b'+' => {
                        i += 1;
                        if i < bytes.len() && bytes[i] < 0x80 {
                            i += 1;
                        }
                    }
                    // Other two-byte ASCII ESC sequence
                    b if b < 0x80 => {
                        i += 1;
                    }
                    _ => {}
                }
            }
            last = i;
        } else {
            i += 1;
        }
    }

    if last < input.len() {
        out.push_str(&input[last..]);
    }
    out
}

/// Classifies a cleaned log line into a semantic [`LogLevel`].
pub fn classify_log_line(line: &str) -> LogLevel {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return LogLevel::Info;
    }

    let lower = trimmed.to_ascii_lowercase();

    // Check success patterns first so phrases like "No CRC error" or "0 errors"
    // are not misclassified as errors.
    if lower == "pass"
        || lower.contains("no crc error")
        || lower.contains("no id error")
        || contains_zero_errors(&lower)
        || lower.contains("pass:")
        || lower.contains("[pass]")
        || lower.contains("all tests passed")
    {
        return LogLevel::Pass;
    }

    if lower.contains("error")
        || lower.contains("fail")
        || lower.contains("fatal")
        || lower.contains("timing violation")
        || lower.contains("cannot ")
        || lower.contains("no such file")
        || lower.contains("*** [")
    {
        return LogLevel::Error;
    }

    if lower.contains("warning")
        || lower.contains("%warning")
        || lower.contains("warn:")
        || lower.contains("deprecated")
    {
        return LogLevel::Warn;
    }

    const STAGE_PREFIXES: [&str; 11] = [
        "[iverilog]",
        "==",
        "---",
        ">>>",
        "info:",
        "yosys",
        "nextpnr",
        "openfpgaloader",
        "verilator",
        "fasm2frames",
        "xc7frames2bit",
    ];
    if STAGE_PREFIXES
        .iter()
        .any(|prefix| lower.starts_with(prefix))
    {
        return LogLevel::Stage;
    }

    LogLevel::Info
}

fn contains_zero_errors(lower: &str) -> bool {
    let needle = "0 errors";
    let mut search_start = 0;
    while let Some(rel_idx) = lower[search_start..].find(needle) {
        let idx = search_start + rel_idx;
        let preceded_by_digit = idx > 0 && lower.as_bytes()[idx - 1].is_ascii_digit();
        if !preceded_by_digit {
            return true;
        }
        search_start = idx + needle.len();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc;

    #[test]
    fn strip_ansi_preserves_utf8_chinese_and_removes_csi() {
        let colored = "\x1b[32mPASS\x1b[0m: \x1b[1;34m测试通过\x1b[m — 完成\x1b[K";
        assert_eq!(strip_ansi(colored), "PASS: 测试通过 — 完成");
        assert_eq!(strip_ansi("纯中文日志没有转义码"), "纯中文日志没有转义码");
    }

    #[test]
    fn classify_log_line_handles_pass_error_warn_and_stage() {
        assert_eq!(classify_log_line("No CRC error"), LogLevel::Pass);
        assert_eq!(classify_log_line("Done=1, EOS=1, No ID error"), LogLevel::Pass);
        assert_eq!(classify_log_line("PASS: 0 errors"), LogLevel::Pass);
        assert_eq!(classify_log_line("[PASS] test_counter"), LogLevel::Pass);
        assert_eq!(classify_log_line("All tests passed"), LogLevel::Pass);
        assert_eq!(classify_log_line("pass"), LogLevel::Pass);

        assert_eq!(classify_log_line("ERROR: 10 errors found"), LogLevel::Error);
        assert_eq!(classify_log_line("10 errors found"), LogLevel::Error);
        assert_eq!(
            classify_log_line("make: *** [Makefile:20: build/sim.vvp] Error 1"),
            LogLevel::Error
        );
        assert_eq!(classify_log_line("Timing violation on clk"), LogLevel::Error);

        assert_eq!(
            classify_log_line("%Warning-WIDTH: rtl/top.v:12: Operator ADD expects 4 bits"),
            LogLevel::Warn
        );
        assert_eq!(classify_log_line("Warn: deprecated constraint"), LogLevel::Warn);

        assert_eq!(classify_log_line("[iverilog] compiling tb/tb.sv"), LogLevel::Stage);
        assert_eq!(classify_log_line("=== Synthesis ==="), LogLevel::Stage);
        assert_eq!(classify_log_line("--- Bitstream ---"), LogLevel::Stage);
        assert_eq!(classify_log_line(">>> Running vvp"), LogLevel::Stage);
        assert_eq!(classify_log_line("Info: Max frequency 125.0 MHz"), LogLevel::Stage);
        assert_eq!(classify_log_line("yosys -q -p 'synth_xilinx'"), LogLevel::Stage);
        assert_eq!(classify_log_line("nextpnr-xilinx --chipdb ..."), LogLevel::Stage);
        assert_eq!(classify_log_line("openFPGALoader -b nexys_a7_100"), LogLevel::Stage);
        assert_eq!(classify_log_line("verilator --lint-only -Wall"), LogLevel::Stage);
        assert_eq!(classify_log_line("fasm2frames --part ..."), LogLevel::Stage);
        assert_eq!(classify_log_line("xc7frames2bit --frm_file ..."), LogLevel::Stage);

        assert_eq!(classify_log_line("counter value = 42"), LogLevel::Info);
    }

    #[test]
    fn run_shell_command_streams_logs_and_reports_success_and_failure() {
        let (tx, rx) = mpsc::channel();
        let notifications = Arc::new(AtomicUsize::new(0));
        let notif_clone = Arc::clone(&notifications);
        let mut runner = TaskRunner::new(
            tx,
            Arc::new(move || {
                notif_clone.fetch_add(1, Ordering::SeqCst);
            }),
        );

        let work_dir = std::env::temp_dir();
        let task_id = runner
            .run_shell_command(
                "board_test".into(),
                work_dir.clone(),
                "sim".into(),
                "printf '\\033[32mPASS: 0 errors\\033[0m\\n'; echo 'stderr line' >&2",
            )
            .expect("spawn ok");

        let mut logs = Vec::new();
        let mut outcome = None;
        for _ in 0..16 {
            let ev = rx.recv_timeout(Duration::from_secs(5)).expect("event");
            match ev {
                RunnerEvent::Log { task_id: id, entry } => {
                    assert_eq!(id, task_id);
                    logs.push(entry);
                }
                RunnerEvent::Finished {
                    task_id: id,
                    outcome: out,
                    ..
                } => {
                    assert_eq!(id, task_id);
                    outcome = Some(out);
                    break;
                }
                RunnerEvent::BoardProbed(_) => {}
            }
        }

        assert!(matches!(outcome, Some(TaskOutcome::Success { .. })));
        assert!(!runner.is_busy());
        assert!(logs.iter().any(|l| l.text == "PASS: 0 errors" && l.level == LogLevel::Pass));
        assert!(logs.iter().any(|l| l.text == "stderr line"));
        assert!(notifications.load(Ordering::SeqCst) >= 3);

        // Second run fails with exit code 7.
        let fail_id = runner
            .run_shell_command("board_test".into(), work_dir, "lint".into(), "exit 7")
            .expect("spawn fail cmd");
        let mut fail_outcome = None;
        while let Ok(ev) = rx.recv_timeout(Duration::from_secs(5)) {
            if let RunnerEvent::Finished {
                task_id: id,
                outcome: out,
                ..
            } = ev
            {
                assert_eq!(id, fail_id);
                fail_outcome = Some(out);
                break;
            }
        }
        assert!(matches!(
            fail_outcome,
            Some(TaskOutcome::Failed { code: Some(7), .. })
        ));
    }

    #[test]
    fn cancel_does_not_interrupt_qspi_programming() {
        let (tx, rx) = mpsc::channel();
        let mut runner = TaskRunner::new(tx, Arc::new(|| {}));
        runner
            .run_shell_command(
                "adder".into(),
                std::env::temp_dir(),
                "flash-qspi".into(),
                "sleep 0.1",
            )
            .unwrap();
        assert!(!runner.cancel_active());
        assert!(matches!(
            rx.recv_timeout(Duration::from_secs(5)),
            Ok(RunnerEvent::Finished {
                outcome: TaskOutcome::Success { .. },
                ..
            })
        ));
    }

    #[test]
    fn cancel_active_terminates_long_running_process_promptly() {
        let (tx, rx) = mpsc::channel();
        let mut runner = TaskRunner::new(tx, Arc::new(|| {}));

        let task_id = runner
            .run_shell_command(
                "board_test".into(),
                std::env::temp_dir(),
                "bit".into(),
                "sleep 30",
            )
            .expect("spawn sleep");

        assert!(runner.is_busy());
        assert_eq!(runner.active_task().map(|a| a.task_id), Some(task_id));

        // Reject concurrent run while busy.
        assert!(runner
            .run_shell_command("board_test".into(), std::env::temp_dir(), "sim".into(), "true")
            .is_err());

        assert!(runner.cancel_active());

        let outcome = loop {
            match rx.recv_timeout(Duration::from_secs(5)) {
                Ok(RunnerEvent::Finished {
                    task_id: id,
                    outcome,
                    ..
                }) => {
                    assert_eq!(id, task_id);
                    break outcome;
                }
                Ok(_) => continue,
                Err(err) => panic!("timed out waiting for cancellation: {err}"),
            }
        };

        match outcome {
            TaskOutcome::Cancelled { duration } => {
                assert!(duration < Duration::from_secs(5));
            }
            other => panic!("expected Cancelled, got {other:?}"),
        }
        assert!(!runner.is_busy());
    }
}
