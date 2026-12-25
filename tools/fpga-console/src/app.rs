use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Duration;

use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Id, Key, Layout,
    Margin, Modifiers, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui,
    Vec2,
};

use crate::code_viewer::{CodeViewerAction, CodeViewerState};
use crate::models::{
    BoardStatus, CoreAction, LabInfo, LogEntry, LogFilter, LogLevel, MakeTarget, RunnerEvent,
    TargetSafety, TaskOutcome,
};
use crate::motion::{lerp_color, with_alpha, MotionTracker, Spring1D};
use crate::runner::{ActiveTaskInfo, TaskRunner};
use crate::theme::{font_medium, log_level_color, PALETTE};
use crate::widgets::{
    action_button, animated_progress_bar, chip_button, confirm_modal, metric_card,
    segmented_control, status_badge, status_dot, ActionButtonConfig, ButtonTone,
};
use crate::workspace::{
    create_lab, format_relative_time, parse_log_file_reference, refresh_lab, scan_labs,
    validate_lab_name,
};

const MAX_LOG_LINES: usize = 20_000;
const BOARD_NAME: &str = "nexys_a7_100";

/// Active central workspace view mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainView {
    Console,
    Code,
}

impl MainView {
    pub fn label(self) -> &'static str {
        match self {
            MainView::Console => "控制台",
            MainView::Code => "工程代码",
        }
    }
}

#[derive(Debug, Clone)]
struct PendingConfirm {
    lab_name: String,
    lab_dir: PathBuf,
    target: String,
    title: String,
    body: String,
    confirm_label: String,
    danger: bool,
}

#[derive(Default)]
struct NewLab {
    name: String,
    error: Option<String>,
    focused: bool,
}

#[derive(Debug, Clone)]
struct ToastMessage {
    text: String,
    color: Color32,
    expires_at: f64,
    alpha: f32,
}

pub struct FpgaConsoleApp {
    workspace_root: PathBuf,
    labs: Vec<LabInfo>,
    selected_lab: usize,
    board_status: BoardStatus,
    main_view: MainView,
    code_viewer: CodeViewerState,

    runner: TaskRunner,
    event_rx: Receiver<RunnerEvent>,

    logs: Vec<LogEntry>,
    log_filter: LogFilter,
    log_search: String,
    auto_scroll: bool,

    new_lab: Option<NewLab>,
    reveal_selection: bool,
    pending_confirm: Option<PendingConfirm>,
    confirm_anim: f32,

    motion: MotionTracker,
    sidebar_spring: Spring1D,
    view_spring: Spring1D,
    filter_spring: Spring1D,
    metric_springs: HashMap<String, Spring1D>,
    toast: Option<ToastMessage>,

    screenshot_target: Option<PathBuf>,
    screenshot_frame_countdown: u32,
    screenshot_requested: bool,
}

impl FpgaConsoleApp {
    pub fn new(workspace_root: PathBuf, ctx: egui::Context) -> Self {
        let (event_tx, event_rx) = mpsc::channel();
        let repaint_ctx = ctx.clone();
        let runner = TaskRunner::new(
            event_tx,
            Arc::new(move || {
                repaint_ctx.request_repaint();
            }),
        );

        let labs = scan_labs(&workspace_root);
        let mut code_viewer = CodeViewerState::new();
        if let Some(first) = labs.first() {
            code_viewer.load_lab(&first.path);
        }

        Self {
            workspace_root,
            labs,
            selected_lab: 0,
            board_status: BoardStatus::Unknown,
            main_view: MainView::Console,
            code_viewer,
            runner,
            event_rx,
            logs: Vec::with_capacity(512),
            log_filter: LogFilter::All,
            log_search: String::new(),
            auto_scroll: true,
            new_lab: None,
            reveal_selection: false,
            pending_confirm: None,
            confirm_anim: 0.0,
            motion: MotionTracker::new(),
            sidebar_spring: Spring1D::snappy(0.0),
            view_spring: Spring1D::snappy(0.0),
            filter_spring: Spring1D::snappy(0.0),
            metric_springs: HashMap::new(),
            toast: None,
            screenshot_target: None,
            screenshot_frame_countdown: 0,
            screenshot_requested: false,
        }
    }

    pub fn select_lab_by_name(&mut self, name: &str) {
        if let Some(idx) = self.labs.iter().position(|l| l.name == name) {
            self.selected_lab = idx;
            self.sidebar_spring.snap(idx as f32);
            let path = self.labs[idx].path.clone();
            self.code_viewer.load_lab(&path);
        }
    }

    pub fn set_main_view(&mut self, view: MainView) {
        self.main_view = view;
        let idx = match view {
            MainView::Console => 0.0,
            MainView::Code => 1.0,
        };
        self.view_spring.snap(idx);
    }

    pub fn open_code_file(&mut self, rel_path: &str, line_1based: Option<usize>) {
        self.main_view = MainView::Code;
        if !self.code_viewer.open_file(rel_path, line_1based) {
            self.push_toast(format!("未在当前工程中找到 `{rel_path}`"), PALETTE.warn);
        }
    }

    pub fn enable_auto_screenshot(&mut self, path: PathBuf) {
        self.screenshot_target = Some(path);
        self.screenshot_frame_countdown = 12;
        self.screenshot_requested = false;
    }

