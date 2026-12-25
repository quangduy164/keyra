//! Native keyboard launcher. Only the edit control receives typed input.
use crate::{
    overlay::Overlay,
    search::{self, Item, Search},
    wide,
};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, RECT},
        Graphics::Gdi::*,
        UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

pub const STATUS: u32 = WM_APP + 15;
pub const RESULTS: u32 = WM_APP + 11;
const CHANGED: u32 = WM_APP + 12;
const BLUR: u32 = WM_APP + 13;
const ROWS: usize = 7;
const WIDTH: i32 = 690;
const HEIGHT: i32 = 520;
const BG: u32 = 0x00221b19;
const FG: u32 = 0x00faf7f6;
const MUTED: u32 = 0x00b6a9a5;
const ACCENT: u32 = 0x00ffc4c2;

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
            WS_CHILD | WS_TABSTOP | BS_OWNERDRAW as u32,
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
        ADD => (0x00bd634f, FG),
        FILES => (0x00493635, ACCENT),
        _ => (0x00342b48, 0x00bdb5ff),
    };
    unsafe {
        let saved = SaveDC(dc);
        SetDCBrushColor(
            dc,
            if d.itemState & ODS_SELECTED != 0 {
                0x00734b49
            } else {
                bg
            },
        );
        SelectObject(dc, GetStockObject(DC_BRUSH));
        SelectObject(dc, GetStockObject(NULL_PEN));
        FillRect(dc, &rect, GetStockObject(DC_BRUSH));
        let f = font(rect.bottom * 14 / 32, 600);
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
        if d.itemState & ODS_FOCUS != 0 {
            DrawFocusRect(dc, &rect);
        }
        RestoreDC(dc, saved);
        DeleteObject(f);
    }
}

