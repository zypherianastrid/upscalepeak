use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Context, Entity, FocusHandle, MouseButton, ObjectFit,
    PathPromptOptions, Render, Window, div, ease_out_quint, img, prelude::*, pulsating_between,
    px,
};

use crate::components::{BadgeTone, ButtonVariant, studio_badge, studio_button};
use crate::notifications::open_folder;
use crate::state::{ToastKind, UpscalePeakState, ViewMode};
use crate::theme::{StudioTheme, ThemeColors};
use crate::views::compare_canvas::CompareCanvas;

/// Returns `Some(dir)` only if `path` exists as a directory (validates batch completion cards).
pub fn valid_batch_output_path(path: Option<&Path>) -> Option<PathBuf> {
    path.filter(|p| p.is_dir()).map(Path::to_path_buf)
}

/// Returns `Some(file)` only if `path` exists as a regular file (validates single comparison view).
pub fn valid_single_output_path(path: Option<&Path>) -> Option<PathBuf> {
    path.filter(|p| p.is_file()).map(Path::to_path_buf)
}

/// Studio right-hand workspace pane managing dropzone, preview, GPU comparison, batch view, and progress overlay.
pub struct WorkspaceView {
    state: Entity<UpscalePeakState>,
    compare_canvas: Entity<CompareCanvas>,
    workspace_focus_handle: FocusHandle,
}

impl WorkspaceView {
    /// Creates a [`WorkspaceView`] linked to shared [`UpscalePeakState`] and root workspace focus handle.
    pub fn new(
        state: Entity<UpscalePeakState>,
        workspace_focus_handle: FocusHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let compare_canvas = cx.new(|_| CompareCanvas::new(state.clone()));
        cx.observe(&compare_canvas, |_, _, cx| {
            cx.notify();
        })
        .detach();

        Self {
            state,
            compare_canvas,
            workspace_focus_handle,
        }
    }

