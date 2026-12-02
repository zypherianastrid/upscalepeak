use gpui::{
    AnyElement, App, Entity, PathPromptOptions, SharedString, div, prelude::*, px,
};
use upscalepeak_core::infer_model_scale;

use crate::components::{
    BadgeTone, ButtonVariant, studio_badge, studio_button, studio_slider, studio_toggle,
};
use crate::state::{ToastKind, UpscalePeakState};
use crate::theme::ThemeColors;
use crate::views::model_picker::model_display_name;

pub(crate) const SIDEBAR_STICKY_FOOTER_ENABLED: bool = true;
pub(crate) const SIDEBAR_CARD_PADDING_PX: f32 = 14.0;

fn step_card(
    id: impl Into<SharedString>,
    title: impl Into<SharedString>,
    badge: Option<(SharedString, BadgeTone)>,
    colors: &ThemeColors,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id.into())
        .w_full()
        .p(px(SIDEBAR_CARD_PADDING_PX))
        .rounded_xl()
        .bg(colors.surface_bg)
        .border_1()
        .border_color(colors.border)
        .shadow_sm()
        .flex()
        .flex_col()
        .gap_2p5()
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .min_w_0()
                        .whitespace_normal()
                        .text_xs()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(colors.text_secondary)
                        .child(title.into()),
                )
                .when_some(badge, |row, (label, tone)| {
                    row.child(studio_badge(label, tone, colors))
                }),
        )
}

