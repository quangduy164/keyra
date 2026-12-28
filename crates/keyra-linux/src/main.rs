//! Private JSON-lines pipe to the GTK process. No global service or sockets.
#![forbid(unsafe_code)]
use keyra_core::{
    hints,
    search::{Entry, Item, Usage, aliases, apply_aliases, rank},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
enum Request {
    Init {
        apps: Vec<(String, String)>,
        aliases: String,
        history: String,
    },
    Files {
        files: Vec<(String, String)>,
    },
    Rank {
        query: String,
        manage: bool,
    },
    Record {
        key: String,
        query: String,
    },
    Forget {
        key: String,
    },
}

#[derive(Default)]
struct Session {
    apps: Vec<Item>,
    files: Vec<Item>,
    usage: Usage,
}

impl Session {
    fn handle(&mut self, request: Request) -> Value {
        let index = |items: Vec<(String, String)>, app| {
            items
                .into_iter()
                .map(|(key, name)| Entry::indexed(name, key, app, None))
                .collect::<Vec<_>>()
        };
        match request {
            Request::Init {
                apps,
                aliases: local,
                history,
            } => {
                self.apps = index(apps, true);
                apply_aliases(&mut self.apps, &aliases(&local));
                self.usage = Usage::parse(&history);
                Value::Null
            }
            Request::Files { files } => {
                self.files = index(files, false);
                Value::Null
            }
            Request::Rank { query, manage } => {
                let apps = if manage { &[][..] } else { &self.apps };
                let rows = rank(apps, &self.files, &query, &self.usage);
                json!(
                    rows.iter()
                        .take(if manage { rows.len() } else { 60 })
                        .map(|i| &i.target)
                        .collect::<Vec<_>>()
                )
            }
            Request::Record { key, query } => {
                if let Some(item) = self
                    .apps
                    .iter()
                    .chain(&self.files)
                    .find(|i| i.target == key)
                {
                    self.usage.record(item, &query);
                }
                Value::String(self.usage.serialize())
            }
            Request::Forget { key } => {
                self.usage.remove(&key);
                Value::String(self.usage.serialize())
            }
        }
    }
}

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

fn main() -> io::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--shell-data") {
        shell_data();
        return Ok(());
    }
    let mut session = Session::default();
    let mut output = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let request = serde_json::from_str(&line?)?;
        writeln!(output, "{}", session.handle(request))?;
        output.flush()?;
    }
    Ok(())
}
