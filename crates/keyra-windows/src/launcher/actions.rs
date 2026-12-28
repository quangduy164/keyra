use super::*;

impl Launcher {
    pub(super) fn action(&self, id: usize) {
        self.sync_edit();
        unsafe {
            SetFocus(self.edit);
        }
        let settings = MODEL.with_borrow(|m| m.settings);
        match id {
            FILES if settings => self.settings(false),
            ADD if settings => self.reset_keys(true),
            FILES => {
                MODEL.with_borrow_mut(|m| m.files_only = !m.files_only);
                unsafe {
                    SetWindowTextW(self.edit, w!(""));
                }
                self.query(String::new());
            }
            ADD if MODEL.with_borrow(|m| m.files_only) => self.manage(true),
            id if (REMOVE..REMOVE + ROWS).contains(&id) => {
                let file = MODEL.with_borrow_mut(|m| {
                    let i = m.top + (id - REMOVE);
                    if m.files_only && m.rows.get(i).is_some_and(|item| !item.app) {
                        m.selected = i;
                        true
                    } else {
                        false
                    }
                });
                if file {
                    self.manage(false)
                }
            }
            _ => {}
        }
    }
    pub(super) fn query(&self, q: String) {
        MODEL.with_borrow_mut(|m| {
            m.hover = None;
            m.hot = 0;
            m.query = q;
            m.filter(true);
        });
        self.redraw();
    }
    pub(super) fn sync_edit(&self) {
        let mut buf = [0u16; 161];
        let n = unsafe { GetWindowTextW(self.edit, buf.as_mut_ptr(), buf.len() as i32) };
        let q = String::from_utf16_lossy(&buf[..n as usize])
            .trim()
            .to_string();
        if MODEL.with_borrow(|m| m.query != q) {
            self.query(q)
        }
    }
    pub(super) fn manage(&self, add: bool) {
        let mut files = match search::load() {
            Ok(files) => files,
            Err(_) => {
                crate::report_error("Không đọc được danh sách tệp Keyra.");
                return;
            }
        };
        let chosen = if add {
            let picked = pick(self.hwnd);
            unsafe {
                SetFocus(self.edit);
                // Native child controls can repaint on enable. Restore the
                // placeholder even when cancelling leaves the model unchanged.
                InvalidateRect(self.edit, null(), 1);
            }
            let Some(first) = picked.first().cloned() else {
                return;
            };
            for item in picked {
                if !files
                    .iter()
                    .any(|f| f.target.to_lowercase() == item.target.to_lowercase())
                {
                    files.push(item)
                }
            }
            Some(first)
        } else {
            let Some(item) =
                MODEL.with_borrow(|m| m.rows.get(m.selected).filter(|i| !i.app).cloned())
            else {
                return;
            };
            files.retain(|f| f.target != item.target);
            None
        };
        if search::save(&files).is_err() {
            crate::report_error("Không lưu được danh sách tệp Keyra.");
            return;
        }
        MODEL.with_borrow_mut(|m| {
            if chosen.is_none()
                && let Some(old) = m.rows.get(m.selected)
            {
                m.usage.remove(&old.target);
                self.history.save(&m.usage);
            }
            m.files = files;
            m.inspecting.clear();
            if chosen.is_some() {
                m.files_only = true;
                m.query.clear();
            }
            m.filter(true);
            if let Some(item) = chosen {
                m.selected = m
                    .rows
                    .iter()
                    .position(|i| i.target.eq_ignore_ascii_case(&item.target))
                    .unwrap_or(0);
                m.scroll();
            }
        });
        unsafe {
            if add {
                SetWindowTextW(self.edit, w!(""));
            }
        }
        self.redraw();
    }
    pub(super) fn open(&mut self, new_window: bool) {
        self.sync_edit();
        let Some((item, query)) =
            MODEL.with_borrow(|m| m.rows.get(m.selected).map(|i| (i.clone(), m.query.clone())))
        else {
            return;
        };
        if item.target == settings::KEYS_TARGET {
            self.settings(true);
            return;
        }
        if new_window {
            self.cancel_lookup();
            self.launch_item(item, &query, true);
            return;
        }
        if self.pending.borrow().is_some() {
            return;
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        let app = item.app;
        let request = search::OpenRequest {
            item,
            query,
            cancelled: cancelled.clone(),
        };
        if unsafe { SetTimer(self.hwnd, LOOKUP_TIMER, 2500, None) } == 0 {
            self.error("Không thể tìm cửa sổ. Nhấn Enter để thử lại.");
            return;
        }
        if !self.search.resolve(request) {
            unsafe {
                KillTimer(self.hwnd, LOOKUP_TIMER);
            }
            self.error("Không thể tìm cửa sổ. Dùng Ctrl + Enter để mở mới.");
            return;
        }
        self.pending.replace(Some(cancelled));
        if !app {
            self.error("Đang tìm cửa sổ tài liệu…   Esc: hủy");
        }
    }
    pub(super) fn finish_open(&mut self, item: Item, found: Option<HWND>, query: &str) {
        #[cfg(test)]
        if BENCH_LOOKUP.get() {
            assert!(found.is_none());
            return;
        }
        if let Some(hwnd) = found {
            if crate::app_window::activate(hwnd) {
                self.opened(&item, query);
            } else {
                self.error("Không chuyển được cửa sổ. Nhấn Enter để thử lại.");
            }
            return;
        }
        self.launch_item(item, query, false);
    }
    fn launch_item(&mut self, item: Item, query: &str, new_window: bool) {
        if new_window && window_command(&item).is_some_and(|mut cmd| cmd.spawn().is_ok()) {
            self.opened(&item, query);
            return;
        }
        // Open only an enumerated Shell target or user-selected absolute path.
        // No shell command, argument parsing or query execution.
        let target = wide(&item.target);
        let result = unsafe {
            ShellExecuteW(
                null_mut(),
                w!("open"),
                target.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        };
        if result as isize <= 32 {
            self.error(if matches!(result as isize, 2 | 3) {
                "Không tìm thấy tệp. Kiểm tra đường dẫn hoặc thêm lại."
            } else {
                "Không mở được mục này. Kiểm tra ứng dụng mặc định."
            });
        } else {
            self.opened(&item, query);
        }
    }
    fn opened(&mut self, item: &Item, query: &str) {
        self.previous = null_mut();
        self.hide();
        MODEL.with_borrow_mut(|m| {
            m.usage.record(item, query);
            self.history.save(&m.usage);
        });
    }
    pub(super) fn error(&self, message: &'static str) {
        MODEL.with_borrow_mut(|m| m.error = Some(message));
        unsafe {
            InvalidateRect(self.hwnd, null(), 0);
        }
    }
}
fn file_handler(file: &Path) -> Option<PathBuf> {
    let ext = wide(&format!(".{}", file.extension()?.to_str()?));
    let mut buf = vec![0u16; 32768];
    let mut len = buf.len() as u32;
    let hr = unsafe {
        AssocQueryStringW(
            ASSOCF_NOTRUNCATE,
            ASSOCSTR_EXECUTABLE,
            ext.as_ptr(),
            w!("open"),
            buf.as_mut_ptr(),
            &mut len,
        )
    };
    if hr != 0 || len < 2 {
        return None;
    }
    Some(String::from_utf16(&buf[..len as usize - 1]).ok()?.into())
}

pub(super) fn window_command(item: &Item) -> Option<Command> {
    if item.app {
        let id = item.target.strip_prefix("shell:AppsFolder\\")?;
        window_args(Path::new(item.executable.as_ref()?), Some(id), None)
    } else {
        let file = Path::new(&item.target);
        let cmd = window_args(&file_handler(file)?, None, Some(file))?;
        // Editors may silently create a new document for a missing path.
        file.is_file().then_some(cmd)
    }
}

pub(super) fn window_args(
    exe: &Path,
    app_id: Option<&str>,
    file: Option<&Path>,
) -> Option<Command> {
    if !exe.is_absolute() {
        return None;
    }
    let mut cmd = Command::new(exe);
    // Preserve Shell arguments for private browsing, profiles and web apps.
    match (
        exe.file_name()?.to_str()?.to_ascii_lowercase().as_str(),
        app_id,
    ) {
        ("chrome.exe", None | Some("Chrome"))
        | ("msedge.exe", None | Some("MSEdge"))
        | ("brave.exe", None | Some("Brave"))
        | ("code.exe" | "code - insiders.exe" | "cursor.exe" | "windsurf.exe", _) => {
            cmd.arg("--new-window");
        }
        ("firefox.exe", None | Some("308046B0AF4A39CB")) => {
            cmd.arg("-new-window");
            if file.is_none() {
                cmd.arg("about:blank");
            }
        }
        ("notepad++.exe", _) => {
            cmd.arg("-multiInst");
        }
        _ => return None,
    }
    cmd.args(file);
    Some(cmd)
}
