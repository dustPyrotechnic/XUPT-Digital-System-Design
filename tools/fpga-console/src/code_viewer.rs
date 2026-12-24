use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use egui::text::LayoutJob;
use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Id, Key, Layout,
    Margin, Pos2, Rect, RichText, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextEdit,
    TextFormat, Ui, Vec2,
};

use crate::models::{FileGroup, ProjectFile, SourceLanguage};
use crate::motion::{lerp_color, with_alpha, MotionTracker};
use crate::runner::TaskRunner;
use crate::syntax::{highlight_document, token_color, HighlightedLine};
use crate::theme::{font_medium, PALETTE};
use crate::widgets::{action_button, ActionButtonConfig, ButtonTone};
use crate::workspace::{format_file_size, scan_lab_files};

const MAX_PREVIEW_BYTES: u64 = 2 * 1024 * 1024;
const MIN_FONT_SIZE: f32 = 10.5;
const MAX_FONT_SIZE: f32 = 18.0;
const DEFAULT_FONT_SIZE: f32 = 12.5;
const FILE_TREE_WIDTH: f32 = 220.0;
const PANE_GAP: f32 = 12.0;

/// Side-effect returned from `CodeViewerState::show` to the hosting app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodeViewerAction {
    None,
    Toast(String, Color32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SearchMatch {
    line: usize,
    start: usize,
    end: usize,
}

/// Self-contained state for the split-pane engineering source code viewer.
pub struct CodeViewerState {
    lab_dir: Option<PathBuf>,
    files: Vec<ProjectFile>,
    selected_idx: Option<usize>,
    raw_text: String,
    lines: Vec<HighlightedLine>,
    load_error: Option<String>,

    highlight_line: Option<usize>,
    pending_scroll_to_line: Option<usize>,

    show_tree: bool,
    collapsed_groups: HashSet<FileGroup>,
    font_size: f32,

    search_query: String,
    last_search_query: String,
    search_matches: Vec<SearchMatch>,
    active_match: usize,
    request_search_focus: bool,
}

impl Default for CodeViewerState {
    fn default() -> Self {
        Self::new()
    }
}

impl CodeViewerState {
    pub fn new() -> Self {
        Self {
            lab_dir: None,
            files: Vec::new(),
            selected_idx: None,
            raw_text: String::new(),
            lines: Vec::new(),
            load_error: None,
            highlight_line: None,
            pending_scroll_to_line: None,
            show_tree: true,
            collapsed_groups: HashSet::new(),
            font_size: DEFAULT_FONT_SIZE,
            search_query: String::new(),
            last_search_query: String::new(),
            search_matches: Vec::new(),
            active_match: 0,
            request_search_focus: false,
        }
    }

    /// Scans `lab_dir` for viewable source files, preserving the previously selected
    /// relative path if still present, or defaulting to `rtl/top.v` / first file.
    pub fn load_lab(&mut self, lab_dir: &Path) {
        let prev_rel = self.current_rel_path().map(str::to_owned);
        self.lab_dir = Some(lab_dir.to_path_buf());
        self.files = scan_lab_files(lab_dir);

        if self.files.is_empty() {
            self.selected_idx = None;
            self.raw_text.clear();
            self.lines.clear();
            self.load_error = None;
            self.highlight_line = None;
            self.pending_scroll_to_line = None;
            self.search_matches.clear();
            self.active_match = 0;
            return;
        }

        let target_idx = prev_rel
            .as_deref()
            .and_then(|rel| self.files.iter().position(|f| f.rel_path == rel))
            .or_else(|| self.files.iter().position(|f| f.rel_path == "rtl/top.v"))
            .or_else(|| self.files.iter().position(|f| f.rel_path == "rtl/top.sv"))
            .unwrap_or(0);

        self.select_index(target_idx, None);
    }

    /// Opens a file by exact relative path or partial suffix match (e.g. from tool logs)
    /// and optionally highlights & scrolls to a 1-based line number.
    pub fn open_file(&mut self, rel_path: &str, jump_line_1based: Option<usize>) -> bool {
        let Some(idx) = find_file_index(&self.files, rel_path) else {
            return false;
        };

        let group = self.files[idx].group;
        self.collapsed_groups.remove(&group);

        let jump_0based = jump_line_1based.map(|line| line.saturating_sub(1));
        if self.selected_idx != Some(idx) || (self.lines.is_empty() && self.load_error.is_none()) {
            self.select_index(idx, jump_0based);
        } else if let Some(line_idx) = jump_0based {
            let clamped = self.clamp_line_index(line_idx);
            self.highlight_line = Some(clamped);
            self.pending_scroll_to_line = Some(clamped);
        }
        true
    }

    /// Re-reads and re-highlights the currently selected file from disk.
    pub fn reload_current(&mut self) {
        let Some(idx) = self.selected_idx else {
            return;
        };
        let prev_highlight = self.highlight_line;
        if let Some(file) = self.files.get_mut(idx) {
            if let Ok(meta) = fs::metadata(&file.abs_path) {
                file.size_bytes = meta.len();
            }
        }
        self.load_selected_file(idx);
        self.highlight_line = prev_highlight.map(|l| self.clamp_line_index(l));
        self.recompute_search_matches(false);
    }

    /// Requests keyboard focus on the in-file search box on the next frame (`⌘F`).
    pub fn focus_search(&mut self) {
        self.request_search_focus = true;
    }

    /// Returns the relative path of the currently selected file, if any.
    pub fn current_rel_path(&self) -> Option<&str> {
        self.selected_idx
            .and_then(|idx| self.files.get(idx))
            .map(|f| f.rel_path.as_str())
    }

    /// Renders the split-pane file explorer and syntax-highlighted code viewer.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        motion: &mut MotionTracker,
    ) -> CodeViewerAction {
        let avail = ui.available_size();
        let total_w = avail.x.max(240.0);
        let total_h = avail.y.max(160.0);
        let mut action = CodeViewerAction::None;

        ui.allocate_ui_with_layout(
            Vec2::new(total_w, total_h),
            Layout::left_to_right(Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;

                if self.show_tree && total_w > 360.0 {
                    ui.allocate_ui_with_layout(
                        Vec2::new(FILE_TREE_WIDTH, total_h),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            self.render_file_tree(ui, FILE_TREE_WIDTH, total_h);
                        },
                    );
                    ui.add_space(PANE_GAP);
                }

                let right_w = ui.available_width().max(200.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(right_w, total_h),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        action = self.render_code_pane(ui, ctx, right_w, total_h, motion);
                    },
                );
            },
        );

        action
    }

    fn select_index(&mut self, idx: usize, jump_line_0based: Option<usize>) {
        self.selected_idx = Some(idx);
        self.load_selected_file(idx);
        if let Some(line_idx) = jump_line_0based {
            let clamped = self.clamp_line_index(line_idx);
            self.highlight_line = Some(clamped);
            self.pending_scroll_to_line = Some(clamped);
        } else {
            self.highlight_line = None;
            self.pending_scroll_to_line = None;
        }
        self.recompute_search_matches(false);
    }

    fn load_selected_file(&mut self, idx: usize) {
        self.raw_text.clear();
        self.lines.clear();
        self.load_error = None;

        let Some(file) = self.files.get(idx).cloned() else {
            self.load_error = Some("未找到选中的工程文件。".to_owned());
            return;
        };

        let meta = match fs::metadata(&file.abs_path) {
            Ok(meta) => meta,
            Err(err) => {
                self.load_error = Some(format!("无法访问文件 `{}`：{err}", file.rel_path));
                return;
            }
        };

        if meta.len() > MAX_PREVIEW_BYTES {
            self.load_error = Some(format!(
                "文件 `{}` 大小为 {}，超过 2 MB 预览上限，请点击右上角「外部打开」查看。",
                file.rel_path,
                format_file_size(meta.len())
            ));
            return;
        }

        let bytes = match fs::read(&file.abs_path) {
            Ok(bytes) => bytes,
            Err(err) => {
                self.load_error = Some(format!("读取文件 `{}` 失败：{err}", file.rel_path));
                return;
            }
        };

        if bytes.len() as u64 > MAX_PREVIEW_BYTES {
            self.load_error = Some(format!(
                "文件 `{}` 大小为 {}，超过 2 MB 预览上限，请点击右上角「外部打开」查看。",
                file.rel_path,
                format_file_size(bytes.len() as u64)
            ));
            return;
        }

        if bytes.contains(&0) {
            self.load_error = Some(format!(
                "文件 `{}` 包含二进制数据，暂不支持文本预览，请点击「外部打开」。",
                file.rel_path
            ));
            return;
        }

        match String::from_utf8(bytes) {
            Ok(text) => {
                self.lines = highlight_document(&text, file.lang);
                self.raw_text = text;
                self.load_error = None;
            }
            Err(_) => {
                self.load_error = Some(format!(
                    "文件 `{}` 不是有效的 UTF-8 文本，无法预览，请点击「外部打开」。",
                    file.rel_path
                ));
            }
        }
    }

    fn clamp_line_index(&self, line_idx: usize) -> usize {
        if self.lines.is_empty() {
            0
        } else {
            line_idx.min(self.lines.len() - 1)
        }
    }

    fn recompute_search_matches(&mut self, jump_to_first: bool) {
        self.last_search_query = self.search_query.clone();
        self.search_matches = find_search_matches(&self.lines, &self.search_query);
        self.active_match = 0;

        if jump_to_first {
            if let Some(first) = self.search_matches.first() {
                self.highlight_line = Some(first.line);
                self.pending_scroll_to_line = Some(first.line);
            }
        }
    }

    fn step_search_match(&mut self, forward: bool) {
        if self.search_matches.is_empty() {
            return;
        }
        let len = self.search_matches.len();
        self.active_match = if forward {
            (self.active_match + 1) % len
        } else if self.active_match == 0 {
            len - 1
        } else {
            self.active_match - 1
        };
        let line = self.search_matches[self.active_match].line;
        self.highlight_line = Some(line);
        self.pending_scroll_to_line = Some(line);
    }

    fn render_file_tree(&mut self, ui: &mut Ui, width: f32, height: f32) {
        Frame::default()
            .fill(PALETTE.bg_card)
            .stroke(Stroke::new(1.0_f32, PALETTE.stroke_subtle))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                let inner_w = (width - 20.0).max(80.0);
                let inner_h = (height - 20.0).max(80.0);
                ui.set_min_size(Vec2::new(inner_w, inner_h));
                ui.set_max_size(Vec2::new(inner_w, inner_h));

                // Explorer card header.
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("工程文件")
                            .font(font_medium(12.5))
                            .color(PALETTE.text_secondary),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{} 个", self.files.len()))
                                .font(FontId::new(11.5, FontFamily::Proportional))
                                .color(PALETTE.text_muted),
                        );
                    });
                });

                ui.add_space(6.0);
                let (sep_rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                ui.painter().line_segment(
                    [
                        Pos2::new(sep_rect.left(), sep_rect.center().y),
                        Pos2::new(sep_rect.right(), sep_rect.center().y),
                    ],
                    Stroke::new(1.0_f32, PALETTE.stroke_subtle),
                );
                ui.add_space(6.0);

                if self.files.is_empty() {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new("暂无可预览的工程文件")
                                .font(FontId::new(12.0, FontFamily::Proportional))
                                .color(PALETTE.text_muted),
                        );
                    });
                    return;
                }

                let mut clicked_file: Option<usize> = None;

                ScrollArea::vertical()
                    .id_salt(("code_file_tree_scroll", &self.lab_dir))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;

                        for group in FileGroup::ALL {
                            let group_indices: Vec<usize> = self
                                .files
                                .iter()
                                .enumerate()
                                .filter(|(_, f)| f.group == group)
                                .map(|(idx, _)| idx)
                                .collect();
                            if group_indices.is_empty() {
                                continue;
                            }

                            let is_collapsed = self.collapsed_groups.contains(&group);
                            let chevron = if is_collapsed { "▸" } else { "▾" };
                            let header_text =
                                format!("{chevron} {} ({})", group.label(), group_indices.len());

                            let header_w = ui.available_width();
                            let (hdr_rect, hdr_resp) =
                                ui.allocate_exact_size(Vec2::new(header_w, 24.0), Sense::click());
                            if hdr_resp.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                ui.painter().rect_filled(
                                    hdr_rect,
                                    CornerRadius::same(6),
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 10),
                                );
                            }
                            if hdr_resp.clicked() {
                                if is_collapsed {
                                    self.collapsed_groups.remove(&group);
                                } else {
                                    self.collapsed_groups.insert(group);
                                }
                            }

                            let hdr_color = if hdr_resp.hovered() {
                                PALETTE.text_primary
                            } else {
                                PALETTE.text_muted
                            };
                            ui.painter().text(
                                Pos2::new(hdr_rect.left() + 6.0, hdr_rect.center().y),
                                Align2::LEFT_CENTER,
                                header_text,
                                font_medium(11.5),
                                hdr_color,
                            );

                            if is_collapsed {
                                ui.add_space(2.0);
                                continue;
                            }

                            for file_idx in group_indices {
                                let file = &self.files[file_idx];
                                let is_selected = self.selected_idx == Some(file_idx);
                                let row_w = ui.available_width();
                                let row_h = 28.0;
                                let (row_rect, row_resp) = ui.allocate_exact_size(
                                    Vec2::new(row_w, row_h),
                                    Sense::click(),
                                );

                                if row_resp.hovered() {
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                }
                                if row_resp.clicked() {
                                    clicked_file = Some(file_idx);
                                }

                                let painter = ui.painter();
                                if is_selected {
                                    painter.rect_filled(
                                        row_rect,
                                        CornerRadius::same(7),
                                        Color32::from_rgb(0x1E, 0x26, 0x36),
                                    );
                                    painter.rect_stroke(
                                        row_rect,
                                        CornerRadius::same(7),
                                        Stroke::new(1.0_f32, with_alpha(PALETTE.accent, 88)),
                                        StrokeKind::Inside,
                                    );
                                    let bar_rect = Rect::from_min_size(
                                        Pos2::new(row_rect.left() + 3.0, row_rect.top() + 5.0),
                                        Vec2::new(3.0, row_h - 10.0),
                                    );
                                    painter.rect_filled(
                                        bar_rect,
                                        CornerRadius::same(2),
                                        PALETTE.accent,
                                    );
                                } else if row_resp.hovered() {
                                    painter.rect_filled(
                                        row_rect,
                                        CornerRadius::same(7),
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 10),
                                    );
                                }

                                let dot_color = language_color(file.lang);
                                let dot_center =
                                    Pos2::new(row_rect.left() + 15.0, row_rect.center().y);
                                painter.circle_filled(dot_center, 3.2, dot_color);

                                let display_name = strip_group_prefix(&file.rel_path, file.group);
                                let text_left = row_rect.left() + 25.0;
                                let text_max_w = (row_rect.right() - text_left - 8.0).max(20.0);
                                let text_color = if is_selected || row_resp.hovered() {
                                    PALETTE.text_primary
                                } else {
                                    PALETTE.text_secondary
                                };
                                let font = if is_selected {
                                    font_medium(12.2)
                                } else {
                                    FontId::new(12.2, FontFamily::Proportional)
                                };
                                paint_truncated_text(
                                    painter,
                                    Pos2::new(text_left, row_rect.center().y),
                                    text_max_w,
                                    display_name,
                                    font,
                                    text_color,
                                );

                                row_resp.on_hover_text(format!(
                                    "{}\n{} · {}",
                                    file.rel_path,
                                    file.lang.label(),
                                    format_file_size(file.size_bytes)
                                ));
                            }

                            ui.add_space(6.0);
                        }
                    });

                if let Some(idx) = clicked_file {
                    if self.selected_idx != Some(idx) {
                        self.select_index(idx, None);
                    }
                }
            });
    }

    fn render_code_pane(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        pane_w: f32,
        pane_h: f32,
        motion: &mut MotionTracker,
    ) -> CodeViewerAction {
        let action = self.render_toolbar(ui, ctx, pane_w, motion);
        ui.add_space(8.0);

        let canvas_h = (pane_h - 36.0).max(80.0);
        self.render_code_canvas(ui, pane_w, canvas_h);

        action
    }

    fn render_toolbar(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        pane_w: f32,
        motion: &mut MotionTracker,
    ) -> CodeViewerAction {
        let mut action = CodeViewerAction::None;
        let current_file = self.selected_idx.and_then(|idx| self.files.get(idx)).cloned();
        let has_code = current_file.is_some() && self.load_error.is_none();

        let mut do_reload = false;
        let mut step_dir: Option<bool> = None;

        ui.allocate_ui_with_layout(
            Vec2::new(pane_w, 28.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                // Collapsible file explorer toggle button.
                let tree_resp = action_button(
                    ui,
                    "code_viewer_toggle_tree",
                    ActionButtonConfig {
                        label: "文件树",
                        subtitle: None,
                        tone: ButtonTone::Subtle,
                        enabled: true,
                        running: false,
                        min_size: Vec2::new(56.0, 28.0),
                    },
                    motion,
                );
                let tree_tip = if self.show_tree {
                    "收起工程文件树"
                } else {
                    "展开工程文件树"
                };
                if tree_resp.on_hover_text(tree_tip).clicked() {
                    self.show_tree = !self.show_tree;
                }

                // Right-aligned controls first so they never clip; leftover middle space holds file info.
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    if action_button(
                        ui,
                        "code_viewer_open_external",
                        ActionButtonConfig {
                            label: "外部打开",
                            subtitle: None,
                            tone: ButtonTone::Secondary,
                            enabled: current_file.is_some(),
                            running: false,
                            min_size: Vec2::new(66.0, 28.0),
                        },
                        motion,
                    )
                    .on_hover_text("使用系统默认编辑器打开当前文件")
                    .clicked()
                    {
                        if let Some(ref file) = current_file {
                            TaskRunner::open_in_finder(&file.abs_path);
                        }
                    }

                    if action_button(
                        ui,
                        "code_viewer_reload",
                        ActionButtonConfig {
                            label: "刷新",
                            subtitle: None,
                            tone: ButtonTone::Secondary,
                            enabled: current_file.is_some(),
                            running: false,
                            min_size: Vec2::new(46.0, 28.0),
                        },
                        motion,
                    )
                    .on_hover_text("从磁盘重新读取当前文件")
                    .clicked()
                    {
                        do_reload = true;
                        action = CodeViewerAction::Toast(
                            "已重新加载文件".to_owned(),
                            PALETTE.accent,
                        );
                    }

                    if action_button(
                        ui,
                        "code_viewer_copy",
                        ActionButtonConfig {
                            label: "复制",
                            subtitle: None,
                            tone: ButtonTone::Secondary,
                            enabled: has_code && !self.raw_text.is_empty(),
                            running: false,
                            min_size: Vec2::new(46.0, 28.0),
                        },
                        motion,
                    )
                    .on_hover_text("复制全部代码到剪贴板")
                    .clicked()
                    {
                        ctx.copy_text(self.raw_text.clone());
                        action = CodeViewerAction::Toast(
                            "代码已复制到剪贴板".to_owned(),
                            PALETTE.success,
                        );
                    }

                    // Compact 28x28 font size steppers (`A-` visually left of `A+`).
                    if compact_tool_button(
                        ui,
                        "code_font_inc",
                        "A+",
                        self.font_size < MAX_FONT_SIZE,
                        motion,
                    )
                    .on_hover_text("增大字号")
                    .clicked()
                    {
                        self.font_size = (self.font_size + 1.0).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
                    }

                    if compact_tool_button(
                        ui,
                        "code_font_dec",
                        "A-",
                        self.font_size > MIN_FONT_SIZE,
                        motion,
                    )
                    .on_hover_text("减小字号")
                    .clicked()
                    {
                        self.font_size = (self.font_size - 1.0).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
                    }

                    // Search match navigation when a query is active.
                    if !self.search_query.is_empty() {
                        let has_matches = !self.search_matches.is_empty();
                        if compact_tool_button(ui, "code_search_next", "↓", has_matches, motion)
                            .on_hover_text("下一处匹配 (Enter)")
                            .clicked()
                        {
                            step_dir = Some(true);
                        }
                        if compact_tool_button(ui, "code_search_prev", "↑", has_matches, motion)
                            .on_hover_text("上一处匹配 (Shift+Enter)")
                            .clicked()
                        {
                            step_dir = Some(false);
                        }

                        let (count_text, count_color) = if has_matches {
                            (
                                format!("{}/{}", self.active_match + 1, self.search_matches.len()),
                                PALETTE.warn,
                            )
                        } else {
                            ("0/0".to_owned(), PALETTE.danger)
                        };
                        ui.label(
                            RichText::new(count_text)
                                .font(FontId::new(11.5, FontFamily::Monospace))
                                .color(count_color),
                        );
                    }

                    // Dark framed in-file search box (28px tall).
                    let search_w = (pane_w * 0.21).clamp(112.0, 168.0);
                    let search_id = Id::new("code_viewer_search_input");
                    let search_focused = ctx.memory(|m| m.has_focus(search_id));
                    let search_border = if search_focused {
                        with_alpha(PALETTE.accent, 140)
                    } else {
                        PALETTE.stroke_subtle
                    };

                    Frame::default()
                        .fill(PALETTE.bg_input)
                        .stroke(Stroke::new(1.0_f32, search_border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 4))
                        .show(ui, |ui| {
                            let inner_w = (search_w - 20.0).max(60.0);
                            ui.set_min_size(Vec2::new(inner_w, 18.0));
                            ui.set_max_width(inner_w);

                            let edit_resp = ui.add(
                                TextEdit::singleline(&mut self.search_query)
                                    .id(search_id)
                                    .frame(false)
                                    .text_color(PALETTE.text_primary)
                                    .font(FontId::new(12.2, FontFamily::Proportional))
                                    .hint_text(
                                        RichText::new("查找 (⌘F)…").color(PALETTE.text_muted),
                                    )
                                    .desired_width(inner_w),
                            );

                            if self.request_search_focus {
                                edit_resp.request_focus();
                                self.request_search_focus = false;
                            }

                            let (enter_pressed, shift_down) =
                                ctx.input(|i| (i.key_pressed(Key::Enter), i.modifiers.shift));
                            if enter_pressed && (edit_resp.has_focus() || edit_resp.lost_focus()) {
                                step_dir = Some(!shift_down);
                                edit_resp.request_focus();
                            }
                        });

                    // Remaining middle slot: file path + language badge + line/size stats.
                    let middle_w = ui.available_width().max(0.0);
                    if middle_w > 24.0 {
                        ui.allocate_ui_with_layout(
                            Vec2::new(middle_w, 28.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                if let Some(ref file) = current_file {
                                    let show_stats = has_code && middle_w >= 260.0;
                                    let show_pill = middle_w >= 150.0;
                                    let reserved = if show_stats {
                                        165.0
                                    } else if show_pill {
                                        76.0
                                    } else {
                                        0.0
                                    };
                                    let path_max_w = (middle_w - reserved).max(48.0);

                                    ui.allocate_ui_with_layout(
                                        Vec2::new(path_max_w, 28.0),
                                        Layout::left_to_right(Align::Center),
                                        |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&file.rel_path)
                                                        .font(font_medium(13.0))
                                                        .color(PALETTE.text_primary),
                                                )
                                                .truncate(),
                                            )
                                            .on_hover_text(file.abs_path.display().to_string());
                                        },
                                    );

                                    if show_pill {
                                        paint_language_pill(ui, file.lang);
                                    }

                                    if show_stats {
                                        ui.label(
                                            RichText::new(format!(
                                                "{} 行 · {}",
                                                self.lines.len(),
                                                format_file_size(file.size_bytes)
                                            ))
                                            .font(FontId::new(11.5, FontFamily::Proportional))
                                            .color(PALETTE.text_muted),
                                        );
                                    }
                                } else {
                                    ui.label(
                                        RichText::new("未选择文件")
                                            .font(font_medium(13.0))
                                            .color(PALETTE.text_muted),
                                    );
                                }
                            },
                        );
                    }
                });
            },
        );

        if do_reload {
            self.reload_current();
        }
        if self.search_query != self.last_search_query {
            self.recompute_search_matches(true);
        }
        if let Some(forward) = step_dir {
            self.step_search_match(forward);
        }

        action
    }

    fn render_code_canvas(&mut self, ui: &mut Ui, pane_w: f32, canvas_h: f32) {
        Frame::default()
            .fill(PALETTE.bg_terminal)
            .stroke(Stroke::new(1.0_f32, PALETTE.stroke_subtle))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                let inner_w = (pane_w - 2.0).max(120.0);
                let inner_h = (canvas_h - 14.0).max(60.0);
                ui.set_min_size(Vec2::new(inner_w, inner_h));
                ui.set_max_size(Vec2::new(inner_w, inner_h));

                if self.selected_idx.is_none() {
                    render_empty_state(ui, "请在左侧选择一个工程文件查看源码");
                    return;
                }

                if let Some(ref err) = self.load_error {
                    render_empty_state(ui, err);
                    return;
                }

                if self.lines.is_empty() {
                    render_empty_state(ui, "该文件为空");
                    return;
                }

                let row_h = (self.font_size * 1.52).round();
                let total_lines = self.lines.len();
                let digits = total_lines.max(1).to_string().len().max(3);
                let gutter_w =
                    ((digits as f32 * self.font_size * 0.64) + 22.0).clamp(42.0, 64.0).round();

                let visible_h = ui.available_height();
                let viewport_w = ui.available_width();
                let mono_font = FontId::new(self.font_size, FontFamily::Monospace);

                // Ensure exact `row_h` stride for `ScrollArea::show_rows` vertical virtualization.
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.spacing_mut().interact_size.y = 0.0;

                let scroll_salt = (
                    "code_canvas_scroll",
                    self.lab_dir.as_deref(),
                    self.current_rel_path().unwrap_or(""),
                );
                let mut scroll = ScrollArea::both()
                    .id_salt(scroll_salt)
                    .auto_shrink([false, false]);

                if let Some(target_line) = self.pending_scroll_to_line.take() {
                    let target_y = (target_line as f32 * row_h - visible_h * 0.35).max(0.0);
                    scroll = scroll.vertical_scroll_offset(target_y);
                }

                let mut clicked_line: Option<usize> = None;

                scroll.show_rows(ui, row_h, total_lines, |ui, row_range| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.spacing_mut().interact_size.y = 0.0;

                    for line_idx in row_range {
                        let line = &self.lines[line_idx];
                        let is_highlighted = self.highlight_line == Some(line_idx);
                        let line_matches = self.matches_for_line(line_idx);

                        let bg_shape_idx = if is_highlighted {
                            Some(ui.painter().add(Shape::Noop))
                        } else {
                            None
                        };
                        let bar_shape_idx = if is_highlighted {
                            Some(ui.painter().add(Shape::Noop))
                        } else {
                            None
                        };

                        let row_resp = ui
                            .horizontal(|ui| {
                                ui.set_min_height(row_h);
                                ui.set_max_height(row_h);
                                ui.spacing_mut().item_spacing.x = 0.0;

                                // Clickable line-number gutter.
                                let (gutter_rect, gutter_resp) = ui.allocate_exact_size(
                                    Vec2::new(gutter_w, row_h),
                                    Sense::click(),
                                );
                                if gutter_resp.hovered() {
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                }
                                if gutter_resp.clicked() {
                                    clicked_line = Some(line_idx);
                                }

                                let num_color = if is_highlighted {
                                    PALETTE.accent
                                } else if gutter_resp.hovered() {
                                    PALETTE.text_secondary
                                } else {
                                    PALETTE.text_muted
                                };
                                ui.painter().text(
                                    Pos2::new(gutter_rect.right() - 10.0, gutter_rect.center().y),
                                    Align2::RIGHT_CENTER,
                                    format!("{}", line_idx + 1),
                                    mono_font.clone(),
                                    num_color,
                                );
                                ui.painter().line_segment(
                                    [
                                        Pos2::new(gutter_rect.right() - 0.5, gutter_rect.top()),
                                        Pos2::new(gutter_rect.right() - 0.5, gutter_rect.bottom()),
                                    ],
                                    Stroke::new(1.0_f32, PALETTE.stroke_subtle),
                                );

                                ui.add_space(12.0);

                                let job = build_line_layout_job(
                                    line,
                                    &mono_font,
                                    &line_matches,
                                );
                                ui.add(egui::Label::new(job).selectable(true));

                                // Trailing breathing room when scrolling horizontally to end of long lines.
                                ui.add_space(16.0);
                            })
                            .response;

                        if let (Some(bg_idx), Some(bar_idx)) = (bg_shape_idx, bar_shape_idx) {
                            let bg_w = row_resp.rect.width().max(viewport_w);
                            let bg_rect = Rect::from_min_size(
                                row_resp.rect.min,
                                Vec2::new(bg_w, row_h),
                            );
                            ui.painter().set(
                                bg_idx,
                                Shape::rect_filled(
                                    bg_rect,
                                    CornerRadius::ZERO,
                                    Color32::from_rgba_unmultiplied(56, 189, 248, 28),
                                ),
                            );
                            let bar_rect =
                                Rect::from_min_size(bg_rect.min, Vec2::new(2.0, row_h));
                            ui.painter().set(
                                bar_idx,
                                Shape::rect_filled(bar_rect, CornerRadius::ZERO, PALETTE.accent),
                            );
                        }
                    }
                });

                if let Some(line_idx) = clicked_line {
                    self.highlight_line = Some(line_idx);
                }
            });
    }

    /// Collects `(start, end, is_active)` search match ranges belonging to `line_idx`.
    fn matches_for_line(&self, line_idx: usize) -> Vec<(usize, usize, bool)> {
        if self.search_matches.is_empty() {
            return Vec::new();
        }
        let start_pos = self
            .search_matches
            .partition_point(|m| m.line < line_idx);
        let mut out = Vec::new();
        for (offset, m) in self.search_matches[start_pos..].iter().enumerate() {
            if m.line != line_idx {
                break;
            }
            let global_idx = start_pos + offset;
            out.push((m.start, m.end, global_idx == self.active_match));
        }
        out
    }
}

