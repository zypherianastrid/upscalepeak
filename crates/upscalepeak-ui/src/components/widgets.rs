use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, ClipboardItem, Context, CursorStyle,
    DispatchPhase, Element, ElementId, ElementInputHandler, Entity, EntityInputHandler,
    FocusHandle, Focusable, GlobalElementId, HitboxBehavior, InspectorElementId, IntoElement,
    KeyBinding, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad,
    Pixels, Point, Render, ShapedLine, SharedString, Style, TextRun, UTF16Selection,
    UnderlineStyle, Window, actions, canvas, div, ease_in_out, ease_out_quint, fill, point,
    prelude::*, px, relative, size,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::state::{ToastKind, ToastMessage};
use crate::theme::{StudioTheme, ThemeColors};

actions!(
    studio_text_input,
    [
        Backspace,
        Delete,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        SelectAll,
        Home,
        End,
        Paste,
        Cut,
        Copy,
    ]
);

/// Registers Windows/desktop editing keybindings for [`StudioTextInput`].
pub fn register_text_input_keybindings(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, Some("StudioTextInput")),
        KeyBinding::new("delete", Delete, Some("StudioTextInput")),
        KeyBinding::new("left", Left, Some("StudioTextInput")),
        KeyBinding::new("right", Right, Some("StudioTextInput")),
        KeyBinding::new("shift-left", SelectLeft, Some("StudioTextInput")),
        KeyBinding::new("shift-right", SelectRight, Some("StudioTextInput")),
        KeyBinding::new("ctrl-a", SelectAll, Some("StudioTextInput")),
        KeyBinding::new("ctrl-v", Paste, Some("StudioTextInput")),
        KeyBinding::new("ctrl-c", Copy, Some("StudioTextInput")),
        KeyBinding::new("ctrl-x", Cut, Some("StudioTextInput")),
        KeyBinding::new("home", Home, Some("StudioTextInput")),
        KeyBinding::new("end", End, Some("StudioTextInput")),
    ]);
}

/// Pure UTF-8/UTF-16 text buffer supporting grapheme navigation, IME marked text, and numeric filtering.
#[derive(Debug, Clone)]
pub struct TextInputBuffer {
    pub content: String,
    pub selected_range: Range<usize>,
    pub selection_reversed: bool,
    pub marked_range: Option<Range<usize>>,
    pub numeric_only: bool,
}

impl TextInputBuffer {
    /// Creates a new buffer initialized with `initial`, moving cursor to end.
    pub fn new(initial: impl Into<String>, numeric_only: bool) -> Self {
        let mut content = initial.into();
        if numeric_only {
            content.retain(|c| c.is_ascii_digit());
        }
        let end = content.len();
        Self {
            content,
            selected_range: end..end,
            selection_reversed: false,
            marked_range: None,
            numeric_only,
        }
    }

    /// Replaces the entire buffer content and collapses the cursor to the end.
    #[allow(dead_code)]
    pub fn set_text(&mut self, text: impl Into<String>) {
        let mut next = text.into();
        if self.numeric_only {
            next.retain(|c| c.is_ascii_digit());
        }
        let end = next.len();
        self.content = next;
        self.selected_range = end..end;
        self.selection_reversed = false;
        self.marked_range = None;
    }

