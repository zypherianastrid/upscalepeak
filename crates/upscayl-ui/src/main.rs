#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod components;
mod state;
mod theme;

use gpui::{
    App, Context, Entity, Render, TitlebarOptions, Window, WindowBounds, WindowOptions, div, img,
    prelude::*, px, size,
};
use gpui_platform::application;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use upscayl_core::ThemeMode;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::core::BOOL;

use assets::EmbeddedAssets;
use components::{
    BadgeTone, ButtonVariant, StudioTextInput, register_text_input_keybindings, studio_badge,
    studio_button, studio_slider, studio_toggle, toast_banner,
};
use state::{SidebarTab, ToastKind, UpscaylState, ViewMode};
use theme::StudioTheme;

/// Applies Windows 11/10 DWM immersive dark titlebar attribute to a GPUI window's HWND.
fn apply_window_dark_mode(window: &Window, is_dark: bool) {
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

struct AppShell {
    state: Entity<UpscaylState>,
    sample_input: Entity<StudioTextInput>,
    smoke_test: bool,
    smoke_quit_scheduled: bool,
}

impl AppShell {
    fn new(
        state: Entity<UpscaylState>,
        smoke_test: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let sample_input = cx.new(|cx| {
            StudioTextInput::new(cx, "", "Auto GPU", false)
        });
        let is_dark = state.read(cx).settings.theme == ThemeMode::Dark;
        apply_window_dark_mode(window, is_dark);

        Self {
            state,
            sample_input,
            smoke_test,
            smoke_quit_scheduled: false,
        }
    }
}

impl Render for AppShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.smoke_test && !self.smoke_quit_scheduled {
            self.smoke_quit_scheduled = true;
            window.on_next_frame(|_, cx| {
                cx.quit();
            });
        }

        let colors = cx.global::<StudioTheme>().colors;
        let state_snapshot = self.state.read(cx);
        let batch_mode = state_snapshot.settings.batch_mode;
        let scale = state_snapshot.settings.scale;
        let double_upscayl = state_snapshot.settings.double_upscayl;
        let is_dark = state_snapshot.settings.theme == ThemeMode::Dark;
        let view_mode = state_snapshot.view_mode;
        let sidebar_tab = state_snapshot.sidebar_tab;
        let toasts = state_snapshot.toasts.clone();
        let app_title = state_snapshot.t("TITLE");
        let app_subtitle = state_snapshot.t("HEADER.DESCRIPTION");
        let model_name = state_snapshot.settings.model.clone();
        let cpu_brand = state_snapshot.system_specs.cpu_brand.clone();

        let state_for_theme = self.state.clone();
        let state_for_scale = self.state.clone();
        let state_for_double = self.state.clone();
        let state_for_batch = self.state.clone();
        let state_for_toast_btn = self.state.clone();
        let state_for_dismiss = self.state.clone();
        let state_for_view = self.state.clone();

        div()
            .size_full()
            .flex()
            .flex_col()
            .font_family("Poppins")
            .bg(colors.canvas_bg)
            .text_color(colors.text_primary)
            .child(
                // Top Studio Header Bar
                div()
                    .h(px(52.0))
                    .w_full()
                    .px_4()
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(colors.header_bg)
                    .border_b_1()
                    .border_color(colors.border)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .child(
                                img("icons/icon-128.png")
                                    .size(px(26.0))
                                    .rounded_md(),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .child(format!("{app_title} {}", upscayl_core::crate_version())),
                            )
                            .child(studio_badge(app_subtitle, BadgeTone::Neutral, &colors)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(studio_button(
                                "header-mode-toggle",
                                if batch_mode { "Batch Folder" } else { "Single Image" },
                                ButtonVariant::Secondary,
                                false,
                                &colors,
                                move |_, cx| {
                                    state_for_batch.update(cx, |s, cx| {
                                        s.set_batch_mode(!s.settings.batch_mode);
                                        cx.notify();
                                    });
                                },
                            ))
                            .child(studio_button(
                                "header-view-toggle",
                                if view_mode == ViewMode::Slider {
                                    "Slider View"
                                } else {
                                    "Lens View"
                                },
                                ButtonVariant::Ghost,
                                false,
                                &colors,
                                move |_, cx| {
                                    state_for_view.update(cx, |s, cx| {
                                        s.view_mode = match s.view_mode {
                                            ViewMode::Slider => ViewMode::Lens,
                                            ViewMode::Lens => ViewMode::Slider,
                                        };
                                        cx.notify();
                                    });
                                },
                            ))
                            .child(studio_button(
                                "header-theme-toggle",
                                if is_dark { "Light Theme" } else { "Dark Theme" },
                                ButtonVariant::Secondary,
                                false,
                                &colors,
                                move |window, cx| {
                                    let next_mode = state_for_theme.update(cx, |s, cx| {
                                        let next = if s.settings.theme == ThemeMode::Dark {
                                            ThemeMode::Light
                                        } else {
                                            ThemeMode::Dark
                                        };
                                        s.set_theme(next);
                                        cx.notify();
                                        next
                                    });
                                    let next_theme = StudioTheme::from_mode(next_mode);
                                    apply_window_dark_mode(window, next_theme.colors.is_dark);
                                    cx.set_global(next_theme);
                                },
                            )),
                    ),
            )
            .child(
                // Two-Zone Studio Workspace (Left Control Sidebar + Right Preview Canvas)
                div()
                    .flex_1()
                    .flex()
                    .min_h_0()
                    .child(
                        div()
                            .w(px(320.0))
                            .h_full()
                            .p_4()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .bg(colors.sidebar_bg)
                            .border_r_1()
                            .border_color(colors.border)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .child(match sidebar_tab {
                                                SidebarTab::Workflow => "Studio Workflow",
                                                SidebarTab::Settings => "Settings",
                                            }),
                                    )
                                    .child(studio_badge(model_name, BadgeTone::Accent, &colors)),
                            )
                            .child(studio_toggle(
                                "double-upscayl-toggle",
                                "Double Upscayl",
                                Some("Run two passes for ultra-high magnification".into()),
                                double_upscayl,
                                batch_mode,
                                &colors,
                                move |checked, _, cx| {
                                    state_for_double.update(cx, |s, cx| {
                                        s.settings.double_upscayl = checked;
                                        cx.notify();
                                    });
                                },
                            ))
                            .child(studio_slider(
                                "scale-slider",
                                "Image Scale",
                                scale as f32,
                                1.0,
                                16.0,
                                1.0,
                                format!("{scale}x"),
                                false,
                                &colors,
                                move |val, _, cx| {
                                    state_for_scale.update(cx, |s, cx| {
                                        s.settings.scale = val.round().clamp(1.0, 16.0) as u8;
                                        cx.notify();
                                    });
                                },
                            ))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(colors.text_secondary)
                                            .child("GPU ID"),
                                    )
                                    .child(self.sample_input.clone()),
                            )
                            .child(studio_button(
                                "test-toast-btn",
                                "Upscayl Ready",
                                ButtonVariant::Primary,
                                false,
                                &colors,
                                move |_, cx| {
                                    state_for_toast_btn.update(cx, |s, cx| {
                                        s.push_toast(
                                            ToastKind::Info,
                                            "Studio Ready",
                                            "Foundation theme, state, and widgets initialized.",
                                        );
                                        cx.notify();
                                    });
                                },
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap_3()
                            .p_6()
                            .child(
                                div()
                                    .p_6()
                                    .rounded_xl()
                                    .bg(colors.surface_bg)
                                    .border_1()
                                    .border_color(colors.border)
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .child("Upscayl Studio Workspace"),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(colors.text_secondary)
                                            .child(format!("Hardware: {cpu_brand}")),
                                    ),
                            ),
                    ),
            )
            .when(!toasts.is_empty(), |root| {
                root.child(
                    div()
                        .absolute()
                        .bottom_4()
                        .right_4()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .children(toasts.into_iter().map(|toast| {
                            let state_ref = state_for_dismiss.clone();
                            toast_banner(&toast, &colors, move |id, _, cx| {
                                state_ref.update(cx, |s, cx| {
                                    s.dismiss_toast(id);
                                    cx.notify();
                                });
                            })
                        })),
                )
            })
    }
}

