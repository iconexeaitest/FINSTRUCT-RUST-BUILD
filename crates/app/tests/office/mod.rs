//! An office with its two people, through the server's own front door. The tests share it.
#![allow(dead_code)]
use axum::{body::Body, http::Request, Router};
use finstruct::{db, web};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

pub struct Office {
    pub app: Router,
    /// What stands behind the door, to look into the database.
    pub state: std::sync::Arc<web::App>,
    pub file: std::path::PathBuf,
    pub maker: String,
    pub checker: String,
}

/// A file as the screen sends it.
pub fn sent(bytes: impl AsRef<[u8]>) -> Value {
    use base64::Engine;
    json!(base64::engine::general_purpose::STANDARD.encode(bytes))
}

pub async fn call(app: &Router, method: &str, path: &str, cookie: &str, body: Option<Value>, extra: &[(&str, &str)]) -> (u16, Value, String) {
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
    pub async fn new(name: &str) -> Self {
        // A folder for each office: the program lists the backups beside its data.
        let home = std::env::temp_dir().join(format!("finstruct-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let file = home.join("finstruct.db");
        let state = web::App::new(db::open(&file).unwrap(), 7118);
        let app = web::router(state.clone());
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
        Office { app, state, file, maker, checker }
    }
    pub async fn act(&self, who: &str, action: &str, body: Value) -> Result<Value, (u16, String)> {
        let (s, v, _) = call(&self.app, "POST", &format!("/api/do/{action}"), who, Some(body), &[]).await;
        if s == 200 {
            Ok(v)
        } else {
            Err((s, v["error"].as_str().unwrap_or("").to_string()))
        }
    }
    pub async fn get(&self, path: &str) -> (u16, Value) {
        let r = call(&self.app, "GET", path, &self.maker, None, &[]).await;
        (r.0, r.1)
    }
    pub async fn year(&self, id: i64) -> Value {
        self.get(&format!("/api/year/{id}")).await.1
    }
    /// The sample company, with every ledger confirmed.
    pub async fn mapped(&self) -> i64 {
        let y = self.act(&self.maker, "sample", json!({})).await.unwrap()["year"].as_i64().unwrap();
        self.act(&self.maker, "tb_accept", json!({"year": y})).await.unwrap();
        self.act(&self.maker, "confirm_agreed", json!({"year": y})).await.unwrap();
        self.confirm_rest(y).await;
        y
    }
    pub async fn confirm_rest(&self, y: i64) {
        for l in self.year(y).await["ledgers"].as_array().unwrap().iter().filter(|l| l["code"].is_null()) {
            self.act(&self.maker, "confirm", json!({"year": y, "ids": [l["id"]], "code": l["proposal"]["code"]})).await.unwrap();
        }
    }
}
impl Drop for Office {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.file);
    }
}

pub fn figure(year: &Value, sheet: &str, key: &str, column: &str) -> i64 {
    year["pack"][sheet]["lines"].as_array().unwrap().iter().find(|l| l["key"] == key).unwrap()[column].as_i64().unwrap()
}

/// Answers every open fact of the sample so that last year ties too.
pub async fn answer(o: &Office, y: i64) {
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
    // A figure of last year that the trial balance contradicts needs its reason.
    for a in o.year(y).await["asks"].as_array().unwrap().iter().filter(|a| a["key"].as_str().unwrap().starts_with("why.")) {
        o.act(&o.maker, "fact", json!({"year": y, "key": a["key"], "value": "Grouped in another way last year"})).await.unwrap();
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
