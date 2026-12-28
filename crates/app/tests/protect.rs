//! Data protection: what is refused, what is recorded, and what is gone after an erasure.
use finstruct::{db, erase, secrets, web};
use serde_json::{json, Value};
mod office;
use office::{call, sent, Office};

const MARKER: &str = "Zebrawala Traders";

async fn settings(o: &Office, change: impl Fn(&mut Value)) -> Result<Value, (u16, String)> {
    let mut s = o.get("/api/state").await.1["office"]["settings"].clone();
    change(&mut s);
    o.act(&o.checker, "settings_save", json!({"settings": s})).await
}
fn trail(o: &Office, action: &str) -> Vec<(String, String)> {
    let c = o.state.db.lock().unwrap();
    let mut q = c.prepare("SELECT who,detail FROM audit WHERE action=?1 ORDER BY id").unwrap();
    let rows = q.query_map([action], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect();
    rows
}
/// A client with a small trial balance in its year.
async fn client(o: &Office, name: &str) -> (i64, i64) {
    let c = o.act(&o.maker, "client_save", json!({"name": name, "entity": "PARTNERSHIP"})).await.unwrap()["client"].as_i64().unwrap();
    let y = o.act(&o.maker, "year_new", json!({"client": c, "year_end": 2026, "unit": "rupee"})).await.unwrap()["year"].as_i64().unwrap();
    let rows = format!("Ledger,Closing,Last year\n{name} current account,1000,800\nCapital,-1000,-800\n");
    o.act(&o.maker, "tb_file", json!({"year": y, "name": format!("{name}.csv"), "data": sent(rows)})).await.unwrap();
    (c, y)
}

/// M7: one saved key never goes to another address.
#[tokio::test]
async fn a_changed_ai_address_forgets_the_key() {
    let o = Office::new("ai-key").await;
    let local = |s: &mut Value| s["ai"] = json!({"mode": "local", "provider": "compatible", "model": "small", "address": "http://localhost:1/v1", "per_run": 1, "per_day": 1});
    settings(&o, local).await.unwrap();
    o.act(&o.checker, "ai_key", json!({"key": "made-up-key"})).await.unwrap();
    // Another choice on the same page leaves it.
    assert!(settings(&o, |s| s["ai"]["per_day"] = json!(9)).await.unwrap()["key_removed"] != true);
    assert!(secrets::get("ai_key").is_some());
    assert_eq!(settings(&o, |s| s["ai"]["address"] = json!("http://localhost:2/v1")).await.unwrap()["key_removed"], true);
    assert!(secrets::get("ai_key").is_none());
    assert_eq!(trail(&o, "AI key removed").len(), 1);
}

/// M3: a wrong sign-in and the opening of a client leave a line, and never what was typed.
#[tokio::test]
async fn wrong_sign_ins_and_opened_clients_are_on_record() {
    let o = Office::new("record").await;
    for name in ["vikram", "secret typed as a name"] {
        assert_eq!(call(&o.app, "POST", "/api/login", "", Some(json!({"name": name, "password": "typed-by-mistake"})), &[]).await.0, 401);
    }
    assert_eq!(call(&o.app, "POST", "/api/password", &o.maker, Some(json!({"old": "typed-by-mistake", "new": "another-one-26"})), &[]).await.0, 403);
    assert_eq!(call(&o.app, "POST", "/api/reset", "", Some(json!({"name": "Asha", "key": "0", "password": "another-one-26"})), &[]).await.0, 403);
    let refused = trail(&o, "Sign-in refused");
    assert_eq!(refused.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["Vikram", "unknown name", "Asha", "Asha"]);
    assert!(!format!("{refused:?}").contains("typed"));

    let (_, y) = client(&o, MARKER).await;
    for who in [&o.maker, &o.maker, &o.checker] {
        call(&o.app, "GET", &format!("/api/year/{y}"), who, None, &[]).await;
    }
    assert_eq!(trail(&o, "Client opened").iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["Asha", "Vikram"], "once a day for each person");
    // The reviewer reads both on S1, the preparer does not.
    let access = |v: (u16, Value, String)| v.1["office"]["access"].clone();
    assert!(access(call(&o.app, "GET", "/api/state", &o.checker, None, &[]).await).to_string().contains("Client opened"));
    assert!(access(call(&o.app, "GET", "/api/state", &o.maker, None, &[]).await).is_null());
}

/// H2: the address of Tally comes from the reviewer's settings, and another computer needs a reason.
#[tokio::test(flavor = "multi_thread")]
async fn tally_answers_only_where_the_reviewer_said() {
    let o = Office::new("tally").await;
    let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    door.set_nonblocking(true).unwrap();
    let port = door.local_addr().unwrap().port();
    settings(&o, |s| s["tally_port"] = json!(1)).await.unwrap();
    assert!(o.act(&o.maker, "tally_companies", json!({"host": "127.0.0.1", "port": port})).await.is_err());
    assert!(door.accept().is_err(), "an address in the request is not used");
    settings(&o, |s| s["tally_host"] = json!("10.255.255.1")).await.unwrap();
    let e = o.act(&o.maker, "tally_companies", json!({})).await.unwrap_err();
    assert!(e.1.contains("not encrypted"), "{e:?}");
    assert!(settings(&o, |s| s["tally_lan"] = json!(true)).await.unwrap_err().1.contains("reason"));
    settings(&o, |s| (s["tally_lan"], s["tally_why"]) = (json!(true), json!("Tally runs on the server in the locked room"))).await.unwrap();
    assert!(trail(&o, "Settings changed").iter().any(|r| r.1.contains("locked room")));
}

/// M4: a small file that unpacks to a huge one is stopped before it is read.
#[tokio::test]
async fn a_workbook_that_unpacks_to_too_much_is_refused() {
    use std::io::Write;
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let some = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for part in ["xl/worksheets/sheet1.xml", "xl/sharedStrings.xml"] {
        z.start_file(part, some).unwrap();
        for _ in 0..110 {
            z.write_all(&vec![b' '; 1024 * 1024]).unwrap();
        }
    }
    let bomb = z.finish().unwrap().into_inner();
    assert!(bomb.len() < 1024 * 1024);
    let o = Office::new("bomb").await;
    let (_, y) = client(&o, "Small firm").await;
    for (action, more) in [("tb_look", json!({})), ("tb_file", json!({})), ("report_file", json!({"kind": "bs"}))] {
        let mut b = json!({"year": y, "name": "tb.xlsx", "data": sent(&bomb)});
        b.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let e = o.act(&o.maker, action, b).await.unwrap_err();
        assert!(e.1.contains("200 MB"), "{action}: {e:?}");
    }
}

/// H1: the copy of the client's file, and the encryption that only Windows can give.
#[tokio::test]
async fn the_copy_of_the_trial_balance_is_a_choice() {
    let o = Office::new("copy").await;
    let there = |name: &str| o.file.with_file_name("Clients").join(name).join("FY 2025-26/Trial balance").join(format!("{name}.csv")).exists();
    let accept = |y: i64| o.act(&o.maker, "tb_accept", json!({"year": y}));
    let names = ["a", "b", "c"].map(|n| format!("Copy {n} {}", std::process::id()));
    let (_, y) = client(&o, &names[0]).await;
    accept(y).await.unwrap();
    assert!(there(&names[0]), "as before, unless the reviewer says otherwise");
    settings(&o, |s| s["keep_copy"] = json!(false)).await.unwrap();
    let (_, y) = client(&o, &names[1]).await;
    accept(y).await.unwrap();
    assert!(!there(&names[1]));
    settings(&o, |s| (s["keep_copy"], s["encrypt_files"]) = (json!(true), json!(true))).await.unwrap();
    let (_, y) = client(&o, &names[2]).await;
    let v = accept(y).await.unwrap();
    assert!(there(&names[2]));
    if !cfg!(windows) {
        assert!(v["copy_problem"].as_str().unwrap().contains("not encrypted"), "{v}");
    }
    for n in &names {
        let _ = std::fs::remove_dir_all(o.file.with_file_name("Clients").join(n));
    }
}

/// M2: the recovery key opens every backup, so an unattended screen does not show it.
#[tokio::test]
async fn the_recovery_key_asks_for_the_password_again() {
    let o = Office::new("recovery").await;
    assert_eq!(o.act(&o.checker, "recovery_key", json!({})).await.unwrap_err().0, 403);
    assert_eq!(o.act(&o.checker, "recovery_key", json!({"password": "prepare-2026"})).await.unwrap_err().0, 403);
    assert_eq!(o.act(&o.checker, "recovery_key", json!({"password": "review-2026x"})).await.unwrap()["key"], json!(db::key()));
    for _ in 0..5 {
        let _ = o.act(&o.checker, "recovery_key", json!({"password": "guess"})).await;
    }
    assert_eq!(o.act(&o.checker, "recovery_key", json!({"password": "review-2026x"})).await.unwrap_err().0, 429);
}

/// L1: guesses sent together are tried one after another, so the wait begins after five.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn guesses_sent_together_do_not_pass_the_lock() {
    let o = Office::new("together").await;
    let tries: Vec<_> = (0..20)
        .map(|n| {
            let app = o.app.clone();
            tokio::spawn(async move { call(&app, "POST", "/api/login", "", Some(json!({"name": "Vikram", "password": format!("guess {n}")})), &[]).await.0 })
        })
        .collect();
    let mut tested = 0;
    for t in tries {
        tested += u32::from(t.await.unwrap() == 401);
    }
    assert_eq!(tested, 5);
}

