use egui::Color32;
#[path = "../../appearance.rs"]
mod appearance;
pub use appearance::*;

// Refined deep charcoal surfaces with warm amber studio identity.
pub const BG_MAIN: Color32 = Color32::from_rgb(12, 13, 18);
pub const BG_CARD: Color32 = Color32::from_rgb(20, 22, 30);
pub const BG_ELEVATED: Color32 = Color32::from_rgb(26, 29, 39);
pub const BG_INSET: Color32 = Color32::from_rgb(11, 12, 17);
pub const BG_CONTROL: Color32 = Color32::from_rgb(31, 34, 46);
pub const BG_CONTROL_HOVER: Color32 = Color32::from_rgb(41, 45, 61);

// Frosted fine borders.
pub const BORDER_SUBTLE: Color32 = Color32::from_rgba_premultiplied(15, 15, 15, 15);
pub const BORDER_CARD: Color32 = Color32::from_rgba_premultiplied(24, 24, 24, 24);
pub const BORDER_CONTROL: Color32 = Color32::from_rgba_premultiplied(36, 36, 36, 36);
pub const BORDER_STRONG: Color32 = Color32::from_rgba_premultiplied(54, 54, 54, 54);

// Publisher warm amber accent & semantic status palette.
pub const ACCENT_AMBER: Color32 = Color32::from_rgb(245, 158, 11);
pub const BRAND_DEEP: Color32 = Color32::from_rgb(217, 119, 6);
pub const BRAND_HOVER: Color32 = Color32::from_rgb(245, 158, 11);
pub const BRAND_ACTIVE: Color32 = Color32::from_rgb(180, 83, 9);
pub const ACCENT_CYAN: Color32 = Color32::from_rgb(56, 189, 248);
pub const ACCENT_GREEN: Color32 = Color32::from_rgb(52, 211, 153);
pub const ACCENT_PURPLE: Color32 = Color32::from_rgb(167, 139, 250);
pub const ACCENT_RED: Color32 = Color32::from_rgb(248, 113, 113);

pub const HERO_GLOW_RGB: (u8, u8, u8) = (78, 48, 16);
pub const HERO_HAIRLINE: Color32 = Color32::from_rgba_unmultiplied_const(245, 158, 11, 110);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(243, 244, 248);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(184, 189, 206);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(148, 154, 176);

const BRAND: Color32 = Color32::from_rgb(251, 191, 36);
const BRAND_SOFT: Color32 = Color32::from_rgb(254, 243, 199);
const SELECTED_BG: Color32 = Color32::from_rgb(74, 48, 18);
