use std::f32::consts::TAU;

use eframe::egui::{self, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Stroke, Vec2};

use crate::theme;

pub fn score_ring(ui: &mut egui::Ui, score: u8, color: Color32, size: f32) {
    let (rect, _resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    let center = rect.center();
    let radius = (size * 0.5) - 5.5_f32;
    let stroke_w = 5.0_f32;

    // Soft ambient glow + background track
    painter.circle_filled(center, radius + 2.5_f32, theme::tint_bg(color, 18));
    painter.circle_stroke(center, radius, Stroke::new(stroke_w, theme::BORDER_SUBTLE));

    let frac = (score as f32 / 100.0_f32).clamp(0.0_f32, 1.0_f32);
    if frac > 0.01_f32 {
        let steps = (frac * 64.0_f32).ceil().max(2.0_f32) as usize;
        let start_angle = -std::f32::consts::FRAC_PI_2;
        let total_angle = frac * TAU;
        let mut points = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let a = start_angle + t * total_angle;
            points.push(Pos2::new(
                center.x + radius * a.cos(),
                center.y + radius * a.sin(),
            ));
        }
        painter.add(egui::Shape::line(points.clone(), Stroke::new(stroke_w, color)));
        if let Some(&end_pt) = points.last() {
            painter.circle_filled(end_pt, stroke_w * 0.55_f32, color);
        }
    }

    painter.text(
        Pos2::new(center.x, center.y - size * 0.06_f32),
        egui::Align2::CENTER_CENTER,
        format!("{score}"),
        FontId::new(size * 0.31_f32, egui::FontFamily::Proportional),
        theme::TEXT_PRIMARY,
    );
    painter.text(
        Pos2::new(center.x, center.y + size * 0.21_f32),
        egui::Align2::CENTER_CENTER,
        "/100",
        FontId::new((size * 0.16_f32).max(8.5_f32), egui::FontFamily::Proportional),
        theme::TEXT_MUTED,
    );
}

pub fn pill_badge(ui: &mut egui::Ui, text: &str, fg: Color32, bg_alpha: u8) {
    egui::Frame::NONE
        .fill(theme::tint_bg(fg, bg_alpha))
        .stroke(Stroke::new(1.0_f32, theme::tint_bg(fg, 130)))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().strong().color(fg));
        });
}

pub fn stat_chip(ui: &mut egui::Ui, label: &str, value: &str, accent: Color32) {
    egui::Frame::NONE
        .fill(theme::BG_ELEVATED)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0_f32;
                ui.label(RichText::new(label).small().color(theme::TEXT_MUTED));
                ui.label(RichText::new(value).small().strong().color(accent));
            });
        });
}

