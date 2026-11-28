#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod clipboard;
mod components;
mod notifications;
mod state;
mod theme;
mod views;

use gpui::{
    App, Context, Entity, ExternalPaths, FocusHandle, Focusable, KeyBinding, MouseButton,
    ObjectFit, PathPromptOptions, Render, TitlebarOptions, Window, WindowBounds, WindowOptions,
    actions, div, img, prelude::*, px, size,
};
use gpui_platform::application;
use upscayl_core::ThemeMode;

use assets::EmbeddedAssets;
use clipboard::{apply_clipboard_item_to_state, apply_dropped_paths_to_state};
use components::{
    BadgeTone, ButtonVariant, register_text_input_keybindings, studio_badge, studio_button,
    toast_banner,
};
use notifications::open_folder;
use state::{SidebarTab, ToastKind, UpscaylState};
use theme::{StudioTheme, ThemeColors, apply_window_dark_mode};
use views::header::render_header;
use views::model_picker::ModelPickerModal;
use views::settings_view::SettingsView;
use views::sidebar::render_workflow_sidebar;

actions!(upscayl_workspace, [PasteImage, CloseModal]);

fn register_workspace_keybindings(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-v", PasteImage, Some("UpscaylWorkspace")),
        KeyBinding::new("escape", CloseModal, Some("UpscaylWorkspace")),
    ]);
}

