//! Version 4: the assistant, the preparation run, the help and the dates, through the server.
mod office;
use finstruct::assist::help;
use office::{call, figure, Office};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// "7,46,00,000.00" as the engine shows it.
fn shown(v: i64) -> String {
    if v < 0 {
        format!("({})", finstruct_engine::money::show(-v))
    } else {
        finstruct_engine::money::show(v)
    }
}

#[tokio::test]
async fn questions_get_a_passage_with_its_source_or_no_answer() {
    let o = Office::new("ask").await;
    let y = o.mapped().await;
    let v = o.year(y).await;
    let set: Value = serde_json::from_str(include_str!("../../../tests/data/questions.json")).unwrap();
    let ask = async |q: &str, year: bool| {
        let r = call(&o.app, "POST", "/api/ask", &o.maker, Some(json!({"question": q, "year": year.then_some(y)})), &[]).await;
        assert_eq!(r.0, 200, "{q}: {}", r.1);
        r.1
    };
    let known = set["known"].as_array().unwrap();
    let mut wrong = Vec::new();
    for k in known {
        let q = k["ask"].as_str().unwrap();
        let a = ask(q, k["year"] == true).await;
        let b = &a["best"];
        let held = format!("{} {} {}", b["title"], b["text"], b["points"]).to_lowercase();
        let good = a["known"] == true
            && held.contains(&k["want"].as_str().unwrap().to_lowercase())
            && k["kind"].as_str().is_none_or(|w| b["kind"] == w)
            && b["source"].as_str().is_some_and(|s| !s.is_empty());
        if !good {
            wrong.push(format!("{q} -> [{}] {}: {}", b["kind"], b["title"], b["text"]));
        } else if let Some(key) = k["key"].as_str() {
            // A figure is never nearly right.
            let sheet = key.split('.').next().unwrap();
            let last = figure(&v, sheet, key, "py");
            let t = b["text"].as_str().unwrap();
            assert!(t.contains(&shown(figure(&v, sheet, key, "cy"))) && t.contains(&shown(last)), "{q}: {t}");
            assert!(b["source"].as_str().unwrap().contains("31-03-2026"), "{b}");
        }
    }
    let unknown = set["unknown"].as_array().unwrap();
    for q in unknown {
        for year in [false, true] {
            let a = ask(q.as_str().unwrap(), year).await;
            if a["known"] == true {
                wrong.push(format!("answered: {q} -> {}: {}", a["best"]["title"], a["best"]["text"]));
            } else {
                assert!(a["says"].as_str().unwrap().starts_with("I do not know"));
            }
        }
    }
    let all = known.len() + 2 * unknown.len();
    println!("{} of {all} right\n{}", all - wrong.len(), wrong.join("\n"));
    assert!(known.len() >= 40 && unknown.len() >= 10 && wrong.len() * 10 <= all, "{} of {all} wrong\n{}", wrong.len(), wrong.join("\n"));
    assert!(!wrong.iter().any(|w| w.starts_with("answered") && w.contains('₹')), "a figure for a question that has none:\n{}", wrong.join("\n"));
    // Nobody asks without signing in, and an empty question is refused.
    assert_eq!(call(&o.app, "POST", "/api/ask", "", Some(json!({"question": "help"})), &[]).await.0, 401);
    assert_eq!(call(&o.app, "POST", "/api/ask", &o.maker, Some(json!({"question": " "})), &[]).await.0, 400);
}

/// How many rows each table has that a person's work goes into.
fn rows(o: &Office) -> BTreeMap<&'static str, i64> {
    let app = o.state.db.lock().unwrap();
    ["entries", "facts", "answers", "policies", "quotes", "workings", "signed", "audit"]
        .into_iter()
        .map(|t| (t, app.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get(0)).unwrap()))
        .collect()
}

