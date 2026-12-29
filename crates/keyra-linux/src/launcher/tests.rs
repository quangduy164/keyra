use super::*;

#[test]
#[ignore = "requires GTK display"]
fn launcher_files_and_focus() {
    gtk::init().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("Đề án.txt");
    let key = target.to_str().unwrap();
    std::fs::write(&target, "original").unwrap();
    std::fs::write(tmp.path().join("files.txt"), key).unwrap();
    let ui = Ui::new(Catalog::load(tmp.path().into()).unwrap());
    ui.window.present();
    ui.switch();
    ui.entry.set_text("de an");
    assert_eq!(ui.rows.borrow().len(), 1);
    let item = ui.rows.borrow()[0].clone();
    assert_eq!(item.target, key);
    assert!(ui.key(Key::Down, ModifierType::empty()));
    {
        let mut c = ui.catalog.borrow_mut();
        c.record(&item, "de an").unwrap();
        c.windows.push((1, None, format!("{key}.bak - Editor"), 42));
        assert_eq!(c.running(&item), None);
        c.windows.push((2, None, format!("{key} — Editor"), 42));
        assert_eq!(c.running(&item), Some(2));
        c.remove(key).unwrap();
    }
    ui.refresh(false);
    assert!(ui.rows.borrow().is_empty());
    assert_eq!(std::fs::read_to_string(target).unwrap(), "original");
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("usage.tsv")).unwrap(),
        ""
    );
    for i in 0..85 {
        ui.catalog.borrow_mut().add(&format!("/fixture/row{i}.txt"));
    }
    ui.entry.set_text("row");
    assert_eq!(ui.rows.borrow().len(), 85);
    assert_eq!(ui.rendered.get(), 40);
    assert!(ui.key(Key::Up, ModifierType::empty()));
    assert_eq!(ui.selected(), 84);

    // Shortcut screen without a GSettings store: validation only.
    use keyra_core::keys::Slot;
    ui.switch();
    ui.show_keys(true);
    assert!(!ui.manage.get() && !WidgetExt::is_visible(&ui.entry) && ui.rows.borrow().is_empty());
    assert!(ui.key(Key::Down, ModifierType::empty()));
    assert!(ui.key(Key::Return, ModifierType::empty()));
    assert!(ui.recording.get());
    // Hints may not take the toggle key, and Caps itself is ignored.
    assert!(ui.key(Key::ISO_Level5_Shift, ModifierType::empty()));
    assert!(ui.key(Key::h, ModifierType::empty()));
    assert!(ui.recording.get());
    assert_eq!(ui.label(Slot::Hints), "Caps + F");
    assert!(ui.key(Key::g, ModifierType::CONTROL_MASK));
    assert!(ui.recording.get());
    assert!(ui.key(Key::g, ModifierType::empty()));
    assert!(!ui.recording.get());
    assert_eq!(ui.label(Slot::Hints), "Caps + G");
    ui.record(Some(0));
    assert!(ui.key(Key::k, ModifierType::empty()));
    assert_eq!(ui.label(Slot::Launcher), "Super + Space");
    assert!(ui.key(Key::K, ModifierType::CONTROL_MASK | ModifierType::ALT_MASK));
    assert_eq!(ui.label(Slot::Launcher), "Ctrl + Alt + K");
    ui.record(Some(1));
    assert!(ui.key(Key::BackSpace, ModifierType::empty()));
    assert_eq!(ui.label(Slot::Hints), "Caps + F");
    ui.reset_keys(true);
    assert_eq!(ui.label(Slot::Launcher), "Super + Space");
    assert!(ui.key(Key::Escape, ModifierType::empty()));
    assert!(!ui.keys.get() && WidgetExt::is_visible(&ui.entry));
    // A composed word searches before the input method commits it.
    ui.entry.set_text("");
    ui.preedit.replace("row1".into());
    ui.typed();
    let composed = ui.rows.borrow().len();
    assert!((11..85).contains(&composed));
    assert_eq!(ui.rows.borrow()[0].name, "row1.txt");
    ui.preedit.replace(String::new());
    ui.entry.set_text("row1");
    assert_eq!(ui.rows.borrow().len(), composed);
    ui.window.close();
}
