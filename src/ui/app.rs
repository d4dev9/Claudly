use crate::infra::autostart;
use crate::infra::config::{Config, Theme};
use crate::infra::notify;
use crate::mood::{self, Mood};
use crate::services::{account_poller, agents, console, plan, usage};
use crate::ui::backdrop;
use crate::ui::theme::{bg, clear_color, current_theme, faint, fg, muted_c, paint_backdrop, set_palette, ACCENT, ERROR};
use crate::ui::tray::{TrayAction, TrayHandle};
use crate::{PANEL_SIZE, SUMMARY_SIZE, TITLE_H};
use eframe::egui::{self, Align2, Context, FontId, Frame, Margin, Sense, Stroke, Vec2, ViewportCommand};
use std::cell::Cell;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

const REFRESH: Duration = Duration::from_secs(15);
const WORKING_FOR: Duration = Duration::from_secs(20);
const SLEEP_AFTER: Duration = Duration::from_secs(10 * 60);
pub(crate) const STICKER_BOX_RATIO: f32 = 0.8;
pub(crate) const STICKER_FADE: Duration = Duration::from_millis(260);
const AGENTS_EVERY: Duration = Duration::from_secs(3);
const AGENT_ACTIVE_FOR: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum View {
    Summary,
    Panel,
    Settings,
}

pub(crate) fn start_view() -> (View, Vec2) {
    match std::env::var("CLAUDLY_START").as_deref() {
        Ok("panel") => (View::Panel, PANEL_SIZE),
        Ok("settings") => (View::Settings, PANEL_SIZE),
        _ => (View::Summary, SUMMARY_SIZE),
    }
}

pub(crate) struct App {
    rx: Receiver<Result<usage::Usage, String>>,
    pub(crate) usage: Option<usage::Usage>,
    pub(crate) error: Option<String>,
    pub(crate) view: View,
    pub(crate) config: Config,
    last_total: Option<u64>,
    last_change: Instant,
    working_until: Instant,
    agents_active: bool,
    agents_checked: Instant,
    pub(crate) tz_filter: String,
    pub(crate) plan: Option<plan::PlanData>,
    pub(crate) conn: plan::Connection,
    pub(crate) conn_err: Option<String>,
    last_plan_check: Instant,
    pub(crate) open_plan: Cell<bool>,
    pub(crate) focus_plan: bool,
    account: account_poller::Shared,
    pub(crate) account_cmd: mpsc::Sender<account_poller::Command>,
    pub(crate) login_code: String,
    console: console::Shared,
    pub(crate) console_cmd: mpsc::Sender<console::Command>,
    pub(crate) console_key: String,
    pub(crate) autostart_enabled: bool,
    pub(crate) autostart_err: Option<String>,
    displayed_mood: Mood,
    pub(crate) prev_mood: Option<Mood>,
    pub(crate) mood_changed_at: Instant,
    quitting: bool,
    applied_glass: Option<bool>,
    pos_dirty_at: Option<Instant>,
    alert_tier: Option<u8>,
    tray: TrayHandle,
}

impl App {
    pub(crate) fn new(ctx: Context, tray: TrayHandle) -> Self {
        let (account, account_cmd) = account_poller::spawn(ctx.clone());
        let (console, console_cmd) = console::spawn(ctx);
        let (tx, rx) = mpsc::channel();
        let _ = std::thread::Builder::new().name("usage-poller".into()).spawn(move || loop {
            if tx.send(usage::fetch()).is_err() {
                break;
            }
            std::thread::sleep(REFRESH);
        });
        let now = Instant::now();
        let config = Config::load();
        apply_timezone(&config);
        App {
            rx,
            usage: None,
            error: None,
            view: start_view().0,
            config,
            last_total: None,
            last_change: now,
            working_until: now,
            agents_active: false,
            agents_checked: now.checked_sub(Duration::from_secs(60)).unwrap_or(now),
            tz_filter: String::new(),
            plan: plan::load_plan(),
            conn: plan::Connection::Disconnected,
            conn_err: None,
            last_plan_check: now.checked_sub(Duration::from_secs(60)).unwrap_or(now),
            open_plan: Cell::new(false),
            focus_plan: false,
            account,
            account_cmd,
            login_code: String::new(),
            console,
            console_cmd,
            console_key: String::new(),
            autostart_enabled: autostart::is_enabled(),
            autostart_err: None,
            displayed_mood: Mood::Idle,
            prev_mood: None,
            mood_changed_at: now,
            quitting: false,
            applied_glass: None,
            pos_dirty_at: None,
            alert_tier: None,
            tray,
        }
    }

