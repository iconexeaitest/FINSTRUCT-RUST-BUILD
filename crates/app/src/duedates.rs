//! Due dates that the office enters itself, and the agent that looks for changed ones. The preparer enters, the reviewer
//! approves, and the row of the program stays beside it. A date reminds and warns; it stops nothing.
use crate::actions::User;
use crate::db::{audit, now};
use crate::model::{dberr, Res, ENTITIES};
use crate::settings::Settings;
use finstruct_connect::pages;
use finstruct_reports::{date, dates};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

/// The office's own dates that can apply to one client.
pub fn of(c: &Connection, client: i64) -> Res<Vec<dates::Own>> {
    c.prepare("SELECT id,client IS NULL,spec,status,maker,checker,reason,at FROM own_dates WHERE client IS NULL OR client=?1 ORDER BY id")
        .and_then(|mut q| {
            q.query_map([client], |r| {
                let spec: String = r.get(2)?;
                Ok(dates::Own {
                    id: r.get(0)?,
                    office: r.get(1)?,
                    status: r.get(3)?,
                    maker: r.get(4)?,
                    checker: r.get(5)?,
                    reason: r.get(6)?,
                    at: r.get(7)?,
                    ..serde_json::from_str(&spec).unwrap_or_default()
                })
            })?
            .collect()
        })
        .map_err(dberr)
}

fn words(b: &Value, key: &str, what: &str, max: usize, needed: bool) -> Res<String> {
    let t = b[key].as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
    if needed && t.is_empty() {
        return Err(format!("{what} is needed"));
    }
    if t.chars().count() > max {
        return Err(format!("{what} is longer than {max} characters"));
    }
    Ok(t)
}

fn iso(t: &str) -> Option<String> {
    date(t).map(|(y, m, d)| format!("{y:04}-{m:02}-{d:02}"))
}
fn day(iso: &str) -> String {
    iso.split('-').rev().collect::<Vec<_>>().join("-")
}

/// Checks what a person typed. Nothing is filled in for them.
fn read(b: &Value) -> Res<dates::Own> {
    let row = b["of"].as_str().unwrap_or("");
    let listed = dates::all().rows.iter().find(|r| r.id == row);
    if listed.is_none() && !row.is_empty() {
        return Err("That date is not in the list".into());
    }
    let mut o = dates::Own {
        office: b["office"].as_bool().unwrap_or(false),
        of: row.into(),
        what: listed.map_or_else(|| words(b, "what", "What is due", 200, true), |r| Ok(r.what.clone()))?,
        law: listed.map_or_else(|| words(b, "law", "The law or the reason", 200, true), |r| Ok(r.law.clone()))?,
        how: if listed.is_some() { "date" } else { b["how"].as_str().unwrap_or("date") }.into(),
        fee_only: listed.is_some() && b["fee_only"].as_bool().unwrap_or(false),
        source: words(b, "source", "The source, such as the number of the circular,", 300, true)?,
        url: words(b, "url", "The link", 500, false)?,
        ..Default::default()
    };
    if !o.url.is_empty() && (!o.url.starts_with("https://") || o.url.contains([' ', '"', '<', '>'])) {
        return Err("A link starts with https://".into());
    }
    let count = || b["count"].as_str().and_then(|n| n.trim().parse::<u32>().ok()).or(b["count"].as_u64().and_then(|n| n.try_into().ok()));
    match o.how.as_str() {
        "date" => {
            let end: i32 = b["year_end"].as_i64().and_then(|y| y.try_into().ok()).filter(|y| (2000..2100).contains(y)).ok_or("Choose the year end")?;
            o.year_end = end;
            o.date = iso(b["date"].as_str().unwrap_or("")).ok_or("Enter the date as dd-mm-yyyy")?;
            if o.date <= format!("{end}-03-31") || o.date > format!("{}-03-31", end + 3) {
                return Err(format!("The date is not within three years after the year end 31-03-{end}"));
            }
        }
        "yearly" => {
            // A leap year is taken, so that 29 February can be entered. It falls on the 28th in other years.
            let (_, m, d) = date(&format!("{}-2028", b["day"].as_str().unwrap_or("").trim().replace(['.', '/'], "-"))).ok_or("Enter the day of the year as dd-mm")?;
            o.day = Some((m, d));
        }
        "close" => o.count = count().filter(|n| (1..=36).contains(n)).ok_or("Enter the months after the year end, 1 to 36")?,
        "agm" => o.count = count().filter(|n| (1..=365).contains(n)).ok_or("Enter the days after the meeting, 1 to 365")?,
        _ => return Err("Choose how the day is worked out".into()),
    }
    if o.office && listed.is_none() {
        o.entities = serde_json::from_value(b["entities"].clone()).unwrap_or_default();
        if o.entities.is_empty() || o.entities.iter().any(|e| !ENTITIES.contains(&e.as_str())) {
            return Err("Choose the kinds of client it is for".into());
        }
    }
    Ok(o)
}