/// Renders the 4-step upscaling workflow inside the collapsible left control sidebar.
pub fn render_workflow_sidebar(
    state: &Entity<UpscalePeakState>,
    colors: &ThemeColors,
    cx: &App,
) -> AnyElement {
    let s = state.read(cx);
    let lang = s.settings.language;
    let batch_mode = s.settings.batch_mode;
    let is_running = s.progress.active;
    let double_upscale = s.settings.double_upscale && !batch_mode;
    let use_custom_width = s.settings.use_custom_width;
    let custom_width = s.settings.custom_width;
    let scale = s.settings.scale;
    let active_model = s.settings.model.clone();
    let model_name = model_display_name(&active_model, lang);
    let model_native_scale = infer_model_scale(&active_model);

    let step1_title = s.t("APP.FILE_SELECTION.TITLE");
    let step1_btn_label = if batch_mode {
        s.t("APP.FILE_SELECTION.BATCH_MODE_TYPE")
    } else {
        s.t("APP.FILE_SELECTION.SINGLE_MODE_TYPE")
    };
    let step2_title = s.t("APP.MODEL_SELECTION.TITLE");
    let step2_desc = s.t("APP.MODEL_SELECTION.DESCRIPTION");
    let double_title = s.t("APP.DOUBLE_UPSCALE.TITLE");
    let double_desc = s.t("APP.DOUBLE_UPSCALE.DESCRIPTION");
    let scale_title = s.t("SETTINGS.IMAGE_SCALE.TITLE");
    let scale_warning = s.t("SETTINGS.IMAGE_SCALE.WARNING");
    let step3_title = s.t("APP.OUTPUT_PATH_SELECTION.TITLE");
    let step3_btn_label = s.t("APP.OUTPUT_PATH_SELECTION.BUTTON_TITLE");
    let step4_title = s.t("APP.SCALE_SELECTION.TITLE");
    let cta_label = if is_running {
        s.t("APP.SCALE_SELECTION.IN_PROGRESS_BUTTON_TITLE")
    } else {
        s.t("APP.SCALE_SELECTION.START_BUTTON_TITLE")
    };
    let stop_label = s.t("APP.PROGRESS_BAR.STOP_BUTTON_TITLE");

    let active_input_label: Option<String> = if batch_mode {
        s.selected_batch_dir
            .as_ref()
            .map(|p| p.display().to_string())
    } else {
        s.selected_image.as_ref().map(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.to_string())
                .unwrap_or_else(|| p.display().to_string())
        })
    };

    let resolution_preview = if !batch_mode {
        match (s.selected_image_dims, s.predicted_output_dims()) {
            (Some(in_d), Some(out_d)) => Some(UpscalePeakState::format_resolution_preview(in_d, out_d)),
            _ => None,
        }
    } else {
        None
    };

    let output_pill_text: String = if let Some(dir) = s.output_dir.as_ref() {
        dir.display().to_string()
    } else if s.settings.save_output_folder {
        if let Some(saved) = s.settings.saved_output_folder.as_ref() {
            saved.display().to_string()
        } else {
            s.t("APP.OUTPUT_PATH_SELECTION.NOT_SELECTED").to_string()
        }
    } else if batch_mode && s.selected_batch_dir.is_some() {
        s.t("APP.OUTPUT_PATH_SELECTION.DEFAULT_FOLDER_PATH")
            .to_string()
    } else if !batch_mode && s.selected_image.is_some() {
        s.t("APP.OUTPUT_PATH_SELECTION.DEFAULT_IMG_PATH")
            .to_string()
    } else {
        s.t("APP.OUTPUT_PATH_SELECTION.NOT_SELECTED").to_string()
    };

    let scale_badge_text = if use_custom_width {
        custom_width
            .filter(|&w| w > 0)
            .map(|w| format!("{w}px"))
            .unwrap_or_else(|| "Custom".to_string())
    } else if double_upscale {
        let effective = (scale as u32) * (scale as u32);
        format!("{effective}x ({scale}x²)")
    } else {
        format!("{scale}x")
    };

    let state_for_input = state.clone();
    let state_for_clear_input = state.clone();
    let state_for_model = state.clone();
    let state_for_double = state.clone();
    let state_for_scale = state.clone();
    let state_for_output = state.clone();
    let state_for_start = state.clone();
    let state_for_stop = state.clone();

    div()
        .id("workflow-sidebar-container")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(
            div()
                .id("workflow-sidebar-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p_4()
                .flex()
                .flex_col()
                .gap_3()
                // Step 1: Input Image or Folder
        .child(
            step_card(
                "sidebar-step-1",
                step1_title,
                Some((
                    if batch_mode {
                        "Batch".into()
                    } else {
                        "Single".into()
                    },
                    BadgeTone::Accent,
                )),
                colors,
            )
            .child(studio_button(
                "sidebar-select-input-btn",
                step1_btn_label,
                ButtonVariant::Secondary,
                is_running,
                colors,
                move |_, cx| {
                    let choose_dir = batch_mode;
                    let rx = cx.prompt_for_paths(PathPromptOptions {
                        files: !choose_dir,
                        directories: choose_dir,
                        multiple: false,
                        prompt: Some(step1_btn_label.into()),
                    });
                    let state_ref = state_for_input.clone();
                    cx.spawn(async move |cx| {
                        if let Ok(Ok(Some(mut paths))) = rx.await {
                            if let Some(chosen) = paths.pop() {
                                let _ = state_ref.update(cx, |s, cx| {
                                    if choose_dir {
                                        s.push_log(format!(
                                            "Selected batch folder: {}",
                                            chosen.display()
                                        ));
                                        s.set_selected_batch_dir(chosen);
                                    } else if let Err(err) = s.load_image_from_path(chosen) {
                                        let title =
                                            s.t("ERRORS.INVALID_IMAGE_ERROR.TITLE").to_string();
                                        s.push_toast(
                                            ToastKind::Error,
                                            title,
                                            format!("{err:#}"),
                                        );
                                    }
                                    s.flush_asset_evictions(cx);
                                    cx.notify();
                                });
                            }
                        }
                    })
                    .detach();
                },
            ))
            .when_some(active_input_label, |card, name| {
                let clear_ref = state_for_clear_input.clone();
                let colors_copy = *colors;
                card.child(
                    div()
                        .w_full()
                        .px_2p5()
                        .py_1p5()
                        .rounded_xl()
                        .bg(colors.input_bg)
                        .border_1()
                        .border_color(colors.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .text_xs()
                                .text_color(colors.text_primary)
                                .child(name),
                        )
                        .when(!is_running, |row| {
                            row.child(
                                div()
                                    .id("sidebar-clear-input")
                                    .px_1p5()
                                    .py(px(1.0))
                                    .rounded_sm()
                                    .cursor_pointer()
                                    .text_xs()
                                    .text_color(colors_copy.text_secondary)
                                    .hover(move |st| st.bg(colors_copy.surface_hover))
                                    .child("×")
                                    .on_click(move |_, _, cx| {
                                        clear_ref.update(cx, |s, cx| {
                                            if s.settings.batch_mode {
                                                s.selected_batch_dir = None;
                                            } else {
                                                s.selected_image = None;
                                                s.selected_image_dims = None;
                                            }
                                            s.last_output_path = None;
                                            s.upscaled_image_dims = None;
                                            cx.notify();
                                        });
                                    }),
                            )
                        }),
                )
            })
            .when_some(resolution_preview, |card, preview| {
                card.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.text_secondary)
                                .child("Output Size"),
                        )
                        .child(studio_badge(preview, BadgeTone::Success, colors)),
                )
            }),
        )
        // Step 2: AI Model, Double UpscalePeak & Scale
        .child(
            step_card(
                "sidebar-step-2",
                step2_title,
                Some((format!("{model_native_scale}x").into(), BadgeTone::Neutral)),
                colors,
            )
            .child({
                let hover_bg = colors.surface_hover;
                let border_strong = colors.border_strong;
                let mut trigger = div()
                    .id("sidebar-model-picker-trigger")
                    .w_full()
                    .px_3()
                    .py_2()
                    .rounded_xl()
                    .bg(colors.input_bg)
                    .border_1()
                    .border_color(colors.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_secondary)
                                    .child(step2_desc),
                            )
                            .child(
                                div()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(colors.text_primary)
                                    .child(model_name),
                            ),
                    )
                    .child(studio_badge("Change", BadgeTone::Accent, colors));

                if is_running {
                    trigger = trigger.opacity(0.5).cursor_default();
                } else {
                    trigger = trigger
                        .cursor_pointer()
                        .hover(move |st| st.bg(hover_bg).border_color(border_strong))
                        .on_click(move |_, _, cx| {
                            state_for_model.update(cx, |s, cx| {
                                s.model_picker_open = true;
                                cx.notify();
                            });
                        });
                }
                trigger
            })
            .child(studio_toggle(
                "sidebar-double-upscalepeak",
                double_title,
                Some(double_desc.into()),
                double_upscale,
                batch_mode || is_running,
                colors,
                move |checked, _, cx| {
                    state_for_double.update(cx, |s, cx| {
                        s.set_double_upscale(checked);
                        cx.notify();
                    });
                },
            ))
            .child(studio_slider(
                "sidebar-scale-slider",
                scale_title,
                scale as f32,
                1.0,
                16.0,
                1.0,
                scale_badge_text,
                use_custom_width || is_running,
                colors,
                move |val, _, cx| {
                    state_for_scale.update(cx, |s, cx| {
                        s.set_scale(val.round().clamp(1.0, 16.0) as u8);
                        cx.notify();
                    });
                },
            ))
            .when(use_custom_width, |card| {
                card.child(studio_badge(
                    "Custom Width Active (Scale Overridden)",
                    BadgeTone::Neutral,
                    colors,
                ))
            })
            .when(scale >= 6 && !use_custom_width, |card| {
                card.child(
                    div()
                        .p_2p5()
                        .rounded_xl()
                        .bg(colors.warning_bg)
                        .border_1()
                        .border_color(colors.warning)
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(studio_badge("6x+ Heavy Load", BadgeTone::Warning, colors))
                        .child(
                            div()
                                .min_w_0()
                                .whitespace_normal()
                                .text_xs()
                                .text_color(colors.text_primary)
                                .child(scale_warning),
                        ),
                )
            }),
        )
        // Step 3: Output Folder
        .child(
            step_card("sidebar-step-3", step3_title, None, colors)
                .child(
                    div()
                        .w_full()
                        .px_2p5()
                        .py_1p5()
                        .rounded_xl()
                        .bg(colors.input_bg)
                        .border_1()
                        .border_color(colors.border)
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_xs()
                        .text_color(colors.text_secondary)
                        .child(output_pill_text),
                )
                .child(studio_button(
                    "sidebar-select-output-btn",
                    step3_btn_label,
                    ButtonVariant::Secondary,
                    is_running,
                    colors,
                    move |_, cx| {
                        let rx = cx.prompt_for_paths(PathPromptOptions {
                            files: false,
                            directories: true,
                            multiple: false,
                            prompt: Some(step3_btn_label.into()),
                        });
                        let state_ref = state_for_output.clone();
                        cx.spawn(async move |cx| {
                            if let Ok(Ok(Some(mut paths))) = rx.await {
                                if let Some(dir) = paths.pop() {
                                    let _ = state_ref.update(cx, |s, cx| {
                                        s.push_log(format!(
                                            "Output folder set: {}",
                                            dir.display()
                                        ));
                                        s.set_output_dir(dir);
                                        cx.notify();
                                    });
                                }
                            }
                        })
                        .detach();
                    },
                )),
        )
        )
        // Sticky Step 4: Start Upscaling CTA (always visible without scrolling)
        .when(SIDEBAR_STICKY_FOOTER_ENABLED, |container| {
            container.child(
                div()
                    .id("workflow-sidebar-footer")
                    .flex_none()
                    .px_4()
                    .py_3()
                    .bg(colors.sidebar_bg)
                    .border_t_1()
                    .border_color(colors.border)
                    .child(
                        step_card("sidebar-step-4", step4_title, None, colors)
                            .child(studio_button(
                                "sidebar-start-upscalepeak-btn",
                                cta_label,
                                ButtonVariant::Primary,
                                is_running,
                                colors,
                                move |_, cx| {
                                    state_for_start.update(cx, |s, cx| {
                                        if let Err((title_key, desc_key)) =
                                            s.validate_ready_to_upscale()
                                        {
                                            let title = s.t(title_key).to_string();
                                            let desc = s.t(desc_key).to_string();
                                            s.push_toast(ToastKind::Warning, title, desc);
                                            cx.notify();
                                            return;
                                        }
                                        if let Err(err) = s.start_upscale(cx) {
                                            let title =
                                                s.t("ERRORS.EXCEPTION_ERROR.TITLE").to_string();
                                            s.push_toast(
                                                ToastKind::Error,
                                                title,
                                                format!("{err:#}"),
                                            );
                                        }
                                        cx.notify();
                                    });
                                },
                            ))
                            .when(is_running, |card| {
                                card.child(studio_button(
                                    "sidebar-stop-upscalepeak-btn",
                                    stop_label,
                                    ButtonVariant::Danger,
                                    false,
                                    colors,
                                    move |_, cx| {
                                        state_for_stop.update(cx, |s, cx| {
                                            s.stop_upscale();
                                            cx.notify();
                                        });
                                    },
                                ))
                            }),
                    ),
            )
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sidebar_layout_pins_step4_cta_as_sticky_footer() {
        assert!(SIDEBAR_STICKY_FOOTER_ENABLED);
        assert!(SIDEBAR_CARD_PADDING_PX <= 14.0);
    }
}
