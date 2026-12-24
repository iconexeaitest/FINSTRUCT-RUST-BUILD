//! Report formats of the office's own, end to end through the server: read, decided, approved, used, kept next year.
mod office;
use finstruct_reports::doc::{Block, Doc};
use office::{call, sent, Office};
use serde_json::{json, Value};

const OLD: &str = "We carried out our audit";
const EXTRA: &str = "The Company runs a workshop for its suppliers and we visited it during our audit.";

/// The program's report as another office would have worded it, for the year before and another client.
fn word(report: &Value, extra: bool) -> Value {
    let mut d: Doc = serde_json::from_value(report["doc"].clone()).unwrap();
    let mut at = 0;
    for (i, b) in d.blocks.iter_mut().enumerate() {
        if let Block::Para { text, .. } | Block::Item { text, .. } = b {
            if text.contains("We conducted our audit") {
                *text = text.replace("We conducted our audit", OLD);
                at = i + 1;
            }
        }
    }
    assert!(at > 0);
    if extra {
        d.blocks.insert(at, Block::Para { text: EXTRA.into(), level: 0, style: Default::default() });
    }
    sent(finstruct_reports::docx(&d, "Report", "Old Client", None).unwrap())
}
async fn view(o: &Office, y: i64) -> Value {
    o.get(&format!("/api/reports/{y}")).await.1
}
fn says(v: &Value, t: &str) -> bool {
    v["reports"][0]["doc"]["blocks"].to_string().contains(t)
}
fn rows<'a>(v: &'a Value, id: &Value) -> &'a Vec<Value> {
    v["formats"].as_array().unwrap().iter().find(|f| f["id"] == *id).unwrap()["rows"].as_array().unwrap()
}

