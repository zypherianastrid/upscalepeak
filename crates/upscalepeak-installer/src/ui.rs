use std::borrow::Cow;
use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use gpui::{
    Animation, AnimationExt, AnyElement, App, AssetSource, Bounds, ClickEvent, ClipboardItem,
    Context, CursorStyle, Element, ElementId, ElementInputHandler, Entity, EntityInputHandler,
    FocusHandle, Focusable, GlobalElementId, InspectorElementId, KeyBinding, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, PathPromptOptions,
    Pixels, Point, Render, Rgba, ShapedLine, SharedString, Style, TextRun, TitlebarOptions,
    UTF16Selection, Window, WindowBounds, WindowOptions, actions, div, ease_out_quint, fill, img,
    point, prelude::*, pulsating_between, px, relative, rgb, rgba, size,
};
use gpui_platform::application;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use unicode_segmentation::UnicodeSegmentation;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::core::BOOL;

use crate::cli::InstallerCli;
use crate::payload::{ExtractProgress, locate_payload_in_file};
use crate::win_integration::{
    default_install_dir, launch_installed_app, normalize_windows_path_for_compare,
    relaunch_elevated, sanitize_install_dir_input, schedule_self_delete,
};
use crate::{InstallConfig, InstallReport, perform_install, perform_uninstall};

pub(crate) const INSTALLER_WINDOW_RESIZABLE: bool = false;

