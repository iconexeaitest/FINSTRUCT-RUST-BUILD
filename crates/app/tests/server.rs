//! The server through its own front door: who may do what, what is refused, and that a refusal changes nothing.
use axum::{body::Body, http::Request, Router};
use finstruct::{db, web};
use http_body_util::BodyExt;
use rusqlite::Connection;
use serde_json::{json, Value};
use tower::ServiceExt;

struct Office {
    app: Router,
    file: std::path::PathBuf,
    maker: String,
    checker: String,
}

async fn call(app: &Router, method: &str, path: &str, cookie: &str, body: Option<Value>, extra: &[(&str, &str)]) -> (u16, Value, String) {
    let mut r = Request::builder().method(method).uri(path);
    let given = |k: &str| extra.iter().any(|e| e.0 == k);
    if !given("host") {
        r = r.header("host", "127.0.0.1:7118");
    }
    if method == "POST" && !given("no-mark") {
        r = r.header("x-finstruct", "1");
    }
    for (k, v) in extra.iter().filter(|e| e.0 != "no-mark") {
        r = r.header(*k, *v);
    }
    let req = r.header("cookie", cookie).header("content-type", "application/json").body(body.map_or(Body::empty(), |b| Body::from(b.to_string()))).unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status().as_u16();
    let set = res.headers().get("set-cookie").map(|v| v.to_str().unwrap().split(';').next().unwrap().to_string()).unwrap_or_default();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null), set)
}

impl Office {
    async fn new(name: &str) -> Self {
        let file = std::env::temp_dir().join(format!("finstruct-test-{name}-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let app = web::router(web::App::new(db::open(&file).unwrap(), 7118));
        let s = call(
            &app,
            "POST",
            "/api/setup",
            "",
            Some(json!({"preparer": {"name": "Asha", "password": "prepare-2026"}, "reviewer": {"name": "Vikram", "password": "review-2026x"}})),
            &[],
        )
        .await;
        assert_eq!(s.0, 200, "{}", s.1);
        let maker = call(&app, "POST", "/api/login", "", Some(json!({"name": "Asha", "password": "prepare-2026"})), &[]).await.2;
        let checker = call(&app, "POST", "/api/login", "", Some(json!({"name": "Vikram", "password": "review-2026x"})), &[]).await.2;
        assert!(maker.starts_with("fs=") && checker.starts_with("fs="));
        Office { app, file, maker, checker }
    }
    async fn act(&self, who: &str, action: &str, body: Value) -> Result<Value, (u16, String)> {
        let (s, v, _) = call(&self.app, "POST", &format!("/api/do/{action}"), who, Some(body), &[]).await;
        if s == 200 {
            Ok(v)
        } else {
            Err((s, v["error"].as_str().unwrap_or("").to_string()))
        }
    }
    async fn get(&self, path: &str) -> (u16, Value) {
        let r = call(&self.app, "GET", path, &self.maker, None, &[]).await;
        (r.0, r.1)
    }
    async fn year(&self, id: i64) -> Value {
        self.get(&format!("/api/year/{id}")).await.1
    }
    /// The sample company, with every ledger confirmed.
    async fn mapped(&self) -> i64 {
        let y = self.act(&self.maker, "sample", json!({})).await.unwrap()["year"].as_i64().unwrap();
        self.act(&self.maker, "tb_accept", json!({"year": y})).await.unwrap();
        self.act(&self.maker, "confirm_agreed", json!({"year": y})).await.unwrap();
        for l in self.year(y).await["ledgers"].as_array().unwrap().iter().filter(|l| l["code"].is_null()) {
            self.act(&self.maker, "confirm", json!({"year": y, "ids": [l["id"]], "code": l["proposal"]["code"]})).await.unwrap();
        }
        y
    }
}
impl Drop for Office {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.file);
    }
}

fn figure(year: &Value, sheet: &str, key: &str, column: &str) -> i64 {
    year["pack"][sheet]["lines"].as_array().unwrap().iter().find(|l| l["key"] == key).unwrap()[column].as_i64().unwrap()
}

/// Answers every open fact of the sample so that last year ties too.
async fn answer(o: &Office, y: i64) {
    for a in o.year(y).await["asks"].as_array().unwrap() {
        let v = match (a["key"].as_str().unwrap(), a["kind"].as_str().unwrap()) {
            ("py:soce.IA_EL001.open", _) => "10,00,00,000",
            ("py:soce.IA_EL002.open", _) => "5,00,00,000",
            ("py:soce.IA_EL003.open", _) => "2,00,00,000",
            ("py:soce.IA_EL006.open", _) => "2,16,00,000",
            (_, "text") => "Nil",
            (_, "count") => "100000",
            _ => "0",
        };
        o.act(&o.maker, "fact", json!({"year": y, "key": a["key"], "value": v})).await.unwrap();
    }
    // The MSMED Act table is entered whole. The rest do not apply to this invented company.
    let v = o.year(y).await;
    for t in v["pack"]["notes"].as_array().unwrap().iter().flat_map(|n| n["tables"].as_array().cloned().unwrap_or_default()) {
        if t["id"] == "msmed" {
            let cells: serde_json::Map<String, Value> =
                t["rows"].as_array().unwrap().iter().flat_map(|r| r["cells"].as_array().unwrap()).filter_map(|c| c["fact"].as_str()).map(|k| (k.into(), json!("0"))).collect();
            let mut wrong = cells.clone();
            wrong.insert("t.msmed.late.0".into(), json!("ten"));
            assert!(o.act(&o.maker, "fact", json!({"year": y, "cells": wrong})).await.is_err(), "one bad cell saves none");
            o.act(&o.maker, "fact", json!({"year": y, "cells": cells})).await.unwrap();
        } else if t["needed"] != 0 {
            o.act(&o.maker, "fact", json!({"year": y, "key": format!("skip:{}", t["id"].as_str().unwrap()), "value": "Invented company"})).await.unwrap();
        }
    }
    // Last year's cash flow has to end at last year's cash.
    let v = o.year(y).await;
    let gap = figure(&v, "cfs", "cf.open", "cy") - figure(&v, "cfs", "cf.close", "py");
    let text = format!("{}{}.{:02}", if gap < 0 { "-" } else { "" }, gap.abs() / 100, gap.abs() % 100);
    o.act(&o.maker, "fact", json!({"year": y, "key": "py:cf.wc.payables", "value": text})).await.unwrap();
}

