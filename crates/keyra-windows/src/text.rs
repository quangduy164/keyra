//! Text mode keeps UI Automation ranges on a short-lived MTA worker.
//! Only explicit Enter transfers the selected text to the clipboard.
use crate::{
    hints,
    overlay::{Badge, BadgeKind, Overlay, Region},
    scroll,
};
use keyra_core::hints::{LIMIT, labels};
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{HWND, RECT},
        System::Com::*,
        UI::Accessibility::*,
    },
    core::Result,
};
use windows_sys::Win32::{
    Foundation::GlobalFree,
    System::{DataExchange::*, Memory::*},
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

static ACTIVE: AtomicUsize = AtomicUsize::new(0);
enum Update {
    Draw(Vec<Badge>),
    Copy(String),
    Error(&'static str),
}
pub struct Selection {
    owner: usize,
    window: usize,
    bounds: RECT,
    overlay: Overlay,
    keys: SyncSender<u16>,
    updates: Receiver<Update>,
    deadline: Option<Instant>,
    failed: bool,
}

fn banner(screen: Region, msg: &str) -> Badge {
    (
        screen.width / 2,
        screen.height - 65,
        msg.into(),
        BadgeKind::Message,
    )
}

impl Selection {
    pub fn open(owner: windows_sys::Win32::Foundation::HWND) -> Option<Self> {
        let window = unsafe { GetForegroundWindow() } as usize;
        let bounds = scroll::bounds(window)?;
        let overlay = Overlay::hints()?;
        let screen = overlay.screen();
        let (keys, rx) = mpsc::sync_channel(16);
        let (tx, updates) = mpsc::channel();
        if ACTIVE.load(Ordering::Relaxed) >= 2 {
            return None;
        }
        let wake = owner as usize;
        ACTIVE.fetch_add(1, Ordering::Relaxed);
        if std::thread::Builder::new()
            .name("keyra-text".into())
            .spawn(move || {
                let send = |update| {
                    let ok = tx.send(update).is_ok();
                    if ok {
                        unsafe {
                            PostMessageW(wake as _, hints::READY, 0, 0);
                        }
                    }
                    ok
                };
                unsafe {
                    SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                    if CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() {
                        if session(window, bounds, screen, rx, &send).is_err() {
                            send(Update::Error("Không thể chọn văn bản này"));
                        }
                        CoUninitialize();
                    }
                }
                ACTIVE.fetch_sub(1, Ordering::Relaxed);
            })
            .is_err()
        {
            ACTIVE.fetch_sub(1, Ordering::Relaxed);
            return None;
        }
        if unsafe { SetTimer(owner, hints::TIMER, 100, None) } == 0 {
            return None;
        }
        overlay.display(vec![banner(screen, "Đang tìm văn bản…   Esc: hủy")]);
        Some(Self {
            owner: wake,
            window,
            bounds,
            overlay,
            keys,
            updates,
            deadline: Some(Instant::now() + Duration::from_secs(5)),
            failed: false,
        })
    }

    fn valid(&self) -> bool {
        unsafe {
            GetForegroundWindow() as usize == self.window
                && scroll::bounds(self.window) == Some(self.bounds)
        }
    }
    pub fn handle(&mut self, key: u16) -> bool {
        if key == VK_ESCAPE || !self.valid() || self.failed {
            return false;
        }
        if (VK_A..=VK_Z).contains(&key) || matches!(key, VK_BACK | VK_RETURN | VK_SPACE) {
            if self.keys.try_send(key).is_err() {
                return false;
            }
            self.deadline = Some(Instant::now() + Duration::from_secs(5));
        }
        true
    }
    fn error(&mut self, msg: &str) {
        self.failed = true;
        self.deadline = Some(Instant::now() + Duration::from_millis(1400));
        self.overlay
            .display(vec![banner(self.overlay.screen(), msg)]);
    }
    pub fn poll(&mut self) -> bool {
        if !self.valid() || self.deadline.is_some_and(|d| Instant::now() >= d) {
            return false;
        }
        if self.failed {
            return true;
        }
        loop {
            match self.updates.try_recv() {
                Ok(Update::Draw(badges)) => {
                    self.deadline = None;
                    self.overlay.display(badges);
                }
                Ok(Update::Copy(text)) => {
                    if !self.valid() || clipboard(self.owner, &text) {
                        return false;
                    }
                    self.error("Không ghi được clipboard");
                    return true;
                }
                Ok(Update::Error(msg)) => {
                    self.error(msg);
                    return true;
                }
                Err(mpsc::TryRecvError::Empty) => return true,
                Err(mpsc::TryRecvError::Disconnected) => return false,
            }
        }
    }
}
impl Drop for Selection {
    fn drop(&mut self) {
        unsafe {
            KillTimer(self.owner as _, hints::TIMER);
        }
    }
}

fn clipboard(owner: usize, text: &str) -> bool {
    if text.is_empty() || text.contains('\0') {
        return false;
    }
    let data = crate::wide(text);
    // CF_UNICODETEXT transfers ownership of the movable allocation on success.
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2);
        if mem.is_null() {
            return false;
        }
        let ptr = GlobalLock(mem) as *mut u16;
        if !ptr.is_null() {
            std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len());
            GlobalUnlock(mem);
            if OpenClipboard(owner as _) != 0 {
                let written = EmptyClipboard() != 0 && !SetClipboardData(13, mem).is_null();
                CloseClipboard();
                if written {
                    return true;
                }
            }
        }
        GlobalFree(mem);
        false
    }
}

