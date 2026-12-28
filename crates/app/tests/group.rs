//! The worked example of the build plan through the server's own door, in both divisions: clients, group, entries, figures.
mod office;
use office::{figure, sent, Office};
use serde_json::{json, Value};

const LAKH: i64 = 1_00_000_00;
type Line = (&'static str, &'static str, &'static str, i64, i64);

/// Ledger, head in Division I, head in Division II, this year and last year in lakh (F: in hundreds of dollars).
const PARENT: [Line; 13] = [
    ("Equity share capital", "CO_EL001", "IA_EL001", -1000, -1000),
    ("Retained earnings", "CO_EL007", "IA_EL006", -800, -800),
    ("Sales to Sterling", "CO_PL001", "IA_PL001", -500, 0),
    ("Sales", "CO_PL001", "IA_PL001", -1000, 0),
    ("Purchases", "CO_PL014", "IA_PL011", 1110, 0),
    ("Change in stock", "CO_PL020", "IA_PL013", -20, 0),
    ("Current tax", "CO_PL058", "IA_PL042", 110, 0),
    ("Stock-in-trade", "CO_AS031", "IA_AS038", 100, 80),
    ("Due from Sterling", "CO_AS034", "IA_AS042", 120, 0),
    ("Bank", "CO_AS036", "IA_AS047", 280, 120),
    ("Shares in Sterling", "CO_AS016", "IA_AS021", 900, 900),
    ("Shares in Falcon", "CO_AS016", "IA_AS021", 400, 400),
    ("Shares in Arcadia", "CO_AS017", "IA_AS021", 300, 300),
];
const STERLING: [Line; 14] = [
    ("Equity share capital", "CO_EL001", "IA_EL001", -600, -600),
    ("Retained earnings", "CO_EL007", "IA_EL006", -400, -400),
    ("Sales", "CO_PL001", "IA_PL001", -1200, 0),
    ("Purchases from Udaan", "CO_PL014", "IA_PL011", 500, 0),
    ("Purchases", "CO_PL014", "IA_PL011", 480, 0),
    ("Change in stock", "CO_PL020", "IA_PL013", -100, 0),
    ("Depreciation", "CO_PL033", "IA_PL023", 50, 0),
    ("Current tax", "CO_PL058", "IA_PL042", 70, 0),
    ("Plant", "CO_AS004", "IA_AS003", 500, 500),
    ("Accumulated depreciation", "CO_AS046", "IA_AS008", -50, 0),
    ("Stock-in-trade", "CO_AS031", "IA_AS038", 250, 150),
    ("Debtors", "CO_AS034", "IA_AS042", 200, 0),
    ("Bank", "CO_AS036", "IA_AS047", 415, 350),
    ("Due to Udaan", "CO_EL026", "IA_EL038", -115, 0),
];
/// In thousands of dollars times a hundred, so that lakh of them give the example's figures.
const FALCON: [Line; 6] = [
    ("Equity share capital", "CO_EL001", "IA_EL001", -400, -400),
    ("Retained earnings", "CO_EL007", "IA_EL006", -100, -100),
    ("Sales", "CO_PL001", "IA_PL001", -800, 0),
    ("Office costs", "CO_PL049", "IA_PL031", 700, 0),
    ("Debtors", "CO_AS034", "IA_AS042", 250, 200),
    ("Bank", "CO_AS036", "IA_AS047", 350, 300),
];

async fn fill(o: &Office, y: i64, two: bool, lines: &[Line], unit: i64) {
    let rows: String = lines.iter().map(|l| format!("{},{},{}\n", l.0, l.3 * unit, l.4 * unit)).collect();
    o.act(&o.maker, "tb_file", json!({"year": y, "name": "tb.csv", "data": sent(format!("Ledger,Closing,Last year\n{rows}"))})).await.unwrap();
    o.act(&o.maker, "tb_accept", json!({"year": y})).await.unwrap();
    for l in o.year(y).await["ledgers"].as_array().unwrap() {
        let x = lines.iter().find(|x| l["name"] == x.0).unwrap();
        o.act(&o.maker, "confirm", json!({"year": y, "ids": [l["id"]], "code": if two { x.2 } else { x.1 }})).await.unwrap();
    }
}
async fn company(o: &Office, name: &str, two: bool) -> i64 {
    let c = o.act(&o.maker, "client_save", json!({"name": name, "entity": "COMPANY", "division": if two { "II" } else { "I" }, "year_end": 2026, "unit": "lakh"})).await.unwrap()
        ["client"]
        .clone();
    o.act(&o.maker, "year_new", json!({"client": c, "year_end": 2026, "unit": "lakh"})).await.unwrap()["year"].as_i64().unwrap()
}
async fn save(o: &Office, y: i64, name: &str, data: Value) {
    let v = o.year(y).await;
    let id = v["group"]["parts"].as_array().unwrap().iter().find(|p| p["name"].as_str().unwrap().starts_with(name)).unwrap()["id"].clone();
    o.act(&o.maker, "group_part_save", json!({"year": y, "id": id, "data": data})).await.unwrap();
}
struct Group {
    parent: i64,
    sterling: i64,
    falcon: i64,
    year: i64,
}
/// From four trial balances to an added-up group with every fact given.
async fn group(o: &Office, two: bool) -> Group {
    let p = company(o, "Udaan Industries Limited", two).await;
    fill(o, p, two, &PARENT, 1_00_000).await;
    let sterling = company(o, "Sterling Components Private Limited", two).await;
    fill(o, sterling, two, &STERLING, 1_00_000).await;
    assert!(o.act(&o.checker, "group_new", json!({"parent_year": p})).await.unwrap_err().1.contains("Only the preparer"));
    let year = o.act(&o.maker, "group_new", json!({"parent_year": p})).await.unwrap()["year"].as_i64().unwrap();
    assert!(o.act(&o.maker, "group_new", json!({"parent_year": p})).await.is_err(), "one group for one parent and year");
    let falcon = o.act(&o.maker, "group_pack_new", json!({"year": year, "name": "Falcon Trading Inc", "currency": "usd"})).await.unwrap()["year"].as_i64().unwrap();
    fill(o, falcon, two, &FALCON, 1_000).await;
    for y in [sterling, falcon] {
        o.act(&o.maker, "group_part_add", json!({"year": year, "part_year": y})).await.unwrap();
        assert!(o.act(&o.maker, "group_part_add", json!({"year": year, "part_year": y})).await.is_err(), "an entity stands in the group once");
    }
    o.act(&o.maker, "group_part_add", json!({"year": year, "name": "Arcadia Fabrics Limited", "relation": "associate"})).await.unwrap();
    // The program finds the investments and what faces what. A person confirms.
    let g = o.year(year).await["group"].clone();
    assert!(g["parts"].as_array().unwrap().iter().skip(1).all(|p| p["invest"].as_array().unwrap().len() == 1), "{}", g["parts"]);
    assert_eq!(g["offers"].as_array().unwrap().len(), 2, "{}", g["offers"]);
    for x in g["offers"].as_array().unwrap() {
        let mut data = x.clone();
        data["reason"] = json!("Payment of 31 March, received on 1 April");
        o.act(&o.maker, "group_item_save", json!({"year": year, "kind": "pair", "data": data})).await.unwrap();
    }
    let e = o.act(&o.maker, "group_draft", json!({"year": year})).await.unwrap_err();
    assert!(e.1.contains("still missing"), "{}", e.1);
    let day = json!({"acquired": "31-03-2025", "control": "Voting rights", "policy": "none: the same policies", "audited": "ours", "country": "India"});
    let with = |more: Value| {
        let mut d = day.clone();
        d.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        d
    };
    save(o, year, "Sterling", with(json!({"share": "80"}))).await;
    save(o, year, "Falcon", with(json!({"share": "100", "country": "United States", "rates": {"close": "84", "close_last": "80", "average": "82", "average_last": "", "date": "80", "prior": "", "before": "", "source": "Reserve Bank of India reference rate"}}))).await;
    save(o, year, "Arcadia", with(json!({"share": "30", "net": 800 * LAKH, "profit": [100 * LAKH, 0]}))).await;
    let ids = |n: &str| g["parts"].as_array().unwrap().iter().find(|p| p["name"].as_str().unwrap().starts_with(n)).unwrap()["id"].clone();
    let gain = json!({"id": 0, "title": "Goods", "seller": ids("Udaan"), "buyer": ids("Sterling"), "ledger": "Stock-in-trade", "amount": [20 * LAKH, 0], "before": 0, "tax": "25", "open": false});
    o.act(&o.maker, "group_item_save", json!({"year": year, "kind": "gain", "data": gain})).await.unwrap();
    if !two {
        o.act(&o.maker, "group_item_save", json!({"year": year, "kind": "answers", "data": {"smc": "no"}})).await.unwrap();
    }
    let needs = o.year(year).await["group"]["needs"].clone();
    assert_eq!(needs, json!([]));
    o.act(&o.maker, "group_add_up", json!({"year": year})).await.unwrap();
    // What does not agree has no head of its own: a person gives it.
    for l in o.year(year).await["ledgers"].as_array().unwrap().iter().filter(|l| l["code"].is_null()) {
        o.act(&o.maker, "confirm", json!({"year": year, "ids": [l["id"]], "code": if two { "IA_AS049" } else { "CO_AS107" }})).await.unwrap();
    }
    Group { parent: p, sterling, falcon, year }
}
async fn post(o: &Office, y: i64) {
    for e in o.year(y).await["entries"].as_array().unwrap().iter().filter(|e| e["status"] == "draft") {
        o.act(&o.checker, "entry_post", json!({"year": y, "id": e["id"]})).await.unwrap();
    }
}
fn gate(v: &Value, name: &str) -> (bool, String) {
    let g = v["gates"].as_array().unwrap().iter().find(|g| g["label"].as_str().unwrap_or("").contains(name)).unwrap_or_else(|| panic!("{}", v["gates"]));
    (g["ok"] == true, g.to_string())
}

#[tokio::test]
async fn the_answer_key_comes_out_of_the_office() {
    for two in [false, true] {
        let o = Office::new(if two { "group-2" } else { "group-1" }).await;
        let g = group(&o, two).await;
        post(&o, g.year).await;
        let v = o.year(g.year).await;
        for (sheet, key, one, two_) in
            [("bs", "bs.assets", 2614, 2619), ("pl", "pl.pat", 592, 597), ("cfs", "cf.a", 271, 271), ("cfs", "cf.fx", 13, 13), ("cfs", "cf.close", 994, 994)]
        {
            assert_eq!(figure(&v, sheet, key, "cy"), if two { two_ } else { one } * LAKH, "{two} {key}");
        }
        assert!(v["group"]["proofs"].as_array().unwrap().iter().all(|p| p["ok"] == true), "{}", v["group"]["proofs"]);
        assert_eq!(v["group"]["in_step"], true);
        assert!(v["group"]["steps"].as_array().unwrap().iter().all(|s| s["state"] == "posted"), "{}", v["group"]["steps"]);
        assert_eq!(v["client"]["prints"], "Udaan Industries Limited");
        for (what, form) in [("group", "xlsx"), ("aoc1", "xlsx"), ("aoc1", "docx"), ("aoc1", "pdf"), ("statements", "xlsx"), ("statements", "docx"), ("statements", "pdf")] {
            let c = o.state.db.lock().unwrap();
            let f = finstruct::out::make(&c, g.year, what, form, "both").unwrap_or_else(|e| panic!("{what} {form}: {e}"));
            if let Ok(dir) = std::env::var("GROUP_FILES") {
                std::fs::write(format!("{dir}/{two}-{}", f.name), &f.bytes).unwrap();
            }
        }
        // The auditor's report speaks of the group, and the Board's report of the parent tells of its entities.
        save(
            &o,
            g.year,
            "Sterling",
            json!({"audited": "other", "auditor": "Sample & Co", "caro": "3(vii)(a): a delay in paying provident fund in two months", "cin": "U00000KA2000PTC000000"}),
        )
        .await;
        save(&o, g.year, "Arcadia", json!({"audited": "unaudited", "caro": "none"})).await;
        o.act(&o.maker, "answers", json!({"year": g.year, "answers": {"group_unaudited": "no", "is_public": true, "is_listed": false, "is_opc": false, "is_bank_or_insurance": false, "special_act": false, "holding_or_subsidiary": true}, "source": "Client's letter"})).await.unwrap();
        o.act(&o.maker, "answers", json!({"year": g.parent, "answers": {"has_group": true, "is_public": true}, "source": "Client's letter"})).await.unwrap();
        let says = |y: i64, what: &str| {
            let c = o.state.db.lock().unwrap();
            if let (Ok(dir), "auditor") = (std::env::var("GROUP_FILES"), what) {
                let f = finstruct::out::make(&c, y, what, "pdf", "both").unwrap();
                std::fs::write(format!("{dir}/{two}-{}", f.name), &f.bytes).unwrap();
            }
            json!(finstruct::reports::doc(&c, y, what).unwrap().2).to_string()
        };
        let a = says(g.year, "auditor");
        for t in [
            "the accompanying consolidated financial statements of Udaan Industries Limited (hereinafter referred to as",
            "the consolidated state of affairs of the Group",
            "We did not audit the financial statements of one subsidiary, Sterling Components Private Limited",
            "share of net profit of ₹ 30.00 lakh for the year in respect of one associate, Arcadia Fabrics Limited",
            "are not material to the Group",
            "3(vii)(a): a delay in paying provident fund",
            "to the extent applicable, that",
        ] {
            assert!(a.contains(t), "{t}\n{a}");
        }
        assert!(!a.contains("the Company "), "the company that reports is the Holding Company");
        let b = says(g.parent, "board");
        assert!(b.contains("Form AOC-1") && b.contains("Sterling Components Private Limited (subsidiary, 80%)"), "{b}");
        // Nothing of a client year is signed yet, so the group waits for them or for the reviewer's reason.
        assert!(!gate(&v, "onsolidation").0);
        for p in v["group"]["parts"].as_array().unwrap().iter().filter(|p| p["state"] == "open") {
            let b = json!({"year": g.year, "id": p["id"], "reason": "The entity is signed next week"});
            assert!(o.act(&o.maker, "group_unlocked_ok", b.clone()).await.unwrap_err().1.contains("Only the reviewer"));
            o.act(&o.checker, "group_unlocked_ok", b).await.unwrap();
        }
        let v = o.year(g.year).await;
        assert!(gate(&v, "onsolidation").0, "{}", gate(&v, "onsolidation").1);
        // The head of a ledger belongs to the entity. Another one here stops the group until it is added up again.
        let sales = v["ledgers"].as_array().unwrap().iter().find(|l| l["name"] == "Debtors").unwrap().clone();
        o.act(&o.maker, "confirm", json!({"year": g.year, "ids": [sales["id"]], "code": if two { "IA_AS041" } else { "CO_AS033" }})).await.unwrap();
        let e = gate(&o.year(g.year).await, "onsolidation");
        assert!(!e.0 && e.1.contains("another head"), "{}", e.1);
        // A change in an entity's own year puts the group out of date, and adding up again drafts what changed.
        let ids = o.year(g.sterling).await["ledgers"].clone();
        let rent = ids.as_array().unwrap().iter().find(|l| l["name"] == "Purchases").unwrap().clone();
        o.act(&o.maker, "entry_save", json!({"year": g.sterling, "narration": "Purchases not booked", "kind": "correct", "lines": [
            {"name": "Purchases", "code": rent["code"], "cy": 10 * LAKH, "py": 0}, {"name": "Bank", "code": if two { "IA_AS047" } else { "CO_AS036" }, "cy": -10 * LAKH, "py": 0}]}))
            .await
            .unwrap();
        post(&o, g.sterling).await;
        let v = o.year(g.year).await;
        assert!(!gate(&v, "onsolidation").0 && v["group"]["parts"][1]["state"] == "changed", "{}", v["group"]["parts"][1]);
        o.act(&o.maker, "group_add_up", json!({"year": g.year})).await.unwrap();
        post(&o, g.year).await;
        let v = o.year(g.year).await;
        assert_eq!(figure(&v, "pl", "pl.pat", "cy"), if two { 587 } else { 582 } * LAKH);
        let others = if two { "bs.equity-non-controlling-interests" } else { "bs.minority-interest-minority-interest" };
        assert_eq!(figure(&v, "bs", others, "cy"), 238 * LAKH, "others bear a fifth");
        // A reporting pack is not a year that somebody signs, and an entity in a group is not erased.
        assert!(!gate(&o.year(g.falcon).await, "eporting pack").0);
        let c = o.year(g.sterling).await["client"].clone();
        let e = o.act(&o.checker, "client_erase", json!({"id": c["id"], "client": c["id"], "name": c["name"]})).await.unwrap_err();
        assert!(e.1.contains("group"), "{}", e.1);
    }
}

#[tokio::test]
async fn an_ordinary_year_is_no_group() {
    let o = Office::new("group-0").await;
    let y = company(&o, "Single Limited", true).await;
    let v = o.year(y).await;
    assert_eq!((v["group"]["is"].clone(), v["group"]["may"].clone()), (json!(false), json!(true)));
    for a in ["group_part_add", "group_part_save", "group_part_drop", "group_at", "group_item_save", "group_item_drop", "group_add_up", "group_draft"] {
        assert_eq!(o.act(&o.checker, a, json!({"year": y})).await.unwrap_err().0, 403, "{a}");
        assert!(o.act(&o.maker, a, json!({"year": y})).await.is_err(), "{a}");
    }
}

/// The books of a quiet year: balances brought forward, the result in the surplus, nothing else.
fn quiet(lines: &[Line]) -> Vec<Line> {
    let result: i64 = lines.iter().filter(|l| l.1.contains("_PL")).map(|l| l.3).sum();
    lines
        .iter()
        .filter(|l| !l.1.contains("_PL"))
        .map(|l| (l.0, l.1, l.2, l.3 + if l.0 == "Retained earnings" { result } else { 0 }, l.3 + if l.0 == "Retained earnings" { result } else { 0 }))
        .collect()
}

#[tokio::test]
async fn the_next_year_starts_from_the_group_of_the_last() {
    for two in [false, true] {
        let o = Office::new(if two { "group-n2" } else { "group-n1" }).await;
        let g = group(&o, two).await;
        post(&o, g.year).await;
        let was = o.year(g.year).await;
        for (y, lines, unit) in [(g.parent, &PARENT[..], 1_00_000), (g.sterling, &STERLING[..], 1_00_000), (g.falcon, &FALCON[..], 1_000)] {
            let n = o.act(&o.maker, "year_next", json!({"from": y})).await.unwrap()["year"].as_i64().unwrap();
            // Last year's own statements carry the income of last year, so it stays beside the new figures.
            let mut rows = quiet(lines);
            rows.iter_mut().for_each(|r| r.4 = lines.iter().find(|l| l.0 == r.0).unwrap().3);
            rows.extend(lines.iter().filter(|l| l.1.contains("_PL")).map(|l| (l.0, l.1, l.2, 0, l.3)));
            fill(&o, n, two, &rows, unit).await;
        }
        let n = o.act(&o.maker, "year_next", json!({"from": g.year})).await.unwrap()["year"].as_i64().unwrap();
        let v = o.year(n).await;
        assert_eq!((v["group"]["is"].clone(), v["group"]["parts"].as_array().unwrap().len()), (json!(true), 4));
        // The rates, results and unsold goods of the new year are asked for. Nothing of last year stands in for them.
        let asked: Vec<&str> = v["group"]["needs"].as_array().unwrap().iter().filter_map(|n| n["field"].as_str()).collect();
        assert!(["close", "average", "profit", "gain"].iter().all(|k| asked.contains(k)), "{asked:?}");
        let old = v["group"]["parts"].as_array().unwrap().iter().find(|p| p["name"] == "Falcon Trading Inc").unwrap()["rates"].clone();
        save(&o, n, "Falcon", json!({"rates": {"close": "84", "average": "84", "close_last": old["close_last"], "average_last": old["average_last"], "date": old["date"], "prior": old["prior"], "before": old["before"], "source": "Reserve Bank of India reference rate"}})).await;
        save(&o, n, "Arcadia", json!({"profit": [0, 100 * LAKH]})).await;
        let mut gain = v["group"]["gains"][0].clone();
        gain["amount"] = json!([20 * LAKH, 20 * LAKH]);
        o.act(&o.maker, "group_item_save", json!({"year": n, "kind": "gain", "id": gain["id"], "data": gain})).await.unwrap();
        for p in o.year(n).await["group"]["pairs"].as_array().unwrap() {
            let mut data = p.clone();
            data["reason"] = json!("Still on its way");
            data.as_object_mut().unwrap().remove("off");
            o.act(&o.maker, "group_item_save", json!({"year": n, "kind": "pair", "id": p["id"], "data": data})).await.unwrap();
        }
        o.act(&o.maker, "group_add_up", json!({"year": n})).await.unwrap();
        assert_eq!(o.year(n).await["group"]["needs"], json!([]));
        for l in o.year(n).await["ledgers"].as_array().unwrap().iter().filter(|l| l["code"].is_null()) {
            o.act(&o.maker, "confirm", json!({"year": n, "ids": [l["id"]], "code": if two { "IA_AS049" } else { "CO_AS107" }})).await.unwrap();
        }
        post(&o, n).await;
        let v = o.year(n).await;
        assert!(v["group"]["proofs"].as_array().unwrap().iter().all(|p| p["ok"] == true), "{}", v["group"]["proofs"]);
        // Last year in the new statements is this year in the old ones, line by line.
        for sheet in ["bs", "pl"] {
            for l in was["pack"][sheet]["lines"].as_array().unwrap().iter().filter(|l| l["cy"].as_i64().is_some_and(|c| c != 0)) {
                assert_eq!(figure(&v, sheet, l["key"].as_str().unwrap(), "py"), l["cy"].as_i64().unwrap(), "{two} {}", l["key"]);
            }
        }
        assert_eq!(figure(&v, "bs", "bs.assets", "cy"), figure(&was, "bs", "bs.assets", "cy"));
        assert_eq!(figure(&v, "pl", "pl.pat", "cy"), 0);
    }
}

/// What an auditor could once do and must not: each was a defect of the test of 4.1.
#[tokio::test]
async fn a_group_refuses_what_would_put_other_figures_in_it() {
    for two in [false, true] {
        let o = Office::new(if two { "group-r2" } else { "group-r1" }).await;
        let g = group(&o, two).await;
        let y = g.year;
        for a in ["tb_file", "tb_accept", "py_file", "py_typed", "branch_add", "branch_combine", "branch_mode"] {
            let e = o.act(&o.maker, a, json!({"year": y, "name": "x", "lines": []})).await.unwrap_err();
            assert!(e.1.contains("entities"), "{a}: {}", e.1);
        }
        for a in ["tally_tb", "zoho_tb"] {
            assert!(o.act(&o.maker, a, json!({"year": y})).await.is_err(), "{a}");
        }
        // A line that the program works out is not a segment of the group.
        let e = o.act(&o.maker, "fact", json!({"year": y, "key": "list.group-seg", "value": "Not allocated, and between segments|1|0|0|0|0|0|0"})).await.unwrap_err();
        assert!(e.1.contains("own name"), "{}", e.1);
        // An item that is not there cannot be changed or removed.
        for kind in ["pair", "gain", "out"] {
            assert!(o.act(&o.maker, "group_item_drop", json!({"year": y, "kind": kind, "id": 99_999})).await.is_err(), "{kind}");
        }
        for (a, b) in
            [("reclass_drop", json!({"year": y, "id": 99_999})), ("report_drop", json!({"year": y, "kind": "none"})), ("pair_drop", json!({"year": g.sterling, "id": 99_999}))]
        {
            assert!(o.act(&o.maker, a, b).await.is_err(), "{a}");
        }
        // AS 21 measures goodwill on the equity in the books: Division I takes no fair values. Division II does.
        let v = o.year(y).await;
        let id = v["group"]["parts"].as_array().unwrap().iter().find(|p| p["name"].as_str().unwrap().starts_with("Sterling")).unwrap()["id"].clone();
        let said = o.act(&o.maker, "group_part_save", json!({"year": y, "id": id, "data": {"nci_fair": 250 * LAKH}})).await;
        assert_eq!(said.is_ok(), two, "{said:?}");
        // A gain needs a rate that is a rate, and a ledger that the buyer has.
        let gain = v["group"]["gains"][0].clone();
        for (field, bad) in [("tax", "abc"), ("ledger", "No such ledger")] {
            let mut data = gain.clone();
            data[field] = json!(bad);
            assert!(o.act(&o.maker, "group_item_save", json!({"year": y, "kind": "gain", "id": gain["id"], "data": data})).await.is_err(), "{field}");
        }
        // A reporting pack belongs to a group.
        assert!(o.act(&o.maker, "group_pack_new", json!({"year": g.sterling, "name": "X FZE", "currency": "AED"})).await.is_err());
    }
}