/// The office's own settings: who may change them, what they allow, and that an outside opinion decides nothing.
#[tokio::test(flavor = "multi_thread")]
async fn settings_hold_and_the_ai_adviser_only_suggests() {
    use std::io::{Read, Write};
    let o = Office::new("settings").await;
    let state = || async { o.get("/api/state").await.1 };
    let mut s = state().await["office"]["settings"].clone();
    assert_eq!((s["tolerance"].as_i64(), s["ai"]["mode"].as_str()), (Some(300), Some("off")));

    // A model on this computer that answers every question with the same head, and one head that does not exist.
    let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = door.local_addr().unwrap().port();
    let heard = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let ear = heard.clone();
    std::thread::spawn(move || {
        for mut c in door.incoming().flatten() {
            let (mut all, mut buf) = (Vec::new(), [0u8; 65536]);
            loop {
                let n = c.read(&mut buf).unwrap_or(0);
                all.extend(&buf[..n]);
                let t = String::from_utf8_lossy(&all).to_string();
                let want = t.to_lowercase().split("content-length: ").nth(1).and_then(|x| x.split("\r\n").next().unwrap().parse::<usize>().ok()).unwrap_or(0);
                if n == 0 || t.split_once("\r\n\r\n").is_some_and(|b| b.1.len() >= want) {
                    ear.lock().unwrap().push_str(&t);
                    break;
                }
            }
            let said = json!({"choices": [{"message": {"content": "{\"answers\":[{\"ledger\":1,\"code\":\"IA_EL038\",\"why\":\"A creditor\"},{\"ledger\":2,\"code\":\"NOT_A_HEAD\",\"why\":\"x\"}]}"}}]}).to_string();
            let _ = write!(c, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{said}", said.len());
        }
    });

    s["tolerance"] = json!(-1);
    assert!(o.act(&o.checker, "settings_save", json!({"settings": s})).await.unwrap_err().1.contains("nil or more"));
    // The reviewer may set any limit; the preparer may not.
    s["tolerance"] = json!(50_000);
    assert!(o.act(&o.maker, "settings_save", json!({"settings": s})).await.is_err());
    o.act(&o.checker, "settings_save", json!({"settings": s})).await.unwrap();
    s["tolerance"] = json!(100);
    s["ai"] = json!({"mode": "local", "provider": "compatible", "model": "small", "address": format!("http://127.0.0.1:{port}/v1"), "per_run": 1, "per_day": 1});
    o.act(&o.checker, "settings_save", json!({"settings": s})).await.unwrap();
    assert_eq!(state().await["office"]["settings"]["tolerance"], 100);

    let y = o.act(&o.maker, "sample", json!({})).await.unwrap()["year"].as_i64().unwrap();
    o.act(&o.maker, "tb_accept", json!({"year": y})).await.unwrap();
    assert!(o.act(&o.maker, "ai_suggest", json!({"year": y})).await.unwrap_err().1.contains("not turned on for this client"));
    let c = o.year(y).await["client"].clone();
    let mut client = c.clone();
    client["ai"] = json!(true);
    o.act(&o.maker, "client_save", client).await.unwrap();
    let before = o.year(y).await["ledgers"].clone();
    o.act(&o.maker, "ai_suggest", json!({"year": y})).await.unwrap();
    let after = o.year(y).await["ledgers"].clone();
    let mut said = 0;
    for (a, b) in before.as_array().unwrap().iter().zip(after.as_array().unwrap()) {
        for k in ["code", "status", "head"] {
            assert_eq!(a[k], b[k], "{}", a["name"]);
        }
        for k in ["code", "score", "hold"] {
            assert_eq!(a["proposal"][k], b["proposal"][k], "{}", a["name"]);
        }
        said += b["proposal"]["votes"].as_array().unwrap().iter().filter(|v| v["agent"] == "A").count();
    }
    assert_eq!(said, 1, "a head that does not exist is dropped");
    let name = c["name"].as_str().unwrap().split(' ').next().unwrap().to_lowercase();
    assert!(heard.lock().unwrap().contains("Ledgers:") && !heard.lock().unwrap().to_lowercase().contains(&name));
    assert!(o.act(&o.maker, "ai_suggest", json!({"year": y})).await.unwrap_err().1.contains("limit"), "the daily limit holds");
}

#[tokio::test]
async fn only_this_computer_and_only_signed_in_people() {
    let o = Office::new("door").await;
    assert_eq!(o.get("/api/state").await.0, 200);
    for h in [("host", "evil.example"), ("host", "127.0.0.1:9999"), ("origin", "http://evil.example"), ("origin", "null")] {
        assert_eq!(call(&o.app, "GET", "/api/state", &o.maker, None, &[h]).await.0, 403, "{h:?}");
    }
    // A plain web form cannot send the header that a change needs.
    assert_eq!(call(&o.app, "POST", "/api/do/sample", &o.maker, Some(json!({})), &[("no-mark", "")]).await.0, 403);
    for cookie in ["", "fs=0000"] {
        assert_eq!(call(&o.app, "POST", "/api/do/sample", cookie, Some(json!({})), &[]).await.0, 401);
        assert_eq!(call(&o.app, "GET", "/api/year/1", cookie, None, &[]).await.0, 401);
    }
    // Before anyone signs in, the state says nothing about clients.
    assert!(call(&o.app, "GET", "/api/state", "", None, &[]).await.1["clients"].is_null());
    // Setting up again cannot replace the two people.
    let again = json!({"preparer": {"name": "A", "password": "aaaaaaaaaa"}, "reviewer": {"name": "B", "password": "bbbbbbbbbb"}});
    assert_eq!(call(&o.app, "POST", "/api/setup", "", Some(again), &[]).await.0, 400);
}

#[tokio::test]
async fn wrong_passwords_are_slowed_down() {
    let o = Office::new("login").await;
    let try_with = |p: &'static str| call(&o.app, "POST", "/api/login", "", Some(json!({"name": "Vikram", "password": p})), &[]);
    for _ in 0..5 {
        assert_eq!(try_with("guess").await.0, 401);
    }
    assert_eq!(try_with("review-2026x").await.0, 429);
}

#[tokio::test]
async fn each_person_does_only_their_part() {
    let o = Office::new("roles").await;
    let y = o.mapped().await;
    for a in [
        "client_save",
        "tb_file",
        "tb_accept",
        "run",
        "confirm",
        "confirm_agreed",
        "category",
        "flow",
        "fact",
        "entry_save",
        "keep_side",
        "reclass_add",
        "submit",
        "rule",
        "ai_suggest",
        "tally_tb",
    ] {
        assert_eq!(o.act(&o.checker, a, json!({"year": y})).await.unwrap_err(), (403, "Only the preparer can do this".into()), "{a}");
    }
    for a in ["entry_post", "entry_reject", "return", "lock", "unlock", "settings_save", "ai_key", "ai_key_drop", "ai_test", "backup_now", "recovery_key"] {
        assert_eq!(o.act(&o.maker, a, json!({"year": y})).await.unwrap_err(), (403, "Only the reviewer can do this".into()), "{a}");
    }
    // An action that is not listed is refused, whoever asks.
    for a in ["delete_audit", "agent_confirm", "sql"] {
        assert_eq!(o.act(&o.maker, a, json!({"year": y})).await.unwrap_err(), (403, "There is no such action".into()), "{a}");
    }
}

#[tokio::test]
async fn held_ledgers_are_never_confirmed_together() {
    let o = Office::new("held").await;
    let y = o.act(&o.maker, "sample", json!({})).await.unwrap()["year"].as_i64().unwrap();
    assert_eq!(o.year(y).await["ledgers"].as_array().unwrap().len(), 0, "nothing is in the books until a person accepts it");
    o.act(&o.maker, "tb_accept", json!({"year": y})).await.unwrap();
    let v = o.year(y).await;
    let all = v["ledgers"].as_array().unwrap();
    assert!(all.iter().all(|l| l["code"].is_null()), "no agent confirms a ledger");
    assert!(v["pack"].is_null(), "no statement before the gate");
    let held: Vec<_> = all.iter().filter(|l| l["status"] == "held").map(|l| l["id"].clone()).collect();
    assert_eq!(held.len(), 3);
    assert!(o.act(&o.maker, "confirm", json!({"year": y, "ids": held})).await.unwrap_err().1.contains("is held"));
    o.act(&o.maker, "confirm_agreed", json!({"year": y})).await.unwrap();
    let v = o.year(y).await;
    assert!(v["ledgers"].as_array().unwrap().iter().filter(|l| held.contains(&l["id"])).all(|l| l["code"].is_null()));
    assert!(o.act(&o.maker, "confirm", json!({"year": y, "ids": [held[0]], "code": "NOT_A_HEAD"})).await.is_err());
    assert!(o.act(&o.maker, "submit", json!({"year": y})).await.unwrap_err().1.contains("Mapping"));
}

#[tokio::test]
async fn an_entry_needs_two_people() {
    let o = Office::new("entry").await;
    let y = o.mapped().await;
    let w = o.year(y).await["wrong_side"][0].clone();
    let entry = |a: &str, b: &str| json!({"year": y, "narration": "Advance received", "lines": [{"name": w["name"], "code": w["code"], "cy": a, "py": "0"}, {"name": w["name"], "code": w["to"], "cy": b, "py": "0"}]});
    assert!(o.act(&o.maker, "entry_save", entry("20,00,000.00", "-19,99,999.99")).await.unwrap_err().1.contains("0.01"));
    let before = figure(&o.year(y).await, "bs", "bs.assets", "cy");
    o.act(&o.maker, "entry_save", entry("20,00,000.00", "-20,00,000.00")).await.unwrap();
    let v = o.year(y).await;
    assert_eq!(figure(&v, "bs", "bs.assets", "cy"), before, "a draft moves no figure");
    let id = v["entries"][0]["id"].clone();
    o.act(&o.checker, "entry_post", json!({"year": y, "id": id})).await.unwrap();
    assert_eq!(figure(&o.year(y).await, "bs", "bs.assets", "cy") - before, 200_000_000);
    assert!(o.act(&o.checker, "entry_post", json!({"year": y, "id": id})).await.unwrap_err().1.contains("already posted"));
    assert!(o.act(&o.maker, "entry_drop", json!({"year": y, "id": id})).await.unwrap_err().1.contains("already posted"));
}

#[tokio::test]
async fn a_year_is_signed_only_when_complete_and_a_lock_holds() {
    let o = Office::new("lock").await;
    let y = o.mapped().await;
    let w = o.year(y).await["wrong_side"][0]["id"].clone();
    o.act(&o.maker, "keep_side", json!({"year": y, "id": w, "reason": "Set off by contract"})).await.unwrap();
    assert!(o.act(&o.checker, "lock", json!({"year": y})).await.is_err(), "signing waits for the preparer");
    assert!(o.act(&o.maker, "submit", json!({"year": y})).await.unwrap_err().1.contains("Notes and facts"));
    answer(&o, y).await;
    let open: Vec<Value> = o.year(y).await["gates"].as_array().unwrap().iter().filter(|g| g["ok"] == false).cloned().collect();
    assert!(open.is_empty(), "{open:?}");

    // One blank placeholder stops the signature, unless the office or the client chose a warning.
    let gate = || async { o.year(y).await["gates"].as_array().unwrap().iter().find(|g| g["label"] == "Notes and facts").unwrap()["ok"] == true };
    let own = o.year(y).await["client"].clone();
    let choose = |blanks: &'static str| json!({"id": own["id"], "name": own["name"], "entity": "COMPANY", "division": "II", "blanks": blanks});
    o.act(&o.maker, "fact", json!({"year": y, "key": "skip:parties", "value": null})).await.unwrap();
    assert!(!gate().await);
    let mut s = o.get("/api/state").await.1["office"]["settings"].clone();
    s["blanks"] = json!("warn");
    o.act(&o.checker, "settings_save", json!({"settings": s})).await.unwrap();
    assert!(gate().await, "the office allows it");
    o.act(&o.maker, "client_save", choose("stop")).await.unwrap();
    assert!(!gate().await, "the client's own choice comes first");
    // A table that does not agree with the books stops it all the same.
    o.act(&o.maker, "client_save", choose("warn")).await.unwrap();
    o.act(&o.maker, "fact", json!({"year": y, "key": "skip:terms", "value": null})).await.unwrap();
    o.act(&o.maker, "fact", json!({"year": y, "key": "list.terms", "value": "A Bank|Loan|9%|Monthly|Stock|1|1"})).await.unwrap();
    assert!(!gate().await);
    o.act(&o.maker, "fact", json!({"year": y, "key": "skip:terms", "value": "Not needed"})).await.unwrap();
    // A table of the office's own.
    o.act(&o.maker, "fact", json!({"year": y, "key": "custom.1", "value": "Government grants"})).await.unwrap();
    o.act(&o.maker, "fact", json!({"year": y, "key": "list.custom1", "value": "Subsidy|500|400|Received in May"})).await.unwrap();
    let last = o.year(y).await["pack"]["notes"].as_array().unwrap().last().unwrap()["tables"][0].clone();
    assert_eq!((last["title"].as_str(), last["rows"][0]["cells"][1]["line"]["cy"].as_i64()), (Some("Government grants"), Some(40_000)), "{last}");
    assert!(o.act(&o.maker, "fact", json!({"year": y, "key": "custom.21", "value": "x"})).await.is_err());
    o.act(&o.maker, "submit", json!({"year": y})).await.unwrap();

    // A change after sending takes the year back. The reviewer signs only what they saw.
    let v = o.year(y).await;
    let ledger = |line: &str| v["ledgers"].as_array().unwrap().iter().find(|l| l["flow"]["line"] == line).unwrap()["id"].clone();
    let close = figure(&v, "cfs", "cf.close", "cy");
    o.act(&o.maker, "flow", json!({"year": y, "id": ledger("cf.wc.other-assets"), "line": "cf.inv.deposits"})).await.unwrap();
    assert_eq!(figure(&o.year(y).await, "cfs", "cf.close", "cy"), close);
    assert!(o.act(&o.checker, "lock", json!({"year": y})).await.is_err());
    assert!(o.act(&o.maker, "flow", json!({"year": y, "id": ledger("cf.close"), "line": "cf.inv.ppe"})).await.unwrap_err().1.contains("no class"));
    o.act(&o.maker, "submit", json!({"year": y})).await.unwrap();
    // Allowed with blanks, but only with the reviewer's reason.
    assert!(o.year(y).await["gates"].as_array().unwrap().iter().any(|g| g["warn"] == true));
    assert!(o.act(&o.checker, "lock", json!({"year": y})).await.unwrap_err().1.contains("reason"));
    o.act(&o.checker, "lock", json!({"year": y, "reason": "Loan papers are awaited"})).await.unwrap();

    let signed = o.year(y).await["pack"].clone();
    for (who, a) in [
        (&o.maker, "tb_file"),
        (&o.maker, "confirm"),
        (&o.maker, "unconfirm"),
        (&o.maker, "fact"),
        (&o.maker, "flow"),
        (&o.maker, "run"),
        (&o.maker, "entry_save"),
        (&o.maker, "withdraw"),
        (&o.checker, "entry_post"),
        (&o.checker, "return"),
        (&o.checker, "lock"),
    ] {
        assert!(o.act(who, a, json!({"year": y})).await.unwrap_err().1.contains("locked"), "{a}");
    }
    let client = o.year(y).await["client"]["id"].clone();
    assert!(o.act(&o.maker, "client_save", json!({"id": client, "name": "Other", "entity": "COMPANY", "division": "II"})).await.unwrap_err().1.contains("locked"));
    assert_eq!(o.year(y).await["pack"], signed);
    assert_eq!(o.get(&format!("/api/out/{y}/statements/xlsx")).await.0, 200);
    assert!(o.act(&o.checker, "unlock", json!({"year": y})).await.unwrap_err().1.to_lowercase().contains("reason"));
    o.act(&o.checker, "unlock", json!({"year": y, "reason": "Late bill"})).await.unwrap();
    assert!(o.year(y).await["locked"].is_null());
}

#[tokio::test]
async fn the_audit_trail_cannot_be_changed_unseen() {
    let o = Office::new("audit").await;
    let y = o.mapped().await;
    assert!(o.get(&format!("/api/audit/{y}")).await.1.as_array().unwrap().len() > 4);
    assert_eq!(o.get("/api/state").await.1["audit_ok"], true);
    // While the program runs, it alone holds the file.
    assert!(db::open(&o.file).unwrap_err().contains("already open"));
    let file = o.file.with_extension("tampered");
    std::fs::copy(&o.file, &file).unwrap();
    let c = Connection::open(&file).unwrap();
    c.execute_batch(&format!("PRAGMA key = \"x'{}'\";", db::key().unwrap())).unwrap();
    assert!(c.execute("UPDATE audit SET detail='x'", []).is_err());
    assert!(c.execute("DELETE FROM audit", []).is_err());
    // Someone with the file who takes the guards off is still seen.
    let guards: Vec<String> =
        c.prepare("SELECT name FROM sqlite_master WHERE type='trigger' AND tbl_name='audit'").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    assert!(!guards.is_empty());
    for g in guards {
        c.execute(&format!("DROP TRIGGER \"{g}\""), []).unwrap();
    }
    assert_eq!(c.execute("UPDATE audit SET detail='nothing happened' WHERE rowid=3", []).unwrap(), 1);
    drop(c);
    assert!(db::audit_break(&db::open(&file).unwrap()).unwrap().is_some());
    let _ = std::fs::remove_file(file);
}

#[tokio::test]
async fn a_new_trial_balance_keeps_what_a_person_confirmed() {
    use base64::Engine;
    let o = Office::new("again").await;
    let c = o.act(&o.maker, "client_save", json!({"name": "Small Co", "entity": "COMPANY", "division": "II"})).await.unwrap()["client"].clone();
    let y = o.act(&o.maker, "year_new", json!({"client": c, "year_end": 2026, "unit": "rupee"})).await.unwrap()["year"].as_i64().unwrap();
    let file = |rows: &str| json!({"year": y, "name": "tb.csv", "data": base64::engine::general_purpose::STANDARD.encode(format!("Ledger,Closing,Last year\n{rows}"))});
    let bad = o.act(&o.maker, "tb_file", file("Cash in hand,1000,800\nEquity share capital,-900,-800\n")).await.unwrap();
    assert!(bad["errors"][0].as_str().unwrap().contains("100.00"), "{bad}");
    assert!(o.act(&o.maker, "tb_accept", json!({"year": y})).await.is_err(), "a refused file cannot be accepted");
    let good = o.act(&o.maker, "tb_file", file("Cash in hand,1000,800\n=2+3,-200,0\nEquity share capital,-800,-800\n")).await.unwrap();
    assert!(good["errors"].is_null(), "{good}");
    o.act(&o.maker, "tb_accept", json!({"year": y})).await.unwrap();
    let find = |v: &Value, n: &str| v["ledgers"].as_array().unwrap().iter().find(|l| l["name"] == n).cloned();
    let v = o.year(y).await;
    assert_eq!(find(&v, "=2+3").unwrap()["status"], "held", "a name that looks like a formula goes to a person");
    o.act(&o.maker, "confirm", json!({"year": y, "ids": [find(&v, "Cash in hand").unwrap()["id"]]})).await.unwrap();
    o.act(&o.maker, "tb_file", file("Cash in hand,1500,800\nEquity share capital,-1500,-800\n")).await.unwrap();
    assert_eq!(o.act(&o.maker, "tb_accept", json!({"year": y})).await.unwrap()["kept"], 1);
    let v = o.year(y).await;
    let cash = find(&v, "Cash in hand").unwrap();
    assert_eq!((cash["cy"].as_i64(), cash["status"].as_str()), (Some(150_000), Some("confirmed")));
    assert!(find(&v, "=2+3").is_none());
}

#[tokio::test]
async fn the_new_format_cannot_be_signed() {
    let o = Office::new("118").await;
    let c = o.act(&o.maker, "client_save", json!({"name": "Later Co", "entity": "COMPANY", "division": "II"})).await.unwrap()["client"].clone();
    let y = o.act(&o.maker, "year_new", json!({"client": c, "year_end": 2028, "unit": "lakh"})).await.unwrap()["year"].as_i64().unwrap();
    // The year decides the format, and the server checks it.
    let open = |end: i32, format: &str| json!({"client": c, "year_end": end, "unit": "lakh", "format": format});
    assert!(o.act(&o.maker, "year_new", open(2029, "DIV2")).await.unwrap_err().1.contains("From FY 2027-28"));
    assert!(o.act(&o.maker, "year_new", open(2026, "IA118")).await.unwrap_err().1.contains("FY 2026-27, as comparatives"));
    assert!(o.act(&o.maker, "year_new", open(2026, "DIV1")).await.unwrap_err().1.contains("cannot prepare"));
    let last = o.act(&o.maker, "year_new", open(2027, "IA118")).await.unwrap()["year"].as_i64().unwrap();
    let v = o.year(last).await;
    assert_eq!((v["format"].as_str(), v["new_format_applies"].as_bool()), (Some("IA118"), Some(false)), "FY 2026-27 is still signed under Division II");
    o.act(&o.maker, "format", json!({"year": last, "format": "DIV2"})).await.unwrap();
    assert_eq!(o.year(last).await["format"], "DIV2");
    // A category chosen in one year comes with the ledger into the next.
    for year in [last, y] {
        let rows = "Ledger,Code,Closing,Last year\nCash,IA_AS045,1000,800\nCapital,IA_EL001,-900,-800\nInterest income,IA_PL004,-100,0\n";
        let data = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, rows);
        o.act(&o.maker, "tb_file", json!({"year": year, "name": "tb.csv", "data": data})).await.unwrap();
        o.act(&o.maker, "tb_accept", json!({"year": year})).await.unwrap();
        let find = |v: &Value| v["ledgers"].as_array().unwrap().iter().find(|l| l["name"] == "Interest income").cloned().unwrap();
        let l = find(&o.year(year).await);
        o.act(&o.maker, "confirm", json!({"year": year, "ids": [l["id"]], "code": "IA_PL004"})).await.unwrap();
        if year == last {
            o.act(&o.maker, "category", json!({"year": year, "id": l["id"], "category": "operating"})).await.unwrap();
        } else {
            assert_eq!(find(&o.year(year).await)["category"], "operating");
        }
    }
    let v = o.year(y).await;
    assert_eq!(v["new_format_applies"], true);
    assert!(v["gates"].as_array().unwrap().iter().any(|g| g["label"] == "Format" && g["ok"] == false));
}

