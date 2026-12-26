use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu;
use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke, Visuals};
use std::sync::Arc;

pub const BG_MAIN: Color32 = Color32::from_rgb(10, 17, 22);
pub const BG_CARD: Color32 = Color32::from_rgb(15, 26, 34);
pub const BG_INSET: Color32 = Color32::from_rgb(8, 14, 19);
pub const BORDER_CARD: Color32 = Color32::from_rgb(28, 62, 68);
pub const ACCENT_EMERALD: Color32 = Color32::from_rgb(16, 185, 129);
pub const ACCENT_EMERALD_SOFT: Color32 = Color32::from_rgb(110, 231, 183);
pub const ACCENT_CYAN: Color32 = Color32::from_rgb(56, 189, 248);
pub const ACCENT_AMBER: Color32 = Color32::from_rgb(253, 224, 71);
pub const ACCENT_RED: Color32 = Color32::from_rgb(248, 113, 113);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(236, 253, 245);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(184, 212, 208);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(122, 154, 152);

const HUNINN_FONT: &[u8] = include_bytes!("../../../assets/jf-openhuninn-2.1.ttf");

pub fn install_cjk_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // Embedded cute rounded TC font ONLY (no 21 MB system msjh.ttc bloat).
    // egui default_fonts remain as automatic fallback for ASCII/symbols.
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
    ctx.set_fonts(fonts);
}

pub fn apply_rayquaza_theme(ctx: &egui::Context) {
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
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(20, 42, 50);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(20, 42, 50);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(44, 96, 98));
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(9);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(26, 60, 68);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(26, 60, 68);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.2_f32, ACCENT_EMERALD);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(9);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(16, 128, 92);
    visuals.widgets.active.bg_fill = Color32::from_rgb(16, 128, 92);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(9);
    visuals.selection.bg_fill = Color32::from_rgb(16, 110, 88);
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
    Some(ctx.load_texture("rayquaza_cover", color_image, egui::TextureOptions::LINEAR))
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
            required_limits: wgpu::Limits::downlevel_defaults()
                .using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }),
    });
    cfg
}
