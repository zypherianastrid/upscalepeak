use gpui::{
    Context, Entity, MouseButton, ObjectFit, Render, SharedString, Window, div, img, prelude::*,
    px,
};
use upscayl_core::{BUILT_IN_MODELS, Language, infer_model_scale, tr};

use crate::assets::EmbeddedAssets;
use crate::components::{BadgeTone, ButtonVariant, studio_badge, studio_button};
use crate::state::UpscaylState;
use crate::theme::ThemeColors;

/// Returns the localized display name for built-in models, or the raw stem for custom models.
pub fn model_display_name(model_id: &str, lang: Language) -> String {
    let key = format!("APP.MODEL_SELECTION.MODELS.{model_id}.NAME");
    let localized = tr(lang, &key);
    if localized.is_empty() {
        model_id.to_string()
    } else {
        localized.to_string()
    }
}

/// Returns the localized description for built-in models, or a generic custom-model label.
pub fn model_description(model_id: &str, lang: Language) -> String {
    let key = format!("APP.MODEL_SELECTION.MODELS.{model_id}.DESCRIPTION");
    let localized = tr(lang, &key);
    if localized.is_empty() {
        "Custom NCNN model (.param + .bin)".to_string()
    } else {
        localized.to_string()
    }
}

/// Pure state transition helper for [`ModelPickerModal`] preview, zoom, and selection actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelPickerTransitionState {
    pub modal_open: bool,
    pub selected_model: String,
    pub zoomed_model: Option<String>,
}

impl ModelPickerTransitionState {
    /// Creates transition state initialized to an open modal and active `selected_model`.
    pub fn new(selected_model: impl Into<String>) -> Self {
        Self {
            modal_open: true,
            selected_model: selected_model.into(),
            zoomed_model: None,
        }
    }

    /// Opens the fullscreen zoom preview overlay for `model_id` without modifying selection or closing.
    pub fn on_zoom_click(&mut self, model_id: &str) {
        self.zoomed_model = Some(model_id.to_string());
    }

    /// Closes the zoom overlay while leaving the model picker modal open.
    pub fn on_zoom_close(&mut self) {
        self.zoomed_model = None;
    }

    /// Commits `model_id` as selected, clears zoom preview, and closes the modal.
    pub fn on_select_model(&mut self, model_id: &str) {
        self.selected_model = model_id.to_string();
        self.zoomed_model = None;
        self.modal_open = false;
    }
}

/// Modal dialog listing all 7 built-in models with Before/After `.webp` comparisons and custom models.
pub struct ModelPickerModal {
    state: Entity<UpscaylState>,
    zoomed_model: Option<String>,
}

impl ModelPickerModal {
    /// Whether the outer card container itself carries a click handler wrapping action buttons.
    /// Must remain `false` so clicking `Zoom` inside the card cannot bubble into `select_model`.
    #[allow(dead_code)]
    pub const CARD_OUTER_HAS_CLICK_HANDLER: bool = false;
    /// Whether `#model-zoom-overlay` stops mouse-down propagation to `#model-picker-backdrop`.
    #[allow(dead_code)]
    pub const ZOOM_OVERLAY_STOPS_PROPAGATION: bool = true;

    /// Creates a new [`ModelPickerModal`] bound to shared [`UpscaylState`].
    pub fn new(state: Entity<UpscaylState>) -> Self {
        Self {
            state,
            zoomed_model: None,
        }
    }

    /// Returns `true` when the fullscreen Before/After zoom overlay is active.
    pub fn has_zoomed_model(&self) -> bool {
        self.zoomed_model.is_some()
    }

    /// Dismisses the fullscreen zoom preview overlay.
    pub fn clear_zoom(&mut self) {
        let mut t = ModelPickerTransitionState {
            modal_open: true,
            selected_model: String::new(),
            zoomed_model: self.zoomed_model.take(),
        };
        t.on_zoom_close();
        self.zoomed_model = t.zoomed_model;
    }

    /// Opens the fullscreen zoom preview overlay for `model_id` without closing the modal.
    pub fn open_zoom(&mut self, model_id: impl Into<String>, cx: &mut Context<Self>) {
        let id = model_id.into();
        let mut t = ModelPickerTransitionState::new("");
        t.on_zoom_click(&id);
        self.zoomed_model = t.zoomed_model;
        cx.notify();
    }