/// The file on the disk is of no use without the key: not the database, not a backup, not one of an earlier version.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_is_encrypted_on_the_disk() {
    let o = Office::new("encrypted").await;
    let key = o.act(&o.checker, "recovery_key", json!({})).await.unwrap()["key"].as_str().unwrap().to_string();
    let backup = o.act(&o.checker, "backup_now", json!({})).await.unwrap()["file"].as_str().unwrap().to_string();
    // The program holds the file while it runs, so a copy is looked at.
    let copy = o.file.with_extension("copy");
    std::fs::copy(&o.file, &copy).unwrap();
    for file in [copy, backup.into()] {
        let bytes = std::fs::read(&file).unwrap();
        assert!(bytes.len() > 4096 && !bytes.starts_with(b"SQLite format 3") && !bytes.windows(4).any(|w| w == b"Asha"), "{}", file.display());
        let c = rusqlite::Connection::open(&file).unwrap();
        assert!(c.query_row("SELECT count(*) FROM users", [], |r| r.get::<_, i64>(0)).is_err(), "it does not open without the key");
        let c = rusqlite::Connection::open(&file).unwrap();
        c.execute_batch(&format!("PRAGMA key = \"x'{key}'\";")).unwrap();
        assert_eq!(c.query_row("SELECT count(*) FROM users", [], |r| r.get::<_, i64>(0)).unwrap(), 2);
    }
    // A plain database of the first version is encrypted when it is opened, with everything in it.
    let old = std::env::temp_dir().join(format!("finstruct-test-old-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&old);
    let c = db::prepare(rusqlite::Connection::open(&old).unwrap()).unwrap();
    db::audit(&c, "Asha", None, "Made before encryption", "").unwrap();
    drop(c);
    assert!(std::fs::read(&old).unwrap().starts_with(b"SQLite format 3"));
    let c = db::open(&old).unwrap();
    assert!(db::audit_break(&c).unwrap().is_none());
    assert_eq!(c.query_row("SELECT count(*) FROM audit", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    drop(c);
    assert!(!std::fs::read(&old).unwrap().starts_with(b"SQLite format 3"));
    // Another computer: the wrong key is refused, the recovery key opens it.
    let folder = std::env::temp_dir().join(format!("finstruct-test-moved-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let moved = folder.join("finstruct.db");
    let c = rusqlite::Connection::open(&moved).unwrap();
    c.execute_batch(&format!("PRAGMA key = \"x'{}'\"; CREATE TABLE t(a);", "ab".repeat(32))).unwrap();
    drop(c);
    assert!(db::open(&moved).unwrap_err().contains("its key is not on this computer"));
    std::fs::write(folder.join("recovery-key.txt"), "cd".repeat(32)).unwrap();
    assert!(db::open(&moved).unwrap_err().contains("does not belong"));
    for f in [&old, &moved] {
        let _ = std::fs::remove_file(f);
    }
}

#[tokio::test]
async fn the_test_tracker_keeps_what_a_person_found() {
    let o = Office::new("trial").await;
    let list = |v: &Value| v["trial"].as_array().unwrap().clone();
    let all = list(&call(&o.app, "GET", "/api/state", &o.maker, None, &[]).await.1);
    assert!(all.len() > 20 && all.iter().all(|t| t["result"] == "" && !t["do"].as_array().unwrap().is_empty() && !t["see"].as_array().unwrap().is_empty()));
    assert!(o.act(&o.maker, "trial", json!({"test": "Z9", "result": "passed"})).await.is_err(), "a test that is not on the list");
    assert!(o.act(&o.maker, "trial", json!({"test": "B2", "result": "failed", "note": " "})).await.is_err(), "a failed test needs a note");
    o.act(&o.maker, "trial", json!({"test": "B2", "result": "failed", "note": "=1+1 \"quoted\""})).await.unwrap();
    o.act(&o.checker, "trial", json!({"test": "A1", "result": "passed"})).await.unwrap();
    let all = list(&call(&o.app, "GET", "/api/state", &o.checker, None, &[]).await.1);
    let one = |id: &str| all.iter().find(|t| t["id"] == id).unwrap().clone();
    assert_eq!((one("A1")["result"].as_str(), one("B2")["by"].as_str()), (Some("passed"), Some("Asha")));
    let r = o.app.clone().oneshot(Request::builder().uri("/api/trial").header("host", "127.0.0.1:7118").header("cookie", &o.maker).body(Body::empty()).unwrap()).await.unwrap();
    let text = String::from_utf8(r.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(text.contains("\"Failed\",\"'=1+1 \"\"quoted\"\"\""), "{text}");
    assert_eq!(call(&o.app, "GET", "/api/trial", "", None, &[]).await.0, 401);
}

/// The files that go out with the program do what the user guide says of them.
#[tokio::test]
async fn the_test_files_behave_as_the_guide_says() {
    use finstruct_engine::tb;
    let read = |name: &str, limit| tb::read_within(&std::fs::read(format!("{}/../../tests/files/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap(), name, limit);
    let good = read("1 Tallies.csv", 0).unwrap();
    assert_eq!((good.rows.len(), good.rows.iter().map(|r| r.cy).sum::<i64>()), (92, 0));
    assert!(read("2 Out by Rs 2.csv", 0).is_err());
    assert_eq!(read("2 Out by Rs 2.csv", 300).unwrap().rows.iter().map(|r| r.cy).sum::<i64>(), 200);
    assert!(read("3 Does not tally - out by Rs 73,70,000.csv", 300).unwrap_err().join(" ").contains("73,70,000"));
}

fn sent(name: &str) -> Value {
    use base64::Engine;
    let path = format!("{}/../../tests/data/formats/{name}", env!("CARGO_MANIFEST_DIR"));
    json!(base64::engine::general_purpose::STANDARD.encode(std::fs::read(path).unwrap()))
}

/// The user's trial balances from start to finish, with totals added from the file's own account types.
#[tokio::test]
async fn every_format_goes_from_the_trial_balance_to_a_signed_year() {
    let o = Office::new("formats").await;
    // What a person chooses for the names that the agents hold: ledger, words of the head.
    let person: [(&str, &str, &str, &[(&str, &str)]); 4] = [
        (
            "llp",
            "LLP",
            "",
            &[
                ("Bank Balance", "Balances with banks — current accounts"),
                ("Professional Fees Income", "Sale of services"),
                ("Employee Cost", "Salaries, wages and bonus"),
                ("Depreciation and Amortization", "Depreciation on tangible assets"),
                ("Current Year Loss", "Partners' current account"),
            ],
        ),
        ("prop", "PROPRIETORSHIP", "", &[("Current Year Loss", "Balance at the beginning of the year")]),
        (
            "part",
            "PARTNERSHIP",
            "",
            &[("Inventory", "Stock-in-trade"), ("Manufacturing Expenses", "Administrative and other expenses"), ("Current Year Loss", "Capital accounts (fluctuating)")],
        ),
        (
            "div1",
            "COMPANY",
            "I",
            &[
                ("Term Loan from Bank", "Long-term borrowings: Term loans from banks"),
                ("Current Maturity of Long Term Debt", "Current maturities of long-term debt"),
                ("CSR Payable", "Other payables"),
                ("Investments in Equity Shares (Unquoted)", "Investment in equity instruments"),
                ("Revenue from Operations - Domestic", "Sale of products"),
                ("Revenue from Operations - Export", "Sale of products"),
                ("Current Year Loss", "Surplus in the Statement of Profit and Loss"),
            ],
        ),
    ];
    for (id, entity, division, choices) in person {
        let name = format!("{id}_one_year.csv");
        let c = o.act(&o.maker, "client_save", json!({"name": format!("Test {id}"), "entity": entity, "division": division})).await.unwrap()["client"].clone();
        let y = o.act(&o.maker, "year_new", json!({"client": c, "year_end": 2026, "unit": "rupee"})).await.unwrap()["year"].as_i64().unwrap();
        o.act(&o.maker, "tb_file", json!({"year": y, "name": name, "data": sent(&name)})).await.unwrap();
        o.act(&o.maker, "tb_accept", json!({"year": y})).await.unwrap();
        let v = o.year(y).await;
        assert!(v["kind"] == id, "{}", v["kind"]);
        assert!(o.act(&o.maker, "confirm", json!({"year": y, "ids": [v["ledgers"][0]["id"]], "code": "IA_AS008"})).await.unwrap_err().1.contains("Choose a head"));
        for l in v["ledgers"].as_array().unwrap() {
            let chosen = choices.iter().find(|x| l["name"] == x.0);
            assert_eq!(l["status"] == "held", chosen.is_some(), "{id}: {} is {}", l["name"], l["status"]);
            let code = chosen.map(|x| {
                let heads = v["heads"].as_array().unwrap();
                heads.iter().find(|h| h["head"].as_str().unwrap().contains(x.1)).unwrap_or_else(|| panic!("{id}: no head {}", x.1))["code"].clone()
            });
            o.act(&o.maker, "confirm", json!({"year": y, "ids": [l["id"]], "code": code})).await.unwrap();
        }
        // The totals, from the file alone.
        let mut r = csv::Reader::from_path(format!("{}/../../tests/data/formats/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let (mut assets, mut result) = (0i64, 0i64);
        for row in r.records().map(Result::unwrap) {
            let net = (row[4].parse::<f64>().unwrap() * 100.0).round() as i64 - (row[5].parse::<f64>().unwrap() * 100.0).round() as i64;
            match &row[2] {
                t if t.ends_with("Asset") => assets += net,
                "Income" | "Expense" => result -= net,
                _ => {}
            }
        }
        let v = o.year(y).await;
        let value =
            |sheet: &str, key: &str| v["pack"][sheet]["lines"].as_array().unwrap().iter().find(|l| l["key"] == key).unwrap_or_else(|| panic!("{id} {key}"))["cy"].as_i64().unwrap();
        assert_eq!(value("bs", "bs.assets"), assets, "{id}: assets");
        assert_eq!(value("bs", "bs.el"), assets, "{id}: the other side");
        assert_eq!(value("pl", "pl.pat"), result, "{id}: result");
        assert!(v["asks"].as_array().unwrap().iter().any(|a| a["key"] == "py.none"), "{id}: last year is missing, so a person is asked");
        let shut: Vec<_> = v["gates"].as_array().unwrap().iter().filter(|g| g["ok"] == false).map(|g| g["label"].clone()).collect();
        assert!(shut.iter().all(|g| ["Notes and facts", "Balances on the wrong side", "Cash flow"].contains(&g.as_str().unwrap())), "{id}: {shut:?}");
        println!("{id}: assets {assets}, result {result}, open {shut:?}");
        // The cash flow of a first year may be left out with a reason, and comes back.
        assert!(o.act(&o.maker, "fact", json!({"year": y, "key": "cf.omit", "value": " "})).await.is_err());
        o.act(&o.maker, "fact", json!({"year": y, "key": "cf.omit", "value": "A small entity"})).await.unwrap();
        let v = o.year(y).await;
        assert!(v["cash_flow_left_out"] == "A small entity" && v["pack"]["cfs"]["lines"].as_array().unwrap().is_empty());
        // Every open fact and table, then a signature.
        for w in v["wrong_side"].as_array().unwrap() {
            o.act(&o.maker, "keep_side", json!({"year": y, "id": w["id"], "reason": "As in the books"})).await.unwrap();
        }
        for a in v["asks"].as_array().unwrap().iter().filter(|a| a["value"].is_null() && a["optional"] == false) {
            let value = if a["kind"] == "text" { "Nil" } else { "1000" };
            o.act(&o.maker, "fact", json!({"year": y, "key": a["key"], "value": value})).await.unwrap();
        }
        for t in v["pack"]["notes"].as_array().unwrap().iter().flat_map(|n| n["tables"].as_array().into_iter().flatten()) {
            let _ = o.act(&o.maker, "fact", json!({"year": y, "key": format!("skip:{}", t["id"].as_str().unwrap()), "value": "Not needed for the test"})).await;
        }
        o.act(&o.maker, "submit", json!({"year": y})).await.unwrap_or_else(|e| panic!("{id}: {e:?}"));
        o.act(&o.checker, "lock", json!({"year": y})).await.unwrap_or_else(|e| panic!("{id}: {e:?}"));
        // The kind of entity cannot change under a trial balance.
        o.act(&o.checker, "unlock", json!({"year": y, "reason": "Test"})).await.unwrap();
        assert!(o.act(&o.maker, "client_save", json!({"id": c, "name": format!("Test {id}"), "entity": "TRUST"})).await.unwrap_err().1.contains("cannot change"));
    }
}

/// The user's two LLP files that do not tally are there to be stopped: nothing comes in, and nothing can be approved or locked.
#[tokio::test]
async fn a_file_that_does_not_tally_is_never_approved_or_locked() {
    let o = Office::new("untallied").await;
    let c = o.act(&o.maker, "client_save", json!({"name": "An LLP", "entity": "LLP"})).await.unwrap()["client"].clone();
    let y = o.act(&o.maker, "year_new", json!({"client": c, "year_end": 2026, "unit": "lakh"})).await.unwrap()["year"].as_i64().unwrap();
    for (file, out) in [("llp_small_does_not_tally.xlsx", "73,70,000"), ("llp_big_does_not_tally.xlsx", "1,68,00,000")] {
        let r = o.act(&o.maker, "tb_file", json!({"year": y, "name": file, "data": sent(file)})).await.unwrap();
        assert!(r["errors"].to_string().contains(out), "{r}");
        assert!(o.act(&o.maker, "tb_accept", json!({"year": y})).await.is_err());
        assert!(o.act(&o.maker, "submit", json!({"year": y})).await.is_err());
        assert!(o.act(&o.checker, "lock", json!({"year": y})).await.is_err());
        let v = o.year(y).await;
        assert!(v["ledgers"].as_array().unwrap().is_empty() && v["locked"].is_null() && v["stage"]["next"] == "Trial balance is out of balance");
    }
}

/// The sample company, signed by the reviewer, for what comes after the lock.
#[tokio::test]
async fn reports_need_answers_an_opinion_and_two_people() {
    let o = Office::new("reports").await;
    let y = o.mapped().await;
    let view = || async { o.get(&format!("/api/reports/{y}")).await.1 };
    let v = view().await;
    assert_eq!(v["reports"].as_array().unwrap().len(), 3);
    assert!(v["reports"][0]["gaps"].as_array().unwrap().len() > 10 && v["decisions"].as_array().unwrap().iter().any(|d| d["yes"].is_null()));
    // Figures are offered from the statements. None is taken by itself.
    let capital = |v: &Value| v["questions"].as_array().unwrap().iter().find(|q| q["key"] == "paid_up_capital").unwrap()["answer"].clone();
    assert!(capital(&v).is_null(), "nothing is taken by itself");
    assert!(v["offers"].as_array().unwrap().iter().any(|x| x["key"] == "paid_up_capital" && x["value"] == 10_000_000_000_i64));

    // Who may do what.
    let one = json!({"year": y, "answers": {"paid_up_capital": "10,00,00,000"}, "source": "Register"});
    assert_eq!(o.act(&o.checker, "answers", one.clone()).await.unwrap_err().0, 403);
    o.act(&o.maker, "answers", one).await.unwrap();
    assert_eq!(capital(&view().await)["value"], 10_000_000_000_i64);
    let clean = json!({"opinion": "unmodified"});
    assert_eq!(o.act(&o.maker, "opinion", json!({"year": y, "decision": clean})).await.unwrap_err().0, 403);
    assert!(o.act(&o.checker, "opinion", json!({"year": y, "decision": {"opinion": "qualified"}})).await.is_err(), "a modified opinion without its basis");
    // One wrong answer keeps all of them out.
    assert!(o.act(&o.maker, "answers", json!({"year": y, "answers": {"is_opc": false, "report_date": "31-02-2026"}})).await.is_err());
    assert!(!view().await["questions"].as_array().unwrap().iter().any(|q| q["key"] == "is_opc" && !q["answer"].is_null()));
    assert!(o.act(&o.maker, "answers", json!({"year": y, "answers": {"opinion": {"opinion": "unmodified"}}})).await.is_err(), "the opinion is not an answer");

    // The opinion holds only for the figures it was given on.
    o.act(&o.checker, "opinion", json!({"year": y, "decision": clean})).await.unwrap();
    assert_eq!(view().await["stale"], false);
    let l = o.year(y).await["ledgers"][0]["id"].clone();
    let code = o.year(y).await["ledgers"][0]["code"].clone();
    o.act(&o.maker, "unconfirm", json!({"year": y, "id": l})).await.unwrap();
    o.act(&o.maker, "confirm", json!({"year": y, "ids": [l], "code": code})).await.unwrap();
    assert_eq!(view().await["stale"], false, "the same books again");
    o.act(&o.maker, "unit", json!({"year": y, "unit": "crore"})).await.unwrap();
    let v = view().await;
    assert!(v["stale"] == true && v["reports"][0]["gaps"].as_array().unwrap().iter().any(|g| g["label"].as_str().unwrap().contains("opinion")));

    // No signature before the year is locked, and a draft says that it is one.
    let e = o.act(&o.checker, "report_sign", json!({"year": y, "kind": "notice"})).await.unwrap_err();
    assert!(e.1.contains("not answered") && e.1.contains("locked first"), "{}", e.1);
    assert_eq!(o.act(&o.maker, "report_sign", json!({"year": y, "kind": "notice"})).await.unwrap_err().0, 403);
    assert_eq!(o.get(&format!("/api/out/{y}/board/docx")).await.0, 200);
    assert_eq!(o.get(&format!("/api/out/{y}/other/docx")).await.0, 400);
    assert_eq!(call(&o.app, "GET", &format!("/api/reports/{y}"), "", None, &[]).await.0, 401);
    let trail = o.get(&format!("/api/audit/{y}")).await.1;
    assert!(trail.as_array().unwrap().iter().any(|r| r["action"] == "Report answers" && r["detail"].as_str().unwrap().contains("From: Register")));
}

#[tokio::test]
async fn a_quoted_provision_is_kept_and_recalled_without_the_client() {
    let o = Office::new("library").await;
    let y = o.mapped().await;
    let lib = o.get("/api/library").await.1;
    assert_eq!(lib.as_array().unwrap().len(), 232);
    assert_eq!(call(&o.app, "GET", "/api/library", "", None, &[]).await.0, 401);
    let v = o.year(y).await;
    assert!(v["study"]["fits"]["Trade receivables"].as_array().unwrap().iter().any(|e| e == "SCH3-D2-011"));
    assert!(v["study"]["recalled"].as_object().unwrap().is_empty());

    let quote = |year: i64, note: &str, entry: &str| json!({"year": year, "note": note, "entry": entry, "remark": "Meridian's own ageing"});
    assert_eq!(o.act(&o.checker, "quote", quote(y, "Trade receivables", "SCH3-D2-011")).await.unwrap_err().0, 403);
    assert!(o.act(&o.maker, "quote", quote(y, "No such note", "SCH3-D2-011")).await.is_err());
    assert!(o.act(&o.maker, "quote", quote(y, "Trade receivables", "SCH3-D2-999")).await.is_err());
    assert_eq!(o.get(&format!("/api/out/{y}/provisions/docx")).await.0, 400);
    o.act(&o.maker, "quote", quote(y, "Trade receivables", "SCH3-D2-011")).await.unwrap();
    assert!(o.act(&o.maker, "quote", quote(y, "Trade receivables", "SCH3-D2-011")).await.is_err(), "twice beside one note");
    let q = o.year(y).await["study"]["quotes"][0].clone();
    assert!(q["entry"]["version"] == 1 && q["by"].is_string());
    assert_eq!(o.get(&format!("/api/out/{y}/provisions/docx")).await.0, 200);

    // Another year of another client: only the kind of disclosure and the entry come across.
    let c = o.act(&o.maker, "client_save", json!({"name": "Second Limited", "entity": "COMPANY", "division": "II"})).await.unwrap()["client"].as_i64().unwrap();
    let z = o.act(&o.maker, "year_new", json!({"client": c, "year_end": 2026, "unit": "lakh"})).await.unwrap()["year"].as_i64().unwrap();
    let data = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, "Ledger,Closing,Last year\nCustomers,1000,800\nShares issued,-1000,-800\n");
    o.act(&o.maker, "tb_file", json!({"year": z, "name": "tb.csv", "data": data})).await.unwrap();
    o.act(&o.maker, "tb_accept", json!({"year": z})).await.unwrap();
    let v = o.year(z).await;
    let ledgers = v["ledgers"].as_array().unwrap();
    for (l, group) in ledgers.iter().zip(["Trade receivables", "Equity share capital"]) {
        let code = v["heads"].as_array().unwrap().iter().find(|h| h["head"].as_str().unwrap().starts_with(group)).unwrap_or_else(|| panic!("{group}"))["code"].clone();
        o.act(&o.maker, "confirm", json!({"year": z, "ids": [l["id"]], "code": code})).await.unwrap();
    }
    let v = o.year(z).await;
    let seen = v["study"]["recalled"].to_string();
    assert_eq!(v["study"]["recalled"]["Trade receivables"][0], json!({"entry": "SCH3-D2-011", "times": 1, "same_client": false}));
    assert!(!seen.contains("Meridian"));
    assert!(v["steps"].to_string().contains("1 provision quoted before"));
    o.act(&o.maker, "quote_aside", quote(z, "Trade receivables", "SCH3-D2-011")).await.unwrap();
    let v = o.year(z).await;
    assert!(v["study"]["recalled"].as_object().unwrap().is_empty() && v["study"]["quotes"].as_array().unwrap().is_empty());

    // The official text: only an address of the library, by its place in it.
    let link = |b: Value| call(&o.app, "POST", "/api/official", &o.maker, Some(b), &[]);
    assert!(link(json!({"entry": "SCH3-D2-011", "link": 0})).await.1["url"].as_str().unwrap().starts_with("https://www.incometaxindia.gov.in/"));
    assert_eq!(link(json!({"entry": "https://example.com", "link": 0})).await.0, 400);
    let id = q["id"].clone();
    assert!(o.act(&o.maker, "unquote", json!({"year": z, "id": id})).await.is_err(), "a quote of another year");
    o.act(&o.maker, "unquote", json!({"year": y, "id": id})).await.unwrap();
}
