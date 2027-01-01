use egui::Color32;
#[path = "../../appearance.rs"]
mod appearance;
pub use appearance::*;

// Refined deep charcoal surfaces with jade server identity.
pub const BG_MAIN: Color32 = Color32::from_rgb(11, 14, 17);
pub const BG_CARD: Color32 = Color32::from_rgb(18, 23, 27);
pub const BG_ELEVATED: Color32 = Color32::from_rgb(24, 31, 37);
pub const BG_INSET: Color32 = Color32::from_rgb(10, 13, 16);
pub const BG_CONTROL: Color32 = Color32::from_rgb(27, 34, 40);
pub const BG_CONTROL_HOVER: Color32 = Color32::from_rgb(35, 45, 52);

// Frosted fine borders.
pub const BORDER_SUBTLE: Color32 = Color32::from_rgba_premultiplied(15, 15, 15, 15);
pub const BORDER_CARD: Color32 = Color32::from_rgba_premultiplied(24, 24, 24, 24);
pub const BORDER_CONTROL: Color32 = Color32::from_rgba_premultiplied(36, 36, 36, 36);
pub const BORDER_STRONG: Color32 = Color32::from_rgba_premultiplied(54, 54, 54, 54);

// Server jade accent & semantic status palette.
pub const ACCENT_EMERALD: Color32 = Color32::from_rgb(16, 185, 129);
pub const BRAND_DEEP: Color32 = Color32::from_rgb(4, 126, 90);
pub const BRAND_HOVER: Color32 = Color32::from_rgb(16, 185, 129);
pub const BRAND_ACTIVE: Color32 = Color32::from_rgb(4, 120, 87);
pub const ACCENT_EMERALD_SOFT: Color32 = Color32::from_rgb(110, 231, 183);
pub const ACCENT_CYAN: Color32 = Color32::from_rgb(56, 189, 248);
pub const ACCENT_AMBER: Color32 = Color32::from_rgb(251, 191, 36);
pub const ACCENT_RED: Color32 = Color32::from_rgb(248, 113, 113);

pub const HERO_GLOW_RGB: (u8, u8, u8) = (14, 52, 42);
pub const HERO_HAIRLINE: Color32 = Color32::from_rgba_unmultiplied_const(52, 211, 153, 96);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(239, 246, 244);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(178, 194, 190);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(139, 161, 157);

const BRAND: Color32 = ACCENT_EMERALD;
const BRAND_SOFT: Color32 = ACCENT_EMERALD_SOFT;
const SELECTED_BG: Color32 = Color32::from_rgb(16, 68, 56);
