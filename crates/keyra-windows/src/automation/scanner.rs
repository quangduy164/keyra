use super::*;

// Reuse the provider-side filter and property list, never elements or screen
// coordinates, across different windows on this COM apartment.
pub(super) struct ScanQuery {
    filter: IUIAutomationCondition,
    cache: IUIAutomationCacheRequest,
}

impl ScanQuery {
    pub(super) fn new(api: &IUIAutomation) -> Result<Self> {
        unsafe {
            let cache = api.CreateCacheRequest()?;
            scroll::cache(&cache)?;
            cache.AddProperty(UIA_AriaRolePropertyId)?;
            for id in [UIA_ControlTypePropertyId, UIA_BoundingRectanglePropertyId] {
                cache.AddProperty(id)?;
            }
            // Filter in the provider before it builds and marshals the cache.
            let visible = api.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &false.into())?;
            let enabled = api.CreatePropertyCondition(UIA_IsEnabledPropertyId, &true.into())?;
            let filter = api.CreateAndCondition(&visible, &enabled)?;
            // Skip static text before marshalling the tree. Keep scrolling text
            // providers; native scrolling controls are also collected above.
            let text = api.CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &UIA_TextControlTypeId.0.into(),
            )?;
            let scrollable = api
                .CreatePropertyCondition(UIA_ScrollVerticallyScrollablePropertyId, &true.into())?;
            // Chromium maps role=alert to UIA_Text, despite its interactive children.
            let alert = api.CreatePropertyCondition(UIA_AriaRolePropertyId, &"alert".into())?;
            let status = api.CreatePropertyCondition(UIA_AriaRolePropertyId, &"status".into())?;
            let useful = api.CreateOrCondition(
                &api.CreateNotCondition(&text)?,
                &api.CreateOrCondition(&scrollable, &api.CreateOrCondition(&alert, &status)?)?,
            )?;
            let filter = api.CreateAndCondition(&filter, &useful)?;
            Ok(Self { filter, cache })
        }
    }
}

#[cfg(test)]
pub(super) fn scan(api: &IUIAutomation, view: View) -> Result<Snapshot> {
    scan_with(api, view, &ScanQuery::new(api)?)
}

