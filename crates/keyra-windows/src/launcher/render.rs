use super::{
    canvas::{self, CENTER, Canvas, LEFT, RIGHT, Type::*},
    *,
};
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED};

// RGB: keep row and button surfaces in one palette.
const PAPER: u32 = 0xffffff;
const INK: u32 = 0x18181b;
const SECONDARY: u32 = 0x686873;
const BLUE: u32 = 0x2563eb;
const CURRENT: u32 = 0xf0f5ff;
const HOVER: u32 = 0xf6f7f9;
const RULE: u32 = 0xeaeaec;
const RED: u32 = 0xcb343e;

fn row_bg(m: &Model, i: usize) -> u32 {
    if m.selected == m.top + i {
        CURRENT
    } else if m.hover == Some(i) {
        HOVER
    } else {
        PAPER
    }
}

pub(super) fn paint_button(d: &DRAWITEMSTRUCT) {
    let id = d.CtlID as usize;
    let scale = d.rcItem.bottom as f32 / if id >= REMOVE { 30. } else { 32. };
    let width = d.rcItem.right as f32 / scale;
    let height = d.rcItem.bottom as f32 / scale;
    let mid = height / 2.;
    let focus = d.itemState & ODS_FOCUS != 0;
    let result = canvas::paint(d.hDC, d.rcItem, scale, |c| {
        MODEL.with_borrow(|m| {
            let hot = m.hot == id || d.itemState & ODS_SELECTED != 0;
            let bounds = [1., 1., width - 2., height - 2.];
            c.clear(if id >= REMOVE {
                row_bg(m, id - REMOVE)
            } else {
                PAPER
            });
            match id {
                ADD if m.settings => {
                    c.fill(bounds, 8., if hot { 0xdfeaff } else { CURRENT });
                    c.text("Mặc định", [0., 0., width, height], Action, BLUE, CENTER);
                }
                ADD => {
                    c.fill(bounds, 8., if hot { 0xdfeaff } else { CURRENT });
                    c.line([12., mid], [23., mid], BLUE, 1.6);
                    c.line([17.5, mid - 5.5], [17.5, mid + 5.5], BLUE, 1.6);
                    c.text(
                        "Thêm tệp",
                        [26., 0., width - 34., height],
                        Action,
                        BLUE,
                        CENTER,
                    );
                }
                FILES => {
                    if hot {
                        c.fill(bounds, 8., HOVER)
                    }
                    let color = if hot || focus { BLUE } else { SECONDARY };
                    if m.files_only || m.settings {
                        c.line([8., 16.], [24., 16.], color, 1.6);
                        c.line([8., 16.5], [15., 9.5], color, 1.6);
                        c.line([8., 15.5], [15., 22.5], color, 1.6);
                    } else {
                        c.outline([6.5, 10.5, 19., 13.], 3., color);
                        c.line([8., 10.], [8., 8.], color, 1.4);
                        c.line([7.5, 8.], [14., 8.], color, 1.4);
                        c.line([13.5, 8.], [16., 10.5], color, 1.4);
                        c.line([7., 14.], [25., 14.], color, 1.2);
                    }
                }
                _ => {
                    if hot {
                        c.fill([3., 3., width - 6., height - 6.], 7., 0xffe7e9)
                    }
                    let color = if hot { RED } else { SECONDARY };
                    c.line([mid - 4., mid - 4.], [mid + 4., mid + 4.], color, 1.6);
                    c.line([mid + 4., mid - 4.], [mid - 4., mid + 4.], color, 1.6);
                }
            }
            if focus {
                c.outline(bounds, 8., BLUE)
            }
        })
    });
    if let Err(e) = result {
        tracing::warn!(hresult = e.code().0, "launcher button paint failed")
    }
}

fn document(c: &Canvas, y: f32) {
    let x = 26.;
    c.fill([x, y - 10., 16., 20.], 3.5, 0xe1ebff);
    c.outline([x, y - 10., 16., 20.], 3.5, 0x81a5ee);
    for (dy, len) in [(-4., 8.), (0., 8.), (4., 5.)] {
        c.line([x + 4., y + dy], [x + 4. + len, y + dy], 0x477adf, 1.3);
    }
}

pub(super) fn document_icon(item: &Item) -> bool {
    !item.app
        && Path::new(&item.name)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("txt"))
}

fn folder(item: &Item) -> &str {
    let parent = Path::new(&item.target).parent();
    parent
        .and_then(Path::file_name)
        .and_then(|p| p.to_str())
        .or_else(|| parent.and_then(Path::to_str))
        .unwrap_or("")
}

