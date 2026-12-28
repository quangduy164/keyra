//! Native keyboard launcher. Only the edit control receives typed input.
use crate::{
    overlay::Overlay,
    search::{self, Item, Search},
    ui::*,
    wide,
};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    process::Command,
    ptr::{null, null_mut},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, RECT},
        Graphics::Gdi::*,
        UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

mod actions;
mod canvas;
mod input;
#[cfg(test)]
mod memory;
mod model;
mod picker;
mod render;
mod settings;
#[cfg(test)]
mod tests;
use picker::pick;
use render::{draw, paint_button};
pub const ICONS: u32 = WM_APP + 17;
pub const RESOLVED: u32 = WM_APP + 16;
const LOOKUP_TIMER: usize = 94;
const IDLE_TIMER: usize = 95;
pub const STATUS: u32 = WM_APP + 15;
pub const RESULTS: u32 = WM_APP + 11;
const CHANGED: u32 = WM_APP + 12;
const BLUR: u32 = WM_APP + 13;
const CLOSE: u32 = WM_APP + 18;
const ROWS: usize = 4;
const WIDTH: i32 = 520;
const LIST_Y: i32 = 68;
const ROW_H: i32 = 46;
fn icon_side(width: i32) -> u32 {
    ((22 * width + WIDTH / 2) / WIDTH) as u32
}
const FOOTER_H: i32 = 42;
const HEIGHT: i32 = LIST_Y + ROW_H * ROWS as i32 + FOOTER_H;

const FILES: usize = 101;
const ADD: usize = 102;
const REMOVE: usize = 103;
const ACTION: u32 = WM_APP + 14;

fn button(parent: HWND, id: usize, label: &str) -> HWND {
    unsafe {
        CreateWindowExW(
            0,
            w!("BUTTON"),
            wide(label).as_ptr(),
            WS_CHILD | WS_TABSTOP | (BS_OWNERDRAW | BS_NOTIFY) as u32,
            0,
            0,
            0,
            0,
            parent,
            id as _,
            null_mut(),
            null(),
        )
    }
}