fn said(o: &dates::Own) -> String {
    let when = match o.how.as_str() {
        "yearly" => o.day.map(|(m, d)| format!("{d:02}-{m:02} of every year")).unwrap_or_default(),
        "close" => format!("{} months after the year end", o.count),
        "agm" => format!("{} days after the meeting", o.count),
        _ => format!("{} for the year ended 31-03-{}{}", day(&o.date), o.year_end, if o.fee_only { ", additional fee only" } else { "" }),
    };
    format!("{}: {when}. {}", o.what, o.source)
}

pub fn act(c: &Connection, u: &User, action: &str, b: &Value, out: Option<Value>) -> Res<Value> {
    // A date of one client goes on record with the open year, so that it leaves with the client.
    let year = b["year"].as_i64();
    let client: Option<i64> = match year {
        Some(y) => c.query_row("SELECT client FROM years WHERE id=?1", [y], |r| r.get(0)).optional().map_err(dberr)?,
        None => None,
    };
    let log = |office: bool, what: &str, detail: &str| audit(c, &u.name, year.filter(|_| !office), what, detail).map_err(dberr);
    match action {
        "date_save" => {
            let o = read(b)?;
            let client = if o.office { None } else { Some(client.ok_or("Open a client year first")?) };
            c.execute(
                "INSERT INTO own_dates(client,spec,status,maker,at) VALUES(?1,?2,'waiting',?3,?4)",
                params![client, json!({"of": o.of, "year_end": o.year_end, "entities": o.entities, "what": o.what, "law": o.law, "how": o.how, "date": o.date, "day": o.day, "count": o.count, "fee_only": o.fee_only, "source": o.source, "url": o.url}).to_string(), u.name, now()],
            )
            .map_err(dberr)?;
            let id = c.last_insert_rowid();
            log(o.office, "Due date entered", &format!("No. {id}. {}", said(&o)))?;
            Ok(json!({"id": id}))
        }
        "date_approve" | "date_drop" => {
            let id = b["id"].as_i64().unwrap_or(0);
            let o = of(c, client.unwrap_or(0))?.into_iter().find(|o| o.id == id).ok_or("That date is not in the list")?;
            if action == "date_drop" {
                if o.status == "approved" && u.role != "reviewer" {
                    return Err("The reviewer approved this date, so only the reviewer can take it back".into());
                }
                c.execute("DELETE FROM own_dates WHERE id=?1", [id]).map_err(dberr)?;
                log(o.office, "Due date taken back", &format!("No. {id}. {}", said(&o)))?;
                return Ok(json!({}));
            }
            if o.status != "waiting" {
                return Err("This date does not wait for the reviewer".into());
            }
            if o.maker == u.name {
                return Err("The person who entered a date cannot approve it".into());
            }
            let ok = b["accept"].as_bool().unwrap_or(false);
            let reason = words(b, "reason", "A reason", 500, !ok)?;
            c.execute("UPDATE own_dates SET status=?2,checker=?3,reason=?4 WHERE id=?1", params![id, if ok { "approved" } else { "returned" }, u.name, reason]).map_err(dberr)?;
            log(
                o.office,
                if ok { "Due date approved" } else { "Due date returned" },
                &format!("No. {id}. {}{}", said(&o), if ok { String::new() } else { format!(". Reason: {reason}") }),
            )?;
            Ok(json!({}))
        }
        "dates_look" => {
            let v = out.ok_or("Nothing was read")?;
            log(
                true,
                "Looked for changed dates",
                &format!(
                    "{}: {}",
                    v["asked"].as_str().unwrap_or(""),
                    v["problem"].as_str().map_or_else(|| format!("{} found", v["finds"].as_array().map_or(0, Vec::len)), Into::into)
                ),
            )?;
            Ok(v)
        }
        "dates_read" => {
            let t = b["text"].as_str().unwrap_or("");
            if t.trim().is_empty() || t.len() > 400_000 {
                return Err("Paste the text of one circular or page, up to 400 KB".into());
            }
            Ok(json!({"at": "", "finds": pages::find(&if t.contains("</") { pages::plain(t) } else { t.into() })}))
        }
        _ => Err("There is no such action".into()),
    }
}

/// Reads one page. Only its address leaves this computer, and a page that cannot be read is an answer too.
pub fn look(s: &Settings, b: &Value) -> Res<Value> {
    if !s.look_dates {
        return Err("Looking for changed dates is off. The reviewer can turn it on in Settings, under Due dates".into());
    }
    let listed = pages::pages().iter().find(|p| Some(p.id.as_str()) == b["page"].as_str());
    let address = listed.map_or_else(|| b["address"].as_str().unwrap_or(""), |p| p.url.as_str());
    let asked = pages::allowed(address)?;
    Ok(match pages::read(address) {
        Ok((text, at)) => json!({"asked": asked.as_str(), "at": at, "finds": pages::find(&text), "short": text.split_whitespace().count() < 400}),
        Err(e) => json!({"asked": asked.as_str(), "problem": e, "finds": []}),
    })
}
