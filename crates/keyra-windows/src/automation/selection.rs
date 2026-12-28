use super::*;

// Dragging a link with the mouse can navigate, download or reorder a row.
// Ask the enclosing text provider for a selection without invoking the link.
pub(super) fn select_text(
    api: &IUIAutomation,
    window: usize,
    origin: POINT,
    positions: Receiver<POINT>,
    gesture: crate::keyboard::Gesture,
) -> Result<()> {
    use TextPatternRangeEndpoint_End as END;
    use TextPatternRangeEndpoint_Start as START;
    let point = |p: POINT| windows::Win32::Foundation::POINT { x: p.x, y: p.y };
    let inside = |p: POINT| unsafe {
        GetForegroundWindow() == window as _
            && GetAncestor(WindowFromPoint(p), GA_ROOT) == window as _
    };
    if !gesture.current() || !inside(origin) {
        return Ok(());
    }
    unsafe {
        let walker = api.RawViewWalker()?;
        let mut element = api.ElementFromPoint(point(origin))?;
        for _ in 0..40 {
            if element.CurrentIsPassword()?.as_bool() {
                break;
            }
            let kind = element.CurrentControlType()?;
            if let Ok(text) =
                element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
                && text.SupportedTextSelection()? != SupportedTextSelection_None
            {
                let anchor = text.RangeFromPoint(point(origin))?;
                let mut partial = false;
                while let Ok(mut p) = positions.recv() {
                    // The pointer can move faster than a remote provider replies.
                    for newer in positions.try_iter() {
                        p = newer;
                    }
                    if !gesture.current() || !inside(p) {
                        break;
                    }
                    let end = text.RangeFromPoint(point(p))?;
                    let order = anchor.CompareEndpoints(START, &end, START)?;
                    // An ambiguous caret is not permission to select a whole
                    // link, which can span several lines.
                    if order == 0 && !partial {
                        continue;
                    }
                    partial |= order != 0;
                    let range = anchor.Clone()?;
                    if order > 0 {
                        range.MoveEndpointByRange(END, &anchor, START)?;
                        range.MoveEndpointByRange(START, &end, START)?;
                    } else {
                        range.MoveEndpointByRange(END, &end, START)?;
                    }
                    if !gesture.current() || !inside(origin) {
                        break;
                    }
                    range.Select()?;
                }
                break;
            }
            if kind == UIA_WindowControlTypeId {
                break;
            }
            element = walker.GetParentElement(&element)?;
        }
    }
    Ok(())
}

// Windows Terminal hosts tabs and terminal panes in the same XAML window.
// Only the terminal surface may start a drag when the I-beam is missing.
pub(super) fn terminal_surface(api: &IUIAutomation, point: POINT) -> Result<bool> {
    unsafe {
        let hit = api.ElementFromPoint(windows::Win32::Foundation::POINT {
            x: point.x,
            y: point.y,
        })?;
        Ok(hit.CurrentClassName()? == "TermControl")
    }
}
