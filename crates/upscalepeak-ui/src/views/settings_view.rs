use std::time::Duration;

use gpui::{
    AnyElement, ClipboardItem, Context, Entity, PathPromptOptions, Render, SharedString, Window,
    div, prelude::*, px,
};
use upscalepeak_core::{Language, SaveFormat, ThemeMode};

use crate::components::{
    BadgeTone, ButtonVariant, SegmentedOption, StudioTextInput, studio_badge, studio_button,
    studio_segmented, studio_slider, studio_toggle,
};
use crate::state::{ToastKind, UpscalePeakState};
use crate::theme::{StudioTheme, ThemeColors, apply_window_dark_mode};

fn section_card(
    id: impl Into<SharedString>,
    title: impl Into<SharedString>,
    colors: &ThemeColors,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id.into())
        .w_full()
        .p_4()
        .rounded_xl()
        .bg(colors.surface_bg)
        .border_1()
        .border_color(colors.border)
        .shadow_sm()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .min_w_0()
                .whitespace_normal()
                .text_xs()
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(colors.text_secondary)
                .child(title.into()),
        )
}

fn stat_row(label: &str, value: String, colors: &ThemeColors) -> AnyElement {
    div()
        .w_full()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .text_xs()
                .text_color(colors.text_secondary)
                .child(label.to_string()),
        )
        .child(
            div()
                .min_w_0()
                .whitespace_normal()
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(colors.text_primary)
                .child(value),
        )
        .into_any_element()
}

fn format_duration_ms(ms: Option<u64>) -> String {
    match ms {
        None => "—".to_string(),
        Some(v) if v < 1000 => format!("{v} ms"),
        Some(v) => format!("{:.2} s", v as f64 / 1000.0),
    }
}

/// Persistent Studio settings, diagnostics, logs, stats, and system info panel.
pub struct SettingsView {
    state: Entity<UpscalePeakState>,
    custom_width_input: Entity<StudioTextInput>,
    gpu_id_input: Entity<StudioTextInput>,
    tile_size_input: Entity<StudioTextInput>,
    copied_logs: bool,
}

impl SettingsView {
    /// Creates [`SettingsView`] and binds [`StudioTextInput`] entities to persisted settings.
    pub fn new(state: Entity<UpscalePeakState>, cx: &mut Context<Self>) -> Self {
        let initial = state.read(cx).settings.clone();
        let initial_width = initial
            .custom_width
            .filter(|&w| w > 0)
            .map(|w| w.to_string())
            .unwrap_or_default();
        let initial_gpu = initial.gpu_id.clone();
        let initial_tile = if initial.tile_size == 0 {
            String::new()
        } else {
            initial.tile_size.to_string()
        };

        let state_width = state.clone();
        let custom_width_input = cx.new(|cx| {
            StudioTextInput::new(cx, initial_width, "e.g. 1920", true).with_on_change(
                move |text, _, cx| {
                    state_width.update(cx, |s, cx| {
                        s.set_custom_width_text(text);
                        cx.notify();
                    });
                },
            )
        });

        let state_gpu = state.clone();
        let gpu_id_input = cx.new(|cx| {
            StudioTextInput::new(cx, initial_gpu, "Auto (or 0 / 0,1)", false).with_on_change(
                move |text, _, cx| {
                    state_gpu.update(cx, |s, cx| {
                        s.set_gpu_id(text);
                        cx.notify();
                    });
                },
            )
        });

        let state_tile = state.clone();
        let tile_size_input = cx.new(|cx| {
            StudioTextInput::new(cx, initial_tile, "0 (Auto)", true).with_on_change(
                move |text, _, cx| {
                    state_tile.update(cx, |s, cx| {
                        s.set_tile_size_text(text);
                        cx.notify();
                    });
                },
            )
        });

        Self {
            state,
            custom_width_input,
            gpu_id_input,
            tile_size_input,
            copied_logs: false,
        }
    }

