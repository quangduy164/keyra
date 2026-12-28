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
        c.windows.push((1, None, format!("{key}.bak - Editor")));
        assert_eq!(c.running(&item), None);
        c.windows.push((2, None, format!("{key} — Editor")));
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
    ui.window.close();
}