    /// Returns the active caret byte offset.
    pub fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    /// Converts a UTF-8 byte offset inside `self.content` to a UTF-16 code-unit offset.
    pub fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;
        for ch in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += ch.len_utf8();
            utf16_offset += ch.len_utf16();
        }
        utf16_offset
    }

    /// Converts a UTF-16 code-unit offset into a clamped UTF-8 byte offset.
    pub fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;
        for ch in self.content.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }
        utf8_offset
    }

    /// Converts a UTF-8 byte range to a UTF-16 range.
    pub fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    /// Converts a UTF-16 range to a clamped UTF-8 byte range.
    pub fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        let start = self.offset_from_utf16(range_utf16.start);
        let end = self.offset_from_utf16(range_utf16.end);
        start.min(end)..start.max(end)
    }

    /// Returns the grapheme cluster boundary immediately before `offset`.
    pub fn previous_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .rev()
            .find_map(|(idx, _)| (idx < offset).then_some(idx))
            .unwrap_or(0)
    }

    /// Returns the grapheme cluster boundary immediately after `offset`.
    pub fn next_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .find_map(|(idx, _)| (idx > offset).then_some(idx))
            .unwrap_or(self.content.len())
    }

    /// Moves the collapsed cursor to `offset`.
    pub fn move_to(&mut self, offset: usize) {
        let clamped = offset.min(self.content.len());
        self.selected_range = clamped..clamped;
        self.selection_reversed = false;
        self.marked_range = None;
    }

    /// Extends the selection anchor to `offset`.
    pub fn select_to(&mut self, offset: usize) {
        let clamped = offset.min(self.content.len());
        self.marked_range = None;
        if self.selection_reversed {
            self.selected_range.start = clamped;
        } else {
            self.selected_range.end = clamped;
        }
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
    }

    /// Moves cursor left by one grapheme or collapses selection to start.
    pub fn move_left(&mut self) {
        if self.selected_range.is_empty() {
            self.move_to(self.previous_boundary(self.cursor_offset()));
        } else {
            self.move_to(self.selected_range.start);
        }
    }

    /// Moves cursor right by one grapheme or collapses selection to end.
    pub fn move_right(&mut self) {
        if self.selected_range.is_empty() {
            self.move_to(self.next_boundary(self.selected_range.end));
        } else {
            self.move_to(self.selected_range.end);
        }
    }

    /// Extends selection one grapheme to the left.
    pub fn select_left(&mut self) {
        let prev = self.previous_boundary(self.cursor_offset());
        self.select_to(prev);
    }

    /// Extends selection one grapheme to the right.
    pub fn select_right(&mut self) {
        let next = self.next_boundary(self.cursor_offset());
        self.select_to(next);
    }

    /// Selects all content in the buffer.
    pub fn select_all(&mut self) {
        self.move_to(0);
        self.select_to(self.content.len());
    }

    /// Moves cursor to the start of the buffer.
    pub fn home(&mut self) {
        self.move_to(0);
    }

    /// Moves cursor to the end of the buffer.
    pub fn end(&mut self) {
        self.move_to(self.content.len());
    }

    fn filter_inserted(&self, text: &str) -> String {
        if self.numeric_only {
            text.chars().filter(|c| c.is_ascii_digit()).collect()
        } else {
            text.to_string()
        }
    }

    /// Replaces `range_utf16` (or active marked/selected range) with `new_text`.
    pub fn replace_text_in_range_utf16(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
    ) {
        let filtered = self.filter_inserted(new_text);
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());

        let mut updated = String::with_capacity(self.content.len() + filtered.len());
        updated.push_str(&self.content[..range.start]);
        updated.push_str(&filtered);
        updated.push_str(&self.content[range.end..]);
        self.content = updated;

        let new_cursor = range.start + filtered.len();
        self.selected_range = new_cursor..new_cursor;
        self.selection_reversed = false;
        self.marked_range = None;
    }

    /// Replaces `range_utf16` with IME marked text and updates marked/selected ranges.
    pub fn replace_and_mark_text_in_range_utf16(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
    ) {
        let filtered = self.filter_inserted(new_text);
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());

        let mut updated = String::with_capacity(self.content.len() + filtered.len());
        updated.push_str(&self.content[..range.start]);
        updated.push_str(&filtered);
        updated.push_str(&self.content[range.end..]);
        self.content = updated;

        self.marked_range = if filtered.is_empty() {
            None
        } else {
            Some(range.start..range.start + filtered.len())
        };

        let insertion_start_utf16 = self.offset_to_utf16(range.start);
        let inserted_len_utf16 = filtered.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|sel| {
                self.range_from_utf16(
                    &(insertion_start_utf16 + sel.start.min(inserted_len_utf16)
                        ..insertion_start_utf16 + sel.end.min(inserted_len_utf16)),
                )
            })
            .unwrap_or_else(|| range.start + filtered.len()..range.start + filtered.len());
        self.selection_reversed = false;
    }

    /// Deletes the selected range or the grapheme before the cursor. Returns `true` if text changed.
    pub fn backspace(&mut self) -> bool {
        if self.selected_range.is_empty() {
            let cur = self.cursor_offset();
            let prev = self.previous_boundary(cur);
            if cur == prev {
                return false;
            }
            self.select_to(prev);
        }
        self.marked_range = None;
        self.replace_text_in_range_utf16(None, "");
        true
    }

    /// Deletes the selected range or the grapheme after the cursor. Returns `true` if text changed.
    pub fn delete(&mut self) -> bool {
        if self.selected_range.is_empty() {
            let cur = self.cursor_offset();
            let next = self.next_boundary(cur);
            if cur == next {
                return false;
            }
            self.select_to(next);
        }
        self.marked_range = None;
        self.replace_text_in_range_utf16(None, "");
        true
    }
}