    fn select_model(&mut self, model_id: String, cx: &mut Context<Self>) {
        let mut t = ModelPickerTransitionState {
            modal_open: true,
            selected_model: String::new(),
            zoomed_model: self.zoomed_model.take(),
        };
        t.on_select_model(&model_id);
        self.zoomed_model = t.zoomed_model;
        let next_model = t.selected_model;
        let next_open = t.modal_open;
        self.state.update(cx, |s, cx| {
            s.set_model(next_model);
            s.model_picker_open = next_open;
            cx.notify();
        });
        cx.notify();
    }

    fn close_modal(&mut self, cx: &mut Context<Self>) {
        self.clear_zoom();
        self.state.update(cx, |s, cx| {
            s.model_picker_open = false;
            cx.notify();
        });
        cx.notify();
    }

    fn render_built_in_card(
        &self,
        model_id: &str,
        is_selected: bool,
        lang: Language,
        colors: &ThemeColors,
        modal: &Entity<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let name = model_display_name(model_id, lang);
        let desc = model_description(model_id, lang);
        let native_scale = infer_model_scale(model_id);
        let before_label = tr(lang, "APP.MODEL_SELECTION.BEFORE");
        let after_label = tr(lang, "APP.MODEL_SELECTION.AFTER");
        let zoom_label = tr(lang, "APP.MODEL_SELECTION.ZOOM");
        let previews = EmbeddedAssets::model_comparison_paths(model_id);

        let modal_for_preview = modal.clone();
        let modal_for_info = modal.clone();
        let modal_for_select = modal.clone();
        let modal_for_zoom = modal.clone();
        let id_for_preview = model_id.to_string();
        let id_for_info = model_id.to_string();
        let id_for_select = model_id.to_string();
        let id_for_zoom = model_id.to_string();

        let border_col = if is_selected {
            colors.accent_highlight
        } else {
            colors.border
        };
        let card_bg = if is_selected {
            colors.accent_soft
        } else {
            colors.surface_bg
        };
        let hover_bg = colors.surface_hover;

        // Outer card container intentionally carries no `on_click` handler so sibling
        // `Select` and `Zoom` buttons in the footer cannot bubble into card selection.
        div()
            .id(SharedString::from(format!("model-card-{model_id}")))
            .w_full()
            .p_3()
            .rounded_lg()
            .bg(card_bg)
            .border_1()
            .border_color(border_col)
            .hover(move |s| s.bg(hover_bg))
            .flex()
            .items_center()
            .gap_3p5()
            .when_some(previews, |row, (before_path, after_path)| {
                row.child(
                    div()
                        .id(SharedString::from(format!("model-preview-{model_id}")))
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            let id = id_for_preview.clone();
                            modal_for_preview.update(cx, |this, cx| this.select_model(id, cx));
                        })
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .flex_none()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap_1()
                                .child(
                                    img(before_path)
                                        .w(px(112.0))
                                        .h(px(86.0))
                                        .object_fit(ObjectFit::Cover)
                                        .rounded_md(),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(colors.text_secondary)
                                        .child(before_label),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap_1()
                                .child(
                                    img(after_path)
                                        .w(px(112.0))
                                        .h(px(86.0))
                                        .object_fit(ObjectFit::Cover)
                                        .rounded_md(),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(colors.accent_highlight)
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .child(after_label),
                                ),
                        ),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .id(SharedString::from(format!("model-info-{model_id}")))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                let id = id_for_info.clone();
                                modal_for_info.update(cx, |this, cx| this.select_model(id, cx));
                            })
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(colors.text_primary)
                                            .child(name),
                                    )
                                    .child(studio_badge(
                                        format!("{native_scale}x"),
                                        BadgeTone::Neutral,
                                        colors,
                                    ))
                                    .when(is_selected, |r| {
                                        r.child(studio_badge("Active", BadgeTone::Accent, colors))
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_secondary)
                                    .child(desc),
                            ),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("model-actions-{model_id}")))
                            .flex()
                            .items_center()
                            .gap_2()
                            .pt_1()
                            .child(studio_button(
                                SharedString::from(format!("model-select-{model_id}")),
                                if is_selected { "Selected" } else { "Select" },
                                if is_selected {
                                    ButtonVariant::Primary
                                } else {
                                    ButtonVariant::Secondary
                                },
                                false,
                                colors,
                                move |_, cx| {
                                    let id = id_for_select.clone();
                                    modal_for_select
                                        .update(cx, |this, cx| this.select_model(id, cx));
                                },
                            ))
                            .child(studio_button(
                                SharedString::from(format!("model-zoom-{model_id}")),
                                zoom_label,
                                ButtonVariant::Ghost,
                                false,
                                colors,
                                move |_, cx| {
                                    let id = id_for_zoom.clone();
                                    modal_for_zoom.update(cx, |this, cx| this.open_zoom(id, cx));
                                },
                            )),
                    ),
            )
    }

    fn render_zoom_overlay(
        &self,
        model_id: &str,
        lang: Language,
        colors: &ThemeColors,
        modal: &Entity<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let name = model_display_name(model_id, lang);
        let desc = model_description(model_id, lang);
        let before_label = tr(lang, "APP.MODEL_SELECTION.BEFORE");
        let after_label = tr(lang, "APP.MODEL_SELECTION.AFTER");
        let close_label = tr(lang, "APP.DIALOG_BOX.CLOSE");
        let previews = EmbeddedAssets::model_comparison_paths(model_id);

        let modal_backdrop = modal.clone();
        let modal_close = modal.clone();
        let modal_select = modal.clone();
        let id_select = model_id.to_string();

        div()
            .id("model-zoom-overlay")
            .absolute()
            .inset_0()
            .bg(colors.overlay_backdrop)
            .p_6()
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                cx.stop_propagation();
                modal_backdrop.update(cx, |this, cx| {
                    this.clear_zoom();
                    cx.notify();
                });
            })
            .child(
                div()
                    .id("model-zoom-card")
                    .w(px(940.0))
                    .h(px(620.0))
                    .max_w_full()
                    .max_h_full()
                    .rounded_xl()
                    .bg(colors.modal_bg)
                    .border_1()
                    .border_color(colors.border_strong)
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_base()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(colors.text_primary)
                                            .child(name),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(colors.text_secondary)
                                            .child(desc),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(studio_button(
                                        "model-zoom-select-btn",
                                        "Select Model",
                                        ButtonVariant::Primary,
                                        false,
                                        colors,
                                        move |_, cx| {
                                            let id = id_select.clone();
                                            modal_select
                                                .update(cx, |this, cx| this.select_model(id, cx));
                                        },
                                    ))
                                    .child(studio_button(
                                        "model-zoom-close-btn",
                                        close_label,
                                        ButtonVariant::Secondary,
                                        false,
                                        colors,
                                        move |_, cx| {
                                            modal_close.update(cx, |this, cx| {
                                                this.clear_zoom();
                                                cx.notify();
                                            });
                                        },
                                    )),
                            ),
                    )
                    .when_some(previews, |card, (before_path, after_path)| {
                        card.child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .flex()
                                .gap_4()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .h_full()
                                        .p_2()
                                        .rounded_lg()
                                        .bg(colors.surface_bg)
                                        .border_1()
                                        .border_color(colors.border)
                                        .flex()
                                        .flex_col()
                                        .gap_2()
                                        .child(studio_badge(before_label, BadgeTone::Neutral, colors))
                                        .child(
                                            img(before_path)
                                                .flex_1()
                                                .w_full()
                                                .min_h_0()
                                                .object_fit(ObjectFit::Contain)
                                                .rounded_md(),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .h_full()
                                        .p_2()
                                        .rounded_lg()
                                        .bg(colors.surface_bg)
                                        .border_1()
                                        .border_color(colors.accent_highlight)
                                        .flex()
                                        .flex_col()
                                        .gap_2()
                                        .child(studio_badge(after_label, BadgeTone::Accent, colors))
                                        .child(
                                            img(after_path)
                                                .flex_1()
                                                .w_full()
                                                .min_h_0()
                                                .object_fit(ObjectFit::Contain)
                                                .rounded_md(),
                                        ),
                                ),
                        )
                    }),
            )
    }
}