fn render_empty_state(ui: &mut Ui, message: &str) {
    ui.centered_and_justified(|ui| {
        ui.label(
            RichText::new(message)
                .font(FontId::new(12.5, FontFamily::Proportional))
                .color(PALETTE.text_muted),
        );
    });
}

fn language_color(lang: SourceLanguage) -> Color32 {
    match lang {
        SourceLanguage::Verilog => Color32::from_rgb(0x38, 0xBD, 0xF8),
        SourceLanguage::SystemVerilog => Color32::from_rgb(0x2D, 0xD4, 0xBF),
        SourceLanguage::Xdc => Color32::from_rgb(0xFB, 0xBF, 0x24),
        SourceLanguage::Makefile => Color32::from_rgb(0xA7, 0x8B, 0xFA),
        SourceLanguage::Shell | SourceLanguage::Python => Color32::from_rgb(0x34, 0xD3, 0x99),
        SourceLanguage::Cpp
        | SourceLanguage::Web
        | SourceLanguage::Markdown
        | SourceLanguage::Plain => Color32::from_rgb(0x94, 0xA3, 0xB8),
    }
}

fn strip_group_prefix(rel_path: &str, group: FileGroup) -> &str {
    match group {
        FileGroup::Rtl => rel_path.strip_prefix("rtl/").unwrap_or(rel_path),
        FileGroup::Testbench => rel_path.strip_prefix("tb/").unwrap_or(rel_path),
        FileGroup::Constraints => rel_path.strip_prefix("xdc/").unwrap_or(rel_path),
        FileGroup::Scripts => rel_path.strip_prefix("scripts/").unwrap_or(rel_path),
        FileGroup::Other => rel_path,
    }
}

