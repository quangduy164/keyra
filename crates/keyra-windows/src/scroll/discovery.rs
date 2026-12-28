use super::*;

pub(super) fn native_scroll(handle: usize) -> bool {
    if handle == 0 {
        return false;
    }
    let mut info = SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE,
        ..Default::default()
    };
    unsafe {
        GetWindowLongW(handle as _, GWL_STYLE) as u32 & WS_VSCROLL != 0
            && GetScrollInfo(handle as _, SB_VERT, &mut info) != 0
            && i64::from(info.nMax) - i64::from(info.nMin) + 1 > i64::from(info.nPage.max(1))
    }
}

pub(super) fn focus_handle() -> usize {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        GetGUIThreadInfo(0, &mut info);
    }
    info.hwndFocus as usize
}

pub(super) fn choose(
    panes: &[Pane],
    root: RECT,
    pin: Option<Area>,
    focus: usize,
    point: Option<(i32, i32)>,
) -> Option<usize> {
    let width = root.right - root.left;
    let height = root.bottom - root.top;
    panes
        .iter()
        .enumerate()
        .max_by_key(|(_, p)| {
            let a = p.area;
            let focused = (focus != 0 && a.native == focus)
                || point.is_some_and(|(x, y)| {
                    (a.x..a.x + a.w).contains(&x) && (a.y..a.y + a.h).contains(&y)
                });
            let size = i64::from(a.w) * i64::from(a.h);
            let central =
                (a.x..a.x + a.w).contains(&(width / 2)) && (a.y..a.y + a.h).contains(&(height / 2));
            let rank = if focused {
                -size
            } else {
                size * (2 + i64::from(central) + i64::from(p.document))
            };
            (pin.is_some_and(|id| id.matches(a)), focused, rank)
        })
        .map(|(i, _)| i)
}

// A focused native list or an explicitly chosen scrollbar can be addressed
// directly. Avoid a full accessibility scan on the first notch in that case.
pub(super) fn direct(window: usize, root: RECT, focus: usize, pin: Option<Area>) -> Option<Pane> {
    let native = pin.map_or(focus, |a| a.native);
    if native == 0 || native == window {
        return None;
    }
    unsafe {
        if GetAncestor(native as _, GA_ROOT) != window as _
            || IsWindowEnabled(native as _) == 0
            || IsWindowVisible(native as _) == 0
            || !native_scroll(native)
        {
            return None;
        }
    }
    let rect = bounds(native)?;
    Some(Pane {
        area: Area {
            native,
            x: rect.left - root.left,
            y: rect.top - root.top,
            w: rect.right - rect.left,
            h: rect.bottom - rect.top,
            kind: pin.map_or(0, |a| a.kind),
        },
        pattern: None,
        document: false,
    })
}

// Native forms often put focus in a single-line search box. Their scrollable
// children can be ranked without waiting for a cross-process UIA scan.
pub fn native_panes(window: usize, root: RECT) -> Vec<Pane> {
    struct Children {
        window: usize,
        root: RECT,
        panes: Vec<Pane>,
    }
    unsafe extern "system" fn visit(
        hwnd: windows_sys::Win32::Foundation::HWND,
        data: isize,
    ) -> i32 {
        // SAFETY: EnumChildWindows runs synchronously on this worker.
        let children = unsafe { &mut *(data as *mut Children) };
        if let Some(p) = direct(children.window, children.root, hwnd as usize, None)
            && p.area.w >= 55
            && p.area.h >= 42
            && p.area.x >= 0
            && p.area.y >= 0
            && p.area.x < children.root.right - children.root.left
            && p.area.y < children.root.bottom - children.root.top
        {
            children.panes.push(p);
        }
        1
    }
    let mut children = Children {
        window,
        root,
        panes: vec![],
    };
    unsafe {
        EnumChildWindows(
            window as _,
            Some(visit),
            std::ptr::from_mut(&mut children) as isize,
        );
    }
    children.panes
}

pub(super) fn native_content(window: usize, root: RECT, focus: usize) -> Option<Pane> {
    let mut panes = native_panes(window, root);
    let point = bounds(focus).filter(|r| *r != root).map(|r| {
        (
            r.left.midpoint(r.right) - root.left,
            r.top.midpoint(r.bottom) - root.top,
        )
    });
    let index = choose(&panes, root, None, focus, point)?;
    Some(panes.swap_remove(index))
}

// Walk from the focused element or the intended wheel location up to its
// scrolling container. Never enumerate an entire document on a key press.
pub(super) fn discover(
    api: &IUIAutomation,
    window: usize,
    root: RECT,
    pin: Option<Area>,
) -> Option<Pane> {
    unsafe {
        let request = api.CreateCacheRequest().ok()?;
        for id in [
            UIA_ControlTypePropertyId,
            UIA_BoundingRectanglePropertyId,
            UIA_IsEnabledPropertyId,
            UIA_IsOffscreenPropertyId,
        ] {
            request.AddProperty(id).ok()?;
        }
        cache(&request).ok()?;
        // Only the scroll worker needs a callable pattern. Hint scans use
        // just the cached boolean and geometry for their purple labels.
        request.AddPattern(UIA_ScrollPatternId).ok()?;
        let walker = api.RawViewWalker().ok()?;
        let ancestor = |mut item: IUIAutomationElement| -> Option<Pane> {
            for _ in 0..32 {
                let hwnd = item.CachedNativeWindowHandle().ok()?.0;
                if !hwnd.is_null() && GetAncestor(hwnd, GA_ROOT) != window as _ {
                    break;
                }
                if item.CachedIsEnabled().ok()?.as_bool()
                    && !item.CachedIsOffscreen().ok()?.as_bool()
                    && let Some(mut p) = pane(
                        &item,
                        root,
                        item.CachedBoundingRectangle().ok()?,
                        item.CachedControlType().ok()?,
                    )
                    && pin.is_none_or(|id| id.matches(p.area))
                {
                    p.pattern = item.GetCachedPatternAs(UIA_ScrollPatternId).ok();
                    return Some(p);
                }
                if hwnd == window as _ {
                    break;
                }
                item = walker.GetParentElementBuildCache(&item, &request).ok()?;
            }
            None
        };
        if pin.is_none()
            && GetForegroundWindow() == window as _
            && let Ok(focused) = api.GetFocusedElementBuildCache(&request)
            && let Some(p) = ancestor(focused)
        {
            return Some(p);
        }
        let (x, y) = pin.map_or(
            (
                root.left.midpoint(root.right),
                root.top.midpoint(root.bottom),
            ),
            |a| (root.left + a.x + a.w / 2, root.top + a.y + a.h / 2),
        );
        if x < root.left
            || x >= root.right
            || y < root.top
            || y >= root.bottom
            || GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) != window as _
        {
            return None;
        }
        let item = api
            .ElementFromPointBuildCache(windows::Win32::Foundation::POINT { x, y }, &request)
            .ok()?;
        ancestor(item).or_else(|| {
            pin.map(|area| Pane {
                area,
                pattern: None,
                document: false,
            })
        })
    }
}