#[tokio::test]
async fn the_preparation_run_only_proposes() {
    let o = Office::new("prepare").await;
    let y = o.act(&o.maker, "sample", json!({})).await.unwrap()["year"].as_i64().unwrap();
    o.act(&o.maker, "tb_accept", json!({"year": y})).await.unwrap();
    // It stops at the mapping, and offers the list on which the agents agree.
    let p = o.year(y).await["prepared"].clone();
    assert_eq!((p["gate"]["screen"].as_str(), p["proposals"].as_array().unwrap().len()), (Some("M1"), 1), "{p}");
    assert_eq!(p["proposals"][0]["action"], "confirm_agreed");
    o.act(&o.maker, "confirm_agreed", json!({"year": y})).await.unwrap();
    o.confirm_rest(y).await;
    // The last confirmation started it again.
    let v = o.year(y).await;
    let p = &v["prepared"];
    assert_eq!(p["stale"], false);
    let list = p["proposals"].as_array().unwrap().clone();
    let kinds: BTreeSet<&str> = list.iter().map(|x| x["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, BTreeSet::from(["Entries", "Policies", "Provisions", "Report answers", "Workings"]), "{list:#?}");

    let before = rows(&o);
    o.act(&o.maker, "prepare", json!({"year": y})).await.unwrap();
    assert_eq!(rows(&o), before, "the run wrote more than its record");
    let again = o.year(y).await;
    assert_eq!((&again["prepared"]["proposals"], &again["prepared"]["steps"]), (&json!(list), &p["steps"]), "the same books give the same record");
    assert_eq!((&again["changed"], &again["submitted"]), (&v["changed"], &v["submitted"]));
    assert_eq!(o.act(&o.checker, "prepare", json!({"year": y})).await.unwrap_err().0, 403);

    // Each kind can be taken by the preparer, not by the reviewer, and is then gone from the list.
    for kind in kinds {
        let x = list.iter().find(|x| x["kind"] == kind).unwrap();
        let mut body = x["body"].clone();
        body["year"] = json!(y);
        let action = x["action"].as_str().unwrap();
        assert_eq!(o.act(&o.checker, action, body.clone()).await.unwrap_err().0, 403, "{x}");
        o.act(&o.maker, action, body).await.unwrap_or_else(|e| panic!("{x}: {e:?}"));
        assert!(!o.year(y).await["prepared"]["proposals"].as_array().unwrap().contains(x), "{x}");
    }
    // Every other one is accepted too, so no proposal names something that the server refuses.
    for x in o.year(y).await["prepared"]["proposals"].as_array().unwrap() {
        let mut body = x["body"].clone();
        body["year"] = json!(y);
        o.act(&o.maker, x["action"].as_str().unwrap(), body).await.unwrap_or_else(|e| panic!("{x}: {e:?}"));
    }
    let v = o.year(y).await;
    assert_eq!(v["prepared"]["proposals"], json!([]));
    // Nothing was posted, accepted or signed on the way.
    assert!(v["entries"].as_array().unwrap().iter().all(|e| e["status"] == "draft"));
    assert!(v["policies"].as_array().unwrap().iter().all(|p| p["status"] != "accepted"));

    // A posted entry changes the figures, so the record says that it is old.
    let e = v["entries"][0]["id"].clone();
    o.act(&o.checker, "entry_post", json!({"year": y, "id": e})).await.unwrap();
    assert_eq!(o.year(y).await["prepared"]["stale"], true);
    // A locked year refuses it.
    o.state.db.lock().unwrap().execute("UPDATE years SET locked_by='Vikram',locked_at='01-01-2027 10:00:00' WHERE id=?1", [y]).unwrap();
    assert!(o.act(&o.maker, "prepare", json!({"year": y})).await.unwrap_err().1.contains("locked"));
}

#[tokio::test]
async fn the_menu_card_knows_the_next_step_and_a_library_entry() {
    let o = Office::new("hints").await;
    let y = o.mapped().await;
    let v = o.year(y).await;
    let h = &v["hints"];
    assert_eq!(h.as_object().unwrap().len(), help().screens.len());
    assert_eq!(h[v["stage"]["screen"].as_str().unwrap()]["next"], v["stage"]["next"]);
    assert!(h["N1"]["next"].as_str().unwrap().contains("Notes and facts"), "{h}");
    let with = h.as_object().unwrap().values().filter(|x| !x["entry"].is_null()).count();
    assert!(with >= 8, "only {with} screens have an entry");
    let (_, d) = o.get(&format!("/api/reports/{y}")).await;
    assert!(d["dates"].as_array().unwrap().iter().any(|x| x["id"] == "agm" && x["due"] == "2026-09-30"));
}

/// The codes in RAIL of ui/app.js, which is the menu.
fn rail() -> BTreeSet<String> {
    let js = include_str!("../../../ui/app.js");
    let line = js.lines().find(|l| l.starts_with("const RAIL")).unwrap();
    line.split('\'').filter(|t| t.len() == 2 && t.as_bytes()[0].is_ascii_uppercase() && t.as_bytes()[1].is_ascii_digit()).map(Into::into).collect()
}

#[test]
fn every_screen_and_every_entity_has_help() {
    let h = help();
    assert_eq!(h.screens.keys().cloned().collect::<BTreeSet<_>>(), rail());
    for (code, s) in &h.screens {
        assert!(!s.what.is_empty() && s.steps.len() >= 2 && !s.tips.is_empty() && !s.subjects.is_empty(), "{code}");
        assert!(s.steps.iter().chain(&s.tips).chain([&s.what]).all(|t| t.ends_with(['.', '?']) && t.chars().count() < 260), "{code}");
    }
    for e in finstruct::model::ENTITIES {
        assert!(h.walks.iter().any(|w| w.entity == e), "{e}");
    }
    assert!(["I", "II"].iter().all(|d| h.walks.iter().any(|w| w.entity == "COMPANY" && w.division == *d)));
    for w in &h.walks {
        assert!(w.steps.len() >= 6 && w.steps.iter().all(|s| h.screens.contains_key(&s.screen)), "{}", w.key);
        assert!(w.steps.iter().filter(|s| s.picture.is_some()).count() >= 5, "{}", w.key);
    }
}

#[tokio::test]
async fn every_picture_of_the_help_is_in_the_program_and_is_used() {
    let h = help();
    let named: BTreeSet<String> = h.screens.values().map(|s| s.picture.clone()).chain(h.walks.iter().flat_map(|w| w.steps.iter().filter_map(|s| s.picture.clone()))).collect();
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ui/help");
    let files: BTreeSet<String> = std::fs::read_dir(folder).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    assert_eq!(named, files);
    let size: u64 = std::fs::read_dir(folder).unwrap().map(|f| f.unwrap().metadata().unwrap().len()).sum();
    assert!(size < 10 * 1024 * 1024, "{size} bytes");
    let o = Office::new("pictures").await;
    for f in &files {
        assert_eq!(call(&o.app, "GET", &format!("/ui/help/{f}"), "", None, &[]).await.0, 200, "{f}");
    }
    assert_eq!(call(&o.app, "GET", "/ui/help/none.webp", "", None, &[]).await.0, 404);
    assert_eq!(call(&o.app, "GET", "/api/help", "", None, &[]).await.0, 401);
}