/// Converts a normalized track ratio (`0.0..=1.0`) to a snapped value in `min..=max`.
pub fn slider_ratio_to_value(ratio: f32, min: f32, max: f32, step: f32) -> f32 {
    let clamped_ratio = ratio.clamp(0.0, 1.0);
    let raw = min + clamped_ratio * (max - min);
    let snapped = if step > 0.0 {
        ((raw - min) / step).round() * step + min
    } else {
        raw
    };
    snapped.clamp(min, max)
}

/// Converts a value in `min..=max` to a clamped track ratio (`0.0..=1.0`).
pub fn slider_value_to_ratio(value: f32, min: f32, max: f32) -> f32 {
    let span = max - min;
    if span <= f32::EPSILON {
        0.0
    } else {
        ((value - min) / span).clamp(0.0, 1.0)
    }
}

/// Visual emphasis variants for [`studio_button`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Danger,
    Ghost,
}

/// Semantic tones for [`studio_badge`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum BadgeTone {
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
}

/// Option entry for [`studio_segmented`].
#[derive(Debug, Clone)]
pub struct SegmentedOption {
    pub id: SharedString,
    pub label: SharedString,
    pub active: bool,
}

/// Renders a compact horizontal segmented pill control.
pub fn studio_segmented(
    id: impl Into<SharedString>,
    options: Vec<SegmentedOption>,
    disabled: bool,
    colors: &ThemeColors,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let seg_id: SharedString = id.into();
    let on_select: Rc<dyn Fn(usize, &mut Window, &mut App)> = Rc::new(on_select);
    let container_bg = colors.surface_bg;
    let border_col = colors.border;
    let active_bg = colors.accent;
    let active_fg = colors.accent_text;
    let inactive_fg = colors.text_secondary;
    let hover_bg = colors.surface_hover;

    div()
        .id(seg_id.clone())
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(3.0))
        .p(px(3.0))
        .rounded_xl()
        .bg(container_bg)
        .border_1()
        .border_color(border_col)
        .when(disabled, |d| d.opacity(0.5))
        .children(options.into_iter().enumerate().map(|(idx, opt)| {
            let cb = Rc::clone(&on_select);
            let opt_id = opt.id.clone();
            let mut btn = div()
                .id(opt_id.clone())
                .px_3()
                .py_1p5()
                .rounded_xl()
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(opt.label);

            if opt.active {
                btn = btn.bg(active_bg).text_color(active_fg).shadow_sm();
            } else {
                btn = btn.text_color(inactive_fg);
            }

            let interactive_btn = if disabled {
                btn.cursor_default()
            } else {
                btn.cursor_pointer()
                    .when(!opt.active, |d| d.hover(move |s| s.bg(hover_bg)))
                    .on_click(move |_, window, cx| cb(idx, window, cx))
            };

            if opt.active {
                interactive_btn
                    .with_animation(
                        ElementId::Name(format!("seg-active-{seg_id}-{opt_id}").into()),
                        Animation::new(Duration::from_millis(160)).with_easing(ease_out_quint()),
                        |el, delta| el.opacity(0.65 + 0.35 * delta),
                    )
                    .into_any_element()
            } else {
                interactive_btn.into_any_element()
            }
        }))
        .into_any_element()
}