pub(super) fn draw(dc: HDC, r: RECT, m: &Model) {
    let scale = r.right as f32 / WIDTH as f32;
    let result = canvas::paint(dc, r, scale, |c| {
        c.clear(PAPER);
        let footer = m.footer_y() as f32;
        let width = WIDTH as f32;
        let px = 1. / scale;
        c.outline(
            [px / 2., px / 2., width - px, r.bottom as f32 / scale - px],
            8.,
            0xdcdfe5,
        );
        for y in [58., footer] {
            c.fill(
                [px, (y * scale).round() * px, width - 2. * px, px],
                0.,
                RULE,
            );
        }
        if m.settings {
            keys_view(c, m, footer);
            return;
        }
        if !m.files_only {
            c.ring(29., 27., 6.7, SECONDARY);
            c.line([34., 32.], [39., 37.], SECONDARY, 1.7);
        }
        if m.rows.is_empty() && (m.loaded || m.files_only) {
            let empty = m.files_only && m.files.is_empty();
            c.text(
                if empty {
                    "Chưa có tệp nào"
                } else {
                    "Không tìm thấy kết quả"
                },
                [16., 78., 488., 30.],
                Strong,
                INK,
                CENTER,
            );
            c.text(
                if empty {
                    "Chọn + Thêm tệp để bắt đầu."
                } else {
                    "Thử một từ khóa khác."
                },
                [16., 108., 488., 22.],
                Small,
                SECONDARY,
                CENTER,
            );
        }
        for (i, item) in m.rows.iter().skip(m.top).take(ROWS).enumerate() {
            let y = (LIST_Y + i as i32 * ROW_H) as f32;
            let active = m.selected == m.top + i;
            let bg = row_bg(m, i);
            if bg != PAPER {
                c.fill([10., y, width - 20., 42.], 9., bg)
            }
            let status = m.states.get(&item.target);
            let right = if m.files_only { 460. } else { 496. };
            let space = match status {
                Some(search::Status::Missing) => 110.,
                Some(search::Status::Open) => 20.,
                _ => 0.,
            };
            let w = right - 56. - space;
            if document_icon(item) {
                document(c, y + 21.);
            } else if let Some(Some(image)) = m.icons.get(&Icon::key(item, icon_side(r.right))) {
                c.icon(image, 34., y + 21., scale);
            } else {
                let initial = item
                    .name
                    .chars()
                    .next()
                    .unwrap_or('?')
                    .to_uppercase()
                    .to_string();
                c.text(&initial, [22., y, 24., 42.], Strong, BLUE, CENTER);
            }
            c.text(
                &item.name,
                if item.app {
                    [56., y, w, 42.]
                } else {
                    [56., y + 2., w, 20.]
                },
                if active { Strong } else { Body },
                INK,
                LEFT,
            );
            if !item.app {
                let duplicate = m.rows.iter().any(|other| {
                    !other.app
                        && other.target != item.target
                        && other.name == item.name
                        && folder(other) == folder(item)
                });
                let path = if duplicate || m.hover == Some(i) {
                    Path::new(&item.target)
                        .parent()
                        .and_then(|p| p.to_str())
                        .unwrap_or("")
                } else {
                    folder(item)
                };
                c.text(path, [56., y + 21., w, 17.], Small, SECONDARY, LEFT);
            }
            match status {
                Some(search::Status::Open) => c.fill([right - 9., y + 18., 6., 6.], 3., 0x16a375),
                Some(search::Status::Missing) => c.text(
                    "Mất đường dẫn",
                    [right - 108., y, 108., 42.],
                    Small,
                    RED,
                    RIGHT,
                ),
                _ => {}
            }
        }
        footer_bar(c, m, footer);
    });
    if let Err(e) = result {
        tracing::warn!(hresult = e.code().0, "launcher paint failed")
    }
}

fn keys_view(c: &Canvas, m: &Model, footer: f32) {
    use crate::bindings::Slot;
    let keys = crate::bindings::get();
    c.text("Phím tắt", [56., 0., 300., 58.], Strong, INK, LEFT);
    for (i, slot) in Slot::ALL.into_iter().enumerate() {
        let y = (LIST_Y + i as i32 * ROW_H) as f32;
        let active = m.key_row == i;
        if active || m.hover == Some(i) {
            let bg = if active { CURRENT } else { HOVER };
            c.fill([10., y, WIDTH as f32 - 20., 42.], 9., bg);
        }
        let style = if active { Strong } else { Body };
        c.text(slot.title(), [24., y, 250., 42.], style, INK, LEFT);
        if active && m.recording {
            c.text("Nhấn phím mới…", [280., y, 216., 42.], Action, BLUE, RIGHT);
            continue;
        }
        let label = keys.label(slot);
        let w = 20. + 7.2 * label.chars().count() as f32;
        let cap = [496. - w, y + 9., w, 24.];
        c.fill(cap, 6., if active { PAPER } else { 0xf3f4f6 });
        c.text(&label, cap, Small, INK, CENTER);
    }
    let h = FOOTER_H as f32;
    if let Some(error) = m.error {
        c.text(error, [20., footer, 480., h], Small, RED, LEFT);
        return;
    }
    let focus = unsafe { GetDlgCtrlID(GetFocus()) } as usize;
    let (hint, action) = if m.recording {
        ("Esc  Hủy     Backspace  Mặc định", None)
    } else {
        match focus {
            FILES => ("Tab để chuyển nút", Some("Quay lại")),
            ADD => ("Tab để chuyển nút", Some("Đặt lại tất cả")),
            _ => ("↑ ↓  Chọn     Backspace  Mặc định", Some("Đổi phím")),
        }
    };
    c.text(hint, [20., footer, 300., h], Small, SECONDARY, LEFT);
    if let Some(action) = action {
        c.text(action, [300., footer, 141., h], Small, BLUE, RIGHT);
        c.fill([449., footer + 10., 51., 22.], 5., 0xf3f4f6);
        c.text("Enter", [449., footer, 51., h], Small, SECONDARY, CENTER);
    }
}