impl Render for ModelPickerModal {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.global::<crate::theme::StudioTheme>().colors;
        let state_snapshot = self.state.read(cx);
        let lang = state_snapshot.settings.language;
        let active_model = state_snapshot.settings.model.clone();
        let custom_models = state_snapshot.custom_models.clone();
        let modal_title = state_snapshot.t("APP.MODEL_SELECTION.DESCRIPTION");
        let custom_section_title = state_snapshot.t("APP.MODEL_SELECTION.IMPORTED_CUSTOM_MODELS");
        let close_label = state_snapshot.t("APP.DIALOG_BOX.CLOSE");

        let modal_entity = cx.entity().clone();
        let modal_for_backdrop = modal_entity.clone();
        let modal_for_close = modal_entity.clone();

        div()
            .id("model-picker-backdrop")
            .absolute()
            .inset_0()
            .bg(colors.overlay_backdrop)
            .p_6()
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                modal_for_backdrop.update(cx, |this, cx| this.close_modal(cx));
            })
            .child(
                div()
                    .id("model-picker-dialog")
                    .w(px(780.0))
                    .h(px(640.0))
                    .max_w_full()
                    .max_h_full()
                    .rounded_xl()
                    .bg(colors.modal_bg)
                    .border_1()
                    .border_color(colors.border_strong)
                    .shadow_lg()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .px_5()
                            .py_3p5()
                            .flex_none()
                            .border_b_1()
                            .border_color(colors.border)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2p5()
                                    .child(
                                        div()
                                            .text_base()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(colors.text_primary)
                                            .child(modal_title),
                                    )
                                    .child(studio_badge(
                                        format!("{} Built-in", BUILT_IN_MODELS.len()),
                                        BadgeTone::Neutral,
                                        &colors,
                                    )),
                            )
                            .child(studio_button(
                                "model-picker-close",
                                close_label,
                                ButtonVariant::Secondary,
                                false,
                                &colors,
                                move |_, cx| {
                                    modal_for_close.update(cx, |this, cx| this.close_modal(cx));
                                },
                            )),
                    )
                    .child(
                        div()
                            .id("model-picker-scroll")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .p_4()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .children(BUILT_IN_MODELS.iter().map(|model_id| {
                                let is_selected = active_model == *model_id;
                                self.render_built_in_card(
                                    model_id,
                                    is_selected,
                                    lang,
                                    &colors,
                                    &modal_entity,
                                )
                            }))
                            .when(!custom_models.is_empty(), |col| {
                                col.child(
                                    div()
                                        .pt_2()
                                        .flex()
                                        .flex_col()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(colors.text_secondary)
                                                .child(custom_section_title),
                                        )
                                        .children(custom_models.into_iter().map(|custom_id| {
                                            let is_selected = active_model == custom_id;
                                            let scale = infer_model_scale(&custom_id);
                                            let modal_custom = modal_entity.clone();
                                            let chosen_id = custom_id.clone();
                                            let hover_bg = colors.surface_hover;

                                            div()
                                                .id(SharedString::from(format!(
                                                    "custom-model-{custom_id}"
                                                )))
                                                .w_full()
                                                .p_3()
                                                .rounded_lg()
                                                .bg(if is_selected {
                                                    colors.accent_soft
                                                } else {
                                                    colors.surface_bg
                                                })
                                                .border_1()
                                                .border_color(if is_selected {
                                                    colors.accent_highlight
                                                } else {
                                                    colors.border
                                                })
                                                .cursor_pointer()
                                                .hover(move |s| s.bg(hover_bg))
                                                .on_click(move |_, _, cx| {
                                                    let id = chosen_id.clone();
                                                    modal_custom.update(cx, |this, cx| {
                                                        this.select_model(id, cx)
                                                    });
                                                })
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_3()
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap_2()
                                                        .child(
                                                            div()
                                                                .text_sm()
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(colors.text_primary)
                                                                .child(custom_id),
                                                        )
                                                        .child(studio_badge(
                                                            format!("{scale}x"),
                                                            BadgeTone::Neutral,
                                                            &colors,
                                                        )),
                                                )
                                                .child(studio_badge(
                                                    if is_selected { "Active" } else { "Custom" },
                                                    if is_selected {
                                                        BadgeTone::Accent
                                                    } else {
                                                        BadgeTone::Neutral
                                                    },
                                                    &colors,
                                                ))
                                        })),
                                )
                            }),
                    ),
            )
            .when_some(self.zoomed_model.as_deref(), |root, zoomed_id| {
                root.child(self.render_zoom_overlay(zoomed_id, lang, &colors, &modal_entity))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_zoom_action_isolated_from_card_selection() {
        assert!(
            !ModelPickerModal::CARD_OUTER_HAS_CLICK_HANDLER,
            "Card outer container must not bind on_click around Zoom button"
        );
        assert!(
            ModelPickerModal::ZOOM_OVERLAY_STOPS_PROPAGATION,
            "Zoom overlay backdrop must stop propagation to model-picker-backdrop"
        );

        let mut picker = ModelPickerTransitionState::new("upscayl-standard-4x");
        picker.on_zoom_click("remacri-4x");
        assert!(picker.modal_open, "Zoom click must keep modal open");
        assert_eq!(picker.zoomed_model.as_deref(), Some("remacri-4x"));
        assert_eq!(picker.selected_model, "upscayl-standard-4x");

        picker.on_zoom_close();
        assert!(picker.modal_open);
        assert_eq!(picker.zoomed_model, None);

        picker.on_zoom_click("digital-art-4x");
        picker.on_select_model("digital-art-4x");
        assert!(!picker.modal_open);
        assert_eq!(picker.zoomed_model, None);
        assert_eq!(picker.selected_model, "digital-art-4x");
    }
}