    fn sync_inputs_from_state(&self, window: &Window, cx: &mut gpui::App) {
        let settings = self.state.read(cx).settings.clone();
        let width_str = settings
            .custom_width
            .filter(|&w| w > 0)
            .map(|w| w.to_string())
            .unwrap_or_default();
        let gpu_str = settings.gpu_id;
        let tile_str = if settings.tile_size == 0 {
            String::new()
        } else {
            settings.tile_size.to_string()
        };

        self.custom_width_input
            .update(cx, |input, cx| input.set_text(width_str, window, cx));
        self.gpu_id_input
            .update(cx, |input, cx| input.set_text(gpu_str, window, cx));
        self.tile_size_input
            .update(cx, |input, cx| input.set_text(tile_str, window, cx));
    }
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.global::<StudioTheme>().colors;
        let s = self.state.read(cx);
        let settings = s.settings.clone();
        let is_running = s.progress.active;
        let show_jpg_recommendation = s.show_jpg_recommendation;
        let custom_models_count = s.custom_models.len();
        let specs = s.system_specs.clone();
        let avg_duration = s.average_upscale_duration_ms();
        let logs_snapshot = s.logs.clone();
        let logs_joined = s.formatted_logs();

        let format_title = s.t("SETTINGS.IMAGE_FORMAT.TITLE");
        let png_label = s.t("SETTINGS.IMAGE_FORMAT.PNG");
        let jpg_label = s.t("SETTINGS.IMAGE_FORMAT.JPG");
        let webp_label = s.t("SETTINGS.IMAGE_FORMAT.WEBP");
        let compression_title = s.t("SETTINGS.IMAGE_COMPRESSION.TITLE");
        let compression_desc = s.t("SETTINGS.IMAGE_COMPRESSION.DESCRIPTION");
        let copy_meta_title = s.t("SETTINGS.COPY_METADATA.TITLE");
        let copy_meta_desc = s.t("SETTINGS.COPY_METADATA.DESCRIPTION");
        let suggest_jpg_title = s.t("SETTINGS.COPY_METADATA.SUGGEST_JPG_TITLE");
        let suggest_jpg_desc = s.t("SETTINGS.COPY_METADATA.SUGGEST_JPG_DESCRIPTION");
        let change_to_jpg_label = s.t("SETTINGS.COPY_METADATA.CHANGE_TO_JPG");
        let keep_format_label = s.t("SETTINGS.COPY_METADATA.KEEP_CURRENT_FORMAT");
        let overwrite_title = s.t("SETTINGS.OVERWRITE_TOGGLE.TITLE");
        let overwrite_desc = s.t("SETTINGS.OVERWRITE_TOGGLE.DESCRIPTION");
        let save_out_title = s.t("SETTINGS.SAVE_OUTPUT_FOLDER.TITLE");
        let save_out_desc = s.t("SETTINGS.SAVE_OUTPUT_FOLDER.DESCRIPTION");

        let custom_width_title = s.t("SETTINGS.CUSTOM_INPUT_RESOLUTION.TITLE");
        let custom_width_desc = s.t("SETTINGS.CUSTOM_INPUT_RESOLUTION.DESCRIPTION");
        let gpu_title = s.t("SETTINGS.GPU_ID_INPUT.TITLE");
        let gpu_desc = s.t("SETTINGS.GPU_ID_INPUT.DESCRIPTION");
        let gpu_extra = s.t("SETTINGS.GPU_ID_INPUT.ADDITIONAL_DESCRIPTION");
        let tile_title = s.t("SETTINGS.CUSTOM_TILE_SIZE.TITLE");
        let tile_desc = s.t("SETTINGS.CUSTOM_TILE_SIZE.DESCRIPTION");
        let tta_title = s.t("SETTINGS.TTA_MODE.TITLE");
        let tta_desc = s.t("SETTINGS.TTA_MODE.DESCRIPTION");

        let custom_models_title = s.t("SETTINGS.CUSTOM_MODELS.TITLE");
        let custom_models_desc = s.t("SETTINGS.CUSTOM_MODELS.DESCRIPTION");
        let custom_models_btn = s.t("SETTINGS.CUSTOM_MODELS.BUTTON_FOLDER");

        let theme_title = s.t("SETTINGS.THEME.TITLE");
        let lang_title = s.t("SETTINGS.LANGUAGE.TITLE");
        let notif_title = s.t("SETTINGS.TURN_OFF_NOTIFICATIONS.TITLE");
        let notif_desc = s.t("SETTINGS.TURN_OFF_NOTIFICATIONS.DESCRIPTION");
        let reset_label = s.t("SETTINGS.RESET_SETTINGS.BUTTON_TITLE");

        let copy_logs_label = if self.copied_logs {
            s.t("SETTINGS.LOG_AREA.ON_COPY")
        } else {
            s.t("SETTINGS.LOG_AREA.BUTTON_TITLE")
        };
        let no_logs_label = s.t("SETTINGS.LOG_AREA.NO_LOGS");

