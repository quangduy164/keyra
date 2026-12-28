use super::*;

impl Launcher {
    pub fn process(&mut self, msg: &MSG) -> bool {
        if msg.hwnd == self.hwnd {
            match msg.message {
                ACTION => self.action(msg.wParam),
                WM_LBUTTONUP => {
                    let mut r = RECT::default();
                    unsafe {
                        GetClientRect(self.hwnd, &mut r);
                    }
                    let y = (msg.lParam >> 16) as i32 * WIDTH / r.right.max(1);
                    if (LIST_Y..LIST_Y + ROW_H * ROWS as i32).contains(&y) {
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
                        while let Ok(update) = self.search.results.try_recv() {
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
            }
            return true;
        }
        if msg.message == WM_KEYDOWN && msg.wParam as u16 == VK_RETURN {
            if msg.lParam & (1 << 30) == 0 {
                let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
                if msg.hwnd == self.edit {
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
                VK_UP | VK_DOWN => {
                    self.sync_edit();
                    MODEL.with_borrow_mut(|m| m.step(vk == VK_DOWN));
                    self.redraw();
                }
                _ => return false,
            }
            return true;
        }
        false
    }
}
