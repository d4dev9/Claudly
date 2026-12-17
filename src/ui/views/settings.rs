use crate::infra::autostart;
use crate::infra::config::{Config, Language, Theme};
use crate::mood::Mood;
use crate::services::{account_poller, console, plan};
use crate::ui::app::{App, View};
use crate::ui::theme::{apply_theme, fg, mood_color, muted_c, ACCENT, ERROR};
use crate::ui::widgets::{back_button, bold, button, card, choice, muted};
use crate::PANEL_SIZE;
use eframe::egui::{self, Align, Context, RichText, Sense, Vec2};

impl App {
    pub(crate) fn settings_view(&mut self, ui: &mut egui::Ui, ctx: &Context) {
        ui.spacing_mut().item_spacing.y = 16.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if back_button(ui, self.tr("Volver", "Back")) {
                self.view = View::Panel;
                self.resize(ctx, PANEL_SIZE);
            }
            ui.label(bold(self.tr("Ajustes", "Settings"), 15.0).color(fg()));
        });

        self.settings_oauth_card(ui);
        self.settings_statusline_card(ui);
        self.settings_console_card(ui);

        if self.settings_preferences_cards(ui) {
            self.save_config();
            apply_theme(ctx);
        }

        if autostart::is_supported() {
            card(ui, |ui| {
                muted(ui, self.tr("Sistema", "System"));
                let startup_title = if cfg!(target_os = "windows") {
                    self.tr("Iniciar con Windows", "Start with Windows")
                } else {
                    self.tr("Iniciar con el sistema", "Start on login")
                };
                if choice(
                    ui,
                    self.autostart_enabled,
                    startup_title,
                    self.tr("Abre Claudly automáticamente al iniciar sesión", "Launch Claudly automatically on sign-in"),
                ) {
                    let next = !self.autostart_enabled;
                    match autostart::set_enabled(next) {
                        Ok(()) => {
                            self.autostart_enabled = next;
                            self.autostart_err = None;
                        }
                        Err(e) => {
                            crate::infra::log::error(&format!("autostart: {e}"));
                            self.autostart_err = Some(e);
                        }
                    }
                }
                if let Some(e) = &self.autostart_err {
                    ui.label(RichText::new(e).size(12.0).color(ERROR));
                }
                if choice(
                    ui,
                    self.config.plan_alerts,
                    self.tr("Alertas de cuota", "Quota alerts"),
                    self.tr("Notifica al llegar al 75 %, 90 % y 100 % del plan", "Notify at 75%, 90%, and 100% plan usage"),
                ) {
                    self.config.plan_alerts = !self.config.plan_alerts;
                    self.save_config();
                }
            });
        }

        if let Some(path) = Config::path() {
            ui.label(
                RichText::new(format!("{} {}", self.tr("Los ajustes se guardan en", "Settings are saved in"), path.display()))
                    .size(12.0)
                    .color(muted_c()),
            );
        }
        ui.label(
            RichText::new(format!("{} {}", self.tr("Versión", "Version"), env!("CARGO_PKG_VERSION"))).size(12.0).color(muted_c()),
        );
    }

    fn settings_oauth_card(&mut self, ui: &mut egui::Ui) {
        let snap = self.account_snapshot();
        card(ui, |ui| {
            if self.focus_plan {
                ui.scroll_to_cursor(Some(Align::TOP));
                self.focus_plan = false;
            }
            muted(ui, self.tr("Cuenta de Claude (OAuth)", "Claude account (OAuth)"));
            let (status, color) = if snap.connected {
                (self.tr("Conectado", "Connected"), mood_color(Mood::Working))
            } else {
                (self.tr("Desconectado", "Disconnected"), muted_c())
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 4.0, color);
                ui.label(RichText::new(status).size(13.0).color(fg()));
                if let Some(plan) = snap.profile.as_ref().and_then(|p| p.plan.as_deref()) {
                    ui.label(RichText::new(format!("· {plan}")).size(12.0).color(ACCENT));
                }
            });

            if snap.connected {
                if let Some(email) = snap.profile.as_ref().and_then(|p| p.email.as_deref()) {
                    ui.label(RichText::new(email).size(12.0).color(muted_c()));
                }
                if let Some(l) = &snap.limits {
                    if !l.weekly_only {
                        ui.label(
                            RichText::new(format!("{}: {:.0}%", self.tr("Sesión de 5 h", "5-hour session"), l.session.pct))
                                .size(12.0)
                                .color(fg()),
                        );
                    }
                    ui.label(
                        RichText::new(format!("{}: {:.0}%", self.tr("Semanal", "Weekly"), l.week.pct))
                            .size(12.0)
                            .color(fg()),
                    );
                }
                if let Some(secs) = snap.fetched_at_secs {
                    let time = self.fmt_epoch_time(secs);
                    ui.label(RichText::new(format!("{} {time}", self.tr("Actualizado", "Updated"))).size(12.0).color(muted_c()));
                }
                if button(ui, self.tr("Desconectar cuenta", "Disconnect account")) {
                    let _ = self.account_cmd.send(account_poller::Command::Logout);
                    self.login_code.clear();
                }
            } else {
                match &snap.login {
                    account_poller::Login::Idle => {
                        ui.label(
                            RichText::new(self.tr(
                                "Inicia sesión para ver tus porcentajes reales de sesión y semana.",
                                "Sign in to see your real session and weekly percentages.",
                            ))
                            .size(12.0)
                            .color(muted_c()),
                        );
                        if button(ui, self.tr("Conectar con Claude", "Connect with Claude")) {
                            let _ = self.account_cmd.send(account_poller::Command::BeginLogin);
                        }
                    }
                    account_poller::Login::AwaitingCode | account_poller::Login::Connecting | account_poller::Login::Failed(_) => {
                        let connecting = snap.login == account_poller::Login::Connecting;
                        ui.label(bold(self.tr("Termina de iniciar sesión", "Finish logging in"), 13.0).color(fg()));
                        let err = match &snap.login {
                            account_poller::Login::Failed(e) => Some(e.as_str()),
                            _ => None,
                        };
                        let hint = err.unwrap_or_else(|| {
                            self.tr("Pega el código que muestra el navegador", "Paste the code the browser shows")
                        });
                        ui.label(RichText::new(hint).size(12.0).color(if err.is_some() { ERROR } else { muted_c() }));

                        let edit = egui::TextEdit::singleline(&mut self.login_code)
                            .hint_text("code#state")
                            .char_limit(1024)
                            .desired_width(ui.available_width());
                        let resp = ui.add_enabled(!connecting, edit);
                        let entered = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                        let btn_label = if connecting {
                            self.tr("Conectando...", "Connecting...")
                        } else {
                            self.tr("Conectar", "Connect")
                        };
                        let clicked = ui.add_enabled_ui(!connecting, |ui| button(ui, btn_label)).inner;
                        if !connecting && (clicked || entered) && !self.login_code.trim().is_empty() {
                            let code = std::mem::take(&mut self.login_code);
                            let _ = self.account_cmd.send(account_poller::Command::CompleteLogin(code));
                        }

                        ui.add_enabled_ui(!connecting, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 12.0;
                                let reopen = egui::Label::new(
                                    RichText::new(self.tr("Abrir navegador de nuevo", "Open the browser again"))
                                        .size(12.0)
                                        .color(ACCENT)
                                        .underline(),
                                )
                                .sense(Sense::click());
                                if ui.add(reopen).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    let _ = self.account_cmd.send(account_poller::Command::BeginLogin);
                                }
                                let cancel = egui::Label::new(
                                    RichText::new(self.tr("Cancelar", "Cancel"))
                                        .size(12.0)
                                        .color(muted_c())
                                        .underline(),
                                )
                                .sense(Sense::click());
                                if ui.add(cancel).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    self.login_code.clear();
                                    let _ = self.account_cmd.send(account_poller::Command::CancelLogin);
                                }
                            });
                        });
                    }
                }
            }
        });
    }

    fn settings_statusline_card(&mut self, ui: &mut egui::Ui) {
        let mut plan_result: Option<Result<(), String>> = None;
        card(ui, |ui| {
            muted(ui, self.tr("Plan vía statusLine (local)", "Plan via statusLine (local)"));
            let (status, color) = match self.conn {
                plan::Connection::Connected => (self.tr("Conectado", "Connected"), mood_color(Mood::Working)),
                plan::Connection::Pending => (self.tr("Pendiente", "Pending"), mood_color(Mood::Idle)),
                plan::Connection::Unavailable => (self.tr("No disponible", "Unavailable"), muted_c()),
                plan::Connection::Disconnected => (self.tr("Desconectado", "Disconnected"), muted_c()),
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 4.0, color);
                ui.label(RichText::new(status).size(13.0).color(fg()));
            });
            let note = match self.conn {
                plan::Connection::Pending => Some(self.tr("Aún no hay datos. Usa Claude Code una vez.", "No data yet. Use Claude Code once.")),
                plan::Connection::Unavailable => {
                    Some(self.tr("Usas una API key o tu cuenta no envía datos de plan.", "You use an API key, or your account sends no plan data."))
                }
                _ => None,
            };
            if let Some(n) = note {
                ui.label(RichText::new(n).size(12.0).color(muted_c()));
            }
            if let (plan::Connection::Connected, Some(p)) = (self.conn, &self.plan) {
                if let Some(w) = p.five_hour {
                    ui.label(RichText::new(format!("{}: {:.0}%", self.tr("Sesión de 5 h", "5-hour session"), w.used_pct)).size(12.0).color(fg()));
                }
                if let Some(w) = p.seven_day {
                    ui.label(RichText::new(format!("{}: {:.0}%", self.tr("Semanal", "Weekly"), w.used_pct)).size(12.0).color(fg()));
                }
                let time = self.fmt_epoch_time(p.updated_at);
                let txt = if plan::is_stale(p, plan::now()) {
                    format!("{} · {time}", self.tr("Desactualizado", "Outdated"))
                } else {
                    format!("{} {time}", self.tr("Actualizado", "Updated"))
                };
                ui.label(RichText::new(txt).size(12.0).color(muted_c()));
            }
            if let Some(e) = &self.conn_err {
                let msg = match e.strip_prefix("invalid:") {
                    Some(path) => format!(
                        "{} {}",
                        self.tr("settings.json no es JSON válido; no lo modifiqué:", "settings.json is not valid JSON; I left it untouched:"),
                        path
                    ),
                    None => e.clone(),
                };
                ui.label(RichText::new(msg).size(12.0).color(ERROR));
            }
            if self.conn == plan::Connection::Disconnected {
                if button(ui, self.tr("Conectar", "Connect")) {
                    plan_result = Some(plan::connect());
                }
            } else if button(ui, self.tr("Desconectar", "Disconnect")) {
                plan_result = Some(plan::disconnect());
            }
        });
        if let Some(r) = plan_result {
            self.refresh_plan(true);
            if let Err(e) = r {
                self.conn_err = Some(e);
            }
        }
    }

    fn settings_console_card(&mut self, ui: &mut egui::Ui) {
        let console_snap = self.console_snapshot();
        card(ui, |ui| {
            muted(ui, self.tr("Claude Console (API Keys)", "Claude Console (API Keys)"));
            let (status, color) = if console_snap.connected {
                (self.tr("Conectado", "Connected"), mood_color(Mood::Working))
            } else {
                (self.tr("Desconectado", "Disconnected"), muted_c())
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 4.0, color);
                ui.label(RichText::new(status).size(13.0).color(fg()));
            });

            if console_snap.connected {
                if let Some(r) = &console_snap.report {
                    ui.label(
                        RichText::new(format!(
                            "{}: ${:.2} · {}: ${:.2}",
                            self.tr("Hoy", "Today"),
                            r.today_cost_usd,
                            self.tr("30 días", "30 days"),
                            r.total_cost_usd
                        ))
                        .size(12.0)
                        .color(fg()),
                    );
                    let time = self.fmt_epoch_time(r.updated_at_secs);
                    ui.label(RichText::new(format!("{} {time}", self.tr("Actualizado", "Updated"))).size(12.0).color(muted_c()));
                }
                if let Some(e) = &console_snap.error {
                    ui.label(RichText::new(e).size(12.0).color(ERROR));
                }
                if button(ui, self.tr("Actualizar ahora", "Refresh now")) {
                    let _ = self.console_cmd.send(console::Command::Refresh);
                }
                if button(ui, self.tr("Desconectar Console", "Disconnect Console")) {
                    let _ = self.console_cmd.send(console::Command::Disconnect);
                    self.console_key.clear();
                }
            } else {
                ui.label(
                    RichText::new(self.tr(
                        "Conecta tu Admin API Key (sk-ant-admin...) de Claude Console para ver consumo y costo real.",
                        "Connect your Claude Console Admin API Key (sk-ant-admin...) to see real usage and cost.",
                    ))
                    .size(12.0)
                    .color(muted_c()),
                );
                if let console::ConnectState::Failed(e) = &console_snap.state {
                    ui.label(RichText::new(e).size(12.0).color(ERROR));
                }
                let connecting = console_snap.state == console::ConnectState::Connecting;
                let edit = egui::TextEdit::singleline(&mut self.console_key)
                    .password(true)
                    .hint_text("sk-ant-admin-...")
                    .char_limit(512)
                    .desired_width(ui.available_width());
                let resp = ui.add_enabled(!connecting, edit);
                let entered = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let btn_label = if connecting {
                    self.tr("Conectando...", "Connecting...")
                } else {
                    self.tr("Conectar Console", "Connect Console")
                };
                let clicked = ui.add_enabled_ui(!connecting, |ui| button(ui, btn_label)).inner;
                if !connecting && (clicked || entered) && !self.console_key.trim().is_empty() {
                    let key = std::mem::take(&mut self.console_key);
                    let _ = self.console_cmd.send(console::Command::Connect(key));
                }
            }
        });
    }

    fn settings_preferences_cards(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;

        card(ui, |ui| {
            muted(ui, self.tr("Modelos", "Models"));
            if choice(ui, self.config.group_models, self.tr("Agrupar por familia", "Group by family"), "Sonnet, Haiku, Opus") {
                self.config.group_models = true;
                changed = true;
            }
            if choice(ui, !self.config.group_models, self.tr("Mostrar cada versión", "Show each version"), "Sonnet 4.5, Sonnet 5, Sonnet 5.5") {
                self.config.group_models = false;
                changed = true;
            }
        });

        card(ui, |ui| {
            muted(ui, self.tr("Idioma", "Language"));
            let options = [
                (Language::Auto, self.tr("Autodetectar", "Auto-detect")),
                (Language::Spanish, "Español"),
                (Language::English, "English"),
            ];
            for (lang, label) in options {
                if choice(ui, self.config.language == lang, label, "") {
                    self.config.language = lang;
                    changed = true;
                }
            }
        });

        card(ui, |ui| {
            muted(ui, self.tr("Tema", "Theme"));
            let options = [
                (Theme::Dark, self.tr("Oscuro (predeterminado)", "Dark (default)"), true),
                (Theme::Light, self.tr("Claro", "Light"), true),
                (Theme::Glass, self.tr("Cristal", "Glass"), true),
                (Theme::Gradient, self.tr("Degradado", "Gradient"), true),
            ];
            for (theme, label, enabled) in options {
                let clicked = ui.add_enabled_ui(enabled, |ui| choice(ui, self.config.theme == theme, label, "")).inner;
                if clicked {
                    self.config.theme = theme;
                    changed = true;
                }
            }
        });

        card(ui, |ui| {
            muted(ui, self.tr("Zona horaria", "Time zone"));
            let detected = iana_time_zone::get_timezone().unwrap_or_else(|_| "UTC".into());
            let auto_label = format!("{} ({})", self.tr("Autodetectar", "Auto-detect"), detected);
            let selected = match &self.config.timezone {
                Some(tz) => tz.clone(),
                None => auto_label.clone(),
            };
            let filter = &mut self.tz_filter;
            let mut picked: Option<Option<String>> = None;
            egui::ComboBox::from_id_salt("timezone")
                .width(ui.available_width() - 8.0)
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    ui.add(egui::TextEdit::singleline(filter).hint_text("🔍").desired_width(f32::INFINITY));
                    let needle = filter.to_lowercase();
                    egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                        if needle.is_empty() && ui.selectable_label(false, &auto_label).clicked() {
                            picked = Some(None);
                        }
                        for tz in chrono_tz::TZ_VARIANTS {
                            let name = tz.name();
                            if (needle.is_empty() || name.to_lowercase().contains(&needle)) && ui.selectable_label(false, name).clicked() {
                                picked = Some(Some(name.to_string()));
                            }
                        }
                    });
                });
            if let Some(p) = picked {
                self.config.timezone = p;
                changed = true;
            }
        });

        changed
    }
}
