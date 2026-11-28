use gpui::{AnyElement, App, Entity, div, img, prelude::*, px};

use crate::components::{
    BadgeTone, ButtonVariant, SegmentedOption, studio_badge, studio_button, studio_segmented,
};
use crate::state::{SidebarTab, UpscaylState, ViewMode};
use crate::theme::ThemeColors;

/// Renders the top Studio header bar with mode/view switches, sidebar collapse, and settings toggle.
pub fn render_header(
    state: &Entity<UpscaylState>,
    colors: &ThemeColors,
    cx: &App,
) -> AnyElement {
    let s = state.read(cx);
    let app_title = s.t("TITLE");
    let batch_mode = s.settings.batch_mode;
    let view_mode = s.view_mode;
    let sidebar_collapsed = s.sidebar_collapsed;
    let sidebar_tab = s.sidebar_tab;
    let is_running = s.progress.active;
    let settings_label = s.t("SETTINGS.TITLE");

    let state_for_sidebar = state.clone();
    let state_for_mode = state.clone();
    let state_for_view = state.clone();
    let state_for_settings = state.clone();

    div()
        .id("studio-header-bar")
        .h(px(52.0))
        .w_full()
        .flex_none()
        .px_4()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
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
                        .text_color(colors.text_primary)
                        .child(format!("{app_title} 2.15")),
                )
                .child(studio_badge("Studio", BadgeTone::Neutral, colors))
                .child(studio_button(
                    "header-sidebar-toggle",
                    if sidebar_collapsed {
                        "Show Panel"
                    } else {
                        "Hide Panel"
                    },
                    ButtonVariant::Ghost,
                    false,
                    colors,
                    move |_, cx| {
                        state_for_sidebar.update(cx, |s, cx| {
                            s.sidebar_collapsed = !s.sidebar_collapsed;
                            cx.notify();
                        });
                    },
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2p5()
                .child(studio_segmented(
                    "header-mode-switch",
                    vec![
                        SegmentedOption {
                            id: "mode-single".into(),
                            label: "Single".into(),
                            active: !batch_mode,
                        },
                        SegmentedOption {
                            id: "mode-batch".into(),
                            label: "Batch".into(),
                            active: batch_mode,
                        },
                    ],
                    is_running,
                    colors,
                    move |idx, _, cx| {
                        let next_batch = idx == 1;
                        state_for_mode.update(cx, |s, cx| {
                            if s.settings.batch_mode != next_batch {
                                s.set_batch_mode(next_batch);
                                cx.notify();
                            }
                        });
                    },
                ))
                .child(studio_segmented(
                    "header-view-switch",
                    vec![
                        SegmentedOption {
                            id: "view-slider".into(),
                            label: "Slider".into(),
                            active: view_mode == ViewMode::Slider,
                        },
                        SegmentedOption {
                            id: "view-lens".into(),
                            label: "Lens".into(),
                            active: view_mode == ViewMode::Lens,
                        },
                    ],
                    false,
                    colors,
                    move |idx, _, cx| {
                        let next_view = if idx == 0 {
                            ViewMode::Slider
                        } else {
                            ViewMode::Lens
                        };
                        state_for_view.update(cx, |s, cx| {
                            s.view_mode = next_view;
                            cx.notify();
                        });
                    },
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(studio_button(
                    "header-settings-toggle",
                    if !sidebar_collapsed && sidebar_tab == SidebarTab::Settings {
                        "Workflow"
                    } else {
                        settings_label
                    },
                    if !sidebar_collapsed && sidebar_tab == SidebarTab::Settings {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    },
                    false,
                    colors,
                    move |_, cx| {
                        state_for_settings.update(cx, |s, cx| {
                            if s.sidebar_collapsed {
                                s.sidebar_collapsed = false;
                                s.sidebar_tab = SidebarTab::Settings;
                            } else {
                                s.sidebar_tab = match s.sidebar_tab {
                                    SidebarTab::Workflow => SidebarTab::Settings,
                                    SidebarTab::Settings => SidebarTab::Workflow,
                                };
                            }
                            cx.notify();
                        });
                    },
                )),
        )
        .into_any_element()
}
