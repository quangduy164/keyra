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
fn text_at(frame: &Node, args: [i32; 10]) -> Option<bool> {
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
    let mut candidate = false;
    for _ in 0..32 {
        if node == *frame {
            return Some(candidate);
        }
        let role = node.role();
        if matches!(role, ATSPI_ROLE_PASSWORD_TEXT | ATSPI_ROLE_TERMINAL)
            || (action(role) && !matches!(role, ATSPI_ROLE_ENTRY | ATSPI_ROLE_LIST_ITEM))
        {
            return None;
        }
        if !candidate {
            let s = node.states()?;
            let selectable = s.has(ATSPI_STATE_SELECTABLE_TEXT);
            if s.has(ATSPI_STATE_VISIBLE)
                && (selectable
                    || matches!(
                        role,
                        ATSPI_ROLE_TEXT
                            | ATSPI_ROLE_ENTRY
                            | ATSPI_ROLE_PARAGRAPH
                            | ATSPI_ROLE_STATIC
                            | ATSPI_ROLE_HEADING
                    ))
            {
                candidate = node.text(p, selectable || s.has(ATSPI_STATE_EDITABLE));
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
impl Scan {
    fn verify(&self, i: usize) -> bool {
        let Some(t) = self.targets.get(i) else {
            return false;
        };
        t.node.clear();
        t.node.states().as_ref().is_some_and(enabled)
            && t.node.rect() == Some(t.rect)
            && matches_hit(&self.frame, &t.node, t.point)
    }
    fn collect(frame: Node) -> Option<(Self, Value)> {
        let [_, _, width, height] = frame.rect()?;
        let mut found = BTreeMap::new();
        let mut panes: Vec<Rect> = vec![];
        let mut stack = vec![frame.clone()];
        let mut focus = None;
        let start = Instant::now();
        for _ in 0..6000 {
            if found.len() >= 400 || start.elapsed() > Duration::from_secs(3) {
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
            if (action(role) || role == ATSPI_ROLE_TEXT)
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
            stack.extend(node.children().rev());
        }
        let targets: Vec<_> = found.into_values().collect();
        let points: Vec<_> = targets.iter().map(|t| t.point).collect();
        Some((
            Self { frame, targets },
            json!([width, height, points, panes, focus]),
        ))
    }
}

fn handle(last: &mut Option<Scan>, request: Value) -> Option<Value> {
    if let Some(pid) = request.get("pid") {
        *last = None;
        let frame = window(pid.as_u64()?.try_into().ok()?)?;
        if let Some(args) = request.get("drag") {
            let coords = serde_json::from_value(args.clone()).ok()?;
            return Some(json!(text_at(&frame, coords).unwrap_or(false)));
        }
        let (scan, data) = Scan::collect(frame)?;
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
    let mut last = None;
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        while ctx.pending() {
            ctx.iteration(false);
        }
        let result = serde_json::from_str(&line?)
            .ok()
            .and_then(|r| handle(&mut last, r));
        writeln!(out, "{}", result.unwrap_or(Value::Null))?;
        out.flush()?;
    }
    Ok(())
}
