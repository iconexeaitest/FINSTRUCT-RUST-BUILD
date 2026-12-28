//! The office's settings, kept as one record. A signed year keeps the ones it was signed with.
use crate::db;
use crate::model::{self, Res};
use finstruct_connect::tally::host_allowed;
use finstruct_engine::{tb::USUAL_TOLERANCE, Look, Paise};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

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
    /// Put a copy of the client's trial balance file into the client's folder.
    pub keep_copy: bool,
    /// Encrypt saved files with the Windows sign-in of the person (EFS), where Windows can.
    pub encrypt_files: bool,
    pub tally_host: String,
    pub tally_port: u16,
    /// Tally on another computer: its answers cross the office network in plain text, so the reviewer says why.
    pub tally_lan: bool,
    pub tally_why: String,
    /// Years that a signed client is kept after the last work on it.
    pub retention: u32,
    /// The agent for changed due dates may read pages of the Government when a person presses the button.
    pub look_dates: bool,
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
            keep_copy: true,
            encrypt_files: false,
            tally_host: "localhost".into(),
            tally_port: 9000,
            tally_lan: false,
            tally_why: String::new(),
            retention: 7,
            look_dates: false,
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
        &mut s.tally_why,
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
    if s.tally_lan && s.tally_why.chars().count() < 5 {
        return Err("Give the reason why Tally is on another computer".into());
    }
    if !s.tally_lan {
        s.tally_why = String::new();
    }
    if !(1..=50).contains(&s.retention) {
        return Err("Clients are kept for 1 to 50 years".into());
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
    let Some(folder) = backup_folder(c) else { return Ok(None) };
    let failed = |e: String| format!("The backup could not be written to {}: {e}", folder.display());
    std::fs::create_dir_all(&folder).map_err(|e| failed(e.to_string()))?;
    let file = folder.join(format!("FinStruct {} {why}.db", chrono::Local::now().format("%Y-%m-%d %H%M%S")));
    let key = db::key().ok_or_else(|| failed("the key is not on this computer".into()))?;
    db::copy_to(c, &file, &key).map_err(|e| failed(e.to_string()))?;
    let day = chrono::Local::now().format("%Y-%m-%d").to_string();
    db::set_setting(c, "last_backup", &format!("{day}|{}", file.display())).map_err(model::dberr)?;
    Ok(Some(file.display().to_string()))
}

/// None while the data is only in memory.
pub fn backup_folder(c: &Connection) -> Option<PathBuf> {
    let db = PathBuf::from(c.path().filter(|p| !p.is_empty())?);
    let chosen = get(c).backup_folder;
    Some(if chosen.is_empty() { db.with_file_name("backups") } else { chosen.into() })
}

/// One failed drive would then take the data and its backups together.
pub fn backup_beside(c: &Connection) -> bool {
    let (Some(db), Some(to)) = (c.path().map(Path::new), backup_folder(c)) else { return false };
    get(c).backup_folder.is_empty() || drive(db).is_some_and(|d| Some(d) == drive(&to))
}
#[cfg(unix)]
fn drive(p: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    p.metadata().ok().map(|m| m.dev())
}
/// The drive letter, or the server and its share, from the path alone: a share that is away would hold up every screen.
#[cfg(windows)]
fn drive(p: &Path) -> Option<String> {
    p.components().next().map(|c| c.as_os_str().to_string_lossy().to_lowercase())
}

