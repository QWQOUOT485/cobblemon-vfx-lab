use super::*;
use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu;
use egui::{
    CornerRadius, FontData, FontDefinitions, FontFamily, Frame, Margin, RichText, Stroke, Vec2,
    Visuals,
};
use std::sync::Arc;

const HUNINN_FONT: &[u8] = include_bytes!("../assets/jf-openhuninn-2.1.ttf");

fn load_first_existing_font(candidates: &[std::path::PathBuf]) -> Option<Vec<u8>> {
    for path in candidates {
        if path.is_file() {
            if let Ok(bytes) = std::fs::read(path) {
                if !bytes.is_empty() {
                    return Some(bytes);
                }
            }
        }
    }
    None
}

fn system_cjk_font_candidates() -> Vec<std::path::PathBuf> {
    #[cfg(windows)]
    {
        let windir = std::env::var_os("WINDIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
        let fonts = windir.join("Fonts");
        vec![
            fonts.join("msyh.ttc"),
            fonts.join("simhei.ttf"),
            fonts.join("msjh.ttc"),
            fonts.join("simsun.ttc"),
        ]
    }
    #[cfg(target_os = "macos")]
    {
        vec![
            std::path::PathBuf::from("/System/Library/Fonts/PingFang.ttc"),
            std::path::PathBuf::from("/System/Library/Fonts/STHeiti Light.ttc"),
        ]
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        vec![
            std::path::PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"),
            std::path::PathBuf::from("/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc"),
            std::path::PathBuf::from("/usr/share/fonts/wenquanyi/wqy-microhei/wqy-microhei.ttc"),
        ]
    }
}

fn system_symbol_font_candidates() -> Vec<std::path::PathBuf> {
    #[cfg(windows)]
    {
        let windir = std::env::var_os("WINDIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
        let fonts = windir.join("Fonts");
        vec![fonts.join("seguisym.ttf"), fonts.join("segoeui.ttf")]
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

pub fn install_cjk_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // Embedded cute rounded TC font as primary (keeps EXE lean).
    // Runtime system CJK & symbol fonts provide fallback for Simplified Chinese
    // mod filenames (e.g. 扩/展/战/斗/神/兽) and symbols (e.g. ✓).
    fonts.font_data.insert(
        "huninn".to_owned(),
        Arc::new(FontData::from_static(HUNINN_FONT)),
    );
    let mut fallback_keys: Vec<String> = vec!["huninn".to_owned()];

    if let Some(bytes) = load_first_existing_font(&system_cjk_font_candidates()) {
        fonts.font_data.insert(
            "cjk_fallback".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        fallback_keys.push("cjk_fallback".to_owned());
    }
    if let Some(bytes) = load_first_existing_font(&system_symbol_font_candidates()) {
        fonts.font_data.insert(
            "sym_fallback".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        fallback_keys.push("sym_fallback".to_owned());
    }

    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        let entry = fonts.families.entry(family).or_default();
        for (idx, key) in fallback_keys.iter().enumerate() {
            entry.insert(idx, key.clone());
        }
    }
    ctx.set_fonts(fonts);
}

pub fn apply_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.dark_mode = true;
    visuals.window_fill = BG_CARD;
    visuals.panel_fill = BG_MAIN;
    visuals.faint_bg_color = BG_INSET;
    visuals.extreme_bg_color = BG_INSET;
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.window_shadow.color = Color32::from_black_alpha(150);
    visuals.popup_shadow.color = Color32::from_black_alpha(140);

    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.weak_bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_CARD);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.weak_bg_fill = BG_CONTROL;
    visuals.widgets.inactive.bg_fill = BG_CONTROL;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_CONTROL);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(9);

    visuals.widgets.hovered.weak_bg_fill = BG_CONTROL_HOVER;
    visuals.widgets.hovered.bg_fill = BG_CONTROL_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, BRAND.gamma_multiply(0.72));
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(9);

    visuals.widgets.active.weak_bg_fill = SELECTED_BG;
    visuals.widgets.active.bg_fill = SELECTED_BG;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, BRAND);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(9);

    visuals.widgets.open.weak_bg_fill = BG_ELEVATED;
    visuals.widgets.open.bg_fill = BG_ELEVATED;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.open.corner_radius = CornerRadius::same(9);

    visuals.selection.bg_fill = BRAND_DEEP.gamma_multiply(0.72);
    visuals.selection.stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);

    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, visuals.clone());
    ctx.set_visuals_of(egui::Theme::Light, visuals.clone());
    ctx.set_visuals(visuals);

    ctx.style_mut(|style| {
        style.spacing.button_padding = Vec2::new(13.0, 7.0);
        style.spacing.item_spacing = Vec2::new(8.0, 8.0);
        style.spacing.scroll.floating = true;
        style.spacing.scroll.bar_width = 7.0;
    });
}