/// Renders a Studio-styled interactive button.
pub fn studio_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    disabled: bool,
    colors: &ThemeColors,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let id: SharedString = id.into();
    let label: SharedString = label.into();

    let (bg, hover_bg, active_bg, fg, border_col, hover_border) = match variant {
        ButtonVariant::Primary => (
            colors.accent,
            colors.accent_hover,
            colors.accent_pressed,
            colors.accent_text,
            colors.accent,
            colors.accent_highlight,
        ),
        ButtonVariant::Secondary => (
            colors.surface_bg,
            colors.surface_hover,
            colors.surface_active,
            colors.text_primary,
            colors.border,
            colors.border_strong,
        ),
        ButtonVariant::Danger => (
            colors.danger,
            colors.danger,
            colors.danger,
            colors.accent_text,
            colors.danger,
            colors.danger,
        ),
        ButtonVariant::Ghost => (
            colors.sidebar_bg,
            colors.surface_bg,
            colors.surface_hover,
            colors.text_secondary,
            colors.border,
            colors.border_strong,
        ),
    };

    let mut el = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .px_4()
        .py_2()
        .rounded_xl()
        .border_1()
        .border_color(border_col)
        .bg(bg)
        .text_sm()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(fg)
        .child(label);

    if matches!(variant, ButtonVariant::Primary) && !disabled {
        el = el.shadow_sm();
    }

    if disabled {
        el = el.opacity(0.45).cursor_default();
    } else {
        el = el
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg).border_color(hover_border))
            .active(move |s| s.bg(active_bg))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                on_click(window, cx);
            });
    }

    el.into_any_element()
}

/// Renders a Studio pill switch with label and optional secondary description.
pub fn studio_toggle(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    description: Option<SharedString>,
    checked: bool,
    disabled: bool,
    colors: &ThemeColors,
    on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let id: SharedString = id.into();
    let label: SharedString = label.into();

    let track_bg = if checked {
        colors.accent_highlight
    } else {
        colors.surface_active
    };
    let thumb_bg = colors.accent_text;
    let thumb_anim_id = ElementId::Name(format!("toggle-thumb-{id}-{checked}").into());

    let thumb = div()
        .size(px(18.0))
        .rounded_full()
        .bg(thumb_bg)
        .shadow_sm()
        .with_animation(
            thumb_anim_id,
            Animation::new(Duration::from_millis(160)).with_easing(ease_in_out),
            move |el, delta| {
                let offset = if checked {
                    delta * 18.0
                } else {
                    (1.0 - delta) * 18.0
                };
                el.ml(px(offset))
            },
        );

    let mut switch = div()
        .w(px(42.0))
        .h(px(24.0))
        .p(px(2.0))
        .rounded_full()
        .flex()
        .items_center()
        .flex_none()
        .bg(track_bg)
        .border_1()
        .border_color(if checked {
            colors.accent_highlight
        } else {
            colors.border_strong
        })
        .child(thumb);

    if disabled {
        switch = switch.opacity(0.45);
    }

    let hover_bg = colors.surface_hover;
    let mut row = div()
        .id(id)
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .w_full()
        .px_1p5()
        .py_1p5()
        .rounded_xl()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .min_w_0()
                        .whitespace_normal()
                        .text_sm()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(colors.text_primary)
                        .child(label),
                )
                .when_some(description, |col, desc| {
                    col.child(
                        div()
                            .min_w_0()
                            .whitespace_normal()
                            .text_xs()
                            .text_color(colors.text_secondary)
                            .child(desc),
                    )
                }),
        )
        .child(switch);

    if disabled {
        row = row.opacity(0.55).cursor_default();
    } else {
        row = row
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .on_click(move |_, window, cx| on_toggle(!checked, window, cx));
    }

    row.into_any_element()
}

/// Renders a compact pill badge using Studio semantic tones.
pub fn studio_badge(
    label: impl Into<SharedString>,
    tone: BadgeTone,
    colors: &ThemeColors,
) -> AnyElement {
    let label: SharedString = label.into();
    let (bg, fg, border) = match tone {
        BadgeTone::Neutral => (colors.surface_bg, colors.text_secondary, colors.border),
        BadgeTone::Accent => (
            colors.accent_soft,
            colors.accent_highlight,
            colors.accent_highlight,
        ),
        BadgeTone::Success => (colors.success_bg, colors.success, colors.success),
        BadgeTone::Warning => (colors.warning_bg, colors.warning, colors.warning),
        BadgeTone::Danger => (colors.danger_bg, colors.danger, colors.danger),
    };

    div()
        .px_2p5()
        .py(px(3.0))
        .rounded_full()
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_xs()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(fg)
        .child(label)
        .into_any_element()
}

