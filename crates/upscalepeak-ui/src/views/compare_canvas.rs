use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Bounds, ContentMask, Context, Corners, Edges, Entity, ImgResourceLoader, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, RenderImage, Resource,
    ScrollDelta, ScrollEvent, ShapedLine, SharedString, TextAlign, TextRun, Window, canvas, div,
    fill, point, prelude::*, px, size,
};

use crate::state::{UpscalePeakState, ViewMode};
use crate::theme::{StudioTheme, ThemeColors};

/// Default square pane edge length (in logical pixels) for each half of the 4x lens loupe.
pub const DEFAULT_LENS_PANE_SIZE: f32 = 192.0;
/// Magnification factor applied inside the dual-pane lens loupe.
pub const DEFAULT_LENS_ZOOM: f32 = 4.0;
/// Minimum and maximum comparison canvas zoom factors (`100%` to `1000%`).
pub const MIN_ZOOM: f32 = 1.0;
pub const MAX_ZOOM: f32 = 10.0;

/// Pure geometric and coordinate math for comparison slider, zoom/pan, and 4x lens loupe.
pub mod compare_math {
    use super::{MAX_ZOOM, MIN_ZOOM};

    /// Axis-aligned rectangle in logical pixels (`f32`).
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct RectF {
        pub x: f32,
        pub y: f32,
        pub width: f32,
        pub height: f32,
    }

    impl RectF {
        /// Right edge (`x + width`).
        pub fn right(self) -> f32 {
            self.x + self.width
        }

        /// Bottom edge (`y + height`).
        pub fn bottom(self) -> f32 {
            self.y + self.height
        }

        /// Center point of the rectangle.
        pub fn center(self) -> PointF {
            PointF {
                x: self.x + self.width * 0.5,
                y: self.y + self.height * 0.5,
            }
        }
    }

    /// 2D point in logical pixels (`f32`).
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct PointF {
        pub x: f32,
        pub y: f32,
    }