fn paint_language_pill(ui: &mut Ui, lang: SourceLanguage) {
    let color = language_color(lang);
    let label = lang.label();
    let font = font_medium(11.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), color);
    let size = Vec2::new(galley.size().x + 14.0, 20.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let radius = CornerRadius::same(10);
        painter.rect_filled(rect, radius, with_alpha(color, 30));
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.0_f32, with_alpha(color, 92)),
            StrokeKind::Inside,
        );
        painter.text(rect.center(), Align2::CENTER_CENTER, label, font, color);
    }
}

fn paint_truncated_text(
    painter: &egui::Painter,
    left_center: Pos2,
    max_width: f32,
    text: &str,
    font: FontId,
    color: Color32,
) {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat::simple(font, color));
    job.wrap.max_width = max_width.max(12.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = painter.layout_job(job);
    let pos = Pos2::new(left_center.x, left_center.y - galley.size().y * 0.5);
    painter.galley(pos, galley, color);
}

#[derive(Debug, Clone, Copy, Default)]
struct CompactBtnAnim {
    hover: f32,
    press: f32,
}

/// Compact `28x28` tactile square toolbar button (for `A-`, `A+`, `↑`, `↓`).
fn compact_tool_button(
    ui: &mut Ui,
    id_salt: &str,
    label: &str,
    enabled: bool,
    motion: &mut MotionTracker,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(28.0, 28.0), sense);

    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let anim_id = ui.make_persistent_id(("fpga_compact_tool_btn", id_salt));
    let mut anim = ui
        .ctx()
        .data_mut(|d| d.get_temp::<CompactBtnAnim>(anim_id).unwrap_or_default());
    motion.step_exp(
        &mut anim.hover,
        if enabled && response.hovered() {
            1.0
        } else {
            0.0
        },
        22.0,
    );
    motion.step_exp(
        &mut anim.press,
        if enabled && response.is_pointer_button_down_on() {
            1.0
        } else {
            0.0
        },
        34.0,
    );
    ui.ctx().data_mut(|d| d.insert_temp(anim_id, anim));

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let draw_rect = rect.shrink(1.0 * anim.press);
        let radius = CornerRadius::same(7);

        let mut bg = lerp_color(PALETTE.bg_card, PALETTE.bg_card_hover, anim.hover);
        let mut border = lerp_color(PALETTE.stroke_subtle, PALETTE.stroke_strong, anim.hover);
        let mut fg = lerp_color(PALETTE.text_secondary, PALETTE.text_primary, anim.hover);

        if !enabled {
            bg = bg.gamma_multiply(0.45);
            border = border.gamma_multiply(0.42);
            fg = PALETTE.text_muted;
        }

        painter.rect_filled(draw_rect, radius, bg);
        painter.rect_stroke(
            draw_rect,
            radius,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
        painter.text(
            draw_rect.center(),
            Align2::CENTER_CENTER,
            label,
            font_medium(12.0),
            fg,
        );
    }

    response
}

