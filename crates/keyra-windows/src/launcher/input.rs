use super::*;

impl Launcher {
    fn pointer(&self, msg: &MSG) {
        use windows_sys::Win32::Foundation::POINT;
        if self.layout_width == 0 || (msg.hwnd != self.hwnd && !self.buttons.contains(&msg.hwnd)) {
            return;
        }
        // Parent and child windows alternate as the pointer crosses a button.
        // Hit-test in parent coordinates so the row doesn't disappear on entry.
        unsafe {
            if msg.message == WM_MOUSEMOVE {
                TrackMouseEvent(&mut TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: msg.hwnd,
                    dwHoverTime: 0,
                });
            }
            let mut pos = POINT::default();
            if GetCursorPos(&mut pos) == 0 {
                return;
            }
            let hit = WindowFromPoint(pos);
            let hot = if self.buttons.contains(&hit) {
                GetDlgCtrlID(hit) as usize
            } else {
                0
            };
            ScreenToClient(self.hwnd, &mut pos);
            let y = pos.y * WIDTH / self.layout_width - LIST_Y;
            let rows = if MODEL.with_borrow(|m| m.settings) {
                settings::KEY_ROWS
            } else {
                ROWS
            };
            let hover = (y >= 0 && y < ROW_H * rows as i32 && (hit == self.hwnd || hot >= REMOVE))
                .then_some((y / ROW_H) as usize);
            let changed = MODEL.with_borrow_mut(|m| {
                if (m.hover, m.hot) == (hover, hot) {
                    return false;
                }
                m.hover = hover;
                m.hot = hot;
                true
            });
            if changed {
                self.sync_buttons();
                InvalidateRect(self.hwnd, null(), 0);
                for &b in &self.buttons[..2] {
                    InvalidateRect(b, null(), 0);
                }
            }
        }
    }

    pub fn process(&mut self, msg: &MSG) -> bool {
        if matches!(
            msg.message,
            WM_MOUSEMOVE | windows_sys::Win32::UI::Controls::WM_MOUSELEAVE
        ) {
            self.pointer(msg);
            return false;
        }
        if msg.hwnd == self.hwnd {
            match msg.message {
                ACTION => self.action(msg.wParam),
                WM_LBUTTONUP => {
                    let mut r = RECT::default();
                    unsafe {
                        GetClientRect(self.hwnd, &mut r);
                    }
                    let y = (msg.lParam >> 16) as i32 * WIDTH / r.right.max(1);
                    if MODEL.with_borrow(|m| m.settings) {
                        let row = (y - LIST_Y).div_euclid(ROW_H);
                        if (0..settings::KEY_ROWS as i32).contains(&row) {
                            unsafe {
                                SetFocus(self.edit);
                            }
                            self.record(Some(row as usize));
                        }
                    } else if (LIST_Y..LIST_Y + ROW_H * ROWS as i32).contains(&y) {
                        MODEL.with_borrow_mut(|m| {
                            let index = m.top + ((y - LIST_Y) / ROW_H) as usize;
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
                WM_TIMER if msg.wParam == IDLE_TIMER => {
                    unsafe {
                        KillTimer(self.hwnd, IDLE_TIMER);
                    }
                    if !self.visible() {
                        self.search.idle();
                        canvas::release();
                        MODEL.with_borrow_mut(|m| {
                            m.rows = Vec::new();
                            m.inspecting.clear();
                            m.states.clear();
                            if m.icons.len() > 32 {
                                m.icons.clear();
                            }
                        });
                    }
                }
                WM_TIMER if msg.wParam == LOOKUP_TIMER => {
                    if self.pending.borrow().is_some() {
                        tracing::warn!("window lookup timed out");
                        self.cancel_lookup();
                        self.error("Tìm cửa sổ quá lâu. Nhấn Enter để thử lại.");
                    }
                }
                RESOLVED => {
                    while let Ok((request, found)) = self.search.resolved.try_recv() {
                        if request.cancelled.load(Ordering::Acquire) {
                            continue;
                        }
                        self.cancel_lookup();
                        if self.visible() && unsafe { GetForegroundWindow() } == self.hwnd {
                            let Ok(found) = found else {
                                self.error(
                                    "Không thể kiểm tra cửa sổ. Dùng Ctrl + Enter để mở mới.",
                                );
                                continue;
                            };
                            let dest = found.map(|h| h as HWND);
                            self.finish_open(request.item, dest, &request.query);
                        }
                    }
                }
                ICONS => {
                    MODEL.with_borrow_mut(|m| {
                        for icons in self.search.icons.try_iter() {
                            if m.icons.len() + icons.len() > 128 {
                                m.icons.retain(|k, _| {
                                    m.inspecting
                                        .iter()
                                        .any(|i| Icon::key(i, icon_side(self.layout_width)) == *k)
                                });
                            }
                            m.icons.extend(icons);
                        }
                    });
                    if self.visible() {
                        unsafe {
                            InvalidateRect(self.hwnd, null(), 0);
                        }
                    }
                }
                STATUS => {
                    MODEL.with_borrow_mut(|m| {
                        for states in self.search.states.try_iter() {
                            if m.inspecting
                                .iter()
                                .map(|i| &i.target)
                                .eq(states.iter().map(|(path, _)| path))
                            {
                                m.states.extend(states);
                            }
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
                        while let Ok(mut update) = self.search.results.try_recv() {
                            // An empty update reports a failed refresh.
                            if !update.is_empty() {
                                update.push(settings::entry());
                            }
                            m.catalog(update, visible);
                        }
                    });
                    if visible {
                        // Catalog refreshes aren't user input. Keep the chosen
                        // document and its lookup deadline until it resolves.
                        self.refresh_rows();
                    }
                }
                CHANGED => {
                    if self.visible() {
                        self.sync_edit();
                    }
                }
                CLOSE => self.hide(),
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
        let settings = MODEL.with_borrow(|m| m.settings);
        // The hidden field keeps focus on the shortcut screen; never type in it.
        if settings && msg.hwnd == self.edit && msg.message == WM_CHAR {
            return true;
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
                self.sync_buttons();
            }
            return true;
        }
        if msg.message == WM_KEYDOWN && msg.wParam as u16 == VK_RETURN {
            if msg.lParam & (1 << 30) == 0 {
                let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
                if msg.hwnd == self.edit && settings {
                    self.record(None);
                } else if msg.hwnd == self.edit {
                    self.open(ctrl);
                } else if !ctrl {
                    self.action(unsafe { GetDlgCtrlID(msg.hwnd) } as usize);
                }
            }
            return true;
        }
        if msg.hwnd != self.edit {
            if msg.message == WM_KEYDOWN && msg.wParam as u16 == VK_ESCAPE {
                self.hide();
                return true;
            }
            return false;
        }
        if msg.message == WM_KEYDOWN {
            let vk = msg.wParam as u16;
            match vk {
                VK_ESCAPE => self.hide(),
                VK_UP | VK_DOWN if settings => self.settings_step(vk == VK_DOWN),
                VK_BACK if settings => self.reset_keys(false),
                VK_UP | VK_DOWN => {
                    self.sync_edit();
                    MODEL.with_borrow_mut(|m| {
                        m.hover = None;
                        m.hot = 0;
                        m.step(vk == VK_DOWN)
                    });
                    self.redraw();
                }
                _ => return settings,
            }
            return true;
        }
        false
    }
}