#[tokio::test]
async fn an_own_format_is_decided_approved_used_and_kept_next_year() {
    let o = Office::new("formats").await;
    let y = o.mapped().await;
    let first = view(&o, y).await;
    assert_eq!(first["formats"], json!([]));
    let read = json!({"year": y, "kind": "auditor", "source": "file", "name": "Our report.docx", "data": word(&first["reports"][0], true)});

    // Who may do what, and what is no format at all.
    assert_eq!(o.act(&o.checker, "format_read", read.clone()).await.unwrap_err().0, 403);
    assert!(o.act(&o.maker, "format_read", json!({"year": y, "kind": "auditor", "source": "file", "name": "x.docx", "data": "bm8="})).await.is_err());
    assert!(o.act(&o.maker, "format_read", json!({"year": y, "kind": "auditor", "source": "last"})).await.unwrap_err().1.contains("no earlier year"));
    let mut wrong = read.clone();
    wrong["kind"] = json!("notice");
    assert!(o.act(&o.maker, "format_read", wrong).await.unwrap_err().1.contains("No paragraph"));

    // The program's own file has nothing to take over.
    let mut plain: Doc = serde_json::from_value(first["reports"][0]["doc"].clone()).unwrap();
    plain.own.clear();
    let data = sent(finstruct_reports::docx(&plain, "Report", "Any", None).unwrap());
    let same = o.act(&o.maker, "format_read", json!({"year": y, "kind": "auditor", "source": "file", "name": "a.docx", "data": data})).await.unwrap();
    assert!(same["id"].is_null() && same["same"].as_i64().unwrap() > 5, "{same}");

    let id = o.act(&o.maker, "format_read", read).await.unwrap()["id"].clone();
    let v = view(&o, y).await;
    assert!(!says(&v, OLD), "a draft changes no report");
    let list = rows(&v, &id);
    let item = list.iter().find(|r| r["mine"].as_str().is_some_and(|t| t.contains(OLD))).unwrap().clone();
    let extra = list.iter().find(|r| r["state"] == "extra").unwrap().clone();
    assert!(item["use"] == true && extra["use"] == false && extra["mine"] == EXTRA, "{item} {extra}");

    // A name, a figure or an old phrase never gets in, and a wording is decided by the preparer alone.
    let save = |row: &Value, more: Value| {
        let mut b = json!({"year": y, "id": id, "row": row["id"], "use": true});
        b.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        b
    };
    assert!(o.act(&o.maker, "format_save", save(&extra, json!({"words": "We found 14 cases at Mr. Rao's office."}))).await.is_err());
    assert_eq!(o.act(&o.checker, "format_save", save(&extra, json!({}))).await.unwrap_err().0, 403);
    o.act(&o.maker, "format_save", save(&extra, json!({}))).await.unwrap();

    // Not used before the reviewer approves it, and nobody approves a draft.
    let use_it = json!({"year": y, "kind": "auditor", "id": id});
    let approve = |yes: bool, reason: &str| json!({"year": y, "id": id, "approve": yes, "reason": reason});
    assert!(o.act(&o.maker, "format_use", use_it.clone()).await.is_err());
    assert!(o.act(&o.checker, "format_approve", approve(true, "")).await.is_err());
    let send = json!({"year": y, "id": id, "send": true, "title": "Our audit report"});
    o.act(&o.maker, "format_save", send.clone()).await.unwrap();
    assert_eq!(o.year(y).await["report_formats"]["sent"]["auditor"], 1);
    assert!(o.act(&o.maker, "format_save", save(&extra, json!({}))).await.is_err(), "sent is out of the preparer's hands");
    assert!(o.act(&o.maker, "format_use", use_it.clone()).await.is_err());
    assert_eq!(o.act(&o.maker, "format_approve", approve(true, "")).await.unwrap_err().0, 403);
    assert!(o.act(&o.checker, "format_approve", approve(false, "")).await.is_err(), "sent back without a reason");
    o.act(&o.checker, "format_approve", approve(false, "Name it better")).await.unwrap();
    assert_eq!(o.year(y).await["report_formats"]["returned"]["auditor"], 1);
    o.act(&o.maker, "format_save", send).await.unwrap();
    o.act(&o.checker, "format_approve", approve(true, "")).await.unwrap();
    assert!(!says(&view(&o, y).await, OLD), "approved is not yet chosen");
    assert!(o.act(&o.maker, "format_use", json!({"year": y, "kind": "board", "id": id})).await.is_err());
    assert_eq!(o.act(&o.checker, "format_use", use_it.clone()).await.unwrap_err().0, 403);
    o.act(&o.maker, "format_use", use_it.clone()).await.unwrap();

    // In the report: the wording at once, the extra paragraph only after its yearly answer.
    let v = view(&o, y).await;
    let r = &v["reports"][0];
    assert!(says(&v, OLD) && r["doc"]["formed"].as_array().unwrap().len() == 1);
    let asks = |v: &Value| v["reports"][0]["gaps"].as_array().unwrap().iter().filter(|g| g["label"].as_str().unwrap().contains("true this year")).count();
    assert_eq!(asks(&v), 1);
    let before = r["gaps"].as_array().unwrap().len();
    let left = |v: &Value| v["reports"][0]["open"].to_string();
    assert!(left(&v).contains(&format!("{before} ")), "an open extra stops the signature: {}", left(&v));
    let extra_id = extra["id"].as_str().unwrap().trim_start_matches("x:").to_string();
    let answer = |year: i64, a: Value| json!({"year": year, "kind": "auditor", "extra": extra_id, "answer": a});
    assert_eq!(o.act(&o.checker, "format_extra", answer(y, json!("true"))).await.unwrap_err().0, 403);
    assert!(o.act(&o.maker, "format_extra", answer(y, json!("maybe"))).await.is_err());
    o.act(&o.maker, "format_extra", answer(y, json!("out"))).await.unwrap();
    let v = view(&o, y).await;
    assert!(asks(&v) == 0 && !says(&v, EXTRA));
    o.act(&o.maker, "format_extra", answer(y, json!("true"))).await.unwrap();
    assert!(says(&view(&o, y).await, EXTRA));

    // Words for this client's year come before the format, and leaving them out brings the format back.
    let f = v["reports"][0]["doc"]["formed"][0].clone();
    let own = |w: &str| json!({"year": y, "kind": "auditor", "standard": f["standard"], "words": w});
    o.act(&o.maker, "own_words", own("We did the audit.")).await.unwrap();
    let v = view(&o, y).await;
    assert!(says(&v, "We did the audit.") && !says(&v, OLD));
    o.act(&o.maker, "own_words", own(f["standard"].as_str().unwrap())).await.unwrap();
    assert!(!says(&view(&o, y).await, OLD), "the program's words, for this year only");
    o.act(&o.maker, "own_words", own("")).await.unwrap();
    assert!(says(&view(&o, y).await, OLD));

    // An approved version never changes. The next one is another version, and it asks again.
    for (action, b) in [("format_drop", json!({"year": y, "id": id})), ("format_save", save(&extra, json!({"words": "Other words."}))), ("format_approve", approve(false, "x"))] {
        let who = if action == "format_approve" { &o.checker } else { &o.maker };
        assert!(o.act(who, action, b).await.is_err(), "{action}");
    }
    let two = o.act(&o.maker, "format_read", json!({"year": y, "kind": "auditor", "source": "copy", "id": id})).await.unwrap()["id"].clone();
    o.act(&o.maker, "format_save", json!({"year": y, "id": two, "row": extra["id"], "use": true, "words": "The Company runs two workshops for its suppliers."})).await.unwrap();
    o.act(&o.maker, "format_save", json!({"year": y, "id": two, "send": true, "title": "Our audit report"})).await.unwrap();
    o.act(&o.checker, "format_approve", json!({"year": y, "id": two, "approve": true})).await.unwrap();
    assert!(says(&view(&o, y).await, EXTRA), "the first version stays in use");
    o.act(&o.maker, "format_use", json!({"year": y, "kind": "auditor", "id": two})).await.unwrap();
    assert_eq!(asks(&view(&o, y).await), 1, "other words, asked again");
    o.act(&o.maker, "format_use", use_it).await.unwrap();
    o.act(&o.maker, "format_extra", answer(y, json!("true"))).await.unwrap();

    // Next year keeps the format and asks about its extra paragraph again.
    let rolled = o.act(&o.maker, "year_next", json!({"from": y})).await.unwrap()["year"].as_i64().unwrap();
    let v = view(&o, rolled).await;
    assert!(v["formats"].as_array().unwrap().iter().any(|f| f["id"] == id && f["chosen"] == true), "{}", v["error"]);
    assert!(asks(&v) == 1 && says(&v, OLD), "the wording stays, the extra paragraph is asked about again");

    // Last year's report is a source too, with what was worded for that year alone.
    o.act(&o.maker, "own_words", own("We did the audit.")).await.unwrap();
    let last = o.act(&o.maker, "format_read", json!({"year": rolled, "kind": "auditor", "source": "last"})).await.unwrap()["id"].clone();
    let v = view(&o, rolled).await;
    assert!(rows(&v, &last).iter().any(|r| r["mine"] == "We did the audit." && !r["use"].is_null()), "{:?}", rows(&v, &last));

    let trail = o.get(&format!("/api/audit/{y}")).await.1.to_string();
    for t in ["Report format read", "Report format sent for approval", "Report format sent back", "Report format approved", "Report format chosen", "Paragraph of the own format"] {
        assert!(trail.contains(t), "{t}");
    }
    assert_eq!(call(&o.app, "POST", "/api/do/format_read", "", Some(json!({"year": y})), &[]).await.0, 401);

    // A signed report holds its format and its answers.
    o.state.db.lock().unwrap().execute("INSERT INTO signed(year,kind,by_whom,at,doc) VALUES(?1,'auditor','V','x','{\"blocks\":[]}')", [y]).unwrap();
    for (action, b) in [("format_use", json!({"year": y, "kind": "auditor", "id": null})), ("format_extra", answer(y, Value::Null))] {
        assert!(o.act(&o.maker, action, b).await.unwrap_err().1.contains("is signed"), "{action}");
    }
}