struct Block {
    element: IUIAutomationElement,
    rect: RECT,
    kind: UIA_CONTROLTYPE_ID,
}
impl Block {
    fn valid(&self) -> bool {
        unsafe {
            self.element.CurrentBoundingRectangle().ok() == Some(self.rect)
                && self.element.CurrentIsPassword().is_ok_and(|v| !v.as_bool())
                && self
                    .element
                    .CurrentIsOffscreen()
                    .is_ok_and(|v| !v.as_bool())
        }
    }
    fn range(&self, docs: &[Block]) -> Option<IUIAutomationTextRange> {
        if !self.valid() {
            return None;
        }
        unsafe {
            if self.kind != UIA_EditControlTypeId {
                for doc in docs {
                    if let Ok(pattern) = doc
                        .element
                        .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
                        && let Ok(r) = pattern.RangeFromChild(&self.element)
                    {
                        return Some(r);
                    }
                }
            }
            let pattern = self
                .element
                .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
                .ok()?;
            if self.kind == UIA_DocumentControlTypeId {
                pattern.GetVisibleRanges().ok()?.GetElement(0).ok()
            } else {
                pattern.DocumentRange().ok()
            }
        }
    }
}

fn blocks(window: usize, screen: Region) -> Result<(Vec<Block>, Vec<Block>)> {
    unsafe {
        let api: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let root = api.ElementFromHandle(HWND(window as _))?;
        let cache = api.CreateCacheRequest()?;
        for id in [
            UIA_ControlTypePropertyId,
            UIA_BoundingRectanglePropertyId,
            UIA_IsPasswordPropertyId,
        ] {
            cache.AddProperty(id)?;
        }
        let visible = api.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &false.into())?;
        let all = root.FindAllBuildCache(TreeScope_Subtree, &visible, &cache)?;
        let mut blocks = vec![];
        let mut docs = vec![];
        let mut protected = false;
        for i in 0..all.Length()?.min(10000) {
            let Ok(element) = all.GetElement(i) else {
                continue;
            };
            let Ok(kind) = element.CachedControlType() else {
                continue;
            };
            if ![
                UIA_TextControlTypeId,
                UIA_EditControlTypeId,
                UIA_DocumentControlTypeId,
                UIA_HyperlinkControlTypeId,
            ]
            .contains(&kind)
            {
                continue;
            }
            if !element.CachedIsPassword().is_ok_and(|v| !v.as_bool()) {
                protected = true;
                continue;
            }
            let Ok(rect) = element.CachedBoundingRectangle() else {
                continue;
            };
            if rect.right.min(screen.x + screen.width) <= rect.left.max(screen.x)
                || rect.bottom.min(screen.y + screen.height) <= rect.top.max(screen.y)
            {
                continue;
            }
            let block = Block {
                element,
                rect,
                kind,
            };
            if kind == UIA_DocumentControlTypeId {
                docs.push(block)
            } else {
                blocks.push(block)
            }
        }
        if protected {
            docs.clear()
        }
        if !blocks.iter().any(|b| b.kind == UIA_TextControlTypeId) {
            blocks.append(&mut docs);
        }
        blocks.sort_by_key(|b| (b.rect.top, b.rect.left));
        blocks.dedup_by_key(|b| (b.rect.top, b.rect.left, b.rect.right, b.rect.bottom));
        blocks.truncate(LIMIT);
        Ok((blocks, docs))
    }
}

