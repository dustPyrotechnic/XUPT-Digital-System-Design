use std::path::PathBuf;
use std::sync::Arc;

use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, FontTweak, Margin,
    Stroke, TextStyle, Theme, ThemePreference, Vec2, Visuals,
};

use crate::models::LogLevel;

/// Calibrated dark obsidian/slate color palette for the FPGA engineering console.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg_sidebar: Color32,
    pub bg_canvas: Color32,
    pub bg_card: Color32,
    pub bg_card_hover: Color32,
    pub bg_terminal: Color32,
    pub bg_input: Color32,
    pub stroke_subtle: Color32,
    pub stroke_strong: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_dim: Color32,
    pub success: Color32,
    pub success_dim: Color32,
    pub warn: Color32,
    pub warn_dim: Color32,
    pub danger: Color32,
    pub danger_dim: Color32,
    pub stage: Color32,
}

pub const PALETTE: Palette = Palette {
    bg_sidebar: Color32::from_rgb(0x0D, 0x10, 0x16),
    bg_canvas: Color32::from_rgb(0x13, 0x17, 0x20),
    bg_card: Color32::from_rgb(0x19, 0x1F, 0x2B),
    bg_card_hover: Color32::from_rgb(0x21, 0x29, 0x39),
    bg_terminal: Color32::from_rgb(0x0B, 0x0E, 0x14),
    bg_input: Color32::from_rgb(0x10, 0x14, 0x1E),
    // ~11.8% and ~20% white borders for crisp separation on dark obsidian surfaces.
    stroke_subtle: Color32::from_rgba_premultiplied(30, 30, 30, 30),
    stroke_strong: Color32::from_rgba_premultiplied(52, 52, 52, 52),
    text_primary: Color32::from_rgb(0xED, 0xF2, 0xF7),
    // WCAG AA calibrated secondary & muted foregrounds on bg_card (#191F2B).
    text_secondary: Color32::from_rgb(0xA7, 0xB5, 0xC8),
    text_muted: Color32::from_rgb(0x85, 0x96, 0xAD),
    accent: Color32::from_rgb(0x38, 0xBD, 0xF8),
    accent_dim: Color32::from_rgba_premultiplied(8, 28, 37, 38),
    success: Color32::from_rgb(0x34, 0xD3, 0x99),
    success_dim: Color32::from_rgba_premultiplied(7, 28, 20, 34),
    warn: Color32::from_rgb(0xFB, 0xBF, 0x24),
    warn_dim: Color32::from_rgba_premultiplied(34, 25, 5, 34),
    danger: Color32::from_rgb(0xF8, 0x71, 0x71),
    danger_dim: Color32::from_rgba_premultiplied(33, 15, 15, 34),
    stage: Color32::from_rgb(0xA7, 0x8B, 0xFA),
};

const MEDIUM_FAMILY_NAME: &str = "medium";

/// Returns a medium-weight proportional `FontId` (PingFang SC Medium on macOS).
pub fn font_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from(MEDIUM_FAMILY_NAME)))
}

/// Maps a task log severity level to its calibrated foreground color.
pub fn log_level_color(level: LogLevel) -> Color32 {
    match level {
        LogLevel::Info => Color32::from_rgb(0xD8, 0xE1, 0xEB),
        LogLevel::Stage => PALETTE.stage,
        LogLevel::Pass => PALETTE.success,
        LogLevel::Warn => PALETTE.warn,
        LogLevel::Error => PALETTE.danger,
    }
}

