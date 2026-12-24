//! Version 4 beside version 3: its data comes in as a copy, and its own file stays as it is.
mod office;
use finstruct::{db, place, web};
use office::{answer, call, Office};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Once;

/// The key of version 3 in these tests. It differs from the one of this version.
fn key_3() -> String {
    "ab".repeat(32)
}

/// A home of its own for this file, so that no version 3 of the person who runs the tests is ever looked at.
fn fresh(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("finstruct-beside-{}", std::process::id()));
    static HOME: Once = Once::new();
    HOME.call_once(|| {
        let _ = std::fs::remove_dir_all(&base);
        std::env::remove_var("FINSTRUCT_DATA");
        std::env::set_var("LOCALAPPDATA", base.join("home"));
    });
    let p = base.join(name);
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// The office as version 3 leaves it: without the row of this version and under another key.
fn as_version_3(file: &Path, folder: &Path) -> PathBuf {
    // The office of the test holds its file, so a copy is opened.
    let own = folder.join("own.db");
    std::fs::copy(file, &own).unwrap();
    let c = db::open(&own).unwrap();
    c.execute("DELETE FROM settings WHERE key='program'", []).unwrap();
    let old = folder.join("finstruct.db");
    // A signed report and a folder that belong to version 3.
    c.execute("INSERT INTO signed(year,kind,by_whom,at,doc) SELECT id,'board','Vikram','01-09-2026','{}' FROM years WHERE locked_by IS NOT NULL", []).unwrap();
    c.execute("UPDATE clients SET folder='C:\\Clients of version 3'", []).unwrap();
    db::copy_to(&c, &old, &key_3()).unwrap();
    drop(c);
    std::fs::remove_file(own).unwrap();
    old
}

fn start(home: &Path) -> axum::Router {
    web::router(web::App::served(place::open(home).unwrap(), home.into(), 7118))
}

async fn bring(app: &axum::Router, from: &Path, key: &str) -> (u16, String) {
    let r = call(app, "POST", "/api/bring_data", "", Some(json!({"from": from.display().to_string(), "key": key})), &[]).await;
    (r.0, r.1["error"].as_str().unwrap_or("").into())
}

fn names(folder: &Path) -> Vec<String> {
    let mut n: Vec<String> = std::fs::read_dir(folder).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    n.sort();
    n
}

