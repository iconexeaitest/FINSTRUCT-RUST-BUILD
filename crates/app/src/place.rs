//! Where the data lives: the usual folder, or one that a person chose.
use crate::db;
use crate::model::{dberr, Res};
use crate::web::App;
use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::sync::PoisonError;

const FILE: &str = "finstruct.db";
/// Holds the path of the chosen folder. It stays in the usual folder, which is always there.
const NOTE: &str = "data-folder.txt";

/// The folder used until a person chooses another one.
pub fn usual() -> PathBuf {
    if let Some(p) = std::env::var_os("FINSTRUCT_DATA") {
        return p.into();
    }
    let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_else(|| ".".into());
    base.join("FinStruct")
}

/// The folder in use now.
pub fn chosen(home: &Path) -> PathBuf {
    std::fs::read_to_string(home.join(NOTE)).ok().map(|t| PathBuf::from(t.trim())).filter(|p| p.is_absolute()).unwrap_or_else(|| home.into())
}

/// True when a chosen folder no longer shows its data, as when a drive is not connected. Nothing may be made
/// there then: an empty database would look as if all work was lost.
pub fn missing(home: &Path) -> bool {
    home.join(NOTE).exists() && !chosen(home).join(FILE).exists()
}

pub fn open(home: &Path) -> Res<Connection> {
    let folder = chosen(home);
    if missing(home) {
        return Err(format!("The data is not in {}. If that folder is on a drive, connect the drive and start FinStruct again", folder.display()));
    }
    std::fs::create_dir_all(&folder).map_err(|e| format!("The folder {} could not be made: {e}", folder.display()))?;
    db::open(&folder.join(FILE))
}

/// Remembers the folder. The note is written whole or not at all.
pub fn remember(home: &Path, folder: &Path) -> Res<()> {
    let failed = |e: std::io::Error| format!("The choice of folder could not be saved: {e}");
    if same(home, folder) {
        return match std::fs::remove_file(home.join(NOTE)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(failed(e)),
            _ => Ok(()),
        };
    }
    let draft = home.join("data-folder.new");
    std::fs::write(&draft, folder.display().to_string()).and_then(|()| std::fs::rename(&draft, home.join(NOTE))).map_err(failed)
}

fn same(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// The folder a person gave, made if it is not there and tried by writing to it.
fn usable(text: &str) -> Res<PathBuf> {
    let folder = PathBuf::from(text.trim().trim_matches('"'));
    if !folder.is_absolute() {
        return Err("Give the full path of a folder, such as D:\\FinStruct data".into());
    }
    let test = folder.join("finstruct-test.tmp");
    std::fs::create_dir_all(&folder)
        .and_then(|()| std::fs::write(&test, "x"))
        .and_then(|()| std::fs::remove_file(&test))
        .map_err(|e| format!("FinStruct cannot write to {}: {e}", folder.display()))?;
    Ok(folder)
}

pub fn holds_data(folder: &Path) -> bool {
    folder.join(FILE).exists()
}

/// Rows in every table and the last link of the audit chain.
fn contents(c: &Connection) -> rusqlite::Result<(Vec<(String, i64)>, Option<String>)> {
    let names: Vec<String> = c.prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let rows = names.into_iter().map(|n| c.query_row(&format!("SELECT count(*) FROM \"{n}\""), [], |r| r.get(0)).map(|k| (n, k))).collect::<Result<_, _>>()?;
    Ok((rows, c.query_row("SELECT max(id)||print FROM audit", [], |r| r.get(0))?))
}

/// Moves the data to another folder: a complete copy is made and compared first, then the program changes over.
/// The old file stays under another name, unless it was still empty. Returns the new folder.
pub fn move_to(app: &App, who: &str, text: &str) -> Res<String> {
    let home = app.home.as_deref().ok_or("The data folder cannot be changed here")?;
    let folder = usable(text)?;
    let from = chosen(home);
    if same(&from, &folder) {
        return Ok(folder.display().to_string());
    }
    if holds_data(&folder) {
        return Err(format!("{} already holds FinStruct data. Choose another folder", folder.display()));
    }
    let mut c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
    let (part, file) = (folder.join("finstruct.moving"), folder.join(FILE));
    let _ = std::fs::remove_file(&part);
    let undo = |e: String| {
        let _ = std::fs::remove_file(&part);
        let _ = std::fs::remove_file(&file);
        format!("The data was not moved, and nothing was changed: {e}")
    };
    let before = contents(&c).map_err(dberr)?;
    let key = db::key().ok_or("The key is not on this computer")?;
    db::copy_to(&c, &part, &key).map_err(|e| undo(e.to_string()))?;
    std::fs::rename(&part, &file).map_err(|e| undo(e.to_string()))?;
    let new = db::open(&file).map_err(undo)?;
    let sound: String = new.query_row("PRAGMA integrity_check", [], |r| r.get(0)).map_err(|e| undo(e.to_string()))?;
    if sound != "ok" || contents(&new).map_err(|e| undo(e.to_string()))? != before {
        drop(new);
        return Err(undo("the copy does not match the original".into()));
    }
    if let Err(e) = remember(home, &folder) {
        drop(new);
        return Err(undo(e));
    }
    let empty = before.0.iter().all(|(n, k)| n != "users" || *k == 0);
    drop(std::mem::replace(&mut *c, new));
    let old = from.join(FILE);
    if empty {
        let _ = std::fs::remove_file(old);
    } else {
        // Under its own name an earlier version of the program would open it and take new work into a stale copy.
        let _ = std::fs::rename(old, from.join(format!("finstruct moved {}.db", chrono::Local::now().format("%Y-%m-%d %H%M%S"))));
        db::audit(&c, who, None, "Settings: data folder", &format!("{} to {}", from.display(), folder.display())).map_err(dberr)?;
    }
    Ok(folder.display().to_string())
}

/// Before the first sign-in: works with data that is already in a folder, as after a new computer.
pub fn use_existing(app: &App, text: &str) -> Res<()> {
    let home = app.home.as_deref().ok_or("The data folder cannot be changed here")?;
    let folder = usable(text)?;
    if !holds_data(&folder) {
        return Err(format!("There is no FinStruct data in {}", folder.display()));
    }
    let mut c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
    if c.query_row("SELECT count(*) FROM users", [], |r| r.get::<_, i64>(0)).map_err(dberr)? > 0 {
        return Err("The two people are already set up".into());
    }
    let from = chosen(home);
    if same(&from, &folder) {
        return Ok(());
    }
    let new = db::open(&folder.join(FILE))?;
    remember(home, &folder)?;
    drop(std::mem::replace(&mut *c, new));
    let _ = std::fs::remove_file(from.join(FILE));
    Ok(())
}
