use gpui::{Global, Rgba, Window, rgb, rgba};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use upscalepeak_core::ThemeMode;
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
                canvas_bg: rgb(0x0C0A14),
                sidebar_bg: rgb(0x12101D),
                surface_bg: rgb(0x191627),
                surface_hover: rgb(0x221E36),
                surface_active: rgb(0x2D2747),
                header_bg: rgb(0x0F0D18),
                modal_bg: rgb(0x141122),
                input_bg: rgb(0x0D0B16),
                border: rgb(0x2A2440),
                border_strong: rgb(0x3D355C),
                accent: rgb(0xC084FC),
                accent_hover: rgb(0xD8B4FE),
                accent_pressed: rgb(0xA855F7),
                accent_highlight: rgb(0xE9D5FF),
                accent_soft: rgba(0xC084FC28),
                accent_text: rgb(0x150D26),
                text_primary: rgb(0xF5F3FF),
                text_secondary: rgb(0xB4AECB),
                text_muted: rgb(0x7B7494),
                success: rgb(0x22C55E),
                success_bg: rgba(0x22C55E1F),
                warning: rgb(0xF59E0B),
                warning_bg: rgba(0xF59E0B1F),
                danger: rgb(0xEF4444),
                danger_bg: rgba(0xEF44441F),
                overlay_backdrop: rgba(0x0C0A14CC),
                is_dark: true,
            },
            ThemeMode::Light => ThemeColors {
                canvas_bg: rgb(0xFAF8FF),
                sidebar_bg: rgb(0xFFFFFF),
                surface_bg: rgb(0xF3EFFB),
                surface_hover: rgb(0xEAE3F8),
                surface_active: rgb(0xDDD3F3),
                header_bg: rgb(0xFFFFFF),
                modal_bg: rgb(0xFFFFFF),
                input_bg: rgb(0xFFFFFF),
                border: rgb(0xE6DFF4),
                border_strong: rgb(0xCFC3E8),
                accent: rgb(0xC4B5FD),
                accent_hover: rgb(0xB49DFC),
                accent_pressed: rgb(0xA78BFA),
                accent_highlight: rgb(0x8B5CF6),
                accent_soft: rgba(0xC084FC26),
                accent_text: rgb(0x1A1033),
                text_primary: rgb(0x171126),
                text_secondary: rgb(0x4F4666),
                text_muted: rgb(0x756B8C),
                success: rgb(0x16A34A),
                success_bg: rgba(0x16A34A1A),
                warning: rgb(0xD97706),
                warning_bg: rgba(0xD977061A),
                danger: rgb(0xDC2626),
                danger_bg: rgba(0xDC26261A),
                overlay_backdrop: rgba(0x17112699),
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