fn footer_bar(c: &Canvas, m: &Model, y: f32) {
    let h = FOOTER_H as f32;
    let key = |x, w, label: &str| {
        c.fill([x, y + 10., w, 22.], 5., 0xf3f4f6);
        c.text(label, [x, y, w, h], Small, SECONDARY, CENTER);
    };
    let focus = unsafe { GetDlgCtrlID(GetFocus()) } as usize;
    let error = m
        .error
        .or((m.catalog_error && !m.files_only).then_some("Chưa cập nhật được ứng dụng"));
    if let Some(error) = error {
        c.text(error, [20., y, 480., h], Small, RED, LEFT);
        return;
    }
    let button = (FILES..REMOVE + ROWS).contains(&focus);
    let hint = if button && focus >= REMOVE || m.hot >= REMOVE {
        "Giữ tệp trên máy".into()
    } else if button {
        "Tab để chuyển nút".into()
    } else if m.files_only {
        format!("{} tệp", m.rows.len())
    } else if !m.loaded {
        "Đang tải ứng dụng…".into()
    } else if m.rows.is_empty() {
        "Esc để đóng".into()
    } else {
        "↑ ↓   Di chuyển".into()
    };
    c.text(&hint, [20., y, 190., h], Small, SECONDARY, LEFT);
    let action = if button {
        match focus {
            FILES if m.files_only => "Quay lại",
            FILES => "Quản lý tệp",
            ADD => "Thêm tệp",
            _ => "Gỡ khỏi danh sách",
        }
    } else if let Some(item) = m.rows.get(m.selected) {
        c.text("Mở mới", [191., y, 64., h], Small, SECONDARY, RIGHT);
        key(263., 84., "Ctrl + Enter");
        match m.states.get(&item.target) {
            Some(search::Status::Open) => "Chuyển tới",
            Some(search::Status::Missing) => "Thử mở lại",
            _ => "Mở",
        }
    } else {
        return;
    };
    c.text(
        action,
        [
            if button { 242. } else { 351. },
            y,
            if button { 199. } else { 90. },
            h,
        ],
        Small,
        BLUE,
        RIGHT,
    );
    key(449., 51., "Enter");
}

// EM_SETCUEBANNER depends on a v6 controls manifest. Draw only the empty
// state and leave composition, selection, caret and editing to the native EDIT.
pub(super) unsafe extern "system" fn edit_proc(
    hwnd: HWND,
    msg: u32,
    w: usize,
    l: isize,
    _: usize,
    _: usize,
) -> isize {
    unsafe {
        if msg == WM_IME_STARTCOMPOSITION || msg == WM_IME_ENDCOMPOSITION {
            SetWindowLongPtrW(
                hwnd,
                GWLP_USERDATA,
                (msg == WM_IME_STARTCOMPOSITION) as isize,
            );
            InvalidateRect(hwnd, null(), 1);
        }
        let result = DefSubclassProc(hwnd, msg, w, l);
        if matches!(msg, WM_PAINT | WM_PRINTCLIENT)
            && GetWindowTextLengthW(hwnd) == 0
            && GetWindowLongPtrW(hwnd, GWLP_USERDATA) == 0
            && !MODEL.with_borrow(|m| m.settings)
        {
            let mut r = RECT::default();
            GetClientRect(hwnd, &mut r);
            let scale = r.bottom as f32 / 28.;
            if scale <= 0. {
                return result;
            }
            let dc = if msg == WM_PAINT {
                GetDC(hwnd)
            } else {
                w as HDC
            };
            if dc.is_null() {
                return result;
            }
            let caret = msg == WM_PAINT && HideCaret(hwnd) != 0;
            let cue = if MODEL.with_borrow(|m| m.files_only) {
                "Tìm trong danh sách tệp…"
            } else {
                "Tìm ứng dụng và tệp…"
            };
            let _ = canvas::paint(dc, r, scale, |c| {
                c.clear(PAPER);
                c.text(
                    cue,
                    [4., 0., r.right as f32 / scale - 6., 22.],
                    Body,
                    SECONDARY,
                    LEFT,
                );
            });
            if caret {
                ShowCaret(hwnd);
            }
            if msg == WM_PAINT {
                ReleaseDC(hwnd, dc);
            }
        }
        result
    }
}
