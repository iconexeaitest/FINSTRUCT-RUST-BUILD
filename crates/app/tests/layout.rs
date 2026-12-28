//! Version 4.1 beside version 4.0: a year that was signed keeps its layout until it is unlocked, and an accounting policy
//! is offered only where the books hold what it speaks about.
mod office;
use base64::Engine;
use office::Office;
use serde_json::{json, Value};

/// A client of `tests/files/v4` with every ledger under the head of the key.
async fn client(o: &Office, case: &str) -> i64 {
    let read = |name: &str| std::fs::read(format!("{}/../../tests/files/v4/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let c = serde_json::from_slice::<Value>(&read("key.json")).unwrap()[case].clone();
    let id = o.act(&o.maker, "client_save", json!({"name": c["name"], "entity": c["entity"], "division": c["division"]})).await.unwrap()["client"].clone();
    let y = o.act(&o.maker, "year_new", json!({"client": id, "year_end": 2026, "unit": "lakh"})).await.unwrap()["year"].as_i64().unwrap();
    let name = format!("{case}.xlsx");
    let mut b = json!({"year": y, "name": name, "data": base64::engine::general_purpose::STANDARD.encode(read(&name))});
    b["layout"] = o.act(&o.maker, "tb_look", b.clone()).await.unwrap()["layout"].clone();
    o.act(&o.maker, "tb_file", b).await.unwrap();
    o.act(&o.maker, "tb_accept", json!({"year": y})).await.unwrap();
    for l in o.year(y).await["ledgers"].as_array().unwrap() {
        let code = &c["ledgers"].as_array().unwrap().iter().find(|k| k["name"] == l["name"]).unwrap()["code"];
        o.act(&o.maker, "confirm", json!({"year": y, "ids": [l["id"]], "code": code})).await.unwrap();
    }
    y
}
fn sql(o: &Office, text: &str, y: i64) {
    o.state.db.lock().unwrap().execute(text, [y]).unwrap();
}
fn table_ids(v: &Value) -> Vec<String> {
    v["pack"]["notes"].as_array().unwrap().iter().flat_map(|n| n["tables"].as_array().into_iter().flatten()).map(|t| t["id"].as_str().unwrap().to_string()).collect()
}

#[tokio::test]
async fn a_year_signed_in_version_4_0_keeps_its_layout_until_it_is_unlocked() {
    let o = Office::new("layout-old").await;
    let y = client(&o, "section8").await;
    let open = o.year(y).await;
    assert_eq!(open["pack"]["pl"]["title"], "Income and Expenditure Account");
    assert!(table_ids(&open).iter().any(|t| t == "regulatory"));

    // Signed in version 4.0: the settings are kept with the year, without the mark of the new layout.
    sql(&o, "UPDATE years SET locked_by='Vikram',locked_at='01-08-2026 10:00:00',kept=NULL WHERE id=?1", y);
    let old = o.year(y).await;
    assert_eq!(old["pack"]["pl"]["title"], "Statement of Profit and Loss");
    assert!(table_ids(&old).iter().all(|t| !["regulatory", "approval", "reserve1", "size"].contains(&t.as_str())), "{:?}", table_ids(&old));
    assert!(!old["asks"].to_string().contains("sign.cfo"));
    assert_eq!(old["pack"]["bs"]["lines"], open["pack"]["bs"]["lines"], "no figure depends on the layout");

    // Signed in version 4.1: the mark is kept, and the year opens as it was signed.
    sql(&o, "UPDATE years SET kept='{\"layout\":\"4.1\"}' WHERE id=?1", y);
    assert_eq!(o.year(y).await["pack"]["pl"]["title"], "Income and Expenditure Account");

    // Reopened, the old year is on the new layout, and a person is asked for what it lacks.
    sql(&o, "UPDATE years SET kept=NULL WHERE id=?1", y);
    o.act(&o.checker, "unlock", json!({"year": y, "reason": "The notes of version 4.1 are wanted"})).await.unwrap();
    let new = o.year(y).await;
    assert_eq!(new["pack"], open["pack"]);
    assert!(new["asks"].to_string().contains("sign.cfo"));
}

/// AS 1: a policy speaks only of what the client has.
#[tokio::test]
async fn a_policy_is_offered_only_where_it_is_true() {
    let o = Office::new("layout-policies").await;
    let cases: [(&str, &[&str], &[&str]); 7] = [
        ("company_as", &["employee", "borrowcost", "revenue", "tax"], &["staff", "fees", "grant", "donations", "exempt"]),
        ("company_small", &["staff", "borrowcost"], &["employee", "grant"]),
        ("partnership", &["staff", "borrowcost"], &["employee", "grant", "fees"]),
        ("section8", &["fees", "grant", "donations"], &["revenue"]),
        ("trust", &["employee", "borrowcost", "grant", "donations", "funds", "fees", "exempt"], &["staff", "revenue", "tax"]),
        ("npo", &["staff", "grant", "donations", "funds"], &["employee", "borrowcost", "revenue"]),
        ("aop", &["staff", "funds", "fees"], &["employee", "borrowcost", "grant", "donations", "exempt"]),
    ];
    for (case, wants, not) in cases {
        let v = o.year(client(&o, case).await).await;
        let has: Vec<&str> = v["policies"].as_array().unwrap().iter().map(|p| p["subject"].as_str().unwrap()).collect();
        assert!(wants.iter().all(|w| has.contains(w)), "{case}: wants {wants:?}, has {has:?}");
        assert!(not.iter().all(|w| !has.contains(w)), "{case}: must not have {not:?}, has {has:?}");
        if ["section8", "trust", "npo", "aop"].contains(&case) {
            assert!(!v["policies"].to_string().contains("to profit and loss"), "{case}");
        }
    }
}