fn adjust(range: &IUIAutomationTextRange, key: u16) -> Result<()> {
    let (edge, direction) = match key {
        VK_W => (TextPatternRangeEndpoint_Start, -1),
        VK_S => (TextPatternRangeEndpoint_Start, 1),
        VK_A => (TextPatternRangeEndpoint_End, -1),
        VK_D => (TextPatternRangeEndpoint_End, 1),
        _ => return Ok(()),
    };
    unsafe {
        let candidate = range.Clone()?;
        candidate.MoveEndpointByUnit(edge, TextUnit_Character, direction)?;
        if candidate.CompareEndpoints(
            TextPatternRangeEndpoint_Start,
            &candidate,
            TextPatternRangeEndpoint_End,
        )? < 0
        {
            range.MoveEndpointByRange(edge, &candidate, edge)?;
        }
    }
    Ok(())
}

const COPY_LIMIT: i32 = 1_000_000;

// Keep each adjustment to one bounded provider call. Full text is read
// and verified only after Enter.
pub(crate) fn sample(range: &IUIAutomationTextRange) -> Result<String> {
    unsafe { Ok(range.GetText(128)?.to_string()) }
}

fn preview(text: &str) -> String {
    let mut chars = text
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch });
    let mut head = chars.by_ref().take(52).collect::<String>();
    if chars.next().is_some() {
        head.push('…');
    }
    head
}

fn badges(
    blocks: &[Block],
    codes: &[String],
    prefix: &str,
    screen: Region,
    second: bool,
) -> Vec<Badge> {
    let mut out = vec![];
    for (b, code) in blocks.iter().zip(codes) {
        if let Some(suffix) = code.strip_prefix(prefix) {
            let x = (b.rect.left - screen.x - 15).clamp(16, screen.width - 16);
            let y = (b.rect.top - screen.y + 10).clamp(12, screen.height - 12);
            let (x, y) = [(0, 0), (32, 0), (0, 23), (0, -23), (-32, 0)]
                .into_iter()
                .map(|(dx, dy)| (x + dx, y + dy))
                .find(|&(a, b)| {
                    a >= 15
                        && a < screen.width - 15
                        && b >= 11
                        && b < screen.height - 11
                        && !out
                            .iter()
                            .any(|(u, v, _, _): &Badge| (u - a).abs() < 31 && (v - b).abs() < 22)
                })
                .unwrap_or((x, y));
            out.push((x, y, suffix.to_string(), BadgeKind::Click));
        }
    }
    out.push(banner(
        screen,
        if second {
            "Gõ nhãn cuối   ·   Backspace: quay lại   ·   Esc: hủy"
        } else {
            "Gõ nhãn để chọn chữ   ·   Esc: hủy"
        },
    ));
    out
}