pub fn card_frame() -> Frame {
    Frame::NONE
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, BORDER_CARD))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
}

pub fn inset_frame() -> Frame {
    Frame::NONE
        .fill(BG_INSET)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
}

pub fn primary_button(
    ui: &mut egui::Ui,
    enabled: bool,
    text: &str,
    font_size: f32,
    min_size: Vec2,
) -> egui::Response {
    let style = ui.style_mut();
    let prev_inactive = style.visuals.widgets.inactive.clone();
    let prev_hovered = style.visuals.widgets.hovered.clone();
    let prev_active = style.visuals.widgets.active.clone();

    if enabled {
        style.visuals.widgets.inactive.weak_bg_fill = BRAND_DEEP;
        style.visuals.widgets.inactive.bg_fill = BRAND_DEEP;
        style.visuals.widgets.inactive.bg_stroke =
            Stroke::new(1.0_f32, BRAND_SOFT.gamma_multiply(0.52));
        style.visuals.widgets.hovered.weak_bg_fill = BRAND_HOVER;
        style.visuals.widgets.hovered.bg_fill = BRAND_HOVER;
        style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, BRAND_SOFT);
        style.visuals.widgets.active.weak_bg_fill = BRAND_ACTIVE;
        style.visuals.widgets.active.bg_fill = BRAND_ACTIVE;
        style.visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, BRAND);
    }

    let btn = egui::Button::new(
        RichText::new(text)
            .size(font_size)
            .strong()
            .color(if enabled { Color32::WHITE } else { TEXT_MUTED }),
    )
    .corner_radius(CornerRadius::same(9))
    .min_size(min_size);
    let resp = ui.add_enabled(enabled, btn);

    let style = ui.style_mut();
    style.visuals.widgets.inactive = prev_inactive;
    style.visuals.widgets.hovered = prev_hovered;
    style.visuals.widgets.active = prev_active;
    resp
}

pub fn secondary_button(
    ui: &mut egui::Ui,
    enabled: bool,
    text: &str,
    font_size: f32,
    min_size: Vec2,
) -> egui::Response {
    let btn = egui::Button::new(RichText::new(text).size(font_size).color(if enabled {
        TEXT_PRIMARY
    } else {
        TEXT_MUTED
    }))
    .corner_radius(CornerRadius::same(9))
    .min_size(min_size);
    ui.add_enabled(enabled, btn)
}

pub fn paint_status_dot(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
    let center = rect.center();
    let halo = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 52);
    ui.painter().circle_filled(center, 6.0, halo);
    ui.painter().circle_filled(center, 3.6, color);
}

pub fn paint_progress_bar(
    painter: &egui::Painter,
    bar_rect: egui::Rect,
    frac: f32,
    warn: bool,
    running: bool,
) {
    painter.rect_filled(bar_rect, CornerRadius::same(4), BG_INSET);
    painter.rect_stroke(
        bar_rect,
        CornerRadius::same(4),
        Stroke::new(
            1.0_f32,
            if warn {
                Color32::from_rgba_unmultiplied(248, 113, 113, 120)
            } else {
                BORDER_SUBTLE
            },
        ),
        egui::StrokeKind::Inside,
    );
    let clamped = frac.clamp(0.0, 1.0);
    if clamped > 0.0 {
        let fill_w = (bar_rect.width() * clamped).max(bar_rect.height().min(bar_rect.width()));
        let fill_rect =
            egui::Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height()));
        let fill_color = if warn { ACCENT_RED } else { BRAND_HOVER };
        painter.rect_filled(fill_rect, CornerRadius::same(4), fill_color);
        if running
            && !warn
            && clamped < 1.0
            && fill_w > 24.0
            && !crate::orbit::prefers_reduced_motion()
        {
            // A moving highlight stays strictly inside confirmed progress.
            let now = painter.ctx().input(|i| i.time);
            let phase = (now / 1.65).fract() as f32;
            let edge = fill_rect.shrink2(Vec2::new(4.0, 1.0));
            let width = edge.width().min(92.0);
            let mid = edge.left() - width + (edge.width() + 2.0 * width) * phase;
            let mut gleam = egui::Mesh::default();
            for (x, alpha) in [(mid - width, 0), (mid, 130), (mid + width * 0.4, 0)] {
                let color = Color32::from_white_alpha(alpha);
                gleam.colored_vertex(egui::pos2(x, edge.top()), color);
                gleam.colored_vertex(egui::pos2(x, edge.bottom()), color);
            }
            gleam
                .indices
                .extend_from_slice(&[0, 1, 2, 1, 3, 2, 2, 3, 4, 3, 5, 4]);
            painter.with_clip_rect(edge).add(egui::Shape::mesh(gleam));
            painter
                .ctx()
                .request_repaint_after(std::time::Duration::from_millis(33));
        }
        if fill_rect.width() >= 12.0 {
            let sheen = egui::Rect::from_min_size(
                egui::pos2(fill_rect.left() + 2.0, fill_rect.top() + 1.0),
                Vec2::new(fill_rect.width() - 4.0, 2.0),
            );
            painter.rect_filled(
                sheen,
                CornerRadius::same(1),
                Color32::from_rgba_unmultiplied(255, 255, 255, 58),
            );
        }
    }
}

