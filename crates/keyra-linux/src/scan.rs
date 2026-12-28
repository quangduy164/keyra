//! AT-SPI worker: keep only the last scan and verify every hint before click.
mod native;
use gtk::glib;
use native::*;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{self, BufRead, Write},
    time::{Duration, Instant},
};

type Point = [i32; 2];
type Rect = [i32; 4];

fn window(pid: u32) -> Option<Node> {
    let mut visible = vec![];
    for app in Node::desktop()?.children().filter(|a| a.pid() == pid) {
        for frame in app.children() {
            let Some(s) = frame.states() else { continue };
            if s.has(ATSPI_STATE_ACTIVE) {
                return Some(frame);
            }
            if s.has(ATSPI_STATE_SHOWING) {
                visible.push(frame)
            }
        }
    }
    if visible.len() == 1 {
        visible.pop()
    } else {
        None
    }
}
fn action(role: AtspiRole) -> bool {
    matches!(
        role,
        ATSPI_ROLE_PUSH_BUTTON
            | ATSPI_ROLE_TOGGLE_BUTTON
            | ATSPI_ROLE_CHECK_BOX
            | ATSPI_ROLE_RADIO_BUTTON
            | ATSPI_ROLE_LINK
            | ATSPI_ROLE_ENTRY
            | ATSPI_ROLE_COMBO_BOX
            | ATSPI_ROLE_PAGE_TAB
            | ATSPI_ROLE_MENU_ITEM
            | ATSPI_ROLE_CHECK_MENU_ITEM
            | ATSPI_ROLE_RADIO_MENU_ITEM
            | ATSPI_ROLE_MENU
            | ATSPI_ROLE_LIST_ITEM
    )
}
// GTK4 can omit SHOWING on visible descendants. Require a fresh hit test instead.
fn enabled(s: &States) -> bool {
    s.has(ATSPI_STATE_VISIBLE)
        && (s.has(ATSPI_STATE_ENABLED) || s.has(ATSPI_STATE_SENSITIVE))
        && !s.has(ATSPI_STATE_DEFUNCT)
}
fn hit(frame: &Node, p: Point) -> Option<Node> {
    let mut n = frame.clone();
    for _ in 0..32 {
        match n.child_at(p) {
            Some(child) if child != n => n = child,
            _ => {
                // Some GTK4 containers do not implement GetAccessibleAtPoint.
                // Never guess the stacking order when siblings overlap.
                let mut next = None;
                for (i, child) in n.children().take(65).enumerate() {
                    if i == 64 {
                        return None;
                    }
                    if !child.states()?.has(ATSPI_STATE_VISIBLE) {
                        continue;
                    }
                    let [x, y, w, h] = child.rect()?;
                    if (x..x.saturating_add(w)).contains(&p[0])
                        && (y..y.saturating_add(h)).contains(&p[1])
                    {
                        if next.is_some() {
                            return None;
                        }
                        next = Some(child);
                    }
                }
                match next {
                    Some(child) => n = child,
                    None => return Some(n),
                }
            }
        }
    }
    None
}
fn matches_hit(frame: &Node, target: &Node, p: Point) -> bool {
    let mut current = hit(frame, p);
    for _ in 0..16 {
        let Some(node) = current else { return false };
        if node == *target {
            return true;
        }
        if action(node.role()) {
            return false;
        }
        current = node.parent();
    }
    false
}
fn text_at(frame: &Node, args: [i32; 10], end: Option<Point>) -> Option<Value> {
    let [_, _, w, h] = frame.rect()?;
    let bounds = args[2..]
        .as_chunks::<4>()
        .0
        .iter()
        .find(|b| w.abs_diff(b[2]) <= 2 && h.abs_diff(b[3]) <= 2)?;
    let p = [
        args[0].checked_sub(bounds[0])?,
        args[1].checked_sub(bounds[1])?,
    ];
    if !(0..w).contains(&p[0]) || !(0..h).contains(&p[1]) {
        return None;
    }
    let mut node = hit(frame, p)?;
    let mut candidate = None;
    let mut link = false;
    for _ in 0..32 {
        if node == *frame {
            let text: Node = candidate?;
            if link {
                let Some([x, y]) = end else {
                    return Some(json!("link"));
                };
                let q = [x.checked_sub(bounds[0])?, y.checked_sub(bounds[1])?];
                if hit(frame, q)? != hit(frame, p)? {
                    return None;
                }
                return Some(json!(text.select_range(p, q)));
            }
            return Some(json!(end.is_none()));
        }
        let role = node.role();
        link |= role == ATSPI_ROLE_LINK;
        if role == ATSPI_ROLE_PASSWORD_TEXT
            || (action(role)
                && !matches!(
                    role,
                    ATSPI_ROLE_ENTRY | ATSPI_ROLE_LIST_ITEM | ATSPI_ROLE_LINK
                ))
        {
            return None;
        }
        if candidate.is_none() {
            let s = node.states()?;
            let selectable = s.has(ATSPI_STATE_SELECTABLE_TEXT);
            if s.has(ATSPI_STATE_VISIBLE)
                && (selectable
                    || matches!(
                        role,
                        ATSPI_ROLE_TEXT
                            | ATSPI_ROLE_TERMINAL
                            | ATSPI_ROLE_LINK
                            | ATSPI_ROLE_ENTRY
                            | ATSPI_ROLE_PARAGRAPH
                            | ATSPI_ROLE_STATIC
                            | ATSPI_ROLE_HEADING
                    ))
                && (role == ATSPI_ROLE_TERMINAL
                    || node.text(p, selectable || s.has(ATSPI_STATE_EDITABLE)))
            {
                candidate = Some(node.clone());
            }
        }
        node = node.parent()?;
    }
    None
}
struct Target {
    node: Node,
    rect: Rect,
    point: Point,
}
struct Scan {
    frame: Node,
    targets: Vec<Target>,
}
impl Target {
    fn in_place(&self) -> bool {
        self.node.rect().is_some_and(|r| {
            let [x, y, w, h] = r;
            (x..x.saturating_add(w)).contains(&self.point[0])
                && (y..y.saturating_add(h)).contains(&self.point[1])
                && r.into_iter()
                    .zip(self.rect)
                    .all(|(a, b)| a.abs_diff(b) <= 2)
        })
    }
}
impl Scan {
    fn verify(&self, i: usize) -> bool {
        let Some(t) = self.targets.get(i) else {
            return false;
        };
        t.node.clear();
        t.node.states().as_ref().is_some_and(enabled)
            && t.in_place()
            && matches_hit(&self.frame, &t.node, t.point)
    }
    fn changed(&self, cursor: usize) -> bool {
        let n = self.targets.len();
        (0..n.min(8)).any(|i| {
            let t = &self.targets[(cursor.wrapping_add(i)) % n];
            t.node.clear();
            !t.in_place() || !t.node.states().as_ref().is_some_and(enabled)
        })
    }
    fn collect(frame: Node, scroll: bool) -> Option<(Self, Value)> {
        let [_, _, width, height] = frame.rect()?;
        let mut found = BTreeMap::new();
        let mut panes: Vec<Rect> = vec![];
        let mut stack = vec![frame.clone()];
        let mut focus = None;
        let start = Instant::now();
        let limit = if scroll {
            Duration::from_millis(100)
        } else {
            Duration::from_secs(3)
        };
        for _ in 0..6000 {
            if found.len() >= 400 || start.elapsed() > limit {
                break;
            }
            let Some(node) = stack.pop() else { break };
            let role = node.role();
            if panes.len() < 32
                && matches!(
                    role,
                    ATSPI_ROLE_SCROLL_PANE
                        | ATSPI_ROLE_DOCUMENT_WEB
                        | ATSPI_ROLE_TREE_TABLE
                        | ATSPI_ROLE_LIST_BOX
                        | ATSPI_ROLE_TREE
                )
                && node.states().is_some_and(|s| s.has(ATSPI_STATE_VISIBLE))
                && let Some([x, y, w, h]) = node.rect()
            {
                let [l, t, r, b] = [
                    x.max(0),
                    y.max(0),
                    x.saturating_add(w).min(width),
                    y.saturating_add(h).min(height),
                ];
                let center = |a: Rect| {
                    (
                        a[0].saturating_add(a[2]) / 16,
                        a[1].saturating_add(a[3]) / 16,
                    )
                };
                let rect = [l, t, r, b];
                if r.saturating_sub(l) >= 100
                    && b.saturating_sub(t) >= 100
                    && !panes.iter().any(|a| center(*a) == center(rect))
                {
                    panes.push(rect)
                }
            }
            if scroll
                && node.states().is_some_and(|s| s.has(ATSPI_STATE_FOCUSED))
                && let Some([x, y, w, h]) = node.rect()
            {
                focus = Some([x.saturating_add(w / 2), y.saturating_add(h / 2)]);
            }
            if !scroll
                && (action(role) || role == ATSPI_ROLE_TEXT)
                && let Some(s) = node.states()
                && enabled(&s)
                && (role != ATSPI_ROLE_TEXT || s.has(ATSPI_STATE_EDITABLE))
                && let Some(rect @ [x, y, w, h]) = node.rect()
                && w > 0
                && h > 0
            {
                let p = [x.saturating_add(w / 2), y.saturating_add(h / 2)];
                if (0..width).contains(&p[0])
                    && (0..height).contains(&p[1])
                    && matches_hit(&frame, &node, p)
                {
                    found.insert(
                        (p[1], p[0]),
                        Target {
                            node: node.clone(),
                            rect,
                            point: p,
                        },
                    );
                    if s.has(ATSPI_STATE_FOCUSED) {
                        focus = Some(p)
                    }
                }
            }
            stack.extend(node.children().rev().take(if scroll { 64 } else { 3000 }));
        }
        let targets: Vec<_> = found.into_values().collect();
        let points: Vec<_> = targets.iter().map(|t| t.point).collect();
        Some((
            Self { frame, targets },
            json!([width, height, points, panes, focus]),
        ))
    }
}

