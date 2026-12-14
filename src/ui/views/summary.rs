use crate::mood::Mood;
use crate::services::plan;
use crate::sticker;
use crate::ui::app::{App, View, STICKER_BOX_RATIO, STICKER_FADE};
use crate::ui::theme::{faint, fg, mood_color, muted_c, pct_color, ACCENT, ERROR};
use crate::ui::widgets::{bold, chevron_toggle, gear_button};
use crate::PANEL_SIZE;
use eframe::egui::epaint::{Mesh, Vertex};
use eframe::egui::{self, Align, Color32, Context, FontFamily, FontId, Layout, Pos2, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::collections::HashMap;

fn draw_plan_badge(ui: &mut egui::Ui, plan: &str) {
    let font = FontId::new(10.5, FontFamily::Name("bold".into()));
    let text_w = ui.painter().layout_no_wrap(plan.to_string(), font.clone(), ACCENT).size().x;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(text_w + 10.0, 17.0), Sense::hover());
    ui.painter().rect_filled(rect, 5.0, ACCENT.gamma_multiply(0.22));
    ui.painter().rect_stroke(rect, 5.0, Stroke::new(1.0, ACCENT.gamma_multiply(0.55)), StrokeKind::Inside);
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, plan, font, ACCENT);
}

fn draw_repeat_icon(painter: &egui::Painter, c: egui::Pos2, color: Color32) {
    let st = Stroke::new(1.3, color);
    painter.line_segment([c + Vec2::new(-4.0, -2.5), c + Vec2::new(3.5, -2.5)], st);
    painter.line_segment([c + Vec2::new(1.5, -4.5), c + Vec2::new(3.8, -2.5)], st);
    painter.line_segment([c + Vec2::new(1.5, -0.5), c + Vec2::new(3.8, -2.5)], st);
    painter.line_segment([c + Vec2::new(4.0, 2.5), c + Vec2::new(-3.5, 2.5)], st);
    painter.line_segment([c + Vec2::new(-1.5, 0.5), c + Vec2::new(-3.8, 2.5)], st);
    painter.line_segment([c + Vec2::new(-1.5, 4.5), c + Vec2::new(-3.8, 2.5)], st);
}

