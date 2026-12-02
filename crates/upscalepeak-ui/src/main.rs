#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod clipboard;
mod components;
mod notifications;
mod state;
mod theme;
mod views;

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Context, ElementId, Entity, ExternalPaths, FocusHandle,
    Focusable, KeyBinding, Render, TitlebarOptions, Window, WindowBounds, WindowOptions, actions,
    div, ease_out_quint, prelude::*, px, size,
};
use gpui_platform::application;
use upscalepeak_core::ThemeMode;

use assets::EmbeddedAssets;
use clipboard::{
    apply_clipboard_item_to_state, apply_dropped_paths_to_state, guard_input_replacement_while_busy,
};
use components::{register_text_input_keybindings, toast_banner};
use state::{SidebarTab, UpscalePeakState};
use theme::{StudioTheme, apply_window_dark_mode};
use views::header::render_header;
use views::model_picker::ModelPickerModal;
use views::settings_view::SettingsView;
use views::sidebar::render_workflow_sidebar;
use views::workspace::WorkspaceView;

actions!(upscalepeak_workspace, [PasteImage, CloseModal]);

fn register_workspace_keybindings(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-v", PasteImage, Some("UpscalePeakWorkspace")),
        KeyBinding::new("escape", CloseModal, Some("UpscalePeakWorkspace")),
    ]);
}

/// Tracks sidebar/modal visibility transitions to keep `"UpscalePeakWorkspace"` focus active for `Ctrl+V`/`Escape`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WorkspaceFocusTracker {
    pub prev_settings_visible: bool,
    pub prev_model_picker_open: bool,
}

impl WorkspaceFocusTracker {
    /// Evaluates whether focus must move back to the root workspace handle after a UI transition.
    pub fn evaluate_focus_restore(
        &mut self,
        settings_visible: bool,
        model_picker_open: bool,
        workspace_is_focused: bool,
        focused_is_rendered: bool,
    ) -> bool {
        let left_settings = self.prev_settings_visible && !settings_visible;
        let opened_modal = !self.prev_model_picker_open && model_picker_open;
        let stranded_focus = !settings_visible && !focused_is_rendered;

        self.prev_settings_visible = settings_visible;
        self.prev_model_picker_open = model_picker_open;

        !workspace_is_focused && (left_settings || opened_modal || stranded_focus)
    }
}

struct AppShell {
    state: Entity<UpscalePeakState>,
    settings_view: Entity<SettingsView>,
    model_picker: Entity<ModelPickerModal>,
    workspace_view: Entity<WorkspaceView>,
    focus_handle: FocusHandle,
    focus_tracker: WorkspaceFocusTracker,
    smoke_test: bool,
    smoke_quit_scheduled: bool,
}

impl AppShell {
    fn new(
        state: Entity<UpscalePeakState>,
        smoke_test: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let settings_view = cx.new(|cx| SettingsView::new(state.clone(), cx));
        let model_picker = cx.new(|_| ModelPickerModal::new(state.clone()));
        let workspace_view = cx.new(|cx| WorkspaceView::new(state.clone(), focus_handle.clone(), cx));

        let (is_dark, initial_settings_visible, initial_modal_open) = {
            let s = state.read(cx);
            (
                s.settings.theme == ThemeMode::Dark,
                !s.sidebar_collapsed && s.sidebar_tab == SidebarTab::Settings,
                s.model_picker_open,
            )
        };
        apply_window_dark_mode(window, is_dark);
        window.focus(&focus_handle, cx);

        cx.observe_in(&state, window, |this, state, window, cx| {
            let s = state.read(cx);
            let settings_visible = !s.sidebar_collapsed && s.sidebar_tab == SidebarTab::Settings;
            let modal_open = s.model_picker_open;
            let workspace_is_focused = this.focus_handle.is_focused(window);
            let focused_is_rendered = window
                .focused(cx)
                .is_some_and(|handle| handle.is_rendered(window));

            if this.focus_tracker.evaluate_focus_restore(
                settings_visible,
                modal_open,
                workspace_is_focused,
                focused_is_rendered,
            ) {
                window.focus(&this.focus_handle, cx);
            }
        })
        .detach();

        cx.on_focus_lost(window, |this, window, cx| {
            window.focus(&this.focus_handle, cx);
        })
        .detach();

        Self {
            state,
            settings_view,
            model_picker,
            workspace_view,
            focus_handle,
            focus_tracker: WorkspaceFocusTracker {
                prev_settings_visible: initial_settings_visible,
                prev_model_picker_open: initial_modal_open,
            },
            smoke_test,
            smoke_quit_scheduled: false,
        }
    }

    fn paste_from_clipboard(&mut self, _: &PasteImage, _: &mut Window, cx: &mut Context<Self>) {
        if self.state.read(cx).progress.active {
            self.state.update(cx, |s, cx| {
                guard_input_replacement_while_busy(s);
                cx.notify();
            });
            return;
        }
        let item = cx.read_from_clipboard();
        self.state.update(cx, |s, cx| {
            apply_clipboard_item_to_state(s, item);
            s.flush_asset_evictions(cx);
            cx.notify();
        });
    }

    fn close_active_modal(&mut self, _: &CloseModal, _: &mut Window, cx: &mut Context<Self>) {
        if self.model_picker.read(cx).has_zoomed_model() {
            self.model_picker.update(cx, |modal, cx| {
                modal.clear_zoom();
                cx.notify();
            });
            return;
        }
        let is_open = self.state.read(cx).model_picker_open;
        if is_open {
            self.state.update(cx, |s, cx| {
                s.model_picker_open = false;
                cx.notify();
            });
        }
    }