pub fn accent_card(
    ui: &mut egui::Ui,
    accent_bar: Option<Color32>,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let resp = egui::Frame::NONE
        .fill(theme::BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin {
            left: if accent_bar.is_some() { 15 } else { 12 },
            right: 12,
            top: 10,
            bottom: 10,
        })
        .show(ui, |ui| {
            let w = ui.available_width().max(40.0_f32);
            ui.set_min_width(w);
            ui.set_max_width(w);
            add_contents(ui);
        });

    if let Some(col) = accent_bar {
        let r = resp.response.rect;
        let bar_rect = Rect::from_min_max(
            Pos2::new(r.left() + 4.0_f32, r.top() + 7.0_f32),
            Pos2::new(r.left() + 7.5_f32, r.bottom() - 7.0_f32),
        );
        ui.painter()
            .rect_filled(bar_rect, CornerRadius::same(2), col);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn metric_card(
    ui: &mut egui::Ui,
    badge: &str,
    title: &str,
    primary_value: &str,
    subtitle: &str,
    tooltip: &str,
    accent: Color32,
    fill_frac: Option<f32>,
) {
    let resp = egui::Frame::NONE
        .fill(theme::BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            let w = ui.available_width().max(40.0_f32);
            ui.set_min_width(w);
            ui.set_max_width(w);

            ui.horizontal(|ui| {
                pill_badge(ui, badge, accent, 28);
                ui.add(
                    egui::Label::new(RichText::new(title).small().color(theme::TEXT_SECONDARY))
                        .wrap(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (dot_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(8.0_f32), egui::Sense::hover());
                    ui.painter()
                        .circle_filled(dot_rect.center(), 4.5_f32, theme::tint_bg(accent, 55));
                    ui.painter().circle_filled(dot_rect.center(), 2.8_f32, accent);
                });
            });

            ui.add_space(4.0_f32);
            ui.add(
                egui::Label::new(
                    RichText::new(primary_value)
                        .size(17.0_f32)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                )
                .wrap(),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(subtitle)
                        .small()
                        .color(theme::TEXT_SECONDARY),
                )
                .wrap(),
            );

            ui.add_space(6.0_f32);
            let desired = Vec2::new(ui.available_width().max(30.0_f32), 5.0_f32);
            let (bar_rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
            if let Some(frac) = fill_frac {
                ui.painter()
                    .rect_filled(bar_rect, CornerRadius::same(3), theme::BG_ELEVATED);
                let f = frac.clamp(0.0_f32, 1.0_f32);
                if f > 0.01_f32 {
                    let fill_rect = Rect::from_min_size(
                        bar_rect.min,
                        Vec2::new(bar_rect.width() * f, bar_rect.height()),
                    );
                    ui.painter()
                        .rect_filled(fill_rect, CornerRadius::same(3), accent);
                }
            }
        });

    if !tooltip.is_empty() {
        resp.response.on_hover_text(tooltip);
    }
}

pub fn sparkline_chart(
    ui: &mut egui::Ui,
    title: &str,
    current_label: &str,
    values: &[f32],
    max_y: f32,
    unit: &str,
    accent: Color32,
) {
    egui::Frame::NONE
        .fill(theme::BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            let w = ui.available_width().max(60.0_f32);
            ui.set_min_width(w);
            ui.set_max_width(w);

            ui.horizontal(|ui| {
                ui.label(RichText::new(title).strong().color(theme::TEXT_PRIMARY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(current_label).strong().color(accent));
                });
            });
            ui.add_space(5.0_f32);

            let desired = Vec2::new(ui.available_width().max(60.0_f32), 78.0_f32);
            let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, CornerRadius::same(7), theme::BG_PRIMARY);
            painter.rect_stroke(
                rect,
                CornerRadius::same(7),
                Stroke::new(1.0_f32, theme::BORDER_SUBTLE),
                egui::StrokeKind::Inside,
            );

            // Subtle horizontal gridlines (25%, 50%, 75%)
            for frac in [0.25_f32, 0.5_f32, 0.75_f32] {
                let y = rect.bottom() - frac * rect.height();
                painter.line_segment(
                    [Pos2::new(rect.left() + 2.0_f32, y), Pos2::new(rect.right() - 2.0_f32, y)],
                    Stroke::new(1.0_f32, theme::tint_bg(theme::BORDER_SUBTLE, 110)),
                );
            }

            if values.len() >= 2 && max_y > 0.0_f32 {
                let n = values.len();
                let mut pts = Vec::with_capacity(n);
                for (i, &val) in values.iter().enumerate() {
                    let x = rect.left()
                        + 5.0_f32
                        + (i as f32 / (n - 1) as f32) * (rect.width() - 10.0_f32);
                    let norm = (val / max_y).clamp(0.0_f32, 1.0_f32);
                    let y = rect.bottom() - 5.0_f32 - norm * (rect.height() - 10.0_f32);
                    pts.push(Pos2::new(x, y));
                }

                // Translucent gradient area fill underneath
                let y_base = rect.bottom() - 2.0_f32;
                let top_col = theme::tint_bg(accent, 58);
                let bot_col = theme::tint_bg(accent, 4);
                let mut mesh = egui::Mesh::default();
                for pair in pts.windows(2) {
                    let p0 = pair[0];
                    let p1 = pair[1];
                    let base = mesh.vertices.len() as u32;
                    mesh.colored_vertex(p0, top_col);
                    mesh.colored_vertex(p1, top_col);
                    mesh.colored_vertex(Pos2::new(p1.x, y_base), bot_col);
                    mesh.colored_vertex(Pos2::new(p0.x, y_base), bot_col);
                    mesh.add_triangle(base, base + 1, base + 2);
                    mesh.add_triangle(base, base + 2, base + 3);
                }
                painter.add(egui::Shape::mesh(mesh));
                painter.add(egui::Shape::line(pts.clone(), Stroke::new(2.0_f32, accent)));

                if let Some(&last) = pts.last() {
                    painter.circle_filled(last, 5.5_f32, theme::tint_bg(accent, 75));
                    painter.circle_filled(last, 3.0_f32, accent);
                }
            } else {
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "...",
                    FontId::proportional(12.0_f32),
                    theme::TEXT_MUTED,
                );
            }

            ui.add_space(4.0_f32);
            if !values.is_empty() {
                let min_v = values.iter().copied().fold(f32::INFINITY, f32::min);
                let max_v = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                let avg_v = values.iter().sum::<f32>() / values.len() as f32;
                ui.label(
                    RichText::new(format!(
                        "Min {min_v:.0}{unit}  •  Avg {avg_v:.0}{unit}  •  Peak {max_v:.0}{unit}"
                    ))
                    .small()
                    .color(theme::TEXT_MUTED),
                );
            } else {
                ui.label(RichText::new("—").small().color(theme::TEXT_MUTED));
            }
        });
}

pub fn responsive_grid(
    ui: &mut egui::Ui,
    min_col_width: f32,
    max_cols: usize,
    count: usize,
    mut render_item: impl FnMut(&mut egui::Ui, usize),
) {
    if count == 0 {
        return;
    }
    let avail = ui.available_width().max(100.0_f32);
    let cols = ((avail / min_col_width).floor() as usize).clamp(1, max_cols.min(count));

    let mut idx = 0usize;
    while idx < count {
        let row_end = (idx + cols).min(count);
        ui.columns(cols, |columns| {
            for col_i in 0..(row_end - idx) {
                render_item(&mut columns[col_i], idx + col_i);
            }
        });
        if row_end < count {
            ui.add_space(8.0_f32);
        }
        idx = row_end;
    }
}