/// A second client with a small trial balance, mapped.
async fn small_company(o: &Office) -> i64 {
    let c = o.act(&o.maker, "client_save", json!({"name": "Small Co", "entity": "COMPANY", "division": "II"})).await.unwrap()["client"].clone();
    let z = o.act(&o.maker, "year_new", json!({"client": c, "year_end": 2026, "unit": "rupee"})).await.unwrap()["year"].as_i64().unwrap();
    let data = sent("Ledger,Closing,Last year\nCash in hand,100,100\nEquity share capital,-100,-100\n");
    o.act(&o.maker, "tb_file", json!({"year": z, "name": "tb.csv", "data": data})).await.unwrap();
    o.act(&o.maker, "tb_accept", json!({"year": z})).await.unwrap();
    o.confirm_rest(z).await;
    z
}

#[tokio::test]
async fn a_format_of_one_client_stays_with_it() {
    let o = Office::new("formats-two").await;
    let y = o.mapped().await;
    let z = small_company(&o).await;
    let report = view(&o, y).await["reports"][0].clone();
    for office in [false, true] {
        let id =
            o.act(&o.maker, "format_read", json!({"year": y, "kind": "auditor", "source": "file", "name": "r.docx", "data": word(&report, false)})).await.unwrap()["id"].clone();
        o.act(&o.maker, "format_save", json!({"year": y, "id": id, "send": true, "title": "Ours", "office": office})).await.unwrap();
        o.act(&o.checker, "format_approve", json!({"year": y, "id": id, "approve": true})).await.unwrap();
        let there = view(&o, z).await["formats"].as_array().unwrap().iter().any(|f| f["id"] == id);
        assert_eq!(there, office);
        assert_eq!(o.act(&o.maker, "format_use", json!({"year": z, "kind": "auditor", "id": id})).await.is_ok(), office);
    }
}