#[derive(Default)]
struct Model {
    usage: search::Usage,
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
    hwnd: HWND,
    edit: HWND,
    font: HFONT,
    layout_width: i32,
    button_state: Cell<(bool, [bool; ROWS])>,
    previous: HWND,
    search: Search,
    buttons: [HWND; 2 + ROWS],
}
impl Launcher {
    pub fn new() -> Result<Self, String> {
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
                        0 => "Tệp của tôi",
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
            MODEL.with_borrow_mut(|m| m.usage = search::Usage::load());
            let _ = search.refresh.send(());
            if let Ok(files) = search::load() {
                MODEL.with_borrow_mut(|m| m.files = files);
            }
            Ok(Self {
                hwnd,
                edit,
                previous: null_mut(),
                font: null_mut(),
                layout_width: 0,
                button_state: Cell::default(),
                search,
                buttons,
            })
        }
    }
    fn visible(&self) -> bool {
        unsafe { IsWindowVisible(self.hwnd) != 0 }
    }
    pub fn hide(&mut self) {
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
            let y = r.top + (r.bottom - r.top - height) / 3;
            SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE);
            if self.layout_width != width {
                let shape = CreateRoundRectRgn(0, 0, width + 1, height + 1, s(26), s(26));
                if SetWindowRgn(self.hwnd, shape, 0) == 0 {
                    DeleteObject(shape);
                }
                MoveWindow(self.edit, s(58), s(21), s(360), s(34), 0);
                for (i, &btn) in self.buttons.iter().enumerate() {
                    let (x, y, w) = match i {
                        0 => (436, 19, 108),
                        1 => (552, 19, 116),
                        _ => (600, 115 + (i as i32 - 2) * 52, 62),
                    };
                    MoveWindow(btn, s(x), s(y), s(w), s(32), 1);
                    if i < 2 {
                        ShowWindow(btn, SW_SHOWNA);
                    }
                }
                let f = font(s(22), 500);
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
        let (files_only, remove) = MODEL.with_borrow_mut(|m| {
            m.error = None;
            let visible = &m.rows[m.top..(m.top + ROWS).min(m.rows.len())];
            if visible != m.inspecting {
                m.inspecting = visible.to_vec();
                let _ = self.search.inspect.send(visible.to_vec());
            }
            (
                m.files_only,
                std::array::from_fn::<_, ROWS, _>(|i| {
                    m.rows.get(m.top + i).is_some_and(|item| !item.app)
                }),
            )
        });
        unsafe {
            let (old_mode, old_remove) = self.button_state.replace((files_only, remove));
            if old_mode != files_only {
                SetWindowTextW(
                    self.buttons[0],
                    if files_only {
                        w!("‹ Tất cả")
                    } else {
                        w!("Tệp của tôi")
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
            ADD => self.manage(true),
            id if (REMOVE..REMOVE + ROWS).contains(&id) => {
                let file = MODEL.with_borrow_mut(|m| {
                    let i = m.top + (id - REMOVE);
                    if m.rows.get(i).is_some_and(|item| !item.app) {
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
                m.usage.forget(&old.target);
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
    fn open(&mut self) {
        self.sync_edit();
        let Some(item) = MODEL.with_borrow(|m| m.rows.get(m.selected).cloned()) else {
            return;
        };
        if let Some(hwnd) = crate::app_window::find(&item) {
            if crate::app_window::activate(hwnd) {
                self.previous = null_mut();
                self.hide();
                MODEL.with_borrow_mut(|m| m.usage.record(&item));
            } else {
                self.error("Không chuyển được cửa sổ. Nhấn Enter để thử lại.");
            }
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
            self.previous = null_mut();
            self.hide();
            MODEL.with_borrow_mut(|m| m.usage.record(&item));
        }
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
                    if (106..106 + 52 * ROWS as i32).contains(&y) {
                        MODEL.with_borrow_mut(|m| {
                            let index = m.top + ((y - 106) / 52) as usize;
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
                STATUS => {
                    MODEL.with_borrow_mut(|m| {
                        for states in self.search.states.try_iter() {
                            m.states.extend(states);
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
                        self.redraw();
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
        if msg.hwnd != self.edit {
            if msg.message == WM_KEYDOWN {
                if msg.wParam as u16 == VK_ESCAPE {
                    self.hide();
                    return true;
                }
                if msg.wParam as u16 == VK_RETURN {
                    if msg.lParam & (1 << 30) == 0 {
                        self.action(unsafe { GetDlgCtrlID(msg.hwnd) } as usize);
                    }
                    return true;
                }
            }
            return false;
        }
        if msg.message == WM_KEYDOWN {
            let vk = msg.wParam as u16;
            match vk {
                VK_ESCAPE => self.hide(),
                VK_RETURN if msg.lParam & (1 << 30) == 0 => self.open(),
                VK_RETURN => (),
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
        unsafe {
            DestroyWindow(self.hwnd);
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
        }
    }
}

fn font(size: i32, weight: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -size,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            w!("Segoe UI"),
        )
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
        let title = font(s(17), 600);
        let small = font(s(13), 400);
        let icon = font(s(19), 600);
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
        fill(r, BG);
        let line = 0x003e3533;
        fill(rect(0, 70, WIDTH, 1), line);
        fill(rect(0, 477, WIDTH, 1), line);
        text("K", rect(16, 0, 34, 70), icon, ACCENT, DT_CENTER);

        let header = if m.files_only {
            "TỆP CỦA TÔI"
        } else if m.query.is_empty() && m.files.is_empty() {
            "ỨNG DỤNG"
        } else {
            "KẾT QUẢ"
        };
        text(header, rect(23, 72, 200, 33), small, MUTED, DT_LEFT);
        let status = if m.catalog_error {
            "Chưa cập nhật được ứng dụng".into()
        } else if !m.loaded {
            "Đang tải ứng dụng…".into()
        } else {
            format!("{} mục   ·   {} tệp đã thêm", m.rows.len(), m.files.len())
        };
        text(&status, rect(365, 72, 300, 33), small, MUTED, DT_RIGHT);
        if m.rows.is_empty() && m.loaded {
            text(
                if m.files_only && m.files.is_empty() {
                    "Chưa có tệp nào"
                } else {
                    "Không tìm thấy kết quả"
                },
                rect(20, 213, 650, 48),
                title,
                FG,
                DT_CENTER,
            );
            text(
                "Chọn + Thêm tệp để đưa tệp vào danh sách.",
                rect(20, 260, 650, 30),
                small,
                MUTED,
                DT_CENTER,
            );
        }
        for (i, item) in m.rows.iter().skip(m.top).take(ROWS).enumerate() {
            let y = 106 + i as i32 * 52;
            let active = m.top + i == m.selected;
            if active {
                fill(rect(12, y, 666, 50), 0x004e3737);
                fill(rect(12, y + 6, 3, 38), 0x00ff987e);
            }
            fill(
                rect(26, y + 9, 32, 32),
                if item.app { 0x007d4b46 } else { 0x00534a29 },
            );
            let initial = if item.app {
                item.name
                    .chars()
                    .next()
                    .unwrap_or(' ')
                    .to_uppercase()
                    .to_string()
            } else {
                "≡".into()
            };
            text(&initial, rect(26, y + 8, 32, 32), icon, FG, DT_CENTER);
            text(
                &item.name,
                rect(
                    72,
                    y + if item.app { 0 } else { 1 },
                    if item.app { 462 } else { 388 },
                    if item.app { 50 } else { 26 },
                ),
                title,
                FG,
                DT_LEFT,
            );
            if !item.app {
                text(
                    &item.target,
                    rect(72, y + 25, 500, 20),
                    small,
                    MUTED,
                    DT_LEFT,
                );
            }
            text(
                match m.states.get(&item.target) {
                    Some(search::Status::Open) => "Đang mở",
                    Some(search::Status::Missing) => "Mất đường dẫn",
                    _ => m.usage.label(item),
                },
                if item.app {
                    rect(544, y, 114, 50)
                } else {
                    rect(464, y, 125, 26)
                },
                small,
                if active { ACCENT } else { MUTED },
                DT_RIGHT,
            );
        }
        text(
            if let Some(error) = m.error {
                error
            } else if m.rows.get(m.selected).is_some_and(|i| !i.app) {
                "Gỡ khỏi danh sách không xóa tệp trên máy."
            } else {
                "↑ ↓   Chọn     ·     Tab   Chuyển nút     ·     Esc   Đóng"
            },
            rect(23, 478, 470, 42),
            small,
            MUTED,
            DT_LEFT,
        );
        text(
            "Enter   Mở  ↵",
            rect(445, 478, 220, 42),
            small,
            ACCENT,
            DT_RIGHT,
        );
        SelectObject(dc, old);
        for f in [title, small, icon] {
            DeleteObject(f);
        }
    }
}
