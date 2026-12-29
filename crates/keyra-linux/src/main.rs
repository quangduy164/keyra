#![deny(unsafe_code)]
use keyra_core::hints;
use serde_json::json;

#[cfg(target_os = "linux")]
mod catalog;
#[cfg(target_os = "linux")]
mod launcher;
#[cfg(target_os = "linux")]
mod scan;
#[cfg(target_os = "linux")]
mod settings;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

// Generate GNOME data once at packaging time. Consecutive sizes that share
// the same prefix need just one table, not a new process on every Caps+F.
fn shell_data() {
    let mut groups: Vec<Vec<String>> = Vec::new();
    for n in 1..=hints::LIMIT {
        let codes = hints::labels(n);
        if let Some(last) = groups.last_mut()
            && codes.starts_with(last)
        {
            *last = codes;
        } else {
            groups.push(codes);
        }
    }
    let delays: Vec<_> = (0..=180)
        .map(|i| (1000. / keyra_core::scroll_rate(i as f64 / 100.)).round() as u32)
        .collect();
    println!("export const labelGroups = {};", json!(groups));
    println!("export const scrollDelays = {};", json!(delays));
    println!("export const scrollWait = {};", keyra_core::SCROLL_WAIT_MS);
    println!("export const dragPixels = {};", keyra_core::DRAG_PIXELS);
    println!("export const helpMs = {};", keyra_core::HELP_MS);
}

fn main() -> Result {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["--shell-data"] => { shell_data(); Ok(()) }
        #[cfg(target_os = "linux")]
        ["launcher"] => launcher::run(false),
        #[cfg(target_os = "linux")]
        ["launcher", "--shell"] => launcher::run(true),
        #[cfg(target_os = "linux")]
        ["--scan"] => scan::run(),
        #[cfg(target_os = "linux")]
        [cmd] => settings::run(cmd),
        _ => Err("Usage: keyra prepare | enable | disable | info | caps-on | caps-off | caps-clear | win-space | default-space | launcher".into()),
    }
}
