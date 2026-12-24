//! Ten kinds of client from the trial balance to the statements, against the answer key that `tests/files/v4/make.py`
//! writes from the same ledgers. The walk through the screens is `tests/e2e/entities.mjs`.
mod office;
use base64::Engine;
use office::{figure, Office};
use serde_json::{json, Value};

const CASES: [&str; 10] = ["company_as", "company_indas", "section8", "llp", "partnership", "proprietorship", "trust", "npo", "aop", "company_small"];

fn bytes(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/../../tests/files/v4/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}
fn data(name: &str) -> Value {
    serde_json::from_slice(&bytes(name)).unwrap()
}
fn list(v: &Value) -> &Vec<Value> {
    v.as_array().unwrap()
}

async fn begin(o: &Office, c: &Value) -> i64 {
    let client = o.act(&o.maker, "client_save", json!({"name": c["name"], "entity": c["entity"], "division": c["division"]})).await.unwrap()["client"].clone();
    o.act(&o.maker, "year_new", json!({"client": client, "year_end": 2026, "unit": c["unit"]})).await.unwrap()["year"].as_i64().unwrap()
}
async fn read(o: &Office, y: i64, name: &str) -> Value {
    let mut b = json!({"year": y, "name": name, "data": base64::engine::general_purpose::STANDARD.encode(bytes(name))});
    let look = o.act(&o.maker, "tb_look", b.clone()).await.unwrap();
    assert_eq!(look["sure"], true, "{name} is in the program's own template");
    b["layout"] = look["layout"].clone();
    o.act(&o.maker, "tb_file", b).await.unwrap()
}

/// Every figure of the key against the statements. A client without a tax line has no line before tax.
fn compare(case: &str, when: &str, v: &Value, key: &Value) {
    for col in ["cy", "py"] {
        let k = &key[col];
        let is = |sheet: &str, line: &str, name: &str| {
            assert_eq!(figure(v, sheet, line, col), k[name].as_i64().unwrap(), "{case} {when} entry, {col}: {name}");
        };
        is("bs", "bs.assets", "total_assets");
        is("bs", "bs.el", "total_other_side");
        is("pl", "pl.income", "income");
        is("pl", "pl.pat", "after_tax");
        if list(&v["pack"]["pl"]["lines"]).iter().any(|l| l["key"] == "pl.pbt") {
            is("pl", "pl.pbt", "before_tax");
        } else {
            assert_eq!(k["before_tax"], k["after_tax"], "{case}: only a client without tax may leave the line out");
        }
        for (title, want) in k["notes"].as_object().unwrap() {
            let n = list(&v["pack"]["notes"]).iter().find(|n| n["title"] == title.as_str()).unwrap_or_else(|| panic!("{case}: no note {title}"));
            let total = list(&n["lines"]).iter().rev().find(|l| l["key"].as_str().unwrap().ends_with(".total")).unwrap();
            assert_eq!(total[col], *want, "{case} {when} entry, {col}: note {title}");
        }
    }
    assert_eq!(figure(v, "cfs", "cf.close", "cy"), key["cy"]["closing_cash"].as_i64().unwrap(), "{case} {when} entry: closing cash");
    assert_eq!(figure(v, "cfs", "cf.open", "cy"), key["py"]["closing_cash"].as_i64().unwrap(), "{case} {when} entry: opening cash");
}

