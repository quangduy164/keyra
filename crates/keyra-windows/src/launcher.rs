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

pub const ICONS: u32 = WM_APP + 17;
pub const RESOLVED: u32 = WM_APP + 16;
const LOOKUP_TIMER: usize = 94;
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

fn paint_button(d: &windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT) {
    use windows_sys::Win32::UI::Controls::{ODS_FOCUS, ODS_SELECTED};
    let dc = d.hDC;
    let mut rect = d.rcItem;
    let id = d.CtlID as usize;
    let (bg, fg) = match id {
        ADD => (ACTIVE, ACCENT),
        FILES => (BG, MUTED),
        _ => (DANGER_BG, DANGER),
    };
    unsafe {
        let saved = SaveDC(dc);
        SetDCBrushColor(dc, BG);
        FillRect(dc, &rect, GetStockObject(DC_BRUSH));
        let unit = |v: i32| v * rect.bottom / 32;
        rounded(
            dc,
            rect,
            unit(8),
            if d.itemState & ODS_SELECTED != 0 {
                ACTIVE
            } else {
                bg
            },
            if d.itemState & ODS_FOCUS != 0 {
                ACCENT
            } else {
                bg
            },
        );
        if id == FILES {
            let glyph = symbol(unit(18));
            SelectObject(dc, glyph);
            SetTextColor(dc, fg);
            SetBkMode(dc, TRANSPARENT as i32);
            let back = MODEL.with_borrow(|m| m.files_only);
            DrawTextW(
                dc,
                if back { w!("\u{e72b}") } else { w!("\u{f12b}") },
                -1,
                &mut rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            RestoreDC(dc, saved);
            DeleteObject(glyph);
            return;
        }
        let f = font((rect.bottom * 14 + 16) / 32, 600);
        SelectObject(dc, f);
        SetTextColor(dc, fg);
        SetBkMode(dc, TRANSPARENT as i32);
        let mut label = [0u16; 48];
        let len = GetWindowTextW(d.hwndItem, label.as_mut_ptr(), 48);
        DrawTextW(
            dc,
            label.as_ptr(),
            len,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        RestoreDC(dc, saved);
        DeleteObject(f);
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
impl Model {
    fn footer_y(&self) -> i32 {
        let rows = if self.rows.is_empty() {
            2
        } else {
            self.rows.len().min(ROWS)
        };
        LIST_Y + rows as i32 * ROW_H
    }

    fn filter(&mut self, reset: bool) {
        let old = if reset {
            None
        } else {
            self.rows.get(self.selected)
        };
        let next = search::rank(
            if self.files_only { &[] } else { &self.apps },
            &self.files,
            &self.query,
            &self.usage,
        );
        self.selected = old
            .and_then(|entry| next.iter().position(|r| r == entry))
            .unwrap_or(0);
        self.rows = next;
        self.scroll();
    }
    fn catalog(&mut self, update: Vec<Item>, visible: bool) {
        self.loaded = true;
        self.catalog_error = update.is_empty();
        if !self.catalog_error {
            self.apps = update;
            if visible {
                self.filter(false);
            }
        }
    }
    fn scroll(&mut self) {
        self.top = self
            .top
            .min(self.selected)
            .max((self.selected + 1).saturating_sub(ROWS));
    }
    fn step(&mut self, down: bool) {
        if self.rows.is_empty() {
            return;
        }
        let n = self.rows.len();
        self.selected = if down {
            (self.selected + 1) % n
        } else {
            (self.selected + n - 1) % n
        };
        self.scroll();
    }
}
thread_local! {static MODEL:RefCell<Model>=RefCell::default();}
fn picked(buf: &[u16]) -> Vec<Item> {
    let mut parts = buf
        .split(|&v| v == 0)
        .take_while(|p| !p.is_empty())
        .map(String::from_utf16);
    let Some(Ok(first)) = parts.next() else {
        return vec![];
    };
    let path = std::path::Path::new(&first);
    let mut names = parts.peekable();
    if names.peek().is_none() {
        return search::file(path).into_iter().collect();
    }
    names
        .flatten()
        .filter_map(|name| search::file(&path.join(name)))
        .collect()
}

fn pick(owner: HWND) -> Vec<Item> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut buffer = vec![0u16; 65536];
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrTitle: w!("Thêm tệp vào Keyra"),
        lpstrFilter: w!("Tất cả tệp\0*.*\0"),
        lpstrFile: buffer.as_mut_ptr(),
        nMaxFile: buffer.len() as u32,
        Flags: OFN_EXPLORER
            | OFN_ALLOWMULTISELECT
            | OFN_FILEMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT
            | OFN_NODEREFERENCELINKS,
        ..Default::default()
    };
    // The modal dialog borrows the buffer only for the duration of this call.
    unsafe {
        if GetOpenFileNameW(&mut dialog) == 0 {
            if CommDlgExtendedError() != 0 {
                crate::report_error("Không chọn được tệp. Hãy thử chọn ít tệp hơn.");
            }
            return vec![];
        }
    }
    picked(&buffer)
}

#[test]
fn failed_refresh_keeps_selection_and_recovers() {
    let original = search::file(std::path::Path::new(r"C:\B.txt")).unwrap();
    let extra = search::file(std::path::Path::new(r"C:\A.txt")).unwrap();
    let mut model = Model::default();
    model.catalog(vec![original.clone()], true);
    model.catalog(vec![], true);
    assert!(model.catalog_error);
    assert_eq!(model.rows[0], original);
    model.catalog(vec![extra, original.clone()], true);
    assert!(!model.catalog_error);
    assert_eq!(model.rows[model.selected], original);
}

#[test]
fn parses_picker_paths_with_spaces_and_unicode() {
    let single = picked(&wide("D:\\Đề án\\test data.pdf\0"));
    assert_eq!(single[0].name, "test data.pdf");
    let multi = picked(&wide("D:\\Đề án\0test data.pdf\0file hai.md\0"));
    assert_eq!(multi[0], single[0]);
    assert_eq!(multi[1].target, "D:\\Đề án\\file hai.md");
}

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
        let _ = self.search.inspect.send(Vec::new());
        unsafe {
            let restore = GetForegroundWindow() == self.hwnd;
            ShowWindow(self.hwnd, SW_HIDE);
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
                    let _ = self
                        .search
                        .load_icons
                        .send((icon_side(self.layout_width), missing));
                }
                m.inspecting = visible.to_vec();
                let _ = self.search.inspect.send(visible.to_vec());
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
    fn action(&self, id: usize) {
        self.sync_edit();
        unsafe {
            SetFocus(self.edit);
        }
        match id {
            FILES => {
                MODEL.with_borrow_mut(|m| m.files_only = !m.files_only);
                unsafe {
                    SetWindowTextW(self.edit, w!(""));
                }
                self.query(String::new());
            }
            ADD if MODEL.with_borrow(|m| m.files_only) => self.manage(true),
            id if (REMOVE..REMOVE + ROWS).contains(&id) => {
                let file = MODEL.with_borrow_mut(|m| {
                    let i = m.top + (id - REMOVE);
                    if m.files_only && m.rows.get(i).is_some_and(|item| !item.app) {
                        m.selected = i;
                        true
                    } else {
                        false
                    }
                });
                if file {
                    self.manage(false)
                }
            }
            _ => {}
        }
    }
    fn query(&self, q: String) {
        MODEL.with_borrow_mut(|m| {
            m.query = q;
            m.filter(true);
        });
        self.redraw();
    }
    fn sync_edit(&self) {
        let mut buf = [0u16; 161];
        let n = unsafe { GetWindowTextW(self.edit, buf.as_mut_ptr(), buf.len() as i32) };
        let q = String::from_utf16_lossy(&buf[..n as usize])
            .trim()
            .to_string();
        if MODEL.with_borrow(|m| m.query != q) {
            self.query(q)
        }
    }
    fn manage(&self, add: bool) {
        let mut files = match search::load() {
            Ok(files) => files,
            Err(_) => {
                crate::report_error("Không đọc được danh sách tệp Keyra.");
                return;
            }
        };
        let chosen = if add {
            let picked = pick(self.hwnd);
            unsafe {
                SetFocus(self.edit);
            }
            let Some(first) = picked.first().cloned() else {
                return;
            };
            for item in picked {
                if !files
                    .iter()
                    .any(|f| f.target.to_lowercase() == item.target.to_lowercase())
                {
                    files.push(item)
                }
            }
            Some(first)
        } else {
            let Some(item) =
                MODEL.with_borrow(|m| m.rows.get(m.selected).filter(|i| !i.app).cloned())
            else {
                return;
            };
            files.retain(|f| f.target != item.target);
            None
        };
        if search::save(&files).is_err() {
            crate::report_error("Không lưu được danh sách tệp Keyra.");
            return;
        }
        MODEL.with_borrow_mut(|m| {
            if chosen.is_none()
                && let Some(old) = m.rows.get(m.selected)
            {
                m.usage.remove(&old.target);
                self.history.save(&m.usage);
            }
            m.files = files;
            m.inspecting.clear();
            if chosen.is_some() {
                m.files_only = true;
                m.query.clear();
            }
            m.filter(true);
            if let Some(item) = chosen {
                m.selected = m
                    .rows
                    .iter()
                    .position(|i| i.target.eq_ignore_ascii_case(&item.target))
                    .unwrap_or(0);
                m.scroll();
            }
        });
        unsafe {
            if add {
                SetWindowTextW(self.edit, w!(""));
            }
        }
        self.redraw();
    }
    fn open(&mut self, new_window: bool) {
        self.sync_edit();
        let Some((item, query)) =
            MODEL.with_borrow(|m| m.rows.get(m.selected).map(|i| (i.clone(), m.query.clone())))
        else {
            return;
        };
        if new_window {
            self.cancel_lookup();
            self.launch_item(item, &query, true);
            return;
        }
        if self.pending.borrow().is_some() {
            return;
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        let app = item.app;
        let request = search::OpenRequest {
            item,
            query,
            cancelled: cancelled.clone(),
        };
        if unsafe { SetTimer(self.hwnd, LOOKUP_TIMER, 2500, None) } == 0 {
            self.error("Không thể tìm cửa sổ. Nhấn Enter để thử lại.");
            return;
        }
        if self.search.resolve.send(request).is_err() {
            unsafe {
                KillTimer(self.hwnd, LOOKUP_TIMER);
            }
            self.error("Không thể tìm cửa sổ. Dùng Ctrl + Enter để mở mới.");
            return;
        }
        self.pending.replace(Some(cancelled));
        if !app {
            self.error("Đang tìm cửa sổ tài liệu…   Esc: hủy");
        }
    }
    fn finish_open(&mut self, item: Item, found: Option<HWND>, query: &str) {
        #[cfg(test)]
        if BENCH_LOOKUP.get() {
            assert!(found.is_none());
            return;
        }
        if let Some(hwnd) = found {
            if crate::app_window::activate(hwnd) {
                self.opened(&item, query);
            } else {
                self.error("Không chuyển được cửa sổ. Nhấn Enter để thử lại.");
            }
            return;
        }
        self.launch_item(item, query, false);
    }
    fn launch_item(&mut self, item: Item, query: &str, new_window: bool) {
        if new_window && window_command(&item).is_some_and(|mut cmd| cmd.spawn().is_ok()) {
            self.opened(&item, query);
            return;
        }
        // Open only an enumerated Shell target or user-selected absolute path.
        // No shell command, argument parsing or query execution.
        let target = wide(&item.target);
        let result = unsafe {
            ShellExecuteW(
                null_mut(),
                w!("open"),
                target.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        };
        if result as isize <= 32 {
            self.error(if matches!(result as isize, 2 | 3) {
                "Không tìm thấy tệp. Kiểm tra đường dẫn hoặc thêm lại."
            } else {
                "Không mở được mục này. Kiểm tra ứng dụng mặc định."
            });
        } else {
            self.opened(&item, query);
        }
    }
    fn opened(&mut self, item: &Item, query: &str) {
        self.previous = null_mut();
        self.hide();
        MODEL.with_borrow_mut(|m| {
            m.usage.record(item, query);
            self.history.save(&m.usage);
        });
    }
    fn error(&self, message: &'static str) {
        MODEL.with_borrow_mut(|m| m.error = Some(message));
        unsafe {
            InvalidateRect(self.hwnd, null(), 0);
        }
    }
    pub fn process(&mut self, msg: &MSG) -> bool {
        if msg.hwnd == self.hwnd {
            match msg.message {
                ACTION => self.action(msg.wParam),
                WM_LBUTTONUP => {
                    let mut r = RECT::default();
                    unsafe {
                        GetClientRect(self.hwnd, &mut r);
                    }
                    let y = (msg.lParam >> 16) as i32 * WIDTH / r.right.max(1);
                    if (LIST_Y..LIST_Y + ROW_H * ROWS as i32).contains(&y) {
                        MODEL.with_borrow_mut(|m| {
                            let index = m.top + ((y - LIST_Y) / ROW_H) as usize;
                            if index < m.rows.len() {
                                m.selected = index;
                            }
                        });
                        unsafe {
                            SetFocus(self.edit);
                        }
                        self.redraw();
                    }
                }
                WM_TIMER if msg.wParam == LOOKUP_TIMER => {
                    if self.pending.borrow().is_some() {
                        self.cancel_lookup();
                        self.error("Tìm cửa sổ quá lâu. Nhấn Enter để thử lại.");
                    }
                }
                RESOLVED => {
                    while let Ok((request, found)) = self.search.resolved.try_recv() {
                        if request.cancelled.load(Ordering::Acquire) {
                            continue;
                        }
                        self.cancel_lookup();
                        if self.visible() && unsafe { GetForegroundWindow() } == self.hwnd {
                            let dest = found.map(|h| h as HWND);
                            self.finish_open(request.item, dest, &request.query);
                        }
                    }
                }
                ICONS => {
                    MODEL.with_borrow_mut(|m| {
                        for icons in self.search.icons.try_iter() {
                            if m.icons.len() + icons.len() > 128 {
                                m.icons.retain(|k, _| {
                                    m.inspecting
                                        .iter()
                                        .any(|i| Icon::key(i, icon_side(self.layout_width)) == *k)
                                });
                            }
                            m.icons.extend(icons);
                        }
                    });
                    if self.visible() {
                        unsafe {
                            InvalidateRect(self.hwnd, null(), 0);
                        }
                    }
                }
                STATUS => {
                    MODEL.with_borrow_mut(|m| {
                        for states in self.search.states.try_iter() {
                            if m.inspecting
                                .iter()
                                .map(|i| &i.target)
                                .eq(states.iter().map(|(path, _)| path))
                            {
                                m.states.extend(states);
                            }
                        }
                    });
                    if self.visible() {
                        unsafe {
                            InvalidateRect(self.hwnd, null(), 0);
                        }
                    }
                }
                RESULTS => {
                    let visible = self.visible();
                    MODEL.with_borrow_mut(|m| {
                        while let Ok(update) = self.search.results.try_recv() {
                            m.catalog(update, visible);
                        }
                    });
                    if visible {
                        // Catalog refreshes aren't user input. Keep the chosen
                        // document and its lookup deadline until it resolves.
                        self.refresh_rows();
                    }
                }
                CHANGED => {
                    if self.visible() {
                        self.sync_edit();
                    }
                }
                BLUR => {
                    if unsafe { GetForegroundWindow() } != self.hwnd {
                        self.hide()
                    }
                }
                _ => return false,
            }
            return true;
        }
        if msg.hwnd != self.edit && !self.buttons.contains(&msg.hwnd) {
            return false;
        }
        if msg.message == WM_MOUSEWHEEL {
            MODEL.with_borrow_mut(|m| m.step(((msg.wParam >> 16) as i16) < 0));
            self.redraw();
            return true;
        }
        if msg.message == WM_KEYDOWN && msg.wParam as u16 == VK_TAB {
            let mut order = vec![self.edit];
            order.extend(
                self.buttons
                    .iter()
                    .copied()
                    .filter(|&b| unsafe { IsWindowVisible(b) != 0 }),
            );
            let index = order.iter().position(|&h| h == msg.hwnd).unwrap_or(0);
            let step = if unsafe { GetKeyState(VK_SHIFT as i32) } < 0 {
                order.len() - 1
            } else {
                1
            };
            unsafe {
                SetFocus(order[(index + step) % order.len()]);
            }
            return true;
        }
        if msg.message == WM_KEYDOWN && msg.wParam as u16 == VK_RETURN {
            if msg.lParam & (1 << 30) == 0 {
                let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
                if msg.hwnd == self.edit {
                    self.open(ctrl);
                } else if !ctrl {
                    self.action(unsafe { GetDlgCtrlID(msg.hwnd) } as usize);
                }
            }
            return true;
        }
        if msg.hwnd != self.edit {
            if msg.message == WM_KEYDOWN && msg.wParam as u16 == VK_ESCAPE {
                self.hide();
                return true;
            }
            return false;
        }
        if msg.message == WM_KEYDOWN {
            let vk = msg.wParam as u16;
            match vk {
                VK_ESCAPE => self.hide(),
                VK_UP | VK_DOWN => {
                    self.sync_edit();
                    MODEL.with_borrow_mut(|m| m.step(vk == VK_DOWN));
                    self.redraw();
                }
                _ => return false,
            }
            return true;
        }
        false
    }
}
fn file_handler(file: &Path) -> Option<PathBuf> {
    let ext = wide(&format!(".{}", file.extension()?.to_str()?));
    let mut buf = vec![0u16; 32768];
    let mut len = buf.len() as u32;
    let hr = unsafe {
        AssocQueryStringW(
            ASSOCF_NOTRUNCATE,
            ASSOCSTR_EXECUTABLE,
            ext.as_ptr(),
            w!("open"),
            buf.as_mut_ptr(),
            &mut len,
        )
    };
    if hr != 0 || len < 2 {
        return None;
    }
    Some(String::from_utf16(&buf[..len as usize - 1]).ok()?.into())
}

fn window_command(item: &Item) -> Option<Command> {
    if item.app {
        let id = item.target.strip_prefix("shell:AppsFolder\\")?;
        window_args(Path::new(item.executable.as_ref()?), Some(id), None)
    } else {
        let file = Path::new(&item.target);
        let cmd = window_args(&file_handler(file)?, None, Some(file))?;
        // Editors may silently create a new document for a missing path.
        file.is_file().then_some(cmd)
    }
}

fn window_args(exe: &Path, app_id: Option<&str>, file: Option<&Path>) -> Option<Command> {
    if !exe.is_absolute() {
        return None;
    }
    let mut cmd = Command::new(exe);
    // Preserve Shell arguments for private browsing, profiles and web apps.
    match (
        exe.file_name()?.to_str()?.to_ascii_lowercase().as_str(),
        app_id,
    ) {
        ("chrome.exe", None | Some("Chrome"))
        | ("msedge.exe", None | Some("MSEdge"))
        | ("brave.exe", None | Some("Brave"))
        | ("code.exe" | "code - insiders.exe" | "cursor.exe" | "windsurf.exe", _) => {
            cmd.arg("--new-window");
        }
        ("firefox.exe", None | Some("308046B0AF4A39CB")) => {
            cmd.arg("-new-window");
            if file.is_none() {
                cmd.arg("about:blank");
            }
        }
        ("notepad++.exe", _) => {
            cmd.arg("-multiInst");
        }
        _ => return None,
    }
    cmd.args(file);
    Some(cmd)
}

#[test]
fn new_window_preserves_file_argument_and_special_shortcuts() {
    let file = Path::new(r"C:\Tài liệu\a & b.txt");
    let cmd = window_args(Path::new(r"C:\VS Code\Code.exe"), None, Some(file)).unwrap();
    assert!(
        cmd.get_args()
            .eq([std::ffi::OsStr::new("--new-window"), file.as_os_str()])
    );
    let browser = Path::new(r"C:\Browser\chrome.exe");
    assert!(window_args(browser, Some("Chrome"), None).is_some());
    assert!(window_args(browser, Some("Chrome.Profile2"), None).is_none());
    assert!(window_args(Path::new(r"C:\other.exe"), None, Some(file)).is_none());
}

#[test]
#[ignore = "desktop integration: opens a non-activating launcher window"]
fn catalog_update_preserves_document_request_until_query_changes() {
    let mut launcher = Launcher::new().unwrap();
    unsafe {
        ShowWindow(launcher.hwnd, SW_SHOWNA);
    }
    let cancelled = Arc::new(AtomicBool::new(false));
    launcher.pending.replace(Some(cancelled.clone()));
    launcher.error("Đang tìm cửa sổ tài liệu…");
    let refresh = MSG {
        hwnd: launcher.hwnd,
        message: RESULTS,
        ..Default::default()
    };
    assert!(launcher.process(&refresh));
    assert!(!cancelled.load(Ordering::Acquire));
    assert!(MODEL.with_borrow(|m| m.error.is_some()));
    launcher.query("other".into());
    assert!(cancelled.load(Ordering::Acquire));
    assert!(MODEL.with_borrow(|m| m.error.is_none()));
}

#[cfg(test)]
thread_local! { static BENCH_LOOKUP: std::cell::Cell<bool> = const {std::cell::Cell::new(false)}; }

#[test]
#[ignore = "interactive: measure Enter until lookup completes, without launching anything"]
fn bench_enter_lookup() {
    use std::time::{Duration, Instant};
    let mut launcher = Launcher::new().unwrap();
    let apps = launcher
        .search
        .results
        .recv_timeout(Duration::from_secs(10))
        .unwrap();
    let mut app = apps[0].clone();
    let entry = Arc::make_mut(&mut app);
    entry.target = r"shell:AppsFolder\Keyra.Nonexistent.Bench".into();
    entry.executable = None;
    BENCH_LOOKUP.set(true);
    launcher.toggle();
    for item in [
        app,
        search::file(Path::new(r"C:\KeyraAbsentBench.txt")).unwrap(),
    ] {
        let mut samples = [[0.; 30]; 2];
        for i in 0..32 {
            assert_eq!(unsafe { GetForegroundWindow() }, launcher.hwnd);
            MODEL.with_borrow_mut(|m| {
                m.rows = vec![item.clone()];
                m.selected = 0;
                m.top = 0;
            });
            let t = Instant::now();
            launcher.open(false);
            let blocked = t.elapsed();
            while launcher.pending.borrow().is_some() {
                let mut msg = MSG::default();
                unsafe {
                    assert!(GetMessageW(&mut msg, null_mut(), 0, 0) > 0);
                    if !launcher.process(&msg) {
                        DispatchMessageW(&msg);
                    }
                }
            }
            let elapsed = t.elapsed();
            assert!(elapsed < Duration::from_millis(2500));
            if i >= 2 {
                for (times, d) in samples.iter_mut().zip([blocked, elapsed]) {
                    times[i - 2] = d.as_secs_f64() * 1000.;
                }
            }
        }
        for (name, mut times) in ["blocked", "lookup"].into_iter().zip(samples) {
            times.sort_by(f64::total_cmp);
            println!(
                "app={} {name} n=30 median={:.3} p95={:.3} ms",
                item.app,
                (times[14] + times[15]) / 2.,
                times[28]
            );
        }
    }
    launcher.hide();
}

#[test]
#[ignore = "release benchmark; shows the launcher on the interactive desktop"]
fn bench_launcher_ui() {
    use std::time::{Duration, Instant};
    use windows_sys::Win32::UI::HiDpi::*;
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let mut launcher = Launcher::new().unwrap();
    let apps = launcher
        .search
        .results
        .recv_timeout(Duration::from_secs(10))
        .unwrap();
    assert!(!apps.is_empty());
    MODEL.with_borrow_mut(|m| {
        m.apps = apps;
        m.loaded = true;
    });
    let mut samples = [[0.; 31]; 3];
    for i in 0..34 {
        let start = Instant::now();
        launcher.toggle();
        assert!(launcher.visible());
        unsafe {
            UpdateWindow(launcher.hwnd);
        }
        let open = start.elapsed();
        let start = Instant::now();
        unsafe {
            SetWindowTextW(launcher.edit, w!("c"));
        }
        launcher.sync_edit();
        unsafe {
            UpdateWindow(launcher.hwnd);
        }
        let query = start.elapsed();
        let start = Instant::now();
        launcher.hide();
        let hide = start.elapsed();
        if i >= 3 {
            for (sample, time) in samples.iter_mut().zip([open, query, hide]) {
                sample[i - 3] = time.as_secs_f64() * 1000.;
            }
        }
    }
    for (name, mut times) in ["open", "query", "hide"].into_iter().zip(samples) {
        times.sort_by(f64::total_cmp);
        println!("{name} ms median={:.3} p95={:.3}", times[15], times[29]);
    }
}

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

fn draw(dc: HDC, r: RECT, m: &Model) {
    let s = |v: i32| v * r.right / WIDTH;
    let rect = |x, y, w, h| RECT {
        left: s(x),
        top: s(y),
        right: s(x + w),
        bottom: s(y + h),
    };
    unsafe {
        let brush = GetStockObject(DC_BRUSH);
        let fill = |r: RECT, color| {
            SetDCBrushColor(dc, color);
            FillRect(dc, &r, brush);
        };
        let title = font(s(14), 400);
        let selected = font(s(14), 600);
        let small = font(s(12), 400);
        let icon = font(s(14), 600);
        let search_glyph = symbol(s(18));
        let old = SelectObject(dc, title);
        SetBkMode(dc, TRANSPARENT as i32);
        let text = |label: &str, mut r: RECT, f: HFONT, color, align| {
            SelectObject(dc, f);
            SetTextColor(dc, color);
            DrawTextW(
                dc,
                wide(label).as_ptr(),
                -1,
                &mut r,
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX | align,
            );
        };
        rounded(dc, r, s(17), BG, BORDER);
        let footer = m.footer_y();
        fill(rect(1, 58, WIDTH - 2, 1), LINE);
        fill(rect(1, footer, WIDTH - 2, 1), LINE);
        text(
            "\u{e721}",
            rect(17, 0, 30, 58),
            search_glyph,
            MUTED,
            DT_CENTER,
        );
        if m.rows.is_empty() && m.loaded {
            let empty = m.files_only && m.files.is_empty();
            text(
                if empty {
                    "Chưa có tệp nào"
                } else {
                    "Không tìm thấy kết quả"
                },
                rect(16, 74, WIDTH - 32, 30),
                title,
                FG,
                DT_CENTER,
            );
            text(
                if empty {
                    "Chọn + Thêm tệp để bắt đầu."
                } else {
                    "Thử tên ngắn hơn hoặc kiểm tra trong Quản lý tệp."
                },
                rect(16, 104, WIDTH - 32, 22),
                small,
                MUTED,
                DT_CENTER,
            );
        }
        for (i, item) in m.rows.iter().skip(m.top).take(ROWS).enumerate() {
            let y = LIST_Y + i as i32 * ROW_H;
            let active = m.top + i == m.selected;
            if active {
                rounded(dc, rect(10, y, WIDTH - 20, 38), s(9), ACTIVE, ACTIVE);
            }
            let status = m.states.get(&item.target);
            let right = if m.files_only { 438 } else { 500 };
            let label_width = right
                - 60
                - match status {
                    Some(search::Status::Missing) => 110,
                    Some(search::Status::Open) => 20,
                    _ => 0,
                };
            if let Some(Some(image)) = m.icons.get(&Icon::key(item, icon_side(r.right))) {
                image.draw(dc, rect(22, y + 7, 24, 24), active);
            } else {
                let initial = item
                    .name
                    .chars()
                    .next()
                    .unwrap_or('?')
                    .to_uppercase()
                    .to_string();
                text(&initial, rect(22, y + 7, 24, 24), icon, ACCENT, DT_CENTER);
            }
            text(
                &item.name,
                if item.app {
                    rect(60, y, label_width, 38)
                } else {
                    rect(60, y + 1, label_width, 20)
                },
                if active { selected } else { title },
                FG,
                DT_LEFT,
            );
            if !item.app {
                let parent = std::path::Path::new(&item.target)
                    .parent()
                    .and_then(|p| p.to_str())
                    .unwrap_or("");
                text(
                    parent,
                    rect(60, y + 20, label_width, 16),
                    small,
                    MUTED,
                    DT_LEFT,
                );
            }
            match status {
                Some(search::Status::Open) => {
                    rounded(dc, rect(right - 9, y + 16, 6, 6), s(3), GREEN, GREEN)
                }
                Some(search::Status::Missing) => text(
                    "Mất đường dẫn",
                    rect(right - 106, y, 106, 38),
                    small,
                    DANGER,
                    DT_RIGHT,
                ),
                _ => {}
            }
        }
        let key = |x, w, label: &str| {
            let bounds = rect(x, footer + 11, w, 22);
            rounded(dc, bounds, s(5), BG, BORDER);
            text(label, bounds, small, MUTED, DT_CENTER);
        };
        let focus = GetDlgCtrlID(GetFocus()) as usize;
        let hint = m.error.or(if m.catalog_error && !m.files_only {
            Some("Chưa cập nhật được ứng dụng")
        } else {
            None
        });
        if let Some(error) = hint {
            text(
                error,
                rect(20, footer, 480, FOOTER_H),
                small,
                DANGER,
                DT_LEFT,
            );
        } else {
            let action = if (FILES..REMOVE + ROWS).contains(&focus) {
                key(20, 34, "Tab");
                text(
                    if focus >= REMOVE {
                        "Giữ tệp trên máy"
                    } else {
                        "Chuyển nút"
                    },
                    rect(62, footer, 210, FOOTER_H),
                    small,
                    MUTED,
                    DT_LEFT,
                );
                Some(match focus {
                    FILES if m.files_only => "Tất cả",
                    FILES => "Quản lý tệp",
                    ADD => "Thêm tệp",
                    _ => "Gỡ khỏi danh sách",
                })
            } else {
                if !m.loaded && !m.files_only {
                    text(
                        "Đang tải ứng dụng…",
                        rect(20, footer, 220, FOOTER_H),
                        small,
                        MUTED,
                        DT_LEFT,
                    );
                } else if m.rows.is_empty() {
                    key(20, 36, "Esc");
                    text(
                        "Đóng",
                        rect(64, footer, 100, FOOTER_H),
                        small,
                        MUTED,
                        DT_LEFT,
                    );
                } else {
                    key(20, 22, "↑");
                    key(46, 22, "↓");
                    text(
                        "Di chuyển",
                        rect(76, footer, 86, FOOTER_H),
                        small,
                        MUTED,
                        DT_LEFT,
                    );
                    text(
                        "Mở mới",
                        rect(166, footer, 64, FOOTER_H),
                        small,
                        MUTED,
                        DT_RIGHT,
                    );
                    key(239, 90, "Ctrl + Enter");
                }
                m.rows
                    .get(m.selected)
                    .map(|item| match m.states.get(&item.target) {
                        Some(search::Status::Open) => "Chuyển tới",
                        Some(search::Status::Missing) => "Thử mở lại",
                        _ => "Mở",
                    })
            };
            if let Some(action) = action {
                text(
                    action,
                    rect(274, footer, 168, FOOTER_H),
                    small,
                    ACCENT,
                    DT_RIGHT,
                );
                key(451, 49, "Enter");
            }
        }
        SelectObject(dc, old);
        for f in [title, selected, small, icon, search_glyph] {
            DeleteObject(f);
        }
    }
}