fn find_file_index(files: &[ProjectFile], raw_path: &str) -> Option<usize> {
    let normalized = raw_path
        .trim()
        .replace('\\', "/")
        .trim_start_matches("./")
        .to_owned();
    if normalized.is_empty() {
        return None;
    }

    // 1. Exact relative path match.
    if let Some(idx) = files.iter().position(|f| f.rel_path == normalized) {
        return Some(idx);
    }

    // 2. Path-boundary suffix match (either `f.rel_path` ends with `/<query>` or vice versa).
    let suffix = format!("/{normalized}");
    if let Some(idx) = files
        .iter()
        .position(|f| f.rel_path.ends_with(&suffix) || normalized.ends_with(&format!("/{}", f.rel_path)))
    {
        return Some(idx);
    }

    // 3. Exact filename match (e.g. `top.v`).
    if let Some(idx) = files.iter().position(|f| f.name == normalized) {
        return Some(idx);
    }

    // 4. Plain suffix fallback.
    files.iter().position(|f| f.rel_path.ends_with(&normalized))
}

fn find_search_matches(lines: &[HighlightedLine], query: &str) -> Vec<SearchMatch> {
    if query.is_empty() {
        return Vec::new();
    }
    let needle = query.to_ascii_lowercase();
    let needle_len = needle.len();
    let mut matches = Vec::new();

    for (line_idx, line) in lines.iter().enumerate() {
        if line.text.len() < needle_len {
            continue;
        }
        // ASCII case-folding preserves exact UTF-8 byte offsets for both ASCII and CJK text.
        let haystack = line.text.to_ascii_lowercase();
        let mut cursor = 0;
        while cursor + needle_len <= haystack.len() {
            let Some(rel) = haystack[cursor..].find(&needle) else {
                break;
            };
            let start = cursor + rel;
            let end = start + needle_len;
            if line.text.is_char_boundary(start) && line.text.is_char_boundary(end) {
                matches.push(SearchMatch {
                    line: line_idx,
                    start,
                    end,
                });
            }
            cursor = end;
        }
    }

    matches
}