fn session(
    window: usize,
    bounds: RECT,
    screen: Region,
    keys: Receiver<u16>,
    send: &impl Fn(Update) -> bool,
) -> Result<()> {
    let (blocks, docs) = blocks(window, screen)?;
    if blocks.is_empty() {
        send(Update::Error("Không tìm thấy chữ có thể chọn"));
        return Ok(());
    }
    let codes = labels(blocks.len());
    let mut prefix = String::new();
    let mut first: Option<usize> = None;
    let mut selected: Option<IUIAutomationTextRange> = None;
    let mut last = 0;
    let mut shown = String::new();
    let mut link: Option<String> = None;
    let mut use_url = false;
    if !send(Update::Draw(badges(
        &blocks, &codes, &prefix, screen, false,
    ))) {
        return Ok(());
    }
    // UIA references never leave this apartment. No text is requested until
    // the user chooses a label; no data is sent to the clipboard on Escape.
    unsafe {
        while let Ok(key) = keys.recv() {
            if GetForegroundWindow() as usize != window || scroll::bounds(window) != Some(bounds) {
                break;
            }
            if key == VK_BACK {
                if prefix.pop().is_none() {
                    selected = None;
                    first = None;
                    link = None;
                    use_url = false;
                }
                send(Update::Draw(badges(
                    &blocks,
                    &codes,
                    &prefix,
                    screen,
                    first.is_some(),
                )));
                continue;
            }
            if let Some(range) = &selected {
                if key == VK_RETURN {
                    if let Some(start) = first
                        && blocks[last].valid()
                        && blocks[start].valid()
                        && sample(range)? == shown
                    {
                        if use_url && let Some(url) = link {
                            let value = blocks[last]
                                .element
                                .GetCurrentPatternAs::<IUIAutomationValuePattern>(
                                    UIA_ValuePatternId,
                                )?;
                            if value.CurrentValue()? != url {
                                send(Update::Error("Liên kết đã thay đổi"));
                                return Ok(());
                            }
                            send(Update::Copy(url));
                        } else {
                            let text = range.GetText(COPY_LIMIT + 1)?;
                            if text.is_empty() || text.len() > COPY_LIMIT as usize {
                                send(Update::Error("Đoạn trống hoặc quá dài"));
                            } else if range.GetText(COPY_LIMIT + 1)? != text
                                || sample(range)? != shown
                                || !blocks[last].valid()
                                || !blocks[start].valid()
                            {
                                send(Update::Error("Văn bản đã đổi, hãy chọn lại"));
                            } else {
                                send(Update::Copy(text.to_string()));
                            }
                        }
                    } else {
                        send(Update::Error("Văn bản đã đổi, hãy chọn lại"));
                    }
                    return Ok(());
                }
                if key == VK_SPACE {
                    selected = None;
                    send(Update::Draw(badges(&blocks, &codes, "", screen, true)));
                    continue;
                }
                if key == VK_L && link.is_some() {
                    use_url = !use_url;
                } else {
                    use_url = false;
                    adjust(range, key)?;
                }
            } else {
                if (VK_A..=VK_Z).contains(&key) {
                    prefix.push(key as u8 as char)
                }
                let Some(i) = codes.iter().position(|c| *c == prefix) else {
                    if !codes.iter().any(|c| c.starts_with(&prefix)) {
                        prefix.clear()
                    }
                    send(Update::Draw(badges(
                        &blocks,
                        &codes,
                        &prefix,
                        screen,
                        first.is_some(),
                    )));
                    continue;
                };
                prefix.clear();
                let start = *first.get_or_insert(i);
                last = i;
                let Some(range) = blocks[start.min(i)].range(&docs) else {
                    send(Update::Error("Ứng dụng không hỗ trợ chọn đoạn này"));
                    return Ok(());
                };
                link = None;
                use_url = false;
                if start != i {
                    let Some(end) = blocks[start.max(i)].range(&docs) else {
                        send(Update::Error("Không thể nối hai đoạn này"));
                        return Ok(());
                    };
                    range.MoveEndpointByRange(
                        TextPatternRangeEndpoint_End,
                        &end,
                        TextPatternRangeEndpoint_End,
                    )?;
                } else if blocks[i].kind == UIA_HyperlinkControlTypeId
                    && let Ok(value) = blocks[i]
                        .element
                        .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    && let Ok(url) = value.CurrentValue()
                {
                    let url = url.to_string();
                    if url.starts_with("https://") || url.starts_with("http://") {
                        link = Some(url)
                    }
                }
                selected = Some(range);
            }
            let Some(r) = &selected else { continue };
            if !blocks[last].valid() || GetForegroundWindow() as usize != window {
                break;
            }
            shown = sample(r)?;
            if shown.is_empty() {
                send(Update::Error("Đoạn trống hoặc quá dài"));
                return Ok(());
            }
            let _ = r.Select();
            let mut note = banner(
                screen,
                &preview(if use_url {
                    link.as_deref().unwrap_or(&shown)
                } else {
                    &shown
                }),
            );
            note.1 -= 26;
            let help = if link.is_some() {
                "L: đổi chữ / URL   ·   Enter: sao chép   ·   Esc: hủy"
            } else {
                "W/S: đầu   A/D: cuối   Space: nối   Enter: copy   Esc: hủy"
            };
            if !send(Update::Draw(vec![note, banner(screen, help)])) {
                break;
            }
        }
    }
    Ok(())
}
