use crate::ui::theme::{card_bg, card_stroke, faint, fg, line, muted_c, seg_active_bg, ACCENT};
use eframe::egui::{self, Align, Align2, Color32, FontFamily, FontId, Frame, Layout, Margin, RichText, Sense, Stroke, Vec2};

pub(crate) fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    Frame::new()
        .fill(card_bg())
        .stroke(card_stroke())
        .corner_radius(10.0)
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.0;
            add(ui);
        });
}

pub(crate) fn button(ui: &mut egui::Ui, text: &str) -> bool {
    let btn = egui::Button::new(RichText::new(text).size(13.0).color(fg()))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0, line()))
        .corner_radius(8.0);
    ui.add_sized([ui.available_width(), 34.0], btn).clicked()
}

pub(crate) fn chevron_toggle(ui: &mut egui::Ui, up: bool, tip: &str) -> bool {
    let width = ui.available_width();
    let (row, _) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::hover());
    let pill = egui::Rect::from_center_size(row.center(), Vec2::new(56.0, 18.0));
    let id = ui.make_persistent_id(("chevron_toggle", up));
    let resp = ui
        .interact(pill, id, Sense::click())
        .on_hover_text(tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.hovered() {
        ui.painter().rect_filled(pill, 6.0, faint());
    }
    let col = if resp.hovered() { fg() } else { muted_c() };
    let st = Stroke::new(1.6, col);
    let c = pill.center();
    if up {
        ui.painter().line_segment([c + Vec2::new(-5.5, 2.5), c + Vec2::new(0.0, -2.5)], st);
        ui.painter().line_segment([c + Vec2::new(0.0, -2.5), c + Vec2::new(5.5, 2.5)], st);
    } else {
        ui.painter().line_segment([c + Vec2::new(-5.5, -2.5), c + Vec2::new(0.0, 2.5)], st);
        ui.painter().line_segment([c + Vec2::new(0.0, 2.5), c + Vec2::new(5.5, -2.5)], st);
    }
    resp.clicked()
}

pub(crate) fn gear_button(ui: &mut egui::Ui, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    let resp = resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.hovered() {
        ui.painter().rect_filled(rect, 8.0, card_bg());
    }
    let color = if resp.hovered() { fg() } else { muted_c() };
    let center = rect.center();
    let painter = ui.painter();
    painter.circle_stroke(center, 5.5, Stroke::new(1.6, color));
    painter.circle_stroke(center, 2.0, Stroke::new(1.4, color));
    for k in 0..8 {
        let dir = Vec2::angled(k as f32 * std::f32::consts::FRAC_PI_4);
        painter.line_segment([center + dir * 6.0, center + dir * 8.5], Stroke::new(2.4, color));
    }
    resp
}

pub(crate) fn back_button(ui: &mut egui::Ui, tip: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
    let resp = resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.hovered() {
        ui.painter().rect_filled(rect, 7.0, faint());
    }
    let color = if resp.hovered() { fg() } else { muted_c() };
    let st = Stroke::new(1.6, color);
    let c = rect.center();
    let p = ui.painter();
    p.line_segment([c + Vec2::new(5.0, 0.0), c + Vec2::new(-4.5, 0.0)], st);
    p.line_segment([c + Vec2::new(-0.5, -4.5), c + Vec2::new(-5.0, 0.0)], st);
    p.line_segment([c + Vec2::new(-0.5, 4.5), c + Vec2::new(-5.0, 0.0)], st);
    resp.clicked()
}

pub(crate) fn choice(ui: &mut egui::Ui, selected: bool, title: &str, subtitle: &str) -> bool {
    let compact = subtitle.is_empty();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), if compact { 28.0 } else { 40.0 }), Sense::click());
    let enabled = ui.is_enabled();
    let resp = resp.on_hover_cursor(if enabled { egui::CursorIcon::PointingHand } else { egui::CursorIcon::NotAllowed });
    let painter = ui.painter();
    if resp.hovered() && enabled {
        painter.rect_filled(rect, 8.0, faint());
    }
    let dot = egui::pos2(rect.left() + 14.0, rect.center().y);
    painter.circle_stroke(dot, 7.0, Stroke::new(1.5, if selected { ACCENT } else { muted_c() }));
    if selected {
        painter.circle_filled(dot, 3.5, ACCENT);
    }
    let title_color = if enabled { fg() } else { muted_c().gamma_multiply(0.6) };
    if compact {
        painter.text(egui::pos2(rect.left() + 34.0, rect.center().y), Align2::LEFT_CENTER, title, FontId::proportional(13.0), title_color);
    } else {
        painter.text(egui::pos2(rect.left() + 34.0, rect.top() + 6.0), Align2::LEFT_TOP, title, FontId::proportional(13.0), title_color);
        painter.text(egui::pos2(rect.left() + 34.0, rect.top() + 23.0), Align2::LEFT_TOP, subtitle, FontId::proportional(12.0), muted_c());
    }
    resp.clicked()
}

pub(crate) fn bold(text: &str, size: f32) -> RichText {
    RichText::new(text).font(FontId::new(size, FontFamily::Name("bold".into())))
}

pub(crate) fn muted(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(muted_c()));
}

pub(crate) fn segmented(ui: &mut egui::Ui, id: &str, labels: &[&str], selected: usize, total_w: Option<f32>) -> Option<usize> {
    let font = FontId::proportional(12.0);
    let natural = labels.iter().map(|l| ui.painter().layout_no_wrap(l.to_string(), font.clone(), fg()).size().x).fold(0.0_f32, f32::max) + 20.0;
    let seg_w = total_w.map(|w| (w - 4.0) / labels.len() as f32).unwrap_or(natural);
    let size = Vec2::new(seg_w * labels.len() as f32 + 4.0, 26.0);
    let (outer, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(outer, 7.0, faint());
    let mut chosen = None;
    for (i, label) in labels.iter().enumerate() {
        let rect = egui::Rect::from_min_size(outer.min + Vec2::new(2.0 + i as f32 * seg_w, 2.0), Vec2::new(seg_w, 22.0));
        let resp = ui.interact(rect, ui.make_persistent_id((id, i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if i == selected {
            ui.painter().rect_filled(rect, 5.0, seg_active_bg());
        }
        let color = if i == selected { fg() } else { muted_c() };
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, font.clone(), color);
        if resp.clicked() && i != selected {
            chosen = Some(i);
        }
    }
    chosen
}

pub(crate) fn bar_row(ui: &mut egui::Ui, name: &str, frac: f32, value: &str) -> egui::Response {
    let mut name_resp = None;
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 16.0), Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let r = ui
            .allocate_ui_with_layout(Vec2::new(132.0, 16.0), Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_size(Vec2::new(132.0, 16.0));
                ui.add(egui::Label::new(RichText::new(name).size(13.0).color(fg())).truncate())
            })
            .inner;
        name_resp = Some(r);
        let w = (ui.available_width() - 72.0 - 10.0).max(20.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 8.0), Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, 4.0, faint());
        let fill = egui::Rect::from_min_size(rect.min, Vec2::new(rect.width() * frac.clamp(0.0, 1.0), rect.height()));
        painter.rect_filled(fill, 4.0, ACCENT);
        ui.allocate_ui_with_layout(Vec2::new(72.0, 16.0), Layout::right_to_left(Align::Center), |ui| {
            ui.set_min_size(Vec2::new(72.0, 16.0));
            ui.label(RichText::new(value).size(13.0).color(muted_c()));
        });
    });
    name_resp.expect("nombre")
}