    /// Source UV crop and aligned magnified image rectangle for one 4x lens loupe pane.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct LensSourceRegion {
        pub norm_x: f32,
        pub norm_y: f32,
        pub u_min: f32,
        pub v_min: f32,
        pub u_max: f32,
        pub v_max: f32,
        pub image_rect: RectF,
    }

    /// Floating dual-pane loupe geometry clamped inside the workspace container.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct LoupePlacement {
        pub outer_rect: RectF,
        pub left_pane: RectF,
        pub right_pane: RectF,
    }

    /// Fits an image of size `(img_w, img_h)` inside `container` preserving aspect ratio (`ObjectFit::Contain`).
    pub fn compute_contain_rect(container: RectF, img_w: f32, img_h: f32) -> RectF {
        let cw = container.width.max(0.0);
        let ch = container.height.max(0.0);
        if cw <= 0.0 || ch <= 0.0 || img_w <= 0.0 || img_h <= 0.0 {
            return RectF {
                x: container.x,
                y: container.y,
                width: cw,
                height: ch,
            };
        }

        let scale = (cw / img_w).min(ch / img_h);
        let width = img_w * scale;
        let height = img_h * scale;
        RectF {
            x: container.x + (cw - width) * 0.5,
            y: container.y + (ch - height) * 0.5,
            width,
            height,
        }
    }

    /// Clamps `zoom` to `[1.0, 10.0]` and `(pan_x, pan_y)` so the scaled image stays within viewport bounds.
    pub fn clamp_zoom_and_pan(
        contain_rect: RectF,
        container: RectF,
        zoom: f32,
        pan_x: f32,
        pan_y: f32,
    ) -> (f32, f32, f32) {
        let clamped_zoom = if zoom.is_finite() {
            zoom.clamp(MIN_ZOOM, MAX_ZOOM)
        } else {
            MIN_ZOOM
        };

        let scaled_w = contain_rect.width.max(0.0) * clamped_zoom;
        let scaled_h = contain_rect.height.max(0.0) * clamped_zoom;
        let max_pan_x = ((scaled_w - container.width.max(0.0)) * 0.5).max(0.0);
        let max_pan_y = ((scaled_h - container.height.max(0.0)) * 0.5).max(0.0);

        let safe_px = if pan_x.is_finite() {
            pan_x.clamp(-max_pan_x, max_pan_x)
        } else {
            0.0
        };
        let safe_py = if pan_y.is_finite() {
            pan_y.clamp(-max_pan_y, max_pan_y)
        } else {
            0.0
        };
        (clamped_zoom, safe_px, safe_py)
    }

    /// Computes the zoomed and panned image rectangle from `contain_rect`.
    pub fn compute_zoomed_rect(
        contain_rect: RectF,
        container: RectF,
        zoom: f32,
        pan_x: f32,
        pan_y: f32,
    ) -> RectF {
        let (z, px, py) = clamp_zoom_and_pan(contain_rect, container, zoom, pan_x, pan_y);
        let width = contain_rect.width.max(0.0) * z;
        let height = contain_rect.height.max(0.0) * z;
        let center = contain_rect.center();
        RectF {
            x: center.x + px - width * 0.5,
            y: center.y + py - height * 0.5,
            width,
            height,
        }
    }

    /// Computes the horizontal split divider X coordinate clamped within `[bounds_left, bounds_left + bounds_width]`.
    pub fn compute_split_x(bounds_left: f32, bounds_width: f32, split_ratio: f32) -> f32 {
        let ratio = if split_ratio.is_finite() {
            split_ratio.clamp(0.0, 1.0)
        } else {
            0.5
        };
        bounds_left + bounds_width.max(0.0) * ratio
    }

    /// Computes a floating dual-pane loupe (`Original` left, `UpscalePeak AI` right) clamped inside `container`.
    pub fn compute_loupe_placement(
        container: RectF,
        cursor: PointF,
        pane_size: f32,
        cursor_offset: f32,
    ) -> LoupePlacement {
        let divider_gap = 2.0_f32;
        let header_height = 24.0_f32;
        let padding = 8.0_f32;

        let max_pane_w = ((container.width - padding * 2.0 - divider_gap) * 0.5).max(32.0);
        let max_pane_h = (container.height - padding * 2.0 - header_height).max(32.0);
        let pane_w = pane_size.min(max_pane_w);
        let pane_h = pane_size.min(max_pane_h);

        let outer_w = pane_w * 2.0 + divider_gap;
        let outer_h = pane_h + header_height;

        let mut x = cursor.x + cursor_offset;
        if x + outer_w + padding > container.right() {
            x = cursor.x - cursor_offset - outer_w;
        }
        let mut y = cursor.y + cursor_offset;
        if y + outer_h + padding > container.bottom() {
            y = cursor.y - cursor_offset - outer_h;
        }

        let min_x = container.x + padding;
        let max_x = (container.right() - outer_w - padding).max(min_x);
        let min_y = container.y + padding;
        let max_y = (container.bottom() - outer_h - padding).max(min_y);

        x = x.clamp(min_x, max_x);
        y = y.clamp(min_y, max_y);

        let outer_rect = RectF {
            x,
            y,
            width: outer_w,
            height: outer_h,
        };
        let left_pane = RectF {
            x,
            y: y + header_height,
            width: pane_w,
            height: pane_h,
        };
        let right_pane = RectF {
            x: x + pane_w + divider_gap,
            y: y + header_height,
            width: pane_w,
            height: pane_h,
        };

        LoupePlacement {
            outer_rect,
            left_pane,
            right_pane,
        }
    }

    /// Computes normalized UV crop and magnified `image_rect` for a loupe pane centered on `cursor`.
    pub fn compute_lens_source_region(
        contain_rect: RectF,
        cursor: PointF,
        pane_rect: RectF,
        lens_zoom: f32,
    ) -> LensSourceRegion {
        let zoom = if lens_zoom.is_finite() {
            lens_zoom.max(1.0)
        } else {
            4.0
        };
        let cw = contain_rect.width.max(1.0);
        let ch = contain_rect.height.max(1.0);
        let norm_x = ((cursor.x - contain_rect.x) / cw).clamp(0.0, 1.0);
        let norm_y = ((cursor.y - contain_rect.y) / ch).clamp(0.0, 1.0);

        let mag_w = cw * zoom;
        let mag_h = ch * zoom;
        let pane_center = pane_rect.center();

        let image_rect = RectF {
            x: pane_center.x - norm_x * mag_w,
            y: pane_center.y - norm_y * mag_h,
            width: mag_w,
            height: mag_h,
        };

        let u_min = ((pane_rect.x - image_rect.x) / mag_w).clamp(0.0, 1.0);
        let v_min = ((pane_rect.y - image_rect.y) / mag_h).clamp(0.0, 1.0);
        let u_max = ((pane_rect.right() - image_rect.x) / mag_w).clamp(u_min, 1.0);
        let v_max = ((pane_rect.bottom() - image_rect.y) / mag_h).clamp(v_min, 1.0);

        LensSourceRegion {
            norm_x,
            norm_y,
            u_min,
            v_min,
            u_max,
            v_max,
            image_rect,
        }
    }
}

use compare_math::{
    PointF, RectF, clamp_zoom_and_pan, compute_contain_rect, compute_lens_source_region,
    compute_loupe_placement, compute_split_x, compute_zoomed_rect,
};

#[derive(Debug, Clone, Copy)]
enum DragMode {
    Divider,
    Pan { last_pos: Point<Pixels> },
}

#[derive(Debug, Clone, Copy, Default)]
struct CanvasLayoutSnapshot {
    bounds: Option<Bounds<Pixels>>,
    contain_rect: Option<RectF>,
}

fn rect_to_bounds(rect: RectF) -> Bounds<Pixels> {
    Bounds::new(
        point(px(rect.x), px(rect.y)),
        size(px(rect.width.max(0.0)), px(rect.height.max(0.0))),
    )
}

fn bounds_to_rect(bounds: Bounds<Pixels>) -> RectF {
    RectF {
        x: f32::from(bounds.origin.x),
        y: f32::from(bounds.origin.y),
        width: f32::from(bounds.size.width),
        height: f32::from(bounds.size.height),
    }
}

