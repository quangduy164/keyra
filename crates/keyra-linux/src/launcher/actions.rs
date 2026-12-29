use super::*;

impl Ui {
    pub(super) fn switch(self: &Rc<Self>) {
        let manage = !self.manage.get();
        self.manage.set(manage);
        self.toggle.set_label(if manage {
            "← Quay lại"
        } else {
            "Quản lý tệp"
        });
        self.add.set_visible(manage);
        self.entry.set_text("");
        self.refresh(false);
        self.entry.grab_focus();
    }

    pub(super) fn choose(self: &Rc<Self>) {
        let dialog = gtk::FileChooserNative::new(
            Some("Thêm tệp"),
            Some(&self.window),
            gtk::FileChooserAction::Open,
            Some("Thêm"),
            Some("Hủy"),
        );
        dialog.set_select_multiple(true);
        let ui = self.clone();
        glib::spawn_future_local(async move {
            if dialog.run_future().await == gtk::ResponseType::Accept {
                let mut catalog = ui.catalog.borrow_mut();
                for file in dialog.files().iter::<gio::File>().flatten() {
                    if let Some(path) = file.path()
                        && let Some(key) = path.to_str()
                    {
                        catalog.add(key)
                    }
                }
                let result = catalog.save_files();
                drop(catalog);
                ui.refresh(false);
                ui.report(result);
            }
        });
    }
    pub(super) fn report(&self, result: Result) {
        if let Err(e) = result {
            self.status.set_text(&e.to_string())
        }
    }
    pub(super) fn key(self: &Rc<Self>, key: Key, mods: ModifierType) -> bool {
        if self.keys.get() {
            return self.keys_key(key, mods);
        }
        if key == Key::Escape {
            if self.manage.get() {
                self.switch()
            } else {
                self.window.close()
            }
            return true;
        }
        let n = self.rows.borrow().len();
        if n == 0
            || !GtkWindowExt::focus(&self.window)
                .is_some_and(|w| w == self.entry || w.is_ancestor(&self.entry))
        {
            return false;
        }
        let current = self.selected();
        match key {
            Key::Up | Key::Down => {
                let i = (current + if key == Key::Down { 1 } else { n - 1 }) % n;
                self.more(i + 1);
                if let Some(row) = self.list.row_at_index(i as i32) {
                    self.list.select_row(Some(&row));
                    let r = row.allocation();
                    self.scroll
                        .vadjustment()
                        .clamp_page(r.y() as f64, (r.y() + r.height()) as f64);
                }
            }
            Key::Return | Key::KP_Enter => {
                self.open(current as i32, mods.contains(ModifierType::CONTROL_MASK))
            }
            _ => return false,
        }
        true
    }
    pub(super) fn open(self: &Rc<Self>, index: i32, fresh: bool) {
        let Some(item) = self.rows.borrow().get(index as usize).cloned() else {
            return;
        };
        if self.lookup.borrow().is_some() {
            return;
        }
        if !fresh
            && !item.app
            && self.catalog.borrow().running(&item).is_none()
            && !self.catalog.borrow().windows.is_empty()
            && let Ok(proc) = gio::Subprocess::newv(
                &[
                    std::env::current_exe().unwrap_or_default().as_os_str(),
                    "--scan".as_ref(),
                ],
                gio::SubprocessFlags::STDIN_PIPE | gio::SubprocessFlags::STDOUT_PIPE,
            )
        {
            let data =
                serde_json::json!({"tab":item.target,"windows":self.catalog.borrow().windows})
                    .to_string();
            self.lookup.replace(Some(proc.clone()));
            let ui = self.clone();
            let worker = proc.clone();
            let timeout = glib::timeout_future(std::time::Duration::from_millis(450));
            glib::spawn_future_local(async move {
                timeout.await;
                if ui.lookup.borrow().as_ref() == Some(&worker) {
                    worker.force_exit()
                }
            });
            let ui = self.clone();
            glib::spawn_future_local(async move {
                let reply = proc.communicate_utf8_future(Some(data)).await;
                if ui.lookup.borrow().as_ref() != Some(&proc) {
                    return;
                }
                ui.lookup.take();
                let id = reply
                    .ok()
                    .and_then(|r| r.0)
                    .and_then(|s| serde_json::from_str::<u64>(&s).ok());
                ui.complete(&item, false, id);
            });
            return;
        }
        self.complete(&item, fresh, None)
    }
    fn complete(&self, item: &Item, fresh: bool, tab: Option<u64>) {
        match self.launch(item, fresh, tab) {
            Ok(()) => self.window.close(),
            Err(e) => self.status.set_text(&e.to_string()),
        }
    }
    fn launch(&self, item: &Item, fresh: bool, tab: Option<u64>) -> Result {
        let mut catalog = self.catalog.borrow_mut();
        let focus = tab.or_else(|| catalog.running(item)).filter(|_| !fresh);
        if focus.is_none() {
            if let Some(app) = catalog.apps.get(&item.target) {
                if fresh
                    && let Some(desktop) = app.downcast_ref::<gio::DesktopAppInfo>()
                    && desktop.list_actions().iter().any(|a| a == "new-window")
                {
                    desktop.launch_action("new-window", gio::AppLaunchContext::NONE);
                } else {
                    app.launch(&[], gio::AppLaunchContext::NONE)?
                }
            } else {
                if !Path::new(&item.target).is_file() {
                    return Err("Mất đường dẫn".into());
                }
                if !fresh || !new_file_window(&item.target) {
                    gio::AppInfo::launch_default_for_uri(
                        &gio::File::for_path(&item.target).uri(),
                        gio::AppLaunchContext::NONE,
                    )?;
                }
            }
        }
        if let Err(e) = catalog.record(item, &self.query.borrow()) {
            eprintln!("Keyra: {e}")
        }
        if let Some(id) = focus {
            println!("{}", serde_json::json!({"focus":id}))
        }
        Ok(())
    }
}

fn new_file_window(path: &str) -> bool {
    let (mime, _) = gio::content_type_guess(Some(Path::new(path)), None);
    let Some(app) = gio::AppInfo::default_for_type(&mime, false) else {
        return false;
    };
    let flag = match app.id().as_deref() {
        Some(
            "code.desktop"
            | "code-insiders.desktop"
            | "codium.desktop"
            | "google-chrome.desktop"
            | "chromium.desktop"
            | "org.gnome.TextEditor.desktop"
            | "org.gnome.gedit.desktop",
        ) => "--new-window",
        Some("firefox.desktop") => "-new-window",
        _ => return false,
    };
    if !Path::new(path).is_absolute() {
        return false;
    }
    let Ok(mut child) = std::process::Command::new(app.executable())
        .args([flag, path])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    else {
        return false;
    };
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    true
}