fn smootherstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t.clamp(0.0, 1.0)).round() as u8
}

pub fn paint_hero_gradient(painter: &egui::Painter, rect: egui::Rect, art_left: f32, art_w: f32) {
    let cols: usize = 32;
    let rows: usize = 6;
    let w = rect.width().max(1.0);
    let h = rect.height().max(1.0);
    let solid_end_x = art_left + 44.0;
    let fade_end_x = (art_left + art_w * 0.62)
        .min(rect.right() - 245.0)
        .max(solid_end_x + 120.0);

    // Smooth vertex-interpolated charcoal + subtle accent glow mesh over left side of hero.
    let mut mesh = egui::Mesh::default();
    for iy in 0..=rows {
        let v = iy as f32 / rows as f32;
        let y = rect.top() + h * v;
        let glow_v = (1.0 - ((v - 0.34) / 0.72).abs().clamp(0.0, 1.0)).powi(2);
        for ix in 0..=cols {
            let u = ix as f32 / cols as f32;
            let x = rect.left() + w * u;
            let fade_t = if x <= solid_end_x {
                0.0
            } else {
                ((x - solid_end_x) / (fade_end_x - solid_end_x)).clamp(0.0, 1.0)
            };
            let alpha_f = 1.0 - smootherstep(fade_t);
            let glow_h = (1.0 - (u / 0.58).clamp(0.0, 1.0)).powi(2);
            let glow = (glow_h * glow_v * 0.85).clamp(0.0, 1.0);
            let r = lerp_u8(BG_MAIN.r(), HERO_GLOW_RGB.0, glow);
            let g = lerp_u8(BG_MAIN.g(), HERO_GLOW_RGB.1, glow);
            let b = lerp_u8(BG_MAIN.b(), HERO_GLOW_RGB.2, glow);
            let a = (alpha_f * 255.0).round() as u8;
            mesh.colored_vertex(
                egui::pos2(x, y),
                Color32::from_rgba_unmultiplied(r, g, b, a),
            );
        }
    }
    let stride = (cols + 1) as u32;
    for iy in 0..rows {
        for ix in 0..cols {
            let a = iy as u32 * stride + ix as u32;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            mesh.add_triangle(a, b, c);
            mesh.add_triangle(b, d, c);
        }
    }
    painter.add(egui::Shape::mesh(mesh));

    // Smooth bottom vignette merging the banner cleanly into BG_MAIN.
    let fade_h = 26.0_f32.min(h * 0.28);
    let y_start = rect.bottom() - fade_h;
    let mut b_mesh = egui::Mesh::default();
    let v_steps: usize = 6;
    for iy in 0..=v_steps {
        let t = iy as f32 / v_steps as f32;
        let y = y_start + fade_h * t;
        let a = (smootherstep(t) * 185.0).round() as u8;
        let c = Color32::from_rgba_unmultiplied(BG_MAIN.r(), BG_MAIN.g(), BG_MAIN.b(), a);
        b_mesh.colored_vertex(egui::pos2(rect.left(), y), c);
        b_mesh.colored_vertex(egui::pos2(rect.right(), y), c);
    }
    for iy in 0..v_steps {
        let i0 = (iy * 2) as u32;
        b_mesh.add_triangle(i0, i0 + 1, i0 + 2);
        b_mesh.add_triangle(i0 + 1, i0 + 3, i0 + 2);
    }
    painter.add(egui::Shape::mesh(b_mesh));

    // Subtle top vignette for crisp contrast behind the top-right replay button.
    let top_h = 44.0_f32.min(h * 0.34);
    let mut t_mesh = egui::Mesh::default();
    for iy in 0..=4usize {
        let t = iy as f32 / 4.0;
        let y = rect.top() + top_h * t;
        let a = ((1.0 - smootherstep(t)) * 76.0).round() as u8;
        let c = Color32::from_rgba_unmultiplied(BG_MAIN.r(), BG_MAIN.g(), BG_MAIN.b(), a);
        t_mesh.colored_vertex(egui::pos2(rect.left(), y), c);
        t_mesh.colored_vertex(egui::pos2(rect.right(), y), c);
    }
    for iy in 0..4usize {
        let i0 = (iy * 2) as u32;
        t_mesh.add_triangle(i0, i0 + 1, i0 + 2);
        t_mesh.add_triangle(i0 + 1, i0 + 3, i0 + 2);
    }
    painter.add(egui::Shape::mesh(t_mesh));

    painter.line_segment(
        [
            egui::pos2(rect.left(), rect.bottom() - 0.5),
            egui::pos2(rect.right(), rect.bottom() - 0.5),
        ],
        Stroke::new(1.0_f32, HERO_HAIRLINE),
    );
}

