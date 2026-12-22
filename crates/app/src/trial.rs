//! The test tracker: what a person should try in this version, and what they found.
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// One test. The user guide is made from the same file, so the two always hold the same list.
#[derive(Clone, Serialize, Deserialize)]
pub struct Trial {
    pub id: String,
    pub area: String,
    pub title: String,
    pub who: String,
    #[serde(rename = "do")]
    pub steps: Vec<String>,
    pub see: Vec<String>,
    /// Passed, failed, or empty while nobody has tried it.
    #[serde(default)]
    pub result: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub by: String,
    #[serde(default)]
    pub at: String,
}

static TRIALS: LazyLock<Vec<Trial>> = LazyLock::new(|| serde_json::from_str(include_str!("../../../data/trial.json")).expect("the test list is part of the program"));

pub fn title(id: &str) -> Option<&'static str> {
    TRIALS.iter().find(|t| t.id == id).map(|t| t.title.as_str())
}

pub fn list(c: &Connection) -> rusqlite::Result<Vec<Trial>> {
    let mut all = TRIALS.clone();
    let mut q = c.prepare("SELECT test,result,note,by_whom,at FROM trials")?;
    let mut rows = q.query([])?;
    while let Some(r) = rows.next()? {
        let id: String = r.get(0)?;
        if let Some(t) = all.iter_mut().find(|t| t.id == id) {
            (t.result, t.note, t.by, t.at) = (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?);
        }
    }
    Ok(all)
}

pub fn csv(all: &[Trial]) -> String {
    // A note that starts like a formula is kept as text when Excel opens the file.
    let cell = |s: &str| format!("\"{}{}\"", if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { "'" } else { "" }, s.replace('"', "\"\""));
    let mut out = String::from("\u{feff}Test,Area,What was tested,Result,Note,By,When\r\n");
    for t in all {
        let result = match t.result.as_str() {
            "passed" => "Passed",
            "failed" => "Failed",
            _ => "Not tested",
        };
        out += &[t.id.as_str(), &t.area, &t.title, result, &t.note, &t.by, &t.at].map(cell).join(",");
        out += "\r\n";
    }
    out
}