// Match only one exact path and one identifiable window. Never activate a
// similarly named tab or invoke arbitrary button actions.
fn find_tab(path: &str, windows: Vec<crate::catalog::Window>) -> Option<u64> {
    if !std::path::Path::new(path).is_absolute() {
        return None;
    }
    let start = Instant::now();
    let mut found = None;
    for app in Node::desktop()?.children() {
        let pid = i64::from(app.pid());
        let candidates: Vec<_> = windows.iter().filter(|w| w.3 == pid && pid > 0).collect();
        if candidates.is_empty() {
            continue;
        }
        for frame in app.children() {
            let mut matching = candidates
                .iter()
                .filter(|w| !w.2.is_empty() && frame.named(&w.2, false));
            let Some(w) = matching.next() else { continue };
            if matching.next().is_some() {
                continue;
            }
            let mut stack = vec![frame.clone()];
            while let Some(node) = stack.pop() {
                if start.elapsed() > Duration::from_millis(240) {
                    return None;
                }
                match node.role() {
                    ATSPI_ROLE_PAGE_TAB if node.named(path, false) || node.named(path, true) => {
                        if found.is_some() {
                            return None;
                        }
                        found = Some((w.0, node));
                    }
                    ATSPI_ROLE_DOCUMENT_WEB | ATSPI_ROLE_DOCUMENT_TEXT | ATSPI_ROLE_TERMINAL => {
                        continue;
                    }
                    _ => stack.extend(node.children().take(128)),
                }
            }
        }
    }
    let (id, node) = found?;
    node.clear();
    ((node.named(path, false) || node.named(path, true)) && node.select_tab()).then_some(id)
}

