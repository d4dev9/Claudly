use crate::mood::Mood;
use crate::services::{console, plan, usage};
use crate::ui::app::{App, View};
use crate::ui::theme::{faint, fg, line, mood_color, muted_c, pct_color, ACCENT, ERROR};
use crate::ui::widgets::{bar_row, bold, card, chevron_toggle, muted, segmented};
use crate::SUMMARY_SIZE;
use eframe::egui::{self, Align, Align2, Context, FontId, Layout, RichText, Sense, Stroke, Vec2};
use std::collections::HashMap;
use std::time::Instant;

fn short_name(path: &str) -> String {
    path.rsplit(['\\', '/'])
        .find(|s| !s.is_empty())
        .unwrap_or(path)
        .to_string()
}

impl App {
    fn plan_window(&self, ui: &mut egui::Ui, title: &str, w: &plan::Window) {
        let width = ui.available_width();
        ui.allocate_ui_with_layout(Vec2::new(width, 18.0), Layout::left_to_right(Align::Center), |ui| {
            muted(ui, title);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(t) = w.resets_at.and_then(|a| self.fmt_reset(a)) {
                    muted(ui, &t);
                }
            });
        });
        ui.label(bold(&format!("{:.0}%", w.used_pct), 24.0).color(fg()));
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 8.0), Sense::hover());
        ui.painter().rect_filled(rect, 4.0, faint());
        let fill = egui::Rect::from_min_size(rect.min, Vec2::new(rect.width() * (w.used_pct as f32 / 100.0).clamp(0.0, 1.0), rect.height()));
        ui.painter().rect_filled(fill, 4.0, pct_color(w.used_pct));
    }

    fn plan_cards(&self, ui: &mut egui::Ui) {
        let snap = self.account_snapshot();
        if snap.connected {
            if let Some(l) = &snap.limits {
                if !l.weekly_only {
                    let w = plan::Window {
                        used_pct: l.session.pct,
                        resets_at: Self::live_reset_epoch(l.session.reset_ms, snap.limits_at),
                    };
                    card(ui, |ui| self.plan_window(ui, self.tr("Sesión de 5 horas", "5-hour session"), &w));
                }
                let wk = plan::Window {
                    used_pct: l.week.pct,
                    resets_at: Self::live_reset_epoch(l.week.reset_ms, snap.limits_at),
                };
                card(ui, |ui| self.plan_window(ui, self.tr("Semana", "Weekly"), &wk));

                if !l.scoped.is_empty() {
                    card(ui, |ui| {
                        muted(ui, self.tr("Por modelo (semanal)", "By model (weekly)"));
                        for s in &l.scoped {
                            let title = match s.share {
                                Some(sh) => format!("{} ({:.0}%)", s.label, sh),
                                None => s.label.clone(),
                            };
                            let val = format!("{:.0}%", s.pct);
                            bar_row(ui, &title, (s.pct as f32 / 100.0).clamp(0.0, 1.0), &val);
                        }
                    });
                }

                if !l.by_product.is_empty() {
                    card(ui, |ui| {
                        muted(ui, self.tr("Por producto (semanal)", "By product (weekly)"));
                        for p in &l.by_product {
                            let val = format!("{:.0}%", p.pct);
                            bar_row(ui, &p.label, (p.pct as f32 / 100.0).clamp(0.0, 1.0), &val);
                        }
                    });
                }

                if let Some(secs) = snap.fetched_at_secs {
                    let time = self.fmt_epoch_time(secs);
                    let txt = format!("{} {time}", self.tr("Actualizado", "Updated"));
                    ui.label(RichText::new(txt).size(11.0).color(muted_c()));
                }
                if let Some(retry) = snap.retry_at {
                    let rem = retry.saturating_duration_since(Instant::now()).as_secs();
                    if rem > 0 {
                        let mins = (rem / 60).max(1);
                        ui.label(
                            RichText::new(format!("{} {mins} min", self.tr("Límite de consultas (429). Reintento en", "Rate limited (429). Retrying in")))
                                .size(11.0)
                                .color(mood_color(Mood::Idle)),
                        );
                    }
                }
            } else {
                card(ui, |ui| {
                    muted(ui, self.tr("Obteniendo límites de tu cuenta...", "Fetching your account limits..."));
                });
            }
            return;
        }
        match (self.conn, &self.plan) {
            (plan::Connection::Connected, Some(p)) => {
                if let Some(w) = p.five_hour {
                    card(ui, |ui| self.plan_window(ui, self.tr("Sesión de 5 horas", "5-hour session"), &w));
                }
                if let Some(w) = p.seven_day {
                    card(ui, |ui| self.plan_window(ui, self.tr("Semana", "Weekly"), &w));
                }
                let time = self.fmt_epoch_time(p.updated_at);
                let (txt, col) = if plan::is_stale(p, plan::now()) {
                    (format!("{} · {time}", self.tr("Desactualizado", "Outdated")), mood_color(Mood::Idle))
                } else {
                    (format!("{} {time}", self.tr("Actualizado", "Updated")), muted_c())
                };
                ui.label(RichText::new(txt).size(11.0).color(col));
                ui.label(
                    RichText::new(self.tr(
                        "Claude Code solo informa totales, sin desglose por modelo.",
                        "Claude Code only reports totals, with no per-model breakdown.",
                    ))
                    .size(11.0)
                    .color(muted_c()),
                );
            }
            _ => card(ui, |ui| {
                let w = ui.available_width();
                self.subscription_lines(ui, w);
            }),
        }
    }

    fn console_api_cards(&self, ui: &mut egui::Ui, snap: &console::Snapshot) {
        let Some(r) = &snap.report else {
            card(ui, |ui| {
                muted(ui, self.tr("Consultando Claude Console...", "Fetching Claude Console..."));
            });
            return;
        };

        card(ui, |ui| {
            let width = ui.available_width();
            ui.allocate_ui_with_layout(Vec2::new(width, 18.0), Layout::left_to_right(Align::Center), |ui| {
                muted(ui, self.tr("Costo real (últimos 30 días)", "Real cost (last 30 days)"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    muted(ui, &format!("{} ${:.2}", self.tr("Hoy", "Today"), r.today_cost_usd));
                });
            });
            ui.label(bold(&format!("${:.2}", r.total_cost_usd), 24.0).color(fg()));
            muted(
                ui,
                &format!(
                    "{}: {} ({}: {})",
                    self.tr("Tokens 30d", "30d tokens"),
                    Self::fmt_tokens(r.total_tokens),
                    self.tr("hoy", "today"),
                    Self::fmt_tokens(r.today_tokens)
                ),
            );
        });

        let models = if self.config.group_models { &r.models_family } else { &r.models_version };
        if !models.is_empty() {
            card(ui, |ui| {
                muted(ui, self.tr("Por modelo (Console)", "By model (Console)"));
                let max_m = models.first().map(|m| m.tokens).unwrap_or(1).max(1) as f32;
                for m in models {
                    bar_row(ui, &m.name, m.tokens as f32 / max_m, &Self::fmt_tokens(m.tokens));
                }
            });
        }

        if !r.cost_items.is_empty() {
            card(ui, |ui| {
                muted(ui, self.tr("Por concepto (USD)", "By line item (USD)"));
                let max_c = r.cost_items.first().map(|c| c.1).unwrap_or(1.0).max(0.01) as f32;
                for (desc, usd) in r.cost_items.iter().take(6) {
                    let resp = bar_row(ui, desc, (*usd as f32 / max_c).clamp(0.0, 1.0), &format!("${usd:.2}"));
                    resp.on_hover_text(desc.clone());
                }
            });
        }

        let time = self.fmt_epoch_time(r.updated_at_secs);
        ui.label(RichText::new(format!("{} {time}", self.tr("Actualizado", "Updated"))).size(11.0).color(muted_c()));
        if let Some(retry) = snap.retry_at {
            let rem = retry.saturating_duration_since(Instant::now()).as_secs();
            if rem > 0 {
                let mins = (rem / 60).max(1);
                ui.label(
                    RichText::new(format!("{} {mins} min", self.tr("Límite de consultas (429). Reintento en", "Rate limited (429). Retrying in")))
                        .size(11.0)
                        .color(mood_color(Mood::Idle)),
                );
            }
        }
    }

    fn api_cards(&self, ui: &mut egui::Ui, u: &usage::Usage) {
        card(ui, |ui| {
            muted(ui, self.tr("Costo estimado (historial)", "Estimated cost (history)"));
            ui.label(bold(&format!("${:.2}", u.total_cost), 24.0).color(fg()));
        });

        card(ui, |ui| {
            muted(ui, self.tr("Por modelo", "By model"));
            let models = if self.config.group_models { &u.models_family } else { &u.models_version };
            let max_m = models.first().map(|m| m.tokens).unwrap_or(1).max(1) as f32;
            for m in models {
                let cost = match (m.cost_usd, m.partial) {
                    (None, _) => self.tr("sin precio", "no price").to_string(),
                    (Some(c), false) => format!("${:.2}", c),
                    (Some(c), true) => format!("${:.2}+", c),
                };
                bar_row(ui, &m.name, m.tokens as f32 / max_m, &cost);
            }
        });

        card(ui, |ui| {
            muted(ui, self.tr("Por proyecto", "By project"));
            let max_p = u.projects.iter().map(|p| p.1).max().unwrap_or(1).max(1) as f32;
            for (path, tokens) in u.projects.iter().take(5) {
                let resp = bar_row(ui, &short_name(path), *tokens as f32 / max_p, &Self::fmt_tokens(*tokens));
                resp.on_hover_text(path.clone());
            }
        });
    }

    fn days_card(&self, ui: &mut egui::Ui, days: &[(String, u64)]) -> Option<bool> {
        let mut changed = None;
        card(ui, |ui| {
            let width = ui.available_width();
            ui.allocate_ui_with_layout(Vec2::new(width, 24.0), Layout::left_to_right(Align::Center), |ui| {
                muted(ui, self.tr("Últimos 30 días", "Last 30 days"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let labels = [self.tr("Calendario", "Calendar"), self.tr("Barras", "Bars")];
                    if let Some(i) = segmented(ui, "chart_mode", &labels, self.config.chart_bars as usize, None) {
                        changed = Some(i == 1);
                    }
                });
            });
            let today = claudly_core::today_date();
            let by_day: HashMap<&str, u64> = days.iter().map(|(d, t)| (d.as_str(), *t)).collect();
            let cells: Vec<(chrono::NaiveDate, u64)> = (0..30i64)
                .rev()
                .map(|back| {
                    let date = today - chrono::Duration::days(back);
                    let tokens = by_day.get(date.format("%Y-%m-%d").to_string().as_str()).copied().unwrap_or(0);
                    (date, tokens)
                })
                .collect();
            let max_d = cells.iter().map(|c| c.1).max().unwrap_or(1).max(1);
            let tip = |date: &chrono::NaiveDate, tokens: u64| {
                if tokens > 0 {
                    format!("{}: {} tokens", date.format("%d/%m/%Y"), Self::fmt_tokens(tokens))
                } else {
                    format!("{}: {}", date.format("%d/%m/%Y"), self.tr("sin uso", "no usage"))
                }
            };
            let w = ui.available_width();
            if self.config.chart_bars {
                let (gap, plot_h, label_h) = (2.0_f32, 76.0_f32, 16.0_f32);
                let (area, _) = ui.allocate_exact_size(Vec2::new(w, plot_h + label_h), Sense::hover());
                let bw = (w - gap * 29.0) / 30.0;
                let base = area.min.y + plot_h;
                ui.painter().line_segment([egui::pos2(area.left(), base), egui::pos2(area.right(), base)], Stroke::new(1.0, line()));
                for (i, (date, tokens)) in cells.iter().enumerate() {
                    let x = area.min.x + i as f32 * (bw + gap);
                    let h = if *tokens > 0 { (plot_h - 2.0) * (*tokens as f32 / max_d as f32) } else { 0.0 }.max(2.0);
                    let rect = egui::Rect::from_min_max(egui::pos2(x, base - 1.0 - h), egui::pos2(x + bw, base - 1.0));
                    let color = if *tokens == 0 {
                        faint()
                    } else if i == 29 {
                        ACCENT
                    } else {
                        ACCENT.gamma_multiply(0.7)
                    };
                    ui.painter().rect_filled(rect, 2.0, color);
                    let hit = egui::Rect::from_min_max(egui::pos2(x - gap / 2.0, area.min.y), egui::pos2(x + bw + gap / 2.0, base));
                    ui.interact(hit, ui.make_persistent_id(("dia", i)), Sense::hover()).on_hover_text(tip(date, *tokens));
                }
                let font = FontId::proportional(11.0);
                let y = area.max.y;
                ui.painter().text(egui::pos2(area.left(), y), Align2::LEFT_BOTTOM, cells[0].0.format("%d/%m").to_string(), font.clone(), muted_c());
                ui.painter().text(
                    egui::pos2(area.center().x, y),
                    Align2::CENTER_BOTTOM,
                    format!("{} {}", self.tr("máx.", "max"), Self::fmt_tokens(max_d)),
                    font.clone(),
                    muted_c(),
                );
                ui.painter().text(egui::pos2(area.right(), y), Align2::RIGHT_BOTTOM, cells[29].0.format("%d/%m").to_string(), font, muted_c());
            } else {
                let (cols, gap) = (10usize, 4.0_f32);
                let cell = ((w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
                let size = Vec2::new(cols as f32 * cell + (cols as f32 - 1.0) * gap, 3.0 * cell + 2.0 * gap);
                let (area, _) = ui.allocate_exact_size(size, Sense::hover());
                for (i, (date, tokens)) in cells.iter().enumerate() {
                    let min = area.min + Vec2::new((i % cols) as f32 * (cell + gap), (i / cols) as f32 * (cell + gap));
                    let rect = egui::Rect::from_min_size(min, Vec2::splat(cell));
                    let color = if *tokens > 0 { ACCENT.gamma_multiply((0.3 + 0.7 * (*tokens as f32 / max_d as f32)).min(1.0)) } else { faint() };
                    ui.painter().rect_filled(rect, 4.0, color);
                    ui.interact(rect, ui.make_persistent_id(("dia", i)), Sense::hover()).on_hover_text(tip(date, *tokens));
                }
            }
        });
        changed
    }

    pub(crate) fn panel_view(&mut self, ui: &mut egui::Ui, ctx: &Context) {
        let mood = self.mood();
        let Some(u) = self.usage.clone() else {
            ui.label(RichText::new(self.tr("Leyendo tus logs...", "Reading your logs...")).color(muted_c()));
            return;
        };
        ui.spacing_mut().item_spacing.y = 16.0;
        let (gear_clicked, _) = self.header(ui, mood, u.today_tokens, 76.0, true, false);
        self.take_open_plan(ctx);
        if gear_clicked {
            self.view = View::Settings;
        }
        if let Some(e) = &self.error {
            ui.colored_label(ERROR, format!("{}: {e}", self.tr("No pude leer los logs", "Could not read the logs")));
        }

        let width = ui.available_width();
        if let Some(i) = segmented(ui, "usage_mode", &[self.tr("Uso de API", "API usage"), self.tr("Uso del plan", "Plan usage")], self.config.plan_view as usize, Some(width)) {
            self.config.plan_view = i == 1;
            self.save_config();
        }
        let console_snap = self.console_snapshot();
        let using_console = !self.config.plan_view && console_snap.connected && self.config.console_source;
        if self.config.plan_view {
            self.plan_cards(ui);
        } else {
            if console_snap.connected {
                if let Some(i) = segmented(
                    ui,
                    "api_source",
                    &[self.tr("Claude Console", "Claude Console"), self.tr("Logs locales", "Local logs")],
                    if self.config.console_source { 0 } else { 1 },
                    Some(width),
                ) {
                    self.config.console_source = i == 0;
                    self.save_config();
                }
            }
            if using_console {
                self.console_api_cards(ui, &console_snap);
            } else {
                self.api_cards(ui, &u);
            }
        }
        let plan_connected = self.account_snapshot().connected || self.conn == plan::Connection::Connected;
        if !self.config.plan_view || plan_connected {
            let chart_days: &[(String, u64)] = if using_console {
                console_snap.report.as_ref().map(|r| r.days.as_slice()).unwrap_or(&u.days)
            } else {
                &u.days
            };
            if let Some(bars) = self.days_card(ui, chart_days) {
                self.config.chart_bars = bars;
                self.save_config();
            }
        }

        ui.add_space(2.0);
        if chevron_toggle(ui, true, self.tr("Ver resumen", "View summary")) {
            self.view = View::Summary;
            self.resize(ctx, SUMMARY_SIZE);
        }
    }
}