/// The backups in the folder of today and in the usual one, newest first. Known by the name that `back_up` gives.
pub fn backups(c: &Connection) -> Vec<PathBuf> {
    let usual = c.path().filter(|p| !p.is_empty()).map(|p| Path::new(p).with_file_name("backups"));
    let mut folders: Vec<PathBuf> = backup_folder(c).into_iter().chain(usual).collect();
    folders.dedup();
    let mut all: Vec<PathBuf> = folders.iter().filter_map(|f| std::fs::read_dir(f).ok()).flatten().flatten().map(|f| f.path()).filter(|p| made_on(p).is_some()).collect();
    all.sort_by_key(|p| std::cmp::Reverse(p.file_name().map(std::ffi::OsStr::to_os_string)));
    all
}
/// The time in the name of a backup, "FinStruct 2026-12-28 101500 daily.db".
pub fn made_on(p: &Path) -> Option<chrono::NaiveDateTime> {
    let name = p.file_name()?.to_str()?.strip_prefix("FinStruct ")?.strip_suffix(".db")?;
    chrono::NaiveDateTime::parse_from_str(name.get(..17)?, "%Y-%m-%d %H%M%S").ok()
}

fn listed(c: &Connection, file: &str) -> Res<PathBuf> {
    backups(c).into_iter().find(|p| p.as_os_str() == file).ok_or_else(|| "That file is not in the list of backups".into())
}

/// Opens with the key of today, or with the one before it.
pub fn unlock_backup(file: &Path) -> Option<Connection> {
    [db::key(), db::key_before()].into_iter().flatten().find_map(|k| db::unlocks(file, &k).ok())
}

/// Reads a whole backup: every page, the audit trail, and whether it belongs to this office.
pub fn test_backup(c: &Connection, file: &str) -> Res<serde_json::Value> {
    let path = listed(c, file)?;
    let b = unlock_backup(&path).ok_or("This backup does not open with the key of this office. An older one needs the recovery key of its time")?;
    let bad = |e: rusqlite::Error| format!("This backup is damaged: {e}. Make a new one now");
    // Every encrypted page carries a seal, and one that was altered does not match it.
    let broken = b.prepare("PRAGMA cipher_integrity_check").and_then(|mut q| q.exists([])).map_err(bad)?;
    let sound: String = b.query_row("PRAGMA integrity_check", [], |r| r.get(0)).map_err(bad)?;
    if broken || sound != "ok" || db::audit_break(&b).map_err(bad)?.is_some() {
        return Err("This backup is damaged. Make a new one now".into());
    }
    let (line, print) = db::last_line(&b).map_err(bad)?;
    if !c.prepare("SELECT 1 FROM audit WHERE id=?1 AND print=?2").and_then(|mut q| q.exists(rusqlite::params![line, print])).map_err(model::dberr)? {
        return Err("This backup is whole, but its audit trail is not the one of this office".into());
    }
    let count = |t: &str| b.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get::<_, i64>(0)).map_err(bad);
    Ok(serde_json::json!({"ok": true, "clients": count("clients")?, "years": count("years")?, "ledgers": count("ledgers")?, "lines": count("audit")?}))
}

/// Deletes the backups that a person chose. The newest always stays.
pub fn drop_backups(c: &Connection, files: &[&str]) -> Res<String> {
    let newest = backups(c).into_iter().next();
    let chosen = files.iter().map(|f| listed(c, f)).collect::<Res<Vec<_>>>()?;
    if chosen.is_empty() {
        return Err("Choose the backups to delete".into());
    }
    if chosen.iter().any(|p| Some(p) == newest.as_ref()) {
        return Err("The newest backup stays".into());
    }
    let mut names = Vec::new();
    for p in &chosen {
        // The trail has to name what is gone, so a failure part way is a part of the line and not an error.
        match std::fs::remove_file(p) {
            Ok(()) => names.push(p.file_name().unwrap_or_default().to_string_lossy().to_string()),
            Err(e) => names.push(format!("{} could not be deleted: {e}", p.display())),
        }
    }
    Ok(names.join("; "))
}

/// The first sign-in of a day makes that day's copy.
pub fn daily(c: &Connection) -> Res<()> {
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    if matches!(get(c).backup.as_str(), "daily" | "both") && !db::setting(c, "last_backup").starts_with(&today) {
        back_up(c, "daily")?;
    }
    Ok(())
}