/// An office with one signed year and a backup folder of its own.
async fn signed(name: &str) -> (Office, i64) {
    let o = Office::new(name).await;
    let y = o.mapped().await;
    let settings = json!({"backup_folder": std::env::temp_dir().display().to_string(), "backup": "off", "blanks": "warn"});
    o.act(&o.checker, "settings_save", json!({"settings": settings})).await.unwrap();
    for w in o.year(y).await["wrong_side"].as_array().unwrap() {
        o.act(&o.maker, "keep_side", json!({"year": y, "id": w["id"], "reason": "As in the books"})).await.unwrap();
    }
    answer(&o, y).await;
    o.act(&o.maker, "submit", json!({"year": y})).await.unwrap();
    o.act(&o.checker, "lock", json!({"year": y, "reason": "Loan papers are awaited"})).await.unwrap();
    (o, y)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_comes_in_and_version_3_stays_as_it_is() {
    let (v3, home) = (fresh("v3"), fresh("v4"));
    let (o, y) = signed("beside").await;
    let old = as_version_3(&o.file, &v3);
    // Spent, as a closed window leaves it.
    std::fs::write(v3.join("finstruct.db-journal"), [0u8; 600]).unwrap();
    let before = (std::fs::read(&old).unwrap(), names(&v3));
    let was = o.year(y).await;
    let trail: Vec<Value> = o.get(&format!("/api/audit/{y}")).await.1.as_array().unwrap().clone();

    let app = start(&home);
    assert_eq!(bring(&app, &v3, &key_3().to_uppercase()).await, (200, String::new()));
    assert_eq!((std::fs::read(&old).unwrap(), names(&v3)), before, "version 3 keeps its file, byte for byte");
    assert_eq!(names(&home), ["finstruct.db"]);

    // The same people, the same signed year.
    let s = call(&app, "POST", "/api/login", "", Some(json!({"name": "Vikram", "password": "review-2026x"})), &[]).await;
    assert_eq!(s.0, 200);
    let get = |p: String| {
        let (app, me) = (app.clone(), s.2.clone());
        async move { call(&app, "GET", &p, &me, None, &[]).await.1 }
    };
    let v = get(format!("/api/year/{y}")).await;
    assert!(v["locked"].is_array() && v["fingerprint"] == was["fingerprint"] && v["locked"] == was["locked"]);
    assert_eq!(v["pack"], was["pack"]);
    assert_eq!(get(format!("/api/audit/{y}")).await, json!(trail));
    let state = get("/api/state".into()).await;
    assert_eq!((&state["audit_ok"], &state["office"]["settings"]["backup_folder"], &state["clients"][0]["folder"]), (&json!(true), &json!(""), &json!("")));
    assert_eq!(state["office"]["settings"]["blanks"], "warn", "the other settings come over");
    let unlock = call(&app, "POST", "/api/do/confirm", &s.2, Some(json!({"year": y, "ids": [1]})), &[]).await;
    assert_ne!(unlock.0, 200, "the lock holds");
    // Only at the first start.
    assert!(bring(&app, &v3, &key_3()).await.1.contains("already set up"));
    drop(app);
    let c = db::open(&home.join("finstruct.db")).unwrap();
    assert!(db::audit_break(&c).unwrap().is_none());
    assert_eq!(c.query_row("SELECT count(*) FROM signed", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    assert_eq!(db::setting(&c, "program"), "4");
    assert_eq!(c.query_row("SELECT count(*) FROM audit WHERE action='Version 3 data brought in'", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_that_cannot_be_made_leaves_nothing_behind() {
    let (v3, home) = (fresh("refused-v3"), fresh("refused-v4"));
    let o = Office::new("refused").await;
    let old = as_version_3(&o.file, &v3);
    let before = std::fs::read(&old).unwrap();
    let app = start(&home);
    let refused = |v3: PathBuf, key: String, why: &'static str| {
        let (app, home) = (app.clone(), home.clone());
        async move {
            let r = bring(&app, &v3, &key).await;
            assert!(r.0 == 400 && r.1.contains(why), "{why}: {r:?}");
            assert!(names(&home).iter().all(|n| n.starts_with("finstruct.db")), "{:?}", names(&home));
            assert_eq!(call(&app, "GET", "/api/state", "", None, &[]).await.1["setup"], true);
        }
    };
    refused(fresh("empty"), key_3(), "no FinStruct data").await;
    refused(v3.clone(), String::new(), "Enter the recovery key").await;
    refused(v3.clone(), "cd".repeat(32), "does not open").await;
    refused(home.clone(), key_3(), "folder of its own").await;

    // Version 3 at work: also when it has only read so far.
    let open = db::unlocks(&old, &key_3()).unwrap();
    open.execute_batch("PRAGMA locking_mode=EXCLUSIVE;").unwrap();
    open.query_row("SELECT count(*) FROM users", [], |r| r.get::<_, i64>(0)).unwrap();
    refused(v3.clone(), key_3(), "Close version 3 first").await;
    open.execute_batch("BEGIN EXCLUSIVE; COMMIT;").unwrap();
    refused(v3.clone(), key_3(), "Close version 3 first").await;
    drop(open);
    let journal = v3.join("finstruct.db-journal");
    std::fs::write(&journal, [0xd9u8; 600]).unwrap();
    refused(v3.clone(), key_3(), "cut off").await;
    std::fs::remove_file(journal).unwrap();
    assert_eq!(std::fs::read(&old).unwrap(), before);

    // Data of this version is not brought in, and a file without encryption goes through version 3 first.
    let own = fresh("own");
    db::copy_to(&db::open(&own.join("made.db")).unwrap(), &own.join("finstruct.db"), &key_3()).unwrap();
    refused(own, key_3(), "not version 3 data").await;
    let plain = fresh("plain");
    rusqlite::Connection::open(plain.join("finstruct.db")).unwrap().execute_batch("CREATE TABLE users(id)").unwrap();
    refused(plain, key_3(), "before version 3").await;
    // After all that it still works.
    assert_eq!(bring(&app, &v3, &key_3()).await.0, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn version_3_data_is_never_worked_on_directly() {
    let (v3, home) = (fresh("live-v3"), fresh("live-v4"));
    let o = Office::new("live").await;
    let old = as_version_3(&o.file, &v3);
    let app = start(&home);
    let post = |path: &'static str, body: Value| {
        let app = app.clone();
        async move {
            let r = call(&app, "POST", path, "", Some(body), &[]).await;
            (r.0, r.1["error"].as_str().unwrap_or("").to_string())
        }
    };
    let text = |p: &Path| p.display().to_string();

    // With the recovery key beside it, version 3 data would open. It is refused, and the key file stays.
    std::fs::write(v3.join("recovery-key.txt"), key_3()).unwrap();
    let before = (std::fs::read(&old).unwrap(), names(&v3), db::key());
    let r = post("/api/open_data", json!({"folder": text(&v3)})).await;
    assert!(r.0 == 400 && r.1.contains("belongs to version 3"), "{r:?}");
    assert!(place::try_open(&v3).unwrap_err().contains("belongs to version 3"));
    assert!(place::open(&v3).unwrap_err().contains("belongs to version 3"));
    assert_eq!((std::fs::read(&old).unwrap(), names(&v3), db::key()), before);
    // The same under the key of this version, and without encryption.
    let other = fresh("same-key");
    let c = db::unlocks(&old, &key_3()).unwrap();
    db::copy_to(&c, &other.join("finstruct.db"), &db::key().unwrap()).unwrap();
    assert!(place::open(&other).unwrap_err().contains("belongs to version 3"));
    drop(c);

    // The folder that version 3 uses is found, offered, and never taken for the data of this version.
    assert_eq!((place::usual(), place::old_home()), (fresh("home").join("FinStruct 4"), fresh("home").join("FinStruct")));
    std::fs::create_dir_all(place::old_home()).unwrap();
    std::fs::write(place::old_home().join("data-folder.txt"), text(&v3)).unwrap();
    assert_eq!(call(&app, "GET", "/api/state", "", None, &[]).await.1["version_3"], text(&v3));
    let people = json!({"folder": text(&place::old_home()), "preparer": {"name": "Asha", "password": "prepare-2026"}, "reviewer": {"name": "Vikram", "password": "review-2026x"}});
    let r = post("/api/setup", people).await;
    assert!(r.0 == 400 && r.1.contains("Version 3 uses"), "{r:?}");
    assert_eq!(names(&place::old_home()), ["data-folder.txt"]);

    // Its folder needs no typing, and the copy goes where the person wants the data.
    let to = home.join("chosen");
    let r = post("/api/bring_data", json!({"key": key_3(), "folder": text(&to)})).await;
    assert_eq!(r, (200, String::new()));
    assert!(to.join("finstruct.db").exists() && !home.join("finstruct.db").exists() && place::chosen(&home) == to);
    assert_eq!(std::fs::read(&old).unwrap(), before.0);
}
