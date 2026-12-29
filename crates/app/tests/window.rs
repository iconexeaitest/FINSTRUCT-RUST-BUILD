//! The installed program: its window talks to it without an address, and a person decides where the data lives.
use axum::http::Request;
use finstruct::{db, place, web::App, window::Door};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn fresh(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("finstruct-window-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn start(home: &Path) -> Door {
    Door::new(App::in_window(place::open(home).unwrap(), home.into(), Box::new(|| Some("/picked".into())), Box::new(|_| Ok(()))), home.join("downloads"), None)
}

async fn ask(d: &Door, path: &str, body: Option<Value>) -> (u16, Value) {
    let mut r = Request::builder().uri(format!("http://finstruct.localhost{path}")).method(if body.is_some() { "POST" } else { "GET" });
    if body.is_some() {
        r = r.header("x-finstruct", "1").header("content-type", "application/json");
    }
    let a = d.answer(r.body(body.map_or(vec![], |b| b.to_string().into_bytes())).unwrap()).await;
    assert!(a.headers().get("set-cookie").is_none(), "the page never sees the sign-in");
    (a.status().as_u16(), serde_json::from_slice(a.body()).unwrap_or(Value::Null))
}

fn people(folder: &str) -> Value {
    json!({"folder": folder, "preparer": {"name": "Asha", "password": "prepare-2026"}, "reviewer": {"name": "Vikram", "password": "review-2026x"}})
}

async fn sign_in(d: &Door, name: &str, password: &str) {
    assert_eq!(ask(d, "/api/login", Some(json!({"name": name, "password": password}))).await.0, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_window_works_without_an_address() {
    let home = fresh("door");
    let d = start(&home);
    let page = d.answer(Request::builder().uri("http://finstruct.localhost/").body(vec![]).unwrap()).await;
    assert!(page.status().is_success() && String::from_utf8_lossy(page.body()).contains("FinStruct"));
    assert!(page.headers().contains_key("content-security-policy"));
    assert_eq!(ask(&d, "/api/setup", Some(people(""))).await.0, 200);
    assert!(ask(&d, "/api/state", None).await.1["user"].is_null());
    sign_in(&d, "Asha", "prepare-2026").await;
    assert_eq!(ask(&d, "/api/state", None).await.1["user"]["name"], "Asha");
    assert_eq!(ask(&d, "/api/template?format=LLP", None).await.0, 200);
    // A file goes to the downloads folder, and never over another one.
    let first = ask(&d, "/api/trial", None).await.1["saved"].as_str().unwrap().to_string();
    // The same file again needs no second copy.
    assert_eq!(ask(&d, "/api/trial", None).await.1["saved"], first);
    std::fs::write(&first, "A person's own changes").unwrap();
    let second = ask(&d, "/api/trial", None).await.1["saved"].as_str().unwrap().to_string();
    assert!(first.ends_with("FinStruct test results.csv") && second.ends_with("FinStruct test results (2).csv"), "{first} {second}");
    assert_eq!(std::fs::read(first).unwrap(), b"A person's own changes");
    // A change without the mark of the screens is refused here too.
    let r = d.answer(Request::builder().method("POST").uri("/api/logout").body(vec![]).unwrap()).await;
    assert_eq!(r.status(), 403);
    ask(&d, "/api/logout", Some(json!({}))).await;
    assert!(ask(&d, "/api/state", None).await.1["user"].is_null());
}

/// A file that Windows should encrypt is saved, and the person is told when it is not encrypted.
#[tokio::test(flavor = "multi_thread")]
async fn a_saved_file_that_is_not_encrypted_says_so() {
    let home = fresh("sealed");
    let d = start(&home);
    ask(&d, "/api/setup", Some(people(""))).await;
    sign_in(&d, "Vikram", "review-2026x").await;
    assert!(ask(&d, "/api/trial", None).await.1["problem"].is_null());
    let mut s = ask(&d, "/api/state", None).await.1["office"]["settings"].clone();
    s["encrypt_files"] = json!(true);
    assert_eq!(ask(&d, "/api/do/settings_save", Some(json!({"settings": s}))).await.0, 200);
    let v = ask(&d, "/api/trial", None).await.1;
    assert!(Path::new(v["saved"].as_str().unwrap()).exists());
    if !cfg!(windows) {
        assert!(v["problem"].as_str().unwrap().contains("not encrypted"), "{v}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_decides_where_the_data_lives() {
    let (home, first, second) = (fresh("home"), fresh("first"), fresh("second"));
    let text = |p: &Path| p.display().to_string();
    let d = start(&home);
    assert_eq!(ask(&d, "/api/state", None).await.1["folder"], text(&home));
    assert_eq!(ask(&d, "/api/pick_folder", Some(json!({}))).await.1["folder"], "/picked");
    let refused = ask(&d, "/api/setup", Some(people("clients"))).await;
    assert!(refused.0 == 400 && refused.1["error"].as_str().unwrap().contains("full path"));

    // At the first start, before anyone is set up. Nothing is left behind.
    assert_eq!(ask(&d, "/api/setup", Some(people(&text(&first)))).await.0, 200);
    assert!(first.join("finstruct.db").exists() && !home.join("finstruct.db").exists());
    sign_in(&d, "Asha", "prepare-2026").await;
    let y = ask(&d, "/api/do/sample", Some(json!({}))).await.1["year"].as_i64().unwrap();
    let ledgers = ask(&d, &format!("/api/year/{y}"), None).await.1["ledgers"].as_array().unwrap().len();
    assert!(ledgers > 20);

    // Later, by the reviewer only. The sign-in holds and everything is there.
    let to = json!({"folder": text(&second)});
    assert_eq!(ask(&d, "/api/move_data", Some(to.clone())).await.0, 403);
    sign_in(&d, "Vikram", "review-2026x").await;
    assert_eq!(ask(&d, "/api/move_data", Some(to)).await.0, 200);
    let s = ask(&d, "/api/state", None).await.1;
    assert_eq!((&s["office"]["data"], &s["audit_ok"]), (&json!(text(&second)), &json!(true)));
    assert_eq!(ask(&d, &format!("/api/year/{y}"), None).await.1["ledgers"].as_array().unwrap().len(), ledgers);
    // The old file stays under another name, so it is not taken for the live one.
    let left: Vec<String> = std::fs::read_dir(&first).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).filter(|n| n.ends_with(".db")).collect();
    assert!(left.len() == 1 && left[0].starts_with("finstruct moved"), "{left:?}");

    // A folder with data in it is never written over.
    let other = fresh("other");
    std::fs::write(other.join("finstruct.db"), "someone's data").unwrap();
    let r = ask(&d, "/api/move_data", Some(json!({"folder": text(&other)}))).await;
    assert!(r.0 == 400 && r.1["error"].as_str().unwrap().contains("already holds"));
    assert_eq!(std::fs::read(other.join("finstruct.db")).unwrap(), b"someone's data");

    // The next start finds the folder. When its drive is away, nothing new is made in its place.
    drop(d);
    let d = start(&home);
    assert_eq!(ask(&d, "/api/state", None).await.1["setup"], false);
    drop(d);
    let away = second.with_extension("away");
    let _ = std::fs::remove_dir_all(&away);
    std::fs::rename(&second, &away).unwrap();
    assert!(place::missing(&home) && place::open(&home).unwrap_err().contains("connect the drive"));
    assert!(!second.exists());

    // A new installation can go on with data that is already there.
    let home = fresh("new-home");
    let d = start(&home);
    assert_eq!(ask(&d, "/api/open_data", Some(json!({"folder": text(&home.join("nothing"))}))).await.0, 400);
    assert_eq!(ask(&d, "/api/open_data", Some(json!({"folder": text(&away)}))).await.0, 200);
    sign_in(&d, "Asha", "prepare-2026").await;
    assert_eq!(ask(&d, &format!("/api/year/{y}"), None).await.1["ledgers"].as_array().unwrap().len(), ledgers);
    assert_eq!(ask(&d, "/api/open_data", Some(json!({"folder": text(&away)}))).await.0, 400, "not once people are set up");
    drop(d);
    assert!(db::audit_break(&db::open(&away.join("finstruct.db")).unwrap()).unwrap().is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_practice_office_is_apart_from_the_own_office() {
    let home = fresh("practice");
    let d = start(&home);
    let practice = |on: bool| Some(json!({ "on": on }));
    // It opens before anybody is set up, and going back leaves the first start as it was.
    assert_eq!(ask(&d, "/api/practice", practice(true)).await.0, 200);
    let s = ask(&d, "/api/state", None).await.1;
    assert_eq!((&s["practice"], &s["setup"], &s["user"]), (&json!(true), &json!(false), &Value::Null));
    assert_eq!(ask(&d, "/api/practice", practice(false)).await.0, 200);
    let s = ask(&d, "/api/state", None).await.1;
    assert_eq!((&s["practice"], &s["setup"], &s["sign_ins"]), (&json!(false), &json!(true), &Value::Null));

    // The printed passwords cannot protect the own office.
    let mut known = people("");
    known["preparer"]["password"] = json!("Prepare@2026");
    let r = ask(&d, "/api/setup", Some(known)).await;
    assert!(r.0 == 400 && r.1["error"].as_str().unwrap().contains("practice office"));
    assert_eq!(ask(&d, "/api/setup", Some(people(""))).await.0, 200);
    let r = ask(&d, "/api/login", Some(json!({"name": "Preparer", "password": "Prepare@2026"}))).await;
    assert!(r.0 == 401 && r.1["error"].as_str().unwrap().contains("practice office"));
    sign_in(&d, "Asha", "prepare-2026").await;
    let own = ask(&d, "/api/do/sample", Some(json!({}))).await.1["year"].as_i64().unwrap();

    // The change signs everybody out, and each office has its own people, clients and audit trail.
    assert_eq!(ask(&d, "/api/practice", practice(true)).await.0, 200);
    assert_eq!(ask(&d, &format!("/api/year/{own}"), None).await.0, 401);
    assert_eq!(ask(&d, "/api/login", Some(json!({"name": "Asha", "password": "prepare-2026"}))).await.0, 401);
    for p in finstruct::people::PRACTICE {
        sign_in(&d, p.0, p.2).await;
        let s = ask(&d, "/api/state", None).await.1;
        assert_eq!((&s["user"]["role"], s["clients"].as_array().unwrap().len(), &s["audit_ok"]), (&json!(p.1), 7, &json!(true)));
        // No key, no connection, no move, and the sign-ins stay as printed.
        for a in [
            "recovery_key",
            "key_change",
            "ai_key",
            "ai_key_drop",
            "ai_test",
            "ai_suggest",
            "tally_companies",
            "tally_tb",
            "zoho_connect",
            "zoho_forget",
            "zoho_orgs",
            "zoho_tb",
            "zoho_reports",
        ] {
            let r = ask(&d, &format!("/api/do/{a}"), Some(json!({}))).await;
            assert!(r.0 == 403 && r.1["error"].as_str().unwrap().contains("own office"), "{a}: {r:?}");
        }
        assert_ne!(ask(&d, "/api/move_data", Some(json!({"folder": home.join("elsewhere").display().to_string()}))).await.0, 200);
        assert_eq!(ask(&d, "/api/password", Some(json!({"old": p.2, "new": "another-one-2026"}))).await.0, 400);
    }
    assert_eq!(ask(&d, "/api/reset", Some(json!({"name": "Preparer", "key": db::key(), "password": "another-one-2026"}))).await.0, 400);
    sign_in(&d, "Preparer", "Prepare@2026").await;
    assert_eq!(ask(&d, "/api/do/sample", Some(json!({}))).await.0, 200);

    // Back in the own office, and after a new start, everything is as it was left.
    assert_eq!(ask(&d, "/api/practice", practice(false)).await.0, 200);
    assert!(ask(&d, "/api/state", None).await.1["user"].is_null());
    drop(d);
    let d = start(&home);
    assert_eq!(ask(&d, "/api/state", None).await.1["practice"], false);
    sign_in(&d, "Asha", "prepare-2026").await;
    assert_eq!(ask(&d, &format!("/api/year/{own}"), None).await.0, 200);
    ask(&d, "/api/practice", practice(true)).await;
    sign_in(&d, "Reviewer", "Review@2026").await;
    assert_eq!(ask(&d, "/api/state", None).await.1["clients"].as_array().unwrap().len(), 7, "the practice work is kept too");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_password_can_be_changed_and_reset() {
    let home = fresh("passwords");
    let d = start(&home);
    let change = |old: &str, new: &str| Some(json!({"old": old, "new": new}));
    let reset = |name: &str, key: &str, password: &str| Some(json!({"name": name, "key": key, "password": password}));
    let key = db::key().unwrap();
    assert_eq!(ask(&d, "/api/setup", Some(people(""))).await.0, 200);
    assert_eq!(ask(&d, "/api/state", None).await.1["people"], json!([{"name": "Asha", "role": "preparer"}, {"name": "Vikram", "role": "reviewer"}]));
    assert_eq!(ask(&d, "/api/password", change("prepare-2026", "prepare-2027")).await.0, 401, "only after signing in");

    sign_in(&d, "Asha", "prepare-2026").await;
    for (old, new, status) in [("wrong-one-26", "prepare-2027", 403), ("prepare-2026", "short", 400), ("prepare-2026", "Review@2026", 400), ("prepare-2026", "prepare-2026", 400)] {
        assert_eq!(ask(&d, "/api/password", change(old, new)).await.0, status, "{old} to {new}");
    }
    assert_eq!(ask(&d, "/api/password", change("prepare-2026", "prepare-2027")).await.0, 200);
    assert_eq!(ask(&d, "/api/state", None).await.1["user"]["name"], "Asha", "the person stays signed in");
    assert_eq!(ask(&d, "/api/login", Some(json!({"name": "Asha", "password": "prepare-2026"}))).await.0, 401);

    // The recovery key sets a new password for either person, and ends that person's sign-in.
    sign_in(&d, "Asha", "prepare-2027").await;
    let wrong = "0".repeat(64);
    for (name, k, password, status) in
        [("Asha", wrong.as_str(), "prepare-2028", 403), ("Asha", "", "prepare-2028", 403), ("Nobody", key.as_str(), "prepare-2028", 400), ("Asha", key.as_str(), "short", 400)]
    {
        assert_eq!(ask(&d, "/api/reset", reset(name, k, password)).await.0, status, "{name}");
    }
    assert!(!ask(&d, "/api/state", None).await.1["user"].is_null());
    let spaced = format!(" {} {}\n", key[..32].to_uppercase(), &key[32..]);
    assert_eq!(ask(&d, "/api/reset", reset("Asha", &spaced, "prepare-2028")).await.0, 200);
    assert!(ask(&d, "/api/state", None).await.1["user"].is_null());
    sign_in(&d, "Asha", "prepare-2028").await;
    sign_in(&d, "Vikram", "review-2026x").await;

    // Guessing the key is slowed like guessing a password, and the practice office does not end the wait.
    for _ in 0..5 {
        assert_eq!(ask(&d, "/api/reset", reset("Asha", &wrong, "prepare-2029")).await.0, 403);
    }
    ask(&d, "/api/practice", Some(json!({"on": true}))).await;
    assert_eq!(ask(&d, "/api/login", Some(json!({"name": "Preparer", "password": "Prepare@2026"}))).await.0, 429);
    ask(&d, "/api/practice", Some(json!({"on": false}))).await;
    assert_eq!(ask(&d, "/api/reset", reset("Asha", &key, "prepare-2029")).await.0, 429);
    drop(d);

    // Both changes are in the audit trail, without a password or the key.
    let c = db::open(&home.join("finstruct.db")).unwrap();
    let rows: Vec<String> =
        c.prepare("SELECT who||': '||detail FROM audit WHERE action='Password changed' ORDER BY id").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    assert_eq!(rows, ["Asha: By the person", "Asha: With the recovery key, at the sign-in screen"]);
    assert!(db::audit_break(&c).unwrap().is_none());

    // An office of an earlier version may use a printed password. It opens, and the screens are told to ask for another.
    let p = db::open(&home.join("practice office").join("finstruct.db")).unwrap();
    let printed: String = p.query_row("SELECT secret FROM users WHERE role='preparer'", [], |r| r.get(0)).unwrap();
    c.execute("UPDATE users SET secret=?1 WHERE role='preparer'", [printed]).unwrap();
    drop((c, p));
    let d = start(&home);
    assert_eq!(ask(&d, "/api/login", Some(json!({"name": "Asha", "password": "Prepare@2026"}))).await.1["published"], true);
    assert_eq!(ask(&d, "/api/login", Some(json!({"name": "Vikram", "password": "review-2026x"}))).await.1["published"], false);
}

/// Version 4.1 kept the sample's trial balance in memory until a person accepted it. Whoever closed the program,
/// signed in to the other office or came as the reviewer found an empty year, and asking again did not bring it back.
#[tokio::test(flavor = "multi_thread")]
async fn the_samples_are_there_with_their_figures() {
    let home = fresh("samples");
    let d = start(&home);
    let practice = |on: bool| Some(json!({ "on": on }));
    ask(&d, "/api/practice", practice(true)).await;
    // The reviewer sees them as well, although only the preparer adds clients.
    sign_in(&d, "Reviewer", "Review@2026").await;
    let s = ask(&d, "/api/state", None).await.1;
    let mut kinds: Vec<&str> = s["clients"].as_array().unwrap().iter().map(|c| c["category"].as_str().unwrap()).collect();
    kinds.sort_unstable();
    assert_eq!(kinds, ["AOP", "AS", "FIRM", "IND", "INDAS", "LLP", "TRUST"]);
    for y in s["years"].as_array().unwrap() {
        let v = ask(&d, &format!("/api/year/{}", y["id"]), None).await.1;
        let l = v["ledgers"].as_array().unwrap();
        assert!(l.len() > 30, "{} has {} ledgers", y["client"], l.len());
        for k in ["cy", "py"] {
            assert_eq!(l.iter().map(|l| l[k].as_i64().unwrap()).sum::<i64>(), 0);
        }
        assert!(l.iter().all(|l| l["code"].is_null() && !l["proposal"].is_null()), "a head is proposed for each ledger and confirmed for none");
        assert!(v["pending"].is_null());
    }

    // An office made by version 4.1 with an empty sample gets its figures. A client that was erased stays away.
    let file = home.join("practice office").join("finstruct.db");
    ask(&d, "/api/practice", practice(false)).await;
    let c = db::open(&file).unwrap();
    c.execute_batch("PRAGMA foreign_keys=OFF").unwrap();
    c.execute("DELETE FROM ledgers WHERE year IN (SELECT y.id FROM years y JOIN clients c ON c.id=y.client WHERE c.name LIKE 'Meridian%')", []).unwrap();
    c.execute("DELETE FROM years WHERE client IN (SELECT id FROM clients WHERE entity='LLP')", []).unwrap();
    c.execute("DELETE FROM clients WHERE entity='LLP'", []).unwrap();
    drop(c);
    ask(&d, "/api/practice", practice(true)).await;
    sign_in(&d, "Preparer", "Prepare@2026").await;
    let s = ask(&d, "/api/state", None).await.1;
    assert_eq!(s["clients"].as_array().unwrap().len(), 6);
    let y = ask(&d, "/api/do/sample", Some(json!({}))).await.1["year"].as_i64().unwrap();
    assert_eq!(ask(&d, &format!("/api/year/{y}"), None).await.1["ledgers"].as_array().unwrap().len(), 92);
    assert_eq!(ask(&d, "/api/state", None).await.1["clients"].as_array().unwrap().len(), 7, "the button brings back what is missing");

    // In the own office only the one sample comes, on request, and it outlives a new start.
    ask(&d, "/api/practice", practice(false)).await;
    ask(&d, "/api/setup", Some(people(""))).await;
    sign_in(&d, "Asha", "prepare-2026").await;
    assert_eq!(ask(&d, "/api/state", None).await.1["clients"].as_array().unwrap().len(), 0);
    let y = ask(&d, "/api/do/sample", Some(json!({}))).await.1["year"].as_i64().unwrap();
    drop(d);
    let d = start(&home);
    sign_in(&d, "Asha", "prepare-2026").await;
    assert_eq!(ask(&d, "/api/do/sample", Some(json!({}))).await.1["year"], y);
    assert_eq!(ask(&d, &format!("/api/year/{y}"), None).await.1["ledgers"].as_array().unwrap().len(), 92);
    assert_eq!(ask(&d, "/api/state", None).await.1["clients"].as_array().unwrap().len(), 1);
}
