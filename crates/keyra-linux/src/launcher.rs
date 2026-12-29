use crate::{
    Result,
    catalog::{Catalog, Window},
};
use gtk::{
    gdk::{Key, ModifierType},
    gio, glib,
    prelude::*,
};
use keyra_core::search::Item;
use std::{
    cell::{Cell, RefCell},
    os::fd::AsFd,
    path::Path,
    rc::Rc,
};

struct Ui {
    window: gtk::Window,
    entry: gtk::Entry,
    list: gtk::ListBox,
    scroll: gtk::ScrolledWindow,
    toggle: gtk::Button,
    add: gtk::Button,
    status: gtk::Label,
    manage: Cell<bool>,
    title: gtk::Label,
    keys_button: gtk::Button,
    keys: Cell<bool>,
    key_row: Cell<usize>,
    recording: Cell<bool>,
    bindings: RefCell<keyra_core::keys::Bindings>,
    store: RefCell<Option<crate::settings::Config>>,
    // Text being composed by an input method is not in the entry yet.
    preedit: RefCell<String>,
    query: RefCell<String>,
    catalog: RefCell<Catalog>,
    rendered: Cell<usize>,
    lookup: RefCell<Option<gio::Subprocess>>,
    rows: RefCell<Vec<Item>>,
}

impl Ui {
    fn new(catalog: Catalog) -> Rc<Self> {
        let window = gtk::Window::builder()
            .title("Keyra")
            .decorated(false)
            .default_width(620)
            .default_height(452)
            .build();
        window.set_widget_name("keyra");
        let css = gtk::CssProvider::new();
        css.load_from_data(include_str!("launcher.css"));
        gtk::style_context_add_provider_for_display(
            &WidgetExt::display(&window),
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let logo = gtk::Label::new(Some("K"));
        logo.set_widget_name("logo");
        let entry = gtk::Entry::builder()
            .placeholder_text("Tìm ứng dụng và tệp…")
            .hexpand(true)
            .build();
        let title = gtk::Label::builder()
            .label("Phím tắt")
            .xalign(0.)
            .hexpand(true)
            .visible(false)
            .build();
        title.set_widget_name("title");
        let keys_button = gtk::Button::with_label("Phím tắt");
        let toggle = gtk::Button::with_label("Quản lý tệp");
        let add = gtk::Button::with_label("+ Thêm tệp");
        add.set_visible(false);
        bar.append(&logo);
        bar.append(&entry);
        bar.append(&title);
        bar.append(&keys_button);
        bar.append(&toggle);
        bar.append(&add);
        let list = gtk::ListBox::new();
        list.set_activate_on_single_click(true);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&list)
            .build();
        let status = gtk::Label::new(None);
        status.set_xalign(0.);
        status.set_widget_name("status");
        body.append(&bar);
        body.append(&scroll);
        body.append(&status);
        window.set_child(Some(&body));
        let ui = Rc::new(Self {
            window,
            entry,
            list,
            scroll,
            toggle,
            add,
            status,
            manage: Cell::new(false),
            title,
            keys_button,
            keys: Cell::new(false),
            key_row: Cell::new(0),
            recording: Cell::new(false),
            bindings: RefCell::default(),
            store: RefCell::default(),
            preedit: RefCell::default(),
            query: RefCell::default(),
            catalog: RefCell::new(catalog),
            rendered: Cell::new(0),
            lookup: RefCell::default(),
            rows: RefCell::default(),
        });
        ui.entry.connect_changed(glib::clone!(
            #[weak]
            ui,
            move |_| ui.typed()
        ));
        // ibus engines such as Unikey keep the current word as preedit until
        // it is committed. Search it as it is typed.
        if let Some(text) = ui.entry.delegate().and_downcast::<gtk::Text>() {
            text.connect_preedit_changed(glib::clone!(
                #[weak]
                ui,
                move |_, preedit| {
                    ui.preedit.replace(preedit.into());
                    ui.typed();
                }
            ));
        }
        ui.keys_button.connect_clicked(glib::clone!(
            #[weak]
            ui,
            move |_| ui.show_keys(true)
        ));
        ui.toggle.connect_clicked(glib::clone!(
            #[weak]
            ui,
            move |_| {
                if ui.keys.get() {
                    ui.show_keys(false)
                } else {
                    ui.switch()
                }
            }
        ));
        ui.add.connect_clicked(glib::clone!(
            #[weak]
            ui,
            move |_| {
                if ui.keys.get() {
                    ui.reset_keys(true)
                } else {
                    ui.choose()
                }
            }
        ));
        ui.list.connect_row_activated(glib::clone!(
            #[weak]
            ui,
            move |_, row| {
                if ui.keys.get() {
                    ui.record(Some(row.index() as usize))
                } else {
                    ui.open(row.index(), false)
                }
            }
        ));
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(glib::clone!(
            #[weak]
            ui,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, mods| ui.key(key, mods).into()
        ));
        ui.window.add_controller(keys);
        ui.scroll.vadjustment().connect_value_changed(glib::clone!(
            #[weak]
            ui,
            move |adj| {
                if adj.value() > 0. && adj.value() + adj.page_size() + 80. >= adj.upper() {
                    ui.more(ui.rendered.get() + 40);
                }
            }
        ));
        ui
    }

    fn typed(self: &Rc<Self>) {
        let query = format!("{}{}", self.entry.text(), self.preedit.borrow());
        // Committing a preedit changes the entry but not what was searched.
        if *self.query.borrow() == query {
            return;
        }
        if let Some(proc) = self.lookup.take() {
            proc.force_exit()
        }
        self.query.replace(query);
        if self.window.is_visible() {
            self.refresh(false)
        }
    }