/// Renders an interactive Studio slider track with click and drag support.
#[allow(clippy::too_many_arguments)]
pub fn studio_slider(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    value: f32,
    min: f32,
    max: f32,
    step: f32,
    value_text: impl Into<SharedString>,
    disabled: bool,
    colors: &ThemeColors,
    on_change: impl Fn(f32, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let id: SharedString = id.into();
    let label: SharedString = label.into();
    let value_text: SharedString = value_text.into();
    let ratio = slider_value_to_ratio(value, min, max);

    let track_bg = colors.surface_active;
    let fill_bg = if disabled {
        colors.text_muted
    } else {
        colors.accent_highlight
    };
    let thumb_bg = colors.accent_text;
    let thumb_border = if disabled {
        colors.border_strong
    } else {
        colors.accent_highlight
    };
    let on_change: Rc<dyn Fn(f32, &mut Window, &mut App)> = Rc::new(on_change);

    let slider_canvas = canvas(
        move |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, _| {
            let track_height = px(6.0);
            let track_y = bounds.center().y - track_height / 2.0;
            let track_bounds = Bounds::new(
                point(bounds.left(), track_y),
                size(bounds.size.width, track_height),
            );
            window.paint_quad(
                fill(track_bounds, track_bg).corner_radii(gpui::Corners::all(px(3.0))),
            );

            let filled_width = bounds.size.width * ratio;
            if filled_width > px(0.0) {
                let fill_bounds = Bounds::new(
                    point(bounds.left(), track_y),
                    size(filled_width, track_height),
                );
                window.paint_quad(
                    fill(fill_bounds, fill_bg).corner_radii(gpui::Corners::all(px(3.0))),
                );
            }

            let thumb_size = px(16.0);
            let thumb_center_x =
                (bounds.left() + filled_width).clamp(bounds.left() + thumb_size / 2.0, bounds.right() - thumb_size / 2.0);
            let thumb_bounds = Bounds::new(
                point(thumb_center_x - thumb_size / 2.0, bounds.center().y - thumb_size / 2.0),
                size(thumb_size, thumb_size),
            );
            let mut thumb_quad = fill(thumb_bounds, thumb_bg);
            thumb_quad.corner_radii = gpui::Corners::all(px(8.0));
            thumb_quad.border_widths = gpui::Edges::all(px(2.0));
            thumb_quad.border_color = thumb_border.into();
            window.paint_quad(thumb_quad);

            if !disabled && bounds.size.width > px(1.0) {
                let on_down = Rc::clone(&on_change);
                let hb_down = hitbox.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble
                        && event.button == MouseButton::Left
                        && hb_down.is_hovered(window)
                    {
                        let r = (event.position.x - bounds.left()) / bounds.size.width;
                        let next = slider_ratio_to_value(r, min, max, step);
                        on_down(next, window, cx);
                    }
                });

                let on_move = Rc::clone(&on_change);
                let hb_move = hitbox;
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble
                        && event.pressed_button == Some(MouseButton::Left)
                        && hb_move.is_hovered(window)
                    {
                        let r = (event.position.x - bounds.left()) / bounds.size.width;
                        let next = slider_ratio_to_value(r, min, max, step);
                        on_move(next, window, cx);
                    }
                });
            }
        },
    )
    .w_full()
    .h(px(22.0));

    div()
        .id(id)
        .flex()
        .flex_col()
        .gap_1()
        .w_full()
        .when(disabled, |d| d.opacity(0.55))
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
                        .text_sm()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(colors.text_primary)
                        .child(label),
                )
                .child(studio_badge(value_text, BadgeTone::Accent, colors)),
        )
        .child(slider_canvas)
        .into_any_element()
}