#[derive(Default)]
struct Model {
    usage: search::Usage,
    icons: std::collections::HashMap<String, Option<Icon>>,
    apps: Vec<Item>,
    files: Vec<Item>,
    rows: Vec<Item>,
    query: String,
    selected: usize,
    top: usize,
    loaded: bool,
    catalog_error: bool,
    states: std::collections::HashMap<String, search::Status>,
    inspecting: Vec<Item>,
    error: Option<&'static str>,
    files_only: bool,
    hover: Option<usize>,
    hot: usize,
    settings: bool,
    key_row: usize,
    recording: bool,
}
thread_local! {static MODEL:RefCell<Model>=RefCell::default();}
pub struct Launcher {
    history: search::HistoryWriter,
    pending: RefCell<Option<Arc<AtomicBool>>>,
    hwnd: HWND,
    edit: HWND,
    font: HFONT,
    layout_width: i32,
    layout_height: Cell<i32>,
    // 0 search, 1 files, 2 shortcuts.
    mode: Cell<u8>,
    key_change: RefCell<Option<crate::bindings::Bindings>>,
    previous: HWND,
    search: Search,
    buttons: [HWND; 2 + ROWS],
}
impl Launcher {
    pub fn new() -> Result<Self, String> {
        load_inter();
        let history = search::HistoryWriter::new().map_err(|e| e.to_string())?;
        unsafe {
            // STATIC repaints its caption directly on WM_ENABLE when a modal
            // picker closes, bypassing WM_PAINT. Own the client area instead.
            use windows_sys::Win32::{
                Foundation::{ERROR_CLASS_ALREADY_EXISTS, GetLastError},
                System::LibraryLoader::GetModuleHandleW,
            };
            let instance = GetModuleHandleW(null());
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                lpszClassName: w!("Keyra.Launcher.Window"),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                class.lpszClassName,
                w!("Keyra Search"),
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                WIDTH,
                HEIGHT,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if hwnd.is_null() {
                return Err("Không mở được cửa sổ tìm kiếm".into());
            }
            let edit = CreateWindowExW(
                0,
                w!("EDIT"),
                w!(""),
                WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32,
                58,
                21,
                536,
                35,
                hwnd,
                null_mut(),
                null_mut(),
                null(),
            );
            if edit.is_null() || SetWindowSubclass(edit, Some(render::edit_proc), 1, 0) == 0 {
                DestroyWindow(hwnd);
                return Err("Không tạo được ô tìm kiếm".into());
            }
            SendMessageW(edit, 197, 160, 0); // EM_SETLIMITTEXT
            let buttons = std::array::from_fn(|i| {
                button(
                    hwnd,
                    FILES + i,
                    match i {
                        0 => "Quản lý tệp",
                        1 => "+ Thêm tệp",
                        _ => "Gỡ",
                    },
                )
            });
            if buttons.iter().any(|b| b.is_null()) {
                DestroyWindow(hwnd);
                return Err("Không tạo được nút quản lý tệp".into());
            }
            let search = Search::new(hwnd as usize);
            MODEL.with_borrow_mut(|m| m.usage = search::HistoryWriter::load());
            let _ = search.refresh.send(());
            if let Ok(files) = search::load() {
                MODEL.with_borrow_mut(|m| m.files = files);
            }
            Ok(Self {
                history,
                pending: RefCell::default(),
                hwnd,
                edit,
                previous: null_mut(),
                font: null_mut(),
                layout_width: 0,
                layout_height: Cell::default(),
                mode: Cell::default(),
                key_change: RefCell::default(),
                search,
                buttons,
            })
        }
    }
    fn visible(&self) -> bool {
        unsafe { IsWindowVisible(self.hwnd) != 0 }
    }
    fn cancel_lookup(&self) {
        if let Some(cancelled) = self.pending.take() {
            cancelled.store(true, Ordering::Release);
            unsafe {
                KillTimer(self.hwnd, LOOKUP_TIMER);
            }
        }
    }
    pub fn hide(&mut self) {
        self.cancel_lookup();
        if !self.visible() {
            return;
        }
        self.search.inspect(Vec::new());
        crate::keyboard::record(false);
        MODEL.with_borrow_mut(|m| {
            m.settings = false;
            m.recording = false;
        });
        unsafe {
            let restore = GetForegroundWindow() == self.hwnd;
            ShowWindow(self.hwnd, SW_HIDE);
            SetTimer(self.hwnd, IDLE_TIMER, 15000, None);
            SetWindowTextW(self.edit, w!(""));
            if restore && !self.previous.is_null() {
                SetForegroundWindow(self.previous);
            }
        }
    }
    pub fn toggle(&mut self) {
        if self.visible() {
            self.hide();
            return;
        }
        let Some(info) = Overlay::monitor() else {
            return;
        };
        unsafe {
            KillTimer(self.hwnd, IDLE_TIMER);
            self.previous = GetForegroundWindow();
            let r = info.rcWork;
            let dpi = Overlay::dpi();
            let width = (WIDTH * dpi / 96)
                .min(r.right - r.left)
                .min((r.bottom - r.top) * WIDTH / HEIGHT);
            let s = |x: i32| x * width / WIDTH;
            let height = s(HEIGHT);
            let x = r.left + (r.right - r.left - width) / 2;
            let y = r.top + (r.bottom - r.top - height) / 2;
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE,
            );
            self.resize_controls(width);
            MODEL.with_borrow_mut(|m| {
                m.files_only = false;
                m.settings = false;
                m.recording = false;
                m.hover = None;
                m.hot = 0;
                m.states.clear();
                m.inspecting.clear();
            });
            let _ = self.search.refresh.send(());
            self.query(String::new());
            ShowWindow(self.hwnd, SW_SHOW);
            SetForegroundWindow(self.hwnd);
            SetFocus(self.edit);
        }
    }
    fn resize_controls(&mut self, width: i32) {
        unsafe {
            if self.layout_width != width {
                self.layout_height.set(0);
                let s = |x: i32| x * width / WIDTH;
                for (i, &btn) in self.buttons.iter().enumerate() {
                    let (x, y, w) = match i {
                        0 => (470, 13, 32),
                        1 => (399, 13, 104),
                        _ => (468, LIST_Y + 6 + (i as i32 - 2) * ROW_H, 30),
                    };
                    MoveWindow(btn, s(x), s(y), s(w), s(if i >= 2 { 30 } else { 32 }), 1);
                    if i == 0 {
                        ShowWindow(btn, SW_SHOWNA);
                    }
                }
                let f = font(s(17), 400);
                SendMessageW(self.edit, WM_SETFONT, f as usize, 1);
                if !self.font.is_null() {
                    DeleteObject(self.font);
                }
                self.font = f;
                self.layout_width = width;
            }
        }
    }
    fn redraw(&self) {
        self.cancel_lookup();
        MODEL.with_borrow_mut(|m| m.error = None);
        self.refresh_rows();
    }
    fn sync_buttons(&self) {
        let visible = MODEL.with_borrow(|m| {
            std::array::from_fn::<_, ROWS, _>(|i| {
                m.files_only
                    && m.rows.get(m.top + i).is_some_and(|item| !item.app)
                    && (m.selected == m.top + i
                        || m.hover == Some(i)
                        || unsafe { GetFocus() } == self.buttons[i + 2])
            })
        });
        for (&btn, show) in self.buttons[2..].iter().zip(visible) {
            unsafe {
                if show != ((GetWindowLongW(btn, GWL_STYLE) as u32 & WS_VISIBLE) != 0) {
                    ShowWindow(btn, if show { SW_SHOWNA } else { SW_HIDE });
                }
                if show {
                    InvalidateRect(btn, null(), 0);
                }
            }
        }
    }
    fn refresh_rows(&self) {
        let (mode, footer) = MODEL.with_borrow_mut(|m| {
            let visible = &m.rows[m.top..(m.top + ROWS).min(m.rows.len())];
            if visible != m.inspecting {
                let missing: Vec<_> = visible
                    .iter()
                    .filter(|i| {
                        !render::document_icon(i)
                            && !m
                                .icons
                                .contains_key(&Icon::key(i, icon_side(self.layout_width)))
                    })
                    .cloned()
                    .collect();
                if !missing.is_empty() {
                    self.search.icons(icon_side(self.layout_width), missing);
                }
                m.inspecting = visible.to_vec();
                self.search.inspect(visible.to_vec());
            }
            (
                if m.settings { 2 } else { m.files_only as u8 },
                m.footer_y(),
            )
        });
        unsafe {
            let old_mode = self.mode.replace(mode);
            let width = self.layout_width;
            if width == 0 {
                return;
            }
            let s = |v: i32| v * width / WIDTH;
            let height = s(footer + FOOTER_H);
            let old_height = self.layout_height.replace(height);
            if old_height != height {
                SetWindowPos(
                    self.hwnd,
                    null_mut(),
                    0,
                    0,
                    width,
                    height,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER,
                );
                // Prefer compositor anti-aliased corners. A custom region would
                // opt us out of DWM rounding, so use one only on older Windows.
                use windows_sys::Win32::Graphics::Dwm::*;
                let corner = DWMWCP_ROUND;
                if DwmSetWindowAttribute(
                    self.hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                    (&raw const corner).cast(),
                    4,
                ) < 0
                {
                    let shape = CreateRoundRectRgn(0, 0, width + 1, height + 1, s(18), s(18));
                    if SetWindowRgn(self.hwnd, shape, 1) == 0 {
                        DeleteObject(shape);
                    }
                }
            }
            if old_mode != mode || old_height == 0 {
                MoveWindow(
                    self.buttons[0],
                    s(if mode != 0 { 14 } else { 470 }),
                    s(13),
                    s(32),
                    s(32),
                    1,
                );
                MoveWindow(
                    self.edit,
                    s(55),
                    s(18),
                    // The shortcut screen keeps focus here but shows a title.
                    s([400, 330, 0][mode as usize]),
                    s(28),
                    1,
                );
                InvalidateRect(self.edit, null(), 1);
                InvalidateRect(self.buttons[0], null(), 0);
                ShowWindow(self.buttons[1], if mode != 0 { SW_SHOWNA } else { SW_HIDE });
                InvalidateRect(self.buttons[1], null(), 0);
                SetWindowTextW(
                    self.buttons[0],
                    if mode != 0 {
                        w!("‹ Tất cả")
                    } else {
                        w!("Quản lý tệp")
                    },
                );
            }
            self.sync_buttons();
            InvalidateRect(self.hwnd, null(), 0);
        }
    }
}
#[cfg(test)]
thread_local! { static BENCH_LOOKUP: std::cell::Cell<bool> = const {std::cell::Cell::new(false)}; }

