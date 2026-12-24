use std::hash::Hash;

use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Id, Key, Layout,
    Margin, Mesh, Order, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui,
    UiBuilder, Vec2,
};

use crate::models::TargetSafety;
use crate::motion::{ease_out_cubic, lerp_color, with_alpha, MotionTracker, Spring1D};
use crate::theme::{font_medium, PALETTE};

/// Semantic visual tone for `action_button`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonTone {
    Primary,
    Secondary,
    Success,
    Danger,
    Subtle,
}

/// Configuration for a custom-painted tactile action button.
#[derive(Debug, Clone, Copy)]
pub struct ActionButtonConfig<'a> {
    pub label: &'a str,
    pub subtitle: Option<&'a str>,
    pub tone: ButtonTone,
    pub enabled: bool,
    pub running: bool,
    pub min_size: Vec2,
}

#[derive(Debug, Clone, Copy, Default)]
struct ButtonAnimState {
    hover: f32,
    press: f32,
}

fn load_button_anim(ctx: &egui::Context, id: Id) -> ButtonAnimState {
    ctx.data_mut(|d| d.get_temp::<ButtonAnimState>(id).unwrap_or_default())
}

fn store_button_anim(ctx: &egui::Context, id: Id, state: ButtonAnimState) {
    ctx.data_mut(|d| d.insert_temp(id, state));
}

struct ToneColors {
    bg_idle: Color32,
    bg_hover: Color32,
    border_idle: Color32,
    border_hover: Color32,
    fg_idle: Color32,
    fg_hover: Color32,
    sub_color: Color32,
    shimmer_tint: Color32,
}

fn tone_colors(tone: ButtonTone) -> ToneColors {
    match tone {
        ButtonTone::Primary => ToneColors {
            bg_idle: Color32::from_rgba_unmultiplied(56, 189, 248, 38),
            bg_hover: Color32::from_rgba_unmultiplied(56, 189, 248, 64),
            border_idle: Color32::from_rgba_unmultiplied(56, 189, 248, 118),
            border_hover: Color32::from_rgba_unmultiplied(125, 211, 252, 200),
            fg_idle: Color32::from_rgb(0xE0, 0xF2, 0xFE),
            fg_hover: Color32::WHITE,
            sub_color: Color32::from_rgba_unmultiplied(186, 230, 253, 185),
            shimmer_tint: Color32::from_rgb(0xBA, 0xE6, 0xFD),
        },
        ButtonTone::Secondary => ToneColors {
            bg_idle: PALETTE.bg_card,
            bg_hover: PALETTE.bg_card_hover,
            border_idle: PALETTE.stroke_subtle,
            border_hover: PALETTE.stroke_strong,
            fg_idle: PALETTE.text_primary,
            fg_hover: Color32::WHITE,
            sub_color: PALETTE.text_secondary,
            shimmer_tint: PALETTE.accent,
        },
        ButtonTone::Success => ToneColors {
            bg_idle: Color32::from_rgba_unmultiplied(52, 211, 153, 34),
            bg_hover: Color32::from_rgba_unmultiplied(52, 211, 153, 58),
            border_idle: Color32::from_rgba_unmultiplied(52, 211, 153, 112),
            border_hover: Color32::from_rgba_unmultiplied(110, 231, 183, 195),
            fg_idle: Color32::from_rgb(0xD1, 0xFA, 0xE5),
            fg_hover: Color32::WHITE,
            sub_color: Color32::from_rgba_unmultiplied(167, 243, 208, 185),
            shimmer_tint: PALETTE.success,
        },
        ButtonTone::Danger => ToneColors {
            bg_idle: Color32::from_rgba_unmultiplied(248, 113, 113, 36),
            bg_hover: Color32::from_rgba_unmultiplied(248, 113, 113, 66),
            border_idle: Color32::from_rgba_unmultiplied(248, 113, 113, 120),
            border_hover: Color32::from_rgba_unmultiplied(252, 165, 165, 210),
            fg_idle: Color32::from_rgb(0xFE, 0xE2, 0xE2),
            fg_hover: Color32::WHITE,
            sub_color: Color32::from_rgba_unmultiplied(254, 202, 202, 185),
            shimmer_tint: PALETTE.danger,
        },
        ButtonTone::Subtle => ToneColors {
            bg_idle: Color32::from_rgb(0x15, 0x1A, 0x24),
            bg_hover: Color32::from_rgb(0x1D, 0x24, 0x33),
            border_idle: PALETTE.stroke_subtle,
            border_hover: PALETTE.stroke_strong,
            fg_idle: PALETTE.text_secondary,
            fg_hover: PALETTE.text_primary,
            sub_color: PALETTE.text_muted,
            shimmer_tint: PALETTE.accent,
        },
    }
}

