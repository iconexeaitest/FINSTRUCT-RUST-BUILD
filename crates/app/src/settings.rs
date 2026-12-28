//! The office's settings, kept as one record. A signed year keeps the ones it was signed with.
use crate::db;
use crate::model::{self, Res};
use finstruct_connect::tally::host_allowed;
use finstruct_engine::{tb::USUAL_TOLERANCE, Look, Paise};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Unit offered for a new year.
    pub unit: String,
    pub look: Look,
    /// How far a trial balance may be out, in paise.
    pub tolerance: Paise,
    /// What a blank placeholder in the notes does to signing: stop or warn. A client can have its own choice.
    pub blanks: String,
    /// Minutes without use before a person is signed out.
    pub idle: u64,
    /// off, lock, daily or both
    pub backup: String,
    /// Empty for the folder "backups" beside the data.
    pub backup_folder: String,
    /// Ask where to put each file. Otherwise it goes straight to the client's folder.
    pub ask_save: bool,
    pub tally_host: String,
    pub tally_port: u16,
    pub ai: Ai,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// off, local or cloud
    pub mode: String,
    /// anthropic, or compatible for a service that follows the OpenAI chat format
    pub provider: String,
    pub model: String,
    pub address: String,
    pub per_run: u32,
    pub per_day: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            unit: "lakh".into(),
            look: Look { footnote: true, ..Look::default() },
            tolerance: USUAL_TOLERANCE,
            blanks: "stop".into(),
            idle: 30,
            backup: "both".into(),
            backup_folder: String::new(),
            ask_save: true,
            tally_host: "localhost".into(),
            tally_port: 9000,
            ai: Ai::default(),
        }
    }
}
impl Default for Ai {
    fn default() -> Self {
        Ai { mode: "off".into(), provider: "anthropic".into(), model: crate::ai::MODEL.into(), address: String::new(), per_run: 5, per_day: 50 }
    }
}

pub fn get(c: &Connection) -> Settings {
    serde_json::from_str(&db::setting(c, "office")).unwrap_or_default()
}

/// Tidies what the screen sent, or says what is wrong with it.
pub fn clean(mut s: Settings) -> Res<Settings> {
    model::unit(&s.unit)?;
    for t in [
        &mut s.look.firm,
        &mut s.look.firm_no,
        &mut s.look.place,
        &mut s.look.signer,
        &mut s.look.member_no,
        &mut s.backup_folder,
        &mut s.tally_host,
        &mut s.ai.model,
        &mut s.ai.address,
    ] {
        *t = t.trim().to_string();
        if t.chars().count() > 260 || t.chars().any(char::is_control) {
            return Err("One of the answers is too long, or holds hidden characters".into());
        }
    }
    let one_of = |v: &str, list: &[&str], what: &str| if list.contains(&v) { Ok(()) } else { Err(format!("Choose {what}")) };
    one_of(&s.look.signs_as, &["", "partner", "proprietor", "individual"], "how the CA signs")?;
    if s.look.member_no.len() > 6 || !s.look.member_no.bytes().all(|b| b.is_ascii_digit()) {
        return Err("The ICAI membership number has 6 digits".into());
    }
    if !s.look.member_no.is_empty() {
        s.look.member_no = format!("{:0>6}", s.look.member_no);
    }
    one_of(&s.backup, &["off", "lock", "daily", "both"], "when to back up")?;
    one_of(&s.blanks, &["stop", "warn"], "what a blank placeholder does")?;
    one_of(&s.ai.mode, &["off", "local", "cloud"], "how AI is used")?;
    one_of(&s.ai.provider, &["anthropic", "compatible"], "the AI provider")?;
    if s.look.decimals > 2 {
        return Err("Choose 0, 1 or 2 decimals".into());
    }
    if s.tolerance < 0 {
        return Err("The tolerance is nil or more".into());
    }
    if ![15, 30, 60].contains(&s.idle) {
        return Err("Choose when to sign out".into());
    }
    if !s.backup_folder.is_empty() && !(std::path::Path::new(&s.backup_folder).is_absolute() && std::path::Path::new(&s.backup_folder).is_dir()) {
        return Err("The backup folder does not exist. Make it first and enter its full path".into());
    }
    if !host_allowed(&s.tally_host) || s.tally_port == 0 {
        return Err("Tally must be on this computer or the office network".into());
    }
    if !(1..=20).contains(&s.ai.per_run) || !(1..=500).contains(&s.ai.per_day) {
        return Err("AI calls: 1 to 20 in one run, 1 to 500 in one day".into());
    }
    if s.ai.mode == "local" {
        s.ai.provider = "compatible".into();
    }
    if s.ai.mode != "off" {
        if s.ai.model.is_empty() {
            return Err("Enter the model's name".into());
        }
        crate::ai::address(&s.ai)?;
    }
    Ok(s)
}

/// What changed, in words for the audit trail.
pub fn changes(a: &Settings, b: &Settings) -> Vec<String> {
    fn flat(prefix: &str, v: &serde_json::Value, out: &mut Vec<(String, String)>) {
        for (k, v) in v.as_object().into_iter().flatten() {
            let name = if prefix.is_empty() { k.clone() } else { format!("{prefix} {k}") };
            if v.is_object() {
                flat(&name, v, out);
            } else {
                out.push((name.replace('_', " "), v.as_str().map_or_else(|| v.to_string(), Into::into)));
            }
        }
    }
    let (mut x, mut y) = (Vec::new(), Vec::new());
    flat("", &serde_json::json!(a), &mut x);
    flat("", &serde_json::json!(b), &mut y);
    x.into_iter()
        .zip(y)
        .filter(|(p, q)| p.1 != q.1)
        .map(|(p, q)| format!("{}: {} to {}", p.0, if p.1.is_empty() { "empty" } else { &p.1 }, if q.1.is_empty() { "empty" } else { &q.1 }))
        .collect()
}

/// Copies the whole database to one file and returns its path. A database in memory has nothing to copy.
pub fn back_up(c: &Connection, why: &str) -> Res<Option<String>> {
    let Some(db) = c.path().filter(|p| !p.is_empty()).map(std::path::PathBuf::from) else { return Ok(None) };
    let chosen = get(c).backup_folder;
    let folder = if chosen.is_empty() { db.with_file_name("backups") } else { chosen.into() };
    let failed = |e: String| format!("The backup could not be written to {}: {e}", folder.display());
    std::fs::create_dir_all(&folder).map_err(|e| failed(e.to_string()))?;
    let file = folder.join(format!("FinStruct {} {why}.db", chrono::Local::now().format("%Y-%m-%d %H%M%S")));
    let key = db::key().ok_or_else(|| failed("the key is not on this computer".into()))?;
    db::copy_to(c, &file, &key).map_err(|e| failed(e.to_string()))?;
    let day = chrono::Local::now().format("%Y-%m-%d").to_string();
    db::set_setting(c, "last_backup", &format!("{day}|{}", file.display())).map_err(model::dberr)?;
    Ok(Some(file.display().to_string()))
}

/// The first sign-in of a day makes that day's copy.
pub fn daily(c: &Connection) -> Res<()> {
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    if matches!(get(c).backup.as_str(), "daily" | "both") && !db::setting(c, "last_backup").starts_with(&today) {
        back_up(c, "daily")?;
    }
    Ok(())
}
