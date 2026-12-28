use super::*;

#[test]
#[ignore = "requires the two-tab test fixture"]
fn verify_fixture_tab() {
    let hwnd = std::env::var("KEYRA_TEST_TABS")
        .unwrap()
        .parse::<usize>()
        .unwrap() as HWND;
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
        let api: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
        let items = tabs(&api, hwnd).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].name, r"D:\Test\same.txt");
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let docs = Documents {
            editors: vec![(
                Editor {
                    hwnd,
                    pid,
                    tabs: true,
                    caption: String::new(),
                },
                items,
            )],
        };
        let file = crate::search::file(std::path::Path::new(r"D:\Test\same.txt")).unwrap();
        assert_eq!(docs.find(&file, Some(&|| false)), None);
        let mut cache = Cache(Some((std::time::Instant::now(), docs)));
        let mut samples = [0.; 30];
        for time in &mut samples {
            let start = std::time::Instant::now();
            assert_eq!(cache.resolve(&file, &|| true), Some(hwnd as usize));
            *time = start.elapsed().as_secs_f64() * 1000.;
        }
        samples.sort_by(f64::total_cmp);
        println!(
            "cached tab check + select n=30 median={:.3} p95={:.3} ms",
            (samples[14] + samples[15]) / 2.,
            samples[28]
        );
        // Simulate a rename since the snapshot: cached path matches, live path does not.
        let (_, mut docs) = cache.0.take().unwrap();
        let renamed = crate::search::file(std::path::Path::new(r"D:\Test\renamed.txt")).unwrap();
        docs.editors[0].1[1].name = renamed.target.clone();
        assert_eq!(docs.find(&renamed, Some(&|| true)), None);
        drop((docs, api));
        CoUninitialize();
    }
}

#[test]
#[ignore = "read-only benchmark on open editors"]
fn bench_documents() {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
    }
    for _ in 0..3 {
        let t = std::time::Instant::now();
        let docs = Documents::scan();
        println!(
            "{} editors, {} tabs, {:?}",
            docs.editors.len(),
            docs.editors
                .iter()
                .map(|(_, tabs)| tabs.len())
                .sum::<usize>(),
            t.elapsed()
        );
    }
    unsafe {
        CoUninitialize();
    }
}

#[test]
fn tab_requires_complete_path() {
    let path = r"D:\Notes\one.txt";
    assert!(same_path("one.txt\nD:/Notes/one.txt", path));
    assert!(!same_path("one.txt", path));
    assert!(!same_path(r"C:\Notes\one.txt", path));
    assert!(!same_path(r"D:\Notes\one.txt.bak", path));
}