fn build_line_layout_job(
    line: &HighlightedLine,
    font_id: &FontId,
    line_matches: &[(usize, usize, bool)],
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;

    let text = line.text.as_str();
    let len = text.len();
    if len == 0 {
        return job;
    }

    let mut pos = 0;
    for span in &line.spans {
        let start = span.start.min(len);
        let end = span.end.min(len);
        if start >= end || !text.is_char_boundary(start) || !text.is_char_boundary(end) {
            continue;
        }
        if start > pos && text.is_char_boundary(pos) {
            append_segment_with_matches(
                &mut job,
                text,
                pos..start,
                PALETTE.text_primary,
                font_id,
                line_matches,
            );
        }
        let seg_start = start.max(pos);
        if seg_start < end && text.is_char_boundary(seg_start) {
            append_segment_with_matches(
                &mut job,
                text,
                seg_start..end,
                token_color(span.kind),
                font_id,
                line_matches,
            );
            pos = end;
        }
    }

    if pos < len && text.is_char_boundary(pos) {
        append_segment_with_matches(
            &mut job,
            text,
            pos..len,
            PALETTE.text_primary,
            font_id,
            line_matches,
        );
    }

    job
}

fn append_segment_with_matches(
    job: &mut LayoutJob,
    text: &str,
    range: std::ops::Range<usize>,
    fg_color: Color32,
    font_id: &FontId,
    line_matches: &[(usize, usize, bool)],
) {
    if line_matches.is_empty() {
        job.append(
            &text[range],
            0.0,
            TextFormat::simple(font_id.clone(), fg_color),
        );
        return;
    }

    let mut cursor = range.start;
    for &(m_start, m_end, is_active) in line_matches {
        if m_end <= cursor {
            continue;
        }
        if m_start >= range.end {
            break;
        }
        let ov_start = cursor.max(m_start);
        let ov_end = range.end.min(m_end);

        if ov_start > cursor && text.is_char_boundary(cursor) && text.is_char_boundary(ov_start) {
            job.append(
                &text[cursor..ov_start],
                0.0,
                TextFormat::simple(font_id.clone(), fg_color),
            );
        }

        if ov_start < ov_end && text.is_char_boundary(ov_start) && text.is_char_boundary(ov_end) {
            let (match_fg, match_bg) = if is_active {
                (
                    Color32::from_rgb(0x0B, 0x0E, 0x14),
                    Color32::from_rgba_unmultiplied(251, 191, 36, 140),
                )
            } else {
                (
                    Color32::from_rgb(0xFE, 0xF9, 0xE7),
                    Color32::from_rgba_unmultiplied(251, 191, 36, 75),
                )
            };
            let mut fmt = TextFormat::simple(font_id.clone(), match_fg);
            fmt.background = match_bg;
            job.append(&text[ov_start..ov_end], 0.0, fmt);
            cursor = ov_end;
        }
    }

    if cursor < range.end && text.is_char_boundary(cursor) && text.is_char_boundary(range.end) {
        job.append(
            &text[cursor..range.end],
            0.0,
            TextFormat::simple(font_id.clone(), fg_color),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_file(rel: &str, group: FileGroup, lang: SourceLanguage) -> ProjectFile {
        let name = rel.rsplit('/').next().unwrap_or(rel).to_owned();
        ProjectFile {
            rel_path: rel.to_owned(),
            abs_path: PathBuf::from(format!("/tmp/lab/{rel}")),
            name,
            group,
            lang,
            size_bytes: 512,
        }
    }

    #[test]
    fn find_file_index_matches_exact_suffix_and_partial_paths() {
        let files = vec![
            dummy_file("rtl/top.v", FileGroup::Rtl, SourceLanguage::Verilog),
            dummy_file("rtl/my_top.v", FileGroup::Rtl, SourceLanguage::Verilog),
            dummy_file("tb/tb_top.sv", FileGroup::Testbench, SourceLanguage::SystemVerilog),
            dummy_file("Makefile", FileGroup::Other, SourceLanguage::Makefile),
        ];

        assert_eq!(find_file_index(&files, "rtl/top.v"), Some(0));
        assert_eq!(find_file_index(&files, "./rtl/top.v"), Some(0));
        assert_eq!(find_file_index(&files, "top.v"), Some(0));
        assert_eq!(find_file_index(&files, "/Users/me/labs/test/tb/tb_top.sv"), Some(2));
        assert_eq!(find_file_index(&files, "Makefile"), Some(3));
        assert_eq!(find_file_index(&files, "missing.v"), None);
    }

    #[test]
    fn strip_group_prefix_removes_only_matching_folder() {
        assert_eq!(strip_group_prefix("rtl/top.v", FileGroup::Rtl), "top.v");
        assert_eq!(
            strip_group_prefix("rtl/sub/alu.v", FileGroup::Rtl),
            "sub/alu.v"
        );
        assert_eq!(
            strip_group_prefix("tb/tb_top.sv", FileGroup::Testbench),
            "tb_top.sv"
        );
        assert_eq!(
            strip_group_prefix("scope/index.html", FileGroup::Other),
            "scope/index.html"
        );
    }

    #[test]
    fn search_matches_handles_ascii_case_and_cjk_safely() {
        let lines = vec![
            HighlightedLine {
                text: "module top (input wire CLK, input wire clk_en); // 时钟入口".to_owned(),
                spans: Vec::new(),
            },
            HighlightedLine {
                text: "  // 时钟分频器".to_owned(),
                spans: Vec::new(),
            },
        ];

        let clk_matches = find_search_matches(&lines, "clk");
        assert_eq!(clk_matches.len(), 2);
        assert_eq!(&lines[0].text[clk_matches[0].start..clk_matches[0].end], "CLK");
        assert_eq!(&lines[0].text[clk_matches[1].start..clk_matches[1].end], "clk");

        let cjk_matches = find_search_matches(&lines, "时钟");
        assert_eq!(cjk_matches.len(), 2);
        assert_eq!(cjk_matches[0].line, 0);
        assert_eq!(cjk_matches[1].line, 1);
        assert_eq!(&lines[1].text[cjk_matches[1].start..cjk_matches[1].end], "时钟");
    }

    #[test]
    fn layout_job_splits_spans_across_search_matches_without_wrapping() {
        let lines = highlight_document("wire clk_100m; // 时钟\n", SourceLanguage::Verilog);
        assert_eq!(lines.len(), 1);
        let matches = find_search_matches(&lines, "clk");
        assert_eq!(matches.len(), 1);

        let font = FontId::new(12.5, FontFamily::Monospace);
        let job = build_line_layout_job(
            &lines[0],
            &font,
            &[(matches[0].start, matches[0].end, true)],
        );
        assert_eq!(job.text, lines[0].text);
        assert!(job.wrap.max_width.is_infinite());
        assert!(job.sections.iter().any(|s| s.format.background != Color32::TRANSPARENT));
    }
}