#[tokio::test]
async fn ten_kinds_of_client_give_their_answer_keys() {
    let o = Office::new("v4-keys").await;
    let (keys, dates) = (data("key.json"), data("dates.json"));
    for case in CASES {
        let c = &keys[case];
        let y = begin(&o, c).await;
        let r = read(&o, y, &format!("{case}.xlsx")).await;
        assert!(r["errors"].is_null(), "{case}: {r}");
        o.act(&o.maker, "tb_accept", json!({"year": y})).await.unwrap();

        // A person gives every ledger the head of the key, whatever the agents propose.
        let v = o.year(y).await;
        assert_eq!(list(&v["ledgers"]).len(), list(&c["ledgers"]).len(), "{case}");
        let mut heads = std::collections::BTreeMap::<&str, Vec<&Value>>::new();
        for l in list(&v["ledgers"]) {
            let k = list(&c["ledgers"]).iter().find(|k| k["name"] == l["name"]).unwrap();
            assert_eq!((&l["cy"], &l["py"]), (&k["cy"], &k["py"]), "{case}: {}", l["name"]);
            heads.entry(k["code"].as_str().unwrap()).or_default().push(&l["id"]);
        }
        for (code, ids) in heads {
            o.act(&o.maker, "confirm", json!({"year": y, "ids": ids, "code": code})).await.unwrap_or_else(|e| panic!("{case} {code}: {}", e.1));
        }
        compare(case, "before the", &o.year(y).await, &c["before"]);

        // The entry counts only after the reviewer posts it.
        let lines: Vec<Value> = list(&c["entry"]["lines"]).iter().map(|l| json!({"name": l["name"], "code": l["code"], "cy": l["cy"], "py": 0})).collect();
        o.act(&o.maker, "entry_save", json!({"year": y, "narration": c["entry"]["narration"], "kind": "books", "lines": lines})).await.unwrap();
        let v = o.year(y).await;
        compare(case, "with a draft", &v, &c["before"]);
        let post = json!({"year": y, "id": list(&v["entries"])[0]["id"]});
        assert_eq!(o.act(&o.maker, "entry_post", post.clone()).await.unwrap_err().1, "Only the reviewer can do this");
        o.act(&o.checker, "entry_post", post).await.unwrap();
        let v = o.year(y).await;
        compare(case, "after the", &v, &c["after"]);

        // Receipts and payments only where the law asks for them.
        let tables: Vec<&Value> = list(&v["pack"]["notes"]).iter().flat_map(|n| n["tables"].as_array().into_iter().flatten()).collect();
        let entity = c["entity"].as_str().unwrap();
        assert_eq!(tables.iter().any(|t| t["id"] == "receipts"), ["TRUST", "NPO", "AOP_BOI"].contains(&entity), "{case}: receipts and payments");
        // An Ind AS company cannot leave the cash flow out. Any other client can, with a reason.
        let left = o.act(&o.maker, "fact", json!({"year": y, "key": "cf.omit", "value": "Exempt under the standard"})).await;
        assert_eq!(left.is_err(), case == "company_indas", "{case}: {left:?}");

        law_dates(&o, case, y, list(&dates[case])).await;
    }
}

/// The last days worked out by the script are the last days of the Dates tab, and none of the assumed dates is late.
async fn law_dates(o: &Office, case: &str, y: i64, assumed: &[Value]) {
    let say = |cells: Value| o.act(&o.maker, "answers", json!({"year": y, "answers": cells, "source": "Assumed dates"}));
    let given: serde_json::Map<String, Value> = assumed.iter().filter_map(|d| Some((d["answer"].as_str()?.to_string(), d["date"].clone()))).collect();
    say(given.into()).await.unwrap_or_else(|e| panic!("{case}: {}", e.1));
    let tab = o.get(&format!("/api/reports/{y}")).await.1["dates"].clone();
    for d in assumed.iter().filter(|d| !d["program"].is_null()) {
        let row = list(&tab).iter().find(|r| r["id"] == d["program"]).unwrap_or_else(|| panic!("{case}: the Dates tab has no {}", d["program"]));
        assert_eq!(row["due"], d["limit"], "{case}: {}", d["what"]);
        assert!(d["date"].as_str() <= row["due"].as_str(), "{case}: {} is late", d["what"]);
    }
    assert!(list(&tab).iter().all(|r| r["late"].is_null()), "{case}: {tab}");
    if assumed.iter().any(|d| d["answer"] == "agm_date") {
        // A meeting after the last day is accepted as a fact, and the tab says how late it is.
        say(json!({"agm_date": "2026-10-12"})).await.unwrap();
        let tab = o.get(&format!("/api/reports/{y}")).await.1["dates"].clone();
        assert_eq!(list(&tab).iter().find(|r| r["id"] == "agm").unwrap()["late"], 12, "{case}");
    }
}

#[tokio::test]
async fn a_file_that_does_not_tally_is_refused() {
    let o = Office::new("v4-untallied").await;
    let y = begin(&o, &data("key.json")["proprietorship"]).await;
    let r = read(&o, y, "untallied.xlsx").await;
    assert!(r["errors"].to_string().contains("12,345"), "{r}");
    assert!(o.act(&o.maker, "tb_accept", json!({"year": y})).await.is_err());
    assert_eq!(list(&o.year(y).await["ledgers"]).len(), 0);
}