fn main() {
    let smoke_test = std::env::args().any(|arg| arg == "--smoke-test");

    application()
        .with_assets(EmbeddedAssets)
        .run(move |cx: &mut App| {
            if let Err(err) = EmbeddedAssets::register_fonts(cx) {
                eprintln!("Failed to register embedded Poppins fonts: {err:#}");
                std::process::exit(1);
            }

            cx.set_app_identity("org.upscayl.Upscayl", "Upscayl");
            register_text_input_keybindings(cx);

            let state = cx.new(|_| UpscaylState::new());
            let initial_theme = StudioTheme::from_mode(state.read(cx).settings.theme);
            cx.set_global(initial_theme);

            let state_on_close = state.clone();
            cx.on_window_closed(move |cx, _| {
                if cx.windows().is_empty() {
                    state_on_close.update(cx, |s, _| s.stop_upscale());
                    cx.quit();
                }
            })
            .detach();

            let bounds = WindowBounds::centered(None, size(px(1240.0), px(820.0)), cx);
            if let Err(err) = cx.open_window(
                WindowOptions {
                    window_bounds: Some(bounds),
                    window_min_size: Some(size(px(1024.0), px(680.0))),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Upscayl".into()),
                        appears_transparent: false,
                        traffic_light_position: None,
                    }),
                    ..Default::default()
                },
                move |window, cx| cx.new(|cx| AppShell::new(state.clone(), smoke_test, window, cx)),
            ) {
                eprintln!("Failed to open GPUI window: {err:#}");
                std::process::exit(1);
            }

            cx.activate(true);
        });
}
