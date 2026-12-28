use super::*;
#[test]
fn vietnamese_file_history_preserves_exact_names() {
    let files = [r"D:\Đề án mới.txt", r"D:\De an moi.txt"]
        .map(|p| Entry::indexed(p.rsplit('\\').next().unwrap().into(), p.into(), false, None));
    let mut usage = Usage::default();
    usage.add(&files[0], now());
    assert_eq!(rank(&[], &files, "de an", &usage)[0], files[0]);
    assert_eq!(rank(&[], &files, "de an moi.txt", &usage)[0], files[1]);
    assert_eq!(fold("ĐƯỜNG lối"), "duong loi");
}
#[test]
fn usage_breaks_ties_but_never_promotes_a_later_word_over_a_name_prefix() {
    let apps = ["Character Map", "ChatGPT", "Google Chrome", "Chat"]
        .map(|name| Entry::indexed(name.into(), name.into(), true, None));
    let mut usage = Usage::default();
    let time = now();
    usage.add(&apps[2], time - 100);
    usage.add(&apps[2], time - 50);
    usage.add(&apps[1], time);
    assert_eq!(rank(&apps, &[], "", &usage)[0], apps[2]);
    for query in ["c", "ch", " CH "] {
        let rows = rank(&apps, &[], query, &usage);
        assert_eq!(rows[0], apps[1]);
        assert_eq!(rows.last(), Some(&apps[2]));
    }
    assert_eq!(rank(&apps, &[], "chat", &usage)[0], apps[3]);
    assert_eq!(rank(&apps, &[], "chr", &usage)[0], apps[2]);
}
#[test]
fn old_favorites_fade_and_bad_rows_do_not_break_history() {
    let time = now();
    let usage = Usage::parse(&format!(
        "broken\n{}\t8\tOld\n{time}\t1\tNew\n0\tNaN\tBad",
        time - 4 * Usage::WEEK
    ));
    let apps = ["Old", "New"].map(|name| Entry::indexed(name.into(), name.into(), true, None));
    assert_eq!(usage.global.len(), 2);
    assert_eq!(rank(&apps, &[], "", &usage)[0], apps[1]);
}
#[test]
fn vs_code_and_leading_initials_beat_visual_studio_tools() {
    let mut apps = [
        "Visual Studio Code",
        "Visual Studio 2022",
        "Visual Studio Installer",
        "Developer PowerShell for VS 2022",
        "Developer Command Prompt for VS 2022",
        "x64 Native Tools Command Prompt for VS 2022",
        "x86 Native Tools Command Prompt for VS 2022",
    ]
    .map(|name| Entry::indexed(name.into(), name.into(), true, None));
    let mut usage = Usage::default();
    apply_aliases(&mut apps, &aliases(""));
    for app in &apps[1..] {
        usage.add(app, now());
    }
    for q in ["vs", "VSC", "vs code", "vscode"] {
        assert_eq!(rank(&apps, &[], q, &usage)[0], apps[0], "{q}");
    }
    let rows = rank(&apps, &[], "vs", &usage);
    assert_eq!(rows[..3], apps[..3]);
    assert_eq!(rank(&apps, &[], "vs 2022", &usage)[0], apps[3]);
}
#[test]
fn local_alias_overrides_defaults_without_changing_other_queries() {
    let mut apps = ["Visual Studio Code", "Visual Studio 2022", "Google Chrome"]
        .map(|name| Entry::indexed(name.into(), name.into(), true, None));
    apply_aliases(
        &mut apps,
        &aliases(" VS =Visual Studio 2022\ngc=Google Chrome\ninvalid"),
    );
    let usage = Usage::default();
    for (query, i) in [("vs", 1), ("vsc", 0), ("gc", 2)] {
        assert_eq!(rank(&apps, &[], query, &usage)[0], apps[i]);
    }
}

#[test]
fn query_learning_survives_reload_without_overriding_exact_names() {
    let apps = ["ChatGPT", "Google Chrome", "Chat"]
        .map(|name| Entry::indexed(name.into(), name.into(), true, None));
    let mut usage = Usage::default();
    let time = now();
    for _ in 0..10 {
        usage.learn(&apps[0], "chatgpt", time);
    }
    usage.learn(&apps[1], " CH ", time);
    assert_eq!(rank(&apps, &[], "ch", &usage)[0], apps[0]);
    usage.learn(&apps[1], "ch", time);
    usage.learn(&apps[0], "chat", time);
    usage.learn(&apps[0], "chat", time);
    let saved = usage.serialize();
    let restored = Usage::parse(&saved);
    assert_eq!(rank(&apps, &[], "ch", &restored)[0], apps[1]);
    assert_eq!(rank(&apps, &[], "c", &restored)[0], apps[0]);
    assert_eq!(rank(&apps, &[], "chat", &restored)[0], apps[2]);
    assert_eq!(rank(&apps, &[], "", &restored)[0], apps[0]);
}
#[test]
fn closer_fuzzy_matches_win_and_forgotten_files_lose_their_history() {
    let files = [r"C:\slow-long-key.txt", r"C:\Slack.txt"]
        .map(|p| Entry::indexed(p.rsplit('\\').next().unwrap().into(), p.into(), false, None));
    let mut usage = Usage::default();
    assert_eq!(rank(&[], &files, "slk", &usage)[0], files[1]);
    usage.learn(&files[0], "slk", now());
    usage.learn(&files[0], "slk", now());
    assert_eq!(rank(&[], &files, "slk", &usage)[0], files[0]);
    usage.remove(&files[0].target);
    assert!(usage.serialize().is_empty());
}
