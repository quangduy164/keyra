use super::*;

pub(super) fn paint_button(d: &windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT) {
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

pub(super) fn draw(dc: HDC, r: RECT, m: &Model) {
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