    pub(crate) fn account_snapshot(&self) -> account_poller::Snapshot {
        self.account.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub(crate) fn console_snapshot(&self) -> console::Snapshot {
        self.console.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub(crate) fn live_reset_epoch(reset_ms: Option<i64>, limits_at: Option<Instant>) -> Option<i64> {
        let ms = reset_ms?;
        let elapsed_ms = limits_at.map(|t| t.elapsed().as_millis() as i64).unwrap_or(0);
        let remaining_secs = (ms - elapsed_ms) / 1000;
        if remaining_secs <= 0 {
            return None;
        }
        Some(plan::now() + remaining_secs)
    }

    fn poll_usage(&mut self) {
        while let Ok(res) = self.rx.try_recv() {
            match res {
                Ok(u) => {
                    if let Some(prev) = self.last_total {
                        if u.total_tokens > prev {
                            self.working_until = Instant::now() + WORKING_FOR;
                            self.last_change = Instant::now();
                        }
                    }
                    self.last_total = Some(u.total_tokens);
                    let _ = self.account_cmd.send(account_poller::Command::Tokens(u.total_tokens));
                    self.usage = Some(u);
                    self.error = None;
                }
                Err(e) => self.error = Some(e),
            }
        }
    }

    pub(crate) fn mood(&self) -> Mood {
        if self.config.plan_view {
            let snap = self.account_snapshot();
            if snap.connected {
                if let Some(l) = &snap.limits {
                    if let Some(m) = mood::from_session_pct(l.session.pct) {
                        return m;
                    }
                }
            }
            if let (plan::Connection::Connected, Some(p)) = (self.conn, &self.plan) {
                if !plan::is_stale(p, plan::now()) {
                    if let Some(pct) = p.five_hour.as_ref().map(|w| w.used_pct) {
                        if let Some(m) = mood::from_session_pct(pct) {
                            return m;
                        }
                    }
                }
            }
        }
        if self.agents_active {
            Mood::Agents
        } else if Instant::now() < self.working_until {
            Mood::Working
        } else if self.last_change.elapsed() > SLEEP_AFTER {
            Mood::Sleep
        } else {
            Mood::Idle
        }
    }

    pub(crate) fn set_visible(&self, ctx: &Context, on: bool) {
        ctx.send_viewport_cmd(ViewportCommand::Visible(on));
        if on {
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
    }

    pub(crate) fn resize(&self, ctx: &Context, size: Vec2) {
        ctx.send_viewport_cmd(ViewportCommand::MaxInnerSize(size));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
    }

    pub(crate) fn refresh_plan(&mut self, force: bool) {
        if !force && self.last_plan_check.elapsed() < Duration::from_secs(3) {
            return;
        }
        self.last_plan_check = Instant::now();
        self.plan = plan::load_plan();
        match plan::connection(&self.plan) {
            Ok(c) => {
                self.conn = c;
                self.conn_err = None;
            }
            Err(e) => {
                self.conn = plan::Connection::Disconnected;
                self.conn_err = Some(e);
            }
        }
    }

    pub(crate) fn take_open_plan(&mut self, ctx: &Context) {
        if self.open_plan.take() {
            self.view = View::Settings;
            self.focus_plan = true;
            self.resize(ctx, PANEL_SIZE);
        }
    }

    pub(crate) fn fmt_epoch_time(&self, secs: i64) -> String {
        let Some(dt) = chrono::DateTime::from_timestamp(secs, 0) else { return "--".into() };
        match self.config.timezone.as_deref().and_then(|n| n.parse::<chrono_tz::Tz>().ok()) {
            Some(tz) => dt.with_timezone(&tz).format("%H:%M").to_string(),
            None => dt.with_timezone(&chrono::Local).format("%H:%M").to_string(),
        }
    }

    pub(crate) fn fmt_tokens(n: u64) -> String {
        if n >= 1_000_000 {
            format!("{:.2}M", n as f64 / 1e6)
        } else if n >= 1_000 {
            format!("{:.1}k", n as f64 / 1e3)
        } else {
            n.to_string()
        }
    }

    pub(crate) fn fmt_reset(&self, at: i64) -> Option<String> {
        let s = at - plan::now();
        if s <= 0 {
            return None;
        }
        let (d, h, m) = (s / 86400, (s % 86400) / 3600, (s % 3600) / 60);
        let t = if d > 0 {
            format!("{d} d {h} h")
        } else if h > 0 {
            format!("{h} h {m:02} min")
        } else {
            format!("{} min", m.max(1))
        };
        Some(format!("{} {t}", self.tr("Reinicia en", "Resets in")))
    }

    pub(crate) fn is_es(&self) -> bool {
        self.config.language.is_spanish()
    }

    pub(crate) fn tr(&self, es: &'static str, en: &'static str) -> &'static str {
        if self.is_es() { es } else { en }
    }

    pub(crate) fn state_label(&self, mood: Mood) -> &'static str {
        match mood {
            Mood::Idle => self.tr("Inactiva", "Idle"),
            Mood::Working => self.tr("Trabajando", "Working"),
            Mood::Sleep => self.tr("Durmiendo", "Sleeping"),
            Mood::Tired => self.tr("Cansada", "Tired"),
            Mood::Fire => self.tr("Al 90 %", "At 90%"),
            Mood::Exhausted => self.tr("Sin límite", "Limit reached"),
            Mood::Agents => self.tr("Con agentes", "With agents"),
        }
    }

    pub(crate) fn save_config(&self) {
        set_palette(self.config.theme);
        apply_timezone(&self.config);
        self.tray.set_language(self.is_es());
        if let Err(e) = self.config.save() {
            crate::infra::log::error(&format!("no pude guardar los ajustes: {e}"));
        }
    }

    fn current_session_pct(&self) -> Option<f64> {
        let snap = self.account_snapshot();
        if snap.connected {
            return snap.limits.as_ref().map(|l| l.session.pct);
        }
        if let (plan::Connection::Connected, Some(p)) = (self.conn, &self.plan) {
            if !plan::is_stale(p, plan::now()) {
                return p.five_hour.as_ref().map(|w| w.used_pct);
            }
        }
        None
    }

    fn check_plan_alerts(&mut self) {
        let Some(pct) = self.current_session_pct() else {
            return;
        };
        let tier = notify::tier_for_pct(pct);
        let Some(prev) = self.alert_tier else {
            self.alert_tier = Some(tier);
            return;
        };
        if !self.config.plan_alerts {
            self.alert_tier = Some(tier);
            return;
        }
        if tier > prev {
            let (title, body) = match tier {
                1 => (
                    self.tr("Claudly · Sesión al 75 %", "Claudly · Session at 75%"),
                    self.tr("Has usado el 75 % de tu ventana de 5 horas.", "You have used 75% of your 5-hour session."),
                ),
                2 => (
                    self.tr("Claudly · Sesión al 90 %", "Claudly · Session at 90%"),
                    self.tr("Cerca del límite de tu ventana de 5 horas.", "Close to your 5-hour session limit."),
                ),
                _ => (
                    self.tr("Claudly · Límite alcanzado", "Claudly · Limit reached"),
                    self.tr("Has llegado al 100 % de tu ventana de 5 horas.", "You have reached 100% of your 5-hour session."),
                ),
            };
            notify::send(title, body);
            self.alert_tier = Some(tier);
        } else if pct < 70.0 && prev >= 1 {
            notify::send(
                self.tr("Claudly · Sesión reiniciada", "Claudly · Session reset"),
                self.tr("Tu ventana de 5 horas vuelve a estar disponible.", "Your 5-hour session window is available again."),
            );
            self.alert_tier = Some(0);
        }
    }

    fn track_window_pos(&mut self, ctx: &Context) {
        let outer = ctx.input(|i| i.viewport().outer_rect);
        if let Some(rect) = outer {
            let p = rect.min;
            if p.x.is_finite() && p.y.is_finite() {
                let moved = match self.config.window_pos {
                    Some([ox, oy]) => (p.x - ox).abs() > 1.0 || (p.y - oy).abs() > 1.0,
                    None => true,
                };
                if moved {
                    self.config.window_pos = Some([p.x, p.y]);
                    self.pos_dirty_at = Some(Instant::now());
                }
            }
        }
        if let Some(at) = self.pos_dirty_at {
            if at.elapsed() >= Duration::from_millis(600) {
                self.pos_dirty_at = None;
                self.save_config();
            }
        }
    }

    fn title_bar(&mut self, ui: &mut egui::Ui, ctx: &Context) {
        let (rect, drag) = ui.allocate_exact_size(Vec2::new(ui.available_width(), TITLE_H), Sense::click_and_drag());
        if drag.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        ui.painter().text(
            egui::pos2(rect.left() + 14.0, rect.center().y),
            Align2::LEFT_CENTER,
            "Claudly",
            FontId::proportional(12.0),
            muted_c(),
        );
        let mut x = rect.right() - 8.0;
        for kind in 0..4 {
            let r = egui::Rect::from_center_size(egui::pos2(x - 14.0, rect.center().y), Vec2::new(28.0, 24.0));
            x -= 30.0;
            let id = ui.make_persistent_id(("titlebtn", kind));
            let tip = match kind {
                0 => self.tr("Ocultar en bandeja", "Hide to tray"),
                1 if self.view == View::Summary => self.tr("Expandir", "Expand"),
                1 => self.tr("Contraer", "Collapse"),
                2 => self.tr("Minimizar", "Minimize"),
                _ if self.config.always_on_top => self.tr("Dejar de fijar", "Unpin"),
                _ => self.tr("Fijar encima", "Always on top"),
            };
            let resp = ui
                .interact(r, id, Sense::click())
                .on_hover_text(tip)
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let close = kind == 0;
            let pinned = kind == 3 && self.config.always_on_top;
            if resp.hovered() {
                let fill = if close {
                    ERROR.gamma_multiply(0.35)
                } else if pinned {
                    ACCENT.gamma_multiply(0.3)
                } else {
                    faint()
                };
                ui.painter().rect_filled(r, 6.0, fill);
            } else if pinned {
                ui.painter().rect_filled(r, 6.0, ACCENT.gamma_multiply(0.18));
            }
            let icon_color = if pinned {
                ACCENT
            } else if resp.hovered() {
                fg()
            } else {
                muted_c()
            };
            let st = Stroke::new(1.4, icon_color);
            let c = r.center();
            let p = ui.painter();
            match kind {
                0 => {
                    p.line_segment([c + Vec2::new(-4.5, -4.5), c + Vec2::new(4.5, 4.5)], st);
                    p.line_segment([c + Vec2::new(-4.5, 4.5), c + Vec2::new(4.5, -4.5)], st);
                }
                1 => {
                    if self.view == View::Summary {
                        p.line_segment([c + Vec2::new(1.0, -1.0), c + Vec2::new(5.0, -5.0)], st);
                        p.line_segment([c + Vec2::new(1.5, -5.0), c + Vec2::new(5.0, -5.0)], st);
                        p.line_segment([c + Vec2::new(5.0, -5.0), c + Vec2::new(5.0, -1.5)], st);
                        p.line_segment([c + Vec2::new(-1.0, 1.0), c + Vec2::new(-5.0, 5.0)], st);
                        p.line_segment([c + Vec2::new(-5.0, 1.5), c + Vec2::new(-5.0, 5.0)], st);
                        p.line_segment([c + Vec2::new(-5.0, 5.0), c + Vec2::new(-1.5, 5.0)], st);
                    } else {
                        p.line_segment([c + Vec2::new(5.0, -5.0), c + Vec2::new(1.2, -1.2)], st);
                        p.line_segment([c + Vec2::new(1.2, -4.5), c + Vec2::new(1.2, -1.2)], st);
                        p.line_segment([c + Vec2::new(1.2, -1.2), c + Vec2::new(4.5, -1.2)], st);
                        p.line_segment([c + Vec2::new(-5.0, 5.0), c + Vec2::new(-1.2, 1.2)], st);
                        p.line_segment([c + Vec2::new(-4.5, 1.2), c + Vec2::new(-1.2, 1.2)], st);
                        p.line_segment([c + Vec2::new(-1.2, 1.2), c + Vec2::new(-1.2, 4.5)], st);
                    }
                }
                2 => {
                    p.line_segment([c + Vec2::new(-5.0, 4.0), c + Vec2::new(5.0, 4.0)], st);
                }
                _ => {
                    if self.config.always_on_top {
                        p.line_segment([c + Vec2::new(-2.8, -5.0), c + Vec2::new(2.8, -5.0)], st);
                        p.line_segment([c + Vec2::new(-2.0, -5.0), c + Vec2::new(-2.4, -0.5)], st);
                        p.line_segment([c + Vec2::new(2.0, -5.0), c + Vec2::new(2.4, -0.5)], st);
                        p.line_segment([c + Vec2::new(-4.2, -0.5), c + Vec2::new(4.2, -0.5)], st);
                        p.line_segment([c + Vec2::new(0.0, -0.5), c + Vec2::new(0.0, 5.5)], st);
                    } else {
                        p.line_segment([c + Vec2::new(-0.5, -5.0), c + Vec2::new(4.5, 0.0)], st);
                        p.line_segment([c + Vec2::new(0.0, -4.5), c + Vec2::new(-2.8, -0.8)], st);
                        p.line_segment([c + Vec2::new(4.0, -0.5), c + Vec2::new(0.3, 2.3)], st);
                        p.line_segment([c + Vec2::new(-4.0, -1.8), c + Vec2::new(1.3, 3.5)], st);
                        p.line_segment([c + Vec2::new(-1.4, 0.9), c + Vec2::new(-5.0, 4.5)], st);
                    }
                }
            }
            if resp.clicked() {
                match kind {
                    0 => self.set_visible(ctx, false),
                    1 => {
                        if self.view == View::Summary {
                            self.view = View::Panel;
                            self.resize(ctx, PANEL_SIZE);
                        } else {
                            self.view = View::Summary;
                            self.resize(ctx, SUMMARY_SIZE);
                        }
                    }
                    2 => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
                    _ => {
                        self.config.always_on_top = !self.config.always_on_top;
                        let level = if self.config.always_on_top {
                            egui::WindowLevel::AlwaysOnTop
                        } else {
                            egui::WindowLevel::Normal
                        };
                        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
                        self.save_config();
                    }
                }
            }
        }
    }
}

fn apply_timezone(config: &Config) {
    let tz = config.timezone.as_deref().and_then(|n| n.parse::<chrono_tz::Tz>().ok());
    claudly_core::set_timezone(tz);
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        let want_glass = current_theme() == Theme::Glass;
        if self.applied_glass != Some(want_glass) {
            backdrop::set_glass(frame, want_glass);
            self.applied_glass = Some(want_glass);
        }
        self.refresh_plan(false);
        self.poll_usage();
        self.check_plan_alerts();
        self.track_window_pos(ctx);
        match self.tray.poll() {
            Some(TrayAction::Show) => self.set_visible(ctx, true),
            Some(TrayAction::Quit) => {
                self.quitting = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
                return;
            }
            None => {}
        }
        if self.agents_checked.elapsed() > AGENTS_EVERY {
            self.agents_active = agents::active(&claudly_core::default_projects_dir().unwrap_or_default(), AGENT_ACTIVE_FOR);
            self.agents_checked = Instant::now();
        }
        let current_mood = self.mood();
        if current_mood != self.displayed_mood {
            self.prev_mood = Some(self.displayed_mood);
            self.displayed_mood = current_mood;
            self.mood_changed_at = Instant::now();
        }
        if self.prev_mood.is_some() {
            if self.mood_changed_at.elapsed() >= STICKER_FADE {
                self.prev_mood = None;
            } else {
                ctx.request_repaint();
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.set_visible(ctx, false);
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        clear_color()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let panel_fill = match current_theme() {
            Theme::Glass | Theme::Gradient => egui::Color32::TRANSPARENT,
            Theme::Dark | Theme::Light => bg(),
        };
        egui::CentralPanel::default().frame(Frame::new().fill(panel_fill)).show(ui, |ui| {
            let rect = ui.max_rect();
            paint_backdrop(ui, rect);
            self.title_bar(ui, &ctx);
            match self.view {
                View::Summary => {
                    Frame::new().inner_margin(Margin::same(16)).show(ui, |ui| self.summary_view(ui, &ctx));
                }
                View::Panel | View::Settings => {
                    Frame::new().inner_margin(Margin::same(18)).show(ui, |ui| {
                        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                            if self.view == View::Settings {
                                self.settings_view(ui, &ctx);
                            } else {
                                self.panel_view(ui, &ctx);
                            }
                        });
                    });
                }
            }
        });
    }
}