    fn on_external_paths_drop(
        &mut self,
        paths: &ExternalPaths,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.state.read(cx).progress.active {
            self.state.update(cx, |s, cx| {
                guard_input_replacement_while_busy(s);
                cx.notify();
            });
            return;
        }
        self.state.update(cx, |s, cx| {
            apply_dropped_paths_to_state(s, paths.paths());
            s.flush_asset_evictions(cx);
            cx.notify();
        });
    }
}

impl Focusable for AppShell {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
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
        let sidebar_collapsed = state_snapshot.sidebar_collapsed;
        let sidebar_tab = state_snapshot.sidebar_tab;
        let model_picker_open = state_snapshot.model_picker_open;
        let toasts = state_snapshot.toasts.clone();
        let state_for_dismiss = self.state.clone();
        let accent_drop = colors.accent_highlight;
        let accent_soft = colors.accent_soft;

        div()
            .id("upscalepeak-root")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .font_family("Poppins")
            .bg(colors.canvas_bg)
            .text_color(colors.text_primary)
            .key_context("UpscalePeakWorkspace")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::paste_from_clipboard))
            .on_action(cx.listener(Self::close_active_modal))
            .on_drop::<ExternalPaths>(cx.listener(Self::on_external_paths_drop))
            .drag_over::<ExternalPaths>(move |style, _, _, _| {
                style.bg(accent_soft).border_2().border_color(accent_drop)
            })
            .child(render_header(&self.state, &colors, cx))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .min_h_0()
                    .when(!sidebar_collapsed, |body| {
                        body.child(
                            div()
                                .id("studio-sidebar-shell")
                                .w(px(348.0))
                                .h_full()
                                .flex_none()
                                .flex()
                                .flex_col()
                                .bg(colors.sidebar_bg)
                                .border_r_1()
                                .border_color(colors.border)
                                .child(
                                    div()
                                        .id(gpui::SharedString::from(format!(
                                            "sidebar-tab-{sidebar_tab:?}"
                                        )))
                                        .flex_1()
                                        .min_h_0()
                                        .flex()
                                        .flex_col()
                                        .child(match sidebar_tab {
                                            SidebarTab::Workflow => {
                                                render_workflow_sidebar(&self.state, &colors, cx)
                                            }
                                            SidebarTab::Settings => {
                                                self.settings_view.clone().into_any_element()
                                            }
                                        })
                                        .with_animation(
                                            ElementId::Name(
                                                format!("sidebar-tab-anim-{sidebar_tab:?}").into(),
                                            ),
                                            Animation::new(Duration::from_millis(180))
                                                .with_easing(ease_out_quint()),
                                            |el, delta| el.opacity(0.25 + 0.75 * delta),
                                        ),
                                ),
                        )
                    })
                    .child(self.workspace_view.clone()),
            )
            .when(model_picker_open, |root| {
                root.child(self.model_picker.clone())
            })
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

            cx.set_app_identity("com.upscalepeak.UpscalePeak", "UpscalePeak");
            register_text_input_keybindings(cx);
            register_workspace_keybindings(cx);

            let state = cx.new(|_| UpscalePeakState::new());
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
                        title: Some("UpscalePeak".into()),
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

#[cfg(test)]
mod tests {
    use super::*;
    use upscalepeak_core::AppSettings;

    #[test]
    fn test_workspace_focus_restore_on_leaving_settings_and_opening_modal() {
        let mut tracker = WorkspaceFocusTracker {
            prev_settings_visible: false,
            prev_model_picker_open: false,
        };

        // Opening settings keeps focus free to move into inputs.
        assert!(!tracker.evaluate_focus_restore(true, false, true, true));
        // Typing inside a Settings StudioTextInput (workspace root not itself focused, input is rendered).
        assert!(!tracker.evaluate_focus_restore(true, false, false, true));

        // Switching back to Workflow (or collapsing sidebar) while an input held focus MUST restore workspace focus.
        assert!(tracker.evaluate_focus_restore(false, false, false, true));

        // Once workspace focus is restored, staying in Workflow does not churn focus.
        assert!(!tracker.evaluate_focus_restore(false, false, true, true));

        // Opening ModelPickerModal while workspace root isn't focused MUST restore focus so Escape works.
        assert!(tracker.evaluate_focus_restore(false, true, false, true));

        // If focus was stranded on an unmounted handle while Settings is closed, MUST restore workspace focus.
        assert!(tracker.evaluate_focus_restore(false, true, false, false));
    }

    #[test]
    fn test_guard_input_replacement_while_busy_blocks_drop_and_paste() {
        let dir = std::env::temp_dir().join(format!(
            "upscalepeak_busy_guard_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let original = dir.join("original.png");
        let replacement = dir.join("replacement.png");
        let img_buf: image::ImageBuffer<image::Rgba<u8>, Vec<u8>> =
            image::ImageBuffer::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]));
        image::DynamicImage::ImageRgba8(img_buf.clone()).save(&original).unwrap();
        image::DynamicImage::ImageRgba8(img_buf).save(&replacement).unwrap();

        let mut state = UpscalePeakState::with_settings_for_test(AppSettings::default(), None);
        state.load_image_from_path(original.clone()).unwrap();

        assert!(!guard_input_replacement_while_busy(&mut state));

        state.progress.active = true;
        assert!(guard_input_replacement_while_busy(&mut state));
        assert!(!state.toasts.is_empty());
        assert_eq!(state.toasts.last().unwrap().kind, crate::state::ToastKind::Warning);

        // Also ensure apply_dropped_paths_to_state / apply_clipboard_item_to_state do not replace input when busy.
        apply_dropped_paths_to_state(&mut state, std::slice::from_ref(&replacement));
        assert_eq!(state.selected_image, Some(original));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