/// Locates macOS `PingFang.ttc` either in `/System/Library/Fonts/` or MobileAssetV2.
fn find_pingfang_ttc() -> Option<PathBuf> {
    let direct = PathBuf::from("/System/Library/Fonts/PingFang.ttc");
    if direct.is_file() {
        return Some(direct);
    }

    let assets_root = PathBuf::from("/System/Library/AssetsV2");
    let entries = std::fs::read_dir(assets_root).ok()?;
    for group in entries.flatten() {
        let name = group.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !name_str.starts_with("com_apple_MobileAsset_Font") {
            continue;
        }
        let Ok(assets) = std::fs::read_dir(group.path()) else {
            continue;
        };
        for asset in assets.flatten() {
            let candidate = asset.path().join("AssetData/PingFang.ttc");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn try_load_font(
    fonts: &mut FontDefinitions,
    name: &str,
    path: &std::path::Path,
    index: u32,
    tweak: FontTweak,
) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    if bytes.is_empty() {
        return false;
    }
    let mut data = FontData::from_owned(bytes);
    data.index = index;
    data.tweak = tweak;
    fonts.font_data.insert(name.to_owned(), Arc::new(data));
    true
}

fn prepend_family_fonts(fonts: &mut FontDefinitions, family: FontFamily, keys: &[&str]) {
    let entry = fonts.families.entry(family).or_default();
    for key in keys.iter().rev() {
        if fonts.font_data.contains_key(*key) && !entry.iter().any(|existing| existing == key) {
            entry.insert(0, (*key).to_owned());
        }
    }
}

/// Installs harmonized macOS Latin/CJK/Monospace fonts and locks the dark engineering theme.
pub fn install_fonts_and_style(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // PingFang SC contains unified Apple Latin + digits + Simplified Chinese on a single
    // optical baseline, eliminating CJK/Latin baseline jitter completely.
    // Face indices in PingFang.ttc: 3 = PingFang SC Regular, 7 = PingFang SC Medium.
    let pingfang_path = find_pingfang_ttc();
    let mut has_pf_reg = false;
    let mut has_pf_med = false;
    let mut has_pf_mono_cjk = false;

    if let Some(ref pf_path) = pingfang_path {
        let pf_ui_tweak = FontTweak {
            scale: 1.05,
            y_offset_factor: 0.0,
            ..Default::default()
        };
        has_pf_reg = try_load_font(&mut fonts, "pingfang_sc_regular", pf_path, 3, pf_ui_tweak);
        has_pf_med = try_load_font(&mut fonts, "pingfang_sc_medium", pf_path, 7, pf_ui_tweak);

        // Separate PingFang entry tuned specifically to align CJK glyphs with SFNSMono.
        let pf_mono_tweak = FontTweak {
            scale: 1.06,
            y_offset_factor: 0.03,
            ..Default::default()
        };
        has_pf_mono_cjk =
            try_load_font(&mut fonts, "pingfang_sc_mono_cjk", pf_path, 3, pf_mono_tweak);
    }

    // Fallback Latin / symbol fonts (e.g. for `⌘`, `✓`, `✗` if not in primary face).
    let has_sfns = try_load_font(
        &mut fonts,
        "sfns",
        std::path::Path::new("/System/Library/Fonts/SFNS.ttf"),
        0,
        FontTweak::default(),
    );
    let has_sf_regular = try_load_font(
        &mut fonts,
        "sf_pro_regular",
        std::path::Path::new("/Library/Fonts/SF-Pro-Text-Regular.otf"),
        0,
        FontTweak::default(),
    );
    let has_sf_medium = try_load_font(
        &mut fonts,
        "sf_pro_medium",
        std::path::Path::new("/Library/Fonts/SF-Pro-Text-Medium.otf"),
        0,
        FontTweak::default(),
    );

    // Fallback CJK font if PingFang.ttc is absent, with calibrated vertical baseline tweak.
    let hiragino_tweak = FontTweak {
        scale: 0.91,
        y_offset_factor: 0.13,
        ..Default::default()
    };
    let has_hiragino_w3 = try_load_font(
        &mut fonts,
        "hiragino_w3",
        std::path::Path::new("/System/Library/Fonts/Hiragino Sans GB.ttc"),
        0,
        hiragino_tweak,
    );
    let has_hiragino_w6 = try_load_font(
        &mut fonts,
        "hiragino_w6",
        std::path::Path::new("/System/Library/Fonts/Hiragino Sans GB.ttc"),
        2,
        hiragino_tweak,
    );
    let has_arial_unicode = try_load_font(
        &mut fonts,
        "arial_unicode",
        std::path::Path::new("/System/Library/Fonts/Supplemental/Arial Unicode.ttf"),
        0,
        FontTweak::default(),
    );

    // Monospace fonts.
    let has_sf_mono = try_load_font(
        &mut fonts,
        "sf_mono",
        std::path::Path::new("/System/Library/Fonts/SFNSMono.ttf"),
        0,
        FontTweak::default(),
    );
    let has_menlo = try_load_font(
        &mut fonts,
        "menlo",
        std::path::Path::new("/System/Library/Fonts/Menlo.ttc"),
        0,
        FontTweak::default(),
    );

    // Proportional stack: PingFang SC Regular first (unified Latin+CJK baseline),
    // followed by SFNS / SF Pro for macOS UI symbols, then Hiragino/Arial/egui fallbacks.
    let mut prop_prefix: Vec<&str> = Vec::new();
    if has_pf_reg {
        prop_prefix.push("pingfang_sc_regular");
    }
    if has_sfns {
        prop_prefix.push("sfns");
    } else if has_sf_regular {
        prop_prefix.push("sf_pro_regular");
    }
    if !has_pf_reg && has_hiragino_w3 {
        prop_prefix.push("hiragino_w3");
    }
    if has_arial_unicode {
        prop_prefix.push("arial_unicode");
    }
    prepend_family_fonts(&mut fonts, FontFamily::Proportional, &prop_prefix);

    // Medium stack: PingFang SC Medium first -> matching CJK/Latin weight & baseline.
    let mut medium_stack = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    if has_pf_med {
        medium_stack.insert(0, "pingfang_sc_medium".to_owned());
    } else {
        if has_hiragino_w6 {
            medium_stack.insert(0, "hiragino_w6".to_owned());
        }
        if has_sf_medium {
            medium_stack.insert(0, "sf_pro_medium".to_owned());
        }
    }
    fonts.families.insert(
        FontFamily::Name(Arc::from(MEDIUM_FAMILY_NAME)),
        medium_stack,
    );

    // Monospace stack: SFNSMono -> Menlo -> PingFang SC (tuned) -> Hiragino -> Arial.
    let mut mono_prefix: Vec<&str> = Vec::new();
    if has_sf_mono {
        mono_prefix.push("sf_mono");
    }
    if has_menlo {
        mono_prefix.push("menlo");
    }
    if has_pf_mono_cjk {
        mono_prefix.push("pingfang_sc_mono_cjk");
    } else if has_hiragino_w3 {
        mono_prefix.push("hiragino_w3");
    }
    if has_arial_unicode {
        mono_prefix.push("arial_unicode");
    }
    prepend_family_fonts(&mut fonts, FontFamily::Monospace, &mono_prefix);

    ctx.set_fonts(fonts);

    // Lock the app strictly to dark mode so macOS Light appearance never overrides Visuals.
    ctx.options_mut(|opts| {
        opts.theme_preference = ThemePreference::Dark;
    });
    ctx.set_theme(Theme::Dark);

    // Build refined dark Visuals tuned to PALETTE.
    let mut visuals = Visuals::dark();
    visuals.panel_fill = PALETTE.bg_canvas;
    visuals.window_fill = PALETTE.bg_card;
    visuals.extreme_bg_color = PALETTE.bg_input;
    visuals.faint_bg_color = Color32::from_rgba_unmultiplied(255, 255, 255, 8);
    visuals.code_bg_color = PALETTE.bg_terminal;

    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.window_stroke = Stroke::new(1.0_f32, PALETTE.stroke_strong);
    visuals.window_shadow.color = Color32::from_black_alpha(150);

    visuals.override_text_color = Some(PALETTE.text_primary);
    visuals.hyperlink_color = PALETTE.accent;
    visuals.warn_fg_color = PALETTE.warn;
    visuals.error_fg_color = PALETTE.danger;

    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(56, 189, 248, 56);
    visuals.selection.stroke = Stroke::new(1.0_f32, PALETTE.accent);

    // Widget states: zero layout-shifting expansion, crisp 1px borders.
    visuals.widgets.noninteractive.bg_fill = PALETTE.bg_card;
    visuals.widgets.noninteractive.weak_bg_fill = PALETTE.bg_card;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, PALETTE.stroke_subtle);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, PALETTE.text_secondary);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);
    visuals.widgets.noninteractive.expansion = 0.0;

    visuals.widgets.inactive.bg_fill = PALETTE.bg_input;
    visuals.widgets.inactive.weak_bg_fill = PALETTE.bg_card;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, PALETTE.stroke_subtle);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, PALETTE.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
    visuals.widgets.inactive.expansion = 0.0;

    visuals.widgets.hovered.bg_fill = PALETTE.bg_card_hover;
    visuals.widgets.hovered.weak_bg_fill = PALETTE.bg_card_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, PALETTE.stroke_strong);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, PALETTE.text_primary);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = Color32::from_rgb(0x26, 0x31, 0x45);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(0x26, 0x31, 0x45);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, PALETTE.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, PALETTE.text_primary);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = PALETTE.bg_card_hover;
    visuals.widgets.open.weak_bg_fill = PALETTE.bg_card_hover;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, PALETTE.stroke_strong);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, PALETTE.text_primary);
    visuals.widgets.open.corner_radius = CornerRadius::same(8);
    visuals.widgets.open.expansion = 0.0;

    let mut style = (*ctx.style_of(Theme::Dark)).clone();
    style.visuals = visuals;

    // Crisp 4px / 8px spacing rhythm.
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(10.0, 6.0);
    style.spacing.window_margin = Margin::same(14);
    style.spacing.indent = 14.0;
    style.spacing.interact_size = Vec2::new(36.0, 26.0);

    // Sleek floating macOS-style thin scrollbars.
    style.spacing.scroll.floating = true;
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.bar_inner_margin = 4.0;
    style.spacing.scroll.bar_outer_margin = 2.0;
    style.spacing.scroll.floating_width = 2.5;
    style.spacing.scroll.floating_allocated_width = 0.0;

    // Calibrated typography hierarchy.
    style
        .text_styles
        .insert(TextStyle::Small, FontId::new(11.5, FontFamily::Proportional));
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(13.0, FontFamily::Proportional));
    style
        .text_styles
        .insert(TextStyle::Button, font_medium(13.0));
    style
        .text_styles
        .insert(TextStyle::Heading, font_medium(16.5));
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(12.2, FontFamily::Monospace),
    );

    // Install identical dark style for both Theme variants to prevent any system light-mode leak.
    ctx.set_style_of(Theme::Dark, style.clone());
    ctx.set_style_of(Theme::Light, style);
}
