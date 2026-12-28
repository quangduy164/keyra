use super::*;
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}
#[test]
#[ignore = "desktop integration: refresh while launcher results stay unchanged"]
fn verify_live_status() {
    let path =
        std::env::temp_dir().join(format!("keyra-status-{}-{}.txt", std::process::id(), now()));
    let item = file(&path).unwrap();
    let mut search = Search::new(0);
    search.inspect(vec![item.clone()]);
    let state = |s: &Search| s.states.recv_timeout(Duration::from_secs(8)).unwrap()[0].1;
    assert_eq!(state(&search), Status::Missing);
    fs::File::create_new(&path).unwrap();
    let updated = state(&search);
    fs::remove_file(&path).unwrap();
    assert_eq!(updated, Status::Available);
    assert_eq!(state(&search), Status::Missing);
    search.inspect(Vec::new());
    search.idle();
    search.inspect(vec![item]);
    assert_eq!(state(&search), Status::Missing);
}
#[test]
fn moved_file_is_flagged_without_removing_the_entry() {
    let path = std::env::temp_dir().join(format!("keyra-{}-{}.txt", std::process::id(), now()));
    let moved = path.with_extension("moved.txt");
    let item = file(&path).unwrap();
    fs::File::create_new(&path).unwrap();
    let here = status(&item);
    fs::rename(&path, &moved).unwrap();
    let gone = status(&item);
    fs::remove_file(moved).unwrap();
    assert_eq!(here, Status::Available);
    assert_eq!(gone, Status::Missing);
}
#[test]
#[ignore = "release benchmark; requires Windows Shell"]
fn bench_launcher_rank() {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap() };
    let catalog = apps().unwrap();
    unsafe { CoUninitialize() };
    assert!(!catalog.is_empty());
    let mut usage = Usage::default();
    for app in catalog.iter().step_by(10) {
        usage.record(app, "");
    }
    let files: Vec<_> = (0..1000)
        .map(|i| file(Path::new(&format!(r"C:\Demo\Report {i}.pdf"))).unwrap())
        .collect();
    for list in [&files[..0], &files[..]] {
        println!("apps={} files={}", catalog.len(), list.len());
        for q in ["", "c", "ch", "chrome", "vs", "vsc", "zzzzzz", "report"] {
            let run = || std::hint::black_box(rank(&catalog, list, q, &usage)).len();
            let count = run();
            let mut samples = [0.; 101];
            for sample in &mut samples {
                let start = Instant::now();
                for _ in 0..10 {
                    run();
                }
                *sample = start.elapsed().as_secs_f64() * 1e5;
            }
            samples.sort_by(f64::total_cmp);
            println!(
                "{q:?} hits={count} us/op median={:.2} p95={:.2}",
                samples[50], samples[95]
            );
        }
    }
}
#[test]
fn history_flushes_last_snapshot_on_close() {
    let path = std::env::temp_dir().join(format!(
        "keyra-history-{}-{}.tsv",
        std::process::id(),
        now()
    ));
    let mut usage = Usage::default();
    let item = Entry::indexed("Editor".into(), "editor".into(), true, None);
    let other = Entry::indexed("Removed".into(), "removed".into(), true, None);
    {
        let writer = HistoryWriter::start(path.clone()).unwrap();
        usage.record(&other, "rm");
        writer.save(&usage);
        for _ in 0..20 {
            usage.record(&item, "ed");
            writer.save(&usage);
        }
        usage.remove(&other.target);
        writer.save(&usage);
    }
    let body = fs::read_to_string(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(body, usage.serialize());
    assert!(!body.contains("removed"));
    assert_eq!(Usage::parse(&body).serialize(), body);
}

#[test]
fn ranks_exact_apps_and_filename_tokens() {
    let app = Entry::indexed("Visual Studio Code".into(), "".into(), true, None);
    let file = Entry::indexed("Project code notes.txt".into(), "".into(), false, None);
    let usage = Usage::default();
    assert_eq!(rank(std::slice::from_ref(&app), &[], "vsc", &usage), [app]);
    assert_eq!(
        rank(&[], std::slice::from_ref(&file), "notes project", &usage),
        [file]
    );
    assert!(super::file(Path::new("relative.txt")).is_none());
    assert!(super::file(Path::new("https://example.com")).is_none());
}
#[test]
#[ignore = "requires a Windows shell"]
fn local_catalog() {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap();
    }
    let a = apps().unwrap();
    println!(
        "apps={} notepad={}",
        a.len(),
        rank(&a, &[], "notepad", &Usage::default()).len()
    );
    assert!(!a.is_empty());
    unsafe {
        CoUninitialize();
    }
}

#[test]
fn com_failure_is_not_a_missing_window() {
    assert_eq!(
        workers::lookup(false, || panic!("cannot query COM")),
        Err(LookupError::ComUnavailable)
    );
    assert_eq!(workers::lookup(true, || None), Ok(None));
}
