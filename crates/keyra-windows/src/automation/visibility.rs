use super::*;

pub(super) fn clickable(kind: UIA_CONTROLTYPE_ID) -> bool {
    [
        UIA_ButtonControlTypeId,
        UIA_HyperlinkControlTypeId,
        UIA_EditControlTypeId,
        UIA_ComboBoxControlTypeId,
        UIA_CheckBoxControlTypeId,
        UIA_RadioButtonControlTypeId,
        UIA_TabItemControlTypeId,
        UIA_MenuItemControlTypeId,
        UIA_ListItemControlTypeId,
        UIA_TreeItemControlTypeId,
        UIA_SplitButtonControlTypeId,
        UIA_DataItemControlTypeId,
    ]
    .contains(&kind)
}

// Chromium exposes both a list item and its actual button. Their centers
// can differ by one pixel, or the list item can wrap an entire group.
pub(super) fn represented_by_child(row: RECT, action: RECT) -> bool {
    let mid = row.top.midpoint(row.bottom);
    let x = row.left.midpoint(row.right);
    let inside = action.left >= row.left.saturating_sub(2)
        && action.right <= row.right.saturating_add(2)
        && action.top >= row.top.saturating_sub(2)
        && action.bottom <= row.bottom.saturating_add(2);
    inside
        && (((action.left..action.right).contains(&x)
            && (action.top..action.bottom).contains(&mid))
            || (action.right.saturating_sub(action.left) >= row.right.saturating_sub(row.left) / 2
                && action.top.abs_diff(row.top) <= 2))
}

// Wide sibling buttons can overlap at the edge of a scrolled list. When
// the nominal center is covered, use the middle of the exposed strip.
pub(super) fn exposed_center(
    mut visible: RECT,
    previous: impl Iterator<Item = RECT>,
) -> (i32, i32) {
    let width = visible.right.saturating_sub(visible.left);
    if width >= 100 && width >= visible.bottom.saturating_sub(visible.top).saturating_mul(2) {
        for other in previous {
            let y = visible.top.midpoint(visible.bottom);
            if other.left > visible.left + 2
                || other.right < visible.right - 2
                || !(other.top..other.bottom).contains(&y)
            {
                continue;
            }
            if other.top < visible.top && other.bottom < visible.bottom {
                visible.top = other.bottom;
            } else if other.bottom > visible.bottom && other.top > visible.top {
                visible.bottom = other.top;
            }
        }
    }
    (
        visible.left.midpoint(visible.right),
        visible.top.midpoint(visible.bottom),
    )
}

pub(super) fn contains(r: RECT, (x, y): (i32, i32)) -> bool {
    (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y)
}

// A web notification shares the renderer HWND with the page. Its own
// buttons must survive, even when their centres coincide with a button below.
pub(super) fn exposed(
    api: &IUIAutomation,
    window: usize,
    t: &Target,
    surfaces: &[Surface],
) -> bool {
    let (x, y) = t.point;
    unsafe {
        let hit = WindowFromPoint(POINT { x, y });
        if hit.is_null() || GetAncestor(hit, GA_ROOT) as usize != window {
            return false;
        }
        if let Ok(native) = t.element.CachedNativeWindowHandle()
            && !native.0.is_null()
            && native.0 != hit
            && IsChild(native.0, hit) == 0
        {
            return false;
        }
        for layer in surfaces.iter().filter(|s| contains(s.rect, t.point)) {
            if !ancestor_without_intervening_action(api, &t.element, &layer.element)
                .unwrap_or(false)
            {
                return false;
            }
        }
    }
    true
}

pub(super) fn ancestor_without_intervening_action(
    api: &IUIAutomation,
    child: &IUIAutomationElement,
    ancestor: &IUIAutomationElement,
) -> Result<bool> {
    unsafe {
        let walker = api.RawViewWalker()?;
        let mut current = child.clone();
        for _ in 0..16 {
            current = walker.GetParentElement(&current)?;
            if api.CompareElements(&current, ancestor)?.as_bool() {
                return Ok(true);
            }
            if clickable(current.CurrentControlType()?) {
                break;
            }
        }
        Ok(false)
    }
}