/// Renders an in-app toast notification banner with dismissal control.
pub fn toast_banner(
    toast: &ToastMessage,
    colors: &ThemeColors,
    on_dismiss: impl Fn(u64, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let (accent_col, badge_label) = match toast.kind {
        ToastKind::Info => (colors.accent_highlight, "INFO"),
        ToastKind::Success => (colors.success, "DONE"),
        ToastKind::Warning => (colors.warning, "WARN"),
        ToastKind::Error => (colors.danger, "ERROR"),
    };
    let toast_id = toast.id;

    div()
        .id(SharedString::from(format!("toast-{toast_id}")))
        .flex()
        .items_start()
        .justify_between()
        .gap_3()
        .w(px(360.0))
        .p_4()
        .rounded_xl()
        .bg(colors.modal_bg)
        .border_1()
        .border_color(accent_col)
        .shadow_lg()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .px_2()
                                .py(px(2.0))
                                .rounded_full()
                                .bg(accent_col)
                                .text_xs()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(colors.accent_text)
                                .child(badge_label),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .whitespace_normal()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(colors.text_primary)
                                .child(toast.title.clone()),
                        ),
                )
                .child(
                    div()
                        .min_w_0()
                        .whitespace_normal()
                        .text_xs()
                        .text_color(colors.text_secondary)
                        .child(toast.body.clone()),
                ),
        )
        .child(
            div()
                .id(SharedString::from(format!("toast-dismiss-{toast_id}")))
                .px_2()
                .py(px(2.0))
                .rounded_xl()
                .cursor_pointer()
                .text_xs()
                .text_color(colors.text_secondary)
                .hover(|s| s.bg(colors.surface_hover))
                .child("×")
                .on_click(move |_, window, cx| on_dismiss(toast_id, window, cx)),
        )
        .with_animation(
            ElementId::Name(format!("toast-enter-{toast_id}").into()),
            Animation::new(Duration::from_millis(220)).with_easing(ease_out_quint()),
            |el, delta| el.opacity(delta).mr(px((1.0 - delta) * 16.0)),
        )
        .into_any_element()
}

/// Interactive single-line GPUI text field implementing [`EntityInputHandler`].
pub struct StudioTextInput {
    pub focus_handle: FocusHandle,
    pub buffer: TextInputBuffer,
    pub placeholder: SharedString,
    last_layout: Option<ShapedLine>,
    last_bounds: Option<Bounds<Pixels>>,
    is_selecting: bool,
    on_change: Option<Box<dyn Fn(&str, &mut Window, &mut App) + 'static>>,
}

impl StudioTextInput {
    /// Creates a new [`StudioTextInput`] entity state.
    pub fn new(
        cx: &mut Context<Self>,
        initial: impl Into<String>,
        placeholder: impl Into<SharedString>,
        numeric_only: bool,
    ) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            buffer: TextInputBuffer::new(initial, numeric_only),
            placeholder: placeholder.into(),
            last_layout: None,
            last_bounds: None,
            is_selecting: false,
            on_change: None,
        }
    }

    /// Attaches a change callback invoked whenever user edits mutate the text content.
    #[allow(dead_code)]
    pub fn with_on_change(
        mut self,
        on_change: impl Fn(&str, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Box::new(on_change));
        self
    }

    /// Returns the current text content.
    #[allow(dead_code)]
    pub fn text(&self) -> &str {
        &self.buffer.content
    }

    /// Programmatically updates text content without firing `on_change`.
    #[allow(dead_code)]
    pub fn set_text(&mut self, text: impl Into<String>, window: &Window, cx: &mut Context<Self>) {
        self.buffer.set_text(text);
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn emit_change(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(cb) = &self.on_change {
            cb(&self.buffer.content, window, cx);
        }
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.move_left();
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.move_right();
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.select_left();
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.select_right();
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.select_all();
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.home();
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.end();
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if !self.buffer.backspace() {
            window.play_system_bell();
            return;
        }
        window.notify_text_input_changed(&self.focus_handle);
        self.emit_change(window, cx);
        cx.notify();
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if !self.buffer.delete() {
            window.play_system_bell();
            return;
        }
        window.notify_text_input_changed(&self.focus_handle);
        self.emit_change(window, cx);
        cx.notify();
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.replace_text_in_range(None, &text.replace(['\r', '\n'], " "), window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.buffer.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.buffer.content[self.buffer.selected_range.clone()].to_string(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.buffer.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.buffer.content[self.buffer.selected_range.clone()].to_string(),
            ));
            self.replace_text_in_range(None, "", window, cx);
        }
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        if self.buffer.content.is_empty() {
            return 0;
        }
        let (Some(bounds), Some(line)) = (self.last_bounds.as_ref(), self.last_layout.as_ref())
        else {
            return 0;
        };
        if position.y < bounds.top() {
            return 0;
        }
        if position.y > bounds.bottom() {
            return self.buffer.content.len();
        }
        line.closest_index_for_x(position.x - bounds.left())
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.is_selecting = true;
        window.focus(&self.focus_handle, cx);
        window.request_virtual_keyboard();

        let idx = self.index_for_mouse_position(event.position);
        if event.modifiers.shift {
            self.buffer.select_to(idx);
        } else {
            self.buffer.move_to(idx);
        }
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_selecting {
            let idx = self.index_for_mouse_position(event.position);
            self.buffer.select_to(idx);
            window.notify_text_selection_changed(&self.focus_handle);
            cx.notify();
        }
    }
}

