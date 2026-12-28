//! What protects the data, read from the running program. Nothing here is a fixed claim: a line is good only when the
//! program finds it so now. The page is a help for the office, not a certificate under the DPDP Act.
use crate::model::{self, dberr, Res};
use crate::{actions, ai, db, erase, settings};
use finstruct_connect::tally;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};

/// One pragma, or empty where the database does not answer it, as one that is not encrypted.
fn pragma(c: &Connection, name: &str) -> String {
    c.query_row(&format!("PRAGMA {name}"), [], |r| r.get(0)).unwrap_or_default()
}

pub fn view(c: &Connection, practice: bool) -> Res<Value> {
    let s = settings::get(c);
    let count = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).map_err(dberr);
    let mut list = Vec::new();
    let mut say = |key: &str, what: &str, ok: bool, state: String| list.push(json!({"key": key, "what": what, "ok": ok, "state": state}));

    // The file itself is looked at too: a plain database begins with words that anybody can read.
    let (cipher, seal) = (pragma(c, "cipher").to_uppercase(), pragma(c, "cipher_hmac_algorithm"));
    let plain = c.path().filter(|p| !p.is_empty()).is_none_or(|p| db::is_plain(p.as_ref()));
    let safe = cipher.starts_with("AES-256") && pragma(c, "cipher_use_hmac") == "1" && !plain;
    say(
        "storage",
        "Database and backups at storage",
        safe,
        if safe {
            format!("Encrypted with {cipher}. Each page is sealed with {seal}. SQLCipher {}, {}", pragma(c, "cipher_version"), pragma(c, "cipher_provider_version"))
        } else {
            "Not encrypted".into()
        },
    );
    let changed: Option<String> =
        c.query_row("SELECT at FROM audit WHERE action='Encryption key changed' AND erased=0 ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).optional().map_err(dberr)?;
    say(
        "key",
        "Encryption key",
        cfg!(windows),
        format!(
            "{}. {}",
            if cfg!(windows) { "In Windows Credential Manager of this Windows user" } else { "In the memory of the program. Only the Windows version keeps it safely" },
            changed.map_or("Not changed since this office was set up".into(), |d| format!("Last changed {}", &d[..10]))
        ),
    );

    let region = Some(db::setting(c, "zoho_region")).filter(|r| !r.is_empty()).unwrap_or("in".into());
    let zoho_ok = actions::bases(&region).is_ok_and(|b| [b.accounts, b.api].iter().all(|a| a.starts_with("https://")));
    let here = tally::is_here(&s.tally_host);
    let mut ways = vec![format!("Zoho Books: {}", if zoho_ok { "TLS only" } else { "not encrypted" })];
    let ai_ok = s.ai.mode == "off" || ai::address(&s.ai).is_ok();
    ways.push(match s.ai.mode.as_str() {
        "off" => "Outside AI: off".into(),
        _ if !ai_ok => "Outside AI: its address is not encrypted, so it is refused".into(),
        "local" if !s.ai.address.starts_with("https") => "AI model: on this computer, so nothing crosses a network".into(),
        _ => "Outside AI: TLS only".into(),
    });
    ways.push(match (here, s.tally_lan) {
        (true, _) => "Tally: on this computer, so nothing crosses a network".into(),
        (_, true) => format!("Tally: on {}, not encrypted on the network. Reason: {}", s.tally_host, s.tally_why),
        _ => format!("Tally: set to {}, and refused until the reviewer allows it with a reason", s.tally_host),
    });
    say("transit", "Connections in transit", zoho_ok && ai_ok && (here || !s.tally_lan), ways.join(". "));

    let secrets: Vec<String> = c.prepare("SELECT secret FROM users").and_then(|mut q| q.query_map([], |r| r.get(0))?.collect()).map_err(dberr)?;
    // "$argon2id$v=19$m=19456,t=2,p=1$salt$hash": the first parts say how it was made, and only those are shown.
    let made: Vec<String> = secrets.iter().map(|t| t.split('$').filter(|p| !p.is_empty()).take(3).collect::<Vec<_>>().join(" ")).collect();
    let hashed = !made.is_empty() && made.iter().all(|m| m.starts_with("argon2id"));
    say(
        "passwords",
        "Passwords",
        hashed && !practice,
        if practice { "Printed in the practice office, so they protect nothing".into() } else { format!("One-way hash, {}", made.first().cloned().unwrap_or_default()) },
    );

    let (whole, lines) = (db::audit_break(c).map_err(dberr)?.is_none(), count("SELECT count(*) FROM audit")?);
    let last = db::last_line(c).map_err(dberr)?;
    let refused = count("SELECT count(*) FROM audit WHERE action='Sign-in refused'")?;
    say(
        "trail",
        "Audit trail",
        whole,
        format!(
            "{lines} lines, {}. Line {} has the fingerprint {}. Refused sign-ins on record: {refused}",
            if whole { "the chain holds" } else { "the chain is broken" },
            last.0,
            &last.1[..16]
        ),
    );
    say("idle", "Idle lock", true, format!("After {} minutes without use the screen closes and the person is signed out", s.idle));

    let backups = settings::backups(c);
    let recent = backups.first().and_then(|b| settings::made_on(b));
    let beside = settings::backup_beside(c);
    let fresh = recent.is_some_and(|d| chrono::Local::now().naive_local() - d < chrono::Duration::days(7));
    say(
        "backups",
        "Backups",
        fresh && !beside,
        format!(
            "{}{}{}",
            recent.map_or("None yet".into(), |d| format!("{}, the last of {}", backups.len(), d.format("%d-%m-%Y"))),
            if beside { ". They are on the same drive as the data, so one failed drive takes both" } else { "" },
            if fresh || recent.is_none() { "" } else { ". The last one is older than a week" }
        ),
    );
    say(
        "files",
        "Files saved outside the database",
        s.encrypt_files && cfg!(windows),
        format!(
            "{}. {}",
            if s.encrypt_files {
                "Windows is asked to encrypt each one, and the person is told when it cannot"
            } else {
                "Excel, Word and PDF files are not encrypted by FinStruct"
            },
            if s.keep_copy { "A copy of each trial balance file goes to the client's folder" } else { "No copy of the trial balance file is made" }
        ),
    );
    let today = chrono::Local::now().date_naive();
    let mut over = 0;
    for x in model::clients(c)? {
        over += i32::from(erase::free_from(c, x.id)?.0 <= today);
    }
    say(
        "erasure",
        "Erasure",
        over == 0,
        format!("Signed clients are kept for {} {}. {over} may be erased now, by the reviewer on C1", s.retention, if s.retention == 1 { "year" } else { "years" }),
    );

    let files: Vec<Value> = backups
        .iter()
        .map(|b| {
            json!({"file": b.display().to_string(), "name": b.file_name().unwrap_or_default().to_string_lossy(), "at": settings::made_on(b).map(|d| d.format("%d-%m-%Y %H:%M").to_string()),
                "days": settings::made_on(b).map(|d| (today - d.date()).num_days()), "mb": b.metadata().map_or(0.0, |m| (m.len() as f64 / 104_857.6).round() / 10.0)})
        })
        .collect();
    Ok(json!({"list": list, "backups": files, "windows": cfg!(windows)}))
}