/// Paints a smooth diagonal gradient shimmer band clipped inside `rect`.
fn paint_shimmer_band(
    painter: &Painter,
    rect: Rect,
    phase: f32,
    tint: Color32,
    peak_alpha: u8,
) {
    if rect.width() <= 4.0 || rect.height() <= 4.0 {
        return;
    }

    let clipped = painter.with_clip_rect(rect.shrink(1.0));
    let band_half_w = (rect.width() * 0.28).clamp(24.0, 56.0);
    let slant = (rect.height() * 0.35).clamp(6.0, 18.0);
    let travel = rect.width() + band_half_w * 2.4 + slant;
    let center_x = rect.left() - band_half_w * 1.2 + travel * phase;

    let transparent = with_alpha(tint, 0);
    let peak = with_alpha(tint, peak_alpha);

    let top = rect.top();
    let bot = rect.bottom();

    let x_l_top = center_x - band_half_w + slant;
    let x_c_top = center_x + slant;
    let x_r_top = center_x + band_half_w + slant;

    let x_l_bot = center_x - band_half_w;
    let x_c_bot = center_x;
    let x_r_bot = center_x + band_half_w;

    let mut mesh = Mesh::default();
    let uv = egui::epaint::WHITE_UV;
    mesh.vertices.push(egui::epaint::Vertex {
        pos: Pos2::new(x_l_top, top),
        uv,
        color: transparent,
    }); // 0
    mesh.vertices.push(egui::epaint::Vertex {
        pos: Pos2::new(x_c_top, top),
        uv,
        color: peak,
    }); // 1
    mesh.vertices.push(egui::epaint::Vertex {
        pos: Pos2::new(x_r_top, top),
        uv,
        color: transparent,
    }); // 2
    mesh.vertices.push(egui::epaint::Vertex {
        pos: Pos2::new(x_l_bot, bot),
        uv,
        color: transparent,
    }); // 3
    mesh.vertices.push(egui::epaint::Vertex {
        pos: Pos2::new(x_c_bot, bot),
        uv,
        color: peak,
    }); // 4
    mesh.vertices.push(egui::epaint::Vertex {
        pos: Pos2::new(x_r_bot, bot),
        uv,
        color: transparent,
    }); // 5

    // Left fade-in quad (0-1-4-3)
    mesh.add_triangle(0, 1, 4);
    mesh.add_triangle(0, 4, 3);
    // Right fade-out quad (1-2-5-4)
    mesh.add_triangle(1, 2, 5);
    mesh.add_triangle(1, 5, 4);

    clipped.add(Shape::mesh(mesh));
}

