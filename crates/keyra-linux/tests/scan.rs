#![cfg(target_os = "linux")]
use gtk::{glib, prelude::*};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

#[test]
#[ignore = "requires GTK display and AT-SPI session"]
fn verify_visible_controls() {
    gtk::init().unwrap();
    let win = gtk::Window::builder()
        .decorated(false)
        .default_width(420)
        .default_height(240)
        .build();
    let layout = gtk::Fixed::new();
    let button = gtk::Button::with_label("Button");
    let entry = gtk::Entry::new();
    entry.set_width_request(210);
    entry.set_text("Keyra test");
    let password = gtk::PasswordEntry::new();
    password.set_width_request(210);
    password.set_text("placeholder");
    layout.put(&button, 20., 20.);
    layout.put(&entry, 20., 90.);
    layout.put(&password, 20., 150.);
    win.set_child(Some(&layout));
    win.present();
    let mut worker = Command::new(env!("CARGO_BIN_EXE_keyra-linux"))
        .arg("--scan")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = worker.stdin.take().unwrap();
    let stdout = worker.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            tx.send(line.unwrap()).unwrap();
        }
    });
    let pump = || {
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(1));
    };
    let mut request = |data: Value| {
        writeln!(input, "{data}").unwrap();
        let start = Instant::now();
        loop {
            glib::MainContext::default().iteration(false);
            std::thread::yield_now();
            if let Ok(line) = rx.try_recv() {
                break serde_json::from_str::<Value>(&line).unwrap();
            }
            assert!(start.elapsed() < Duration::from_secs(8));
        }
    };
    for _ in 0..500 {
        pump()
    }
    let pid = std::process::id();
    let (w, h) = (win.width(), win.height());
    for (y, expected) in [(106, true), (36, false), (166, false)] {
        assert_eq!(
            request(json!({"pid":pid,"drag":[36,y,0,0,w,h,0,0,w,h]})),
            expected
        );
    }
    let mut timings = Vec::new();
    for _ in 0..21 {
        let start = Instant::now();
        let sample = request(json!({"pid":pid}));
        assert!(!sample[2].as_array().unwrap().is_empty());
        timings.push(start.elapsed().as_micros());
    }
    timings.sort_unstable();
    eprintln!(
        "GTK scan n=21 median={} us p95={} us",
        timings[10], timings[19]
    );
    let panes = request(json!({"pid":pid,"scroll":true}));
    assert_eq!(panes[2], json!([]));
    assert_eq!(
        request(json!({"tab":"/fixture/missing","windows":[[7,null,"Unknown",pid]]})),
        Value::Null
    );
    let data = request(json!({"pid":pid}));
    assert_eq!(request(json!({"check":0})), false);
    let points = data[2].as_array().unwrap();
    let index = points
        .iter()
        .position(|p| p[1].as_i64().unwrap() < 70)
        .unwrap();
    assert_eq!(request(json!({"index":index})), true);
    layout.move_(&button, 180., 20.);
    for _ in 0..100 {
        pump()
    }
    assert_eq!(request(json!({"index":index})), false);
    assert_eq!(request(json!({"check":0})), true);
    let refreshed = request(json!({"pid":pid,"refresh":true}));
    let moved = refreshed[2]
        .as_array()
        .unwrap()
        .iter()
        .position(|p| p[1].as_i64().unwrap() < 70)
        .unwrap();
    assert_eq!(refreshed[5][moved], index);
    assert_eq!(request(json!({"index":moved})), true);
    drop(input);
    assert!(worker.wait().unwrap().success());
    win.close();
}