/// Tracks sidebar/modal visibility transitions to keep `"UpscaylWorkspace"` focus active for `Ctrl+V`/`Escape`.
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
    state: Entity<UpscaylState>,
    settings_view: Entity<SettingsView>,
    model_picker: Entity<ModelPickerModal>,
    focus_handle: FocusHandle,
    focus_tracker: WorkspaceFocusTracker,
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
        let settings_view = cx.new(|cx| SettingsView::new(state.clone(), cx));
        let model_picker = cx.new(|_| ModelPickerModal::new(state.clone()));
        let focus_handle = cx.focus_handle();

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
        let item = cx.read_from_clipboard();
        self.state.update(cx, |s, cx| {
            apply_clipboard_item_to_state(s, item);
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
        self.state.update(cx, |s, cx| {
            apply_dropped_paths_to_state(s, paths.paths());
            cx.notify();
        });
    }

    /// Placeholder studio workspace pane ready to be swapped with Task 6's `WorkspaceView` & `CompareCanvas`.
    fn render_workspace_placeholder(
        &self,
        colors: &ThemeColors,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let s = self.state.read(cx);
        let batch_mode = s.settings.batch_mode;
        let selected_image = s.selected_image.clone();
        let selected_image_dims = s.selected_image_dims;
        let predicted_dims = s.predicted_output_dims();
        let selected_batch_dir = s.selected_batch_dir.clone();
        let last_output_path = s.last_output_path.clone();
        let progress = s.progress.clone();

        let select_title = if batch_mode {
            s.t("APP.RIGHT_PANE_INFO.SELECT_FOLDER")
        } else {
            s.t("APP.RIGHT_PANE_INFO.SELECT_IMAGE")
        };
        let select_desc = if batch_mode {
            s.t("APP.RIGHT_PANE_INFO.SELECT_FOLDER_DESCRIPTION")
        } else {
            s.t("APP.RIGHT_PANE_INFO.SELECT_IMAGES_DESCRIPTION")
        };
        let paste_hint = s.t("APP.RIGHT_PANE_INFO.PASTE_IMAGE_DESCRIPTION");
        let open_folder_label = s.t("APP.PROGRESS.BATCH.OPEN_UPSCAYLED_FOLDER_TITLE");
        let batch_selected_label = s.t("APP.PROGRESS.BATCH.SELECTED_FOLDER_TITLE");
        let stop_label = s.t("APP.PROGRESS_BAR.STOP_BUTTON_TITLE");
        let processing_title = if batch_mode {
            s.t("APP.PROGRESS_BAR.BATCH_UPSCAYL_IN_PROGRESS_TITLE")
        } else {
            s.t("APP.PROGRESS_BAR.IN_PROGRESS_TITLE")
        };

        let state_browse = self.state.clone();
        let state_stop = self.state.clone();
        let state_open_err = self.state.clone();
        let view_focus = self.focus_handle.clone();

        let mut workspace = div()
            .id("workspace-placeholder-pane")
            .relative()
            .flex_1()
            .h_full()
            .min_w_0()
            .p_6()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                window.focus(&view_focus, cx);
            });

        if batch_mode {
            if let Some(dir) = selected_batch_dir {
                let open_dir = last_output_path.clone().unwrap_or_else(|| dir.clone());
                let open_state = state_open_err.clone();
                workspace = workspace.child(
                    div()
                        .w(px(520.0))
                        .max_w_full()
                        .p_6()
                        .rounded_xl()
                        .bg(colors.surface_bg)
                        .border_1()
                        .border_color(colors.border)
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(studio_badge("Batch Mode", BadgeTone::Accent, colors))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(colors.text_primary)
                                .child(batch_selected_label),
                        )
                        .child(
                            div()
                                .p_2p5()
                                .rounded_md()
                                .bg(colors.input_bg)
                                .border_1()
                                .border_color(colors.border)
                                .text_xs()
                                .text_color(colors.text_secondary)
                                .child(dir.display().to_string()),
                        )
                        .when_some(last_output_path, |card, out| {
                            card.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(studio_badge(
                                        format!("Done: {}", out.display()),
                                        BadgeTone::Success,
                                        colors,
                                    ))
                                    .child(studio_button(
                                        "workspace-open-batch-folder",
                                        open_folder_label,
                                        ButtonVariant::Primary,
                                        false,
                                        colors,
                                        move |_, cx| {
                                            if let Err(err) = open_folder(&open_dir) {
                                                open_state.update(cx, |s, cx| {
                                                    s.push_toast(
                                                        ToastKind::Error,
                                                        "Open Folder",
                                                        format!("{err:#}"),
                                                    );
                                                    cx.notify();
                                                });
                                            }
                                        },
                                    )),
                            )
                        }),
                );
            } else {
                workspace = workspace.child(self.render_dropzone_card(
                    select_title,
                    select_desc,
                    None,
                    true,
                    colors,
                    state_browse,
                ));
            }
        } else if let Some(img_path) = selected_image {
            let preview_summary = match (selected_image_dims, predicted_dims) {
                (Some(in_d), Some(out_d)) => {
                    Some(UpscaylState::format_resolution_preview(in_d, out_d))
                }
                _ => None,
            };
            let output_reveal = last_output_path.clone();
            let open_state = state_open_err;

            workspace = workspace.child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(studio_badge(
                                        img_path
                                            .file_name()
                                            .and_then(|n| n.to_str())
                                            .unwrap_or("Image")
                                            .to_string(),
                                        BadgeTone::Neutral,
                                        colors,
                                    ))
                                    .when_some(preview_summary, |row, text| {
                                        row.child(studio_badge(text, BadgeTone::Accent, colors))
                                    }),
                            )
                            .when_some(output_reveal, |row, out_path| {
                                row.child(studio_button(
                                    "workspace-open-output",
                                    open_folder_label,
                                    ButtonVariant::Secondary,
                                    false,
                                    colors,
                                    move |_, cx| {
                                        if let Err(err) = open_folder(&out_path) {
                                            open_state.update(cx, |s, cx| {
                                                s.push_toast(
                                                    ToastKind::Error,
                                                    "Open Folder",
                                                    format!("{err:#}"),
                                                );
                                                cx.notify();
                                            });
                                        }
                                    },
                                ))
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .rounded_xl()
                            .bg(colors.surface_bg)
                            .border_1()
                            .border_color(colors.border)
                            .p_4()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                img(last_output_path.unwrap_or(img_path))
                                    .size_full()
                                    .object_fit(ObjectFit::Contain)
                                    .rounded_lg(),
                            ),
                    ),
            );
        } else {
            workspace = workspace.child(self.render_dropzone_card(
                select_title,
                select_desc,
                Some(paste_hint),
                false,
                colors,
                state_browse,
            ));
        }

        if progress.active {
            let pass_label = if progress.is_double {
                format!("Pass {}/2", progress.pass.max(1))
            } else if batch_mode {
                format!("{} completed", progress.batch_completed)
            } else {
                progress.phase.clone()
            };
            workspace = workspace.child(
                div()
                    .id("workspace-progress-overlay")
                    .absolute()
                    .inset_0()
                    .bg(colors.overlay_backdrop)
                    .flex()
                    .items_center()
                    .justify_center()
                    .p_6()
                    .child(
                        div()
                            .w(px(400.0))
                            .max_w_full()
                            .p_5()
                            .rounded_xl()
                            .bg(colors.modal_bg)
                            .border_1()
                            .border_color(colors.border_strong)
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(colors.text_primary)
                                            .child(processing_title),
                                    )
                                    .child(studio_badge(
                                        format!("{:.0}%", progress.percent),
                                        BadgeTone::Accent,
                                        colors,
                                    )),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .h(px(8.0))
                                    .rounded_full()
                                    .bg(colors.surface_active)
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h_full()
                                            .w(gpui::relative(
                                                (progress.percent / 100.0).clamp(0.02, 1.0),
                                            ))
                                            .bg(colors.accent_highlight)
                                            .rounded_full(),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(colors.text_secondary)
                                            .child(pass_label),
                                    )
                                    .child(studio_button(
                                        "workspace-stop-btn",
                                        stop_label,
                                        ButtonVariant::Danger,
                                        false,
                                        colors,
                                        move |_, cx| {
                                            state_stop.update(cx, |s, cx| {
                                                s.stop_upscale();
                                                cx.notify();
                                            });
                                        },
                                    )),
                            ),
                    ),
            );
        }

        workspace.into_any_element()
    }

    fn render_dropzone_card(
        &self,
        title: &'static str,
        description: &'static str,
        paste_hint: Option<&'static str>,
        choose_dir: bool,
        colors: &ThemeColors,
        state: Entity<UpscaylState>,
    ) -> gpui::Stateful<gpui::Div> {
        let hover_bg = colors.surface_hover;
        let accent_border = colors.accent_highlight;
        div()
            .id("workspace-dropzone-card")
            .w(px(460.0))
            .max_w_full()
            .p_8()
            .rounded_xl()
            .bg(colors.surface_bg)
            .border_2()
            .border_color(colors.border_strong)
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg).border_color(accent_border))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .on_click(move |_, _, cx| {
                let rx = cx.prompt_for_paths(PathPromptOptions {
                    files: !choose_dir,
                    directories: choose_dir,
                    multiple: false,
                    prompt: Some(title.into()),
                });
                let state_ref = state.clone();
                cx.spawn(async move |cx| {
                    if let Ok(Ok(Some(mut paths))) = rx.await {
                        if let Some(chosen) = paths.pop() {
                            let _ = state_ref.update(cx, |s, cx| {
                                if choose_dir {
                                    s.set_selected_batch_dir(chosen);
                                } else if let Err(err) = s.load_image_from_path(chosen) {
                                    let err_title =
                                        s.t("ERRORS.INVALID_IMAGE_ERROR.TITLE").to_string();
                                    s.push_toast(
                                        ToastKind::Error,
                                        err_title,
                                        format!("{err:#}"),
                                    );
                                }
                                cx.notify();
                            });
                        }
                    }
                })
                .detach();
            })
            .child(
                img("icons/icon-128.png")
                    .size(px(48.0))
                    .rounded_xl(),
            )
            .child(
                div()
                    .text_base()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(colors.text_primary)
                    .child(title),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(colors.text_secondary)
                    .child(description),
            )
            .when_some(paste_hint, |card, hint| {
                card.child(studio_badge(hint, BadgeTone::Accent, colors))
            })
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
            .id("upscayl-root")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .font_family("Poppins")
            .bg(colors.canvas_bg)
            .text_color(colors.text_primary)
            .key_context("UpscaylWorkspace")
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
                                .w(px(320.0))
                                .h_full()
                                .flex_none()
                                .flex()
                                .flex_col()
                                .bg(colors.sidebar_bg)
                                .border_r_1()
                                .border_color(colors.border)
                                .child(match sidebar_tab {
                                    SidebarTab::Workflow => {
                                        render_workflow_sidebar(&self.state, &colors, cx)
                                    }
                                    SidebarTab::Settings => {
                                        self.settings_view.clone().into_any_element()
                                    }
                                }),
                        )
                    })
                    .child(self.render_workspace_placeholder(&colors, cx)),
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

            cx.set_app_identity("org.upscayl.Upscayl", "Upscayl");
            register_text_input_keybindings(cx);
            register_workspace_keybindings(cx);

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