    fn selected(&self) -> usize {
        self.list.selected_row().map_or(0, |r| r.index() as usize)
    }
    fn refresh(self: &Rc<Self>, keep: bool) {
        let old = self
            .rows
            .borrow()
            .get(self.selected())
            .cloned()
            .filter(|_| keep);
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child)
        }
        if self.keys.get() {
            self.rows.borrow_mut().clear();
            self.rendered.set(0);
            self.draw_keys();
            return;
        }
        let rows = self
            .catalog
            .borrow()
            .search(&self.query.borrow(), self.manage.get());
        let selected = old
            .and_then(|o| rows.iter().position(|i| i.target == o.target))
            .unwrap_or(0);
        self.status.set_text(if rows.is_empty() {
            "Không có mục phù hợp"
        } else {
            "↑ ↓  Chọn     Enter  Mở     Ctrl + Enter  Mở mới     Esc  Đóng"
        });
        self.rows.replace(rows);
        self.rendered.set(0);
        self.more(40.max(selected + 1));
        self.list
            .select_row(self.list.row_at_index(selected as i32).as_ref());
        if !keep {
            self.scroll.vadjustment().set_value(0.)
        }
    }
    fn more(self: &Rc<Self>, limit: usize) {
        let rows = self.rows.borrow();
        let catalog = self.catalog.borrow();
        let manage = self.manage.get();
        let start = self.rendered.get();
        let end = limit.min(rows.len());
        if start >= end {
            return;
        }
        self.rendered.set(end);
        for item in &rows[start..end] {
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            let key = &item.target;
            let icon = if let Some(app) = catalog.apps.get(key) {
                app.icon()
            } else {
                Some(gio::content_type_get_icon(
                    &gio::content_type_guess(Some(Path::new(key)), None).0,
                ))
            };
            if let Some(icon) = icon {
                let image = gtk::Image::from_gicon(&icon);
                image.set_pixel_size(24);
                line.append(&image);
            }
            let label = gtk::Label::builder()
                .label(if manage { key } else { &item.name })
                .xalign(0.)
                .hexpand(true)
                .ellipsize(gtk::pango::EllipsizeMode::Middle)
                .tooltip_text(key)
                .build();
            line.append(&label);
            if !item.app && !Path::new(key).is_file() {
                line.append(&gtk::Label::new(Some("Mất đường dẫn")))
            } else if catalog.running(item).is_some() {
                line.append(&gtk::Label::new(Some("Đang mở")))
            }
            if manage {
                let remove = gtk::Button::with_label("Gỡ");
                let key = key.clone();
                let weak = Rc::downgrade(self);
                remove.connect_clicked(move |_| {
                    if let Some(ui) = weak.upgrade() {
                        let result = ui.catalog.borrow_mut().remove(&key);
                        ui.refresh(false);
                        ui.report(result);
                    }
                });
                line.append(&remove);
            }
            self.list.append(&line);
        }
    }
}
mod actions;
mod keys;
#[cfg(test)]
mod tests;
pub fn run(shell: bool) -> Result {
    gtk::init()?;
    let ui = Ui::new(Catalog::load(glib::user_config_dir().join("keyra"))?);
    match crate::settings::open() {
        Ok(store) => {
            ui.bindings.replace(store.keys());
            ui.store.replace(Some(store));
        }
        Err(e) => eprintln!("Keyra: {e}"),
    }
    let event_loop = glib::MainLoop::new(None, false);
    ui.window.connect_close_request(glib::clone!(
        #[strong]
        event_loop,
        #[weak]
        ui,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |window| {
            if let Some(proc) = ui.lookup.take() {
                proc.force_exit();
            }
            if shell {
                window.set_visible(false);
                ui.catalog.borrow_mut().windows.clear();
                if ui.keys.get() {
                    ui.show_keys(false)
                } else if ui.manage.get() {
                    ui.switch()
                } else {
                    ui.entry.set_text("")
                }
                println!("{}", serde_json::json!({"hidden":true}));
                return glib::Propagation::Stop;
            }
            event_loop.quit();
            glib::Propagation::Proceed
        }
    ));
    if shell {
        let stream = gio::UnixInputStream::take_fd(std::io::stdin().as_fd().try_clone_to_owned()?);
        let input = gio::DataInputStream::new(&stream);
        let owner = ui.clone();
        let exit = event_loop.clone();
        glib::spawn_future_local(async move {
            while let Ok(Some(line)) = input.read_line_future(glib::Priority::DEFAULT).await {
                // 0 updates windows, 1 shows the search, 2 shows the shortcuts.
                let Ok((show, windows)) = serde_json::from_slice::<(u8, Vec<Window>)>(&line) else {
                    break;
                };
                if show != 0 {
                    owner.catalog.borrow_mut().windows = windows;
                    owner.refresh(false);
                    owner.window.present();
                    if owner.keys.get() != (show == 2) {
                        owner.show_keys(show == 2);
                    } else if show == 1 {
                        owner.entry.grab_focus();
                    }
                } else if owner.window.is_visible() && owner.catalog.borrow().windows != windows {
                    owner.catalog.borrow_mut().windows = windows;
                    owner.refresh(true);
                }
            }
            exit.quit();
        });
    } else {
        ui.refresh(false);
        ui.window.present();
        ui.entry.grab_focus();
    }
    event_loop.run();
    Ok(())
}
