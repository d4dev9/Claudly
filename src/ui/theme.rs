use crate::infra::config::Theme;
use crate::mood::Mood;
use eframe::egui::epaint::{Mesh, Vertex};
use eframe::egui::{self, Color32, Context, FontData, FontDefinitions, FontFamily, Pos2, Rect, Stroke, StrokeKind};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

static THEME: AtomicU8 = AtomicU8::new(0);

pub(crate) const ACCENT: Color32 = Color32::from_rgb(224, 100, 58);
pub(crate) const ERROR: Color32 = Color32::from_rgb(255, 120, 100);

fn encode(theme: Theme) -> u8 {
    match theme {
        Theme::Dark => 0,
        Theme::Light => 1,
        Theme::Glass => 2,
        Theme::Gradient => 3,
    }
}

pub(crate) fn current_theme() -> Theme {
    match THEME.load(Ordering::Relaxed) {
        1 => Theme::Light,
        2 => Theme::Glass,
        3 => Theme::Gradient,
        _ => Theme::Dark,
    }
}

pub(crate) fn set_palette(theme: Theme) {
    THEME.store(encode(theme), Ordering::Relaxed);
}

pub(crate) fn bg() -> Color32 {
    match current_theme() {
        Theme::Dark => Color32::from_rgb(28, 28, 31),
        Theme::Light => Color32::from_rgb(244, 243, 238),
        Theme::Glass => Color32::from_rgba_unmultiplied(18, 22, 32, 206),
        Theme::Gradient => Color32::from_rgb(22, 18, 22),
    }
}

pub(crate) fn card_bg() -> Color32 {
    match current_theme() {
        Theme::Dark => Color32::from_rgb(37, 37, 42),
        Theme::Light => Color32::from_rgb(255, 255, 255),
        Theme::Glass => Color32::from_rgba_unmultiplied(16, 20, 30, 108),
        Theme::Gradient => Color32::from_rgba_unmultiplied(20, 15, 17, 185),
    }
}

pub(crate) fn card_stroke() -> Stroke {
    match current_theme() {
        Theme::Dark | Theme::Light => Stroke::NONE,
        Theme::Glass => Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 44)),
        Theme::Gradient => Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 205, 180, 28)),
    }
}

pub(crate) fn seg_active_bg() -> Color32 {
    match current_theme() {
        Theme::Dark | Theme::Light => bg(),
        Theme::Glass => Color32::from_rgba_unmultiplied(255, 255, 255, 36),
        Theme::Gradient => Color32::from_rgba_unmultiplied(179, 85, 56, 195),
    }
}

pub(crate) fn fg() -> Color32 {
    match current_theme() {
        Theme::Dark => Color32::from_rgb(237, 237, 234),
        Theme::Light => Color32::from_rgb(36, 36, 34),
        Theme::Glass => Color32::from_rgb(244, 247, 252),
        Theme::Gradient => Color32::from_rgb(245, 242, 238),
    }
}

pub(crate) fn muted_c() -> Color32 {
    match current_theme() {
        Theme::Dark => Color32::from_rgb(154, 154, 150),
        Theme::Light => Color32::from_rgb(110, 110, 104),
        Theme::Glass => Color32::from_rgb(176, 186, 202),
        Theme::Gradient => Color32::from_rgb(214, 194, 184),
    }
}

pub(crate) fn faint() -> Color32 {
    match current_theme() {
        Theme::Dark => Color32::from_rgb(51, 51, 58),
        Theme::Light => Color32::from_rgb(226, 225, 218),
        Theme::Glass => Color32::from_rgba_unmultiplied(255, 255, 255, 24),
        Theme::Gradient => Color32::from_rgba_unmultiplied(255, 210, 188, 30),
    }
}

pub(crate) fn line() -> Color32 {
    match current_theme() {
        Theme::Dark => Color32::from_rgb(52, 52, 59),
        Theme::Light => Color32::from_rgb(216, 215, 207),
        Theme::Glass => Color32::from_rgba_unmultiplied(255, 255, 255, 42),
        Theme::Gradient => Color32::from_rgba_unmultiplied(255, 210, 188, 48),
    }
}

pub(crate) fn clear_color() -> [f32; 4] {
    match current_theme() {
        Theme::Glass => [0.0, 0.0, 0.0, 0.0],
        _ => {
            let c = bg();
            [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0, 1.0]
        }
    }
}