// A label or icon inside a button can be the deepest hit. Accept its
// ancestors, but never cross another actionable control on the way up.
pub(super) fn hit_matches(api: &IUIAutomation, t: &Target) -> Result<bool> {
    unsafe {
        let (x, y) = t.point;
        let point = windows::Win32::Foundation::POINT { x, y };
        let mut hit = api.ElementFromPoint(point)?;
        // Chromium can return a page-sized group while the renderer is
        // resolving a new point. Retry the lookup, never the click.
        for _ in 0..2 {
            let kind = hit.CurrentControlType()?;
            if ![
                UIA_GroupControlTypeId,
                UIA_DocumentControlTypeId,
                UIA_PaneControlTypeId,
            ]
            .contains(&kind)
            {
                break;
            }
            let r = hit.CurrentBoundingRectangle()?;
            if r.right.abs_diff(r.left) <= t.rect.right.abs_diff(t.rect.left)
                && r.bottom.abs_diff(r.top) <= t.rect.bottom.abs_diff(t.rect.top)
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
            hit = api.ElementFromPoint(point)?;
        }
        if api.CompareElements(&hit, &t.element)?.as_bool() {
            return Ok(true);
        }
        if clickable(hit.CurrentControlType()?) {
            return Ok(false);
        }
        if ancestor_without_intervening_action(api, &hit, &t.element).unwrap_or(false) {
            return Ok(true);
        }
        // Some providers only report the enclosing pane. Require a real
        // ancestor of this target, not just another pane at the same point.
        ancestor_without_intervening_action(api, &t.element, &hit)
    }
}

// Fractional DPI and hover borders can shift an edge by a physical pixel.
pub(super) fn still_on_target(original: RECT, current: RECT, (x, y): (i32, i32)) -> bool {
    (current.left..current.right).contains(&x)
        && (current.top..current.bottom).contains(&y)
        && original.left.abs_diff(current.left) <= 2
        && original.top.abs_diff(current.top) <= 2
        && original.right.abs_diff(current.right) <= 2
        && original.bottom.abs_diff(current.bottom) <= 2
}

pub(super) fn activate(api: &IUIAutomation, view: View, t: &Target) -> Result<bool> {
    // Stage names only: never the control's name, text or location.
    match attempt(api, view, t) {
        Ok(None) => return Ok(true),
        Ok(Some(reason)) => tracing::warn!(reason, "hint click refused"),
        Err(e) => tracing::warn!(hresult = e.code().0, "hint click failed"),
    }
    Ok(false)
}

fn attempt(api: &IUIAutomation, view: View, t: &Target) -> Result<Option<&'static str>> {
    let hwnd = view.window as _;
    let (x, y) = t.point;
    unsafe {
        let window_matches = || {
            GetForegroundWindow() == hwnd
                && scroll::bounds(view.window) == Some(view.bounds)
                && GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) == hwnd
        };
        let available = || -> Result<bool> {
            Ok(
                still_on_target(t.rect, t.element.CurrentBoundingRectangle()?, t.point)
                    && t.element.CurrentIsEnabled()?.as_bool()
                    && !t.element.CurrentIsOffscreen()?.as_bool(),
            )
        };
        if !available()? {
            return Ok(Some("moved before hover"));
        }
        if !window_matches() {
            return Ok(Some("window changed before hover"));
        }
        if SetCursorPos(x, y) == 0 {
            return Ok(Some("cursor"));
        }
        // Hover can reveal buttons, start a transition or briefly make the
        // provider report a stale element. Give it time to settle and check
        // again; every attempt applies the same rules and none of them clicks.
        let mut reason = "covered";
        let mut under = std::ptr::null_mut();
        let mut verified = false;
        for _ in 0..6 {
            std::thread::sleep(std::time::Duration::from_millis(32));
            if !window_matches() {
                return Ok(Some("window changed after hover"));
            }
            // A dedicated child HWND is a direct hit even if the accessibility
            // provider cannot resolve the point. Shared host windows are not.
            under = WindowFromPoint(POINT { x, y });
            let native = under != hwnd
                && !under.is_null()
                && scroll::bounds(under as usize) == Some(t.rect)
                && t.element
                    .CurrentNativeWindowHandle()
                    .is_ok_and(|h| h.0 == under);
            if !native && !hit_matches(api, t).unwrap_or(false) {
                reason = "covered";
            } else if !available().unwrap_or(false) {
                reason = "moved after hover";
            } else {
                verified = true;
                break;
            }
        }
        if !verified {
            return Ok(Some(reason));
        }
        if !window_matches() || WindowFromPoint(POINT { x, y }) != under {
            return Ok(Some("window changed before click"));
        }
        Ok((!click(x, y)).then_some("pointer moved"))
    }
}
