//! What the program says about itself: version, maker, licences, and a support file that holds no client data.
use crate::model::{dberr, Res};
use crate::web::ui_file;
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::OnceLock;

pub const LICENCES: &str = include_str!("../../../data/THIRD_PARTY.txt");
const MAKER: &str = include_str!("../../../data/masters/MAKER.json");

pub fn view() -> Value {
    let maker: Value = serde_json::from_str(MAKER).expect("MAKER.json is checked by the tests");
    json!({"version": env!("CARGO_PKG_VERSION"), "maker": maker, "parts": parts().count()})
}

/// The lines of the list of outside parts: "name version | licence | address".
pub fn parts() -> impl Iterator<Item = &'static str> {
    LICENCES.lines().skip_while(|l| *l != "PARTS").skip(1).take_while(|l| !l.is_empty())
}

/// What the screens remember since the window opened.
#[derive(Deserialize)]
pub struct Seen {
    /// The browser part of the window, as it names itself.
    #[serde(default)]
    pub agent: String,
    #[serde(default)]
    pub size: String,
    #[serde(default)]
    pub errors: Vec<Problem>,
}
#[derive(Deserialize)]
pub struct Problem {
    pub at: String,
    pub screen: String,
    pub text: String,
}

/// The words of the program's own screens and help, in small letters. The sample's words are not among them.
fn own_words() -> &'static HashSet<String> {
    static ALL: OnceLock<HashSet<String>> = OnceLock::new();
    ALL.get_or_init(|| {
        let screens = "H1 C1 C2 C3 M1 M2 W1 W2 N1 N2 F1 F2 F3 F4 F5 R1 R2 O1 L1 G1 G2 S1 T1 H2".split(' ').map(|s| format!("screens/{s}.js"));
        let mut text = String::from(include_str!("../../../data/help/HELP.json"));
        for f in screens.chain(["app.js".into()]) {
            text.push_str(ui_file(&f).and_then(|f| std::str::from_utf8(f.1).ok()).unwrap_or_default());
            text.push(' ');
        }
        text.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty() && !w.chars().any(char::is_uppercase)).map(str::to_string).collect()
    })
}

/// A message without what may belong to a client. Names in the data go first, then every number and every word that the
/// program's own screens do not use.
fn plain(text: &str, names: &[String]) -> String {
    let mut t: String = text.chars().take(600).map(|c| if c.is_control() { ' ' } else { c }).collect();
    for n in names {
        while let Some(at) = t.to_lowercase().find(n.as_str()).filter(|at| t.is_char_boundary(*at) && t.is_char_boundary(at + n.len())) {
            t.replace_range(at..at + n.len(), "…");
        }
    }
    let mut out: Vec<String> = Vec::new();
    for word in t.split_whitespace() {
        let core = word.trim_matches(|c: char| !c.is_alphanumeric());
        let known = !core.is_empty() && core.split(['-', '\'', '’']).all(|p| p == "FinStruct" || own_words().contains(&p.to_lowercase()));
        let end = if word.ends_with('.') { "." } else { "" };
        let kept = if known { word.to_string() } else { format!("…{end}") };
        if !(kept.starts_with('…') && out.last().is_some_and(|l| l == "…")) {
            out.push(kept);
        }
    }
    out.join(" ")
}

pub fn support(c: &Connection, seen: &Seen, window: bool) -> Res<String> {
    let mut names: Vec<String> = c
        .prepare("SELECT name FROM clients UNION SELECT name FROM ledgers UNION SELECT name FROM users")
        .and_then(|mut q| q.query_map([], |r| r.get::<_, String>(0))?.collect())
        .map_err(dberr)?;
    names.iter_mut().for_each(|n| *n = n.trim().to_lowercase());
    names.retain(|n| n.chars().count() > 2);
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    let safe = |t: &str, more: &str| -> String { t.chars().filter(|c| c.is_ascii_alphanumeric() || more.contains(*c)).take(220).collect() };
    let mut t = format!(
        "FinStruct support file\n\nVersion: {}\nMade: {}\nSystem: {} {}\nRuns as: {}\nWindow part: {}\nScreen: {}\n\nMessages since the window opened\n",
        env!("CARGO_PKG_VERSION"),
        chrono::Local::now().format("%d-%m-%Y %H:%M"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        if window { "installed program" } else { "development server" },
        safe(&seen.agent, " ./;:()_,-"),
        safe(&seen.size, " x%,-"),
    );
    for e in seen.errors.iter().rev().take(20).rev() {
        t += &format!("{}  {}  {}\n", safe(&e.at, ":- "), safe(&e.screen, ""), plain(&e.text, &names));
    }
    if seen.errors.is_empty() {
        t += "None\n";
    }
    t += "\nNames, numbers and words that are not the program's own are shown as …\nWhat I did before it went wrong:\n";
    Ok(t)
}
