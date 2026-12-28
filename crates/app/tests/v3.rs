//! Version 3, end to end through the server: any file layout, comparatives, the next year, adjustments with their
//! workings, branches, ratios, policies, the client's folder and the finished files.
mod office;
use base64::Engine;
use office::{call, figure, Office};
use serde_json::{json, Value};

fn b64(bytes: &[u8]) -> Value {
    json!(base64::engine::general_purpose::STANDARD.encode(bytes))
}
fn given(name: &str) -> Value {
    b64(&std::fs::read(format!("{}/../../tests/files/users/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap())
}
fn csv(rows: &str) -> Value {
    b64(format!("Ledger,Closing,Last year\n{rows}").as_bytes())
}

impl Office {
    async fn client(&self, entity: &str, division: &str, end: i64, extra: Value) -> i64 {
        let mut b = json!({"name": format!("{entity} {division} client"), "entity": entity, "division": division, "year_end": end, "unit": "lakh"});
        b.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        let c = self.act(&self.maker, "client_save", b).await.unwrap()["client"].clone();
        self.act(&self.maker, "year_new", json!({"client": c, "year_end": end, "unit": "lakh"})).await.unwrap()["year"].as_i64().unwrap()
    }
    /// Reads a file the way the screen does, accepts it, and confirms every head.
    async fn bring_in(&self, y: i64, name: &str, data: Value) -> Value {
        let look = self.act(&self.maker, "tb_look", json!({"year": y, "name": name, "data": data})).await.unwrap();
        assert_eq!(look["sure"], true, "{look}");
        let r = self.act(&self.maker, "tb_file", json!({"year": y, "name": name, "data": data, "layout": look["layout"]})).await.unwrap();
        assert!(r["errors"].is_null(), "{r}");
        self.act(&self.maker, "tb_accept", json!({"year": y})).await.unwrap()
    }
    async fn head(&self, y: i64, name: &str, code: &str) {
        let id = self.ledger(y, name).await["id"].clone();
        self.act(&self.maker, "confirm", json!({"year": y, "ids": [id], "code": code})).await.unwrap();
    }
    async fn ledger(&self, y: i64, name: &str) -> Value {
        self.year(y).await["ledgers"].as_array().unwrap().iter().find(|l| l["name"] == name).unwrap_or_else(|| panic!("no ledger {name}")).clone()
    }
    async fn entry(&self, y: i64, body: Value) -> i64 {
        let mut b = body;
        b["year"] = json!(y);
        let v = self.year(y).await;
        for l in b["lines"].as_array_mut().unwrap().iter_mut().filter(|l| l["code"].is_null()) {
            l["code"] = v["ledgers"].as_array().unwrap().iter().find(|x| x["name"] == l["name"]).unwrap()["code"].clone();
        }
        self.act(&self.maker, "entry_save", b).await.unwrap();
        self.year(y).await["entries"].as_array().unwrap().last().unwrap()["id"].as_i64().unwrap()
    }
    async fn raw(&self, path: &str) -> (u16, Vec<u8>, String) {
        use http_body_util::BodyExt;
        use tower::ServiceExt;
        let r = axum::http::Request::builder().uri(path).header("host", "127.0.0.1:7118").header("cookie", &self.maker).body(axum::body::Body::empty()).unwrap();
        let r = self.app.clone().oneshot(r).await.unwrap();
        let (s, name) = (r.status().as_u16(), r.headers().get("content-disposition").map(|h| h.to_str().unwrap().to_string()).unwrap_or_default());
        (s, r.into_body().collect().await.unwrap().to_bytes().to_vec(), name)
    }
}

/// Six ledgers that tally, for the tests that need no sample file.
const SMALL: &str = "Cash in hand,400000,300000\nCustomers,600000,500000\nEquity share capital,-500000,-500000\nRetained earnings,-300000,-100000\nSales,-1000000,-700000\nOffice rent,800000,500000\n";

async fn small(o: &Office, y: i64, rows: &str) {
    o.bring_in(y, "small.csv", csv(rows)).await;
    for (n, c) in [
        ("Cash in hand", "CO_AS035"),
        ("Customers", "CO_AS121"),
        ("Equity share capital", "CO_EL001"),
        ("Retained earnings", "CO_EL007"),
        ("Sales", "CO_PL001"),
        ("Office rent", "CO_PL039"),
    ] {
        let heads = o.year(y).await["heads"].clone();
        let code = pick_head(&heads, c);
        o.head(y, n, &code).await;
    }
}
fn pick_head(heads: &Value, want: &str) -> String {
    heads.as_array().unwrap().iter().find(|h| h["code"] == want).unwrap_or_else(|| panic!("no head {want}"))["code"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn the_users_own_trial_balance_is_read_as_it_is() {
    let o = Office::new("v3-tb").await;
    let y = o.client("COMPANY", "II", 2026, json!({})).await;
    o.bring_in(y, "TB.xlsx", given("TB.xlsx")).await;
    let v = o.year(y).await;
    let l = v["ledgers"].as_array().unwrap();
    assert!(l.len() > 80, "{}", l.len());
    assert_eq!(l.iter().map(|l| l["cy"].as_i64().unwrap()).sum::<i64>(), 0);
}

#[allow(clippy::inconsistent_digit_grouping)]
#[tokio::test]
async fn deccan_gives_the_answer_key() {
    let o = Office::new("v3-deccan").await;
    let y = o.client("COMPANY", "II", 2026, json!({})).await;
    o.bring_in(y, "Deccan.xlsx", given("Deccan_Precision_IndAS_TB_and_FS_FY25-26.xlsx")).await;
    let v = o.year(y).await;
    assert_eq!(v["ledgers"].as_array().unwrap().len(), 91);
    // The heads in the file are proposals. A person confirms each.
    for l in v["ledgers"].as_array().unwrap().iter().filter(|l| l["code"].is_null()) {
        let name = l["name"].as_str().unwrap();
        // Four of the ninety-one are held, because a person has to decide.
        let own = [("Impairment Loss — P&M", "IA_PL041")].iter().find(|x| x.0 == name).map(|x| x.1);
        let code = l["proposal"]["code"].as_str().or(own).unwrap_or_else(|| panic!("{name} {} {}", l["cy"], l["proposal"]));
        o.act(&o.maker, "confirm", json!({"year": y, "ids": [l["id"]], "code": code})).await.unwrap();
    }
    let v = o.year(y).await;
    let check = |v: &Value, list: &[(&str, &str, i64)]| {
        for (s, k, want) in list {
            assert_eq!(figure(v, s, k, "cy"), want * 100, "{k}");
        }
    };
    let bs = "bs.current-assets-";
    check(
        &v,
        &[
            ("pl", "pl.income-revenue-from-operations", 7_46_00_000),
            ("pl", "pl.income-other-income", 18_00_000),
            ("pl", "pl.pbt", 85_60_000),
            ("pl", "pl.pat", 62_45_000),
            ("oci", "oci.tci", 96_80_000),
            ("bs", "bs.equity", 8_06_80_000),
            ("bs", &format!("{bs}inventories"), 1_22_00_000),
            ("bs", &format!("{bs}financial-assets-trade-receivables"), 2_10_00_000),
            ("bs", &format!("{bs}financial-assets-cash-and-cash-equivalents"), 1_42_00_000),
            ("bs", "bs.non-current-liabilities-financial-liabilities-lease-liabilities", 36_30_000),
            ("bs", "bs.current-liabilities-financial-liabilities-lease-liabilities", 33_00_000),
            ("bs", "bs.non-current-liabilities-deferred-tax-liabilities-net", 20_22_500),
            ("bs", "bs.assets", 13_34_20_000),
        ],
    );
    // The workbook sets the advance tax off against the provision. That is a presentation entry, and a person posts it.
    let of = |code: &str| v["ledgers"].as_array().unwrap().iter().find(|l| l["code"] == code).unwrap()["name"].clone();
    let lines = json!([{"name": of("IA_EL050"), "cy": 25_00_000_00}, {"name": of("IA_AS058"), "cy": -25_00_000_00}]);
    let e = o.entry(y, json!({"narration": "Advance tax set off against the provision", "kind": "present", "lines": lines})).await;
    o.act(&o.checker, "entry_post", json!({"year": y, "id": e})).await.unwrap();
    let v = o.year(y).await;
    check(&v, &[("bs", "bs.assets", 13_09_20_000), ("bs", "bs.el", 13_09_20_000), ("bs", "bs.current-liabilities-current-tax-liabilities-net", 5_37_500)]);
}

#[tokio::test]
async fn columns_are_pointed_to_once_and_remembered() {
    let o = Office::new("v3-match").await;
    let y = o.client("COMPANY", "I", 2026, json!({})).await;
    let odd = "Some Company\nPrinted on 1 April\n\nWhat,Col X,Col Y\nCash,100.00,90.00\nShares,-100.00,-90.00\n";
    let look = o.act(&o.maker, "tb_look", json!({"year": y, "name": "odd.csv", "data": b64(odd.as_bytes())})).await.unwrap();
    assert_eq!(look["sure"], false);
    let layout = json!({"sheet": look["layout"]["sheet"], "head": 2, "cols": {"name": 0, "cy": 1, "py": 2}, "before_adjustments": false});
    let r = o.act(&o.maker, "tb_file", json!({"year": y, "name": "odd.csv", "data": b64(odd.as_bytes()), "layout": layout})).await.unwrap();
    assert_eq!(r["tb"]["rows"].as_array().unwrap().len(), 2, "{r}");
    o.act(&o.maker, "tb_accept", json!({"year": y})).await.unwrap();
    let again = o.act(&o.maker, "tb_look", json!({"year": y, "name": "next.csv", "data": b64(odd.as_bytes())})).await.unwrap();
    assert_eq!((again["sure"].clone(), again["layout"]["cols"]["cy"].clone()), (json!(true), json!(1)), "{again}");
}

#[tokio::test]
async fn last_year_comes_from_its_own_file_or_is_typed() {
    let o = Office::new("v3-last").await;
    let y = o.client("COMPANY", "I", 2026, json!({})).await;
    o.bring_in(y, "a.csv", b64(b"Ledger,Closing\nCash,500\nShares,-500\n")).await;
    let r = o.act(&o.maker, "py_file", json!({"year": y, "name": "b.csv", "data": b64(b"Ledger,Closing\nCash,300\nShares,-400\nOld loan,100\n")})).await.unwrap();
    assert_eq!((r["found"].clone(), r["new"].clone()), (json!(2), json!(1)));
    assert_eq!(o.ledger(y, "Old loan").await["py"], 10_000);
    let id = |v: &Value| v["id"].to_string();
    let (a, b, c) = (o.ledger(y, "Cash").await, o.ledger(y, "Shares").await, o.ledger(y, "Old loan").await);
    let e = o.act(&o.maker, "py_typed", json!({"year": y, "cells": {id(&a): "350", id(&b): "-400"}})).await.unwrap_err();
    assert_eq!(e.0, 400);
    o.act(&o.maker, "py_typed", json!({"year": y, "cells": {id(&a): "400", id(&b): "-400", id(&c): ""}})).await.unwrap();
    assert_eq!(o.ledger(y, "Cash").await["py"], 40_000);
}

#[tokio::test]
async fn next_year_starts_from_this_one_and_openings_are_compared() {
    let o = Office::new("v3-roll").await;
    let y = o.client("COMPANY", "I", 2026, json!({})).await;
    small(&o, y, SMALL).await;
    let rent = json!({"narration": "Rent not yet billed", "reverse_next": true, "lines": [{"name": "Office rent", "cy": 5000000}, {"name": "Rent payable", "code": pick_head(&o.year(y).await["heads"], "CO_EL031"), "cy": -5000000}]});
    let e = o.entry(y, rent).await;
    o.act(&o.checker, "entry_post", json!({"year": y, "id": e})).await.unwrap();
    let n = o.act(&o.maker, "year_next", json!({"from": y})).await.unwrap()["year"].as_i64().unwrap();
    let v = o.year(n).await;
    assert_eq!((v["year_end"].clone(), v["awaiting"].clone()), (json!(2027), json!(true)));
    // Reserves carry the result: 1,00,000 + 2,00,000 brought in as 3,00,000, and this year 1,50,000 after the entry.
    let l = |v: &Value, n: &str| v["ledgers"].as_array().unwrap().iter().find(|l| l["name"] == n).unwrap().clone();
    assert_eq!(l(&v, "Office rent")["py"], 85_000_000);
    assert!(v["ledgers"].as_array().unwrap().iter().all(|l| !l["code"].is_null()), "heads go over");
    assert!(v["entries"].as_array().unwrap().iter().any(|e| e["kind"] == "reverse" && e["status"] == "draft"), "{}", v["entries"]);
    // The client did not pass the entry: its openings are out by exactly that entry.
    let r = o
        .act(&o.maker, "tb_file", json!({"year": n, "name": "n.csv", "data": b64(b"Ledger,Opening Balance,Closing Balance\nCash in hand,400000,700000\nCustomers,600000,500000\nEquity share capital,-500000,-500000\nRetained earnings,-500000,-500000\nSales,,-1100000\nOffice rent,,900000\n")}))
        .await
        .unwrap();
    assert!(r["errors"].is_null(), "{r}");
    o.act(&o.maker, "tb_accept", json!({"year": n})).await.unwrap();
    let v = o.year(n).await;
    assert_eq!(v["awaiting"], false);
    assert_eq!(l(&v, "Customers")["py"], 60_000_000);
    let gaps = &v["openings"];
    assert!(gaps["left"].as_i64().unwrap() > 0, "{gaps}");
    assert!(gaps["entries"].as_array().unwrap().iter().any(|x| x["id"] == e && x["exact"] == true), "{gaps}");
    o.act(&o.maker, "openings_why", json!({"year": n, "reason": "The client will pass last year's rent entry in April"})).await.unwrap();
}

#[tokio::test]
async fn a_new_trial_balance_asks_which_entries_the_client_passed() {
    let o = Office::new("v3-passed").await;
    let y = o.client("COMPANY", "I", 2026, json!({})).await;
    small(&o, y, SMALL).await;
    let ocl = pick_head(&o.year(y).await["heads"], "CO_EL031");
    let e = o
        .entry(y, json!({"narration": "Rent for March", "kind": "books", "lines": [{"name": "Office rent", "cy": 5000000}, {"name": "Rent payable", "code": ocl, "cy": -5000000}]}))
        .await;
    let w =
        o.entry(y, json!({"narration": "Small freight difference", "kind": "books", "lines": [{"name": "Office rent", "cy": 100000}, {"name": "Customers", "cy": -100000}]})).await;
    o.act(&o.checker, "entry_post", json!({"year": y, "id": e})).await.unwrap();
    assert_eq!(o.act(&o.maker, "entry_waive", json!({"year": y, "id": w, "reason": "Too small"})).await.unwrap_err().0, 403);
    assert_eq!(o.act(&o.checker, "entry_waive", json!({"year": y, "id": w, "reason": ""})).await.unwrap_err().0, 400);
    o.act(&o.checker, "entry_waive", json!({"year": y, "id": w, "reason": "Below what matters for this client"})).await.unwrap();
    let r = o.bring_in(y, "again.csv", csv(&format!("{}Rent payable,-50000,0\n", SMALL.replace("rent,800000", "rent,850000")))).await;
    assert_eq!(r["asked"], 1, "{r}");
    o.confirm_rest(y).await;
    let of = |v: &Value, id: i64| v["entries"].as_array().unwrap().iter().find(|e| e["id"] == id).unwrap().clone();
    assert!(!of(&o.year(y).await, e)["asked"].is_null());
    assert!(o.act(&o.checker, "lock", json!({"year": y})).await.is_err(), "an open question stops the lock");
    o.act(&o.maker, "entry_passed", json!({"year": y, "id": e, "passed": true})).await.unwrap();
    let v = o.year(y).await;
    assert_eq!((of(&v, e)["status"].clone(), of(&v, w)["status"].clone()), (json!("booked"), json!("waived")));
    // Rent counts once.
    let rent = v["ledgers"].as_array().unwrap().iter().find(|l| l["name"] == "Office rent").unwrap().clone();
    assert_eq!(rent["cy"], 85_000_000);
    assert_eq!(figure(&v, "pl", "pl.pat", "cy"), 15_000_000);
}

#[tokio::test]
async fn ratios_print_only_when_the_client_says_yes() {
    let o = Office::new("v3-ratios").await;
    let y = o.mapped().await;
    let v = o.year(y).await;
    assert!(v["ratios"].as_array().unwrap().len() >= 11);
    let has = |v: &Value| v["pack"]["notes"].as_array().unwrap().iter().any(|n| n["title"].as_str().unwrap().contains("atios"));
    assert!(has(&v), "asked for by default");
    let c = v["client"].clone();
    let save = json!({"id": c["id"], "name": c["name"], "entity": "COMPANY", "division": "II", "year": y, "year_end": 2026, "unit": "lakh", "print_ratios": "no"});
    o.act(&o.maker, "client_save", save).await.unwrap();
    let v = o.year(y).await;
    assert!(!has(&v) && v["ratios"].as_array().unwrap().len() >= 11, "worked out and shown, not printed");
}

#[tokio::test]
async fn an_own_type_needs_the_reviewer_and_drafts_an_entry() {
    let o = Office::new("v3-types").await;
    let y = o.client("COMPANY", "I", 2026, json!({})).await;
    small(&o, y, SMALL).await;
    let spec = json!({"name": "Warranty provision", "what": "A share of sales kept for repairs", "narration": "Provision for warranty",
        "asks": [{"key": "expense", "label": "Expense ledger", "kind": "ledger"}, {"key": "provision", "label": "Provision ledger", "kind": "ledger"}, {"key": "base", "label": "Sales under warranty", "kind": "money"}, {"key": "rate", "label": "Rate", "kind": "percent"}],
        "tables": [], "figures": [{"key": "due", "label": "Provision needed", "kind": "money", "formula": "round(base * rate, 0)"}],
        "lines": [{"label": "Provision", "ledger": "provision", "basis": "to", "amount": "-due"}, {"label": "Expense", "ledger": "expense", "basis": "rest"}]});
    let mut wrong = spec.clone();
    wrong["figures"][0]["formula"] = json!("base * rat");
    assert_eq!(o.act(&o.maker, "type_save", json!({"spec": wrong})).await.unwrap_err().0, 400);
    // Only a type that exists can be changed. The code of a new one is given by the program.
    assert_eq!(o.act(&o.maker, "type_save", json!({"spec": spec, "code": "books"})).await.unwrap_err().0, 400);
    let mut endless = spec.clone();
    endless["figures"][0]["formula"] = json!(format!("{}base", "-".repeat(500_000)));
    assert_eq!(o.act(&o.maker, "type_save", json!({"spec": endless})).await.unwrap_err().0, 400);
    o.act(&o.maker, "type_save", json!({"spec": spec})).await.unwrap();
    let t = o.year(y).await["types"][0].clone();
    assert_eq!(t["status"], "sent");
    assert!(!o.year(y).await["work"]["offered"].as_array().unwrap().iter().any(|s| s["name"] == "Warranty provision"));
    assert_eq!(o.act(&o.maker, "type_approve", json!({"id": t["id"], "approve": true})).await.unwrap_err().0, 403);
    o.act(&o.checker, "type_approve", json!({"id": t["id"], "approve": true})).await.unwrap();
    let offered = o.year(y).await["work"]["offered"].as_array().unwrap().iter().find(|s| s["name"] == "Warranty provision").unwrap().clone();
    let w = o.act(&o.maker, "work_open", json!({"year": y, "spec": offered["id"]})).await.unwrap()["id"].clone();
    let heads = o.year(y).await["heads"].clone();
    let data = json!({"asks": {"expense": format!("Warranty cost|{}", pick_head(&heads, "CO_PL039")), "provision": format!("Provision for warranty|{}", pick_head(&heads, "CO_EL034")), "base": "10,00,000", "rate": "2"}, "rows": {}, "remark": "", "in_books": false});
    o.act(&o.maker, "work_save", json!({"year": y, "id": w, "title": "Warranty", "data": data})).await.unwrap();
    let v = o.year(y).await["work"]["list"][0].clone();
    assert_eq!((v["state"].clone(), v["figures"]["due"]["text"].clone()), (json!("ready"), json!("20,000.00")), "{v}");
    o.act(&o.maker, "work_draft", json!({"year": y, "id": w})).await.unwrap();
    let e = o.year(y).await["entries"][0].clone();
    assert_eq!(e["working"], w);
    o.act(&o.maker, "paper_add", json!({"year": y, "of": format!("w{w}"), "name": "policy.txt", "data": b64(b"two per cent")})).await.unwrap();
    o.act(&o.checker, "entry_post", json!({"year": y, "id": e["id"]})).await.unwrap();
    let v = o.year(y).await;
    assert_eq!(v["work"]["list"][0]["state"], "done");
    assert_eq!(figure(&v, "pl", "pl.pat", "cy"), 18_000_000);
    let paper = v["work"]["papers"][0]["id"].clone();
    assert_eq!(o.raw(&format!("/api/paper/{y}/{paper}")).await.1, b"two per cent");
}

#[tokio::test]
async fn branches_are_combined_with_a_transfer_still_on_its_way() {
    let o = Office::new("v3-branch").await;
    let y = o.client("COMPANY", "I", 2026, json!({})).await;
    let add = |b: &str, s: &str, rows: &str| json!({"year": y, "branch": b, "state": s, "name": format!("{b}.csv"), "data": csv(rows)});
    o.act(&o.maker, "branch_mode", json!({"year": y, "mode": "both"})).await.unwrap();
    let e = o.act(&o.maker, "branch_add", add("Pune", "Maharashtra", "Cash,100,0\nHead office account,-90,0\n")).await.unwrap_err();
    assert!(e.1.contains("Pune"), "{}", e.1);
    o.act(
        &o.maker,
        "branch_add",
        add(
            "Chennai",
            "Tamil Nadu",
            "Cash in hand,500000,0\nPune branch account,300000,0\nEquity share capital,-700000,0\nSales,-400000,0\nBranch transfers to Pune,-100000,0\nOffice rent,400000,0\n",
        ),
    )
    .await
    .unwrap();
    o.act(
        &o.maker,
        "branch_add",
        add("Pune", "Maharashtra", "Cash in hand,130000,0\nHead office account,-280000,0\nSales,-250000,0\nGoods from Chennai,100000,0\nOffice rent,300000,0\n"),
    )
    .await
    .unwrap();
    let view = o.year(y).await["branches"].clone();
    let id = |n: &str| view["list"].as_array().unwrap().iter().find(|b| b["name"] == n).unwrap()["id"].clone();
    for (k, a, b) in [("balance", "Pune branch account", "Head office account"), ("trade", "Branch transfers to Pune", "Goods from Chennai")] {
        o.act(&o.maker, "pair_save", json!({"year": y, "kind": k, "a": id("Chennai"), "a_ledger": a, "b": id("Pune"), "b_ledger": b, "reason": ""})).await.unwrap();
    }
    o.act(&o.maker, "branch_combine", json!({"year": y})).await.unwrap();
    o.act(&o.maker, "tb_accept", json!({"year": y})).await.unwrap();
    let v = o.year(y).await;
    let l = v["ledgers"].as_array().unwrap();
    let of = |n: &str| l.iter().find(|x| x["name"] == n).map(|x| x["cy"].as_i64().unwrap());
    assert_eq!((of("Cash in hand"), of("Sales"), of("Office rent")), (Some(63_000_000), Some(-65_000_000), Some(70_000_000)));
    assert!(of("Pune branch account").is_none() && of("Goods from Chennai").is_none());
    assert_eq!(l.iter().find(|x| x["name"].as_str().unwrap().starts_with("Difference between")).unwrap()["cy"], 2_000_000, "listed, never written off");
}

#[tokio::test]
async fn every_file_is_made_in_every_form() {
    let o = Office::new("v3-files").await;
    let y = o.mapped().await;
    let lines = json!([{"name": o.year(y).await["ledgers"][0]["name"], "cy": 100000}, {"name": o.year(y).await["ledgers"][1]["name"], "cy": -100000}]);
    let e = o.entry(y, json!({"narration": "Regrouped", "kind": "books", "lines": lines})).await;
    o.act(&o.checker, "entry_post", json!({"year": y, "id": e})).await.unwrap();
    let p = o.year(y).await["policies"].as_array().unwrap().iter().find(|p| p["live"] == true).unwrap().clone();
    o.act(&o.maker, "policy_save", json!({"year": y, "subject": p["subject"], "title": p["title"], "text": p["offered"]})).await.unwrap_or_else(|e| panic!("{e:?} {p}"));
    o.act(&o.checker, "policy_accept", json!({"year": y, "subject": p["subject"], "accept": true})).await.unwrap();
    o.act(&o.maker, "quote", json!({"year": y, "note": "Trade receivables", "entry": "SCH3-D2-011", "remark": "Our ageing"})).await.unwrap();
    let w = o.act(&o.maker, "work_open", json!({"year": y, "spec": "fa"})).await.unwrap()["id"].clone();
    let read = o.act(&o.maker, "work_assets", json!({"year": y, "id": w, "name": "asset register.xlsx", "data": given("asset register.xlsx")})).await.unwrap();
    assert!(read["assets"].as_i64().unwrap() > 0, "{read}");
    // The office says that the company has no company secretary, so only the auditor gives a membership number.
    o.act(&o.maker, "fact", json!({"year": y, "key": "sign.cs", "value": "None"})).await.unwrap();
    let dir = std::env::var("V3_FILES").ok();
    for (what, forms) in [
        ("statements", "xlsx docx pdf"),
        ("tb", "xlsx docx pdf"),
        ("workings", "xlsx docx pdf"),
        ("entries", "xlsx docx pdf"),
        ("ratios", "xlsx docx pdf"),
        ("policies", "docx pdf"),
        ("provisions", "docx pdf"),
        ("auditor", "docx pdf"),
        ("board", "docx pdf"),
        ("notice", "docx pdf"),
    ] {
        for f in forms.split(' ') {
            for set in ["both", "rounded", "rupees"] {
                let (s, body, name) = o.raw(&format!("/api/out/{y}/{what}/{f}?set={set}")).await;
                assert_eq!(s, 200, "{what} {f}: {}", String::from_utf8_lossy(&body));
                assert!(body.starts_with(if f == "pdf" { b"%PDF" } else { b"PK\x03\x04" }), "{what} {f}");
                assert!(name.contains(&format!(".{f}")), "{name}");
                if (what, f) == ("statements", "docx") {
                    // Below the balance sheet, profit and loss, changes in equity and cash flow of each set, and at the end.
                    let mut xml = String::new();
                    std::io::Read::read_to_string(&mut zip::ZipArchive::new(std::io::Cursor::new(&body)).unwrap().by_name("word/document.xml").unwrap(), &mut xml).unwrap();
                    let sets = if set == "both" { 2 } else { 1 };
                    for words in ["As per our report of even date", "For and on behalf of the Board", "Membership number:", "UDIN:"] {
                        assert_eq!(xml.matches(words).count(), 4 * sets + 1, "{set}: {words}");
                    }
                }
                if let Some(d) = dir.as_ref().filter(|_| set == "both") {
                    std::fs::create_dir_all(d).unwrap();
                    std::fs::write(format!("{d}/{what}.{f}"), &body).unwrap();
                }
            }
        }
    }
    assert_eq!(call(&o.app, "GET", &format!("/api/out/{y}/tb/xlsx"), "", None, &[]).await.0, 401);
}

#[tokio::test]
async fn a_client_gets_its_folders_and_the_file_is_kept_there() {
    let o = Office::new("v3-folder").await;
    let home = std::env::temp_dir().join(format!("finstruct-client-{}", std::process::id()));
    let y = o.client("LLP", "", 2026, json!({"folder": home.display().to_string()})).await;
    for f in ["Trial balance", "Working papers", "Financial statements", "Reports"] {
        assert!(home.join("FY 2025-26").join(f).is_dir(), "{f}");
    }
    o.bring_in(y, "TB.csv", b64(b"Ledger,Closing\nCash,500\nPartner A capital,-500\n")).await;
    assert!(home.join("FY 2025-26/Trial balance/TB.csv").is_file());
    assert_eq!(o.act(&o.maker, "client_save", json!({"name": "X", "entity": "LLP", "year_end": 2026, "unit": "lakh", "folder": "relative"})).await.unwrap_err().0, 400);
    let same = json!({"name": "Another", "entity": "LLP", "folder": home.display().to_string()});
    assert!(o.act(&o.maker, "client_save", same).await.unwrap_err().1.contains("already used"));
    std::fs::remove_dir_all(home).unwrap();
}

#[tokio::test]
async fn only_the_reviewer_sets_the_tolerance() {
    let o = Office::new("v3-tol").await;
    let s = call(&o.app, "GET", "/api/state", &o.checker, None, &[]).await.1["settings"].clone();
    let mut new = s.clone();
    new["tolerance"] = json!(12_550);
    assert_eq!(o.act(&o.maker, "settings_save", json!({"settings": new})).await.unwrap_err().0, 403);
    o.act(&o.checker, "settings_save", json!({"settings": new})).await.unwrap();
    let y = o.client("COMPANY", "I", 2026, json!({})).await;
    let r = o.act(&o.maker, "tb_file", json!({"year": y, "name": "a.csv", "data": b64(b"Ledger,Closing\nCash,500\nShares,-400\n")})).await.unwrap();
    assert!(r["errors"].is_null(), "₹ 100 is inside ₹ 125.50: {r}");
}

#[tokio::test]
async fn an_entry_amount_that_would_overflow_is_refused() {
    let o = Office::new("v3-large").await;
    let y = o.client("COMPANY", "I", 2026, json!({})).await;
    small(&o, y, SMALL).await;
    // Four of these come to nil in 64 bits, so the entry looked balanced.
    let code = o.ledger(y, "Office rent").await["code"].clone();
    let lines: Vec<Value> = (0..4).map(|i| json!({"name": format!("Large {i}"), "code": code, "cy": 1i64 << 62})).collect();
    let e = o.act(&o.maker, "entry_save", json!({"year": y, "narration": "Too large", "kind": "books", "lines": lines})).await.unwrap_err();
    assert_eq!(e.0, 400);
    assert!(o.year(y).await["entries"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn an_accepted_policy_cannot_be_worded_over_on_n1() {
    let o = Office::new("v3-policy-fact").await;
    let y = o.client("COMPANY", "I", 2026, json!({})).await;
    small(&o, y, SMALL).await;
    let fact = |t: &str| json!({"year": y, "key": "note.policies", "value": t});
    o.act(&o.maker, "fact", fact("Typed before any policy was chosen")).await.unwrap();
    let p = o.year(y).await["policies"].as_array().unwrap().iter().find(|p| p["live"] == true).unwrap().clone();
    o.act(&o.maker, "policy_save", json!({"year": y, "subject": p["subject"], "title": p["title"], "text": p["offered"]})).await.unwrap();
    o.act(&o.checker, "policy_accept", json!({"year": y, "subject": p["subject"], "accept": true})).await.unwrap();
    assert_eq!(o.act(&o.maker, "fact", fact("Something else")).await.unwrap_err().0, 400);
}

#[tokio::test]
async fn the_template_comes_back_as_it_went() {
    let o = Office::new("v3-round").await;
    for (name, entity, division) in [("5 Non-Ind AS company - two years.csv", "COMPANY", "I"), ("4 LLP - two years.csv", "LLP", ""), ("9 Trust - two years.csv", "TRUST", "")] {
        let file = std::fs::read(format!("{}/../../tests/files/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let y = o.client(entity, division, 2026, json!({})).await;
        o.bring_in(y, name, b64(&file)).await;
        for l in o.year(y).await["ledgers"].as_array().unwrap() {
            let code = l["proposal"]["code"].as_str().unwrap_or_else(|| panic!("{} has no proposal", l["name"]));
            o.act(&o.maker, "confirm", json!({"year": y, "ids": [l["id"]], "code": code})).await.unwrap();
        }
        let before = o.year(y).await;
        let (s, book, _) = o.raw(&format!("/api/out/{y}/tb/xlsx")).await;
        assert_eq!(s, 200);
        let n = o.client(entity, division, 2026, json!({"name": format!("{entity} again")})).await;
        o.bring_in(n, "back.xlsx", b64(&book)).await;
        o.act(&o.maker, "confirm_agreed", json!({"year": n})).await.unwrap();
        let after = o.year(n).await;
        let key = |v: &Value| {
            let mut l: Vec<_> = v["ledgers"].as_array().unwrap().iter().map(|l| (l["name"].to_string(), l["cy"].as_i64(), l["py"].as_i64())).collect();
            l.sort();
            l
        };
        assert_eq!(key(&before), key(&after), "{name}");
        // The mapping in the file is offered as the head of every ledger. A person still confirms it.
        for l in after["ledgers"].as_array().unwrap() {
            let was = before["ledgers"].as_array().unwrap().iter().find(|b| b["name"] == l["name"]).unwrap();
            let now = if l["code"].is_null() { &l["proposal"]["code"] } else { &l["code"] };
            assert_eq!(now, &was["code"], "{name}: {}", l["name"]);
        }
    }
}

#[tokio::test]
async fn our_own_working_trial_balance_read_back_asks_about_every_entry() {
    let o = Office::new("v3-back").await;
    let y = o.client("COMPANY", "I", 2026, json!({})).await;
    small(&o, y, SMALL).await;
    let e = o.entry(y, json!({"narration": "Shown net", "kind": "present", "lines": [{"name": "Office rent", "cy": -5000000}, {"name": "Sales", "cy": 5000000}]})).await;
    o.act(&o.checker, "entry_post", json!({"year": y, "id": e})).await.unwrap();
    let (_, book, _) = o.raw(&format!("/api/out/{y}/tb/xlsx")).await;
    assert_eq!(o.bring_in(y, "back.xlsx", b64(&book)).await["asked"], 1);
    o.act(&o.maker, "entry_passed", json!({"year": y, "id": e, "passed": true})).await.unwrap();
    assert_eq!(figure(&o.year(y).await, "pl", "pl.income-revenue-from-operations", "cy"), 95_000_000);
    // A new trial balance that does not touch its ledgers leaves a presentation entry as it is.
    let o = Office::new("v3-back2").await;
    let y = o.client("COMPANY", "I", 2026, json!({})).await;
    small(&o, y, SMALL).await;
    let e = o.entry(y, json!({"narration": "Shown net", "kind": "present", "lines": [{"name": "Office rent", "cy": -5000000}, {"name": "Sales", "cy": 5000000}]})).await;
    o.act(&o.checker, "entry_post", json!({"year": y, "id": e})).await.unwrap();
    assert_eq!(o.bring_in(y, "small.csv", csv(SMALL)).await["asked"], 0);
}

#[tokio::test]
async fn swapped_years_are_never_read_the_old_way() {
    let o = Office::new("v3-swap").await;
    let y = o.client("COMPANY", "I", 2026, json!({})).await;
    let look = |t: &str| json!({"year": y, "name": "x.csv", "data": b64(t.as_bytes())});
    let first = "What,FY26 bal (+Dr),FY25 bal (+Dr)\nCash,100,90\nShares,-100,-90\n";
    let mut given = look(first);
    given["layout"] = json!({"sheet": "", "head": 0, "cols": {"name": 0, "cy": 1, "py": 2}});
    o.act(&o.maker, "tb_file", given).await.unwrap();
    assert_eq!(o.act(&o.maker, "tb_look", look(first)).await.unwrap()["layout"]["cols"]["cy"], 1);
    let swapped = o.act(&o.maker, "tb_look", look("What,FY25 bal (+Dr),FY26 bal (+Dr)\nCash,90,100\nShares,-90,-100\n")).await.unwrap();
    assert!(swapped["sure"] == false || swapped["layout"]["cols"]["cy"] == 2, "{swapped}");
}

#[tokio::test]
async fn a_wrong_side_made_by_an_entry_shows_its_balance() {
    let o = Office::new("v3-side").await;
    let y = o.client("COMPANY", "I", 2026, json!({})).await;
    small(&o, y, SMALL).await;
    let e = o.entry(y, json!({"narration": "Too much", "kind": "books", "lines": [{"name": "Customers", "cy": -63000000}, {"name": "Sales", "cy": 63000000}]})).await;
    o.act(&o.checker, "entry_post", json!({"year": y, "id": e})).await.unwrap();
    let w = o.year(y).await["wrong_side"].clone();
    assert_eq!((w[0]["name"].clone(), w[0]["cy"].clone()), (json!("Customers"), json!(-3_000_000)), "{w}");
    // A ledger that only the entry holds is no exception, and it can be kept with a reason.
    let e = o.entry(y, json!({"narration": "Paid too early", "kind": "books", "lines": [{"name": "Audit fees payable", "code": "CO_EL031", "cy": 3000000}, {"name": "Cash in hand", "cy": -3000000}]})).await;
    o.act(&o.checker, "entry_post", json!({"year": y, "id": e})).await.unwrap();
    let find = |v: &Value| v.as_array().unwrap().iter().find(|w| w["name"] == "Audit fees payable").cloned();
    let w = find(&o.year(y).await["wrong_side"]).unwrap();
    assert_eq!(w["cy"], 3_000_000, "{w}");
    o.act(&o.maker, "keep_side", json!({"year": y, "id": w["id"], "reason": "Set off next month"})).await.unwrap();
    let now = o.year(y).await;
    assert!(find(&now["wrong_side"]).is_none());
    assert_eq!(find(&now["kept"]).unwrap()["cy"], 3_000_000);
}

#[tokio::test]
async fn the_udin_and_the_ca_stand_below_every_statement() {
    let o = Office::new("v3-udin").await;
    let y = o.client("COMPANY", "I", 2026, json!({})).await;
    small(&o, y, SMALL).await;
    let words = |b: Vec<u8>| {
        let mut xml = String::new();
        std::io::Read::read_to_string(&mut zip::ZipArchive::new(std::io::Cursor::new(b)).unwrap().by_name("word/document.xml").unwrap(), &mut xml).unwrap();
        xml
    };
    let path = format!("/api/out/{y}/statements/docx?set=rounded");
    // Nothing known: the lines are there, blank.
    let (_, file, name) = o.raw(&path).await;
    assert!(name.contains("_FS_FY2025-26_V1.docx"), "{name}");
    let blank = words(file);
    assert!(blank.contains(">UDIN:<") && blank.contains(">Membership number:<") && blank.contains(">Partner<"));
    let mut s = o.get("/api/state").await.1["office"]["settings"].clone();
    s["look"]["signs_as"] = json!("individual");
    s["look"]["signer"] = json!("A. Practitioner");
    s["look"]["member_no"] = json!("12345");
    s["look"]["firm"] = json!("");
    assert!(o.act(&o.maker, "settings_save", json!({"settings": s})).await.is_err());
    o.act(&o.checker, "settings_save", json!({"settings": s})).await.unwrap();
    // Only the reviewer enters it, and it must be a UDIN of this person, made after the year ended.
    assert!(o.act(&o.maker, "udin", json!({"year": y, "udin": "26012345ABCDEF1234"})).await.is_err());
    for (bad, why) in [("26012345ABCDEF123", "18 characters"), ("26054321ABCDEF1234", "membership number 054321"), ("25012345ABCDEF1234", "before the year ended")] {
        assert!(o.act(&o.checker, "udin", json!({"year": y, "udin": bad})).await.unwrap_err().1.contains(why), "{bad}");
    }
    o.act(&o.checker, "udin", json!({"year": y, "udin": "26 012345 abcdef 1234"})).await.unwrap();
    let (_, file, name) = o.raw(&path).await;
    assert!(name.contains("_FS_FY2025-26_V2.docx"), "{name}");
    let given = words(file);
    for t in ["UDIN: 26012345ABCDEF1234", "Name: A. Practitioner", ">Chartered Accountant<", "Membership number: 012345"] {
        assert_eq!(given.matches(t).count(), 4, "{t}");
    }
    assert!(!given.contains("Firm registration number"));
    // The same content keeps its version in every form. The audit trail says who entered the number.
    assert!(o.raw(&format!("/api/out/{y}/statements/pdf")).await.2.contains("_V2.pdf"));
    assert!(o.raw(&format!("/api/out/{y}/statements/xlsx")).await.2.contains("_V2.xlsx"));
    assert!(o.get(&format!("/api/audit/{y}")).await.1.to_string().contains("UDIN entered"));
    // One number, one document.
    let z = o.act(&o.maker, "client_save", json!({"name": "Second Limited", "entity": "COMPANY", "division": "I"})).await.unwrap()["client"].clone();
    let z = o.act(&o.maker, "year_new", json!({"client": z, "year_end": 2026, "unit": "lakh"})).await.unwrap()["year"].as_i64().unwrap();
    small(&o, z, SMALL).await;
    assert!(o.act(&o.checker, "udin", json!({"year": z, "udin": "26012345ABCDEF1234"})).await.unwrap_err().1.contains("already used"));
}

#[tokio::test]
async fn the_working_trial_balance_runs_from_opening_to_final_closing() {
    let o = Office::new("v3-moves").await;
    let y = o.client("COMPANY", "I", 2026, json!({})).await;
    small(&o, y, SMALL).await;
    let row = |v: &Value, n: &str| v["wtb"].as_array().unwrap().iter().find(|r| r["name"] == n).unwrap().clone();
    let before = o.year(y).await;
    assert_eq!(before["wtb_lacks"], json!([true, true]));
    assert!(o.act(&o.checker, "fill_moves", json!({"year": y})).await.is_err(), "only the preparer fills in");
    o.act(&o.maker, "fill_moves", json!({"year": y})).await.unwrap();
    let v = o.year(y).await;
    // Last year's profit of 2,00,000 goes to the retained earnings, so that the openings come to nil.
    assert_eq!(row(&v, "Retained earnings")["open"], -300_000_00);
    assert_eq!((row(&v, "Sales")["open"].clone(), row(&v, "Sales")["cr"].clone()), (json!(0), json!(1_000_000_00)));
    assert_eq!((row(&v, "Customers")["open"].clone(), row(&v, "Customers")["dr"].clone()), (json!(500_000_00), json!(100_000_00)));
    let t: Vec<i64> = v["wtb_totals"].as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect();
    assert_eq!((t[0], t[1] - t[2], t[3], t[6]), (0, 0, 0, 0));
    for r in v["wtb"].as_array().unwrap() {
        let n = |k: &str| r[k].as_i64().unwrap();
        assert_eq!(n("open") + n("dr") - n("cr"), n("book"), "{r}");
        assert_eq!(n("fin"), row(&before, r["name"].as_str().unwrap())["fin"].as_i64().unwrap(), "no figure moves");
    }
    assert!(v["wtb_note"].as_str().unwrap().contains("net movement"));
    assert!(o.act(&o.maker, "fill_moves", json!({"year": y})).await.is_err(), "nothing left to fill in");
    // A later file with closing balances only keeps the openings and asks for the transactions again.
    o.bring_in(y, "small.csv", csv(SMALL)).await;
    let v = o.year(y).await;
    assert_eq!((v["wtb_lacks"].clone(), row(&v, "Customers")["open"].clone()), (json!([false, true]), json!(500_000_00)));
}

/// A method that only the client can tell stands in brackets and never reaches the note.
#[tokio::test]
async fn a_policy_waits_for_the_method_of_the_client() {
    let o = Office::new("policy-method").await;
    let y = o.mapped().await;
    let p = o.year(y).await["policies"].as_array().unwrap().iter().find(|p| p["subject"] == "inventory").unwrap().clone();
    let text = p["offered"].as_str().unwrap();
    let save = |t: &str| json!({"year": y, "subject": p["subject"], "title": p["title"], "text": t});
    assert!(o.act(&o.maker, "policy_save", save(text)).await.unwrap_err().1.contains("square brackets"));
    assert!(o.act(&o.maker, "policy_save", json!({"year": y, "subjects": ["inventory"]})).await.is_err());
    o.act(&o.maker, "policy_save", save(&text.replace("[first in, first out or weighted average]", "weighted average"))).await.unwrap();
}
