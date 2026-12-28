//! Erasing a client: the duty to delete personal data when its purpose has ended (DPDP Act 2023, s.8(7)), held back by
//! the years for which an office keeps its papers.
use crate::db::{self, audit};
use crate::model::{self, dberr, Res};
use crate::{files, settings};
use chrono::{Months, NaiveDate, NaiveDateTime};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

/// Every table that can hold a client's data, and the column that says whose it is. A test fails when a table with
/// such a column is not here.
pub const TABLES: &[(&str, &str)] = &[
    ("ledgers", "year"),
    ("entries", "year"),
    ("reclass", "year"),
    ("facts", "year"),
    ("runs", "year"),
    ("reports", "year"),
    ("answers", "year"),
    ("signed", "year"),
    ("quotes", "year"),
    ("comments", "year"),
    ("ai_log", "year"),
    ("workings", "year"),
    ("papers", "year"),
    ("policies", "year"),
    ("pairs", "year"),
    ("branches", "year"),
    ("versions", "year"),
    ("report_choice", "year"),
    ("prepared", "year"),
    ("own_dates", "client"),
    ("lesson_uses", "year"),
    ("lessons", "client"),
    ("group_parts", "year"),
    ("group_items", "year"),
    ("ratios", "client"),
    ("report_formats", "client"),
    ("years", "client"),
    ("clients", "id"),
];

/// Tables with a column for a client or a year, by name or by reference, that `TABLES` does not know. The audit trail
/// is emptied line by line instead.
pub fn not_listed(c: &Connection) -> rusqlite::Result<Vec<String>> {
    c.prepare(
        "SELECT name FROM sqlite_master t WHERE type='table' AND name<>'audit' AND (EXISTS(SELECT 1 FROM pragma_table_info(t.name) WHERE name IN('year','client')) \
         OR EXISTS(SELECT 1 FROM pragma_foreign_key_list(t.name) WHERE \"table\" IN('years','clients'))) ORDER BY name",
    )?
    .query_map([], |r| r.get::<_, String>(0))?
    .filter(|t| t.as_ref().map_or(true, |t| !TABLES.iter().any(|x| x.0 == t)))
    .collect()
}

fn column<T: rusqlite::types::FromSql>(c: &Connection, sql: &str, client: i64) -> Res<Vec<T>> {
    c.prepare(sql).and_then(|mut q| q.query_map([client], |r| r.get(0))?.collect()).map_err(dberr)
}

/// The first day on which a client may be erased, and the years it is kept for: those of the office once a year was
/// signed, one year otherwise. They run from the last work on any of its years.
pub fn free_from(c: &Connection, client: i64) -> Res<(NaiveDate, u32)> {
    const MINE: &str = "(SELECT id FROM years WHERE client=?1)";
    let ever: bool = c
        .query_row(
            &format!("SELECT EXISTS(SELECT 1 FROM years WHERE client=?1 AND locked_by IS NOT NULL) OR EXISTS(SELECT 1 FROM audit WHERE year IN {MINE} AND erased=0 AND action='Year signed and locked')"),
            [client],
            |r| r.get(0),
        )
        .map_err(dberr)?;
    let mut work: Vec<Option<String>> = column(
        c,
        &format!("SELECT changed FROM years WHERE client=?1 UNION ALL SELECT locked_at FROM years WHERE client=?1 UNION ALL SELECT at FROM signed WHERE year IN {MINE}"),
        client,
    )?;
    if work.is_empty() {
        work = column(c, "SELECT changed FROM clients WHERE id=?1", client)?;
    }
    // A date that cannot be read counts as today, so that a doubt never erases anything.
    let today = chrono::Local::now().date_naive();
    let last = work.iter().flatten().map(|t| NaiveDateTime::parse_from_str(t, "%d-%m-%Y %H:%M:%S").map_or(today, |d| d.date())).max().unwrap_or(today);
    // Nothing in the practice office is anybody's paper, so it can be erased at once.
    if crate::people::is_practice(c) {
        return Ok((NaiveDate::MIN, 0));
    }
    let years = if ever { settings::get(c).retention.max(1) } else { 1 };
    Ok((last.checked_add_months(Months::new(12 * years)).unwrap_or(NaiveDate::MAX), years))
}