fn handle(last: &mut Option<Scan>, request: Value) -> Option<Value> {
    if let Some(path) = request["tab"].as_str() {
        return find_tab(
            path,
            serde_json::from_value(request["windows"].clone()).ok()?,
        )
        .map(Value::from);
    }
    if let Some(cursor) = request["check"].as_u64() {
        return Some(json!(last.as_ref()?.changed(cursor as usize)));
    }
    if let Some(pid) = request.get("pid") {
        let frame = window(pid.as_u64()?.try_into().ok()?)?;
        if let Some(args) = request.get("drag") {
            let coords = serde_json::from_value(args.clone()).ok()?;
            let end = serde_json::from_value(request["select"].clone()).ok()?;
            return Some(text_at(&frame, coords, end).unwrap_or(json!(false)));
        }
        let (scan, mut data) = Scan::collect(frame, request["scroll"] == true)?;
        if request["refresh"] == true {
            let old = last.as_ref().filter(|s| s.frame == scan.frame)?;
            // AT-SPI proxies are interned by libatspi. Only send previous
            // indices, never accessible names or object addresses.
            let previous: Vec<_> = scan
                .targets
                .iter()
                .map(|t| old.targets.iter().position(|o| o.node == t.node))
                .collect();
            data.as_array_mut()?.push(json!(previous));
        }
        *last = Some(scan);
        Some(data)
    } else {
        Some(json!(
            last.as_ref()?
                .verify(request["index"].as_u64()?.try_into().ok()?)
        ))
    }
}

pub fn run() -> crate::Result {
    native::init();
    let ctx = glib::MainContext::default();
    let debug = std::env::var("KEYRA_LOG").as_deref() == Ok("debug");
    let mut last = None;
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        while ctx.pending() {
            ctx.iteration(false);
        }
        let start = Instant::now();
        let result = serde_json::from_str(&line?)
            .ok()
            .and_then(|r| handle(&mut last, r));
        if debug {
            eprintln!(
                "keyra worker: {} us, targets={}",
                start.elapsed().as_micros(),
                last.as_ref().map_or(0, |s| s.targets.len())
            );
        }
        writeln!(out, "{}", result.unwrap_or(Value::Null))?;
        out.flush()?;
    }
    Ok(())
}
