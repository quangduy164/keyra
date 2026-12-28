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
mod input;
mod model;
mod picker;
mod render;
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
const ROWS: usize = 4;
const WIDTH: i32 = 520;
const LIST_Y: i32 = 68;
const ROW_H: i32 = 40;
fn icon_side(width: i32) -> u32 {
    ((22 * width + WIDTH / 2) / WIDTH) as u32
}
const FOOTER_H: i32 = 44;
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
    button_state: Cell<(bool, [bool; ROWS])>,
    previous: HWND,
    search: Search,
    buttons: [HWND; 2 + ROWS],
}
impl Launcher {
    pub fn new() -> Result<Self, String> {
        load_inter();
        let history = search::HistoryWriter::new().map_err(|e| e.to_string())?;
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                w!("STATIC"),
                w!("Keyra Search"),
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                WIDTH,
                HEIGHT,
                null_mut(),
                null_mut(),
                null_mut(),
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
            if edit.is_null() || SetWindowSubclass(hwnd, Some(proc), 1, 0) == 0 {
                DestroyWindow(hwnd);
                return Err("Không tạo được ô tìm kiếm".into());
            }
            SendMessageW(edit, 197, 160, 0); // EM_SETLIMITTEXT
            SendMessageW(edit, 5377, 1, w!("Tìm ứng dụng và tệp…") as isize); // EM_SETCUEBANNER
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
                button_state: Cell::default(),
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
            let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(self.previous).max(96) as i32;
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
            if self.layout_width != width {
                self.layout_height.set(0);
                for (i, &btn) in self.buttons.iter().enumerate() {
                    let (x, y, w) = match i {
                        0 => (470, 13, 32),
                        1 => (356, 13, 104),
                        _ => (449, LIST_Y + 5 + (i as i32 - 2) * ROW_H, 50),
                    };
                    MoveWindow(btn, s(x), s(y), s(w), s(if i >= 2 { 30 } else { 32 }), 1);
                    if i == 0 {
                        ShowWindow(btn, SW_SHOWNA);
                    }
                }
                let f = font(s(20), 400);
                SendMessageW(self.edit, WM_SETFONT, f as usize, 1);
                if !self.font.is_null() {
                    DeleteObject(self.font);
                }
                self.font = f;
                self.layout_width = width;
            }
            MODEL.with_borrow_mut(|m| {
                m.files_only = false;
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
    fn redraw(&self) {
        self.cancel_lookup();
        MODEL.with_borrow_mut(|m| m.error = None);
        self.refresh_rows();
    }
    fn refresh_rows(&self) {
        let (files_only, footer, remove) = MODEL.with_borrow_mut(|m| {
            let visible = &m.rows[m.top..(m.top + ROWS).min(m.rows.len())];
            if visible != m.inspecting {
                let missing: Vec<_> = visible
                    .iter()
                    .filter(|i| {
                        !m.icons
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
                m.files_only,
                m.footer_y(),
                std::array::from_fn::<_, ROWS, _>(|i| {
                    m.files_only && m.rows.get(m.top + i).is_some_and(|item| !item.app)
                }),
            )
        });
        unsafe {
            let (old_mode, old_remove) = self.button_state.replace((files_only, remove));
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
                let shape = CreateRoundRectRgn(0, 0, width + 1, height + 1, s(34), s(34));
                if SetWindowRgn(self.hwnd, shape, 1) == 0 {
                    DeleteObject(shape);
                }
            }
            if old_mode != files_only || old_height == 0 {
                MoveWindow(
                    self.edit,
                    s(55),
                    s(16),
                    s(if files_only { 290 } else { 400 }),
                    s(28),
                    1,
                );
                let cue = if files_only {
                    w!("Tìm trong tệp đã thêm…")
                } else {
                    w!("Tìm ứng dụng và tệp…")
                };
                SendMessageW(self.edit, 5377, 1, cue as isize);
                InvalidateRect(self.buttons[0], null(), 0);
                ShowWindow(
                    self.buttons[1],
                    if files_only { SW_SHOWNA } else { SW_HIDE },
                );
                SetWindowTextW(
                    self.buttons[0],
                    if files_only {
                        w!("‹ Tất cả")
                    } else {
                        w!("Quản lý tệp")
                    },
                );
            }
            for ((button, visible), old) in self.buttons[2..].iter().zip(remove).zip(old_remove) {
                if old == visible {
                    continue;
                }
                ShowWindow(*button, if visible { SW_SHOWNA } else { SW_HIDE });
            }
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
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
        }
    }
}

unsafe extern "system" fn proc(
    hwnd: HWND,
    msg: u32,
    w: usize,
    l: isize,
    _: usize,
    _: usize,
) -> isize {
    unsafe {
        match msg {
            WM_ERASEBKGND => return 1,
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
        DefSubclassProc(hwnd, msg, w, l)
    }
}