/// The words of a format for the whole office go to every client. What else the file held stays with the client it was
/// read for, before and after the approval.
#[tokio::test]
async fn an_office_format_takes_nothing_of_its_first_client_along() {
    let o = Office::new("formats-office").await;
    let y = o.mapped().await;
    let z = small_company(&o).await;
    let mut report = view(&o, y).await["reports"][0].clone();
    let blocks = report["doc"]["blocks"].as_array_mut().unwrap();
    let at = blocks.iter().position(|b| b["text"].as_str().is_some_and(|t| t.contains("We conducted our audit"))).unwrap();
    blocks.insert(at + 1, json!({"is": "para", "text": "We verified stock of ₹ 14,25,000 held by Mr. Rao at the Pune yard.", "level": 0, "style": "plain"}));
    let file = json!({"year": y, "kind": "auditor", "source": "file", "name": "Purana Udyog.docx", "company": "Purana Udyog", "data": word(&report, true)});
    let secret = ["Purana", "14,25,000", "Rao", "Pune"];
    let clean = |v: &Value| secret.iter().all(|w| !v["formats"].to_string().contains(w));

    let id = o.act(&o.maker, "format_read", file.clone()).await.unwrap()["id"].clone();
    o.act(&o.maker, "format_save", json!({"year": y, "id": id, "send": true, "title": "Ours", "office": true})).await.unwrap();
    assert!(clean(&view(&o, z).await), "sent, not yet approved");
    assert!(!clean(&view(&o, y).await), "the client it was read for still shows it");
    assert_eq!(o.year(z).await["report_formats"]["sent"]["auditor"], Value::Null);
    let approve = |year: i64, id: &Value| json!({"year": year, "id": id, "approve": true});
    assert!(o.act(&o.checker, "format_approve", approve(z, &id)).await.is_err(), "approved where it was read");
    o.act(&o.checker, "format_approve", approve(y, &id)).await.unwrap();
    o.act(&o.maker, "format_use", json!({"year": z, "kind": "auditor", "id": id})).await.unwrap();
    let v = view(&o, z).await;
    assert!(clean(&v) && says(&v, OLD), "{}", v["formats"]);

    // The next version may take in another file, and is worked on under one client too.
    let two = o.act(&o.maker, "format_read", json!({"year": y, "kind": "auditor", "source": "copy", "id": id})).await.unwrap()["id"].clone();
    let mut more = file;
    more["id"] = two.clone();
    o.act(&o.maker, "format_read", more).await.unwrap();
    assert!(clean(&view(&o, z).await), "a draft of the next version");
    o.act(&o.maker, "format_save", json!({"year": y, "id": two, "send": true, "title": "Ours"})).await.unwrap();
    o.act(&o.checker, "format_approve", approve(y, &two)).await.unwrap();
    let v = view(&o, z).await;
    assert!(clean(&v) && v["formats"].as_array().unwrap().iter().any(|f| f["id"] == two && f["office"] == true));
}