/// Returns `true` only when scroll-wheel zooming on [`CompareCanvas`] is permitted.
pub fn should_allow_canvas_scroll_zoom(
    view_mode: ViewMode,
    model_picker_open: bool,
    progress_active: bool,
) -> bool {
    view_mode == ViewMode::Slider && !model_picker_open && !progress_active
}

/// Asset loading state for the before/after comparison pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComparisonAssetStatus {
    Loading,
    Ready,
    Error(String),
}

/// Evaluates asset load completion or failure for original and upscaled images.
pub fn evaluate_comparison_asset_status(
    orig_loaded: Option<std::result::Result<(), String>>,
    up_loaded: Option<std::result::Result<(), String>>,
) -> ComparisonAssetStatus {
    if let Some(Err(err)) = orig_loaded {
        return ComparisonAssetStatus::Error(format!("Failed to load original image: {err}"));
    }
    if let Some(Err(err)) = up_loaded {
        return ComparisonAssetStatus::Error(format!("Failed to load upscaled image: {err}"));
    }
    if orig_loaded.is_some() && up_loaded.is_some() {
        ComparisonAssetStatus::Ready
    } else {
        ComparisonAssetStatus::Loading
    }
}

/// Computes the left X coordinate for a right-aligned corner pill based on measured `pill_width`.
pub fn compute_right_pill_x(
    bounds_left: f32,
    bounds_right: f32,
    pill_width: f32,
    margin_right: f32,
) -> f32 {
    (bounds_right - margin_right - pill_width).max(bounds_left + 12.0)
}