/// Deletes everything about one client and empties its lines of the audit trail, which keep their place in the chain.
/// Returns its years, and what still holds it outside this database. A person deletes that.
pub fn client(c: &Connection, who: &str, b: &Value) -> Res<(Vec<i64>, Value)> {
    let id = b["client"].as_i64().ok_or("Choose a client")?;
    let x = model::clients(c)?.into_iter().find(|x| x.id == id).ok_or("This client does not exist")?;
    if b["name"].as_str().map(str::trim) != Some(&x.name) {
        return Err("Type the client's name exactly as it stands on C1".into());
    }
    let groups: Vec<String> = column(c, "SELECT DISTINCT g.name FROM group_parts p JOIN years y ON y.id=p.year JOIN clients g ON g.id=y.client WHERE p.of_client=?1", id)?;
    if !groups.is_empty() {
        return Err(format!("This client is part of {}. Erase the group first", groups.join(", ")));
    }
    let reason = b["reason"].as_str().unwrap_or("").trim();
    if reason.is_empty() || reason.chars().count() > 500 {
        return Err("A reason is needed, in up to 500 characters".into());
    }
    if reason.to_lowercase().contains(&x.name.to_lowercase()) {
        return Err("Write the reason without the client's name. It stays in the audit trail".into());
    }
    let (day, kept) = free_from(c, id)?;
    if chrono::Local::now().date_naive() < day {
        return Err(format!(
            "This client is kept until {}: {kept} {} from the last work on it. The office sets the period for signed clients on S1, Data protection",
            day.format("%d-%m-%Y"),
            if kept == 1 { "year" } else { "years" }
        ));
    }
    let folder = files::of(c, &x).filter(|f| f.exists()).map(|f| f.display().to_string());
    let years: Vec<i64> = column(c, "SELECT id FROM years WHERE client=?1", id)?;

    // Lines that belong to no year carry the client's number since version 4.1. Those of version 4.0 begin with its
    // name, or with one that it had when a year was opened.
    let mut names: Vec<String> = column(c, "SELECT detail FROM audit WHERE action='Year opened' AND erased=0 AND year IN (SELECT id FROM years WHERE client=?1)", id)?;
    names.iter_mut().for_each(|d| d.truncate(d.find(", year ended").unwrap_or(0)));
    names.retain(|n| !n.is_empty());
    names.push(x.name.clone());
    let saved: Vec<(i64, String)> = c
        .prepare("SELECT id,detail FROM audit WHERE action='Client saved' AND erased=0")
        .and_then(|mut q| q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
        .map_err(dberr)?;
    let own = |d: &str| match d.rsplit_once(", client no. ") {
        Some((_, n)) => n == id.to_string(),
        None => names.iter().any(|n| d.strip_prefix(n.as_str()).and_then(|r| r.strip_prefix(", ")).is_some_and(|r| model::ENTITIES.iter().any(|e| r.starts_with(e)))),
    };
    let mut lines = c.execute("UPDATE audit SET erased=1,detail='' WHERE erased=0 AND year IN (SELECT id FROM years WHERE client=?1)", [id]).map_err(dberr)?;
    for (line, _) in saved.iter().filter(|(_, d)| own(d)) {
        lines += c.execute("UPDATE audit SET erased=1,detail='' WHERE id=?1", [line]).map_err(dberr)?;
    }

    // The tables point at each other, so the references are looked at once, when everything is saved.
    c.execute_batch("PRAGMA defer_foreign_keys=ON").map_err(dberr)?;
    for (table, column) in TABLES {
        let of = if *column == "year" { "year IN (SELECT id FROM years WHERE client=?1)".to_string() } else { format!("{column}=?1") };
        c.execute(&format!("DELETE FROM {table} WHERE {of}"), [id]).map_err(dberr)?;
    }
    c.execute("DELETE FROM settings WHERE key LIKE ?1", params![format!("look.{id}.%")]).map_err(dberr)?;
    // `db::audit_break` counts with this number.
    audit(c, who, None, db::ERASED, &format!("Client no. {id}, {lines} lines emptied. Reason: {reason}")).map_err(dberr)?;
    let backups = holding(c, id, &x.name);
    Ok((years, json!({"folder": folder, "backups": backups})))
}

/// The copies of the database that still hold the client, and those that do not open and so may hold it.
fn holding(c: &Connection, id: i64, name: &str) -> Vec<String> {
    let moved = c.path().and_then(|p| std::fs::read_dir(std::path::Path::new(p).parent()?).ok()).into_iter().flatten().flatten().map(|f| f.path());
    let moved = moved.filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("finstruct moved ")));
    settings::backups(c)
        .into_iter()
        .chain(moved)
        .filter(|p| {
            let there = |b: Connection| b.prepare("SELECT 1 FROM clients WHERE id=?1 OR name=?2").and_then(|mut q| q.exists(params![id, name])).unwrap_or(true);
            settings::unlock_backup(p).is_none_or(there)
        })
        .map(|p| p.display().to_string())
        .collect()
}