pub fn load_cover_texture(ctx: &egui::Context, jpg_bytes: &[u8]) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(jpg_bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_image = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture("launcher_cover", color_image, egui::TextureOptions::LINEAR))
}

pub fn load_window_icon(ico_bytes: &[u8]) -> Option<egui::IconData> {
    let img = image::load_from_memory(ico_bytes).ok()?.to_rgba8();
    let width = img.width();
    let height = img.height();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

pub fn build_wgpu_configuration(force_software: bool) -> WgpuConfiguration {
    let mut cfg = WgpuConfiguration::default();
    cfg.present_mode = wgpu::PresentMode::AutoVsync;

    let backends = if cfg!(windows) {
        // Use DirectX 12 exclusively on Windows so we never touch broken OpenGL ICDs;
        // Microsoft Basic Render Driver (WARP) provides built-in CPU software fallback.
        wgpu::Backends::DX12
    } else {
        wgpu::Backends::PRIMARY | wgpu::Backends::GL
    };

    cfg.wgpu_setup = WgpuSetup::CreateNew(WgpuSetupCreateNew {
        instance_descriptor: wgpu::InstanceDescriptor {
            backends,
            flags: wgpu::InstanceFlags::from_build_config().with_env(),
            backend_options: wgpu::BackendOptions::from_env_or_default(),
            ..Default::default()
        },
        power_preference: if force_software {
            wgpu::PowerPreference::None
        } else {
            wgpu::PowerPreference::LowPower
        },
        native_adapter_selector: Some(Arc::new(move |adapters, surface| {
            let compatible: Vec<&wgpu::Adapter> = adapters
                .iter()
                .filter(|a| surface.map_or(true, |s| a.is_surface_supported(s)))
                .collect();

            let rank = |dt: wgpu::DeviceType| -> u8 {
                if force_software {
                    match dt {
                        wgpu::DeviceType::Cpu => 0,
                        wgpu::DeviceType::VirtualGpu => 1,
                        wgpu::DeviceType::IntegratedGpu => 2,
                        wgpu::DeviceType::DiscreteGpu => 3,
                        wgpu::DeviceType::Other => 4,
                    }
                } else {
                    match dt {
                        wgpu::DeviceType::DiscreteGpu => 0,
                        wgpu::DeviceType::IntegratedGpu => 1,
                        wgpu::DeviceType::VirtualGpu => 2,
                        wgpu::DeviceType::Cpu => 3,
                        wgpu::DeviceType::Other => 4,
                    }
                }
            };

            compatible
                .into_iter()
                .min_by_key(|a| rank(a.get_info().device_type))
                .cloned()
                .ok_or_else(|| "找不到支援的顯示卡或 DirectX 12 WARP 軟體轉譯裝置".to_string())
        })),
        device_descriptor: Arc::new(|adapter| wgpu::DeviceDescriptor {
            label: Some("cobblemon-ui"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }),
    });
    cfg
}