fn shape_badge_pill(text: &str, fg: gpui::Rgba, window: &mut Window) -> (ShapedLine, Pixels, Pixels) {
    let style = window.text_style();
    let font_size = px(11.0);
    let label: SharedString = text.to_string().into();
    let run = TextRun {
        len: label.len(),
        font: style.font(),
        color: fg.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(label, font_size, &[run], None);
    let pad_x = px(10.0);
    let pad_y = px(4.0);
    let pill_w = line.width + pad_x * 2.0;
    let line_h = px(16.0);
    let pill_h = line_h + pad_y * 2.0;
    (line, pill_w, pill_h)
}

fn paint_shaped_badge(
    line: &ShapedLine,
    pill_w: Pixels,
    pill_h: Pixels,
    origin: Point<Pixels>,
    bg: gpui::Rgba,
    border: gpui::Rgba,
    window: &mut Window,
    cx: &mut App,
) {
    let pad_x = px(10.0);
    let pad_y = px(4.0);
    let line_h = px(16.0);

    let mut quad = fill(Bounds::new(origin, size(pill_w, pill_h)), bg);
    quad.corner_radii = Corners::all(px(12.0));
    quad.border_widths = Edges::all(px(1.0));
    quad.border_color = border.into();
    window.paint_quad(quad);

    let _ = line.paint(
        point(origin.x + pad_x, origin.y + pad_y),
        line_h,
        TextAlign::Left,
        None,
        window,
        cx,
    );
}

fn paint_badge_label(
    text: &str,
    origin: Point<Pixels>,
    bg: gpui::Rgba,
    fg: gpui::Rgba,
    border: gpui::Rgba,
    window: &mut Window,
    cx: &mut App,
) {
    let (line, pill_w, pill_h) = shape_badge_pill(text, fg, window);
    paint_shaped_badge(&line, pill_w, pill_h, origin, bg, border, window, cx);
}

fn paint_right_aligned_badge_label(
    text: &str,
    bounds_left: Pixels,
    bounds_right: Pixels,
    top: Pixels,
    bg: gpui::Rgba,
    fg: gpui::Rgba,
    border: gpui::Rgba,
    window: &mut Window,
    cx: &mut App,
) {
    let (line, pill_w, pill_h) = shape_badge_pill(text, fg, window);
    let x = px(compute_right_pill_x(
        f32::from(bounds_left),
        f32::from(bounds_right),
        f32::from(pill_w),
        12.0,
    ));
    paint_shaped_badge(&line, pill_w, pill_h, point(x, top), bg, border, window, cx);
}

fn paint_loupe_header_label(
    text: &str,
    rect: RectF,
    fg: gpui::Rgba,
    window: &mut Window,
    cx: &mut App,
) {
    let style = window.text_style();
    let font_size = px(11.0);
    let label: SharedString = text.to_string().into();
    let run = TextRun {
        len: label.len(),
        font: style.font(),
        color: fg.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(label, font_size, &[run], None);
    let line_h = px(16.0);
    let text_x = px(rect.x + ((rect.width - f32::from(line.width)) * 0.5).max(4.0));
    let text_y = px(rect.y + 4.0);
    let _ = line.paint(
        point(text_x, text_y),
        line_h,
        TextAlign::Left,
        None,
        window,
        cx,
    );
}

/// GPU-accelerated before/after comparison canvas supporting Slider, 4x Lens, zoom, and pan.
pub struct CompareCanvas {
    state: Entity<UpscalePeakState>,
    split_ratio: f32,
    zoom: f32,
    pan_x: f32,
    pan_y: f32,
    drag_mode: Option<DragMode>,
    cursor_pos: Option<Point<Pixels>>,
    last_pair_key: Option<(PathBuf, PathBuf)>,
    layout_snapshot: Rc<RefCell<CanvasLayoutSnapshot>>,
    loaded_up_image: Rc<RefCell<Option<(PathBuf, Arc<RenderImage>)>>>,
}

impl CompareCanvas {
    /// Creates a new [`CompareCanvas`] bound to [`UpscalePeakState`].
    pub fn new(state: Entity<UpscalePeakState>) -> Self {
        Self {
            state,
            split_ratio: 0.5,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            drag_mode: None,
            cursor_pos: None,
            last_pair_key: None,
            layout_snapshot: Rc::new(RefCell::new(CanvasLayoutSnapshot::default())),
            loaded_up_image: Rc::new(RefCell::new(None)),
        }
    }

    /// Resets zoom (`100%`), pan (`0, 0`), and split divider (`50%`).
    pub fn reset_view(&mut self) {
        self.split_ratio = 0.5;
        self.zoom = 1.0;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        self.drag_mode = None;
    }

    /// Returns the current rounded zoom percentage (`100..=1000`).
    pub fn zoom_percent(&self) -> u32 {
        (self.zoom * 100.0).round() as u32
    }

    /// Returns `true` when zoom, pan, or slider split differs from defaults.
    pub fn is_view_modified(&self) -> bool {
        self.zoom > 1.01
            || self.pan_x.abs() > 0.5
            || self.pan_y.abs() > 0.5
            || (self.split_ratio - 0.5).abs() > 0.01
    }

    fn sync_pair_reset(&mut self, orig: &PathBuf, up: &PathBuf) {
        let key = (orig.clone(), up.clone());
        if self.last_pair_key.as_ref() != Some(&key) {
            self.last_pair_key = Some(key);
            self.reset_view();
            self.cursor_pos = None;
        }
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Left {
            return;
        }
        let view_mode = self.state.read(cx).view_mode;
        if view_mode != ViewMode::Slider {
            return;
        }
        let Some(bounds) = self.layout_snapshot.borrow().bounds else {
            return;
        };
        let container = bounds_to_rect(bounds);
        let split_x = compute_split_x(container.x, container.width, self.split_ratio);
        let mouse_x = f32::from(event.position.x);

        if (mouse_x - split_x).abs() <= 18.0 || self.zoom <= 1.01 {
            self.split_ratio = ((mouse_x - container.x) / container.width.max(1.0)).clamp(0.0, 1.0);
            self.drag_mode = Some(DragMode::Divider);
        } else {
            self.drag_mode = Some(DragMode::Pan {
                last_pos: event.position,
            });
        }
        cx.notify();
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view_mode = self.state.read(cx).view_mode;
        if view_mode == ViewMode::Lens {
            self.cursor_pos = Some(event.position);
            cx.notify();
            return;
        }

        if event.pressed_button != Some(MouseButton::Left) {
            if self.drag_mode.is_some() {
                self.drag_mode = None;
                cx.notify();
            }
            return;
        }

        let snapshot = *self.layout_snapshot.borrow();
        let Some(bounds) = snapshot.bounds else {
            return;
        };
        let container = bounds_to_rect(bounds);

        match self.drag_mode {
            Some(DragMode::Divider) => {
                let mouse_x = f32::from(event.position.x);
                self.split_ratio =
                    ((mouse_x - container.x) / container.width.max(1.0)).clamp(0.0, 1.0);
                cx.notify();
            }
            Some(DragMode::Pan { last_pos }) => {
                let dx = f32::from(event.position.x - last_pos.x);
                let dy = f32::from(event.position.y - last_pos.y);
                let contain = snapshot.contain_rect.unwrap_or(container);
                let (z, px_val, py_val) =
                    clamp_zoom_and_pan(contain, container, self.zoom, self.pan_x + dx, self.pan_y + dy);
                self.zoom = z;
                self.pan_x = px_val;
                self.pan_y = py_val;
                self.drag_mode = Some(DragMode::Pan {
                    last_pos: event.position,
                });
                cx.notify();
            }
            None => {}
        }
    }

    fn on_mouse_up(
        &mut self,
        _event: &MouseUpEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.drag_mode.is_some() {
            self.drag_mode = None;
            cx.notify();
        }
    }

    fn on_scroll(
        &mut self,
        event: &ScrollEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (view_mode, model_picker_open, progress_active) = {
            let s = self.state.read(cx);
            (s.view_mode, s.model_picker_open, s.progress.active)
        };
        if !should_allow_canvas_scroll_zoom(view_mode, model_picker_open, progress_active) {
            return;
        }
        let snapshot = *self.layout_snapshot.borrow();
        let Some(bounds) = snapshot.bounds else {
            return;
        };
        let container = bounds_to_rect(bounds);
        let contain = snapshot.contain_rect.unwrap_or(container);

        let delta_steps = match event.delta {
            ScrollDelta::Lines(pt) => pt.y * 0.15,
            ScrollDelta::Pixels(pt) => f32::from(pt.y) * 0.0025,
        };
        if delta_steps.abs() < f32::EPSILON {
            return;
        }

        let target_zoom = self.zoom * (1.0 + delta_steps);
        let (clamped_zoom, clamped_pan_x, clamped_pan_y) =
            clamp_zoom_and_pan(contain, container, target_zoom, self.pan_x, self.pan_y);
        self.zoom = clamped_zoom;
        self.pan_x = clamped_pan_x;
        self.pan_y = clamped_pan_y;
        cx.notify();
    }
}

impl Render for CompareCanvas {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors: ThemeColors = cx.global::<StudioTheme>().colors;
        let (orig_opt, up_opt, view_mode, orig_label, up_label) = {
            let s = self.state.read(cx);
            (
                s.selected_image.clone(),
                s.last_output_path.clone(),
                s.view_mode,
                s.t("APP.SLIDER.ORIGINAL_TITLE"),
                s.t("APP.SLIDER.UPSCALED_TITLE"),
            )
        };

        let (Some(orig_path), Some(up_path)) = (orig_opt, up_opt) else {
            return div().size_full().into_any_element();
        };
        self.sync_pair_reset(&orig_path, &up_path);

        let split_ratio = self.split_ratio;
        let zoom = self.zoom;
        let pan_x = self.pan_x;
        let pan_y = self.pan_y;
        let cursor_pos = self.cursor_pos;
        let layout_snapshot = Rc::clone(&self.layout_snapshot);
        let loaded_up_image = Rc::clone(&self.loaded_up_image);

        div()
            .id("compare-canvas-surface")
            .size_full()
            .relative()
            .overflow_hidden()
            .rounded_xl()
            .bg(colors.input_bg)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_scroll(cx.listener(Self::on_scroll))
            .child(
                canvas(
                    move |bounds, _window, _cx| bounds,
                    move |bounds, _prepaint_bounds, window, cx| {
                        let orig_res = Resource::Path(Arc::from(orig_path.as_path()));
                        let up_res = Resource::Path(Arc::from(up_path.as_path()));
                        let orig_asset = window.use_asset::<ImgResourceLoader>(&orig_res, cx);
                        let up_asset = window.use_asset::<ImgResourceLoader>(&up_res, cx);

                        let container = bounds_to_rect(bounds);
                        let status = evaluate_comparison_asset_status(
                            orig_asset
                                .as_ref()
                                .map(|r| r.as_ref().map(|_| ()).map_err(|e| e.to_string())),
                            up_asset
                                .as_ref()
                                .map(|r| r.as_ref().map(|_| ()).map_err(|e| e.to_string())),
                        );

                        match status {
                            ComparisonAssetStatus::Error(err_msg) => {
                                *layout_snapshot.borrow_mut() = CanvasLayoutSnapshot {
                                    bounds: Some(bounds),
                                    contain_rect: Some(container),
                                };
                                paint_badge_label(
                                    &err_msg,
                                    point(bounds.origin.x + px(16.0), bounds.origin.y + px(16.0)),
                                    colors.danger_bg,
                                    colors.danger,
                                    colors.danger,
                                    window,
                                    cx,
                                );
                                return;
                            }
                            ComparisonAssetStatus::Loading => {
                                *layout_snapshot.borrow_mut() = CanvasLayoutSnapshot {
                                    bounds: Some(bounds),
                                    contain_rect: Some(container),
                                };
                                paint_badge_label(
                                    "Loading comparison textures...",
                                    point(bounds.origin.x + px(16.0), bounds.origin.y + px(16.0)),
                                    colors.modal_bg,
                                    colors.text_secondary,
                                    colors.border,
                                    window,
                                    cx,
                                );
                                return;
                            }
                            ComparisonAssetStatus::Ready => {}
                        }

                        let (Some(Ok(orig_data)), Some(Ok(up_data))) = (orig_asset, up_asset) else {
                            return;
                        };

                        if let Some((prev_path, prev_img)) = loaded_up_image.borrow_mut().take() {
                            if prev_path != up_path || !Arc::ptr_eq(&prev_img, &up_data) {
                                let _ = window.drop_image(prev_img);
                            }
                        }
                        *loaded_up_image.borrow_mut() = Some((up_path.clone(), Arc::clone(&up_data)));

                        if orig_data.frame_count() == 0 || up_data.frame_count() == 0 {
                            paint_badge_label(
                                "Failed to decode comparison image frames.",
                                point(bounds.origin.x + px(16.0), bounds.origin.y + px(16.0)),
                                colors.danger_bg,
                                colors.danger,
                                colors.danger,
                                window,
                                cx,
                            );
                            return;
                        }

                        let orig_size = orig_data.size(0);
                        let contain = compute_contain_rect(
                            container,
                            orig_size.width.0.max(1) as f32,
                            orig_size.height.0.max(1) as f32,
                        );
                        *layout_snapshot.borrow_mut() = CanvasLayoutSnapshot {
                            bounds: Some(bounds),
                            contain_rect: Some(contain),
                        };

                        match view_mode {
                            ViewMode::Slider => {
                                let zoomed =
                                    compute_zoomed_rect(contain, container, zoom, pan_x, pan_y);
                                let image_bounds = rect_to_bounds(zoomed);
                                let split_x =
                                    compute_split_x(container.x, container.width, split_ratio);

                                let left_mask_rect = RectF {
                                    x: container.x,
                                    y: container.y,
                                    width: (split_x - container.x).max(0.0),
                                    height: container.height,
                                };
                                let right_mask_rect = RectF {
                                    x: split_x,
                                    y: container.y,
                                    width: (container.right() - split_x).max(0.0),
                                    height: container.height,
                                };

                                window.with_content_mask(
                                    Some(ContentMask {
                                        bounds: rect_to_bounds(left_mask_rect),
                                    }),
                                    |window| {
                                        let _ = window.paint_image(
                                            bounds,
                                            image_bounds,
                                            Corners::default(),
                                            orig_data,
                                            0,
                                            false,
                                        );
                                    },
                                );

                                window.with_content_mask(
                                    Some(ContentMask {
                                        bounds: rect_to_bounds(right_mask_rect),
                                    }),
                                    |window| {
                                        let _ = window.paint_image(
                                            bounds,
                                            image_bounds,
                                            Corners::default(),
                                            up_data,
                                            0,
                                            false,
                                        );
                                    },
                                );

                                // Vertical split divider line
                                let line_bounds = Bounds::new(
                                    point(px(split_x - 1.0), bounds.top()),
                                    size(px(2.0), bounds.size.height),
                                );
                                window.paint_quad(fill(line_bounds, colors.accent_highlight));

                                // Draggable circular handle
                                let handle_size = 28.0_f32;
                                let handle_bounds = Bounds::new(
                                    point(
                                        px(split_x - handle_size * 0.5),
                                        bounds.center().y - px(handle_size * 0.5),
                                    ),
                                    size(px(handle_size), px(handle_size)),
                                );
                                let mut handle_quad = fill(handle_bounds, colors.modal_bg);
                                handle_quad.corner_radii = Corners::all(px(14.0));
                                handle_quad.border_widths = Edges::all(px(2.0));
                                handle_quad.border_color = colors.accent_highlight.into();
                                window.paint_quad(handle_quad);

                                // Handle inner grip dot
                                let grip_bounds = Bounds::new(
                                    point(px(split_x - 3.0), bounds.center().y - px(3.0)),
                                    size(px(6.0), px(6.0)),
                                );
                                window.paint_quad(
                                    fill(grip_bounds, colors.accent_highlight)
                                        .corner_radii(Corners::all(px(3.0))),
                                );

                                // Corner labels
                                paint_badge_label(
                                    orig_label,
                                    point(bounds.left() + px(12.0), bounds.top() + px(12.0)),
                                    colors.overlay_backdrop,
                                    colors.text_primary,
                                    colors.border_strong,
                                    window,
                                    cx,
                                );
                                paint_right_aligned_badge_label(
                                    up_label,
                                    bounds.left(),
                                    bounds.right(),
                                    bounds.top() + px(12.0),
                                    colors.overlay_backdrop,
                                    colors.accent_highlight,
                                    colors.accent_highlight,
                                    window,
                                    cx,
                                );
                            }
                            ViewMode::Lens => {
                                let contain_bounds = rect_to_bounds(contain);
                                window.with_content_mask(
                                    Some(ContentMask { bounds }),
                                    |window| {
                                        let _ = window.paint_image(
                                            bounds,
                                            contain_bounds,
                                            Corners::default(),
                                            orig_data.clone(),
                                            0,
                                            false,
                                        );
                                    },
                                );

                                let raw_cursor = cursor_pos
                                    .map(|pt| PointF {
                                        x: f32::from(pt.x),
                                        y: f32::from(pt.y),
                                    })
                                    .unwrap_or_else(|| contain.center());
                                let cursor = PointF {
                                    x: raw_cursor.x.clamp(contain.x, contain.right()),
                                    y: raw_cursor.y.clamp(contain.y, contain.bottom()),
                                };

                                // Target reticle at cursor position
                                let reticle_size = 24.0_f32;
                                let reticle_bounds = Bounds::new(
                                    point(
                                        px(cursor.x - reticle_size * 0.5),
                                        px(cursor.y - reticle_size * 0.5),
                                    ),
                                    size(px(reticle_size), px(reticle_size)),
                                );
                                let mut reticle_quad = fill(reticle_bounds, colors.accent_soft);
                                reticle_quad.corner_radii = Corners::all(px(4.0));
                                reticle_quad.border_widths = Edges::all(px(1.5));
                                reticle_quad.border_color = colors.accent_highlight.into();
                                window.paint_quad(reticle_quad);

                                // Floating dual-pane 4x magnifier loupe
                                let loupe = compute_loupe_placement(
                                    container,
                                    cursor,
                                    DEFAULT_LENS_PANE_SIZE,
                                    16.0,
                                );
                                let outer_bounds = rect_to_bounds(loupe.outer_rect);
                                let mut loupe_bg = fill(outer_bounds, colors.modal_bg);
                                loupe_bg.corner_radii = Corners::all(px(14.0));
                                loupe_bg.border_widths = Edges::all(px(2.0));
                                loupe_bg.border_color = colors.accent_highlight.into();
                                window.paint_quad(loupe_bg);

                                let left_header = RectF {
                                    x: loupe.left_pane.x,
                                    y: loupe.outer_rect.y,
                                    width: loupe.left_pane.width,
                                    height: 24.0,
                                };
                                let right_header = RectF {
                                    x: loupe.right_pane.x,
                                    y: loupe.outer_rect.y,
                                    width: loupe.right_pane.width,
                                    height: 24.0,
                                };
                                paint_loupe_header_label(
                                    &format!("{orig_label} 4x"),
                                    left_header,
                                    colors.text_primary,
                                    window,
                                    cx,
                                );
                                paint_loupe_header_label(
                                    "UpscalePeak AI 4x",
                                    right_header,
                                    colors.accent_highlight,
                                    window,
                                    cx,
                                );

                                let left_region = compute_lens_source_region(
                                    contain,
                                    cursor,
                                    loupe.left_pane,
                                    DEFAULT_LENS_ZOOM,
                                );
                                let right_region = compute_lens_source_region(
                                    contain,
                                    cursor,
                                    loupe.right_pane,
                                    DEFAULT_LENS_ZOOM,
                                );

                                let left_pane_bounds = rect_to_bounds(loupe.left_pane);
                                let right_pane_bounds = rect_to_bounds(loupe.right_pane);

                                window.with_content_mask(
                                    Some(ContentMask {
                                        bounds: left_pane_bounds,
                                    }),
                                    |window| {
                                        let _ = window.paint_image(
                                            left_pane_bounds,
                                            rect_to_bounds(left_region.image_rect),
                                            Corners::default(),
                                            orig_data,
                                            0,
                                            false,
                                        );
                                    },
                                );

                                window.with_content_mask(
                                    Some(ContentMask {
                                        bounds: right_pane_bounds,
                                    }),
                                    |window| {
                                        let _ = window.paint_image(
                                            right_pane_bounds,
                                            rect_to_bounds(right_region.image_rect),
                                            Corners::default(),
                                            up_data,
                                            0,
                                            false,
                                        );
                                    },
                                );

                                // Center divider inside dual-pane loupe
                                let loupe_mid_x = loupe.left_pane.right();
                                let mid_line = Bounds::new(
                                    point(px(loupe_mid_x), px(loupe.outer_rect.y + 2.0)),
                                    size(px(2.0), px(loupe.outer_rect.height - 4.0)),
                                );
                                window.paint_quad(fill(mid_line, colors.border_strong));
                            }
                        }
                    },
                )
                .size_full(),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::compare_math::*;
    use super::{
        ComparisonAssetStatus, ViewMode, compute_right_pill_x, evaluate_comparison_asset_status,
        should_allow_canvas_scroll_zoom,
    };

    #[test]
    fn test_should_allow_canvas_scroll_zoom_blocks_when_modal_or_progress_open() {
        assert!(should_allow_canvas_scroll_zoom(ViewMode::Slider, false, false));
        assert!(!should_allow_canvas_scroll_zoom(ViewMode::Slider, true, false));
        assert!(!should_allow_canvas_scroll_zoom(ViewMode::Slider, false, true));
        assert!(!should_allow_canvas_scroll_zoom(ViewMode::Lens, false, false));
    }

    #[test]
    fn test_compute_contain_rect_centers_landscape_and_portrait() {
        let container = RectF {
            x: 100.0,
            y: 50.0,
            width: 800.0,
            height: 600.0,
        };

        // 16:9 landscape inside 4:3 container -> width-constrained (800x450), centered vertically
        let landscape = compute_contain_rect(container, 1920.0, 1080.0);
        assert!((landscape.x - 100.0).abs() < 1e-3);
        assert!((landscape.y - 125.0).abs() < 1e-3);
        assert!((landscape.width - 800.0).abs() < 1e-3);
        assert!((landscape.height - 450.0).abs() < 1e-3);

        // 1:2 portrait inside 4:3 container -> height-constrained (300x600), centered horizontally
        let portrait = compute_contain_rect(container, 500.0, 1000.0);
        assert!((portrait.x - 350.0).abs() < 1e-3);
        assert!((portrait.y - 50.0).abs() < 1e-3);
        assert!((portrait.width - 300.0).abs() < 1e-3);
        assert!((portrait.height - 600.0).abs() < 1e-3);
    }

    #[test]
    fn test_clamp_zoom_and_pan_and_zoomed_rect() {
        let container = RectF {
            x: 0.0,
            y: 0.0,
            width: 800.0,
            height: 600.0,
        };
        let contain = compute_contain_rect(container, 800.0, 600.0);

        // Out-of-range zoom clamps to [1.0, 10.0], and at 1.0x pan clamps to (0, 0).
        let (z1, px1, py1) = clamp_zoom_and_pan(contain, container, 0.25, 250.0, -180.0);
        assert!((z1 - 1.0).abs() < 1e-5);
        assert!(px1.abs() < 1e-5);
        assert!(py1.abs() < 1e-5);

        let (z_max, px_max, py_max) =
            clamp_zoom_and_pan(contain, container, 25.0, 99999.0, -99999.0);
        assert!((z_max - 10.0).abs() < 1e-5);
        // At 10x on 800x600: max pan is (8000 - 800)/2 = 3600, (6000 - 600)/2 = 2700
        assert!((px_max - 3600.0).abs() < 1e-3);
        assert!((py_max + 2700.0).abs() < 1e-3);

        let zoomed = compute_zoomed_rect(contain, container, 2.0, 100.0, -50.0);
        assert!((zoomed.width - 1600.0).abs() < 1e-3);
        assert!((zoomed.height - 1200.0).abs() < 1e-3);
        assert!((zoomed.x - (-300.0)).abs() < 1e-3);
        assert!((zoomed.y - (-350.0)).abs() < 1e-3);
    }

    #[test]
    fn test_compute_split_x_clamps_ratio() {
        assert!((compute_split_x(40.0, 800.0, -0.5) - 40.0).abs() < 1e-5);
        assert!((compute_split_x(40.0, 800.0, 0.5) - 440.0).abs() < 1e-5);
        assert!((compute_split_x(40.0, 800.0, 1.5) - 840.0).abs() < 1e-5);
    }

    #[test]
    fn test_compute_loupe_placement_and_lens_source_region() {
        let container = RectF {
            x: 0.0,
            y: 0.0,
            width: 800.0,
            height: 600.0,
        };
        let contain = compute_contain_rect(container, 800.0, 600.0);

        // Near bottom-right corner: loupe must remain strictly clamped inside container
        let placement = compute_loupe_placement(
            container,
            PointF { x: 785.0, y: 585.0 },
            192.0,
            16.0,
        );
        assert!(placement.outer_rect.x >= container.x);
        assert!(placement.outer_rect.y >= container.y);
        assert!(
            placement.outer_rect.x + placement.outer_rect.width
                <= container.x + container.width + 1e-3
        );
        assert!(
            placement.outer_rect.y + placement.outer_rect.height
                <= container.y + container.height + 1e-3
        );
        assert!((placement.left_pane.width - 192.0).abs() < 1e-3);
        assert!((placement.right_pane.width - 192.0).abs() < 1e-3);

        // At center of contain rect, 4x lens aligns center of image with center of loupe pane
        let region = compute_lens_source_region(
            contain,
            PointF { x: 400.0, y: 300.0 },
            placement.left_pane,
            4.0,
        );
        assert!((region.norm_x - 0.5).abs() < 1e-5);
        assert!((region.norm_y - 0.5).abs() < 1e-5);
        assert!((region.image_rect.width - 3200.0).abs() < 1e-3);
        assert!((region.image_rect.height - 2400.0).abs() < 1e-3);
        let pane_cx = placement.left_pane.x + placement.left_pane.width * 0.5;
        let pane_cy = placement.left_pane.y + placement.left_pane.height * 0.5;
        assert!((region.image_rect.x + region.image_rect.width * 0.5 - pane_cx).abs() < 1e-3);
        assert!((region.image_rect.y + region.image_rect.height * 0.5 - pane_cy).abs() < 1e-3);
        assert!(region.u_min >= 0.0 && region.u_max <= 1.0 && region.u_min < region.u_max);
        assert!(region.v_min >= 0.0 && region.v_max <= 1.0 && region.v_min < region.v_max);
    }

    #[test]
    fn test_comparison_asset_status_errors_and_dynamic_right_pill_x() {
        assert_eq!(
            evaluate_comparison_asset_status(None, Some(Ok(()))),
            ComparisonAssetStatus::Loading
        );
        assert_eq!(
            evaluate_comparison_asset_status(Some(Ok(())), Some(Ok(()))),
            ComparisonAssetStatus::Ready
        );
        assert_eq!(
            evaluate_comparison_asset_status(
                Some(Ok(())),
                Some(Err("corrupt png".to_string()))
            ),
            ComparisonAssetStatus::Error("Failed to load upscaled image: corrupt png".to_string())
        );
        assert_eq!(
            evaluate_comparison_asset_status(
                Some(Err("missing file".to_string())),
                None
            ),
            ComparisonAssetStatus::Error("Failed to load original image: missing file".to_string())
        );

        // Dynamic right pill position adapts to pill width rather than fixed 96px offset
        let bounds_left = 100.0;
        let bounds_right = 900.0;
        let short_x = compute_right_pill_x(bounds_left, bounds_right, 70.0, 12.0);
        let wide_x = compute_right_pill_x(bounds_left, bounds_right, 160.0, 12.0);
        assert!((short_x - 818.0).abs() < 1e-3);
        assert!((wide_x - 728.0).abs() < 1e-3);
        assert!((wide_x + 160.0 - (bounds_right - 12.0)).abs() < 1e-3);
    }
}