fn push_quad(mesh: &mut Mesh, tl: (Pos2, Color32), tr: (Pos2, Color32), bl: (Pos2, Color32), br: (Pos2, Color32)) {
    let base = mesh.vertices.len() as u32;
    let uv = Pos2::ZERO;
    mesh.vertices.push(Vertex { pos: tl.0, uv, color: tl.1 });
    mesh.vertices.push(Vertex { pos: tr.0, uv, color: tr.1 });
    mesh.vertices.push(Vertex { pos: br.0, uv, color: br.1 });
    mesh.vertices.push(Vertex { pos: bl.0, uv, color: bl.1 });
    mesh.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

pub(crate) fn paint_backdrop(ui: &egui::Ui, rect: Rect) {
    let painter = ui.painter();
    match current_theme() {
        Theme::Dark | Theme::Light => {}
        Theme::Gradient => {
            let mid_y = rect.top() + rect.height() * 0.36;
            let tl = (rect.left_top(), Color32::from_rgb(179, 85, 56));
            let tr = (rect.right_top(), Color32::from_rgb(112, 48, 38));
            let ml = (Pos2::new(rect.left(), mid_y), Color32::from_rgb(64, 31, 29));
            let mr = (Pos2::new(rect.right(), mid_y), Color32::from_rgb(34, 22, 25));
            let bl = (rect.left_bottom(), Color32::from_rgb(22, 18, 22));
            let br = (rect.right_bottom(), Color32::from_rgb(17, 16, 20));
            let mut mesh = Mesh::default();
            push_quad(&mut mesh, tl, tr, ml, mr);
            push_quad(&mut mesh, ml, mr, bl, br);
            painter.add(egui::Shape::mesh(mesh));
        }
        Theme::Glass => {
            let tl = (rect.left_top(), Color32::from_rgba_unmultiplied(40, 48, 66, 122));
            let tr = (rect.right_top(), Color32::from_rgba_unmultiplied(22, 27, 38, 112));
            let bl = (rect.left_bottom(), Color32::from_rgba_unmultiplied(16, 20, 30, 128));
            let br = (rect.right_bottom(), Color32::from_rgba_unmultiplied(12, 15, 22, 138));
            let mut mesh = Mesh::default();
            push_quad(&mut mesh, tl, tr, bl, br);
            painter.add(egui::Shape::mesh(mesh));
            painter.line_segment(
                [Pos2::new(rect.left() + 1.0, rect.top() + 0.5), Pos2::new(rect.right() - 1.0, rect.top() + 0.5)],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 76)),
            );
            painter.rect_stroke(
                rect.shrink(0.5),
                0.0,
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 36)),
                StrokeKind::Inside,
            );
        }
    }
}

pub(crate) fn mood_color(mood: Mood) -> Color32 {
    match mood {
        Mood::Working => Color32::from_rgb(76, 190, 110),
        Mood::Idle => Color32::from_rgb(235, 175, 60),
        Mood::Sleep => Color32::from_rgb(120, 140, 240),
        Mood::Tired => Color32::from_rgb(235, 140, 60),
        Mood::Fire => Color32::from_rgb(230, 80, 50),
        Mood::Exhausted => Color32::from_rgb(200, 40, 50),
        Mood::Agents => Color32::from_rgb(170, 110, 230),
    }
}

pub(crate) fn pct_color(p: f64) -> Color32 {
    if p >= 100.0 {
        mood_color(Mood::Exhausted)
    } else if p >= 90.0 {
        mood_color(Mood::Fire)
    } else if p >= 75.0 {
        mood_color(Mood::Tired)
    } else {
        ACCENT
    }
}

pub(crate) fn load_fonts(ctx: &Context) {
    let candidates: [(&str, &str); 3] = [
        ("C:\\Windows\\Fonts\\segoeui.ttf", "C:\\Windows\\Fonts\\segoeuib.ttf"),
        ("/usr/share/fonts/opentype/inter/Inter-Regular.otf", "/usr/share/fonts/opentype/inter/Inter-Bold.otf"),
        ("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"),
    ];
    let mut fonts = FontDefinitions::default();
    let mut bold_stack = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for (regular, strong) in candidates {
        if let (Ok(r), Ok(b)) = (std::fs::read(regular), std::fs::read(strong)) {
            fonts.font_data.insert("ui-regular".into(), Arc::new(FontData::from_owned(r)));
            fonts.font_data.insert("ui-bold".into(), Arc::new(FontData::from_owned(b)));
            fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "ui-regular".into());
            bold_stack.insert(0, "ui-bold".into());
            break;
        }
    }
    fonts.families.insert(FontFamily::Name("bold".into()), bold_stack);
    ctx.set_fonts(fonts);
}

pub(crate) fn apply_theme(ctx: &Context) {
    let mut v = if current_theme() == Theme::Light { egui::Visuals::light() } else { egui::Visuals::dark() };
    v.panel_fill = bg();
    v.window_fill = bg();
    v.override_text_color = Some(fg());
    v.selection.bg_fill = ACCENT.gamma_multiply(0.4);
    ctx.set_visuals(v);
}