/// Custom-painted tactile action button with 140ms hover smoothing, 1.5px press inset,
/// optional muted subtitle, and animated running shimmer highlight.
pub fn action_button(
    ui: &mut Ui,
    id_salt: impl Hash,
    cfg: ActionButtonConfig<'_>,
    motion: &mut MotionTracker,
) -> Response {
    let label_size = if cfg.subtitle.is_some() { 13.0 } else { 12.5 };
    let label_font = font_medium(label_size);
    let sub_font = FontId::new(10.8, FontFamily::Proportional);

    let label_galley = ui.painter().layout_no_wrap(
        cfg.label.to_owned(),
        label_font.clone(),
        PALETTE.text_primary,
    );
    let sub_galley = cfg.subtitle.map(|s| {
        ui.painter()
            .layout_no_wrap(s.to_owned(), sub_font.clone(), PALETTE.text_secondary)
    });

    let text_w = label_galley
        .size()
        .x
        .max(sub_galley.as_ref().map_or(0.0, |g| g.size().x));
    let natural_h: f32 = if sub_galley.is_some() {
        44.0
    } else {
        (label_galley.size().y + 10.0).max(24.0)
    };
    let desired = Vec2::new(
        (text_w + 22.0).max(cfg.min_size.x),
        natural_h.max(cfg.min_size.y),
    );

    let sense = if cfg.enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(desired, sense);

    if cfg.enabled && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let anim_id = ui.make_persistent_id(("fpga_action_btn", id_salt));
    let mut anim = load_button_anim(ui.ctx(), anim_id);
    let hover_target = if cfg.enabled && response.hovered() {
        1.0
    } else {
        0.0
    };
    let press_target = if cfg.enabled && response.is_pointer_button_down_on() {
        1.0
    } else {
        0.0
    };
    // ~140ms hover settle (rate 22), ~90ms crisp press settle (rate 34).
    motion.step_exp(&mut anim.hover, hover_target, 22.0);
    motion.step_exp(&mut anim.press, press_target, 34.0);
    store_button_anim(ui.ctx(), anim_id, anim);

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let colors = tone_colors(cfg.tone);
        let inset = 1.5 * anim.press;
        let draw_rect = rect.shrink(inset);
        let radius = CornerRadius::same(8);

        let mut bg = lerp_color(colors.bg_idle, colors.bg_hover, anim.hover);
        let mut border = lerp_color(colors.border_idle, colors.border_hover, anim.hover);
        let mut fg = lerp_color(colors.fg_idle, colors.fg_hover, anim.hover);
        let mut sub_fg = colors.sub_color;

        if cfg.running {
            let glow = motion.pulse_alpha(0.55, 0.98, 0.9);
            let active_tint = if matches!(cfg.tone, ButtonTone::Danger) {
                PALETTE.danger
            } else {
                PALETTE.accent
            };
            bg = lerp_color(bg, with_alpha(active_tint, 52), 0.55);
            border = with_alpha(active_tint, (255.0 * glow).round() as u8);
            fg = Color32::WHITE;
        }

        if !cfg.enabled && !cfg.running {
            bg = bg.gamma_multiply(0.45);
            border = border.gamma_multiply(0.42);
            fg = PALETTE.text_muted;
            sub_fg = PALETTE.text_muted.gamma_multiply(0.75);
        } else if anim.press > 0.01 {
            // Subtle darken on physical press.
            bg = lerp_color(bg, PALETTE.bg_terminal, 0.16 * anim.press);
        }

        painter.rect_filled(draw_rect, radius, bg);

        // Animated diagonal shimmer highlight while running.
        if cfg.running {
            let phase = motion.shimmer_phase(0.78);
            paint_shimmer_band(painter, draw_rect, phase, colors.shimmer_tint, 56);
        }

        // Subtle 1px top inner specular highlight for keycap depth on primary/success tones.
        if cfg.enabled
            && matches!(cfg.tone, ButtonTone::Primary | ButtonTone::Success | ButtonTone::Danger)
            && draw_rect.width() > 24.0
        {
            let top_alpha = (18.0 + 12.0 * anim.hover * (1.0 - anim.press)) as u8;
            painter.line_segment(
                [
                    Pos2::new(draw_rect.left() + 10.0, draw_rect.top() + 1.5),
                    Pos2::new(draw_rect.right() - 10.0, draw_rect.top() + 1.5),
                ],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, top_alpha)),
            );
        }

        painter.rect_stroke(
            draw_rect,
            radius,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );

        // Paint label & optional subtitle with optical vertical balance.
        let center = draw_rect.center();
        if let Some(sub_text) = cfg.subtitle {
            let label_pos = Pos2::new(center.x, center.y - 7.5);
            let sub_pos = Pos2::new(center.x, center.y + 8.5);
            painter.text(
                label_pos,
                Align2::CENTER_CENTER,
                cfg.label,
                label_font,
                fg,
            );
            painter.text(
                sub_pos,
                Align2::CENTER_CENTER,
                sub_text,
                sub_font,
                sub_fg,
            );
        } else {
            painter.text(center, Align2::CENTER_CENTER, cfg.label, label_font, fg);
        }
    }

    response
}