pub(super) fn scan_with(api: &IUIAutomation, view: View, query: &ScanQuery) -> Result<Snapshot> {
    let View {
        window,
        screen: s,
        bounds,
        ..
    } = view;
    unsafe {
        #[cfg(test)]
        let begin = std::time::Instant::now();
        let root = api.ElementFromHandle(HWND(window as _))?;
        let mut areas = Vec::new();
        let mut panes = scroll::native_panes(window, bounds);
        let mut columns = scroll::Columns::default();
        #[cfg(test)]
        let setup = begin.elapsed();
        let all = root.FindAllBuildCache(TreeScope_Subtree, &query.filter, &query.cache)?;
        #[cfg(test)]
        let fetch = begin.elapsed() - setup;
        let mut targets: Vec<Target> = Vec::new();
        let mut rows = Vec::new();
        let mut occupied = std::collections::HashSet::new();
        let mut surfaces = Vec::new();
        let mut candidates = Vec::new();
        for i in 0..all.Length()?.min(10000) {
            let Ok(element) = all.GetElement(i) else {
                continue;
            };
            let Ok(kind) = element.CachedControlType() else {
                continue;
            };
            let Ok(rect) = element.CachedBoundingRectangle() else {
                continue;
            };
            // Keep overlapping list bounds for column detection, but discard
            // fully clipped objects before evaluating patterns or ARIA roles.
            if rect.right <= bounds.left.max(s.x)
                || rect.bottom <= bounds.top.max(s.y)
                || rect.left >= bounds.right.min(s.x + s.width)
                || rect.top >= bounds.bottom.min(s.y + s.height)
                || rect.right <= rect.left
                || rect.bottom <= rect.top
            {
                continue;
            }
            columns.observe(bounds, rect, kind);
            if let Some(p) = scroll::pane(&element, bounds, rect, kind) {
                panes.push(p);
            }
            if !clickable(kind) {
                if rect.right > rect.left
                    && rect.bottom > rect.top
                    && (kind == UIA_MenuControlTypeId
                        || element.CachedAriaRole().is_ok_and(|role| {
                            matches!(
                                role.to_string().as_str(),
                                "alert" | "alertdialog" | "dialog" | "menu" | "status"
                            )
                        }))
                {
                    surfaces.push(Surface { rect, element });
                }
                continue;
            }
            candidates.push((element, kind, rect));
        }
        for (element, kind, rect) in candidates {
            if targets.len() >= LIMIT {
                break;
            }
            let left = rect.left.max(s.x).max(bounds.left);
            let top = rect.top.max(s.y).max(bounds.top);
            let right = rect.right.min(s.x + s.width).min(bounds.right);
            let bottom = rect.bottom.min(s.y + s.height).min(bounds.bottom);
            if right <= left || bottom <= top {
                continue;
            }
            let point = exposed_center(
                RECT {
                    left,
                    right,
                    top,
                    bottom,
                },
                targets.iter().map(|t| t.rect),
            );
            let target = Target {
                element,
                rect,
                point,
            };
            if !exposed(api, window, &target, &surfaces) {
                continue;
            }
            if [
                UIA_ListItemControlTypeId,
                UIA_DataItemControlTypeId,
                UIA_TreeItemControlTypeId,
            ]
            .contains(&kind)
            {
                if rows.len() < LIMIT {
                    rows.push(target);
                }
            } else {
                // Chromium can round the centers of a nested button and link
                // one pixel apart. Keep the innermost action, never a sibling.
                if let Some(outer) = targets
                    .iter_mut()
                    .rev()
                    .find(|t| t.point.0.abs_diff(point.0) <= 1 && t.point.1.abs_diff(point.1) <= 1)
                    && (outer.point == point || !occupied.contains(&point))
                    && ancestor_without_intervening_action(api, &target.element, &outer.element)
                        .unwrap_or(false)
                {
                    occupied.remove(&outer.point);
                    occupied.insert(point);
                    *outer = target;
                } else if occupied.insert(point) {
                    targets.push(target);
                }
            }
        }
        let actions = targets.len();
        for row in rows {
            if targets.len() == LIMIT {
                break;
            }
            if !targets[..actions]
                .iter()
                .any(|a| represented_by_child(row.rect, a.rect))
                && occupied.insert(row.point)
            {
                targets.push(row);
            }
        }
        columns.append(bounds, &mut panes);
        for p in panes {
            let (x, y) = p.area.anchor(bounds);
            if !surfaces.iter().any(|layer| contains(layer.rect, (x, y)))
                && GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) as usize == window
                && (s.x..s.x + s.width).contains(&x)
                && (s.y..s.y + s.height).contains(&y)
                && !areas.iter().any(|hint: &HintPoint| {
                    hint.point == (x, y) || hint.area.is_some_and(|a| a.matches(p.area))
                })
            {
                areas.push(HintPoint {
                    id: None,
                    point: (x, y),
                    area: Some(p.area),
                    rect: None,
                });
            }
        }
        targets.sort_by_key(|t| (t.point.1, t.point.0));
        areas.sort_by_key(|h| (h.point.1, h.point.0));
        areas.truncate(LIMIT);
        let offset = areas.len();
        areas.extend(targets.iter().take(LIMIT - offset).map(|t| HintPoint {
            id: runtime_id(&t.element),
            point: t.point,
            area: None,
            rect: Some(t.rect),
        }));
        #[cfg(test)]
        if view.revision < 3 {
            println!(
                "setup {setup:?} fetch {fetch:?} rank {:?}",
                begin.elapsed() - setup - fetch
            );
        }
        Ok(Snapshot {
            points: areas,
            targets,
            offset,
        })
    }
}

// UIA runtime IDs are opaque integer sequences; never key a click by position.
fn runtime_id(element: &IUIAutomationElement) -> Option<Vec<i32>> {
    use windows::Win32::System::Ole::*;
    // SAFETY: GetRuntimeId transfers one SAFEARRAY of signed 32-bit integers.
    // Validate its shape before copying, then release even on lookup failure.
    unsafe {
        let array = element.GetRuntimeId().ok()?;
        if array.is_null() {
            return None;
        }
        let result = (|| {
            if SafeArrayGetDim(array) != 1 || SafeArrayGetElemsize(array) != 4 {
                return None;
            }
            let first = SafeArrayGetLBound(array, 1).ok()?;
            let last = SafeArrayGetUBound(array, 1).ok()?;
            if last < first || last.abs_diff(first) >= 128 {
                return None;
            }
            (first..=last)
                .map(|i| {
                    let mut part = 0_i32;
                    SafeArrayGetElement(array, &i, (&raw mut part).cast()).ok()?;
                    Some(part)
                })
                .collect()
        })();
        let _ = SafeArrayDestroy(array);
        result
    }
}
