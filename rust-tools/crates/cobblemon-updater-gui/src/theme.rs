use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke, Visuals};
use std::sync::Arc;

pub const BG_MAIN: Color32 = Color32::from_rgb(13, 16, 28);
pub const BG_CARD: Color32 = Color32::from_rgb(20, 24, 38);
pub const BG_INSET: Color32 = Color32::from_rgb(11, 14, 24);
pub const BORDER_CARD: Color32 = Color32::from_rgb(44, 52, 82);
pub const ACCENT_PURPLE: Color32 = Color32::from_rgb(168, 85, 247);
pub const ACCENT_CYAN: Color32 = Color32::from_rgb(56, 189, 248);
pub const ACCENT_GREEN: Color32 = Color32::from_rgb(52, 211, 153);
pub const ACCENT_AMBER: Color32 = Color32::from_rgb(251, 191, 36);
pub const ACCENT_RED: Color32 = Color32::from_rgb(248, 113, 113);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(241, 245, 249);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(176, 186, 214);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(122, 134, 166);

const HUNINN_FONT: &[u8] = include_bytes!("../../../assets/jf-openhuninn-2.1.ttf");

pub fn install_cjk_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // Embedded cute rounded TC font (justfont open 粉圓 v2.1, SIL OFL 1.1)
    fonts.font_data.insert(
        "huninn".to_owned(),
        Arc::new(FontData::from_static(HUNINN_FONT)),
    );
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "huninn".to_owned());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "huninn".to_owned());

    // System CJK fallback for any rare characters not in open-huninn
    let candidates = [
        r"C:\Windows\Fonts\msjh.ttc",
        r"C:\Windows\Fonts\msjhbd.ttc",
        r"C:\Windows\Fonts\mingliu.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansTC-Regular.otf",
        "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("cjk_fallback".to_owned(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(1, "cjk_fallback".to_owned());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(1, "cjk_fallback".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

pub fn apply_mewtwo_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.dark_mode = true;
    visuals.window_fill = BG_MAIN;
    visuals.panel_fill = BG_MAIN;
    visuals.faint_bg_color = BG_INSET;
    visuals.extreme_bg_color = BG_INSET;
    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.weak_bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_CARD);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(32, 38, 60);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(32, 38, 60);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(72, 84, 128));
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(9);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(48, 56, 88);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(48, 56, 88);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.2_f32, ACCENT_PURPLE);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(9);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(109, 40, 217);
    visuals.widgets.active.bg_fill = Color32::from_rgb(109, 40, 217);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(9);
    visuals.selection.bg_fill = Color32::from_rgb(109, 40, 217);
    visuals.selection.stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);

    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, visuals.clone());
    ctx.set_visuals_of(egui::Theme::Light, visuals.clone());
    ctx.set_visuals(visuals);
}

pub fn load_cover_texture(ctx: &egui::Context, jpg_bytes: &[u8]) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(jpg_bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_image = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture("mewtwo_cover", color_image, egui::TextureOptions::LINEAR))
}
