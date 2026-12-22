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
    Door::new(App::in_window(place::open(home).unwrap(), home.into(), Box::new(|| Some("/picked".into())), Box::new(|_| Ok(()))), home.join("downloads"))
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
    assert_eq!(ask(&d, "/api/template", None).await.0, 200);
    assert_eq!(ask(&d, "/api/setup", Some(people(""))).await.0, 200);
    assert!(ask(&d, "/api/state", None).await.1["user"].is_null());
    sign_in(&d, "Asha", "prepare-2026").await;
    assert_eq!(ask(&d, "/api/state", None).await.1["user"]["name"], "Asha");
    // A file goes to the downloads folder, and never over another one.
    let first = ask(&d, "/api/trial", None).await.1["saved"].as_str().unwrap().to_string();
    let second = ask(&d, "/api/trial", None).await.1["saved"].as_str().unwrap().to_string();
    assert!(first.ends_with("FinStruct test results.csv") && second.ends_with("FinStruct test results (2).csv"), "{first} {second}");
    assert_eq!(std::fs::read(first).unwrap(), std::fs::read(second).unwrap());
    // A change without the mark of the screens is refused here too.
    let r = d.answer(Request::builder().method("POST").uri("/api/logout").body(vec![]).unwrap()).await;
    assert_eq!(r.status(), 403);
    ask(&d, "/api/logout", Some(json!({}))).await;
    assert!(ask(&d, "/api/state", None).await.1["user"].is_null());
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
    assert_eq!(ask(&d, "/api/do/tb_accept", Some(json!({"year": y}))).await.0, 200);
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