impl Drop for Launcher {
    fn drop(&mut self) {
        self.cancel_lookup();
        unsafe {
            DestroyWindow(self.hwnd);
            canvas::release();
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
        }
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe {
        match msg {
            WM_ERASEBKGND => return 1,
            WM_CLOSE => {
                // The launcher is reused across invocations, including Alt+F4.
                PostMessageW(hwnd, CLOSE, 0, 0);
                return 0;
            }
            WM_DRAWITEM if l != 0 => {
                paint_button(&*(l as *const windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT));
                return 1;
            }
            WM_COMMAND
                if w >> 16 == BN_CLICKED as usize
                    && (FILES..REMOVE + ROWS).contains(&(w & 0xffff)) =>
            {
                PostMessageW(hwnd, ACTION, w & 0xffff, 0);
                return 0;
            }
            WM_COMMAND if matches!((w >> 16) as u32, BN_SETFOCUS | BN_KILLFOCUS) => {
                InvalidateRect(hwnd, null(), 0);
            }
            WM_COMMAND if (w >> 16) == EN_CHANGE as usize => {
                // Clear the entire custom placeholder on the first typed glyph.
                InvalidateRect(l as HWND, null(), 1);
                PostMessageW(hwnd, CHANGED, 0, 0);
            }
            WM_ACTIVATE if w & 0xffff == 0 => {
                PostMessageW(hwnd, BLUR, 0, 0);
            }
            WM_CTLCOLOREDIT => {
                let dc = w as HDC;
                SetTextColor(dc, FG);
                SetBkColor(dc, BG);
                SetDCBrushColor(dc, BG);
                return GetStockObject(DC_BRUSH) as isize;
            }
            WM_PRINTCLIENT if w != 0 => {
                let mut r = RECT::default();
                GetClientRect(hwnd, &mut r);
                MODEL.with_borrow(|m| draw(w as HDC, r, m));
                return 0;
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                let mut r = RECT::default();
                GetClientRect(hwnd, &mut r);
                MODEL.with_borrow(|m| draw(dc, r, m));
                EndPaint(hwnd, &ps);
                return 0;
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, w, l)
    }
}
