//! The database and the audit chain.
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};

/// The first row says which program made the file. Version 3 has no such row; see `not_version_3`.
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
INSERT OR IGNORE INTO settings(key,value) VALUES('program','4');
CREATE TABLE IF NOT EXISTS users(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE, role TEXT NOT NULL CHECK(role IN('preparer','reviewer')), secret TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS clients(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE, cin TEXT NOT NULL DEFAULT '', entity TEXT NOT NULL, division TEXT NOT NULL DEFAULT '', lending INTEGER NOT NULL DEFAULT 0, sample INTEGER NOT NULL DEFAULT 0, ai INTEGER NOT NULL DEFAULT 0, blanks TEXT NOT NULL DEFAULT '', changed TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS years(id INTEGER PRIMARY KEY, client INTEGER NOT NULL REFERENCES clients(id), year_end INTEGER NOT NULL, unit TEXT NOT NULL, format TEXT NOT NULL DEFAULT 'DIV2', kept TEXT, source TEXT NOT NULL DEFAULT '', tb_notes TEXT NOT NULL DEFAULT '[]', tb_problem TEXT, submitted_by TEXT, submitted_at TEXT, locked_by TEXT, locked_at TEXT, fingerprint TEXT, changed TEXT NOT NULL, UNIQUE(client, year_end));
CREATE TABLE IF NOT EXISTS ledgers(id INTEGER PRIMARY KEY, year INTEGER NOT NULL REFERENCES years(id), pos INTEGER NOT NULL, name TEXT NOT NULL, grp TEXT, file_code TEXT, cy INTEGER NOT NULL, py INTEGER NOT NULL, code TEXT, category TEXT, flow TEXT, by_whom TEXT, at TEXT, proposal TEXT);
CREATE INDEX IF NOT EXISTS ledgers_year ON ledgers(year);
CREATE TABLE IF NOT EXISTS entries(id INTEGER PRIMARY KEY, year INTEGER NOT NULL REFERENCES years(id), no INTEGER NOT NULL, narration TEXT NOT NULL, lines TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN('draft','posted','rejected','waived','booked')), maker TEXT NOT NULL, checker TEXT, reason TEXT, kind TEXT NOT NULL DEFAULT 'books', working INTEGER, reverses INTEGER, reverse_next INTEGER NOT NULL DEFAULT 0, asked TEXT, UNIQUE(year, no));
CREATE TABLE IF NOT EXISTS reclass(id INTEGER PRIMARY KEY, year INTEGER NOT NULL REFERENCES years(id), description TEXT NOT NULL, from_line TEXT NOT NULL, to_line TEXT NOT NULL, amount INTEGER NOT NULL, reason TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS facts(year INTEGER NOT NULL REFERENCES years(id), key TEXT NOT NULL, value TEXT NOT NULL, by_whom TEXT NOT NULL, at TEXT NOT NULL, PRIMARY KEY(year, key));
CREATE TABLE IF NOT EXISTS rules(id INTEGER PRIMARY KEY, words TEXT NOT NULL, debit INTEGER NOT NULL, code TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN('offered','accepted','rejected')), by_whom TEXT, UNIQUE(words, debit, code));
CREATE TABLE IF NOT EXISTS runs(id INTEGER PRIMARY KEY, year INTEGER NOT NULL REFERENCES years(id), at TEXT NOT NULL, by_whom TEXT NOT NULL, record TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS reports(year INTEGER NOT NULL REFERENCES years(id), kind TEXT NOT NULL, source TEXT NOT NULL, at TEXT NOT NULL, rows TEXT NOT NULL, PRIMARY KEY(year, kind));
CREATE TABLE IF NOT EXISTS answers(year INTEGER NOT NULL REFERENCES years(id), key TEXT NOT NULL, value TEXT NOT NULL, by_whom TEXT NOT NULL, at TEXT NOT NULL, source TEXT NOT NULL, PRIMARY KEY(year, key));
CREATE TABLE IF NOT EXISTS signed(year INTEGER NOT NULL REFERENCES years(id), kind TEXT NOT NULL, by_whom TEXT NOT NULL, at TEXT NOT NULL, doc TEXT NOT NULL, PRIMARY KEY(year, kind));
CREATE TABLE IF NOT EXISTS quotes(id INTEGER PRIMARY KEY, year INTEGER NOT NULL REFERENCES years(id), note TEXT NOT NULL, entry TEXT NOT NULL, used INTEGER NOT NULL, copy TEXT NOT NULL, remark TEXT NOT NULL, by_whom TEXT NOT NULL, at TEXT NOT NULL, UNIQUE(year, note, entry));
CREATE TABLE IF NOT EXISTS comments(id INTEGER PRIMARY KEY, year INTEGER NOT NULL REFERENCES years(id), by_whom TEXT NOT NULL, at TEXT NOT NULL, text TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS ai_log(id INTEGER PRIMARY KEY, day TEXT NOT NULL, at TEXT NOT NULL, who TEXT NOT NULL, year INTEGER, model TEXT NOT NULL, sent TEXT NOT NULL, result TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS trials(test TEXT PRIMARY KEY, result TEXT NOT NULL CHECK(result IN('passed','failed')), note TEXT NOT NULL, by_whom TEXT NOT NULL, at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS workings(id INTEGER PRIMARY KEY, year INTEGER NOT NULL REFERENCES years(id), spec TEXT NOT NULL, version INTEGER NOT NULL DEFAULT 0, title TEXT NOT NULL, data TEXT NOT NULL, by_whom TEXT NOT NULL, at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS adj_types(id INTEGER PRIMARY KEY, code TEXT NOT NULL, version INTEGER NOT NULL, spec TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN('draft','sent','approved','rejected','retired')), maker TEXT NOT NULL, checker TEXT, reason TEXT, at TEXT NOT NULL, UNIQUE(code, version));
CREATE TABLE IF NOT EXISTS papers(id INTEGER PRIMARY KEY, year INTEGER NOT NULL REFERENCES years(id), of TEXT NOT NULL, name TEXT NOT NULL, data BLOB NOT NULL, print TEXT NOT NULL, by_whom TEXT NOT NULL, at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS policies(year INTEGER NOT NULL REFERENCES years(id), subject TEXT NOT NULL, title TEXT NOT NULL, text TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN('draft','accepted','returned')), maker TEXT NOT NULL, checker TEXT, reason TEXT, at TEXT NOT NULL, PRIMARY KEY(year, subject));
CREATE TABLE IF NOT EXISTS branches(id INTEGER PRIMARY KEY, year INTEGER NOT NULL REFERENCES years(id), name TEXT NOT NULL COLLATE NOCASE, state TEXT NOT NULL DEFAULT '', source TEXT NOT NULL DEFAULT '', rows TEXT NOT NULL DEFAULT '[]', at TEXT NOT NULL, UNIQUE(year, name));
CREATE TABLE IF NOT EXISTS pairs(id INTEGER PRIMARY KEY, year INTEGER NOT NULL REFERENCES years(id), kind TEXT NOT NULL CHECK(kind IN('balance','trade')), a INTEGER NOT NULL REFERENCES branches(id) ON DELETE CASCADE, a_ledger TEXT NOT NULL, b INTEGER NOT NULL REFERENCES branches(id) ON DELETE CASCADE, b_ledger TEXT NOT NULL, reason TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS ratios(id INTEGER PRIMARY KEY, client INTEGER REFERENCES clients(id), name TEXT NOT NULL, over TEXT NOT NULL, under TEXT NOT NULL, percent INTEGER NOT NULL DEFAULT 0, by_whom TEXT NOT NULL, at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS versions(year INTEGER NOT NULL REFERENCES years(id), what TEXT NOT NULL, no INTEGER NOT NULL, print TEXT NOT NULL, at TEXT NOT NULL, PRIMARY KEY(year, what, no));
CREATE TABLE IF NOT EXISTS report_formats(id INTEGER PRIMARY KEY, code TEXT NOT NULL, version INTEGER NOT NULL, kind TEXT NOT NULL CHECK(kind IN('auditor','board','notice')), client INTEGER REFERENCES clients(id), title TEXT NOT NULL, source TEXT NOT NULL, spec TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN('draft','sent','approved','returned')), maker TEXT NOT NULL, checker TEXT, reason TEXT, at TEXT NOT NULL, UNIQUE(code, version));
CREATE TABLE IF NOT EXISTS report_choice(year INTEGER NOT NULL REFERENCES years(id), kind TEXT NOT NULL, format INTEGER NOT NULL REFERENCES report_formats(id), by_whom TEXT NOT NULL, at TEXT NOT NULL, PRIMARY KEY(year, kind));
CREATE TABLE IF NOT EXISTS templates(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, has TEXT NOT NULL, file BLOB NOT NULL, by_whom TEXT NOT NULL, at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS prepared(year INTEGER PRIMARY KEY REFERENCES years(id), print TEXT NOT NULL, record TEXT NOT NULL, by_whom TEXT NOT NULL, at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS own_dates(id INTEGER PRIMARY KEY, client INTEGER REFERENCES clients(id), spec TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN('waiting','approved','returned')), maker TEXT NOT NULL, checker TEXT, reason TEXT, at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS lessons(id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, client INTEGER REFERENCES clients(id), cue TEXT NOT NULL, result TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN('asked','offered','approved','paused','rejected')), checker TEXT, reason TEXT, replay TEXT, since INTEGER NOT NULL DEFAULT 0, at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS lesson_uses(id INTEGER PRIMARY KEY AUTOINCREMENT, lesson INTEGER NOT NULL REFERENCES lessons(id) ON DELETE CASCADE, year INTEGER NOT NULL REFERENCES years(id), item TEXT NOT NULL, hit INTEGER NOT NULL, at TEXT NOT NULL, UNIQUE(lesson, year, item));
CREATE TABLE IF NOT EXISTS group_parts(id INTEGER PRIMARY KEY, year INTEGER NOT NULL REFERENCES years(id), of_client INTEGER, of_year INTEGER, data TEXT NOT NULL, rows TEXT NOT NULL DEFAULT '[]', at_rows TEXT NOT NULL DEFAULT '[]', print TEXT NOT NULL DEFAULT '', ok TEXT, by_whom TEXT NOT NULL, at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS group_items(id INTEGER PRIMARY KEY, year INTEGER NOT NULL REFERENCES years(id), kind TEXT NOT NULL CHECK(kind IN('pair','gain','out','answers')), data TEXT NOT NULL, by_whom TEXT NOT NULL, at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS audit(id INTEGER PRIMARY KEY, at TEXT NOT NULL, who TEXT NOT NULL, year INTEGER, action TEXT NOT NULL, detail TEXT NOT NULL, prev TEXT NOT NULL, print TEXT NOT NULL);
CREATE TRIGGER IF NOT EXISTS audit_no_update BEFORE UPDATE ON audit BEGIN SELECT RAISE(ABORT, 'The audit trail cannot be changed'); END;
CREATE TRIGGER IF NOT EXISTS audit_no_delete BEFORE DELETE ON audit BEGIN SELECT RAISE(ABORT, 'The audit trail cannot be changed'); END;
";

const KEY: &str = "database_key";
/// The key before the last change. Older backups and a change that was cut off still need it.
const KEY_BEFORE: &str = "database_key_before";

pub fn valid(key: &str) -> bool {
    key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The key of this Windows user, which the reviewer can see as the recovery key.
pub fn key() -> Option<String> {
    crate::secrets::get(KEY).filter(|k| valid(k))
}

pub fn key_before() -> Option<String> {
    crate::secrets::get(KEY_BEFORE).filter(|k| valid(k))
}

pub fn new_key() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(hex(&bytes))
}

/// This program never makes a write-ahead file. One that lies beside the database was put there, and reading it can
/// harm the program (RUSTSEC-2026-0459), so nothing is opened then. It is for a person to look at, not to delete.
fn planted(path: &std::path::Path) -> Option<String> {
    let mut wal = path.as_os_str().to_owned();
    wal.push("-wal");
    let wal = std::path::PathBuf::from(wal);
    wal.metadata().is_ok_and(|m| m.len() > 0).then(|| format!("{} was not made by FinStruct. Move it away, find out who put it there, then start again", wal.display()))
}

pub fn unlocks(path: &std::path::Path, key: &str) -> rusqlite::Result<Connection> {
    if let Some(e) = planted(path) {
        return Err(rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CANTOPEN), Some(e)));
    }
    let c = Connection::open(path)?;
    c.execute_batch(&format!("PRAGMA key = \"x'{key}'\";"))?;
    // A wrong key shows only when the first page is read.
    c.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0))?;
    Ok(c)
}

/// Version 3 goes on working with its own data, so its file is never changed here, only copied (`place::bring_copy`).
pub const VERSION_3: &str = "This data belongs to version 3, which still uses it. Choose Bring in a copy of version 3 data on the first screen";

pub fn is_version_3(c: &Connection) -> bool {
    let has = |sql: &str| c.prepare(sql).and_then(|mut q| q.exists([])).unwrap_or(false);
    has("SELECT 1 FROM sqlite_master WHERE name='users'") && !has("SELECT 1 FROM settings WHERE key='program'")
}

fn not_version_3(c: Connection) -> Result<Connection, String> {
    if is_version_3(&c) {
        return Err(VERSION_3.into());
    }
    Ok(c)
}

const OPEN_ALREADY: &str = "FinStruct is already open with this data, here or on another computer. Close it there first";

pub fn in_use(e: &rusqlite::Error) -> bool {
    matches!(e.sqlite_error_code(), Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked))
}

pub fn is_plain(path: &std::path::Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 16];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut head)).is_ok() && &head == b"SQLite format 3\0"
}

/// Opens the database, encrypted with AES-256 (SQLCipher). The key is made once and kept in Windows Credential
/// Manager, never beside the file. On another computer the key is read from `recovery-key.txt`, which is then removed.
pub fn open(path: &std::path::Path) -> Result<Connection, String> {
    let failed = |e: String| format!("The database {} could not be opened: {e}", path.display());
    let exists = path.metadata().is_ok_and(|m| m.len() > 0);
    let plain = exists && is_plain(path);
    if exists && !plain {
        if let Some(e) = planted(path) {
            return Err(failed(e));
        }
        let note = path.with_file_name("recovery-key.txt");
        let given = std::fs::read_to_string(&note).unwrap_or_default().trim().to_lowercase();
        match key().map(|k| unlocks(path, &k)) {
            Some(Ok(c)) => {
                if key().is_some_and(|k| k == given) {
                    forget(&note)?;
                }
                return prepare(not_version_3(c)?);
            }
            Some(Err(e)) if in_use(&e) => return Err(OPEN_ALREADY.into()),
            _ => {}
        }
        // A change of the key that was cut off is finished here.
        if let Some((k, old)) = key().zip(key_before()).filter(|(_, old)| unlocks(path, old).is_ok()) {
            encrypt(path, Some(&old), &k).map_err(|e| failed(e.to_string()))?;
            return prepare(unlocks(path, &k).map_err(|e| failed(e.to_string()))?);
        }
        if valid(&given) {
            let c = not_version_3(unlocks(path, &given).map_err(|_| failed("the key in recovery-key.txt does not belong to it".into()))?)?;
            crate::secrets::put(KEY, &given)?;
            forget(&note)?;
            return prepare(c);
        }
        if crate::secrets::old_key().filter(|k| valid(k)).is_some_and(|k| unlocks(path, &k).is_ok()) {
            return Err(VERSION_3.into());
        }
        return Err(failed(format!("its key is not on this computer. Save the recovery key as {}, then start FinStruct again", note.display())));
    }
    if plain {
        Connection::open(path).map_err(|e| failed(e.to_string())).and_then(not_version_3)?;
    }
    static MAKING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let making = MAKING.lock();
    let k = match key() {
        Some(k) => k,
        None => {
            let k = new_key().map_err(failed)?;
            crate::secrets::put(KEY, &k)?;
            k
        }
    };
    drop(making);
    if plain {
        encrypt(path, None, &k).map_err(|e| failed(e.to_string()))?;
    }
    prepare(unlocks(path, &k).map_err(|e| failed(e.to_string()))?)
}

/// Removes the file with the recovery key. Left there, it would open the data for anybody who finds it.
fn forget(note: &std::path::Path) -> Result<(), String> {
    match std::fs::remove_file(note) {
        Err(e) if note.exists() => Err(format!("The key was read, but {} could not be removed: {e}. Delete it yourself, then start FinStruct again", note.display())),
        _ => Ok(()),
    }
}

/// Changes the key of the open database, and returns the new one. Both keys are saved before the file is changed, so
/// a change that is cut off is finished at the next start.
pub fn change_key(c: &mut Connection) -> Result<String, String> {
    let path = c.path().filter(|p| !p.is_empty()).map(std::path::PathBuf::from).ok_or("The data is only in memory")?;
    let (old, new) = (key().ok_or("The key is not on this computer")?, new_key()?);
    crate::secrets::put(KEY_BEFORE, &old)?;
    crate::secrets::put(KEY, &new)?;
    // Windows does not replace an open file, so it is closed first.
    *c = Connection::open_in_memory().map_err(|e| e.to_string())?;
    let done = encrypt(&path, Some(&old), &new).map_err(|e| format!("The key was not changed: {e}"));
    if done.is_err() {
        crate::secrets::put(KEY, &old)?;
    }
    *c = open(&path)?;
    done.map(|()| new)
}

/// Writes a complete copy, encrypted with the key.
pub fn copy_to(c: &Connection, file: &std::path::Path, key: &str) -> rusqlite::Result<()> {
    c.execute("ATTACH DATABASE ?1 AS safe KEY ?2", params![file.to_string_lossy(), format!("x'{key}'")])?;
    let done = c.query_row("SELECT sqlcipher_export('safe')", [], |_| Ok(()));
    c.execute_batch("DETACH DATABASE safe")?;
    done
}

/// Encrypts a plain database of an earlier version, or one under another key. The file is replaced only after the copy
/// is complete.
fn encrypt(path: &std::path::Path, from: Option<&str>, key: &str) -> Result<(), Box<dyn std::error::Error>> {
    let copy = path.with_extension("encrypting");
    let _ = std::fs::remove_file(&copy);
    let rows = crate::place::contents;
    let before = {
        let c = from.map_or_else(|| Connection::open(path), |k| unlocks(path, k))?;
        copy_to(&c, &copy, key)?;
        rows(&c)?
    };
    let new = unlocks(&copy, key)?;
    let sound: String = new.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if sound != "ok" || rows(&new)? != before {
        return Err("the encrypted copy is not complete".into());
    }
    drop(new);
    for old in ["db-wal", "db-shm"] {
        let _ = std::fs::remove_file(path.with_extension(old));
    }
    std::fs::rename(&copy, path)?;
    Ok(())
}

/// One program at a time holds the file, and no side files are kept, so the folder may be on a network drive.
pub fn prepare(c: Connection) -> Result<Connection, String> {
    c.execute_batch("PRAGMA locking_mode=EXCLUSIVE; PRAGMA journal_mode=DELETE; PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;")
        .and_then(|_| c.execute_batch(SCHEMA))
        .and_then(|_| {
            // Databases made by earlier versions.
            for (table, column, sql) in [
                ("years", "format", "ALTER TABLE years ADD COLUMN format TEXT NOT NULL DEFAULT 'DIV2'; UPDATE years SET format='IA118' WHERE year_end>=2028;"),
                ("years", "kept", "ALTER TABLE years ADD COLUMN kept TEXT;"),
                ("clients", "ai", "ALTER TABLE clients ADD COLUMN ai INTEGER NOT NULL DEFAULT 0;"),
                ("clients", "blanks", "ALTER TABLE clients ADD COLUMN blanks TEXT NOT NULL DEFAULT '';"),
                ("clients", "folder", "ALTER TABLE clients ADD COLUMN folder TEXT NOT NULL DEFAULT '';"),
                ("clients", "layout", "ALTER TABLE clients ADD COLUMN layout TEXT;"),
                ("clients", "print_ratios", "ALTER TABLE clients ADD COLUMN print_ratios TEXT NOT NULL DEFAULT '' CHECK(print_ratios IN('','yes','no'));"),
                ("years", "rolled", "ALTER TABLE years ADD COLUMN rolled INTEGER; ALTER TABLE years ADD COLUMN awaiting INTEGER NOT NULL DEFAULT 0;"),
                ("years", "branch", "ALTER TABLE years ADD COLUMN branch TEXT NOT NULL DEFAULT '';"),
                (
                    "ledgers",
                    "open",
                    "ALTER TABLE ledgers ADD COLUMN open INTEGER; ALTER TABLE ledgers ADD COLUMN dr INTEGER; ALTER TABLE ledgers ADD COLUMN cr INTEGER; \
                     ALTER TABLE ledgers ADD COLUMN adj_dr INTEGER NOT NULL DEFAULT 0; ALTER TABLE ledgers ADD COLUMN adj_cr INTEGER NOT NULL DEFAULT 0; \
                     ALTER TABLE ledgers ADD COLUMN hint TEXT NOT NULL DEFAULT '{}'; ALTER TABLE ledgers ADD COLUMN file_flow TEXT;",
                ),
                // A line of a client that was erased keeps its place in the chain without its words. Nothing else can change.
                (
                    "audit",
                    "erased",
                    "ALTER TABLE audit ADD COLUMN erased INTEGER NOT NULL DEFAULT 0; DROP TRIGGER audit_no_update; \
                     CREATE TRIGGER audit_no_update BEFORE UPDATE ON audit WHEN NOT (OLD.erased=0 AND NEW.erased=1 AND NEW.detail='' AND NEW.id=OLD.id AND NEW.at=OLD.at \
                     AND NEW.who=OLD.who AND NEW.year IS OLD.year AND NEW.action=OLD.action AND NEW.prev=OLD.prev AND NEW.print=OLD.print) \
                     BEGIN SELECT RAISE(ABORT, 'The audit trail cannot be changed'); END;",
                ),
                // A check on a column cannot be widened, so the table is made again with its rows.
                (
                    "entries",
                    "kind",
                    "ALTER TABLE entries RENAME TO entries_before; \
                     CREATE TABLE entries(id INTEGER PRIMARY KEY, year INTEGER NOT NULL REFERENCES years(id), no INTEGER NOT NULL, narration TEXT NOT NULL, lines TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN('draft','posted','rejected','waived','booked')), maker TEXT NOT NULL, checker TEXT, reason TEXT, kind TEXT NOT NULL DEFAULT 'books', working INTEGER, reverses INTEGER, reverse_next INTEGER NOT NULL DEFAULT 0, asked TEXT, UNIQUE(year, no)); \
                     INSERT INTO entries(id,year,no,narration,lines,status,maker,checker,reason) SELECT id,year,no,narration,lines,status,maker,checker,reason FROM entries_before; \
                     DROP TABLE entries_before;",
                ),
                // A group is a client of its own; a foreign entity is a client that only gives a reporting pack.
                ("clients", "group_of", "ALTER TABLE clients ADD COLUMN group_of INTEGER; ALTER TABLE clients ADD COLUMN pack TEXT NOT NULL DEFAULT '';"),
                ("entries", "step", "ALTER TABLE entries ADD COLUMN step TEXT;"),
            ] {
                if !c.prepare("SELECT 1 FROM pragma_table_info(?1) WHERE name=?2")?.exists([table, column])? {
                    c.execute_batch(sql)?;
                }
            }
            Ok(())
        })
        .map_err(|e| if in_use(&e) { OPEN_ALREADY.into() } else { format!("The database could not be prepared: {e}") })?;
    // Rules of version 4.0 become lessons, all or none.
    let done = c.unchecked_transaction().map_err(|e| e.to_string())?;
    crate::learn::bring_over(&done)?;
    done.commit().map_err(|e| e.to_string())?;
    Ok(c)
}

/// The March in which the financial year of today ends, or the one just over while its accounts are being made.
pub fn this_year_end() -> i32 {
    use chrono::Datelike;
    let t = chrono::Local::now();
    t.year() - i32::from(t.month() < 4)
}

pub fn now() -> String {
    chrono::Local::now().format("%d-%m-%Y %H:%M:%S").to_string()
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn print(prev: &str, at: &str, who: &str, year: Option<i64>, action: &str, detail: &str) -> String {
    let mut h = Sha256::new();
    for part in [prev, at, who, &year.map(|y| y.to_string()).unwrap_or_default(), action, detail] {
        h.update((part.len() as u64).to_le_bytes());
        h.update(part.as_bytes());
    }
    hex(&h.finalize())
}

pub fn audit(c: &Connection, who: &str, year: Option<i64>, action: &str, detail: &str) -> rusqlite::Result<()> {
    let prev: String = c.query_row("SELECT print FROM audit ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).optional()?.unwrap_or_default();
    let at = now();
    c.execute(
        "INSERT INTO audit(at,who,year,action,detail,prev,print) VALUES(?1,?2,?3,?4,?5,?6,?7)",
        params![at, who, year, action, detail, prev, print(&prev, &at, who, year, action, detail)],
    )?;
    Ok(())
}

pub const ERASED: &str = "Client erased";

/// The number and the fingerprint of the last line.
pub fn last_line(c: &Connection) -> rusqlite::Result<(i64, String)> {
    c.query_row("SELECT id,print FROM audit ORDER BY id DESC LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?)))
}

/// The first row that does not follow from the one before it, if any. Of an emptied line only the link can be checked,
/// so the lines "Client erased" have to account for the number of them.
pub fn audit_break(c: &Connection) -> rusqlite::Result<Option<i64>> {
    // A backup of an earlier version has no such column.
    let has = c.prepare("SELECT 1 FROM pragma_table_info('audit') WHERE name='erased'")?.exists([])?;
    let mut q = c.prepare(&format!("SELECT id,at,who,year,action,detail,prev,print,{} FROM audit ORDER BY id", if has { "erased" } else { "0" }))?;
    let (mut emptied, mut told, mut first) = (0, 0, None);
    let mut rows = q.query([])?;
    let mut last = String::new();
    while let Some(r) = rows.next()? {
        let (id, prev, own): (i64, String, String) = (r.get(0)?, r.get(6)?, r.get(7)?);
        let s = |i| r.get::<_, String>(i);
        let (action, detail, gone) = (s(4)?, s(5)?, r.get::<_, bool>(8)?);
        if prev != last || (!gone && own != print(&prev, &s(1)?, &s(2)?, r.get(3)?, &action, &detail)) || (gone && !detail.is_empty()) {
            return Ok(Some(id));
        }
        if gone {
            emptied += 1;
            first = first.or(Some(id));
        } else if action == ERASED {
            // "Client no. 7, 214 lines emptied"
            told += detail.split(' ').nth(3).and_then(|n| n.parse::<i64>().ok()).unwrap_or(0);
        }
        last = own;
    }
    Ok(first.filter(|_| emptied != told))
}

pub fn setting(c: &Connection, key: &str) -> String {
    c.query_row("SELECT value FROM settings WHERE key=?1", [key], |r| r.get(0)).unwrap_or_default()
}

pub fn set_setting(c: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    c.execute("INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", [key, value]).map(|_| ())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_recovery_key_that_stays_beside_the_data_is_an_error() {
        // A folder of that name cannot be removed as a file, like a file that Windows holds on to.
        let note = std::env::temp_dir().join(format!("finstruct-note-{}", std::process::id()));
        std::fs::create_dir_all(&note).unwrap();
        assert!(super::forget(&note).unwrap_err().contains("Delete it yourself"));
        std::fs::remove_dir(&note).unwrap();
        std::fs::write(&note, "x").unwrap();
        assert!(super::forget(&note).is_ok() && !note.exists() && super::forget(&note).is_ok());
    }
}