fn repeat_pill(ui: &mut egui::Ui, label: &str, tip: &str) -> bool {
    let font = FontId::proportional(11.5);
    let text_w = ui.painter().layout_no_wrap(label.to_string(), font.clone(), muted_c()).size().x;
    let size = Vec2::new(22.0 + text_w + 8.0, 20.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand);
    let bg = if resp.hovered() { faint() } else { faint().gamma_multiply(0.55) };
    ui.painter().rect_filled(rect, 6.0, bg);
    let col = if resp.hovered() { fg() } else { muted_c() };
    draw_repeat_icon(ui.painter(), egui::pos2(rect.left() + 10.0, rect.center().y), col);
    ui.painter().text(
        egui::pos2(rect.left() + 20.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font,
        col,
    );
    resp.clicked()
}

impl App {
    pub(crate) fn subscription_lines(&self, ui: &mut egui::Ui, width: f32) {
        let label = self.tr("Plan", "Plan");
        let plain = |t: String| egui::Label::new(RichText::new(t).size(12.0).color(muted_c())).wrap_mode(egui::TextWrapMode::Extend);
        let snap = self.account_snapshot();
        if snap.connected {
            if let Some(l) = &snap.limits {
                let mut parts = Vec::new();
                if l.weekly_only {
                    parts.push(format!("{} {:.0}%", self.tr("sem", "wk"), l.week.pct));
                } else {
                    parts.push(format!("5h {:.0}%", l.session.pct));
                    parts.push(format!("{} {:.0}%", self.tr("sem", "wk"), l.week.pct));
                }
                let text = format!("{label}: {}", parts.join(" · "));
                let mut size = 12.0_f32;
                while size > 9.0 && ui.painter().layout_no_wrap(text.clone(), FontId::proportional(size), muted_c()).size().x > width {
                    size -= 1.0;
                }
                ui.add(egui::Label::new(RichText::new(text).size(size).color(muted_c())).wrap_mode(egui::TextWrapMode::Extend));
                if let Some(secs) = snap.fetched_at_secs {
                    let time = self.fmt_epoch_time(secs);
                    let txt = format!("{} {time}", self.tr("Actualizado", "Updated"));
                    ui.add(egui::Label::new(RichText::new(txt).size(11.0).color(muted_c())).wrap_mode(egui::TextWrapMode::Extend));
                }
                return;
            }
            ui.add(plain(format!("{label}: {}", self.tr("Cargando...", "Loading..."))));
            return;
        }
        match (self.conn, &self.plan) {
            (plan::Connection::Connected, Some(p)) => {
                let mut parts = Vec::new();
                if let Some(w) = p.five_hour {
                    parts.push(format!("5h {:.0}%", w.used_pct));
                }
                if let Some(w) = p.seven_day {
                    parts.push(format!("{} {:.0}%", self.tr("sem", "wk"), w.used_pct));
                }
                let text = format!("{label}: {}", parts.join(" · "));
                let mut size = 12.0_f32;
                while size > 9.0 && ui.painter().layout_no_wrap(text.clone(), FontId::proportional(size), muted_c()).size().x > width {
                    size -= 1.0;
                }
                ui.add(egui::Label::new(RichText::new(text).size(size).color(muted_c())).wrap_mode(egui::TextWrapMode::Extend));
                let time = self.fmt_epoch_time(p.updated_at);
                let (txt, col) = if plan::is_stale(p, plan::now()) {
                    (format!("{} · {time}", self.tr("Desactualizado", "Outdated")), mood_color(Mood::Idle))
                } else {
                    (format!("{} {time}", self.tr("Actualizado", "Updated")), muted_c())
                };
                ui.add(egui::Label::new(RichText::new(txt).size(11.0).color(col)).wrap_mode(egui::TextWrapMode::Extend));
            }
            (plan::Connection::Pending, _) => {
                ui.add(plain(format!("{label}: {}", self.tr("Pendiente", "Pending"))));
            }
            (plan::Connection::Unavailable, _) => {
                ui.add(plain(format!("{label}: {}", self.tr("No disponible", "Unavailable"))));
            }
            _ => {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.add(plain(format!("{label}:")));
                    let link = egui::Label::new(RichText::new(self.tr("Configura ahora", "Set up now")).size(12.0).color(ACCENT).underline())
                        .wrap_mode(egui::TextWrapMode::Extend)
                        .sense(Sense::click());
                    if ui.add(link).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.open_plan.set(true);
                    }
                });
            }
        }
    }

    fn summary_plan_block(&self, ui: &mut egui::Ui, width: f32) -> bool {
        let mut toggled = false;
        let snap = self.account_snapshot();
        let (pct, caption, caption_col, ask_setup): (Option<f64>, Option<String>, Color32, bool) = if snap.connected {
            if let Some(l) = &snap.limits {
                let primary = if l.weekly_only { l.week.pct } else { l.session.pct };
                let mut parts = Vec::new();
                if l.weekly_only {
                    parts.push(self.tr("Semanal", "Weekly").to_string());
                } else {
                    parts.push(format!("5h · {} {:.0}%", self.tr("sem", "wk"), l.week.pct));
                }
                if let Some(secs) = snap.fetched_at_secs {
                    parts.push(self.fmt_epoch_time(secs));
                }
                (Some(primary), Some(parts.join(" · ")), muted_c(), false)
            } else {
                (None, Some(self.tr("Cargando...", "Loading...").into()), muted_c(), false)
            }
        } else {
            match (self.conn, &self.plan) {
                (plan::Connection::Connected, Some(p)) => {
                    let primary = p.five_hour.or(p.seven_day).map(|w| w.used_pct);
                    let time = self.fmt_epoch_time(p.updated_at);
                    let (cap, col) = if plan::is_stale(p, plan::now()) {
                        (format!("{} · {time}", self.tr("Desactualizado", "Outdated")), mood_color(Mood::Idle))
                    } else if let (Some(_), Some(wk)) = (p.five_hour, p.seven_day) {
                        (format!("5h · {} {:.0}% · {time}", self.tr("sem", "wk"), wk.used_pct), muted_c())
                    } else {
                        (format!("{} {time}", self.tr("Actualizado", "Updated")), muted_c())
                    };
                    (primary, Some(cap), col, false)
                }
                (plan::Connection::Pending, _) => (None, Some(self.tr("Pendiente", "Pending").into()), muted_c(), false),
                (plan::Connection::Unavailable, _) => (None, Some(self.tr("No disponible", "Unavailable").into()), muted_c(), false),
                _ => (None, None, muted_c(), true),
            }
        };

        let plan_badge = snap.profile.as_ref().and_then(|p| p.plan.as_deref());

        ui.allocate_ui_with_layout(Vec2::new(width, 20.0), Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if repeat_pill(ui, self.tr("Plan", "Plan"), self.tr("Cambiar a Uso API", "Switch to API usage")) {
                toggled = true;
            }
            if let Some(badge) = plan_badge {
                draw_plan_badge(ui, badge);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (val, col) = match pct {
                    Some(v) => (format!("{v:.0}%"), fg()),
                    None => ("--%".into(), muted_c()),
                };
                ui.label(bold(&val, 13.0).color(col));
            });
        });

        let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(width, 6.0), Sense::hover());
        ui.painter().rect_filled(bar_rect, 3.0, faint());
        if let Some(v) = pct {
            let frac = (v as f32 / 100.0).clamp(0.0, 1.0);
            if frac > 0.0 {
                let fill = egui::Rect::from_min_size(bar_rect.min, Vec2::new((bar_rect.width() * frac).max(6.0), bar_rect.height()));
                ui.painter().rect_filled(fill, 3.0, pct_color(v));
            }
        }

        if ask_setup {
            let link = egui::Label::new(RichText::new(self.tr("Configura ahora", "Set up now")).size(11.5).color(ACCENT).underline())
                .wrap_mode(egui::TextWrapMode::Extend)
                .sense(Sense::click());
            if ui.add(link).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.open_plan.set(true);
            }
        } else if let Some(cap) = caption {
            ui.add(egui::Label::new(RichText::new(cap).size(11.0).color(caption_col)).wrap_mode(egui::TextWrapMode::Extend));
        }

        toggled
    }

    fn summary_api_block(&self, ui: &mut egui::Ui, width: f32) -> bool {
        let mut toggled = false;
        let console_snap = self.console_snapshot();
        let using_console = console_snap.connected && self.config.console_source;

        let cost_text = if using_console {
            match &console_snap.report {
                Some(r) => format!("${:.2} {}", r.today_cost_usd, self.tr("hoy", "today")),
                None => "...".into(),
            }
        } else if let Some(cost) = self.usage.as_ref().map(|u| u.total_cost).filter(|&c| c > 0.0) {
            format!("${cost:.2}")
        } else {
            "--".into()
        };

        ui.allocate_ui_with_layout(Vec2::new(width, 20.0), Layout::left_to_right(Align::Center), |ui| {
            if repeat_pill(ui, self.tr("Uso API", "API"), self.tr("Cambiar a Plan", "Switch to Plan")) {
                toggled = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let col = if cost_text == "--" { muted_c() } else { fg() };
                ui.label(bold(&cost_text, 13.0).color(col));
            });
        });

        let days_slice: &[(String, u64)] = if using_console {
            console_snap
                .report
                .as_ref()
                .map(|r| r.days.as_slice())
                .or_else(|| self.usage.as_ref().map(|u| u.days.as_slice()))
                .unwrap_or(&[])
        } else {
            self.usage.as_ref().map(|u| u.days.as_slice()).unwrap_or(&[])
        };

        let today = claudly_core::today_date();
        let by_day: HashMap<&str, u64> = days_slice.iter().map(|(d, t)| (d.as_str(), *t)).collect();
        let cells: Vec<(chrono::NaiveDate, u64)> = (0..7i64)
            .rev()
            .map(|back| {
                let date = today - chrono::Duration::days(back);
                let tokens = by_day.get(date.format("%Y-%m-%d").to_string().as_str()).copied().unwrap_or(0);
                (date, tokens)
            })
            .collect();
        let max_d = cells.iter().map(|c| c.1).max().unwrap_or(1).max(1);

        let plot_h = 24.0_f32;
        let (area, _) = ui.allocate_exact_size(Vec2::new(width, plot_h), Sense::hover());
        let pad_x = 3.0_f32;
        let pad_top = 3.0_f32;
        let base_y = area.max.y - 1.0;
        let usable_h = (base_y - (area.min.y + pad_top)).max(4.0);
        let step_x = ((width - pad_x * 2.0) / 6.0).max(1.0);
        let pts: Vec<Pos2> = cells
            .iter()
            .enumerate()
            .map(|(i, (_, tokens))| {
                let x = area.min.x + pad_x + i as f32 * step_x;
                let frac = (*tokens as f32 / max_d as f32).clamp(0.0, 1.0);
                let y = base_y - frac * usable_h;
                egui::pos2(x, y)
            })
            .collect();

        ui.painter().line_segment(
            [egui::pos2(area.left(), base_y), egui::pos2(area.right(), base_y)],
            Stroke::new(1.0, faint()),
        );

        let top_fill = ACCENT.gamma_multiply(0.32);
        let bot_fill = Color32::TRANSPARENT;
        let mut mesh = Mesh::default();
        for w in pts.windows(2) {
            let (p0, p1) = (w[0], w[1]);
            let b0 = egui::pos2(p0.x, base_y);
            let b1 = egui::pos2(p1.x, base_y);
            let base = mesh.vertices.len() as u32;
            mesh.vertices.push(Vertex { pos: p0, uv: Pos2::ZERO, color: top_fill });
            mesh.vertices.push(Vertex { pos: p1, uv: Pos2::ZERO, color: top_fill });
            mesh.vertices.push(Vertex { pos: b1, uv: Pos2::ZERO, color: bot_fill });
            mesh.vertices.push(Vertex { pos: b0, uv: Pos2::ZERO, color: bot_fill });
            mesh.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        ui.painter().add(egui::Shape::mesh(mesh));
        ui.painter().add(egui::Shape::line(pts.clone(), Stroke::new(1.75, ACCENT)));

        let mut hovered_idx = None;
        for (i, (date, tokens)) in cells.iter().enumerate() {
            let p = pts[i];
            let hit = egui::Rect::from_min_max(
                egui::pos2(p.x - step_x * 0.5, area.min.y),
                egui::pos2(p.x + step_x * 0.5, area.max.y),
            );
            let tip = if *tokens > 0 {
                format!("{}: {} tokens", date.format("%d/%m"), Self::fmt_tokens(*tokens))
            } else {
                format!("{}: {}", date.format("%d/%m"), self.tr("sin uso", "no usage"))
            };
            let resp = ui.interact(hit, ui.make_persistent_id(("summary_7d", i)), Sense::hover()).on_hover_text(tip);
            if resp.hovered() {
                hovered_idx = Some(i);
            }
        }
        if let Some(i) = hovered_idx {
            ui.painter().circle_filled(pts[i], 3.2, ACCENT);
            ui.painter().circle_stroke(pts[i], 3.2, Stroke::new(1.2, fg()));
        } else if let Some(&last) = pts.last() {
            ui.painter().circle_filled(last, 2.6, ACCENT);
        }

        let top_model = if using_console {
            console_snap.report.as_ref().and_then(|r| {
                let list = if self.config.group_models { &r.models_family } else { &r.models_version };
                list.first().map(|m| m.name.as_str())
            })
        } else {
            self.usage.as_ref().and_then(|u| {
                let list = if self.config.group_models { &u.models_family } else { &u.models_version };
                list.first().map(|m| m.name.as_str())
            })
        };

        if let Some(name) = top_model {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("{}:", self.tr("Modelo popular", "Top model")))
                            .size(11.0)
                            .color(muted_c()),
                    )
                    .wrap_mode(egui::TextWrapMode::Extend),
                );
                ui.add(
                    egui::Label::new(bold(name, 11.0).color(fg()))
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
            });
        }

        if using_console {
            if let Some(r) = &console_snap.report {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("Console · 30d ${:.2}", r.total_cost_usd))
                            .size(10.5)
                            .color(muted_c()),
                    )
                    .wrap_mode(egui::TextWrapMode::Extend),
                );
            }
        } else if self.usage.is_some() {
            ui.add(
                egui::Label::new(
                    RichText::new(self.tr("Últimos 7d · local", "Last 7d · local"))
                        .size(10.5)
                        .color(muted_c()),
                )
                .wrap_mode(egui::TextWrapMode::Extend),
            );
        } else {
            let link = egui::Label::new(RichText::new(self.tr("Conectar Console", "Connect Console")).size(11.5).color(ACCENT).underline())
                .wrap_mode(egui::TextWrapMode::Extend)
                .sense(Sense::click());
            if ui.add(link).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.open_plan.set(true);
            }
        }

        toggled
    }

    pub(crate) fn draw_sticker(&self, ui: &mut egui::Ui, box_rect: egui::Rect, img: Vec2, mood: Mood) {
        let fit = |m: Mood, scale: f32| {
            let aspect = sticker::aspect(m);
            let fit_h = img.y.min(img.x * aspect);
            Vec2::new(fit_h / aspect, fit_h) * scale
        };
        let raw_t = (self.mood_changed_at.elapsed().as_secs_f32() / STICKER_FADE.as_secs_f32()).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - raw_t).powi(3);
        if let Some(prev) = self.prev_mood {
            if raw_t < 1.0 {
                let prev_size = fit(prev, 1.0 - 0.04 * ease);
                let prev_rect = egui::Rect::from_center_size(box_rect.center(), prev_size);
                ui.place(
                    prev_rect,
                    egui::Image::new(sticker::source(prev))
                        .fit_to_exact_size(prev_size)
                        .tint(Color32::WHITE.gamma_multiply(1.0 - ease)),
                );
                let next_size = fit(mood, 0.96 + 0.04 * ease);
                let next_rect = egui::Rect::from_center_size(box_rect.center(), next_size);
                ui.place(
                    next_rect,
                    egui::Image::new(sticker::source(mood))
                        .fit_to_exact_size(next_size)
                        .tint(Color32::WHITE.gamma_multiply(ease)),
                );
                return;
            }
        }
        let fitted = fit(mood, 1.0);
        let at = egui::Rect::from_center_size(box_rect.center(), fitted);
        ui.place(at, egui::Image::new(sticker::source(mood)).fit_to_exact_size(fitted));
    }

    pub(crate) fn header(&self, ui: &mut egui::Ui, mood: Mood, today: u64, sticker_w: f32, gear: bool, usage_lines: bool) -> (bool, bool) {
        let mut gear_clicked = false;
        let mut mode_toggled = false;
        let img = Vec2::new(sticker_w, sticker_w * STICKER_BOX_RATIO);
        let label_font = FontId::new(13.0, FontFamily::Name("bold".into()));
        let widest_label = Mood::ALL
            .iter()
            .map(|m| ui.painter().layout_no_wrap(self.state_label(*m).to_string(), label_font.clone(), fg()).size().x)
            .fold(0.0_f32, f32::max);
        let left_w = img.x.max(widest_label + 16.0).max(78.0);
        let gear_w = if gear { 28.0 } else { 0.0 };
        let gap = 14.0;
        let total = ui.available_width();
        let right_w = (total - left_w - gap - if gear { gear_w + gap } else { 0.0 }).max(40.0);
        let bold_font = |size: f32| FontId::new(size, FontFamily::Name("bold".into()));
        let text = format!("{} {}", Self::fmt_tokens(today), self.tr("tokens hoy", "tokens today"));
        let mut size = 24.0_f32;
        while size > 12.0 && ui.painter().layout_no_wrap(text.clone(), bold_font(size), fg()).size().x > right_w {
            size -= 1.0;
        }

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.allocate_ui_with_layout(Vec2::new(left_w, img.y + 24.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(left_w);
                ui.spacing_mut().item_spacing.y = 6.0;
                let (box_rect, _) = ui.allocate_exact_size(img, Sense::hover());
                self.draw_sticker(ui, box_rect, img, mood);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 4.0, mood_color(mood));
                    ui.label(bold(self.state_label(mood), 13.0).color(fg()));
                });
            });
            ui.vertical(|ui| {
                ui.set_width(right_w);
                ui.spacing_mut().item_spacing.y = 4.5;
                if !usage_lines {
                    ui.add_space((img.y - size) / 2.0);
                }
                ui.add(egui::Label::new(RichText::new(&text).font(bold_font(size)).color(fg())).wrap_mode(egui::TextWrapMode::Extend));
                if usage_lines {
                    mode_toggled = if self.config.plan_view {
                        self.summary_plan_block(ui, right_w)
                    } else {
                        self.summary_api_block(ui, right_w)
                    };
                }
            });
            if gear {
                gear_clicked = gear_button(ui, self.tr("Ajustes", "Settings")).clicked();
            }
        });
        (gear_clicked, mode_toggled)
    }

    pub(crate) fn summary_view(&mut self, ui: &mut egui::Ui, ctx: &Context) {
        let mood = self.mood();
        let today = self.usage.as_ref().map(|u| u.today_tokens).unwrap_or(0);
        let (_, toggled) = self.header(ui, mood, today, 64.0, false, true);
        if toggled {
            self.config.plan_view = !self.config.plan_view;
            self.save_config();
        }
        self.take_open_plan(ctx);
        if let Some(e) = &self.error {
            ui.colored_label(ERROR, format!("{}: {e}", self.tr("No pude leer los logs", "Could not read the logs")));
        }
        let left = ui.available_height() - 20.0;
        ui.add_space(left.max(0.0));
        if chevron_toggle(ui, false, self.tr("Ver detalles", "View details")) {
            self.view = View::Panel;
            self.resize(ctx, PANEL_SIZE);
        }
    }
}