    fn handle_auto_screenshot(&mut self, ctx: &egui::Context) {
        let Some(ref target_path) = self.screenshot_target else {
            return;
        };

        // Check if egui delivered the framebuffer screenshot event.
        let captured = ctx.input(|i| {
            i.events.iter().find_map(|ev| {
                if let egui::Event::Screenshot { image, .. } = ev {
                    Some(Arc::clone(image))
                } else {
                    None
                }
            })
        });

        if let Some(color_img) = captured {
            let [w, h] = color_img.size;
            let raw: Vec<u8> = color_img
                .pixels
                .iter()
                .flat_map(|c| c.to_srgba_unmultiplied())
                .collect();
            if let Some(parent) = target_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Err(err) = image::save_buffer(
                target_path,
                &raw,
                w as u32,
                h as u32,
                image::ColorType::Rgba8,
            ) {
                eprintln!("screenshot save failed: {err}");
            }
            self.screenshot_target = None;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        if !self.screenshot_requested {
            if self.screenshot_frame_countdown == 0 {
                self.screenshot_requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                    egui::UserData::default(),
                ));
            } else {
                self.screenshot_frame_countdown -= 1;
            }
        }
        ctx.request_repaint();
    }

    fn current_lab(&self) -> Option<&LabInfo> {
        self.labs.get(self.selected_lab)
    }

    fn push_toast(&mut self, text: impl Into<String>, color: Color32) {
        self.toast = Some(ToastMessage {
            text: text.into(),
            color,
            expires_at: self.motion.time + 2.6,
            alpha: 0.0,
        });
        self.motion.mark_active();
    }

    fn reload_workspace(&mut self, new_root: Option<PathBuf>) {
        let prev_name = self.current_lab().map(|l| l.name.clone());
        if let Some(root) = new_root {
            self.workspace_root = root;
        }
        self.labs = scan_labs(&self.workspace_root);

        if let Some(name) = prev_name {
            if let Some(idx) = self.labs.iter().position(|l| l.name == name) {
                self.selected_lab = idx;
            } else {
                self.selected_lab = 0;
            }
        } else {
            self.selected_lab = 0;
        }
        self.sidebar_spring.snap(self.selected_lab as f32);
        if let Some(lab) = self.labs.get(self.selected_lab) {
            let path = lab.path.clone();
            self.code_viewer.load_lab(&path);
        }
    }

    fn trigger_board_probe(&mut self) {
        if self.runner.is_busy() {
            self.push_toast("任务运行中，暂不抢占 JTAG 探测", PALETTE.warn);
            return;
        }
        self.board_status = BoardStatus::Probing;
        self.runner.probe_board(BOARD_NAME.to_owned());
        self.motion.mark_active();
    }

    fn request_target(&mut self, target: &MakeTarget) {
        let Some(lab) = self.current_lab() else {
            return;
        };
        let lab_name = lab.name.clone();
        let lab_dir = lab.path.clone();

        match target.safety {
            TargetSafety::Dangerous => {
                self.confirm_anim = 0.0;
                self.pending_confirm = Some(PendingConfirm {
                    lab_name: lab_name.clone(),
                    lab_dir,
                    target: target.name.clone(),
                    title: format!("将「{lab_name}」固化到 QSPI Flash？"),
                    body: format!(
                        "执行 make {} 将覆盖板上原有的启动程序。\n请确认 JP1 已设为 QSPI，断电重启后将加载此实验。\n操作期间请勿断电、拔线或按 PROG。",
                        target.name
                    ),
                    confirm_label: "确认固化".to_owned(),
                    danger: true,
                });
                self.motion.mark_active();
            }
            TargetSafety::ConfirmRecommended => {
                self.confirm_anim = 0.0;
                self.pending_confirm = Some(PendingConfirm {
                    lab_name: lab_name.clone(),
                    lab_dir,
                    target: target.name.clone(),
                    title: format!("清理 `{lab_name}` 构建产物？"),
                    body: "将执行 `make clean` 删除该实验的 `build/` 目录（包含 .bit、报告与仿真波形），源码不受影响。".to_owned(),
                    confirm_label: "确认清理".to_owned(),
                    danger: false,
                });
                self.motion.mark_active();
            }
            TargetSafety::Normal => {
                self.start_make_task(lab_name, lab_dir, target.name.clone());
            }
        }
    }

    fn start_make_task(&mut self, lab_name: String, lab_dir: PathBuf, target: String) {
        self.logs.clear();
        self.logs.push(LogEntry {
            level: LogLevel::Stage,
            text: format!(">>> [{lab_name}] make {target}"),
            elapsed_secs: 0.0,
        });
        self.auto_scroll = true;

        match self.runner.run_make(lab_name.clone(), lab_dir, target.clone()) {
            Ok(_) => {
                self.motion.mark_active();
            }
            Err(err) => {
                self.logs.push(LogEntry {
                    level: LogLevel::Error,
                    text: err.clone(),
                    elapsed_secs: 0.0,
                });
                self.push_toast(err, PALETTE.danger);
            }
        }
    }

    fn drain_runner_events(&mut self) {
        while let Ok(event) = self.event_rx.try_recv() {
            match event {
                RunnerEvent::Log { entry, .. } => {
                    if self.logs.len() >= MAX_LOG_LINES {
                        self.logs.drain(0..2000);
                    }
                    self.logs.push(entry);
                }
                RunnerEvent::Finished {
                    lab_name,
                    target,
                    outcome,
                    ..
                } => {
                    let (summary_level, summary_text, toast_color) = match &outcome {
                        TaskOutcome::Success { duration } => (
                            LogLevel::Pass,
                            format!(
                                ">>> [{lab_name}] make {target} 完成（用时 {}）",
                                format_duration(*duration)
                            ),
                            PALETTE.success,
                        ),
                        TaskOutcome::Failed { code, duration } => (
                            LogLevel::Error,
                            format!(
                                ">>> [{lab_name}] make {target} 失败（退出码 {}，用时 {}）",
                                code.map_or_else(|| "未知".to_owned(), |c| c.to_string()),
                                format_duration(*duration)
                            ),
                            PALETTE.danger,
                        ),
                        TaskOutcome::Cancelled { duration } => (
                            LogLevel::Warn,
                            format!(
                                ">>> [{lab_name}] make {target} 已中止（用时 {}）",
                                format_duration(*duration)
                            ),
                            PALETTE.warn,
                        ),
                    };

                    self.logs.push(LogEntry {
                        level: summary_level,
                        text: summary_text,
                        elapsed_secs: match outcome {
                            TaskOutcome::Success { duration }
                            | TaskOutcome::Failed { duration, .. }
                            | TaskOutcome::Cancelled { duration } => duration.as_secs_f32(),
                        },
                    });

                    if let Some(lab) = self.labs.iter_mut().find(|l| l.name == lab_name) {
                        lab.last_outcome = Some(outcome.clone());
                        refresh_lab(lab);
                    }

                    let toast_msg = match outcome {
                        TaskOutcome::Success { .. } => format!("{lab_name} · {target} 完成"),
                        TaskOutcome::Failed { .. } => format!("{lab_name} · {target} 失败"),
                        TaskOutcome::Cancelled { .. } => format!("已中止 {target}"),
                    };
                    self.push_toast(toast_msg, toast_color);
                }
                RunnerEvent::BoardProbed(status) => {
                    self.board_status = status;
                }
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.pending_confirm.is_some() || self.new_lab.is_some() {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::N)) {
            if self.runner.is_busy() {
                self.push_toast("请等待当前任务结束后再新建工程", PALETTE.warn);
            } else {
                self.new_lab = Some(NewLab::default());
            }
            return;
        }

        // Global view & search shortcuts work even while an input box has focus.
        let mut toggle_code_view = false;
        let mut focus_code_search = false;
        ctx.input(|i| {
            let cmd = i.modifiers.matches_logically(Modifiers::COMMAND);
            if cmd && i.key_pressed(Key::E) {
                toggle_code_view = true;
            } else if cmd && i.key_pressed(Key::F) && self.main_view == MainView::Code {
                focus_code_search = true;
            }
        });

        if toggle_code_view {
            self.main_view = match self.main_view {
                MainView::Console => MainView::Code,
                MainView::Code => MainView::Console,
            };
            return;
        }
        if focus_code_search {
            self.code_viewer.focus_search();
            return;
        }

        if ctx.wants_keyboard_input() {
            return;
        }

        let mut triggered_core: Option<CoreAction> = None;
        let mut do_refresh = false;
        let mut do_cancel = false;

        ctx.input(|i| {
            let cmd = i.modifiers.matches_logically(Modifiers::COMMAND);
            if cmd {
                if i.key_pressed(Key::Num1) {
                    triggered_core = Some(CoreAction::Lint);
                } else if i.key_pressed(Key::Num2) {
                    triggered_core = Some(CoreAction::Sim);
                } else if i.key_pressed(Key::Num3) {
                    triggered_core = Some(CoreAction::Wave);
                } else if i.key_pressed(Key::Num4) {
                    triggered_core = Some(CoreAction::Bit);
                } else if i.key_pressed(Key::Num5) {
                    triggered_core = Some(CoreAction::Flash);
                } else if i.key_pressed(Key::R) {
                    do_refresh = true;
                }
            } else if i.key_pressed(Key::Escape) && self.runner.is_busy() {
                do_cancel = true;
            }
        });

        if do_cancel {
            self.runner.cancel_active();
        } else if do_refresh {
            self.reload_workspace(None);
            self.trigger_board_probe();
            self.push_toast("已刷新实验列表与板卡状态", PALETTE.accent);
        } else if let Some(core) = triggered_core {
            if !self.runner.is_busy() {
                if let Some(target) = self
                    .current_lab()
                    .and_then(|l| l.targets.iter().find(|t| t.core == Some(core)).cloned())
                {
                    self.request_target(&target);
                }
            }
        }
    }

    fn animated_metric(&mut self, key: &str, target: f32) -> f32 {
        let spring = self
            .metric_springs
            .entry(key.to_owned())
            .or_insert_with(|| Spring1D::gentle(target));
        spring.set_target(target);
        self.motion.step_spring(spring)
    }

    fn render_sidebar(&mut self, ctx: &egui::Context, active_task: Option<&ActiveTaskInfo>) {
        let frame = Frame::default()
            .fill(PALETTE.bg_sidebar)
            .stroke(Stroke::new(1.0_f32, PALETTE.stroke_subtle))
            .inner_margin(Margin::symmetric(14, 14));

        egui::SidePanel::left("fpga_sidebar")
            .exact_width(236.0)
            .resizable(false)
            .frame(frame)
            .show(ctx, |ui| {
                // Brand + workspace header.
                ui.horizontal(|ui| {
                    let (dot_rect, _) =
                        ui.allocate_exact_size(Vec2::new(12.0, 16.0), Sense::hover());
                    status_dot(
                        ui.painter(),
                        dot_rect.center(),
                        PALETTE.accent,
                        active_task.is_some(),
                        &mut self.motion,
                    );
                    ui.label(
                        RichText::new("FPGA Console")
                            .font(font_medium(15.0))
                            .color(PALETTE.text_primary),
                    );
                });

                ui.add_space(4.0);
                let ws_name = self
                    .workspace_root
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("workspace");
                ui.add(
                    egui::Label::new(
                        RichText::new(ws_name)
                            .font(FontId::new(11.5, FontFamily::Proportional))
                            .color(PALETTE.text_muted),
                    )
                    .truncate(),
                )
                .on_hover_text(self.workspace_root.display().to_string());

                ui.add_space(8.0);
                let avail_w = ui.available_width();
                let gap = 8.0;
                let left_w = ((avail_w - gap) * 0.62).floor();
                let right_w = (avail_w - gap - left_w).max(52.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    if action_button(
                        ui,
                        "switch_workspace",
                        ActionButtonConfig {
                            label: "切换目录",
                            subtitle: None,
                            tone: ButtonTone::Secondary,
                            enabled: !self.runner.is_busy(),
                            running: false,
                            min_size: Vec2::new(left_w, 28.0),
                        },
                        &mut self.motion,
                    )
                    .clicked()
                    {
                        if let Some(dir) = rfd::FileDialog::new()
                            .set_directory(&self.workspace_root)
                            .pick_folder()
                        {
                            self.reload_workspace(Some(dir));
                            self.push_toast("已切换工作区目录", PALETTE.accent);
                        }
                    }

                    if action_button(
                        ui,
                        "refresh_labs",
                        ActionButtonConfig {
                            label: "刷新",
                            subtitle: None,
                            tone: ButtonTone::Secondary,
                            enabled: true,
                            running: false,
                            min_size: Vec2::new(right_w, 28.0),
                        },
                        &mut self.motion,
                    )
                    .clicked()
                    {
                        self.reload_workspace(None);
                        self.push_toast("实验列表已刷新", PALETTE.accent);
                    }
                });

                ui.add_space(16.0);

                // Section header.
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("实验工程 · {}", self.labs.len()))
                            .font(font_medium(11.5))
                            .color(PALETTE.text_muted),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if action_button(
                            ui,
                            "new_lab",
                            ActionButtonConfig {
                                label: "+ 新建工程",
                                subtitle: None,
                                tone: ButtonTone::Primary,
                                enabled: active_task.is_none() && self.pending_confirm.is_none(),
                                running: false,
                                min_size: Vec2::new(88.0, 28.0),
                            },
                            &mut self.motion,
                        )
                        .on_hover_text("新建工程 (⌘N)")
                        .clicked()
                        {
                            self.new_lab = Some(NewLab::default());
                        }
                    });
                });
                ui.add_space(6.0);

                // Allocate an exact middle slot for the lab list so the board card and motion
                // toggle always sit cleanly pinned at the bottom in normal top-down layout.
                let footer_h = 210.0;
                let list_height = (ui.available_height() - footer_h).max(80.0);
                let list_width = ui.available_width();

                ui.allocate_ui_with_layout(
                    Vec2::new(list_width, list_height),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ScrollArea::vertical()
                            .id_salt("labs_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                self.render_lab_list(ui, active_task);
                            });
                    },
                );

                ui.add_space(8.0);
                self.render_board_card(ui);
                ui.add_space(8.0);

                let label = if self.motion.reduced_motion {
                    "动效：精简"
                } else {
                    "动效：完整"
                };
                if action_button(
                    ui,
                    "toggle_motion",
                    ActionButtonConfig {
                        label,
                        subtitle: None,
                        tone: ButtonTone::Subtle,
                        enabled: true,
                        running: false,
                        min_size: Vec2::new(ui.available_width(), 26.0),
                    },
                    &mut self.motion,
                )
                .clicked()
                {
                    self.motion.reduced_motion = !self.motion.reduced_motion;
                }
            });
    }

    fn render_lab_list(&mut self, ui: &mut Ui, active_task: Option<&ActiveTaskInfo>) {
        if self.labs.is_empty() {
            Frame::default()
                .fill(PALETTE.bg_card)
                .stroke(Stroke::new(1.0_f32, PALETTE.stroke_subtle))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("当前工作区暂无实验工程")
                            .font(FontId::new(12.0, FontFamily::Proportional))
                            .color(PALETTE.text_secondary),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("点击「新建工程」开始，或切换到已有工作区。")
                            .font(FontId::new(11.0, FontFamily::Proportional))
                            .color(PALETTE.text_muted),
                    );
                });
            return;
        }

        let row_h = 40.0;
        let row_gap = 4.0;
        let stride = row_h + row_gap;
        let total_h = self.labs.len() as f32 * stride - row_gap;
        let width = ui.available_width();

        let (list_rect, _) = ui.allocate_exact_size(Vec2::new(width, total_h), Sense::hover());

        self.sidebar_spring.set_target(self.selected_lab as f32);
        let animated_idx = self
            .motion
            .step_spring(&mut self.sidebar_spring)
            .clamp(0.0, (self.labs.len().saturating_sub(1)) as f32);

        // Paint the spring-animated sliding active pill underneath the rows.
        let pill_rect = Rect::from_min_size(
            Pos2::new(list_rect.left(), list_rect.top() + animated_idx * stride),
            Vec2::new(width, row_h),
        );
        if self.reveal_selection {
            ui.scroll_to_rect(pill_rect, None);
            self.reveal_selection = false;
        }
        let painter = ui.painter();
        painter.rect_filled(
            pill_rect,
            CornerRadius::same(8),
            Color32::from_rgb(0x1E, 0x26, 0x36),
        );
        painter.rect_stroke(
            pill_rect,
            CornerRadius::same(8),
            Stroke::new(1.0_f32, with_alpha(PALETTE.accent, 84)),
            StrokeKind::Inside,
        );
        // Glowing left accent indicator bar.
        let bar_rect = Rect::from_min_size(
            Pos2::new(pill_rect.left() + 3.0, pill_rect.top() + 9.0),
            Vec2::new(3.0, row_h - 18.0),
        );
        painter.rect_filled(bar_rect, CornerRadius::same(2), PALETTE.accent);

        let mut newly_selected: Option<usize> = None;

        for (idx, lab) in self.labs.iter().enumerate() {
            let row_rect = Rect::from_min_size(
                Pos2::new(list_rect.left(), list_rect.top() + idx as f32 * stride),
                Vec2::new(width, row_h),
            );
            let resp = ui.interact(row_rect, Id::new(("lab_nav_row", idx)), Sense::click());
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                if idx != self.selected_lab {
                    ui.painter().rect_filled(
                        row_rect,
                        CornerRadius::same(8),
                        Color32::from_rgba_unmultiplied(255, 255, 255, 10),
                    );
                }
            }
            if resp.clicked() {
                newly_selected = Some(idx);
            }

            let is_running_here = active_task.is_some_and(|t| t.lab_name == lab.name);
            let dot_color = if is_running_here {
                PALETTE.accent
            } else {
                match &lab.last_outcome {
                    Some(TaskOutcome::Success { .. }) => PALETTE.success,
                    Some(TaskOutcome::Failed { .. }) => PALETTE.danger,
                    Some(TaskOutcome::Cancelled { .. }) => PALETTE.warn,
                    None => {
                        if lab.bit_exists {
                            with_alpha(PALETTE.success, 170)
                        } else {
                            PALETTE.text_muted
                        }
                    }
                }
            };

            let dot_center = Pos2::new(row_rect.left() + 18.0, row_rect.center().y);
            status_dot(
                ui.painter(),
                dot_center,
                dot_color,
                is_running_here,
                &mut self.motion,
            );

            let proximity = (1.0 - (animated_idx - idx as f32).abs()).clamp(0.0, 1.0);
            let name_color = lerp_color(PALETTE.text_secondary, PALETTE.text_primary, proximity);
            let name_right_limit = if lab.bit_exists {
                row_rect.right() - 44.0
            } else {
                row_rect.right() - 10.0
            };
            let name_clip = Rect::from_min_max(
                Pos2::new(row_rect.left() + 30.0, row_rect.top()),
                Pos2::new(name_right_limit.max(row_rect.left() + 40.0), row_rect.bottom()),
            );
            ui.painter().with_clip_rect(name_clip).text(
                Pos2::new(row_rect.left() + 32.0, row_rect.center().y),
                Align2::LEFT_CENTER,
                &lab.name,
                font_medium(13.0),
                name_color,
            );

            // Right-side compact BIT pill when a bitstream artifact is present.
            if lab.bit_exists {
                let badge_rect = Rect::from_center_size(
                    Pos2::new(row_rect.right() - 22.0, row_rect.center().y),
                    Vec2::new(30.0, 17.0),
                );
                ui.painter().rect_filled(
                    badge_rect,
                    CornerRadius::same(5),
                    with_alpha(PALETTE.success, 26),
                );
                ui.painter().text(
                    badge_rect.center(),
                    Align2::CENTER_CENTER,
                    "BIT",
                    FontId::new(9.5, FontFamily::Monospace),
                    PALETTE.success,
                );
            }
        }

        if let Some(idx) = newly_selected {
            self.selected_lab = idx;
            if let Some(lab) = self.labs.get_mut(idx) {
                refresh_lab(lab);
                let path = lab.path.clone();
                self.code_viewer.load_lab(&path);
            }
        }
    }

    fn render_board_card(&mut self, ui: &mut Ui) {
        let (dot_color, breathing, status_label, summary_text, full_detail) =
            match &self.board_status {
                BoardStatus::Unknown => (
                    PALETTE.text_muted,
                    false,
                    "未检测".to_owned(),
                    "点击下方检测开发板".to_owned(),
                    None,
                ),
                BoardStatus::Probing => (
                    PALETTE.accent,
                    true,
                    "正在探测 JTAG…".to_owned(),
                    "openFPGALoader --detect".to_owned(),
                    None,
                ),
                BoardStatus::Online { model, detail, .. } => (
                    PALETTE.success,
                    true,
                    format!("在线 · {model}"),
                    detail.clone(),
                    Some(detail.clone()),
                ),
                BoardStatus::Offline { reason } => (
                    PALETTE.danger,
                    false,
                    "未连接开发板".to_owned(),
                    summarize_offline_reason(reason),
                    Some(reason.clone()),
                ),
            };

        Frame::default()
            .fill(PALETTE.bg_card)
            .stroke(Stroke::new(1.0_f32, PALETTE.stroke_subtle))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                // Explicitly reset to top-down layout because render_board_card sits inside
                // the sidebar's bottom-up container.
                ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (dot_rect, _) =
                            ui.allocate_exact_size(Vec2::new(14.0, 16.0), Sense::hover());
                        status_dot(
                            ui.painter(),
                            dot_rect.center(),
                            dot_color,
                            breathing,
                            &mut self.motion,
                        );
                        ui.label(
                            RichText::new("Nexys 4 DDR")
                                .font(font_medium(12.5))
                                .color(PALETTE.text_primary),
                        );
                    });

                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(status_label)
                            .font(FontId::new(12.0, FontFamily::Proportional))
                            .color(dot_color),
                    );
                    let detail_resp = ui.add(
                        egui::Label::new(
                            RichText::new(summary_text)
                                .font(FontId::new(11.0, FontFamily::Proportional))
                                .color(PALETTE.text_muted),
                        )
                        .truncate(),
                    );
                    if let Some(full) = full_detail {
                        detail_resp.on_hover_text(full);
                    }

                    ui.add_space(10.0);
                    if action_button(
                        ui,
                        "probe_board_btn",
                        ActionButtonConfig {
                            label: "刷新板卡检测",
                            subtitle: None,
                            tone: ButtonTone::Secondary,
                            enabled: !self.runner.is_busy()
                                && !matches!(self.board_status, BoardStatus::Probing),
                            running: matches!(self.board_status, BoardStatus::Probing),
                            min_size: Vec2::new(ui.available_width(), 28.0),
                        },
                        &mut self.motion,
                    )
                    .clicked()
                    {
                        self.trigger_board_probe();
                    }
                });
            });
    }

    fn render_main_panel(&mut self, ctx: &egui::Context, active_task: Option<&ActiveTaskInfo>) {
        let frame = Frame::default()
            .fill(PALETTE.bg_canvas)
            .inner_margin(Margin::symmetric(20, 16));

        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            let Some(lab_snapshot) = self.current_lab().cloned() else {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new("按 ⌘N 新建工程，或选择包含 labs/ 目录的工作区")
                            .font(font_medium(15.0))
                            .color(PALETTE.text_secondary),
                    );
                });
                return;
            };

            self.render_lab_header(ui, &lab_snapshot, active_task);
            ui.add_space(12.0);
            match self.main_view {
                MainView::Console => {
                    self.render_action_bar(ui, &lab_snapshot, active_task);
                    ui.add_space(14.0);
                    self.render_dashboard_cards(ui, &lab_snapshot);
                    ui.add_space(14.0);
                    self.render_log_panel(ui, ctx);
                }
                MainView::Code => {
                    if let CodeViewerAction::Toast(msg, color) =
                        self.code_viewer.show(ui, ctx, &mut self.motion)
                    {
                        self.push_toast(msg, color);
                    }
                }
            }
        });
    }

    fn render_lab_header(
        &mut self,
        ui: &mut Ui,
        lab: &LabInfo,
        active_task: Option<&ActiveTaskInfo>,
    ) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&lab.name)
                            .font(font_medium(20.0))
                            .color(PALETTE.text_primary),
                    );
                    ui.add_space(10.0);
                    let view_options = [
                        (MainView::Console, MainView::Console.label()),
                        (MainView::Code, MainView::Code.label()),
                    ];
                    segmented_control(
                        ui,
                        Id::new("main_view_seg"),
                        &view_options,
                        &mut self.main_view,
                        &mut self.view_spring,
                        &mut self.motion,
                    );
                    ui.add_space(6.0);
                    if action_button(
                        ui,
                        "open_finder",
                        ActionButtonConfig {
                            label: "在访达中打开",
                            subtitle: None,
                            tone: ButtonTone::Subtle,
                            enabled: true,
                            running: false,
                            min_size: Vec2::new(88.0, 28.0),
                        },
                        &mut self.motion,
                    )
                    .on_hover_text("快捷键 ⌘E 切换控制台 / 工程代码")
                    .clicked()
                    {
                        TaskRunner::open_in_finder(&lab.path);
                    }
                });
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(lab.path.display().to_string())
                            .font(FontId::new(11.5, FontFamily::Proportional))
                            .color(PALETTE.text_muted),
                    )
                    .truncate(),
                )
                .on_hover_text(lab.path.display().to_string());
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(task) = active_task {
                    let elapsed = format_duration(task.started_at.elapsed());
                    self.motion.mark_active();

                    Frame::default()
                        .fill(PALETTE.accent_dim)
                        .stroke(Stroke::new(1.0_f32, with_alpha(PALETTE.accent, 110)))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(Margin::symmetric(12, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (dot_rect, _) =
                                    ui.allocate_exact_size(Vec2::new(12.0, 14.0), Sense::hover());
                                status_dot(
                                    ui.painter(),
                                    dot_rect.center(),
                                    PALETTE.accent,
                                    true,
                                    &mut self.motion,
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{} · make {} · {}",
                                        task.lab_name, task.target, elapsed
                                    ))
                                    .font(font_medium(12.0))
                                    .color(Color32::WHITE),
                                );
                            });
                        });
                } else if let Some(outcome) = &lab.last_outcome {
                    let (text, color) = match outcome {
                        TaskOutcome::Success { duration } => (
                            format!("✓ 上次通过 · {}", format_duration(*duration)),
                            PALETTE.success,
                        ),
                        TaskOutcome::Failed { code, duration } => (
                            format!(
                                "✗ 失败({}) · {}",
                                code.map_or_else(|| "?".to_owned(), |c| c.to_string()),
                                format_duration(*duration)
                            ),
                            PALETTE.danger,
                        ),
                        TaskOutcome::Cancelled { duration } => (
                            format!("■ 已中止 · {}", format_duration(*duration)),
                            PALETTE.warn,
                        ),
                    };
                    Frame::default()
                        .fill(with_alpha(color, 26))
                        .stroke(Stroke::new(1.0_f32, with_alpha(color, 90)))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(Margin::symmetric(12, 5))
                        .show(ui, |ui| {
                            ui.label(RichText::new(text).font(font_medium(11.8)).color(color));
                        });
                }
            });
        });
    }

    fn render_action_bar(
        &mut self,
        ui: &mut Ui,
        lab: &LabInfo,
        active_task: Option<&ActiveTaskInfo>,
    ) {
        let is_busy = active_task.is_some();
        let mut clicked_target: Option<MakeTarget> = None;

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);

            for core in CoreAction::ALL {
                let target_opt = lab.targets.iter().find(|t| t.core == Some(core));
                let needs_board = core == CoreAction::FlashQspi
                    && !matches!(&self.board_status, BoardStatus::Online { model, .. } if model == "xc7a100");
                let is_this_running = active_task
                    .is_some_and(|t| t.lab_name == lab.name && t.target == core.make_target());

                let tone = match core {
                    CoreAction::Bit => ButtonTone::Primary,
                    CoreAction::Flash => ButtonTone::Success,
                    CoreAction::FlashQspi => ButtonTone::Danger,
                    CoreAction::Clean => ButtonTone::Subtle,
                    _ => ButtonTone::Secondary,
                };

                let resp = action_button(
                    ui,
                    ("core_btn", core.make_target()),
                    ActionButtonConfig {
                        label: core.label(),
                        subtitle: Some(core.subtitle()),
                        tone,
                        enabled: target_opt.is_some() && !is_busy && !needs_board,
                        running: is_this_running,
                        min_size: Vec2::new(92.0, 44.0),
                    },
                    &mut self.motion,
                );

                if let Some(target) = target_opt {
                    if needs_board {
                        resp.on_hover_text("请连接 Nexys 4 DDR 并刷新板卡检测");
                        continue;
                    }
                    let shortcut_hint = match core {
                        CoreAction::Lint => "快捷键 ⌘1",
                        CoreAction::Sim => "快捷键 ⌘2",
                        CoreAction::Wave => "快捷键 ⌘3",
                        CoreAction::Bit => "快捷键 ⌘4",
                        CoreAction::Flash => "仅写 SRAM，断电丢失 · ⌘5",
                        CoreAction::FlashQspi => "覆盖启动程序，断电保留 · 需要确认",
                        CoreAction::Clean => "清理 build/",
                    };
                    let tip = match &target.description {
                        Some(desc) => format!("{desc}\n({shortcut_hint})"),
                        None => format!("make {} ({shortcut_hint})", target.name),
                    };
                    let resp = resp.on_hover_text(tip);
                    if resp.clicked() {
                        clicked_target = Some(target.clone());
                    }
                } else {
                    resp.on_hover_text(format!(
                        "当前实验 Makefile 未定义 `{}` 目标",
                        core.make_target()
                    ));
                }
            }

            if active_task.is_some_and(ActiveTaskInfo::is_programming_flash) {
                ui.colored_label(PALETTE.warn, "固化中，请勿断电或拔线");
            } else if is_busy {
                ui.add_space(4.0);
                if action_button(
                    ui,
                    "cancel_active_btn",
                    ActionButtonConfig {
                        label: "■ 中止",
                        subtitle: Some("Esc"),
                        tone: ButtonTone::Danger,
                        enabled: true,
                        running: false,
                        min_size: Vec2::new(82.0, 44.0),
                    },
                    &mut self.motion,
                )
                .clicked()
                {
                    self.runner.cancel_active();
                }
            }
        });

        let custom: Vec<MakeTarget> = lab.custom_targets().into_iter().cloned().collect();
        if !custom.is_empty() {
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                let (lbl_rect, _) = ui.allocate_exact_size(Vec2::new(54.0, 26.0), Sense::hover());
                ui.painter().text(
                    Pos2::new(lbl_rect.left(), lbl_rect.center().y),
                    Align2::LEFT_CENTER,
                    "扩展目标",
                    font_medium(11.5),
                    PALETTE.text_muted,
                );
                for target in &custom {
                    let is_this_running = active_task
                        .is_some_and(|t| t.lab_name == lab.name && t.target == target.name);
                    let resp = chip_button(
                        ui,
                        &target.name,
                        target.safety,
                        !is_busy,
                        is_this_running,
                        &mut self.motion,
                    );
                    let resp = if let Some(desc) = &target.description {
                        resp.on_hover_text(desc)
                    } else {
                        resp.on_hover_text(format!("运行 make {}", target.name))
                    };
                    if resp.clicked() {
                        clicked_target = Some(target.clone());
                    }
                }
            });
        }

        if let Some(target) = clicked_target {
            self.request_target(&target);
        }
    }

    fn render_dashboard_cards(&mut self, ui: &mut Ui, lab: &LabInfo) {
        const CARD_INNER_HEIGHT: f32 = 178.0;

        ui.columns(3, |cols| {
            // Card 1: Timing / fmax
            let timing_badge = match &lab.report {
                Some(r) if !r.clocks.is_empty() => {
                    let all_met = r.clocks.iter().all(|c| c.met());
                    if all_met {
                        Some(("时序达标", PALETTE.success))
                    } else {
                        Some(("时序违例", PALETTE.danger))
                    }
                }
                _ => Some(("暂无报告", PALETTE.text_muted)),
            };

            metric_card(
                &mut cols[0],
                "时序余量 (fmax)",
                timing_badge,
                CARD_INNER_HEIGHT,
                |ui| {
                    if let Some(report) = &lab.report {
                        if report.clocks.is_empty() {
                            ui.label(
                                RichText::new("report.json 无时钟约束记录")
                                    .color(PALETTE.text_muted)
                                    .size(12.0),
                            );
                        } else {
                            for clk in report.clocks.iter().take(2) {
                                let met = clk.met();
                                let target_ratio = (clk.ratio() / 1.5).clamp(0.05, 1.0);
                                let anim_ratio = self
                                    .animated_metric(&format!("fmax:{}", clk.name), target_ratio);
                                let color = if met { PALETTE.success } else { PALETTE.danger };

                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(&clk.name)
                                            .font(FontId::new(12.0, FontFamily::Monospace))
                                            .color(PALETTE.text_secondary),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "{:.1} / {:.0} MHz",
                                                clk.achieved_mhz, clk.constraint_mhz
                                            ))
                                            .font(FontId::new(12.0, FontFamily::Monospace))
                                            .color(if met {
                                                PALETTE.text_primary
                                            } else {
                                                PALETTE.danger
                                            }),
                                        );
                                    });
                                });
                                ui.add_space(4.0);
                                animated_progress_bar(ui, anim_ratio, color, 6.0);
                                ui.add_space(8.0);
                            }
                        }

                        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                            ui.horizontal(|ui| {
                                if let Some(cp) = report.critical_path_ns {
                                    ui.label(
                                        RichText::new(format!("关键路径 {cp:.2} ns"))
                                            .font(FontId::new(11.5, FontFamily::Proportional))
                                            .color(PALETTE.text_muted),
                                    );
                                }
                                if let Some(mtime) = report.modified {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(format_relative_time(mtime))
                                                .font(FontId::new(11.5, FontFamily::Proportional))
                                                .color(PALETTE.text_muted),
                                        );
                                    });
                                }
                            });
                        });
                    } else {
                        ui.label(
                            RichText::new("执行 Bit 构建后显示 nextpnr 时序结果")
                                .color(PALETTE.text_muted)
                                .size(12.0),
                        );
                    }
                },
            );

            // Card 2: Utilization
            let util_badge = Some(("xc7a100t", PALETTE.accent));
            metric_card(
                &mut cols[1],
                "资源占用",
                util_badge,
                CARD_INNER_HEIGHT,
                |ui| {
                    ui.spacing_mut().interact_size.y = 16.0;
                    ui.spacing_mut().item_spacing.y = 4.0;
                    if let Some(report) = &lab.report {
                        let shown = report.resources.len().min(4);
                        for (idx, res) in report.resources.iter().take(shown).enumerate() {
                            let anim_ratio =
                                self.animated_metric(&format!("res:{}", res.label), res.ratio());
                            let bar_color = if res.ratio() > 0.85 {
                                PALETTE.danger
                            } else if res.ratio() > 0.65 {
                                PALETTE.warn
                            } else {
                                PALETTE.accent
                            };

                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&res.label)
                                        .font(FontId::new(11.5, FontFamily::Monospace))
                                        .color(PALETTE.text_secondary),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} / {} ({:.1}%)",
                                            res.used,
                                            res.available,
                                            res.percent()
                                        ))
                                        .font(FontId::new(11.2, FontFamily::Monospace))
                                        .color(PALETTE.text_primary),
                                    );
                                });
                            });
                            animated_progress_bar(ui, anim_ratio, bar_color, 5.0);
                            if idx + 1 < shown {
                                ui.add_space(6.0);
                            }
                        }
                    } else {
                        ui.label(
                            RichText::new("暂无资源报告（需生成 build/report.json）")
                                .color(PALETTE.text_muted)
                                .size(12.0),
                        );
                    }
                },
            );

            // Card 3: STAT / Flash Status
            let stat_badge = match &lab.stat {
                Some(s) if s.all_ok() => Some(("启动正常", PALETTE.success)),
                Some(_) => Some(("状态异常", PALETTE.danger)),
                None => Some(("未回读", PALETTE.text_muted)),
            };
            metric_card(
                &mut cols[2],
                "上板状态 (STAT)",
                stat_badge,
                CARD_INNER_HEIGHT,
                |ui| {
                    let (done, eos, crc, id_ok, raw, mtime) = match &lab.stat {
                        Some(s) => (
                            s.done,
                            s.eos,
                            s.crc_ok,
                            s.id_ok,
                            s.raw_value.as_deref(),
                            s.modified,
                        ),
                        None => (None, None, None, None, None, None),
                    };

                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        status_badge(ui, "Done", done);
                        status_badge(ui, "EOS", eos);
                        status_badge(ui, "CRC", crc);
                        status_badge(ui, "ID", id_ok);
                    });

                    ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                        if raw.is_some() || mtime.is_some() {
                            ui.horizontal(|ui| {
                                if let Some(hex) = raw {
                                    ui.label(
                                        RichText::new(format!("STAT {hex}"))
                                            .font(FontId::new(11.2, FontFamily::Monospace))
                                            .color(PALETTE.text_muted),
                                    );
                                }
                                if let Some(t) = mtime {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(format_relative_time(t))
                                                .font(FontId::new(11.5, FontFamily::Proportional))
                                                .color(PALETTE.text_muted),
                                        );
                                    });
                                }
                            });
                            ui.add_space(4.0);
                        }

                        ui.horizontal(|ui| {
                            let bit_text = if lab.bit_exists {
                                match lab.bit_modified {
                                    Some(t) => format!("top.bit · {}", format_relative_time(t)),
                                    None => "top.bit 已就绪".to_owned(),
                                }
                            } else {
                                "尚未生成 top.bit".to_owned()
                            };
                            ui.label(
                                RichText::new(bit_text)
                                    .font(FontId::new(11.5, FontFamily::Proportional))
                                    .color(if lab.bit_exists {
                                        PALETTE.text_secondary
                                    } else {
                                        PALETTE.text_muted
                                    }),
                            );
                        });
                    });
                },
            );
        });
    }

    fn render_log_panel(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let warn_count = self
            .logs
            .iter()
            .filter(|e| e.level == LogLevel::Warn)
            .count();
        let err_count = self
            .logs
            .iter()
            .filter(|e| e.level == LogLevel::Error)
            .count();

        // Log toolbar (uniform 28px control height, vertically centered).
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), 28.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(
                    RichText::new("实时日志")
                        .font(font_medium(13.0))
                        .color(PALETTE.text_primary),
                );
                ui.label(
                    RichText::new(format!("{} 行", self.logs.len()))
                        .font(FontId::new(11.5, FontFamily::Proportional))
                        .color(PALETTE.text_muted),
                );
                if warn_count > 0 {
                    ui.label(
                        RichText::new(format!("▲ {warn_count}"))
                            .font(FontId::new(11.5, FontFamily::Proportional))
                            .color(PALETTE.warn),
                    );
                }
                if err_count > 0 {
                    ui.label(
                        RichText::new(format!("✕ {err_count}"))
                            .font(FontId::new(11.5, FontFamily::Proportional))
                            .color(PALETTE.danger),
                    );
                }

                ui.add_space(6.0);
                let options = [
                    (LogFilter::All, LogFilter::All.label()),
                    (LogFilter::WarnAndError, LogFilter::WarnAndError.label()),
                    (LogFilter::ErrorOnly, LogFilter::ErrorOnly.label()),
                ];
                segmented_control(
                    ui,
                    Id::new("log_filter_seg"),
                    &options,
                    &mut self.log_filter,
                    &mut self.filter_spring,
                    &mut self.motion,
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if action_button(
                        ui,
                        "clear_logs",
                        ActionButtonConfig {
                            label: "清空",
                            subtitle: None,
                            tone: ButtonTone::Secondary,
                            enabled: !self.logs.is_empty(),
                            running: false,
                            min_size: Vec2::new(54.0, 28.0),
                        },
                        &mut self.motion,
                    )
                    .clicked()
                    {
                        self.logs.clear();
                    }

                    if action_button(
                        ui,
                        "copy_logs",
                        ActionButtonConfig {
                            label: "复制",
                            subtitle: None,
                            tone: ButtonTone::Secondary,
                            enabled: !self.logs.is_empty(),
                            running: false,
                            min_size: Vec2::new(54.0, 28.0),
                        },
                        &mut self.motion,
                    )
                    .clicked()
                    {
                        let joined = self
                            .filtered_log_indices()
                            .into_iter()
                            .map(|idx| self.logs[idx].text.as_str())
                            .collect::<Vec<_>>()
                            .join("\n");
                        ctx.copy_text(joined);
                        self.push_toast("日志已复制到剪贴板", PALETTE.success);
                    }

                    if action_button(
                        ui,
                        "toggle_autoscroll",
                        ActionButtonConfig {
                            label: if self.auto_scroll {
                                "吸底: 开"
                            } else {
                                "吸底: 关"
                            },
                            subtitle: None,
                            tone: if self.auto_scroll {
                                ButtonTone::Secondary
                            } else {
                                ButtonTone::Subtle
                            },
                            enabled: true,
                            running: false,
                            min_size: Vec2::new(72.0, 28.0),
                        },
                        &mut self.motion,
                    )
                    .clicked()
                    {
                        self.auto_scroll = !self.auto_scroll;
                    }

                    // Custom dark search box matching the 28px toolbar height.
                    let search_w = (ui.available_width() - 12.0).clamp(110.0, 176.0);
                    Frame::default()
                        .fill(PALETTE.bg_input)
                        .stroke(Stroke::new(1.0_f32, PALETTE.stroke_subtle))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 4))
                        .show(ui, |ui| {
                            ui.set_min_size(Vec2::new(search_w - 20.0, 18.0));
                            ui.set_max_width(search_w - 20.0);
                            ui.add(
                                TextEdit::singleline(&mut self.log_search)
                                    .frame(false)
                                    .text_color(PALETTE.text_primary)
                                    .font(FontId::new(12.2, FontFamily::Proportional))
                                    .hint_text(
                                        RichText::new("筛选关键字…").color(PALETTE.text_muted),
                                    )
                                    .desired_width(search_w - 20.0),
                            );
                        });
                });
            },
        );

        ui.add_space(8.0);

        let filtered = self.filtered_log_indices();

        // Recessed terminal well with virtualized row rendering.
        Frame::default()
            .fill(PALETTE.bg_terminal)
            .stroke(Stroke::new(1.0_f32, PALETTE.stroke_subtle))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());

                if filtered.is_empty() {
                    let placeholder = if self.logs.is_empty() {
                        "等待执行命令 · ⌘5 仅临时烧录，断电保留请选「固化安装」"
                    } else {
                        "当前筛选条件下没有匹配的日志"
                    };
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new(placeholder)
                                .font(FontId::new(12.2, FontFamily::Proportional))
                                .color(PALETTE.text_muted),
                        );
                    });
                    return;
                }

                let row_h = 18.0;
                let mono_font = FontId::new(12.0, FontFamily::Monospace);
                let mut jump_target: Option<(String, usize)> = None;

                ScrollArea::vertical()
                    .id_salt("terminal_log_scroll")
                    .auto_shrink([false, false])
                    .stick_to_bottom(self.auto_scroll)
                    .show_rows(ui, row_h, filtered.len(), |ui, row_range| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for visible_pos in row_range {
                            let entry = &self.logs[filtered[visible_pos]];
                            let file_ref = parse_log_file_reference(&entry.text);
                            ui.horizontal(|ui| {
                                ui.set_min_height(row_h);
                                ui.label(
                                    RichText::new(format!("[{:05.1}s]", entry.elapsed_secs))
                                        .font(mono_font.clone())
                                        .color(PALETTE.text_muted),
                                );
                                if let Some((ref rel, line_no)) = file_ref {
                                    let resp = ui.add(
                                        egui::Label::new(
                                            RichText::new(&entry.text)
                                                .font(mono_font.clone())
                                                .color(log_level_color(entry.level))
                                                .underline(),
                                        )
                                        .sense(Sense::click()),
                                    );
                                    if resp.hovered() {
                                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                    }
                                    if resp
                                        .on_hover_text(format!("点击跳转到 {rel} 第 {line_no} 行"))
                                        .clicked()
                                    {
                                        jump_target = Some((rel.clone(), line_no));
                                    }
                                } else {
                                    ui.label(
                                        RichText::new(&entry.text)
                                            .font(mono_font.clone())
                                            .color(log_level_color(entry.level)),
                                    );
                                }
                            });
                        }
                    });

                if let Some((rel, line_no)) = jump_target {
                    self.open_code_file(&rel, Some(line_no));
                }
            });
    }

    fn filtered_log_indices(&self) -> Vec<usize> {
        let query = self.log_search.trim().to_ascii_lowercase();
        self.logs
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                self.log_filter.matches(entry.level)
                    && (query.is_empty() || entry.text.to_ascii_lowercase().contains(&query))
            })
            .map(|(idx, _)| idx)
            .collect()
    }

    fn render_new_lab(&mut self, ctx: &egui::Context) {
        let Some(form) = &mut self.new_lab else {
            return;
        };
        let mut submit = false;
        let mut cancel = false;
        let modal = egui::Modal::new(Id::new("new_lab_modal"))
            .backdrop_color(Color32::from_black_alpha(158))
            .frame(
                Frame::default()
                    .fill(PALETTE.bg_card)
                    .stroke(Stroke::new(1.0_f32, PALETTE.stroke_strong))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(22)),
            )
            .show(ctx, |ui| {
                ui.set_width(384.0);
                ui.label(RichText::new("新建工程").font(font_medium(18.0)));
                ui.label(
                    RichText::new("Nexys 4 DDR  ·  SW0 控制 LED0，含自检和引脚约束")
                        .color(PALETTE.text_secondary),
                );
                ui.add_space(12.0);
                ui.label("工程名称");
                let edit = ui.add(
                    TextEdit::singleline(&mut form.name)
                        .hint_text("例如：led_test")
                        .font(FontId::proportional(14.0))
                        .margin(Margin::symmetric(10, 8))
                        .desired_width(f32::INFINITY),
                );
                if !form.focused {
                    edit.request_focus();
                    form.focused = true;
                }
                if edit.changed() {
                    form.error = None;
                }
                let name = form.name.trim();
                let validation = validate_lab_name(name);
                let error = form.error.as_deref().or_else(|| validation.err().filter(|_| !name.is_empty()));
                if let Some(error) = error {
                    ui.colored_label(PALETTE.danger, error);
                } else {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("保存到 labs/{name}")).color(PALETTE.text_muted),
                        )
                        .truncate(),
                    )
                    .on_hover_ui(|ui| {
                        ui.label(self.workspace_root.join("labs").join(name).display().to_string());
                    });
                }
                ui.add_space(16.0);
                let valid = validation.is_ok();
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if enter && !valid {
                    edit.request_focus();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let button = |label, tone, enabled| ActionButtonConfig {
                        label,
                        subtitle: None,
                        tone,
                        enabled,
                        running: false,
                        min_size: Vec2::new(82.0, 32.0),
                    };
                    submit = action_button(
                        ui,
                        "create_lab",
                        button("创建", ButtonTone::Primary, valid),
                        &mut self.motion,
                    )
                    .clicked() || (valid && enter);
                    cancel = action_button(
                        ui,
                        "cancel_new_lab",
                        button("取消", ButtonTone::Secondary, true),
                        &mut self.motion,
                    )
                    .clicked();
                });
            });
        if cancel || modal.should_close() {
            self.new_lab = None;
        } else if submit {
            let name = form.name.trim();
            if let Err(error) = create_lab(&self.workspace_root, name) {
                form.error = Some(error);
                form.focused = false;
                return;
            }
            let name = name.to_owned();
            self.new_lab = None;
            self.labs = scan_labs(&self.workspace_root);
            self.select_lab_by_name(&name);
            self.reveal_selection = true;
            self.set_main_view(MainView::Console);
            self.logs.clear();
            self.log_search.clear();
            self.log_filter = LogFilter::All;
            self.push_toast(format!("已创建工程「{name}」"), PALETTE.success);
        }
    }

    fn render_overlays(&mut self, ctx: &egui::Context) {
        self.render_new_lab(ctx);
        // Confirmation modal for dangerous / destructive targets.
        if let Some(pending) = self.pending_confirm.clone() {
            if let Some(confirmed) = confirm_modal(
                ctx,
                &mut self.confirm_anim,
                &pending.title,
                &pending.body,
                &pending.confirm_label,
                pending.danger,
                &mut self.motion,
            ) {
                self.pending_confirm = None;
                self.confirm_anim = 0.0;
                if confirmed {
                    self.start_make_task(pending.lab_name, pending.lab_dir, pending.target);
                }
            }
        }

        // Subtle floating top-right toast.
        if let Some(mut toast) = self.toast.take() {
            let now = self.motion.time;
            let target_alpha = if now < toast.expires_at { 1.0 } else { 0.0 };
            self.motion.step_exp(&mut toast.alpha, target_alpha, 18.0);

            if now < toast.expires_at {
                self.motion.mark_active();
            }

            if toast.alpha > 0.02 || now < toast.expires_at {
                let screen = ctx.screen_rect();
                let y_offset = (1.0 - toast.alpha) * -10.0;
                egui::Area::new(Id::new("fpga_toast_area"))
                    .order(egui::Order::Tooltip)
                    .anchor(Align2::RIGHT_TOP, Vec2::new(-20.0, 18.0 + y_offset))
                    .interactable(false)
                    .show(ctx, |ui| {
                        let a = toast.alpha.clamp(0.0, 1.0);
                        ui.multiply_opacity(a);
                        Frame::default()
                            .fill(PALETTE.bg_card)
                            .stroke(Stroke::new(1.0_f32, with_alpha(toast.color, 130)))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(14, 9))
                            .show(ui, |ui| {
                                ui.set_max_width((screen.width() * 0.45).max(220.0));
                                ui.horizontal(|ui| {
                                    let (dot_rect, _) = ui.allocate_exact_size(
                                        Vec2::new(10.0, 14.0),
                                        Sense::hover(),
                                    );
                                    ui.painter().circle_filled(
                                        dot_rect.center(),
                                        3.2,
                                        toast.color,
                                    );
                                    ui.label(
                                        RichText::new(&toast.text)
                                            .font(font_medium(12.2))
                                            .color(PALETTE.text_primary),
                                    );
                                });
                            });
                    });
                self.toast = Some(toast);
            }
        }
    }
}