        let total_upscales_label = s.t("APP.MORE_OPTIONS_DRAWER.TOTAL_UPSCALES");
        let total_batch_label = s.t("APP.MORE_OPTIONS_DRAWER.TOTAL_BATCH_UPSCALES");
        let total_img_label = s.t("APP.MORE_OPTIONS_DRAWER.TOTAL_IMAGE_UPSCALES");
        let total_double_label = s.t("APP.MORE_OPTIONS_DRAWER.TOTAL_DOUBLE_UPSCALES");
        let avg_time_label = s.t("APP.MORE_OPTIONS_DRAWER.AVERAGE_UPSCALE_TIME");
        let last_time_label = s.t("APP.MORE_OPTIONS_DRAWER.LAST_UPSCALE_DURATION");
        let sysinfo_title = s.t("SETTINGS.SYSTEM_INFO.TITLE");

        let view_entity = cx.entity().clone();
        let state_fmt = self.state.clone();
        let state_comp = self.state.clone();
        let state_meta = self.state.clone();
        let state_to_jpg = self.state.clone();
        let state_keep_fmt = self.state.clone();
        let state_overwrite = self.state.clone();
        let state_save_out = self.state.clone();
        let state_cw_toggle = self.state.clone();
        let state_tta = self.state.clone();
        let state_custom_dir = self.state.clone();
        let state_custom_clear = self.state.clone();
        let state_theme = self.state.clone();
        let state_lang = self.state.clone();
        let state_notif = self.state.clone();
        let state_reset = self.state.clone();
        let view_reset = view_entity.clone();
        let view_copy_logs = view_entity;