    fn trigger_path_prompt(
        choose_dir: bool,
        prompt_title: &'static str,
        state: Entity<UpscalePeakState>,
        cx: &mut App,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: !choose_dir,
            directories: choose_dir,
            multiple: false,
            prompt: Some(prompt_title.into()),
        });
        cx.spawn(async move |cx| {
            if let Ok(Ok(Some(mut paths))) = rx.await {
                if let Some(chosen) = paths.pop() {
                    let _ = state.update(cx, |s, cx| {
                        if choose_dir {
                            s.push_log(format!("Selected batch folder: {}", chosen.display()));
                            s.set_selected_batch_dir(chosen);
                        } else if let Err(err) = s.load_image_from_path(chosen) {
                            let err_title = s.t("ERRORS.INVALID_IMAGE_ERROR.TITLE").to_string();
                            s.push_toast(ToastKind::Error, err_title, format!("{err:#}"));
                        }
                        s.flush_asset_evictions(cx);
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    fn render_dropzone_card(
        &self,
        title: &'static str,
        description: &'static str,
        paste_hint: Option<&'static str>,
        choose_dir: bool,
        colors: &ThemeColors,
    ) -> gpui::Stateful<gpui::Div> {
        let hover_bg = colors.surface_hover;
        let accent_border = colors.accent_highlight;
        let state_ref = self.state.clone();

        div()
            .id("workspace-dropzone-card")
            .w(px(520.0))
            .max_w_full()
            .p_10()
            .rounded_2xl()
            .bg(colors.surface_bg)
            .border_2()
            .border_color(colors.border_strong)
            .shadow_sm()
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg).border_color(accent_border))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4()
            .on_click(move |_, _, cx| {
                Self::trigger_path_prompt(choose_dir, title, state_ref.clone(), cx);
            })
            .child(
                img("icons/icon-128.png")
                    .size(px(56.0))
                    .rounded_2xl(),
            )
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .whitespace_normal()
                    .text_center()
                    .text_base()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(colors.text_primary)
                    .child(title),
            )
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .whitespace_normal()
                    .text_center()
                    .text_xs()
                    .text_color(colors.text_secondary)
                    .child(description),
            )
            .when_some(paste_hint, |card, hint| {
                card.child(studio_badge(hint, BadgeTone::Accent, colors))
            })
    }
}

impl Render for WorkspaceView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.global::<StudioTheme>().colors;
        let s = self.state.read(cx);
        let batch_mode = s.settings.batch_mode;
        let selected_image = s.selected_image.clone();
        let selected_image_dims = s.selected_image_dims;
        let upscaled_image_dims = s.upscaled_image_dims;
        let predicted_dims = s.predicted_output_dims();
        let selected_batch_dir = s.selected_batch_dir.clone();
        let last_output_path = s.last_output_path.clone();
        let progress = s.progress.clone();
        let view_mode = s.view_mode;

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
        let open_folder_label = s.t("APP.PROGRESS.BATCH.OPEN_UPSCALED_FOLDER_TITLE");
        let copy_image_label = s.t("APP.PROGRESS.COPY_IMAGE_BUTTON_TITLE");
        let copy_success_title = s.t("APP.PROGRESS.COPY_IMAGE_SUCCESS_TITLE");
        let copy_success_desc = s.t("APP.PROGRESS.COPY_IMAGE_SUCCESS_DESCRIPTION");
        let batch_selected_label = s.t("APP.PROGRESS.BATCH.SELECTED_FOLDER_TITLE");
        let batch_done_label = s.t("APP.PROGRESS.BATCH.DONE_TITLE");
        let reset_image_label = s.t("APP.MORE_OPTIONS_DRAWER.RESET_BUTTON_TITLE");
        let stop_label = s.t("APP.PROGRESS_BAR.STOP_BUTTON_TITLE");
        let processing_title = if batch_mode {
            s.t("APP.PROGRESS_BAR.BATCH_UPSCALE_IN_PROGRESS_TITLE")
        } else {
            s.t("APP.PROGRESS_BAR.IN_PROGRESS_TITLE")
        };
        let status_label = match progress.phase.as_str() {
            "pass1" => "Pass 1/2".to_string(),
            "pass2" => "Pass 2/2".to_string(),
            "scaling" => s.t("APP.PROGRESS.SCALING_CONVERTING_TITLE").to_string(),
            _ if progress.is_double => format!("Pass {}/2", progress.pass.max(1)),
            _ if batch_mode => format!("{} completed", progress.batch_completed),
            _ => s.t("APP.PROGRESS.PROCESSING_TITLE").to_string(),
        };

        let (zoom_pct, view_modified) = {
            let canvas_ref = self.compare_canvas.read(cx);
            (canvas_ref.zoom_percent(), canvas_ref.is_view_modified())
        };

        let view_focus = self.workspace_focus_handle.clone();
        let state_stop = self.state.clone();
        let state_open_err = self.state.clone();
        let state_reset_single = self.state.clone();
        let state_reset_batch = self.state.clone();
        let canvas_for_reset_img = self.compare_canvas.clone();
        let canvas_for_reset_view = self.compare_canvas.clone();

        let mut workspace = div()
            .id("workspace-studio-pane")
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
                let valid_batch_output = valid_batch_output_path(last_output_path.as_deref());
                let open_dir = valid_batch_output.clone().unwrap_or_else(|| dir.clone());
                let open_state = state_open_err.clone();
                workspace = workspace.child(
                    div()
                        .w(px(580.0))
                        .max_w_full()
                        .p_6()
                        .rounded_2xl()
                        .bg(colors.surface_bg)
                        .border_1()
                        .border_color(colors.border)
                        .shadow_sm()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(studio_badge("Batch Mode", BadgeTone::Accent, &colors))
                                .when(!progress.active, |row| {
                                    row.child(studio_button(
                                        "workspace-batch-reset",
                                        "Clear Folder",
                                        ButtonVariant::Ghost,
                                        false,
                                        &colors,
                                        move |_, cx| {
                                            state_reset_batch.update(cx, |s, cx| {
                                                s.selected_batch_dir = None;
                                                s.last_output_path = None;
                                                cx.notify();
                                            });
                                        },
                                    ))
                                }),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(colors.text_primary)
                                .child(batch_selected_label),
                        )
                        .child(
                            div()
                                .p_3()
                                .rounded_xl()
                                .bg(colors.input_bg)
                                .border_1()
                                .border_color(colors.border)
                                .min_w_0()
                                .whitespace_normal()
                                .text_xs()
                                .text_color(colors.text_secondary)
                                .child(dir.display().to_string()),
                        )
                        .when_some(valid_batch_output, |card, out| {
                            card.child(
                                div()
                                    .p_3p5()
                                    .rounded_xl()
                                    .bg(colors.success_bg)
                                    .border_1()
                                    .border_color(colors.success)
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .justify_between()
                                    .gap_3()
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .flex_1()
                                            .min_w_0()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(gpui::FontWeight::BOLD)
                                                    .text_color(colors.success)
                                                    .child(batch_done_label),
                                            )
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .whitespace_normal()
                                                    .text_xs()
                                                    .text_color(colors.text_secondary)
                                                    .child(out.display().to_string()),
                                            ),
                                    )
                                    .child(studio_button(
                                        "workspace-open-batch-folder",
                                        open_folder_label,
                                        ButtonVariant::Primary,
                                        false,
                                        &colors,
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
                workspace = workspace.child(
                    self.render_dropzone_card(
                        select_title,
                        select_desc,
                        None,
                        true,
                        &colors,
                    )
                    .with_animation(
                        "dropzone-batch-enter",
                        Animation::new(Duration::from_millis(220)).with_easing(ease_out_quint()),
                        |el, delta| el.opacity(delta).mt(px((1.0 - delta) * 10.0)),
                    ),
                );
            }
        } else if let Some(img_path) = selected_image {
            let valid_single_output = valid_single_output_path(last_output_path.as_deref());
            let is_compared = valid_single_output.is_some();
            let target_dims = if is_compared {
                upscaled_image_dims.or(predicted_dims)
            } else {
                predicted_dims
            };
            let preview_summary = match (selected_image_dims, target_dims) {
                (Some(in_d), Some(out_d)) => {
                    Some(UpscalePeakState::format_resolution_preview(in_d, out_d))
                }
                _ => None,
            };

            workspace = workspace.child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2p5()
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_2()
                                    .child(studio_badge(
                                        img_path
                                            .file_name()
                                            .and_then(|n| n.to_str())
                                            .unwrap_or("Image")
                                            .to_string(),
                                        BadgeTone::Neutral,
                                        &colors,
                                    ))
                                    .when_some(preview_summary, |row, text| {
                                        row.child(studio_badge(text, BadgeTone::Accent, &colors))
                                    })
                                    .when(is_compared && view_mode == ViewMode::Slider, |row| {
                                        row.child(studio_badge(
                                            format!("{zoom_pct}%"),
                                            if zoom_pct > 100 {
                                                BadgeTone::Success
                                            } else {
                                                BadgeTone::Neutral
                                            },
                                            &colors,
                                        ))
                                    })
                                    .when(is_compared && view_mode == ViewMode::Lens, |row| {
                                        row.child(studio_badge(
                                            "4x Lens",
                                            BadgeTone::Accent,
                                            &colors,
                                        ))
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_2()
                                    .when(is_compared && view_modified, |row| {
                                        row.child(studio_button(
                                            "workspace-reset-view",
                                            "Reset View",
                                            ButtonVariant::Ghost,
                                            false,
                                            &colors,
                                            move |_, cx| {
                                                canvas_for_reset_view.update(cx, |canvas, cx| {
                                                    canvas.reset_view();
                                                    cx.notify();
                                                });
                                            },
                                        ))
                                    })
                                    .when(!progress.active, |row| {
                                        row.child(studio_button(
                                            "workspace-reset-image",
                                            reset_image_label,
                                            ButtonVariant::Ghost,
                                            false,
                                            &colors,
                                            move |_, cx| {
                                                canvas_for_reset_img.update(cx, |canvas, cx| {
                                                    canvas.reset_view();
                                                    cx.notify();
                                                });
                                                state_reset_single.update(cx, |s, cx| {
                                                    s.selected_image = None;
                                                    s.selected_image_dims = None;
                                                    s.last_output_path = None;
                                                    s.upscaled_image_dims = None;
                                                    cx.notify();
                                                });
                                            },
                                        ))
                                    })
                                    .when_some(valid_single_output.clone(), |row, out_path| {
                                        let open_state = state_open_err.clone();
                                        let copy_state = state_open_err.clone();
                                        let copy_path = out_path.clone();
                                        row.child(studio_button(
                                            "workspace-copy-image",
                                            copy_image_label,
                                            ButtonVariant::Primary,
                                            false,
                                            &colors,
                                            move |_, cx| {
                                                match crate::clipboard::copy_image_file_to_clipboard(
                                                    &copy_path,
                                                ) {
                                                    Ok(()) => {
                                                        copy_state.update(cx, |s, cx| {
                                                            s.push_log(format!(
                                                                "Copied upscaled image to clipboard: {}",
                                                                copy_path.display()
                                                            ));
                                                            s.push_toast(
                                                                ToastKind::Success,
                                                                copy_success_title,
                                                                copy_success_desc,
                                                            );
                                                            cx.notify();
                                                        });
                                                    }
                                                    Err(err) => {
                                                        copy_state.update(cx, |s, cx| {
                                                            s.push_toast(
                                                                ToastKind::Error,
                                                                copy_image_label,
                                                                format!("{err:#}"),
                                                            );
                                                            cx.notify();
                                                        });
                                                    }
                                                }
                                            },
                                        ))
                                        .child(studio_button(
                                            "workspace-open-output",
                                            open_folder_label,
                                            ButtonVariant::Secondary,
                                            false,
                                            &colors,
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
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .rounded_2xl()
                            .bg(colors.surface_bg)
                            .border_1()
                            .border_color(colors.border)
                            .p_4()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(if is_compared {
                                self.compare_canvas.clone().into_any_element()
                            } else {
                                img(img_path)
                                    .size_full()
                                    .object_fit(ObjectFit::Contain)
                                    .rounded_xl()
                                    .into_any_element()
                            }),
                    ),
            );
        } else {
            workspace = workspace.child(
                self.render_dropzone_card(
                    select_title,
                    select_desc,
                    Some(paste_hint),
                    false,
                    &colors,
                )
                .with_animation(
                    "dropzone-single-enter",
                    Animation::new(Duration::from_millis(220)).with_easing(ease_out_quint()),
                    |el, delta| el.opacity(delta).mt(px((1.0 - delta) * 10.0)),
                ),
            );
        }

        if progress.active {
            workspace = workspace.child(
                div()
                    .id("workspace-progress-overlay")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_scroll(|_, _, cx| cx.stop_propagation())
                    .bg(colors.overlay_backdrop)
                    .flex()
                    .items_center()
                    .justify_center()
                    .p_6()
                    .child(
                        div()
                            .id("workspace-progress-card")
                            .w(px(440.0))
                            .max_w_full()
                            .p_6()
                            .rounded_2xl()
                            .bg(colors.modal_bg)
                            .border_1()
                            .border_color(colors.border_strong)
                            .shadow_lg()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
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
                                        &colors,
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
                                            .rounded_full()
                                            .with_animation(
                                                "workspace-progress-pulse",
                                                Animation::new(Duration::from_millis(1200))
                                                    .repeat()
                                                    .with_easing(pulsating_between(0.75, 1.0)),
                                                |el, delta| el.opacity(delta),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .whitespace_normal()
                                            .text_xs()
                                            .text_color(colors.text_secondary)
                                            .child(status_label),
                                    )
                                    .child(studio_button(
                                        "workspace-stop-btn",
                                        stop_label,
                                        ButtonVariant::Danger,
                                        false,
                                        &colors,
                                        move |_, cx| {
                                            state_stop.update(cx, |s, cx| {
                                                s.stop_upscale();
                                                cx.notify();
                                            });
                                        },
                                    )),
                            )
                            .with_animation(
                                "workspace-progress-enter",
                                Animation::new(Duration::from_millis(200))
                                    .with_easing(ease_out_quint()),
                                |el, delta| el.opacity(delta).mt(px((1.0 - delta) * 10.0)),
                            ),
                    ),
            );
        }

        workspace.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_valid_output_paths_enforce_mode_file_vs_dir() {
        let dir = std::env::temp_dir().join(format!(
            "upscalepeak_workspace_paths_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("upscaled.png");
        std::fs::write(&file, b"png").unwrap();

        assert_eq!(valid_batch_output_path(Some(&dir)), Some(dir.clone()));
        assert_eq!(valid_batch_output_path(Some(&file)), None);
        assert_eq!(
            valid_batch_output_path(Some(&PathBuf::from("nonexistent_dir_xyz"))),
            None
        );

        assert_eq!(valid_single_output_path(Some(&file)), Some(file.clone()));
        assert_eq!(valid_single_output_path(Some(&dir)), None);
        assert_eq!(
            valid_single_output_path(Some(&PathBuf::from("nonexistent_file.png"))),
            None
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
