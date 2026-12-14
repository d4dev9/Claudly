#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod infra;
mod mood;
mod services;
mod sticker;
mod ui;

use eframe::egui::{self, Vec2};
use infra::config::Config;
use services::plan;
use ui::app::{start_view, App};
use ui::theme::{apply_theme, load_fonts, set_palette};
use ui::tray::{app_icon_rgba, build_tray};

pub(crate) const SUMMARY_SIZE: Vec2 = Vec2::new(320.0, 208.0);
pub(crate) const PANEL_SIZE: Vec2 = Vec2::new(340.0, 810.0);
pub(crate) const TITLE_H: f32 = 34.0;

fn main() -> eframe::Result {
    if std::env::args().any(|a| a == "--statusline") {
        plan::run_statusline();
        return Ok(());
    }
    let initial_cfg = Config::load();
    let tray = build_tray(initial_cfg.language.is_spanish());
    let window_level = if initial_cfg.always_on_top {
        egui::WindowLevel::AlwaysOnTop
    } else {
        egui::WindowLevel::Normal
    };
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Claudly")
        .with_icon(egui::IconData { rgba: app_icon_rgba(), width: 64, height: 64 })
        .with_inner_size(start_view().1)
        .with_max_inner_size(start_view().1)
        .with_decorations(false)
        .with_transparent(true)
        .with_window_level(window_level)
        .with_min_inner_size([240.0, 150.0]);
    if let Some([x, y]) = initial_cfg.window_pos {
        viewport = viewport.with_position([x, y]);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        "Claudly",
        options,
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            load_fonts(&cc.egui_ctx);
            set_palette(initial_cfg.theme);
            apply_theme(&cc.egui_ctx);
            Ok(Box::new(App::new(cc.egui_ctx.clone(), tray)))
        }),
    )
}