impl Focusable for StudioTextInput {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EntityInputHandler for StudioTextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.buffer.range_from_utf16(&range_utf16);
        actual_range.replace(self.buffer.range_to_utf16(&range));
        Some(self.buffer.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.buffer.range_to_utf16(&self.buffer.selected_range),
            reversed: self.buffer.selection_reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buffer.selected_range = self.buffer.range_from_utf16(&range_utf16);
        self.buffer.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        Some(self.buffer.content.encode_utf16().count())
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.buffer
            .marked_range
            .as_ref()
            .map(|r| self.buffer.range_to_utf16(r))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buffer.replace_text_in_range_utf16(range_utf16, new_text);
        window.notify_text_input_changed(&self.focus_handle);
        self.emit_change(window, cx);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buffer.replace_and_mark_text_in_range_utf16(
            range_utf16,
            new_text,
            new_selected_range_utf16,
        );
        window.notify_text_input_changed(&self.focus_handle);
        self.emit_change(window, cx);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let last_layout = self.last_layout.as_ref()?;
        if last_layout.text != self.buffer.content {
            return None;
        }
        let range = self.buffer.range_from_utf16(&range_utf16);
        Some(Bounds::from_corners(
            point(
                bounds.left() + last_layout.x_for_index(range.start),
                bounds.top(),
            ),
            point(
                bounds.left() + last_layout.x_for_index(range.end),
                bounds.bottom(),
            ),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range_utf16, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let line_point = self.last_bounds?.localize(&point)?;
        let last_layout = self.last_layout.as_ref()?;
        if last_layout.text != self.buffer.content {
            return None;
        }
        let utf8_idx = last_layout.closest_index_for_x(line_point.x);
        Some(self.buffer.offset_to_utf16(utf8_idx))
    }
}

struct StudioTextElement {
    input: Entity<StudioTextInput>,
}

struct StudioTextPrepaint {
    line: Option<ShapedLine>,
    cursor: Option<PaintQuad>,
    selection: Option<PaintQuad>,
}

impl Element for StudioTextElement {
    type RequestLayoutState = ();
    type PrepaintState = StudioTextPrepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let theme = cx.global::<StudioTheme>().colors;
        let input = self.input.read(cx);
        let content: SharedString = input.buffer.content.clone().into();
        let selected_range = input.buffer.selected_range.clone();
        let marked_range = input.buffer.marked_range.clone();
        let cursor = input.buffer.cursor_offset();
        let style = window.text_style();

        let (display_text, text_color) = if content.is_empty() {
            (input.placeholder.clone(), theme.text_muted.into())
        } else {
            (content.clone(), theme.text_primary.into())
        };

        let run = TextRun {
            len: display_text.len(),
            font: style.font(),
            color: text_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = if let Some(marked) = marked_range.as_ref().filter(|_| !content.is_empty()) {
            vec![
                TextRun {
                    len: marked.start,
                    ..run.clone()
                },
                TextRun {
                    len: marked.end.saturating_sub(marked.start),
                    underline: Some(UnderlineStyle {
                        color: Some(run.color),
                        thickness: px(1.0),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun {
                    len: display_text.len().saturating_sub(marked.end),
                    ..run
                },
            ]
            .into_iter()
            .filter(|r| r.len > 0)
            .collect()
        } else {
            vec![run]
        };

        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window
            .text_system()
            .shape_line(display_text, font_size, &runs, None);

        let (selection, cursor_quad) = if content.is_empty() {
            (
                None,
                Some(fill(
                    Bounds::new(
                        point(bounds.left(), bounds.top() + px(1.0)),
                        size(px(1.5), (bounds.bottom() - bounds.top() - px(2.0)).max(px(10.0))),
                    ),
                    theme.accent_highlight,
                )),
            )
        } else if selected_range.is_empty() {
            let cursor_x = line.x_for_index(cursor);
            (
                None,
                Some(fill(
                    Bounds::new(
                        point(bounds.left() + cursor_x, bounds.top() + px(1.0)),
                        size(px(1.5), (bounds.bottom() - bounds.top() - px(2.0)).max(px(10.0))),
                    ),
                    theme.accent_highlight,
                )),
            )
        } else {
            (
                Some(fill(
                    Bounds::from_corners(
                        point(
                            bounds.left() + line.x_for_index(selected_range.start),
                            bounds.top(),
                        ),
                        point(
                            bounds.left() + line.x_for_index(selected_range.end),
                            bounds.bottom(),
                        ),
                    ),
                    theme.accent_soft,
                )),
                None,
            )
        };

        StudioTextPrepaint {
            line: Some(line),
            cursor: cursor_quad,
            selection,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        if let Some(selection) = prepaint.selection.take() {
            window.paint_quad(selection);
        }
        if let Some(line) = prepaint.line.take() {
            let _ = line.paint(
                bounds.origin,
                window.line_height(),
                gpui::TextAlign::Left,
                None,
                window,
                cx,
            );
            self.input.update(cx, |input, _| {
                input.last_layout = Some(line);
                input.last_bounds = Some(bounds);
            });
        }
        if focus_handle.is_focused(window) {
            if let Some(cursor) = prepaint.cursor.take() {
                window.paint_quad(cursor);
            }
        }
    }
}

impl Render for StudioTextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.global::<StudioTheme>().colors;
        let is_focused = self.focus_handle.is_focused(window);

        div()
            .flex()
            .items_center()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .key_context("StudioTextInput")
            .track_focus(&self.focus_handle)
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .px_3p5()
            .py_2()
            .rounded_xl()
            .bg(colors.input_bg)
            .border_1()
            .border_color(if is_focused {
                colors.accent_highlight
            } else {
                colors.border
            })
            .text_sm()
            .line_height(px(20.0))
            .child(StudioTextElement { input: cx.entity() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_text_input_buffer_editing_cursor_and_utf16() {
        let mut buf = TextInputBuffer::new("A🙂漢", false);
        assert_eq!(buf.offset_to_utf16(buf.content.len()), 4);
        assert_eq!(buf.offset_from_utf16(3), 5);

        buf.move_left();
        buf.replace_text_in_range_utf16(None, "!");
        assert_eq!(buf.content, "A🙂!漢");

        assert!(buf.backspace());
        assert_eq!(buf.content, "A🙂漢");

        buf.home();
        assert!(buf.delete());
        assert_eq!(buf.content, "🙂漢");

        buf.replace_and_mark_text_in_range_utf16(Some(0..2), "é🙂", Some(1..3));
        assert_eq!(buf.content, "é🙂漢");
        assert_eq!(buf.marked_range, Some(0..6));
        assert_eq!(buf.selected_range, 2..6);

        buf.select_all();
        assert!(buf.delete());
        assert_eq!(buf.content, "");
        assert!(!buf.backspace());
        assert!(!buf.delete());

        buf.set_text("hello");
        assert_eq!(buf.content, "hello");
        assert_eq!(buf.cursor_offset(), 5);

        let mut num = TextInputBuffer::new("abc12", true);
        assert_eq!(num.content, "12");
        num.replace_text_in_range_utf16(None, "19a20b");
        assert_eq!(num.content, "121920");
    }

    #[test]
    fn test_slider_value_mapping_and_clamping() {
        assert!((slider_ratio_to_value(0.5, 1.0, 16.0, 1.0) - 9.0).abs() < 0.01);
        assert!((slider_ratio_to_value(-1.0, 1.0, 16.0, 1.0) - 1.0).abs() < 0.01);
        assert!((slider_ratio_to_value(2.0, 1.0, 16.0, 1.0) - 16.0).abs() < 0.01);
        assert!((slider_value_to_ratio(50.0, 0.0, 100.0) - 0.5).abs() < 0.001);
        assert!((slider_value_to_ratio(150.0, 0.0, 100.0) - 1.0).abs() < 0.001);
        assert!((slider_value_to_ratio(5.0, 5.0, 5.0) - 0.0).abs() < 0.001);
    }
}
