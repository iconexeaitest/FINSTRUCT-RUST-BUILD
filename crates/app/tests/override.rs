//! The reviewer may change the preparer's workings and notes, with a reason, and both versions go on record.
mod office;
use office::Office;
use serde_json::{json, Value};

#[tokio::test]
async fn the_reviewer_changes_workings_and_notes_with_a_reason() {
    let o = Office::new("override").await;
    let y = o.mapped().await;
    let with = |b: Value| {
        let mut b = b;
        b["year"] = json!(y);
        b["why"] = json!("Agreed with the lease deed");
        b
    };
    let trail = || async { o.get(&format!("/api/audit/{y}")).await.1.to_string() };
    let year = || async { o.get(&format!("/api/year/{y}")).await.1 };

    // Not without a reason, and not beyond the workings and the notes.
    for a in ["fact", "work_open", "work_save", "policy_save", "quote"] {
        let e = o.act(&o.checker, a, json!({"year": y, "why": " "})).await.unwrap_err();
        assert!(e.0 == 403 && e.1.contains("reason"), "{a}: {e:?}");
    }
    for a in ["work_draft", "entry_save", "confirm", "flow", "submit", "answers"] {
        assert_eq!(o.act(&o.checker, a, with(json!({}))).await.unwrap_err().0, 403, "{a}");
    }

    // The preparer's words, then the reviewer's. The trail holds both.
    let key = year().await["asks"].as_array().unwrap().iter().find(|a| a["kind"] == "text").unwrap()["key"].clone();
    o.act(&o.maker, "fact", json!({"year": y, "key": key, "value": "First words"})).await.unwrap();
    o.act(&o.checker, "fact", with(json!({"key": key, "value": "Second words"}))).await.unwrap();
    let t = trail().await;
    assert!(["Changed by the reviewer", "Agreed with the lease deed", "First words", "Second words"].iter().all(|w| t.contains(w)), "{t}");

    // An amount reads as a person writes it, with its label.
    o.act(&o.checker, "fact", with(json!({"key": "py:cf.tax", "value": "100"}))).await.unwrap();
    let t = trail().await;
    assert!(t.contains("now \u{201c}₹ 100.00\u{201d}") && !t.contains("Fact py:cf.tax"), "{t}");

    // A working: the reviewer changes a cell, and the entry stays with the preparer.
    let id = o.act(&o.maker, "work_open", json!({"year": y, "spec": "lease"})).await.unwrap()["id"].clone();
    let data = |v: &str| json!({"asks": {"why": v}, "rows": {}});
    o.act(&o.maker, "work_save", json!({"year": y, "id": id, "title": "Leases", "data": data("Office lease")})).await.unwrap();
    o.act(&o.checker, "work_save", with(json!({"id": id, "title": "Leases", "data": data("Shop lease")}))).await.unwrap();
    let t = trail().await;
    assert!(t.contains("Office lease") && t.contains("Shop lease"), "{t}");

    // A policy worded by the reviewer is accepted with it.
    o.act(&o.checker, "policy_save", with(json!({"title": "Leases", "text": "A right of use is recognised."}))).await.unwrap();
    let v = year().await;
    assert!(v["policies"].as_array().unwrap().iter().any(|p| p["title"] == "Leases" && p["status"] == "accepted"), "{}", v["policies"]);

    // Nothing after the lock.
    o.state.db.lock().unwrap().execute("UPDATE years SET locked_by='Vikram',locked_at='01-01-2027 10:00:00' WHERE id=?1", [y]).unwrap();
    assert!(o.act(&o.checker, "fact", with(json!({"key": key, "value": "Third"}))).await.unwrap_err().1.contains("locked"));
}

#[tokio::test]
async fn a_change_by_the_reviewer_leaves_the_year_with_the_reviewer() {
    let o = Office::new("override-sent").await;
    let y = o.mapped().await;
    o.state.db.lock().unwrap().execute("UPDATE years SET submitted_by='Asha',submitted_at='01-07-2026 10:00:00' WHERE id=?1", [y]).unwrap();
    o.act(&o.checker, "work_open", json!({"year": y, "spec": "lease", "why": "Missing page"})).await.unwrap();
    assert!(!o.get(&format!("/api/year/{y}")).await.1["submitted"].is_null());
    o.act(&o.maker, "work_open", json!({"year": y, "spec": "lease"})).await.unwrap();
    assert!(o.get(&format!("/api/year/{y}")).await.1["submitted"].is_null());
}
