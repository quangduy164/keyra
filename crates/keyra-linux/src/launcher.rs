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
        let toggle = gtk::Button::with_label("Quản lý tệp");
        let add = gtk::Button::with_label("+ Thêm tệp");
        add.set_visible(false);
        bar.append(&logo);
        bar.append(&entry);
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
            catalog: RefCell::new(catalog),
            rendered: Cell::new(0),
            lookup: RefCell::default(),
            rows: RefCell::default(),
        });
        ui.entry.connect_changed(glib::clone!(
            #[weak]
            ui,
            move |_| {
                if let Some(proc) = ui.lookup.take() {
                    proc.force_exit()
                }
                if ui.window.is_visible() {
                    ui.refresh(false)
                }
            }
        ));
        ui.toggle.connect_clicked(glib::clone!(
            #[weak]
            ui,
            move |_| ui.switch()
        ));
        ui.add.connect_clicked(glib::clone!(
            #[weak]
            ui,
            move |_| ui.choose()
        ));
        ui.list.connect_row_activated(glib::clone!(
            #[weak]
            ui,
            move |_, row| ui.open(row.index(), false)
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
        let rows = self
            .catalog
            .borrow()
            .search(&self.entry.text(), self.manage.get());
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
#[cfg(test)]
mod tests;
pub fn run(shell: bool) -> Result {
    gtk::init()?;
    let ui = Ui::new(Catalog::load(glib::user_config_dir().join("keyra"))?);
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
                if ui.manage.get() {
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
                let Ok((show, windows)) = serde_json::from_slice::<(bool, Vec<Window>)>(&line)
                else {
                    break;
                };
                if show {
                    owner.catalog.borrow_mut().windows = windows;
                    owner.refresh(false);
                    owner.window.present();
                    owner.entry.grab_focus();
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