/// Compact pill button for custom Makefile targets (e.g. `verify`, `probe`, `scope`).
pub fn chip_button(
    ui: &mut Ui,
    label: &str,
    safety: TargetSafety,
    enabled: bool,
    running: bool,
    motion: &mut MotionTracker,
) -> Response {
    let font = FontId::new(12.0, FontFamily::Monospace);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), PALETTE.text_primary);

    let has_dot = matches!(safety, TargetSafety::Dangerous) || running;
    let dot_space = if has_dot { 12.0 } else { 0.0 };
    let desired = Vec2::new((galley.size().x + 22.0 + dot_space).max(56.0), 26.0);

    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(desired, sense);

    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let anim_id = ui.make_persistent_id(("fpga_chip_btn", label));
    let mut anim = load_button_anim(ui.ctx(), anim_id);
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
    store_button_anim(ui.ctx(), anim_id, anim);

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let draw_rect = rect.shrink(1.0 * anim.press);
        let radius = CornerRadius::same(13);

        let (bg_idle, bg_hover, bd_idle, bd_hover, fg_idle, fg_hover) = match safety {
            TargetSafety::Dangerous => (
                Color32::from_rgba_unmultiplied(248, 113, 113, 24),
                Color32::from_rgba_unmultiplied(248, 113, 113, 46),
                Color32::from_rgba_unmultiplied(248, 113, 113, 105),
                Color32::from_rgba_unmultiplied(252, 165, 165, 190),
                Color32::from_rgb(0xFE, 0xCA, 0xCA),
                Color32::WHITE,
            ),
            TargetSafety::ConfirmRecommended => (
                PALETTE.bg_card,
                PALETTE.bg_card_hover,
                Color32::from_rgba_unmultiplied(251, 191, 36, 60),
                Color32::from_rgba_unmultiplied(251, 191, 36, 135),
                PALETTE.text_primary,
                Color32::WHITE,
            ),
            TargetSafety::Normal => (
                PALETTE.bg_card,
                PALETTE.bg_card_hover,
                PALETTE.stroke_subtle,
                PALETTE.stroke_strong,
                PALETTE.text_secondary,
                PALETTE.text_primary,
            ),
        };

        let mut bg = lerp_color(bg_idle, bg_hover, anim.hover);
        let mut border = lerp_color(bd_idle, bd_hover, anim.hover);
        let mut fg = lerp_color(fg_idle, fg_hover, anim.hover);

        if running {
            let glow = motion.pulse_alpha(0.55, 0.95, 0.95);
            bg = lerp_color(bg, PALETTE.accent_dim, 0.65);
            border = with_alpha(PALETTE.accent, (255.0 * glow).round() as u8);
            fg = Color32::WHITE;
        } else if !enabled {
            bg = bg.gamma_multiply(0.5);
            border = border.gamma_multiply(0.45);
            fg = PALETTE.text_muted;
        }

        painter.rect_filled(draw_rect, radius, bg);

        if running {
            let phase = motion.shimmer_phase(0.85);
            paint_shimmer_band(painter, draw_rect, phase, PALETTE.accent, 52);
        }

        painter.rect_stroke(
            draw_rect,
            radius,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );

        let content_w = galley.size().x + dot_space;
        let start_x = draw_rect.center().x - content_w * 0.5;
        if has_dot {
            let dot_color = if running {
                PALETTE.accent
            } else {
                PALETTE.danger
            };
            let dot_center = Pos2::new(start_x + 3.5, draw_rect.center().y);
            if running {
                status_dot(painter, dot_center, dot_color, true, motion);
            } else {
                painter.circle_filled(dot_center, 2.8, dot_color);
            }
        }

        painter.text(
            Pos2::new(start_x + dot_space, draw_rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            fg,
        );
    }

    response
}

