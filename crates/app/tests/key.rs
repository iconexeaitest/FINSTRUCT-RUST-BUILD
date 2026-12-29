//! A new encryption key. It is in a file of its own: the key belongs to the whole program, so no other test may run beside it.
use finstruct::{db, place, secrets, web};
use rusqlite::Connection;
use serde_json::json;
mod office;
use office::call;

/// M2: after the change the database opens only with the new key, and old backups only with the old one.
#[tokio::test(flavor = "multi_thread")]
async fn the_key_can_be_changed() {
    let home = std::env::temp_dir().join(format!("finstruct-key-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    let state = web::App::served(place::open(&home).unwrap(), home.clone(), 7118);
    let app = web::router(state.clone());
    let post = |path: &'static str, who: String, body| {
        let app = app.clone();
        async move { call(&app, "POST", path, &who, Some(body), &[]).await }
    };
    // The practice office is encrypted with the same key.
    post("/api/practice", String::new(), json!({"on": true})).await;
    let p = post("/api/login", String::new(), json!({"name": "Preparer", "password": "Prepare@2026"})).await.2;
    assert_eq!(post("/api/do/sample", p.clone(), json!({})).await.0, 200);
    assert_eq!(
        post("/api/do/key_change", post("/api/login", String::new(), json!({"name": "Reviewer", "password": "Review@2026"})).await.2, json!({"password": "Review@2026"})).await.0,
        403
    );
    post("/api/practice", String::new(), json!({"on": false})).await;
    let people = json!({"preparer": {"name": "Asha", "password": "prepare-2026"}, "reviewer": {"name": "Vikram", "password": "review-2026x"}});
    assert_eq!(post("/api/setup", String::new(), people).await.0, 200);
    let who = post("/api/login", String::new(), json!({"name": "Vikram", "password": "review-2026x"})).await.2;
    let backup = post("/api/do/backup_now", who.clone(), json!({})).await.1["file"].as_str().unwrap().to_string();

    let old = db::key().unwrap();
    assert_eq!(post("/api/do/key_change", who.clone(), json!({"password": "wrong"})).await.0, 403);
    assert_eq!(db::key().unwrap(), old);
    let r = post("/api/do/key_change", who.clone(), json!({"password": "review-2026x"})).await;
    assert_eq!(r.0, 200, "{}", r.1);
    let new = db::key().unwrap();
    assert!(new != old && r.1["key"] == json!(new));

    // Still signed in, with everything there, and the change is on record without a key.
    let s = call(&app, "GET", "/api/state", &who, None, &[]).await.1;
    assert!(s["audit_ok"] == true && s["user"]["name"] == "Vikram");
    let file = home.join("finstruct.db");
    let copy = home.join("copy.db");
    std::fs::copy(&file, &copy).unwrap();
    assert!(db::unlocks(&copy, &old).is_err());
    let c = db::unlocks(&copy, &new).unwrap();
    let row: String = c.query_row("SELECT detail FROM audit WHERE action='Encryption key changed'", [], |r| r.get(0)).unwrap();
    assert!(!row.contains(&old) && !row.contains(&new));
    drop(c);
    assert!(db::unlocks(backup.as_ref(), &new).is_err() && db::unlocks(backup.as_ref(), &old).is_ok());
    // This computer still knows the earlier key, so the older backup can be tested here.
    assert_eq!(post("/api/do/backup_test", who.clone(), json!({"file": backup})).await.1["ok"], true);
    // The practice office still opens, with its work.
    assert_eq!(post("/api/practice", String::new(), json!({"on": true})).await.0, 200);
    let p = post("/api/login", String::new(), json!({"name": "Preparer", "password": "Prepare@2026"})).await.2;
    assert_eq!(call(&app, "GET", "/api/state", &p, None, &[]).await.1["clients"].as_array().unwrap().len(), 7);
    post("/api/practice", String::new(), json!({"on": false})).await;
    drop((app, state));

    // Cut off after the new key was saved and before the file was written: the next start finishes the change.
    let next = "ab".repeat(32);
    secrets::put("database_key_before", &new).unwrap();
    secrets::put("database_key", &next).unwrap();
    let c: Connection = db::open(&file).unwrap();
    assert!(db::audit_break(&c).unwrap().is_none());
    drop(c);
    assert!(db::unlocks(&file, &new).is_err() && db::unlocks(&file, &next).is_ok());
    let _ = std::fs::remove_dir_all(&home);
}