        div()
            .id("settings-sidebar-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_5()
            .flex()
            .flex_col()
            .gap_4()
            // 1. Output & Format
            .child(
                section_card("settings-card-output", format_title, &colors)
                    .child(studio_segmented(
                        "settings-format-segmented",
                        vec![
                            SegmentedOption {
                                id: "fmt-png".into(),
                                label: png_label.into(),
                                active: settings.save_image_as == SaveFormat::Png,
                            },
                            SegmentedOption {
                                id: "fmt-jpg".into(),
                                label: jpg_label.into(),
                                active: settings.save_image_as == SaveFormat::Jpg,
                            },
                            SegmentedOption {
                                id: "fmt-webp".into(),
                                label: webp_label.into(),
                                active: settings.save_image_as == SaveFormat::Webp,
                            },
                        ],
                        is_running,
                        &colors,
                        move |idx, _, cx| {
                            let fmt = match idx {
                                1 => SaveFormat::Jpg,
                                2 => SaveFormat::Webp,
                                _ => SaveFormat::Png,
                            };
                            state_fmt.update(cx, |s, cx| {
                                s.set_save_format(fmt);
                                cx.notify();
                            });
                        },
                    ))
                    .child(studio_slider(
                        "settings-compression-slider",
                        compression_title,
                        settings.compression as f32,
                        0.0,
                        100.0,
                        1.0,
                        format!("{}%", settings.compression),
                        is_running,
                        &colors,
                        move |val, _, cx| {
                            state_comp.update(cx, |s, cx| {
                                s.set_compression(val.round().clamp(0.0, 100.0) as u8);
                                cx.notify();
                            });
                        },
                    ))
                    .child(
                        div()
                            .min_w_0()
                            .whitespace_normal()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child(compression_desc),
                    )
                    .child(studio_toggle(
                        "settings-copy-metadata",
                        copy_meta_title,
                        Some(copy_meta_desc.into()),
                        settings.copy_metadata,
                        is_running,
                        &colors,
                        move |checked, _, cx| {
                            state_meta.update(cx, |s, cx| {
                                s.toggle_copy_metadata(checked);
                                cx.notify();
                            });
                        },
                    ))
                    .when(show_jpg_recommendation, |card| {
                        card.child(
                            div()
                                .id("settings-jpg-recommendation-banner")
                                .p_2p5()
                                .rounded_xl()
                                .bg(colors.warning_bg)
                                .border_1()
                                .border_color(colors.warning)
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(colors.text_primary)
                                        .child(suggest_jpg_title),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .whitespace_normal()
                                        .text_xs()
                                        .text_color(colors.text_secondary)
                                        .child(suggest_jpg_desc),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_2()
                                        .child(studio_button(
                                            "settings-jpg-accept",
                                            change_to_jpg_label,
                                            ButtonVariant::Primary,
                                            false,
                                            &colors,
                                            move |_, cx| {
                                                state_to_jpg.update(cx, |s, cx| {
                                                    s.set_save_format(SaveFormat::Jpg);
                                                    cx.notify();
                                                });
                                            },
                                        ))
                                        .child(studio_button(
                                            "settings-jpg-keep",
                                            keep_format_label,
                                            ButtonVariant::Secondary,
                                            false,
                                            &colors,
                                            move |_, cx| {
                                                state_keep_fmt.update(cx, |s, cx| {
                                                    s.show_jpg_recommendation = false;
                                                    cx.notify();
                                                });
                                            },
                                        )),
                                ),
                        )
                    })
                    .child(studio_toggle(
                        "settings-overwrite",
                        overwrite_title,
                        Some(overwrite_desc.into()),
                        settings.overwrite,
                        is_running,
                        &colors,
                        move |checked, _, cx| {
                            state_overwrite.update(cx, |s, cx| {
                                s.set_overwrite(checked);
                                cx.notify();
                            });
                        },
                    ))
                    .child(studio_toggle(
                        "settings-save-output-folder",
                        save_out_title,
                        Some(save_out_desc.into()),
                        settings.save_output_folder,
                        is_running,
                        &colors,
                        move |checked, _, cx| {
                            state_save_out.update(cx, |s, cx| {
                                s.set_save_output_folder(checked);
                                cx.notify();
                            });
                        },
                    )),
            )
            // 2. Resolution, GPU, Tile Size, TTA
            .child(
                section_card("settings-card-hardware", custom_width_title, &colors)
                    .child(studio_toggle(
                        "settings-use-custom-width",
                        custom_width_title,
                        Some(custom_width_desc.into()),
                        settings.use_custom_width,
                        is_running,
                        &colors,
                        move |checked, _, cx| {
                            state_cw_toggle.update(cx, |s, cx| {
                                s.set_use_custom_width(checked);
                                cx.notify();
                            });
                        },
                    ))
                    .child(self.custom_width_input.clone())
                    .child(
                        div()
                            .pt_1()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(colors.text_primary)
                                    .child(gpu_title),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .whitespace_normal()
                                    .text_xs()
                                    .text_color(colors.text_secondary)
                                    .child(gpu_desc),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .whitespace_normal()
                                    .text_xs()
                                    .text_color(colors.text_muted)
                                    .child(gpu_extra),
                            )
                            .child(self.gpu_id_input.clone())
                            .when(!specs.gpus.is_empty(), |col| {
                                col.children(specs.gpus.iter().enumerate().map(|(i, gpu)| {
                                    div()
                                        .min_w_0()
                                        .whitespace_normal()
                                        .text_xs()
                                        .text_color(colors.text_muted)
                                        .child(format!("GPU {i}: {gpu}"))
                                }))
                            }),
                    )
                    .child(
                        div()
                            .pt_1()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(colors.text_primary)
                                    .child(tile_title),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .whitespace_normal()
                                    .text_xs()
                                    .text_color(colors.text_secondary)
                                    .child(tile_desc),
                            )
                            .child(self.tile_size_input.clone()),
                    )
                    .child(studio_toggle(
                        "settings-tta-mode",
                        tta_title,
                        Some(tta_desc.into()),
                        settings.tta_mode,
                        is_running,
                        &colors,
                        move |checked, _, cx| {
                            state_tta.update(cx, |s, cx| {
                                s.set_tta_mode(checked);
                                cx.notify();
                            });
                        },
                    )),
            )
            // 3. Custom Models Folder
            .child(
                section_card("settings-card-custom-models", custom_models_title, &colors)
                    .child(
                        div()
                            .min_w_0()
                            .whitespace_normal()
                            .text_xs()
                            .text_color(colors.text_secondary)
                            .child(custom_models_desc),
                    )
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
                            .child(
                                settings
                                    .custom_models_dir
                                    .as_ref()
                                    .map(|p| format!("{} ({custom_models_count} models)", p.display()))
                                    .unwrap_or_else(|| "None".to_string()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(studio_button(
                                "settings-select-custom-models",
                                custom_models_btn,
                                ButtonVariant::Secondary,
                                is_running,
                                &colors,
                                move |_, cx| {
                                    let rx = cx.prompt_for_paths(PathPromptOptions {
                                        files: false,
                                        directories: true,
                                        multiple: false,
                                        prompt: Some(custom_models_btn.into()),
                                    });
                                    let state_ref = state_custom_dir.clone();
                                    cx.spawn(async move |cx| {
                                        if let Ok(Ok(Some(mut paths))) = rx.await {
                                            if let Some(dir) = paths.pop() {
                                                let _ = state_ref.update(cx, |s, cx| {
                                                    match s.load_custom_models(&dir) {
                                                        Ok(found) => {
                                                            s.push_log(format!(
                                                                "Imported {} custom model(s) from {}",
                                                                found.len(),
                                                                dir.display()
                                                            ));
                                                            s.push_toast(
                                                                ToastKind::Success,
                                                                "Custom Models",
                                                                format!(
                                                                    "Loaded {} model(s).",
                                                                    found.len()
                                                                ),
                                                            );
                                                        }
                                                        Err(err) => {
                                                            s.push_log(format!(
                                                                "Custom models error: {err:#}"
                                                            ));
                                                            s.push_toast(
                                                                ToastKind::Warning,
                                                                "Custom Models",
                                                                format!("{err:#}"),
                                                            );
                                                        }
                                                    }
                                                    cx.notify();
                                                });
                                            }
                                        }
                                    })
                                    .detach();
                                },
                            ))
                            .when(settings.custom_models_dir.is_some(), |row| {
                                row.child(studio_button(
                                    "settings-clear-custom-models",
                                    "Clear",
                                    ButtonVariant::Ghost,
                                    is_running,
                                    &colors,
                                    move |_, cx| {
                                        state_custom_clear.update(cx, |s, cx| {
                                            s.clear_custom_models();
                                            cx.notify();
                                        });
                                    },
                                ))
                            }),
                    ),
            )
            // 4. Theme, Language, Notifications & Reset
            .child(
                section_card("settings-card-preferences", theme_title, &colors)
                    .child(studio_segmented(
                        "settings-theme-segmented",
                        vec![
                            SegmentedOption {
                                id: "theme-dark".into(),
                                label: "Dark".into(),
                                active: settings.theme == ThemeMode::Dark,
                            },
                            SegmentedOption {
                                id: "theme-light".into(),
                                label: "Light".into(),
                                active: settings.theme == ThemeMode::Light,
                            },
                        ],
                        false,
                        &colors,
                        move |idx, window, cx| {
                            let mode = if idx == 0 {
                                ThemeMode::Dark
                            } else {
                                ThemeMode::Light
                            };
                            state_theme.update(cx, |s, cx| {
                                s.set_theme(mode);
                                cx.notify();
                            });
                            let next_theme = StudioTheme::from_mode(mode);
                            apply_window_dark_mode(window, next_theme.colors.is_dark);
                            cx.set_global(next_theme);
                        },
                    ))
                    .child(
                        div()
                            .pt_1()
                            .text_xs()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(colors.text_secondary)
                            .child(lang_title),
                    )
                    .child(studio_segmented(
                        "settings-language-segmented",
                        vec![
                            SegmentedOption {
                                id: "lang-en".into(),
                                label: "EN".into(),
                                active: settings.language == Language::En,
                            },
                            SegmentedOption {
                                id: "lang-id".into(),
                                label: "ID".into(),
                                active: settings.language == Language::Id,
                            },
                        ],
                        false,
                        &colors,
                        move |idx, _, cx| {
                            let lang = if idx == 0 { Language::En } else { Language::Id };
                            state_lang.update(cx, |s, cx| {
                                s.set_language(lang);
                                cx.notify();
                            });
                        },
                    ))
                    .child(studio_toggle(
                        "settings-turn-off-notifications",
                        notif_title,
                        Some(notif_desc.into()),
                        settings.turn_off_notifications,
                        false,
                        &colors,
                        move |checked, _, cx| {
                            state_notif.update(cx, |s, cx| {
                                s.set_turn_off_notifications(checked);
                                cx.notify();
                            });
                        },
                    ))
                    .child(studio_button(
                        "settings-reset-btn",
                        reset_label,
                        ButtonVariant::Danger,
                        is_running,
                        &colors,
                        move |window, cx| {
                            let res = state_reset.update(cx, |s, cx| {
                                let out = s.reset_settings();
                                if out.is_ok() {
                                    let alert = s.t("SETTINGS.RESET_SETTINGS.ALERT").to_string();
                                    s.push_toast(ToastKind::Info, "Reset", alert);
                                    s.push_log("Settings reset to defaults");
                                }
                                cx.notify();
                                out
                            });
                            match res {
                                Ok(()) => {
                                    view_reset.update(cx, |sv, cx| {
                                        sv.sync_inputs_from_state(window, cx);
                                        cx.notify();
                                    });
                                    let dark_theme = StudioTheme::from_mode(ThemeMode::Dark);
                                    apply_window_dark_mode(window, dark_theme.colors.is_dark);
                                    cx.set_global(dark_theme);
                                }
                                Err(err) => {
                                    state_reset.update(cx, |s, cx| {
                                        s.push_toast(
                                            ToastKind::Error,
                                            "Reset Error",
                                            format!("{err:#}"),
                                        );
                                        cx.notify();
                                    });
                                }
                            }
                        },
                    )),
            )
            // 5. Live Logs
            .child(
                section_card("settings-card-logs", "Logs", &colors)
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(studio_badge(
                                format!("{} lines", logs_snapshot.len()),
                                BadgeTone::Neutral,
                                &colors,
                            ))
                            .child(studio_button(
                                "settings-copy-logs-btn",
                                copy_logs_label,
                                ButtonVariant::Secondary,
                                logs_joined.is_empty(),
                                &colors,
                                move |_, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        logs_joined.clone(),
                                    ));
                                    let view_weak = view_copy_logs.downgrade();
                                    view_copy_logs.update(cx, |sv, cx| {
                                        sv.copied_logs = true;
                                        cx.notify();
                                    });
                                    cx.spawn(async move |cx| {
                                        cx.background_executor()
                                            .timer(Duration::from_secs(2))
                                            .await;
                                        let _ = view_weak.update(cx, |sv, cx| {
                                            sv.copied_logs = false;
                                            cx.notify();
                                        });
                                    })
                                    .detach();
                                },
                            )),
                    )
                    .child(
                        div()
                            .id("settings-logs-box")
                            .w_full()
                            .max_h(px(150.0))
                            .overflow_y_scroll()
                            .p_2()
                            .rounded_xl()
                            .bg(colors.input_bg)
                            .border_1()
                            .border_color(colors.border)
                            .flex()
                            .flex_col()
                            .gap_1()
                            .when(logs_snapshot.is_empty(), |box_div| {
                                box_div.child(
                                    div()
                                        .text_xs()
                                        .text_color(colors.text_muted)
                                        .child(no_logs_label),
                                )
                            })
                            .when(!logs_snapshot.is_empty(), |box_div| {
                                box_div.children(logs_snapshot.into_iter().map(|line| {
                                    div()
                                        .min_w_0()
                                        .whitespace_normal()
                                        .text_xs()
                                        .text_color(colors.text_secondary)
                                        .child(line)
                                }))
                            }),
                    ),
            )
            // 6. Session Stats
            .child(
                section_card("settings-card-stats", "Session Stats", &colors)
                    .child(stat_row(
                        total_upscales_label,
                        settings.total_upscales.to_string(),
                        &colors,
                    ))
                    .child(stat_row(
                        total_img_label,
                        settings.total_image_upscales.to_string(),
                        &colors,
                    ))
                    .child(stat_row(
                        total_batch_label,
                        settings.total_batch_upscales.to_string(),
                        &colors,
                    ))
                    .child(stat_row(
                        total_double_label,
                        settings.total_double_upscales.to_string(),
                        &colors,
                    ))
                    .child(stat_row(
                        avg_time_label,
                        format_duration_ms(avg_duration),
                        &colors,
                    ))
                    .child(stat_row(
                        last_time_label,
                        format_duration_ms(settings.last_upscale_duration_ms),
                        &colors,
                    )),
            )
            // 7. System Info
            .child(
                section_card("settings-card-sysinfo", sysinfo_title, &colors)
                    .child(stat_row(
                        "OS",
                        format!("{} ({})", specs.os_name, specs.os_version),
                        &colors,
                    ))
                    .child(stat_row("Arch", specs.arch.clone(), &colors))
                    .child(stat_row(
                        "CPU",
                        format!("{} ({} cores)", specs.cpu_brand, specs.cpu_cores),
                        &colors,
                    ))
                    .child(stat_row(
                        "Memory",
                        format!("{} MB", specs.total_memory_mb),
                        &colors,
                    ))
                    .child(stat_row(
                        "GPUs",
                        if specs.gpus.is_empty() {
                            "None detected".to_string()
                        } else {
                            specs.gpus.join(" | ")
                        },
                        &colors,
                    )),
            )
    }
}