/// Recessed dark segmented capsule with a spring-animated sliding active pill.
/// Clicking rapidly smoothly redirects the pill while preserving momentum.
pub fn segmented_control<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: Id,
    options: &[(T, &str)],
    current: &mut T,
    spring: &mut Spring1D,
    motion: &mut MotionTracker,
) -> bool {
    if options.is_empty() {
        return false;
    }

    let font = font_medium(12.0);
    let max_label_w = options
        .iter()
        .map(|(_, text)| {
            ui.painter()
                .layout_no_wrap((*text).to_owned(), font.clone(), PALETTE.text_primary)
                .size()
                .x
        })
        .fold(40.0_f32, f32::max);

    let pad = 3.0;
    let seg_w = (max_label_w + 20.0).max(56.0);
    let total_w = seg_w * options.len() as f32 + pad * 2.0;
    let height = 28.0;

    let (track_rect, _) = ui.allocate_exact_size(Vec2::new(total_w, height), Sense::hover());
    let inner_rect = track_rect.shrink(pad);

    let mut selected_idx = options
        .iter()
        .position(|(val, _)| val == current)
        .unwrap_or(0);
    let mut changed = false;

    // Register per-segment interactions first so we update the spring target immediately on click.
    let mut hovered_idx: Option<usize> = None;
    for (idx, (val, _)) in options.iter().enumerate() {
        let seg_rect = Rect::from_min_size(
            Pos2::new(inner_rect.left() + idx as f32 * seg_w, inner_rect.top()),
            Vec2::new(seg_w, inner_rect.height()),
        );
        let resp = ui.interact(seg_rect, id.with(idx), Sense::click());
        if resp.hovered() {
            hovered_idx = Some(idx);
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.clicked() && *current != *val {
            *current = *val;
            selected_idx = idx;
            changed = true;
        }
    }

    spring.set_target(selected_idx as f32);
    let animated_pos = motion
        .step_spring(spring)
        .clamp(0.0, (options.len() - 1) as f32);

    if ui.is_rect_visible(track_rect) {
        let painter = ui.painter();

        // Recessed capsule track.
        painter.rect_filled(track_rect, CornerRadius::same(8), PALETTE.bg_terminal);
        painter.rect_stroke(
            track_rect,
            CornerRadius::same(8),
            Stroke::new(1.0_f32, PALETTE.stroke_subtle),
            StrokeKind::Inside,
        );

        // Sliding active pill driven by Spring1D.
        let pill_rect = Rect::from_min_size(
            Pos2::new(
                inner_rect.left() + animated_pos * seg_w,
                inner_rect.top(),
            ),
            Vec2::new(seg_w, inner_rect.height()),
        );
        let pill_fill = Color32::from_rgb(0x23, 0x2C, 0x3F);
        painter.rect_filled(pill_rect, CornerRadius::same(6), pill_fill);
        painter.line_segment(
            [
                Pos2::new(pill_rect.left() + 6.0, pill_rect.top() + 1.0),
                Pos2::new(pill_rect.right() - 6.0, pill_rect.top() + 1.0),
            ],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
        );
        painter.rect_stroke(
            pill_rect,
            CornerRadius::same(6),
            Stroke::new(1.0_f32, PALETTE.stroke_strong),
            StrokeKind::Inside,
        );

        // Segment labels smoothly brighten as the pill glides underneath.
        for (idx, (_, label)) in options.iter().enumerate() {
            let seg_center = Pos2::new(
                inner_rect.left() + (idx as f32 + 0.5) * seg_w,
                inner_rect.center().y,
            );
            let proximity = (1.0 - (animated_pos - idx as f32).abs()).clamp(0.0, 1.0);
            let base_color = if hovered_idx == Some(idx) {
                PALETTE.text_primary
            } else {
                PALETTE.text_muted
            };
            let color = lerp_color(base_color, Color32::WHITE, proximity);
            painter.text(seg_center, Align2::CENTER_CENTER, *label, font.clone(), color);
        }
    }

    changed
}

/// Elevated metric card with crisp title row, fixed height, and optional badge pill.
pub fn metric_card(
    ui: &mut Ui,
    title: &str,
    badge: Option<(&str, Color32)>,
    fixed_inner_height: f32,
    add_contents: impl FnOnce(&mut Ui),
) {
    Frame::default()
        .fill(PALETTE.bg_card)
        .stroke(Stroke::new(1.0_f32, PALETTE.stroke_subtle))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            let w = ui.available_width();
            let h = if fixed_inner_height > 0.0 {
                fixed_inner_height
            } else {
                ui.available_height()
            };
            ui.allocate_ui_with_layout(Vec2::new(w, h), Layout::top_down(Align::LEFT), |ui| {
                ui.set_min_size(Vec2::new(w, h));
                ui.set_max_size(Vec2::new(w, h));

                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(title)
                            .font(font_medium(12.5))
                            .color(PALETTE.text_secondary),
                    );

                    if let Some((badge_text, badge_color)) = badge {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            paint_inline_pill(ui, badge_text, badge_color);
                        });
                    }
                });

                ui.add_space(10.0);
                add_contents(ui);
            });
        });
}

