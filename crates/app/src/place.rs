//! Where the data lives: the usual folder, or one that a person chose.
use crate::db;
use crate::model::{dberr, Res};
use crate::web::App;
use rusqlite::Connection;
use std::io::Read;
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
    base().join("FinStruct 4")
}

/// The usual folder of version 3, which works beside this version. It is only read.
pub fn old_home() -> PathBuf {
    base().join("FinStruct")
}

fn base() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_else(|| ".".into())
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

/// The full path a person gave. Nothing is made.
fn given(text: &str) -> Res<PathBuf> {
    let folder = PathBuf::from(text.trim().trim_matches('"'));
    if !folder.is_absolute() {
        return Err("Give the full path of a folder, such as D:\\FinStruct data".into());
    }
    Ok(folder)
}

fn of_version_3(folder: &Path) -> bool {
    let old = old_home();
    same(folder, &old) || same(folder, &chosen(&old))
}

/// The folder a person gave, made if it is not there and tried by writing to it.
fn usable(text: &str) -> Res<PathBuf> {
    let folder = given(text)?;
    if of_version_3(&folder) {
        return Err(format!("Version 3 uses {}. Choose another folder", folder.display()));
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
pub fn contents(c: &Connection) -> rusqlite::Result<(Vec<(String, i64)>, Option<String>)> {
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

fn people(c: &Connection) -> Res<i64> {
    c.query_row("SELECT count(*) FROM users", [], |r| r.get(0)).map_err(dberr)
}

/// Opens the data in a folder and lets go of it. Fails for data that is not of this version or has no key here.
pub fn try_open(folder: &Path) -> Res<()> {
    if of_version_3(folder) {
        return Err(db::VERSION_3.into());
    }
    db::open(&folder.join(FILE)).map(drop)
}

/// Before the first sign-in: works with data that is already in a folder, as after a new computer.
pub fn use_existing(app: &App, text: &str) -> Res<()> {
    let home = app.home.as_deref().ok_or("The data folder cannot be changed here")?;
    let folder = given(text)?;
    if of_version_3(&folder) {
        return Err(db::VERSION_3.into());
    }
    if !holds_data(&folder) {
        return Err(format!("There is no FinStruct data in {}", folder.display()));
    }
    usable(text)?;
    let mut c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
    if people(&c)? > 0 {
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

/// Before the first sign-in: brings in a copy of version 3 data. Version 3 keeps its file as it is, byte for byte.
/// `from` is empty for the folder version 3 uses, `key` for its key on this computer, `to` for the folder in use now.
pub fn bring_copy(app: &App, from: &str, key: &str, to: &str) -> Res<()> {
    let home = app.home.as_deref().ok_or("The data folder cannot be changed here")?;
    let mut c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
    if people(&c)? > 0 {
        return Err("The two people are already set up. A copy comes in only at the first start".into());
    }
    let source = if from.trim().is_empty() { chosen(&old_home()) } else { given(from)? };
    let old = source.join(FILE);
    if !old.exists() {
        return Err(format!("There is no FinStruct data in {}. Choose the folder that version 3 shows in Settings", source.display()));
    }
    if db::is_plain(&old) {
        return Err("This data is from before version 3. Open it in version 3 once, close version 3 and try again".into());
    }
    // Opening it now would undo what was cut off, and so change the file. A journal that starts with a zero is spent:
    // version 3 leaves one behind when its window is closed.
    let mut first = [0u8];
    if std::fs::File::open(source.join(format!("{FILE}-journal"))).and_then(|mut f| f.read(&mut first)).is_ok() && first[0] != 0 {
        return Err("Version 3 is open, or it was cut off in its work. Open version 3 once, close it and try again".into());
    }
    let now = chosen(home);
    let folder = if to.trim().is_empty() { now.clone() } else { usable(to)? };
    if same(&source, &folder) {
        return Err("The copy needs a folder of its own. Choose another one under Where the data is kept".into());
    }
    let moves = !same(&now, &folder);
    if moves && holds_data(&folder) {
        return Err(format!("{} already holds FinStruct data. Choose another folder", folder.display()));
    }
    let typed: String = key.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    let key = if typed.is_empty() { crate::secrets::old_key().unwrap_or_default() } else { typed };
    if !db::valid(&key) {
        return Err("Enter the recovery key of version 3. It has 64 letters and digits, and version 3 shows it to the reviewer in Settings".into());
    }
    let own = db::key().ok_or("The key is not on this computer")?;
    let part = folder.join("finstruct.moving");
    let _ = std::fs::remove_file(&part);
    if let Err(e) = copy_version_3(&old, &key, &part, &own) {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    // The empty database of the first start gives way. Windows keeps an open file, so it is closed first.
    let undo = |c: &mut Connection, e: String| {
        let _ = std::fs::remove_file(&part);
        let _ = std::fs::remove_file(folder.join(FILE));
        if let Ok(empty) = db::open(&now.join(FILE)) {
            *c = empty;
        }
        format!("The copy was not brought in, and version 3 was not changed: {e}")
    };
    *c = Connection::open_in_memory().map_err(dberr)?;
    let done = if moves { Ok(()) } else { std::fs::remove_file(now.join(FILE)) };
    let new = done.and_then(|()| std::fs::rename(&part, folder.join(FILE))).map_err(|e| e.to_string()).and_then(|()| db::open(&folder.join(FILE)));
    let new = match new {
        Ok(new) => new,
        Err(e) => return Err(undo(&mut c, e)),
    };
    if let Err(e) = remember(home, &folder) {
        drop(new);
        return Err(undo(&mut c, e));
    }
    *c = new;
    if moves {
        let _ = std::fs::remove_file(now.join(FILE));
    }
    Ok(())
}

/// Writes the copy under this version's key, compares it with the original and gets it ready for this version.
fn copy_version_3(old: &Path, key: &str, part: &Path, own: &str) -> Res<()> {
    let failed = |e: rusqlite::Error| format!("The copy could not be made, and version 3 was not changed: {e}");
    let wrong = |e: rusqlite::Error| match e.sqlite_error_code() {
        _ if db::in_use(&e) => "Close version 3 first, then try again".into(),
        Some(rusqlite::ErrorCode::NotADatabase) => "This recovery key does not open the data of version 3. Nothing was brought in".into(),
        _ => failed(e),
    };
    let from = db::unlocks(old, key).map_err(wrong)?;
    // Held for the whole copy, so version 3 cannot be open or start meanwhile. Nothing is written to the file.
    from.execute_batch("PRAGMA locking_mode=EXCLUSIVE; BEGIN EXCLUSIVE; COMMIT;").map_err(wrong)?;
    if !db::is_version_3(&from) {
        return Err("This is not version 3 data. For data of this version choose Use data already in this folder".into());
    }
    if people(&from)? == 0 {
        return Err("Nobody is set up in this version 3 data, so there is nothing to bring in".into());
    }
    let before = contents(&from).map_err(failed)?;
    db::copy_to(&from, part, own).map_err(failed)?;
    let copy = db::unlocks(part, own).map_err(failed)?;
    let sound: String = copy.query_row("PRAGMA integrity_check", [], |r| r.get(0)).map_err(failed)?;
    if sound != "ok" || contents(&copy).map_err(failed)? != before {
        return Err("The copy does not match the original. Nothing was brought in".into());
    }
    let copy = db::prepare(copy)?;
    // Files and backups of the two versions must not meet in one folder.
    let mut office = crate::settings::get(&copy);
    office.backup_folder = String::new();
    let office = serde_json::to_string(&office).map_err(|e| e.to_string())?;
    copy.execute("UPDATE clients SET folder=''", [])
        .and_then(|_| db::set_setting(&copy, "office", &office))
        .and_then(|()| db::set_setting(&copy, "last_backup", ""))
        .and_then(|()| {
            let from = old.parent().unwrap_or(old).display();
            db::audit(&copy, "Setup", None, "Version 3 data brought in", &format!("A copy of {from}. The folders of the clients and of the backups are to be chosen again"))
        })
        .map_err(failed)
}
