use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, Visuals};
use whyslow_core::models::{HealthStatus, Severity};

pub const BG_PRIMARY: Color32 = Color32::from_rgb(11, 15, 23);
pub const BG_SURFACE: Color32 = Color32::from_rgb(19, 25, 36);
pub const BG_ELEVATED: Color32 = Color32::from_rgb(28, 36, 51);
pub const BG_HOVER: Color32 = Color32::from_rgb(37, 48, 68);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(38, 49, 68);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(56, 71, 96);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(241, 245, 249);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(148, 163, 184);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(100, 116, 139);

pub const ACCENT_EMERALD: Color32 = Color32::from_rgb(16, 185, 129);
pub const ACCENT_AMBER: Color32 = Color32::from_rgb(245, 158, 11);
pub const ACCENT_ROSE: Color32 = Color32::from_rgb(244, 63, 94);
pub const ACCENT_SKY: Color32 = Color32::from_rgb(56, 189, 248);
pub const ACCENT_INDIGO: Color32 = Color32::from_rgb(99, 102, 241);

pub fn tint_bg(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

pub fn apply_dark_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG_PRIMARY;
    visuals.window_fill = BG_SURFACE;
    visuals.extreme_bg_color = Color32::from_rgb(8, 11, 18);
    visuals.faint_bg_color = BG_ELEVATED;
    visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(7);

    visuals.widgets.inactive.bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(7);

    visuals.widgets.hovered.bg_fill = BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_SKY);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(7);

    visuals.widgets.active.bg_fill = Color32::from_rgb(47, 61, 86);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.widgets.active.corner_radius = CornerRadius::same(7);

    visuals.selection.bg_fill = tint_bg(ACCENT_SKY, 60);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0_f32, 8.0_f32);
    style.spacing.button_padding = egui::vec2(12.0_f32, 6.0_f32);
    style.spacing.scroll.bar_width = 7.0_f32;
    style.text_styles.insert(
        egui::TextStyle::Heading,
        FontId::new(19.0_f32, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Body,
        FontId::new(13.5_f32, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Small,
        FontId::new(11.5_f32, egui::FontFamily::Proportional),
    );
    ctx.set_style(style);
}

pub fn severity_color(sev: Severity) -> Color32 {
    match sev {
        Severity::Critical => ACCENT_ROSE,
        Severity::Warning => ACCENT_AMBER,
        Severity::Info => ACCENT_SKY,
        Severity::Ok => ACCENT_EMERALD,
    }
}

pub fn status_color(status: HealthStatus) -> Color32 {
    match status {
        HealthStatus::Smooth => ACCENT_EMERALD,
        HealthStatus::MinorLag => ACCENT_AMBER,
        HealthStatus::Bottleneck | HealthStatus::Critical => ACCENT_ROSE,
    }
}

pub fn build_app_icon() -> egui::IconData {
    let size = 32usize;
    let mut rgba = vec![0u8; size * size * 4];
    let center = (size as f32 - 1.0) * 0.5;

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 - center;
            let fy = y as f32 - center;
            let ax = fx.abs();
            let ay = fy.abs();

            // Rounded square mask (radius ~7px)
            let corner_dist = (ax - 9.0).max(0.0).hypot((ay - 9.0).max(0.0));
            let inside = ax <= 15.0 && ay <= 15.0 && (ax <= 9.0 || ay <= 9.0 || corner_dist <= 6.5);
            if !inside {
                continue;
            }

            let dist = fx.hypot(fy);
            let angle = fy.atan2(fx); // -PI..PI

            let mut col = [17u8, 24u8, 39u8, 255u8]; // dark bg
            // Outer gauge ring track
            if (8.2..=11.6).contains(&dist) {
                col = [38, 49, 68, 255];
                // Colored diagnostic arc (bottom-left around top to right)
                if angle <= 0.75 || angle >= 2.35 {
                    let t = ((fx + 12.0) / 24.0).clamp(0.0, 1.0);
                    let r = (16.0 + t * (56.0 - 16.0)) as u8;
                    let g = (185.0 + t * (189.0 - 185.0)) as u8;
                    let b = (129.0 + t * (248.0 - 129.0)) as u8;
                    col = [r, g, b, 255];
                }
            } else if dist <= 3.2 {
                // Center pulse dot
                col = [16, 185, 129, 255];
            }

            let idx = (y * size + x) * 4;
            rgba[idx..idx + 4].copy_from_slice(&col);
        }
    }

    egui::IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}