pub(crate) fn check_install_dir_requires_elevation(install_dir: &Path) -> Option<String> {
    let dir_norm = normalize_windows_path_for_compare(install_dir);
    if dir_norm.is_empty() {
        return None;
    }

    let mut protected_roots: Vec<PathBuf> = [
        std::env::var_os("ProgramFiles"),
        std::env::var_os("ProgramFiles(x86)"),
        std::env::var_os("ProgramW6432"),
        std::env::var_os("SystemRoot"),
    ]
    .into_iter()
    .flatten()
    .filter(|v| !v.is_empty())
    .map(PathBuf::from)
    .collect();
    protected_roots.extend([
        PathBuf::from(r"C:\Program Files"),
        PathBuf::from(r"C:\Program Files (x86)"),
        PathBuf::from(r"C:\Windows"),
    ]);

    for root in protected_roots {
        let root_norm = normalize_windows_path_for_compare(&root);
        if !root_norm.is_empty()
            && (dir_norm == root_norm || dir_norm.starts_with(&format!(r"{root_norm}\")))
        {
            return Some(
                "This folder typically requires Administrator privileges. Per-user AppData installation is recommended."
                    .to_string(),
            );
        }
    }

    let mut probe_dir = Some(install_dir);
    while let Some(candidate) = probe_dir {
        if candidate.is_dir() {
            let probe_path = candidate.join(format!(
                ".upscalepeak_perm_probe_{}_{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            ));
            match OpenOptions::new().write(true).create_new(true).open(&probe_path) {
                Ok(file) => {
                    drop(file);
                    let _ = std::fs::remove_file(&probe_path);
                    return None;
                }
                Err(err) if err.kind() == ErrorKind::PermissionDenied => {
                    return Some(
                        "Write permission denied here; installation may require Administrator privileges."
                            .to_string(),
                    );
                }
                Err(_) => return None,
            }
        }
        probe_dir = candidate.parent();
    }

    None
}

const EMBEDDED_ASSETS: &[(&str, &[u8])] = &[
    (
        "fonts/poppins/Poppins-Regular.ttf",
        include_bytes!("../../../assets/fonts/poppins/Poppins-Regular.ttf"),
    ),
    (
        "fonts/poppins/Poppins-Medium.ttf",
        include_bytes!("../../../assets/fonts/poppins/Poppins-Medium.ttf"),
    ),
    (
        "fonts/poppins/Poppins-SemiBold.ttf",
        include_bytes!("../../../assets/fonts/poppins/Poppins-SemiBold.ttf"),
    ),
    (
        "fonts/poppins/Poppins-Bold.ttf",
        include_bytes!("../../../assets/fonts/poppins/Poppins-Bold.ttf"),
    ),
    (
        "icons/icon-128.png",
        include_bytes!("../../../assets/icons/icon-128.png"),
    ),
];

struct InstallerAssets;

impl InstallerAssets {
    fn register_fonts(cx: &App) -> Result<()> {
        let fonts: Vec<Cow<'static, [u8]>> = EMBEDDED_ASSETS
            .iter()
            .filter(|(k, _)| k.starts_with("fonts/poppins/"))
            .map(|(_, b)| Cow::Borrowed(*b))
            .collect();
        cx.text_system().add_fonts(fonts)
    }
}

impl AssetSource for InstallerAssets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let normalized = path.replace('\\', "/");
        let trimmed = normalized.trim_start_matches('/');
        Ok(EMBEDDED_ASSETS
            .iter()
            .find(|(k, _)| *k == trimmed)
            .map(|(_, b)| Cow::Borrowed(*b)))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        let normalized = path.replace('\\', "/");
        let prefix = normalized.trim_matches('/');
        Ok(EMBEDDED_ASSETS
            .iter()
            .filter(|(k, _)| prefix.is_empty() || k.starts_with(prefix))
            .map(|(k, _)| SharedString::from(*k))
            .collect())
    }
}

#[derive(Debug, Clone, Copy)]
struct StudioColors {
    canvas_bg: Rgba,
    sidebar_bg: Rgba,
    surface_bg: Rgba,
    surface_hover: Rgba,
    surface_active: Rgba,
    header_bg: Rgba,
    input_bg: Rgba,
    border: Rgba,
    border_strong: Rgba,
    accent: Rgba,
    accent_hover: Rgba,
    accent_pressed: Rgba,
    accent_highlight: Rgba,
    accent_soft: Rgba,
    accent_text: Rgba,
    text_primary: Rgba,
    text_secondary: Rgba,
    text_muted: Rgba,
    success: Rgba,
    success_bg: Rgba,
    warning: Rgba,
    warning_bg: Rgba,
    danger: Rgba,
    danger_bg: Rgba,
}

impl StudioColors {
    fn dark() -> Self {
        Self {
            canvas_bg: rgb(0x0C0A14),
            sidebar_bg: rgb(0x12101D),
            surface_bg: rgb(0x191627),
            surface_hover: rgb(0x221E36),
            surface_active: rgb(0x2D2747),
            header_bg: rgb(0x0F0D18),
            input_bg: rgb(0x0D0B16),
            border: rgb(0x2A2440),
            border_strong: rgb(0x3D355C),
            accent: rgb(0xC084FC),
            accent_hover: rgb(0xD8B4FE),
            accent_pressed: rgb(0xA855F7),
            accent_highlight: rgb(0xE9D5FF),
            accent_soft: rgba(0xC084FC28),
            accent_text: rgb(0x150D26),
            text_primary: rgb(0xF5F3FF),
            text_secondary: rgb(0xB4AECB),
            text_muted: rgb(0x7B7494),
            success: rgb(0x22C55E),
            success_bg: rgba(0x22C55E1F),
            warning: rgb(0xF59E0B),
            warning_bg: rgba(0xF59E0B1F),
            danger: rgb(0xEF4444),
            danger_bg: rgba(0xEF44441F),
        }
    }
}

fn apply_window_dark_mode(window: &Window) {
    if let Ok(handle) = HasWindowHandle::window_handle(window) {
        if let RawWindowHandle::Win32(win32) = handle.as_raw() {
            let hwnd = HWND(win32.hwnd.get() as *mut std::ffi::c_void);
            let enabled = BOOL::from(true);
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

actions!(
    installer_text_input,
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

fn register_text_input_keybindings(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, Some("InstallerTextInput")),
        KeyBinding::new("delete", Delete, Some("InstallerTextInput")),
        KeyBinding::new("left", Left, Some("InstallerTextInput")),
        KeyBinding::new("right", Right, Some("InstallerTextInput")),
        KeyBinding::new("shift-left", SelectLeft, Some("InstallerTextInput")),
        KeyBinding::new("shift-right", SelectRight, Some("InstallerTextInput")),
        KeyBinding::new("ctrl-a", SelectAll, Some("InstallerTextInput")),
        KeyBinding::new("ctrl-v", Paste, Some("InstallerTextInput")),
        KeyBinding::new("ctrl-c", Copy, Some("InstallerTextInput")),
        KeyBinding::new("ctrl-x", Cut, Some("InstallerTextInput")),
        KeyBinding::new("home", Home, Some("InstallerTextInput")),
        KeyBinding::new("end", End, Some("InstallerTextInput")),
    ]);
}

#[derive(Debug, Clone)]
struct TextBuffer {
    content: String,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
}

impl TextBuffer {
    fn new(initial: impl Into<String>) -> Self {
        let content = initial.into();
        let end = content.len();
        Self {
            content,
            selected_range: end..end,
            selection_reversed: false,
            marked_range: None,
        }
    }

    fn set_text(&mut self, text: impl Into<String>) {
        let next = text.into();
        let end = next.len();
        self.content = next;
        self.selected_range = end..end;
        self.selection_reversed = false;
        self.marked_range = None;
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16 = 0;
        let mut utf8 = 0;
        for ch in self.content.chars() {
            if utf8 >= offset {
                break;
            }
            utf8 += ch.len_utf8();
            utf16 += ch.len_utf16();
        }
        utf16
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8 = 0;
        let mut utf16 = 0;
        for ch in self.content.chars() {
            if utf16 >= offset {
                break;
            }
            utf16 += ch.len_utf16();
            utf8 += ch.len_utf8();
        }
        utf8
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        let start = self.offset_from_utf16(range.start);
        let end = self.offset_from_utf16(range.end);
        start.min(end)..start.max(end)
    }

    fn prev_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .rev()
            .find_map(|(idx, _)| (idx < offset).then_some(idx))
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .find_map(|(idx, _)| (idx > offset).then_some(idx))
            .unwrap_or(self.content.len())
    }

    fn move_to(&mut self, offset: usize) {
        let clamped = offset.min(self.content.len());
        self.selected_range = clamped..clamped;
        self.selection_reversed = false;
        self.marked_range = None;
    }

    fn select_to(&mut self, offset: usize) {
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

    fn replace_range_utf16(&mut self, range_utf16: Option<Range<usize>>, new_text: &str) {
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());
        let mut updated = String::with_capacity(self.content.len() + new_text.len());
        updated.push_str(&self.content[..range.start]);
        updated.push_str(new_text);
        updated.push_str(&self.content[range.end..]);
        self.content = updated;
        let cur = range.start + new_text.len();
        self.selected_range = cur..cur;
        self.selection_reversed = false;
        self.marked_range = None;
    }
}

struct PathInput {
    focus_handle: FocusHandle,
    buffer: TextBuffer,
    last_layout: Option<ShapedLine>,
    last_bounds: Option<Bounds<Pixels>>,
    is_selecting: bool,
}

impl PathInput {
    fn new(cx: &mut Context<Self>, initial: String) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            buffer: TextBuffer::new(initial),
            last_layout: None,
            last_bounds: None,
            is_selecting: false,
        }
    }

    fn text(&self) -> &str {
        &self.buffer.content
    }

    fn set_text(&mut self, next: String, window: &Window, cx: &mut Context<Self>) {
        self.buffer.set_text(next);
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.buffer.selected_range.is_empty() {
            let cur = self.buffer.cursor_offset();
            let prev = self.buffer.prev_boundary(cur);
            if cur == prev {
                return;
            }
            self.buffer.select_to(prev);
        }
        self.buffer.replace_range_utf16(None, "");
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.buffer.selected_range.is_empty() {
            let cur = self.buffer.cursor_offset();
            let next = self.buffer.next_boundary(cur);
            if cur == next {
                return;
            }
            self.buffer.select_to(next);
        }
        self.buffer.replace_range_utf16(None, "");
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        if self.buffer.selected_range.is_empty() {
            let prev = self.buffer.prev_boundary(self.buffer.cursor_offset());
            self.buffer.move_to(prev);
        } else {
            self.buffer.move_to(self.buffer.selected_range.start);
        }
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        if self.buffer.selected_range.is_empty() {
            let next = self.buffer.next_boundary(self.buffer.selected_range.end);
            self.buffer.move_to(next);
        } else {
            self.buffer.move_to(self.buffer.selected_range.end);
        }
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        let prev = self.buffer.prev_boundary(self.buffer.cursor_offset());
        self.buffer.select_to(prev);
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        let next = self.buffer.next_boundary(self.buffer.cursor_offset());
        self.buffer.select_to(next);
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.move_to(0);
        self.buffer.select_to(self.buffer.content.len());
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.move_to(0);
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.move_to(self.buffer.content.len());
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.replace_text_in_range(None, &text.replace(['\r', '\n'], ""), window, cx);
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
        let idx = self.index_for_mouse_position(event.position);
        if event.modifiers.shift {
            self.buffer.select_to(idx);
        } else {
            self.buffer.move_to(idx);
        }
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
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

impl Focusable for PathInput {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EntityInputHandler for PathInput {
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
        self.buffer.replace_range_utf16(range_utf16, new_text);
        window.notify_text_input_changed(&self.focus_handle);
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
        self.buffer.replace_range_utf16(range_utf16, new_text);
        if let Some(sel) = new_selected_range_utf16 {
            self.buffer.selected_range = self.buffer.range_from_utf16(&sel);
        }
        window.notify_text_input_changed(&self.focus_handle);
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

struct PathTextElement {
    input: Entity<PathInput>,
    colors: StudioColors,
}

struct PathTextPrepaint {
    line: Option<ShapedLine>,
    cursor: Option<PaintQuad>,
    selection: Option<PaintQuad>,
}

impl Element for PathTextElement {
    type RequestLayoutState = ();
    type PrepaintState = PathTextPrepaint;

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
        let input = self.input.read(cx);
        let content: SharedString = input.buffer.content.clone().into();
        let selected_range = input.buffer.selected_range.clone();
        let cursor = input.buffer.cursor_offset();
        let style = window.text_style();

        let (display_text, text_color) = if content.is_empty() {
            (
                SharedString::from("Select installation directory..."),
                self.colors.text_muted.into(),
            )
        } else {
            (content.clone(), self.colors.text_primary.into())
        };

        let run = TextRun {
            len: display_text.len(),
            font: style.font(),
            color: text_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window
            .text_system()
            .shape_line(display_text, font_size, &[run], None);

        let (selection, cursor_quad) = if content.is_empty() {
            (
                None,
                Some(fill(
                    Bounds::new(
                        point(bounds.left(), bounds.top() + px(1.0)),
                        size(
                            px(1.5),
                            (bounds.bottom() - bounds.top() - px(2.0)).max(px(10.0)),
                        ),
                    ),
                    self.colors.accent_highlight,
                )),
            )
        } else if selected_range.is_empty() {
            let cursor_x = line.x_for_index(cursor);
            (
                None,
                Some(fill(
                    Bounds::new(
                        point(bounds.left() + cursor_x, bounds.top() + px(1.0)),
                        size(
                            px(1.5),
                            (bounds.bottom() - bounds.top() - px(2.0)).max(px(10.0)),
                        ),
                    ),
                    self.colors.accent_highlight,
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
                    self.colors.accent_soft,
                )),
                None,
            )
        };

        PathTextPrepaint {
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

impl Render for PathInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = StudioColors::dark();
        let is_focused = self.focus_handle.is_focused(window);

        div()
            .flex()
            .items_center()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .key_context("InstallerTextInput")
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
            .px_3()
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
            .child(PathTextElement {
                input: cx.entity(),
                colors,
            })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WizardStage {
    ConfigureInstall,
    Installing,
    InstallComplete,
    ConfirmUninstall,
    Uninstalling,
    UninstallComplete,
    Error,
}

#[derive(Debug, Clone)]
enum WorkerEvent {
    Progress(ExtractProgress),
    Step(String),
    InstallDone(InstallReport),
    UninstallDone(Option<PathBuf>),
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BtnStyle {
    Primary,
    Secondary,
    Danger,
}

fn action_button(
    id: &'static str,
    label: &'static str,
    style: BtnStyle,
    disabled: bool,
    colors: &StudioColors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let (bg, hover, active, fg, border) = match style {
        BtnStyle::Primary => (
            colors.accent,
            colors.accent_hover,
            colors.accent_pressed,
            colors.accent_text,
            colors.accent,
        ),
        BtnStyle::Secondary => (
            colors.surface_bg,
            colors.surface_hover,
            colors.surface_active,
            colors.text_primary,
            colors.border_strong,
        ),
        BtnStyle::Danger => (
            colors.danger,
            colors.danger,
            colors.danger,
            colors.accent_text,
            colors.danger,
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
        .border_color(border)
        .bg(bg)
        .text_sm()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(fg)
        .child(label);

    if matches!(style, BtnStyle::Primary) && !disabled {
        el = el.shadow_sm();
    }

    if disabled {
        el = el.opacity(0.45).cursor_default();
    } else {
        el = el
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .active(move |s| s.bg(active))
            .on_click(move |ev, window, cx| {
                cx.stop_propagation();
                on_click(ev, window, cx);
            });
    }

    el.into_any_element()
}

fn shortcut_checkbox(
    id: &'static str,
    label: &'static str,
    checked: bool,
    colors: &StudioColors,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let hover_bg = colors.surface_hover;
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_2p5()
        .px_2()
        .py_1p5()
        .rounded_xl()
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .on_click(move |ev, window, cx| {
            cx.stop_propagation();
            on_toggle(ev, window, cx);
        })
        .child(
            div()
                .size(px(18.0))
                .rounded_xl()
                .flex()
                .items_center()
                .justify_center()
                .border_1()
                .border_color(if checked {
                    colors.accent_highlight
                } else {
                    colors.border_strong
                })
                .bg(if checked {
                    colors.accent
                } else {
                    colors.input_bg
                })
                .text_xs()
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(colors.accent_text)
                .child(if checked { "✓" } else { "" }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .whitespace_normal()
                .text_sm()
                .text_color(colors.text_primary)
                .child(label),
        )
        .into_any_element()
}

fn is_permission_error_message(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("access is denied")
        || lower.contains("permission denied")
        || lower.contains("os error 5")
        || lower.contains("privilege")
}

struct InstallerWizard {
    cli: InstallerCli,
    stage: WizardStage,
    path_input: Entity<PathInput>,
    has_embedded_payload: bool,
    cached_elevation_path: String,
    cached_elevation_warning: Option<String>,
    create_desktop_shortcut: bool,
    create_start_menu_shortcut: bool,
    progress_ratio: f32,
    files_done: usize,
    status_text: String,
    installed_dir: Option<PathBuf>,
    install_warnings: Vec<String>,
    pending_self_delete: Arc<Mutex<PendingSelfDeleteState>>,
    error_message: Option<String>,
    last_error_is_permission: bool,
    smoke_quit_scheduled: bool,
}

impl InstallerWizard {
    fn new(
        cli: InstallerCli,
        pending_self_delete: Arc<Mutex<PendingSelfDeleteState>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        apply_window_dark_mode(window);

        let initial_dir = if cli.uninstall {
            crate::resolve_uninstall_dir(&cli)
        } else {
            cli.install_dir.clone().unwrap_or_else(default_install_dir)
        };
        let initial_text = initial_dir.to_string_lossy().into_owned();
        let has_embedded_payload = std::env::current_exe()
            .ok()
            .and_then(|exe| locate_payload_in_file(&exe).ok().flatten())
            .is_some();

        let sanitized_initial = sanitize_install_dir_input(&initial_text);
        let cached_elevation_warning = (!cli.uninstall && !sanitized_initial.as_os_str().is_empty())
            .then(|| check_install_dir_requires_elevation(&sanitized_initial))
            .flatten();

        let path_input = cx.new(|cx| PathInput::new(cx, initial_text.clone()));
        let stage = if cli.uninstall {
            WizardStage::ConfirmUninstall
        } else {
            WizardStage::ConfigureInstall
        };
        let shortcuts_enabled = !cli.no_shortcuts;

        cx.observe(&path_input, |this, input, cx| {
            if this.cli.uninstall {
                return;
            }
            let raw = input.read(cx).text().trim().to_string();
            if raw != this.cached_elevation_path {
                this.cached_elevation_path = raw.clone();
                let sanitized = sanitize_install_dir_input(&raw);
                this.cached_elevation_warning = (!sanitized.as_os_str().is_empty())
                    .then(|| check_install_dir_requires_elevation(&sanitized))
                    .flatten();
                cx.notify();
            }
        })
        .detach();

        Self {
            cli,
            stage,
            path_input,
            has_embedded_payload,
            cached_elevation_path: initial_text,
            cached_elevation_warning,
            create_desktop_shortcut: shortcuts_enabled,
            create_start_menu_shortcut: shortcuts_enabled,
            progress_ratio: 0.0,
            files_done: 0,
            status_text: String::from("Ready"),
            installed_dir: None,
            install_warnings: Vec::new(),
            pending_self_delete,
            error_message: None,
            last_error_is_permission: false,
            smoke_quit_scheduled: false,
        }
    }

    fn browse_install_dir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Select UpscalePeak Install Folder".into()),
        });
        let path_input = self.path_input.clone();
        cx.spawn_in(window, async move |_, cx| {
            if let Ok(Ok(Some(mut paths))) = rx.await {
                if let Some(chosen) = paths.pop() {
                    let chosen_dir = if chosen.file_name().is_some_and(|n| {
                        n.to_string_lossy().eq_ignore_ascii_case("UpscalePeak")
                    }) {
                        chosen
                    } else {
                        chosen.join("UpscalePeak")
                    };
                    let text = chosen_dir.to_string_lossy().into_owned();
                    let _ = cx.update(|window, cx| {
                        path_input.update(cx, |input, cx| {
                            input.set_text(text, window, cx);
                        });
                    });
                }
            }
        })
        .detach();
    }

    fn start_install(&mut self, cx: &mut Context<Self>) {
        if !self.has_embedded_payload {
            self.stage = WizardStage::Error;
            self.last_error_is_permission = false;
            self.error_message = Some(
                "This executable is an unpacked installer stub without an embedded payload. Run dist\\UpscalePeak-1.0.0-Setup-x64.exe instead."
                    .to_string(),
            );
            cx.notify();
            return;
        }

        let raw_dir = self.path_input.read(cx).text().to_string();
        let install_dir = sanitize_install_dir_input(&raw_dir);
        if install_dir.as_os_str().is_empty() {
            self.stage = WizardStage::Error;
            self.last_error_is_permission = false;
            self.error_message = Some("Please select a valid installation directory.".to_string());
            cx.notify();
            return;
        }

        let cfg = InstallConfig {
            install_dir,
            create_desktop_shortcut: self.create_desktop_shortcut,
            create_start_menu_shortcut: self.create_start_menu_shortcut,
            reg_subkey: self.cli.reg_subkey.clone(),
        };

        self.stage = WizardStage::Installing;
        self.progress_ratio = 0.02;
        self.files_done = 0;
        self.status_text = String::from("Preparing installation...");
        self.install_warnings.clear();
        self.error_message = None;
        self.last_error_is_permission = false;
        cx.notify();

        let (tx, rx) = flume::unbounded::<WorkerEvent>();
        std::thread::spawn(move || {
            let (prog_tx, prog_rx) = flume::unbounded::<ExtractProgress>();
            let fwd_tx = tx.clone();
            let forwarder = std::thread::spawn(move || {
                while let Ok(p) = prog_rx.recv() {
                    let _ = fwd_tx.send(WorkerEvent::Progress(p));
                }
            });

            let result = perform_install(&cfg, Some(&prog_tx));
            drop(prog_tx);
            let _ = forwarder.join();

            match result {
                Ok(report) => {
                    let _ = tx.send(WorkerEvent::InstallDone(report));
                }
                Err(err) => {
                    let _ = tx.send(WorkerEvent::Failed(format!("{err:#}")));
                }
            }
        });

        self.attach_worker_listener(rx, cx);
    }

    fn restart_elevated(&mut self, cx: &mut Context<Self>) {
        let dir = sanitize_install_dir_input(self.path_input.read(cx).text());
        let target_dir = if dir.as_os_str().is_empty() {
            default_install_dir()
        } else {
            dir
        };
        let no_shortcuts = !self.create_desktop_shortcut && !self.create_start_menu_shortcut;
        match relaunch_elevated(&target_dir, no_shortcuts) {
            Ok(()) => {
                cx.quit();
            }
            Err(err) => {
                self.stage = WizardStage::Error;
                self.last_error_is_permission = false;
                self.error_message = Some(format!("{err:#}"));
                cx.notify();
            }
        }
    }

    fn start_uninstall(&mut self, cx: &mut Context<Self>) {
        let install_dir = PathBuf::from(self.path_input.read(cx).text().trim());
        let reg_subkey = self.cli.reg_subkey.clone();

        self.stage = WizardStage::Uninstalling;
        self.progress_ratio = 0.2;
        self.status_text = String::from("Stopping running UpscalePeak processes...");
        self.error_message = None;
        cx.notify();

        let (tx, rx) = flume::unbounded::<WorkerEvent>();
        std::thread::spawn(move || {
            let _ = tx.send(WorkerEvent::Step(
                "Removing files, shortcuts, and registry entries...".to_string(),
            ));
            match perform_uninstall(&install_dir, &reg_subkey, false) {
                Ok(pending_self_delete_dir) => {
                    let _ = tx.send(WorkerEvent::UninstallDone(pending_self_delete_dir));
                }
                Err(err) => {
                    let _ = tx.send(WorkerEvent::Failed(format!("{err:#}")));
                }
            }
        });

        self.attach_worker_listener(rx, cx);
    }

    fn attach_worker_listener(&self, rx: flume::Receiver<WorkerEvent>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            while let Ok(event) = rx.recv_async().await {
                let updated = this.update(cx, |view, cx| {
                    match event {
                        WorkerEvent::Progress(p) => {
                            let ratio = if p.compressed_total_bytes > 0 {
                                (p.compressed_bytes_read as f32 / p.compressed_total_bytes as f32)
                                    .clamp(0.02, 0.98)
                            } else {
                                0.5
                            };
                            view.progress_ratio = ratio;
                            view.files_done = p.files_done;
                            view.status_text = format!("Extracting {}", p.current_file);
                        }
                        WorkerEvent::Step(msg) => {
                            view.progress_ratio = 0.65;
                            view.status_text = msg;
                        }
                        WorkerEvent::InstallDone(report) => {
                            view.progress_ratio = 1.0;
                            view.installed_dir = Some(report.install_dir);
                            view.install_warnings = report.warnings;
                            view.status_text = String::from("Installation complete");
                            view.stage = WizardStage::InstallComplete;
                        }
                        WorkerEvent::UninstallDone(pending_dir) => {
                            view.progress_ratio = 1.0;
                            if let Some(dir) = pending_dir {
                                if let Ok(mut guard) = view.pending_self_delete.lock() {
                                    guard.arm(dir);
                                }
                            }
                            view.status_text = String::from("UpscalePeak has been uninstalled.");
                            view.stage = WizardStage::UninstallComplete;
                        }
                        WorkerEvent::Failed(err) => {
                            view.last_error_is_permission = is_permission_error_message(&err);
                            view.error_message = Some(err);
                            view.stage = WizardStage::Error;
                        }
                    }
                    cx.notify();
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn finish_and_quit(&self, cx: &mut App) {
        flush_pending_self_delete(&self.pending_self_delete);
        cx.quit();
    }

    fn render_header(&self, colors: &StudioColors) -> AnyElement {
        let subtitle = if self.cli.uninstall {
            format!("Uninstaller • v{}", env!("CARGO_PKG_VERSION"))
        } else {
            format!("v{} • Windows x64 Setup", env!("CARGO_PKG_VERSION"))
        };

        div()
            .w_full()
            .px_6()
            .py_4()
            .bg(colors.header_bg)
            .border_b_1()
            .border_color(colors.border)
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(img("icons/icon-128.png").size(px(38.0)).rounded_xl())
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
                                    .child(if self.cli.uninstall {
                                        "Uninstall UpscalePeak"
                                    } else {
                                        "UpscalePeak Setup"
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_secondary)
                                    .child(subtitle),
                            ),
                    ),
            )
            .into_any_element()
    }
}

impl Render for InstallerWizard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.cli.smoke_test && !self.smoke_quit_scheduled {
            self.smoke_quit_scheduled = true;
            window.on_next_frame(|_, cx| {
                cx.quit();
            });
        }

        let colors = StudioColors::dark();
        let stage_key = self.stage;

        let body: AnyElement = match self.stage {
            WizardStage::ConfigureInstall => {
                let elevation_warning = self.cached_elevation_warning.clone();
                let missing_payload = !self.has_embedded_payload;

                div()
                    .id("wizard-configure-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_6()
                    .flex()
                    .flex_col()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(
                                div()
                                    .min_w_0()
                                    .whitespace_normal()
                                    .text_sm()
                                    .text_color(colors.text_secondary)
                                    .child("Install UpscalePeak AI Image Upscaler with bundled Vulkan NCNN runtime and 10 neural upscaling models."),
                            )
                            .when(missing_payload, |col| {
                                col.child(
                                    div()
                                        .id("missing-payload-warning")
                                        .p_3p5()
                                        .rounded_xl()
                                        .bg(colors.danger_bg)
                                        .border_1()
                                        .border_color(colors.danger)
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(colors.danger)
                                                .child("Unpacked Installer Stub"),
                                        )
                                        .child(
                                            div()
                                                .min_w_0()
                                                .whitespace_normal()
                                                .text_xs()
                                                .text_color(colors.text_primary)
                                                .child("No embedded payload was found in this executable. Please run dist\\UpscalePeak-1.0.0-Setup-x64.exe to install."),
                                        ),
                                )
                            })
                            .child(
                                div()
                                    .p_4()
                                    .rounded_xl()
                                    .bg(colors.sidebar_bg)
                                    .border_1()
                                    .border_color(colors.border)
                                    .flex()
                                    .flex_col()
                                    .gap_2p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(colors.text_secondary)
                                            .child("Destination Folder"),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2p5()
                                            .child(self.path_input.clone())
                                            .child(action_button(
                                                "btn-browse",
                                                "Browse...",
                                                BtnStyle::Secondary,
                                                false,
                                                &colors,
                                                cx.listener(|this, _, window, cx| {
                                                    this.browse_install_dir(window, cx);
                                                }),
                                            )),
                                    )
                                    .when_some(elevation_warning, |card, warn_msg| {
                                        card.child(
                                            div()
                                                .id("install-dir-elevation-warning")
                                                .p_3()
                                                .rounded_xl()
                                                .bg(colors.warning_bg)
                                                .border_1()
                                                .border_color(colors.warning)
                                                .flex()
                                                .flex_wrap()
                                                .items_center()
                                                .justify_between()
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w(px(220.0))
                                                        .whitespace_normal()
                                                        .text_xs()
                                                        .text_color(colors.warning)
                                                        .child(warn_msg),
                                                )
                                                .child(action_button(
                                                    "btn-restart-admin",
                                                    "Restart as Administrator",
                                                    BtnStyle::Secondary,
                                                    false,
                                                    &colors,
                                                    cx.listener(|this, _, _, cx| {
                                                        this.restart_elevated(cx);
                                                    }),
                                                )),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .p_4()
                                    .rounded_xl()
                                    .bg(colors.sidebar_bg)
                                    .border_1()
                                    .border_color(colors.border)
                                    .flex()
                                    .flex_col()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(colors.text_secondary)
                                            .mb_1()
                                            .child("Shortcuts"),
                                    )
                                    .child(shortcut_checkbox(
                                        "chk-desktop",
                                        "Create Desktop Shortcut",
                                        self.create_desktop_shortcut,
                                        &colors,
                                        cx.listener(|this, _, _, cx| {
                                            this.create_desktop_shortcut = !this.create_desktop_shortcut;
                                            cx.notify();
                                        }),
                                    ))
                                    .child(shortcut_checkbox(
                                        "chk-start-menu",
                                        "Create Start Menu Shortcut",
                                        self.create_start_menu_shortcut,
                                        &colors,
                                        cx.listener(|this, _, _, cx| {
                                            this.create_start_menu_shortcut =
                                                !this.create_start_menu_shortcut;
                                            cx.notify();
                                        }),
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_end()
                            .gap_3()
                            .pt_2()
                            .child(action_button(
                                "btn-cancel",
                                "Cancel",
                                BtnStyle::Secondary,
                                false,
                                &colors,
                                |_, _, cx| cx.quit(),
                            ))
                            .child(action_button(
                                "btn-install",
                                "Install",
                                BtnStyle::Primary,
                                missing_payload,
                                &colors,
                                cx.listener(|this, _, _, cx| {
                                    this.start_install(cx);
                                }),
                            )),
                    )
                    .into_any_element()
            }

            WizardStage::Installing | WizardStage::Uninstalling => {
                let pct = (self.progress_ratio * 100.0).round() as u32;
                let heading = if self.stage == WizardStage::Installing {
                    "Installing UpscalePeak..."
                } else {
                    "Uninstalling UpscalePeak..."
                };

                div()
                    .flex_1()
                    .p_6()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap_4()
                    .child(
                        div()
                            .p_6()
                            .rounded_2xl()
                            .bg(colors.sidebar_bg)
                            .border_1()
                            .border_color(colors.border)
                            .flex()
                            .flex_col()
                            .gap_3p5()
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
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(colors.text_primary)
                                            .child(heading),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(colors.accent_highlight)
                                            .child(format!("{pct}%")),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .h(px(10.0))
                                    .rounded_full()
                                    .bg(colors.surface_bg)
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h_full()
                                            .w(relative(self.progress_ratio.clamp(0.0, 1.0)))
                                            .rounded_full()
                                            .bg(colors.accent_highlight)
                                            .with_animation(
                                                "installer-progress-pulse",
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
                                            .truncate()
                                            .text_xs()
                                            .text_color(colors.text_secondary)
                                            .child(self.status_text.clone()),
                                    )
                                    .when(self.files_done > 0, |d| {
                                        d.child(
                                            div()
                                                .text_xs()
                                                .text_color(colors.text_muted)
                                                .child(format!("{} files", self.files_done)),
                                        )
                                    }),
                            ),
                    )
                    .into_any_element()
            }

            WizardStage::InstallComplete => {
                let installed_str = self
                    .installed_dir
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                let launch_dir = self.installed_dir.clone();
                let warnings = self.install_warnings.clone();

                div()
                    .id("wizard-done-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_6()
                    .flex()
                    .flex_col()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(
                                div()
                                    .p_6()
                                    .rounded_2xl()
                                    .bg(colors.sidebar_bg)
                                    .border_1()
                                    .border_color(colors.border)
                                    .flex()
                                    .flex_col()
                                    .gap_3()
                                    .child(
                                        div()
                                            .self_start()
                                            .px_3()
                                            .py_1()
                                            .rounded_full()
                                            .bg(colors.success_bg)
                                            .border_1()
                                            .border_color(colors.success)
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(colors.success)
                                            .child("INSTALLATION COMPLETE"),
                                    )
                                    .child(
                                        div()
                                            .text_base()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(colors.text_primary)
                                            .child("UpscalePeak is ready to use."),
                                    )
                                    .child(
                                        div()
                                            .min_w_0()
                                            .whitespace_normal()
                                            .text_xs()
                                            .text_color(colors.text_secondary)
                                            .child(format!("Installed to: {installed_str}")),
                                    ),
                            )
                            .when(!warnings.is_empty(), |col| {
                                col.child(
                                    div()
                                        .p_3p5()
                                        .rounded_xl()
                                        .bg(colors.warning_bg)
                                        .border_1()
                                        .border_color(colors.warning)
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .children(warnings.into_iter().map(|w| {
                                            div()
                                                .min_w_0()
                                                .whitespace_normal()
                                                .text_xs()
                                                .text_color(colors.warning)
                                                .child(w)
                                        })),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_end()
                            .gap_3()
                            .child(action_button(
                                "btn-close-done",
                                "Close",
                                BtnStyle::Secondary,
                                false,
                                &colors,
                                |_, _, cx| cx.quit(),
                            ))
                            .child(action_button(
                                "btn-launch-app",
                                "Launch UpscalePeak",
                                BtnStyle::Primary,
                                false,
                                &colors,
                                move |_, _, cx| {
                                    if let Some(dir) = &launch_dir {
                                        let _ = launch_installed_app(dir);
                                    }
                                    cx.quit();
                                },
                            )),
                    )
                    .into_any_element()
            }

            WizardStage::ConfirmUninstall => {
                let target_preview = self.path_input.read(cx).text().to_string();
                div()
                    .flex_1()
                    .p_6()
                    .flex()
                    .flex_col()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .p_6()
                            .rounded_2xl()
                            .bg(colors.sidebar_bg)
                            .border_1()
                            .border_color(colors.border)
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(colors.text_primary)
                                    .child("Remove UpscalePeak from this computer?"),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .whitespace_normal()
                                    .text_xs()
                                    .text_color(colors.text_secondary)
                                    .child(format!(
                                        "This will remove application binaries, bundled AI models, shortcuts, and uninstall registration from: {target_preview}"
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_end()
                            .gap_3()
                            .child(action_button(
                                "btn-cancel-uninst",
                                "Cancel",
                                BtnStyle::Secondary,
                                false,
                                &colors,
                                |_, _, cx| cx.quit(),
                            ))
                            .child(action_button(
                                "btn-confirm-uninst",
                                "Uninstall",
                                BtnStyle::Danger,
                                false,
                                &colors,
                                cx.listener(|this, _, _, cx| {
                                    this.start_uninstall(cx);
                                }),
                            )),
                    )
                    .into_any_element()
            }

            WizardStage::UninstallComplete => div()
                .flex_1()
                .p_6()
                .flex()
                .flex_col()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .p_6()
                        .rounded_2xl()
                        .bg(colors.sidebar_bg)
                        .border_1()
                        .border_color(colors.border)
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(
                            div()
                                .self_start()
                                .px_3()
                                .py_1()
                                .rounded_full()
                                .bg(colors.success_bg)
                                .border_1()
                                .border_color(colors.success)
                                .text_xs()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(colors.success)
                                .child("UNINSTALLED"),
                        )
                        .child(
                            div()
                                .text_base()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(colors.text_primary)
                                .child("UpscalePeak has been removed."),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .whitespace_normal()
                                .text_xs()
                                .text_color(colors.text_secondary)
                                .child("All binaries, models, shortcuts, and registry entries have been cleaned up."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .child(action_button(
                            "btn-close-uninst",
                            "Close",
                            BtnStyle::Primary,
                            false,
                            &colors,
                            cx.listener(|this, _, _, cx| {
                                this.finish_and_quit(cx);
                            }),
                        )),
                )
                .into_any_element(),

            WizardStage::Error => {
                let err_msg = self
                    .error_message
                    .clone()
                    .unwrap_or_else(|| "Unknown installer error".to_string());
                let err_for_copy = err_msg.clone();
                let show_elevate = self.last_error_is_permission && !self.cli.uninstall;

                div()
                    .flex_1()
                    .min_h_0()
                    .p_6()
                    .flex()
                    .flex_col()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .id("wizard-error-box")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .p_5()
                            .rounded_2xl()
                            .bg(colors.danger_bg)
                            .border_1()
                            .border_color(colors.danger)
                            .flex()
                            .flex_col()
                            .gap_2p5()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(colors.danger)
                                    .child("Setup Error"),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .whitespace_normal()
                                    .text_xs()
                                    .text_color(colors.text_primary)
                                    .child(err_msg),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_end()
                            .gap_2p5()
                            .child(action_button(
                                "btn-copy-err",
                                "Copy Error",
                                BtnStyle::Secondary,
                                false,
                                &colors,
                                move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        err_for_copy.clone(),
                                    ));
                                },
                            ))
                            .when(!self.cli.uninstall, |row| {
                                row.child(action_button(
                                    "btn-back-err",
                                    "Back",
                                    BtnStyle::Secondary,
                                    false,
                                    &colors,
                                    cx.listener(|this, _, _, cx| {
                                        this.error_message = None;
                                        this.last_error_is_permission = false;
                                        this.stage = WizardStage::ConfigureInstall;
                                        cx.notify();
                                    }),
                                ))
                            })
                            .when(show_elevate, |row| {
                                row.child(action_button(
                                    "btn-elevate-err",
                                    "Run as Administrator",
                                    BtnStyle::Primary,
                                    false,
                                    &colors,
                                    cx.listener(|this, _, _, cx| {
                                        this.restart_elevated(cx);
                                    }),
                                ))
                            })
                            .child(action_button(
                                "btn-close-err",
                                "Close",
                                if show_elevate {
                                    BtnStyle::Secondary
                                } else {
                                    BtnStyle::Primary
                                },
                                false,
                                &colors,
                                |_, _, cx| cx.quit(),
                            )),
                    )
                    .into_any_element()
            }
        };

        let animated_body = div()
            .id(SharedString::from(format!("wizard-stage-{stage_key:?}")))
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(body)
            .with_animation(
                SharedString::from(format!("wizard-stage-anim-{stage_key:?}")),
                Animation::new(Duration::from_millis(200)).with_easing(ease_out_quint()),
                |el, delta| el.opacity(delta).mt(px((1.0 - delta) * 8.0)),
            );

        div()
            .id("installer-wizard-root")
            .size_full()
            .flex()
            .flex_col()
            .font_family("Poppins")
            .bg(colors.canvas_bg)
            .text_color(colors.text_primary)
            .child(self.render_header(&colors))
            .child(animated_body)
    }
}

#[derive(Debug, Default)]
pub(crate) struct PendingSelfDeleteState {
    pending_dir: Option<PathBuf>,
    scheduled: bool,
}

impl PendingSelfDeleteState {
    pub(crate) fn arm(&mut self, install_dir: PathBuf) {
        if !self.scheduled {
            self.pending_dir = Some(install_dir);
        }
    }

    pub(crate) fn take_if_ready(&mut self) -> Option<PathBuf> {
        if self.scheduled {
            return None;
        }
        let dir = self.pending_dir.take()?;
        self.scheduled = true;
        Some(dir)
    }
}

fn flush_pending_self_delete(state: &Arc<Mutex<PendingSelfDeleteState>>) {
    let maybe_dir = state.lock().ok().and_then(|mut guard| guard.take_if_ready());
    if let Some(dir) = maybe_dir {
        if let Ok(current_exe) = std::env::current_exe() {
            let _ = schedule_self_delete(&current_exe, &dir);
        }
    }
}

/// Launches the 680x500 GPUI installer/uninstaller wizard.
pub fn run_gui(cli: InstallerCli) {
    let title = if cli.uninstall {
        "Uninstall UpscalePeak"
    } else {
        "UpscalePeak Setup"
    };

    application().with_assets(InstallerAssets).run(move |cx: &mut App| {
        if let Err(err) = InstallerAssets::register_fonts(cx) {
            eprintln!("Failed to register embedded Poppins fonts: {err:#}");
            std::process::exit(1);
        }

        cx.set_app_identity("com.upscalepeak.Installer", "UpscalePeak Setup");
        register_text_input_keybindings(cx);

        let pending_self_delete = Arc::new(Mutex::new(PendingSelfDeleteState::default()));
        let pending_on_close = Arc::clone(&pending_self_delete);
        cx.on_window_closed(move |cx, _| {
            if cx.windows().is_empty() {
                flush_pending_self_delete(&pending_on_close);
                cx.quit();
            }
        })
        .detach();

        let bounds = WindowBounds::centered(None, size(px(680.0), px(500.0)), cx);
        let cli_for_view = cli.clone();
        let pending_for_view = Arc::clone(&pending_self_delete);
        if let Err(err) = cx.open_window(
            WindowOptions {
                window_bounds: Some(bounds),
                window_min_size: Some(size(px(680.0), px(500.0))),
                is_resizable: INSTALLER_WINDOW_RESIZABLE,
                titlebar: Some(TitlebarOptions {
                    title: Some(title.into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                ..Default::default()
            },
            move |window, cx| {
                cx.new(|cx| InstallerWizard::new(cli_for_view, pending_for_view, window, cx))
            },
        ) {
            eprintln!("Failed to open installer GPUI window: {err:#}");
            std::process::exit(1);
        }

        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pending_self_delete_schedules_once_after_uninstall_complete() {
        let mut state = PendingSelfDeleteState::default();
        assert_eq!(state.take_if_ready(), None);

        state.arm(PathBuf::from(r"C:\Temp\UpscalePeak"));
        assert_eq!(state.take_if_ready(), Some(PathBuf::from(r"C:\Temp\UpscalePeak")));
        // Second call (e.g., Close button + on_window_closed) must NOT schedule twice
        assert_eq!(state.take_if_ready(), None);
    }

    #[test]
    fn test_installer_window_non_resizable_and_elevation_warning_probe() {
        assert!(!INSTALLER_WINDOW_RESIZABLE);

        assert!(check_install_dir_requires_elevation(Path::new(
            r"C:\Program Files\UpscalePeak"
        ))
        .is_some());
        assert!(check_install_dir_requires_elevation(Path::new(
            r"C:\Program Files (x86)\UpscalePeak"
        ))
        .is_some());

        let writable_dir = std::env::temp_dir()
            .join(format!("upscalepeak_inst_probe_{}", std::process::id()))
            .join("UpscalePeak");
        assert_eq!(check_install_dir_requires_elevation(&writable_dir), None);
    }
}