fn paint_inline_pill(ui: &mut Ui, text: &str, color: Color32) {
    let font = font_medium(11.0);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), color);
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
        painter.text(rect.center(), Align2::CENTER_CENTER, text, font, color);
    }
}

/// Custom-painted rounded progress bar with subtle top-edge sheen.
pub fn animated_progress_bar(ui: &mut Ui, ratio: f32, fill_color: Color32, height: f32) {
    let h = height.max(4.0);
    let w = ui.available_width().max(24.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());

    if !ui.is_rect_visible(rect) {
        return;
    }

    let painter = ui.painter();
    let r = (h * 0.5).round().clamp(2.0, 12.0) as u8;
    let radius = CornerRadius::same(r);

    // Recessed track.
    painter.rect_filled(rect, radius, PALETTE.bg_terminal);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 12)),
        StrokeKind::Inside,
    );

    let clamped = ratio.clamp(0.0, 1.0);
    if clamped > 0.0 {
        let inner = rect.shrink(1.0);
        let fill_w = (inner.width() * clamped).max(inner.height().min(inner.width()));
        let fill_rect = Rect::from_min_size(inner.min, Vec2::new(fill_w, inner.height()));
        let inner_r = (inner.height() * 0.5).round().clamp(1.0, 11.0) as u8;

        painter.rect_filled(fill_rect, CornerRadius::same(inner_r), fill_color);

        // Subtle luminous top highlight along the bar.
        if fill_rect.width() > 6.0 && fill_rect.height() >= 4.0 {
            painter.line_segment(
                [
                    Pos2::new(fill_rect.left() + 2.0, fill_rect.top() + 0.8),
                    Pos2::new(fill_rect.right() - 2.0, fill_rect.top() + 0.8),
                ],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 52)),
            );
        }
    }
}

