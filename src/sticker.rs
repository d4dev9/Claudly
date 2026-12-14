use crate::mood::Mood;
use eframe::egui::{self, ImageSource};

pub fn source(mood: Mood) -> ImageSource<'static> {
    match mood {
        Mood::Idle => egui::include_image!("../assets/stickers/coffee.png"),
        Mood::Working => egui::include_image!("../assets/stickers/cooking.png"),
        Mood::Sleep => egui::include_image!("../assets/stickers/sleep.png"),
        Mood::Tired => egui::include_image!("../assets/stickers/tired.png"),
        Mood::Fire => egui::include_image!("../assets/stickers/fire.png"),
        Mood::Exhausted => egui::include_image!("../assets/stickers/exhausted.png"),
        Mood::Agents => egui::include_image!("../assets/stickers/agents.png"),
    }
}

pub fn aspect(mood: Mood) -> f32 {
    match mood {
        Mood::Idle => 151.0 / 256.0,
        Mood::Working => 144.0 / 256.0,
        Mood::Sleep => 1.0,
        Mood::Tired => 208.0 / 256.0,
        Mood::Fire => 208.0 / 256.0,
        Mood::Exhausted => 176.0 / 256.0,
        Mood::Agents => 251.0 / 256.0,
    }
}