impl eframe::App for FpgaConsoleApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.motion.begin_frame(ctx);
        if self.board_status == BoardStatus::Unknown {
            self.trigger_board_probe();
        }
        self.drain_runner_events();
        self.handle_shortcuts(ctx);

        let active_task = self.runner.active_task();
        if active_task.as_ref().is_some_and(ActiveTaskInfo::is_programming_flash)
            && ctx.input(|i| i.viewport().close_requested())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.push_toast("固化期间不能退出，请等待校验完成", PALETTE.warn);
        }
        self.render_sidebar(ctx, active_task.as_ref());
        self.render_main_panel(ctx, active_task.as_ref());
        self.render_overlays(ctx);
        self.handle_auto_screenshot(ctx);

        self.motion.finish_frame(ctx);
    }
}

fn summarize_offline_reason(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("unable to open ftdi") || lower.contains("device not found") {
        "未检测到 USB-JTAG (FTDI) 设备".to_owned()
    } else if lower.contains("busy") || lower.contains("claim") {
        "JTAG 设备正被其他进程占用".to_owned()
    } else {
        raw.to_owned()
    }
}

fn format_duration(d: Duration) -> String {
    let secs = d.as_secs_f64();
    if secs < 60.0 {
        format!("{secs:.1}s")
    } else {
        let mins = (secs / 60.0).floor() as u64;
        let rem = secs - (mins as f64 * 60.0);
        format!("{mins:02}:{rem:04.1}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_lab_can_be_cancelled_and_only_selects_successful_creations() {
        let root = crate::workspace::tests::TestWorkspace::new();
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        let mut app = FpgaConsoleApp::new(root.0.clone(), ctx.clone());
        let frame = |app: &mut FpgaConsoleApp, events| {
            let input = egui::RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(920.0, 600.0))),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                app.handle_shortcuts(ctx);
                app.render_sidebar(ctx, None);
                app.render_overlays(ctx);
            });
        };
        let key = |key, modifiers| egui::Event::Key {
            key,
            modifiers,
            physical_key: None,
            pressed: true,
            repeat: false,
        };
        let open = |app: &mut FpgaConsoleApp| {
            frame(app, vec![key(Key::N, Modifiers::COMMAND)]);
            frame(app, vec![]);
        };
        let enter = |app: &mut FpgaConsoleApp, name: &str| {
            frame(app, vec![egui::Event::Text(name.into())]);
            frame(app, vec![key(Key::Enter, Modifiers::NONE)]);
        };

        open(&mut app);
        frame(&mut app, vec![egui::Event::Text("discard".into())]);
        frame(&mut app, vec![key(Key::Escape, Modifiers::NONE)]);
        assert!(app.new_lab.is_none() && !root.0.join("labs").exists());

        open(&mut app);
        enter(&mut app, "demo");
        assert_eq!(app.current_lab().unwrap().name, "demo");
        assert_eq!(app.code_viewer.current_rel_path(), Some("rtl/top.v"));
        open(&mut app);
        enter(&mut app, "实验2");
        assert_eq!(app.current_lab().unwrap().name, "实验2");
        open(&mut app);
        enter(&mut app, "demo");
        assert!(app.new_lab.as_ref().unwrap().error.is_some());
        assert_eq!(app.current_lab().unwrap().name, "实验2");
        assert_eq!(app.labs.len(), 2);
    }

    #[test]
    fn qspi_requires_confirmation_and_escape_never_runs_make() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        let mut app = FpgaConsoleApp::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")), ctx.clone());
        let target = crate::workspace::parse_makefile_targets("flash-qspi: bit").remove(0);
        app.labs = vec![LabInfo {
            name: "demo".into(),
            path: PathBuf::from(env!("CARGO_MANIFEST_DIR")),
            has_makefile: true,
            targets: vec![target],
            bit_exists: false,
            bit_modified: None,
            report: None,
            stat: None,
            last_outcome: None,
        }];

        let lab = app.labs[0].clone();
        let frame = |app: &mut FpgaConsoleApp, events| {
            let input = egui::RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(920.0, 600.0))),
                ..Default::default()
            };
            ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.render_action_bar(ui, &lab, None);
                });
                app.render_overlays(ctx);
            })
        };
        let output = frame(&mut app, vec![]);
        let pos = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "固化安装" => {
                Some(text.visual_bounding_rect().center())
            }
            _ => None,
        }).expect("missing QSPI action");
        let click = |app: &mut FpgaConsoleApp| {
            for pressed in [true, false] {
                frame(app, vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ]);
            }
        };
        click(&mut app);
        assert!(app.pending_confirm.is_none() && app.logs.is_empty());
        app.board_status = crate::workspace::parse_detect_output("model xc7a100", true);
        frame(&mut app, vec![]);
        click(&mut app);
        let pending = app.pending_confirm.as_ref().unwrap();
        assert_eq!(pending.target, "flash-qspi");
        assert!(pending.danger && pending.title.contains("demo"));
        assert!(app.logs.is_empty());

        frame(&mut app, vec![egui::Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        assert!(app.pending_confirm.is_none());
        assert!(app.logs.is_empty() && !app.runner.is_busy());
    }
}