/// L2: this program never makes a -wal file, so one beside the database was put there.
#[test]
fn a_prepared_wal_file_is_refused() {
    let file = std::env::temp_dir().join(format!("finstruct-wal-{}.db", std::process::id()));
    drop(db::open(&file).unwrap());
    let wal = file.with_extension("db-wal");
    std::fs::write(&wal, "prepared").unwrap();
    assert!(db::open(&file).unwrap_err().contains("db-wal"));
    assert_eq!(std::fs::read(&wal).unwrap(), b"prepared");
    std::fs::remove_file(&wal).unwrap();
    drop(db::open(&file).unwrap());
    let _ = std::fs::remove_file(file);
}

/// M5: a backup can be tested, and old ones go only at the reviewer's word.
#[tokio::test(flavor = "multi_thread")]
async fn backups_are_tested_and_deleted_by_a_person() {
    let o = Office::new("backups").await;
    let folder = std::env::temp_dir().join(format!("finstruct-backups-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    settings(&o, |s| (s["backup_folder"], s["backup"]) = (json!(folder), json!("off"))).await.unwrap();
    client(&o, MARKER).await;
    // The daily copy of the first sign-in can carry the same second as the one below.
    let _ = std::fs::remove_dir_all(o.file.with_file_name("backups"));
    let new = o.act(&o.checker, "backup_now", json!({})).await.unwrap()["file"].as_str().unwrap().to_string();
    let old = folder.join("FinStruct 2020-01-01 101500 daily.db");
    std::fs::copy(&new, &old).unwrap();
    std::fs::write(folder.join("Letter to a client.db"), "not a backup").unwrap();
    let list = || async { call(&o.app, "GET", "/api/protection", &o.checker, None, &[]).await.1 };
    let v = list().await;
    let files: Vec<&str> = v["backups"].as_array().unwrap().iter().filter_map(|b| b["file"].as_str()).filter(|f| f.starts_with(folder.to_str().unwrap())).collect();
    assert_eq!(files, [new.as_str(), old.to_str().unwrap()], "newest first, and only backups");
    let t = o.act(&o.checker, "backup_test", json!({"file": new})).await.unwrap();
    assert_eq!((&t["clients"], &t["years"], &t["ok"]), (&json!(1), &json!(1), &json!(true)), "{t}");
    // One byte in the middle of a page is enough to fail.
    let mut b = std::fs::read(&old).unwrap();
    let at = b.len() / 2;
    b[at] ^= 1;
    std::fs::write(&old, b).unwrap();
    assert!(o.act(&o.checker, "backup_test", json!({"file": old})).await.is_err());
    for wrong in [folder.join("Letter to a client.db"), o.file.clone(), new.clone().into()] {
        assert!(o.act(&o.checker, "backups_drop", json!({"files": [wrong]})).await.is_err(), "{}", wrong.display());
        assert!(wrong.exists());
    }
    assert_eq!(o.act(&o.maker, "backups_drop", json!({"files": [old]})).await.unwrap_err().0, 403);
    o.act(&o.checker, "backups_drop", json!({"files": [old]})).await.unwrap();
    assert!(!old.exists() && trail(&o, "Backups deleted")[0].1.contains("2020-01-01"));
    let _ = std::fs::remove_dir_all(&folder);
}

/// The page on S1 tells what the running program found, not a fixed text.
#[tokio::test]
async fn the_protection_page_reads_the_running_program() {
    let o = Office::new("page").await;
    let v = o.get("/api/protection").await.1;
    let all = v["list"].to_string();
    for word in ["AES-256", "HMAC_SHA512", "argon2id", "SQLCipher 4."] {
        assert!(all.contains(word), "{word}: {all}");
    }
    let row = |v: &Value, k: &str| v["list"].as_array().unwrap().iter().find(|r| r["key"] == k).unwrap().clone();
    assert_eq!(row(&v, "transit")["ok"], true);
    settings(&o, |s| (s["tally_host"], s["tally_lan"], s["tally_why"]) = (json!("192.168.1.20"), json!(true), json!("Server"))).await.unwrap();
    assert_eq!(row(&o.get("/api/protection").await.1, "transit")["ok"], false);
    assert_eq!(call(&o.app, "GET", "/api/protection", "", None, &[]).await.0, 401);
    assert!(settings(&o, |s| s["retention"] = json!(0)).await.is_err());
}

/// H3: every table with a client or a year is on the list, also one that a later version adds.
#[test]
fn every_table_with_client_data_is_on_the_list() {
    let c = db::prepare(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    assert_eq!(erase::not_listed(&c).unwrap(), Vec::<String>::new());
    c.execute_batch("CREATE TABLE later(id INTEGER PRIMARY KEY, year INTEGER); CREATE TABLE linked(id INTEGER PRIMARY KEY, member INTEGER REFERENCES clients(id));").unwrap();
    assert_eq!(erase::not_listed(&c).unwrap(), ["later", "linked"], "a new table fails until somebody decides on it");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_is_erased_whole_and_nothing_else_is() {
    let o = Office::new("erase").await;
    let folder = std::env::temp_dir().join(format!("finstruct-erase-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    settings(&o, |s| (s["backup_folder"], s["backup"], s["keep_copy"]) = (json!(folder), json!("off"), json!(false))).await.unwrap();
    let (first, y) = client(&o, MARKER).await;
    o.act(&o.maker, "tb_accept", json!({"year": y})).await.unwrap();
    // It was called something else on the first day, and that line of the trail names it too.
    let (other, z) = client(&o, "Zebrawala").await;
    o.act(&o.maker, "tb_accept", json!({"year": z})).await.unwrap();
    let kept = o.year(z).await["ledgers"].clone();
    o.act(&o.checker, "backup_now", json!({})).await.unwrap();
    let before = o.get("/api/state").await.1;
    // One row in every table that can hold the client, so that nothing is passed over by an empty table.
    {
        let c = o.state.db.lock().unwrap();
        c.execute_batch("PRAGMA foreign_keys=OFF; PRAGMA ignore_check_constraints=ON").unwrap();
        for (table, column) in erase::TABLES {
            let has = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap() > 0;
            let id = if *column == "year" { y } else { first };
            if has(&format!("SELECT count(*) FROM {table} WHERE {column}={id}")) {
                continue;
            }
            let cols: Vec<(String, bool)> = c
                .prepare("SELECT name, pk>0 AND type='INTEGER' AND name='id' FROM pragma_table_info(?1)")
                .unwrap()
                .query_map([table], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            let names: Vec<&str> = cols.iter().filter(|c| !c.1).map(|c| c.0.as_str()).collect();
            let values: Vec<String> = names.iter().map(|n| if n == column { id.to_string() } else { format!("'{MARKER}'") }).collect();
            c.execute(&format!("INSERT INTO {table}({}) VALUES({})", names.join(","), values.join(",")), []).unwrap();
        }
        db::set_setting(&c, &format!("look.{first}.auditor"), MARKER).unwrap();
        c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA ignore_check_constraints=OFF").unwrap();
    }
    let erase = |name: &str, reason: &str| json!({"client": first, "name": name, "reason": reason});
    let good = || erase(MARKER, "The engagement ended and the period is over");
    assert_eq!(o.act(&o.maker, "client_erase", good()).await.unwrap_err().0, 403);
    assert!(o.act(&o.checker, "client_erase", erase("Zebra", "x")).await.unwrap_err().1.contains("name"));
    assert!(o.act(&o.checker, "client_erase", erase(MARKER, "")).await.unwrap_err().1.contains("reason"));
    assert!(o.act(&o.checker, "client_erase", erase(MARKER, "Zebrawala traders asked")).await.unwrap_err().1.contains("without the client's name"));
    assert!(o.act(&o.checker, "client_erase", good()).await.unwrap_err().1.contains("1 year"), "the last work is of today");
    let age = |date: &str, signed: bool| {
        let c = o.state.db.lock().unwrap();
        c.execute("DELETE FROM signed WHERE year=?1", [y]).unwrap();
        c.execute("UPDATE years SET changed=?2,locked_at=?3,locked_by=?4 WHERE id=?1", rusqlite::params![y, date, signed.then_some(date), signed.then_some("Vikram")]).unwrap();
    };
    let years = |n: i32| (chrono::Local::now().date_naive() - chrono::Months::new(12 * n as u32)).format("%d-%m-%Y 10:00:00").to_string();
    age(&years(3), true);
    assert!(o.act(&o.checker, "client_erase", good()).await.unwrap_err().1.contains("7 years"));
    age(&years(8), true);
    let done = o.act(&o.checker, "client_erase", good()).await.unwrap();
    assert_eq!(done["backups"].as_array().unwrap().len(), 1, "the backup that still holds the client: {done}");
    assert!(done["problem"].is_null(), "{done}");

    let state = o.get("/api/state").await.1;
    assert_eq!((state["clients"].as_array().unwrap().len(), before["clients"].as_array().unwrap().len()), (1, 2));
    assert_eq!(state["audit_ok"], true, "the chain still holds");
    assert_eq!(o.get(&format!("/api/year/{y}")).await.0, 400);
    assert_eq!(o.year(z).await["ledgers"], kept, "the other client is as it was");
    let row = trail(&o, "Client erased");
    assert!(row.len() == 1 && row[0].1.contains("The engagement ended") && !row[0].1.contains("Zebra"), "{row:?}");
    {
        // Its name stands in no table, no setting and no line of the audit trail.
        let c = o.state.db.lock().unwrap();
        let tables: Vec<String> = c.prepare("SELECT name FROM sqlite_master WHERE type='table'").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        for t in tables {
            let cols: Vec<String> = c
                .prepare("SELECT 'instr(CAST(\"'||name||'\" AS TEXT),?1)>0' FROM pragma_table_info(?1)")
                .unwrap()
                .query_map([&t], |r| r.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            let n: i64 = c.query_row(&format!("SELECT count(*) FROM {t} WHERE {}", cols.join(" OR ")), [MARKER], |r| r.get(0)).unwrap();
            assert_eq!(n, 0, "{t}");
        }
        assert_eq!(c.query_row("PRAGMA freelist_count", [], |r| r.get::<_, i64>(0)).unwrap(), 0, "no page of it is left in the file");
        assert_eq!(c.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        // A line is emptied once, whole, and in no other way.
        for sql in [
            "UPDATE audit SET detail='' WHERE erased=0",
            "UPDATE audit SET erased=1,detail='x' WHERE erased=0",
            "UPDATE audit SET erased=1,detail='',who='x' WHERE erased=0",
            "UPDATE audit SET erased=0 WHERE erased=1",
            "DELETE FROM audit",
        ] {
            assert!(c.execute(sql, []).is_err(), "{sql}");
        }
        // Emptying another line in the same way does not go unseen.
        c.execute("UPDATE audit SET erased=1,detail='' WHERE id=(SELECT max(id) FROM audit WHERE erased=0)-3", []).unwrap();
        assert!(db::audit_break(&c).unwrap().is_some());
    }
    assert!(trail(&o, "Client saved").iter().any(|r| r.1.starts_with("Zebrawala,")), "a client of a similar name keeps its lines");
    assert_ne!(other, first);
    let _ = std::fs::remove_dir_all(&folder);
}

/// An office of version 4.0 opens, with its people, its signed year and its audit trail.
#[test]
fn data_of_version_4_0_opens() {
    let file = std::env::temp_dir().join(format!("finstruct-v40-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let c = db::open(&file).unwrap();
    db::audit(&c, "Asha", None, "Client saved", "Old Co, COMPANY II").unwrap();
    db::set_setting(&c, "office", r#"{"unit":"lakh","tally_host":"192.168.1.20","tally_port":9000}"#).unwrap();
    c.execute_batch(
        "DROP TRIGGER audit_no_update; ALTER TABLE audit DROP COLUMN erased;
         CREATE TRIGGER audit_no_update BEFORE UPDATE ON audit BEGIN SELECT RAISE(ABORT, 'The audit trail cannot be changed'); END;",
    )
    .unwrap();
    drop(c);
    let c = db::open(&file).unwrap();
    assert!(db::audit_break(&c).unwrap().is_none());
    let s = finstruct::settings::get(&c);
    assert!((s.keep_copy, s.retention, s.tally_lan, s.encrypt_files) == (true, 7, false, false) && finstruct::settings::clean(s).is_ok());
    assert!(c.execute("UPDATE audit SET detail='x'", []).is_err());
    assert_eq!(c.execute("UPDATE audit SET erased=1,detail='' WHERE action='Client saved'", []).unwrap(), 1);
    drop(c);
    let _ = std::fs::remove_file(file);
    let _ = web::FOLDER;
}
