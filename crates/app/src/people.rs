//! The two people of an office, their passwords, and the practice office.
//!
//! The practice office is a second database with sign-ins that are printed on the screen, so that anybody can try
//! FinStruct. It never holds the office's own clients, and it reaches no key, connector or outside service.
use crate::db::{self, audit};
use crate::model::{dberr, Res};
use crate::samples;
use crate::web::App;
use argon2::password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::sync::PoisonError;

/// Name, role and password in the practice office. Everybody can read them, so they protect nothing.
pub const PRACTICE: [(&str, &str, &str); 2] = [("Preparer", "preparer", "Prepare@2026"), ("Reviewer", "reviewer", "Review@2026")];
const FOLDER: &str = "practice office";

pub fn published(password: &str) -> bool {
    PRACTICE.iter().any(|p| p.2 == password)
}

fn seal(password: &str) -> Res<String> {
    Argon2::default().hash_password(password.as_bytes(), &SaltString::generate(&mut OsRng)).map(|h| h.to_string()).map_err(|e| e.to_string())
}

/// The one-way hash of a password that a person chose.
pub fn hash(password: &str) -> Res<String> {
    if password.chars().count() < 10 {
        return Err("A password needs at least 10 characters".into());
    }
    if published(password) {
        return Err("That password belongs to the practice office and everybody can read it. Choose another".into());
    }
    seal(password)
}

pub fn matches(password: &str, secret: &str) -> bool {
    PasswordHash::new(secret).is_ok_and(|h| Argon2::default().verify_password(password.as_bytes(), &h).is_ok())
}

pub fn list(c: &Connection) -> rusqlite::Result<Vec<Value>> {
    c.prepare("SELECT name,role FROM users ORDER BY role")?.query_map([], |r| Ok(json!({"name": r.get::<_, String>(0)?, "role": r.get::<_, String>(1)?})))?.collect()
}

/// Adds the preparer and the reviewer, given as name and hash.
pub fn add(c: &Connection, p: &(String, String), r: &(String, String)) -> rusqlite::Result<()> {
    c.execute("INSERT INTO users(name,role,secret) VALUES(?1,'preparer',?2),(?3,'reviewer',?4)", params![p.0, p.1, r.0, r.1])?;
    audit(c, "Setup", None, "People added", &format!("{} as preparer, {} as reviewer", p.0, r.0))
}

/// Saves a new password with its line in the audit trail.
pub fn save(c: &mut Connection, id: i64, who: &str, secret: &str, how: &str) -> Res<()> {
    let tx = c.transaction().map_err(dberr)?;
    tx.execute("UPDATE users SET secret=?1 WHERE id=?2", params![secret, id]).and_then(|_| audit(&tx, who, None, "Password changed", how)).map_err(dberr)?;
    tx.commit().map_err(dberr)
}

/// Compares the whole of both keys, so the time taken says nothing about where they differ.
pub fn is_recovery_key(given: &str) -> bool {
    let given: String = given.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    db::key().is_some_and(|k| k.len() == given.len() && k.bytes().zip(given.bytes()).fold(0, |d, (a, b)| d | (a.to_ascii_lowercase() ^ b)) == 0)
}

/// What needs the office's own keys or brings in client data is not for an office that everybody can enter.
pub fn refused_in_practice(action: &str) -> bool {
    matches!(
        action,
        "recovery_key"
            | "key_change"
            | "ai_key"
            | "ai_key_drop"
            | "ai_test"
            | "ai_suggest"
            | "tally_companies"
            | "tally_tb"
            | "zoho_connect"
            | "zoho_forget"
            | "zoho_orgs"
            | "zoho_tb"
            | "zoho_reports"
            | "dates_look"
    )
}

/// What hands out or replaces the key asks for the password again, so an unattended screen is not enough.
pub fn asks_password(action: &str) -> bool {
    matches!(action, "recovery_key" | "key_change")
}

/// Whether this database is that of the practice office.
pub fn is_practice(c: &Connection) -> bool {
    c.path().and_then(|p| std::path::Path::new(p).parent()?.file_name().map(|n| n == FOLDER)).unwrap_or(false)
}

/// Changes over to the practice office, or back. The own office's database stays open and untouched meanwhile.
pub fn practise(app: &App, on: bool) -> Res<()> {
    let home = app.home.as_deref().ok_or("The practice office is not available here")?;
    let mut c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
    let mut own = app.own.lock().unwrap_or_else(PoisonError::into_inner);
    if on == own.is_some() {
        return Ok(());
    }
    if let Some(back) = own.take() {
        *c = back;
    } else {
        let folder = home.join(FOLDER);
        std::fs::create_dir_all(&folder).map_err(|e| format!("The practice office could not be made: {e}"))?;
        let mut new = db::open(&folder.join("finstruct.db"))?;
        if new.query_row("SELECT count(*)=0 FROM users", [], |r| r.get(0)).map_err(dberr)? {
            let person = |i: usize| -> Res<(String, String)> { Ok((PRACTICE[i].0.into(), seal(PRACTICE[i].2)?)) };
            add(&new, &person(0)?, &person(1)?).map_err(dberr)?;
        }
        samples::practice(&mut new)?;
        *own = Some(std::mem::replace(&mut *c, new));
    }
    app.forget_all();
    Ok(())
}

/// Gives the data a new key and returns it. The practice office lies under the same key, so it follows.
pub fn change_key(app: &App, who: &str) -> Res<String> {
    let mut c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
    let new = db::change_key(&mut c)?;
    audit(&c, who, None, "Encryption key changed", "Backups made before it open only with the key of their time").map_err(dberr)?;
    if let Some(file) = app.home.as_ref().map(|h| h.join(FOLDER).join("finstruct.db")).filter(|f| f.exists()) {
        // Opening it finishes its change of key. If that fails now, it is done when somebody opens the practice office.
        let _ = db::open(&file);
    }
    Ok(new)
}