/// Compact semantic status badge showing `✓` (Emerald), `✗` (Coral), or `–` (Muted).
pub fn status_badge(ui: &mut Ui, label: &str, ok: Option<bool>) {
    let (icon, fg, bg, border) = match ok {
        Some(true) => (
            "✓",
            PALETTE.success,
            PALETTE.success_dim,
            with_alpha(PALETTE.success, 96),
        ),
        Some(false) => (
            "✗",
            PALETTE.danger,
            PALETTE.danger_dim,
            with_alpha(PALETTE.danger, 102),
        ),
        None => (
            "–",
            PALETTE.text_muted,
            Color32::from_rgba_unmultiplied(148, 163, 184, 18),
            PALETTE.stroke_subtle,
        ),
    };

    let text = format!("{icon} {label}");
    let font = font_medium(11.5);
    let galley = ui.painter().layout_no_wrap(text.clone(), font.clone(), fg);
    let size = Vec2::new(galley.size().x + 16.0, 22.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let radius = CornerRadius::same(11);
        painter.rect_filled(rect, radius, bg);
        painter.rect_stroke(rect, radius, Stroke::new(1.0_f32, border), StrokeKind::Inside);
        painter.text(rect.center(), Align2::CENTER_CENTER, text, font, fg);
    }
}

/// Hardware-inspired LED status dot with concentric soft halo glow and optional smooth breathing.
pub fn status_dot(
    painter: &Painter,
    center: Pos2,
    color: Color32,
    breathing: bool,
    motion: &mut MotionTracker,
) {
    let halo_factor = if breathing {
        motion.pulse_alpha(0.35, 1.0, 0.72)
    } else {
        0.55
    };

    // Outer ambient glow.
    painter.circle_filled(
        center,
        7.0,
        with_alpha(color, (44.0 * halo_factor).round() as u8),
    );
    // Inner bloom ring.
    painter.circle_filled(
        center,
        4.6,
        with_alpha(color, (86.0 * halo_factor).round() as u8),
    );
    // Crisp LED core.
    painter.circle_filled(center, 3.1, color);
    // Tiny bright specular center.
    painter.circle_filled(
        Pos2::new(center.x - 0.6, center.y - 0.6),
        1.0,
        Color32::from_rgba_unmultiplied(255, 255, 255, 120),
    );
}

