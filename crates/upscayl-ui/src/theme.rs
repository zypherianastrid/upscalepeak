use gpui::{Global, Rgba, Window, rgb, rgba};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use upscayl_core::ThemeMode;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::core::BOOL;

/// Applies Windows 11/10 DWM immersive dark titlebar attribute to a GPUI window's HWND.
pub fn apply_window_dark_mode(window: &Window, is_dark: bool) {
    if let Ok(handle) = HasWindowHandle::window_handle(window) {
        if let RawWindowHandle::Win32(win32) = handle.as_raw() {
            let hwnd = HWND(win32.hwnd.get() as *mut std::ffi::c_void);
            let enabled = BOOL::from(is_dark);
            unsafe {
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE,
                    &enabled as *const BOOL as *const _,
                    std::mem::size_of::<BOOL>() as u32,
                );
            }
        }
    }
}

/// Color token palette for the Studio UI theme.
#[derive(Debug, Clone, Copy)]
pub struct ThemeColors {
    pub canvas_bg: Rgba,
    pub sidebar_bg: Rgba,
    pub surface_bg: Rgba,
    pub surface_hover: Rgba,
    pub surface_active: Rgba,
    pub header_bg: Rgba,
    pub modal_bg: Rgba,
    pub input_bg: Rgba,
    pub border: Rgba,
    pub border_strong: Rgba,
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub accent_pressed: Rgba,
    pub accent_highlight: Rgba,
    pub accent_soft: Rgba,
    pub accent_text: Rgba,
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub success: Rgba,
    pub success_bg: Rgba,
    pub warning: Rgba,
    pub warning_bg: Rgba,
    pub danger: Rgba,
    pub danger_bg: Rgba,
    #[allow(dead_code)]
    pub overlay_backdrop: Rgba,
    pub is_dark: bool,
}

/// Global GPUI theme state wrapping [`ThemeMode`] and resolved [`ThemeColors`].
#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub struct StudioTheme {
    pub mode: ThemeMode,
    pub colors: ThemeColors,
}

impl Global for StudioTheme {}

impl StudioTheme {
    /// Builds a [`StudioTheme`] for the requested [`ThemeMode`].
    pub fn from_mode(mode: ThemeMode) -> Self {
        let colors = match mode {
            ThemeMode::Dark => ThemeColors {
                canvas_bg: rgb(0x090D16),
                sidebar_bg: rgb(0x111827),
                surface_bg: rgb(0x1E293B),
                surface_hover: rgb(0x273549),
                surface_active: rgb(0x334155),
                header_bg: rgb(0x0D1321),
                modal_bg: rgb(0x0F172A),
                input_bg: rgb(0x0B1120),
                border: rgb(0x283548),
                border_strong: rgb(0x3B4C66),
                accent: rgb(0x4F46E5),
                accent_hover: rgb(0x4338CA),
                accent_pressed: rgb(0x3730A3),
                accent_highlight: rgb(0x6366F1),
                accent_soft: rgba(0x6366F126),
                accent_text: rgb(0xFFFFFF),
                text_primary: rgb(0xF8FAFC),
                text_secondary: rgb(0x94A3B8),
                text_muted: rgb(0x64748B),
                success: rgb(0x22C55E),
                success_bg: rgba(0x22C55E24),
                warning: rgb(0xF59E0B),
                warning_bg: rgba(0xF59E0B24),
                danger: rgb(0xEF4444),
                danger_bg: rgba(0xEF444424),
                overlay_backdrop: rgba(0x090D16CC),
                is_dark: true,
            },
            ThemeMode::Light => ThemeColors {
                canvas_bg: rgb(0xF8FAFC),
                sidebar_bg: rgb(0xFFFFFF),
                surface_bg: rgb(0xF1F5F9),
                surface_hover: rgb(0xE2E8F0),
                surface_active: rgb(0xCBD5E1),
                header_bg: rgb(0xFFFFFF),
                modal_bg: rgb(0xFFFFFF),
                input_bg: rgb(0xFFFFFF),
                border: rgb(0xE2E8F0),
                border_strong: rgb(0xCBD5E1),
                accent: rgb(0x4F46E5),
                accent_hover: rgb(0x4338CA),
                accent_pressed: rgb(0x3730A3),
                accent_highlight: rgb(0x6366F1),
                accent_soft: rgba(0x4F46E51A),
                accent_text: rgb(0xFFFFFF),
                text_primary: rgb(0x0F172A),
                text_secondary: rgb(0x475569),
                text_muted: rgb(0x64748B),
                success: rgb(0x16A34A),
                success_bg: rgba(0x16A34A1F),
                warning: rgb(0xD97706),
                warning_bg: rgba(0xD977061F),
                danger: rgb(0xDC2626),
                danger_bg: rgba(0xDC26261F),
                overlay_backdrop: rgba(0x0F172A99),
                is_dark: false,
            },
        };
        Self { mode, colors }
    }

    /// Returns the default Midnight Studio Dark theme.
    pub fn dark() -> Self {
        Self::from_mode(ThemeMode::Dark)
    }

    /// Returns the Crisp Light theme.
    #[allow(dead_code)]
    pub fn light() -> Self {
        Self::from_mode(ThemeMode::Light)
    }
}

impl Default for StudioTheme {
    fn default() -> Self {
        Self::dark()
    }
}

#[allow(dead_code)]
fn srgb_to_linear(channel: f32) -> f32 {
    if channel <= 0.03928 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

/// Computes WCAG 2.1 relative luminance for an opaque [`Rgba`] color.
#[allow(dead_code)]
pub fn relative_luminance(c: Rgba) -> f32 {
    0.2126 * srgb_to_linear(c.r) + 0.7152 * srgb_to_linear(c.g) + 0.0722 * srgb_to_linear(c.b)
}

/// Computes the WCAG 2.1 contrast ratio (`1.0..=21.0`) between two opaque colors.
#[allow(dead_code)]
pub fn contrast_ratio(fg: Rgba, bg: Rgba) -> f32 {
    let l1 = relative_luminance(fg);
    let l2 = relative_luminance(bg);
    let (bright, dark) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (bright + 0.05) / (dark + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_studio_theme_dark_and_light_wcag_contrast() {
        for theme in [StudioTheme::dark(), StudioTheme::light()] {
            let c = theme.colors;
            assert!(contrast_ratio(c.text_primary, c.canvas_bg) >= 4.5);
            assert!(contrast_ratio(c.text_primary, c.sidebar_bg) >= 4.5);
            assert!(contrast_ratio(c.text_primary, c.surface_bg) >= 4.5);
            assert!(contrast_ratio(c.text_primary, c.header_bg) >= 4.5);
            assert!(contrast_ratio(c.text_primary, c.modal_bg) >= 4.5);
            assert!(contrast_ratio(c.text_primary, c.input_bg) >= 4.5);
            assert!(contrast_ratio(c.text_secondary, c.sidebar_bg) >= 4.5);
            assert!(contrast_ratio(c.accent_text, c.accent) >= 4.5);
        }
        assert_eq!(StudioTheme::dark().mode, ThemeMode::Dark);
        assert!(StudioTheme::dark().colors.is_dark);
        assert_eq!(StudioTheme::light().mode, ThemeMode::Light);
        assert!(!StudioTheme::light().colors.is_dark);
    }
}