/// Centered modal confirmation dialog with smooth backdrop dim and 0.95 -> 1.0 scale-in entrance.
/// Returns `Some(true)` on confirm, `Some(false)` on cancel/Esc/backdrop click, `None` while open.
pub fn confirm_modal(
    ctx: &egui::Context,
    open_anim: &mut f32,
    title: &str,
    body: &str,
    confirm_label: &str,
    danger: bool,
    motion: &mut MotionTracker,
) -> Option<bool> {
    motion.step_exp(open_anim, 1.0, 22.0);
    let eased = ease_out_cubic(*open_anim);
    let alpha = eased.clamp(0.0, 1.0);
    let scale = 0.95 + 0.05 * eased;
    let y_shift = (1.0 - eased) * 8.0;

    let mut decision: Option<bool> = None;

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        decision = Some(false);
    }

    let screen_rect = ctx.screen_rect();
    let base_w = 420.0_f32.min((screen_rect.width() - 48.0).max(260.0));
    let base_h = 192.0_f32;
    let card_size = Vec2::new(base_w * scale, base_h * scale);
    let card_center = Pos2::new(screen_rect.center().x, screen_rect.center().y + y_shift);
    let card_rect = Rect::from_center_size(card_center, card_size);

    egui::Area::new(Id::new("fpga_confirm_modal_layer"))
        .order(Order::Foreground)
        .fixed_pos(screen_rect.min)
        .movable(false)
        .interactable(true)
        .show(ctx, |ui| {
            // Catch clicks anywhere on the backdrop (registered before card controls).
            let backdrop_resp = ui.allocate_rect(screen_rect, Sense::click());
            if backdrop_resp.clicked() {
                if let Some(pos) = backdrop_resp.interact_pointer_pos() {
                    if !card_rect.contains(pos) {
                        decision = Some(false);
                    }
                }
            }

            let painter = ui.painter();

            // Dimmed backdrop.
            painter.rect_filled(
                screen_rect,
                CornerRadius::ZERO,
                Color32::from_black_alpha((158.0 * alpha).round() as u8),
            );

            // Layered soft elevation shadows behind modal card.
            let card_radius = CornerRadius::same(12);
            painter.rect_filled(
                card_rect.expand(10.0).translate(Vec2::new(0.0, 8.0)),
                CornerRadius::same(18),
                Color32::from_black_alpha((54.0 * alpha).round() as u8),
            );
            painter.rect_filled(
                card_rect.expand(3.0).translate(Vec2::new(0.0, 3.0)),
                CornerRadius::same(14),
                Color32::from_black_alpha((88.0 * alpha).round() as u8),
            );

            // Card surface & border.
            let card_fill = PALETTE.bg_card.gamma_multiply(alpha);
            let accent_color = if danger {
                PALETTE.danger
            } else {
                PALETTE.accent
            };
            let border_color = lerp_color(PALETTE.stroke_strong, with_alpha(accent_color, 110), 0.35)
                .gamma_multiply(alpha);

            painter.rect_filled(card_rect, card_radius, card_fill);

            // Delicate semantic top highlight line.
            painter.line_segment(
                [
                    Pos2::new(card_rect.left() + 14.0, card_rect.top() + 1.0),
                    Pos2::new(card_rect.right() - 14.0, card_rect.top() + 1.0),
                ],
                Stroke::new(
                    1.0_f32,
                    with_alpha(accent_color, (115.0 * alpha).round() as u8),
                ),
            );

            painter.rect_stroke(
                card_rect,
                card_radius,
                Stroke::new(1.0_f32, border_color),
                StrokeKind::Inside,
            );

            // Modal interior content.
            let inner_rect = card_rect.shrink2(Vec2::new(22.0, 18.0));
            ui.scope_builder(UiBuilder::new().max_rect(inner_rect), |ui| {
                ui.multiply_opacity(alpha);

                ui.horizontal(|ui| {
                    let (dot_rect, _) =
                        ui.allocate_exact_size(Vec2::new(14.0, 18.0), Sense::hover());
                    status_dot(ui.painter(), dot_rect.center(), accent_color, danger, motion);
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(title)
                            .font(font_medium(15.5))
                            .color(PALETTE.text_primary),
                    );
                });

                ui.add_space(10.0);

                ui.label(
                    egui::RichText::new(body)
                        .font(FontId::new(13.0, FontFamily::Proportional))
                        .color(PALETTE.text_secondary),
                );

                // Push action bar cleanly to bottom-right (confirm on far right per macOS HIG).
                ui.with_layout(Layout::bottom_up(Align::RIGHT), |ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let confirm_resp = action_button(
                            ui,
                            "modal_confirm_btn",
                            ActionButtonConfig {
                                label: confirm_label,
                                subtitle: None,
                                tone: if danger {
                                    ButtonTone::Danger
                                } else {
                                    ButtonTone::Primary
                                },
                                enabled: true,
                                running: false,
                                min_size: Vec2::new(96.0, 32.0),
                            },
                            motion,
                        );
                        if confirm_resp.clicked() {
                            decision = Some(true);
                        }

                        let cancel_resp = action_button(
                            ui,
                            "modal_cancel_btn",
                            ActionButtonConfig {
                                label: "取消",
                                subtitle: None,
                                tone: ButtonTone::Secondary,
                                enabled: true,
                                running: false,
                                min_size: Vec2::new(76.0, 32.0),
                            },
                            motion,
                        );
                        if cancel_resp.clicked() {
                            decision = Some(false);
                        }
                    });
                });
            });
        });

    decision
}
