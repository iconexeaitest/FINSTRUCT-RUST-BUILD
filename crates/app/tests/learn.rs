//! Due dates of the office with the agent that looks for changed ones, and what the program has learnt.
mod office;
use finstruct::db;
use office::Office;
use serde_json::{json, Value};

fn due<'a>(v: &'a Value, id: &str) -> &'a Value {
    v["dates"].as_array().unwrap().iter().find(|d| d["id"] == id).unwrap_or(&Value::Null)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_date_is_entered_by_one_person_and_approved_by_the_other() {
    let o = Office::new("dates").await;
    let y = o.mapped().await;
    let reports = || async { o.get(&format!("/api/reports/{y}")).await.1 };
    let end = o.year(y).await["year_end"].as_i64().unwrap();
    let before = due(&reports().await, "aoc4").clone();
    let change = |date: String, office: bool| json!({"year": y, "of": "aoc4", "date": date, "year_end": end, "source": "Invented circular 1", "url": "https://www.mca.gov.in/x", "office": office});

    assert_eq!(o.act(&o.checker, "date_save", change(format!("28-02-{}", end + 1), false)).await.unwrap_err().1, "Only the preparer can do this");
    for (k, v, says) in [
        ("date", json!("31-02-2027"), "dd-mm-yyyy"),
        ("date", json!(format!("01-01-{end}")), "after the year end"),
        ("source", json!(" "), "is needed"),
        ("url", json!("http://x"), "https"),
        ("of", json!("no such"), "not in the list"),
    ] {
        let mut b = change(format!("28-02-{}", end + 1), false);
        b[k] = v;
        assert!(o.act(&o.maker, "date_save", b).await.unwrap_err().1.contains(says), "{k}");
    }
    let id = o.act(&o.maker, "date_save", change(format!("28-02-{}", end + 1), false)).await.unwrap()["id"].clone();
    let waits = due(&reports().await, "aoc4").clone();
    assert_eq!((&waits["left"], waits["changes"][0]["status"].as_str()), (&before["left"], Some("waiting")), "it counts only when approved");
    assert_eq!(o.act(&o.maker, "date_approve", json!({"year": y, "id": id, "accept": true})).await.unwrap_err().1, "Only the reviewer can do this");
    o.act(&o.checker, "date_approve", json!({"year": y, "id": id, "accept": true})).await.unwrap();
    let after = due(&reports().await, "aoc4").clone();
    assert_ne!(after["left"], before["left"]);
    assert_eq!((&after["due"], &after["extended"]), (&before["due"], &before["extended"]), "the row of the program stays");
    assert!(o.act(&o.maker, "date_drop", json!({"year": y, "id": id})).await.unwrap_err().1.contains("only the reviewer"));

    // One of the office's own, for all companies.
    let own = json!({"year": y, "office": true, "entities": ["COMPANY"], "what": "Send the file to the bank", "law": "Sanction letter", "how": "yearly", "day": "31-12", "source": "The bank"});
    let mine = o.act(&o.maker, "date_save", own).await.unwrap()["id"].clone();
    assert_eq!(due(&reports().await, &format!("own{mine}"))["due"], json!(format!("{end}-12-31")));
    o.act(&o.checker, "date_approve", json!({"year": y, "id": mine, "accept": false, "reason": "Another bank"})).await.unwrap();
    o.act(&o.maker, "date_drop", json!({"year": y, "id": mine})).await.unwrap();
    o.act(&o.checker, "date_drop", json!({"year": y, "id": id})).await.unwrap();
    assert_eq!(due(&reports().await, "aoc4"), &before, "everything can be taken back");
    let c = o.state.db.lock().unwrap();
    let said: Vec<String> =
        c.prepare("SELECT action FROM audit WHERE action LIKE 'Due date%' ORDER BY id").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    assert_eq!(said, ["Due date entered", "Due date approved", "Due date entered", "Due date returned", "Due date taken back", "Due date taken back"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_agent_for_dates_is_off_reads_only_listed_sites_and_changes_nothing() {
    let o = Office::new("look").await;
    let y = o.mapped().await;
    assert!(o.act(&o.maker, "dates_look", json!({"page": "gst"})).await.unwrap_err().1.contains("is off"));
    let mut s = o.get("/api/state").await.1["office"]["settings"].clone();
    s["look_dates"] = json!(true);
    o.act(&o.checker, "settings_save", json!({"settings": s})).await.unwrap();
    for a in ["https://example.com/", "http://www.gst.gov.in/", "https://127.0.0.1/", "", "https://gov.in.example.com/"] {
        assert!(o.act(&o.maker, "dates_look", json!({"address": a})).await.is_err(), "{a}");
    }
    let before = o.get(&format!("/api/reports/{y}")).await.1["dates"].clone();
    let v = o.act(&o.maker, "dates_read", json!({"text": include_str!("../../connect/tests/pages/registrar.html")})).await.unwrap();
    assert_eq!((v["finds"].as_array().unwrap().len(), v["finds"][0]["rows"][0].as_str()), (2, Some("aoc4")));
    assert_eq!(o.get(&format!("/api/reports/{y}")).await.1["dates"], before, "it only shows what it read");
    assert!(finstruct::people::refused_in_practice("dates_look"));
}

/// Puts a year into the database as an earlier year would have left it: name, balance and confirmed head.
fn put_year(o: &Office, client: i64, end: i32, ledgers: &[(&str, i64, Option<&str>)]) -> i64 {
    let c = o.state.db.lock().unwrap();
    c.execute("INSERT INTO years(client,year_end,unit,changed) VALUES(?1,?2,'lakh','01-01-2026 10:00:00')", (client, end)).unwrap();
    let y = c.last_insert_rowid();
    for (pos, (name, cy, code)) in ledgers.iter().enumerate() {
        c.execute("INSERT INTO ledgers(year,pos,name,cy,py,code) VALUES(?1,?2,?3,?4,0,?5)", (y, pos as i64, name, cy, code)).unwrap();
    }
    y
}
fn of_kind<'a>(lessons: &'a [Value], kind: &str) -> Vec<&'a Value> {
    lessons.iter().filter(|l| l["kind"] == kind).collect()
}
async fn lessons(o: &Office) -> Vec<Value> {
    o.get("/api/state").await.1["lessons"].as_array().unwrap().clone()
}
async fn client(o: &Office, name: &str) -> i64 {
    o.act(&o.maker, "client_save", json!({"name": name, "entity": "COMPANY", "division": "II"})).await.unwrap()["client"].as_i64().unwrap()
}
const RIGHT: &str = "IA_EL037";
const WRONG: &str = "IA_EL038";

/// Offered, tried, approved, used, marked down, paused, refused and forgotten.
#[tokio::test(flavor = "multi_thread")]
async fn a_mapping_lesson_is_tried_approved_marked_down_paused_and_forgotten() {
    let o = Office::new("lesson").await;
    let (a, b) = (client(&o, "Alpha Limited").await, client(&o, "Beta Limited").await);
    let y = put_year(&o, a, 2026, &[("Zebu 1", -100, None), ("Cash on hand", 100, None)]);
    let id_of = |v: &Value, name: &str| v["ledgers"].as_array().unwrap().iter().find(|l| l["name"] == name).unwrap()["id"].clone();
    o.act(&o.maker, "run", json!({"year": y})).await.unwrap();
    let ledger = id_of(&o.year(y).await, "Zebu 1");
    let offered = o.act(&o.maker, "confirm", json!({"year": y, "ids": [ledger], "code": RIGHT})).await.unwrap()["rule"].clone();
    assert_eq!((offered["words"].as_str(), offered["office"].as_bool()), (Some("zebu"), Some(false)), "a word that only one client uses stays with that client");
    let id = offered["id"].clone();
    let all = lessons(&o).await;
    assert_eq!((all[0]["status"].as_str(), all[0]["client"].as_str(), all[0]["replay"]["years"].as_i64()), (Some("offered"), Some("Alpha Limited"), Some(0)));

    // Before the approval it votes for nobody. The preparer cannot approve it.
    let vote = |v: &Value, name: &str| {
        v["ledgers"].as_array().unwrap().iter().find(|l| l["name"] == name).unwrap()["proposal"]["votes"].as_array().unwrap().iter().find(|v| v["agent"] == "R").cloned()
    };
    let next = put_year(&o, a, 2027, &[("Zebu 5 north", -10, None), ("Zebu 6 south", -20, None), ("Zebu 7 east", -30, None), ("Cash on hand", 60, None)]);
    o.act(&o.maker, "run", json!({"year": next})).await.unwrap();
    assert!(vote(&o.year(next).await, "Zebu 5 north").is_none());
    assert_eq!(o.act(&o.maker, "lesson_approve", json!({"id": id})).await.unwrap_err().1, "Only the reviewer can do this");

    // A finished year in which a person chose something else blocks it.
    let old = put_year(&o, a, 2025, &[("Zebu 9", -100, Some(WRONG)), ("Cash on hand", 100, Some("IA_AS042"))]);
    assert!(o.act(&o.checker, "lesson_approve", json!({"id": id})).await.unwrap_err().1.contains("puts 1 ledger under a head that no person chose"));
    o.state.db.lock().unwrap().execute("UPDATE ledgers SET code=?2 WHERE year=?1 AND code=?3", (old, RIGHT, WRONG)).unwrap();
    o.act(&o.checker, "lesson_approve", json!({"id": id})).await.unwrap();

    // It proposes and confirms nothing, and only for its own client.
    o.act(&o.maker, "run", json!({"year": next})).await.unwrap();
    let v = o.year(next).await;
    assert!(v["ledgers"].as_array().unwrap().iter().all(|l| l["code"].is_null()));
    assert_eq!(vote(&v, "Zebu 5 north").unwrap()["score"], 97);
    let other = put_year(&o, b, 2027, &[("Zebu 5 north", -10, None), ("Cash on hand", 10, None)]);
    o.act(&o.maker, "run", json!({"year": other})).await.unwrap();
    assert!(vote(&o.year(other).await, "Zebu 5 north").is_none());

    // One miss marks it down, two pause it.
    o.act(&o.maker, "confirm", json!({"year": next, "ids": [id_of(&v, "Zebu 5 north")], "code": RIGHT})).await.unwrap();
    o.act(&o.maker, "confirm", json!({"year": next, "ids": [id_of(&v, "Zebu 6 south")], "code": WRONG})).await.unwrap();
    let mine = |l: &[Value]| l.iter().find(|l| l["id"] == id).unwrap().clone();
    let l = mine(&lessons(&o).await);
    assert_eq!((l["uses"].as_i64(), l["hits"].as_i64(), l["down"].as_bool(), l["status"].as_str()), (Some(2), Some(1), Some(true), Some("approved")));
    o.act(&o.maker, "run", json!({"year": next})).await.unwrap();
    let r = vote(&o.year(next).await, "Zebu 7 east").unwrap();
    assert_eq!((r["score"].as_i64(), r["why"].as_str().unwrap().contains("right 1 of 2 times")), (Some(80), true));
    o.act(&o.maker, "confirm", json!({"year": next, "ids": [id_of(&v, "Zebu 7 east")], "code": WRONG})).await.unwrap();
    assert_eq!(mine(&lessons(&o).await)["status"], "paused");
    o.act(&o.maker, "confirm", json!({"year": next, "ids": [id_of(&v, "Cash on hand")], "code": "IA_AS042"})).await.unwrap();
    assert!(o.act(&o.checker, "lesson_approve", json!({"id": id})).await.unwrap_err().1.contains("puts 2 ledgers"), "the finished year now speaks against it");

    // Forgotten: no word of it is left, and the audit trail has only its number.
    o.act(&o.checker, "lesson_forget", json!({"id": id})).await.unwrap();
    assert!(!lessons(&o).await.iter().any(|l| l["id"] == id));
    let c = o.state.db.lock().unwrap();
    assert_eq!(c.query_row("SELECT count(*) FROM lesson_uses WHERE lesson=?1", [id.as_i64()], |r| r.get::<_, i64>(0)).unwrap(), 0);
    let said: Vec<(String, String)> = c
        .prepare("SELECT action,detail FROM audit WHERE action LIKE 'Lesson%' ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(said.iter().any(|s| s.0 == "Lesson paused") && said.last().unwrap().0 == "Lesson forgotten");
    assert!(said.iter().all(|s| !s.1.to_lowercase().contains("zebu")), "{said:?}");
}

/// Rules that version 4.0 accepted are tried when they come over.
#[tokio::test(flavor = "multi_thread")]
async fn old_rules_become_lessons() {
    let o = Office::new("oldrules").await;
    let a = client(&o, "Alpha Limited").await;
    put_year(&o, a, 2025, &[("Zebu 9", -100, Some(WRONG)), ("Yak 2", -100, Some(RIGHT)), ("Cash on hand", 200, Some("IA_AS042"))]);
    {
        let c = o.state.db.lock().unwrap();
        for (w, s) in [("zebu", "accepted"), ("yak", "accepted"), ("emu", "offered"), ("gnu", "rejected")] {
            c.execute("INSERT INTO rules(words,debit,code,status,by_whom) VALUES(?1,0,?2,?3,'Asha')", (w, RIGHT, s)).unwrap();
        }
        finstruct::learn::bring_over(&c).unwrap();
        finstruct::learn::bring_over(&c).unwrap();
        assert_eq!(c.query_row("SELECT count(*) FROM rules", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        assert!(db::audit_break(&c).unwrap().is_none());
    }
    let status: Vec<_> = lessons(&o).await.iter().rev().map(|l| l["status"].as_str().unwrap().to_string()).collect();
    assert_eq!(status, ["paused", "approved", "offered", "rejected"]);
}

/// Copies a year with everything in it to another year end, the way a second year would look.
fn copy_year(o: &Office, year: i64, end: i32, tables: &[&str]) -> i64 {
    let c = o.state.db.lock().unwrap();
    c.execute("INSERT INTO years(client,year_end,unit,format,changed) SELECT client,?2,unit,format,changed FROM years WHERE id=?1", (year, end)).unwrap();
    let new = c.last_insert_rowid();
    for t in tables {
        let cols: Vec<String> =
            c.prepare("SELECT name FROM pragma_table_info(?1) WHERE name NOT IN('id','year')").unwrap().query_map([t], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        let cols = cols.iter().map(|c| format!("\"{c}\"")).collect::<Vec<_>>().join(",");
        c.execute(&format!("INSERT INTO {t}(year,{cols}) SELECT ?2,{cols} FROM {t} WHERE year=?1"), (year, new)).unwrap();
    }
    new
}

/// What was done for a client in two years running is proposed in the third, and never done by the program.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_teaches_by_doing_the_same_twice() {
    let o = Office::new("twice").await;
    let y = o.mapped().await;
    let v = o.year(y).await;
    let end = v["year_end"].as_i64().unwrap() as i32;
    for w in v["wrong_side"].as_array().unwrap() {
        o.act(&o.maker, "keep_side", json!({"year": y, "id": w["id"], "reason": "Set off by contract"})).await.unwrap();
    }
    let two: Vec<&Value> = v["ledgers"].as_array().unwrap().iter().filter(|l| l["code"].as_str().is_some_and(|c| c.contains("_PL") || c.contains("EX"))).take(2).collect();
    let line = |l: &Value, cy: &str| json!({"name": l["name"], "code": l["code"], "cy": cy, "py": "0"});
    let entry = o
        .act(&o.maker, "entry_save", json!({"year": y, "narration": "Audit fee for the year", "kind": "books", "lines": [line(two[0], "100"), line(two[1], "-100")]}))
        .await
        .unwrap();
    let id = o.year(y).await["entries"].as_array().unwrap().iter().find(|e| e["no"] == entry["no"]).unwrap()["id"].clone();
    o.act(&o.checker, "entry_post", json!({"year": y, "id": id})).await.unwrap();
    office::answer(&o, y).await;
    let key = "directors_not_disqualified".to_string();
    o.act(&o.maker, "answers", json!({"year": y, "answers": {&key: true}})).await.unwrap();
    let p = o.year(y).await["policies"].as_array().unwrap().iter().find(|p| !p["offered"].as_str().unwrap().is_empty()).unwrap().clone();
    let own = "Amounts are stated as this client words it.";
    o.act(&o.maker, "policy_save", json!({"year": y, "subject": p["subject"], "title": p["title"], "text": own})).await.unwrap();
    o.act(&o.checker, "policy_accept", json!({"year": y, "subject": p["subject"], "accept": true})).await.unwrap();
    copy_year(&o, y, end - 1, &["entries", "answers", "facts", "prepared"]);
    o.act(&o.maker, "submit", json!({"year": y})).await.unwrap();
    o.act(&o.checker, "lock", json!({"year": y, "reason": "Papers are awaited"})).await.unwrap();

    let all = lessons(&o).await;
    assert!(
        of_kind(&all, "working").iter().any(|l| l["what"].as_str().unwrap().contains("not used")) && of_kind(&all, "reason").iter().all(|l| l["what"].as_str().unwrap().len() > 45)
    );
    for kind in ["entry", "report", "policy"] {
        assert_eq!(of_kind(&all, kind).len(), 1, "{kind}: {all:#?}");
    }
    let next = copy_year(&o, y, end + 1, &["ledgers"]);
    let proposals = |v: &Value, kind: &str| -> Vec<Value> { v["prepared"]["proposals"].as_array().unwrap().iter().filter(|p| p["kind"] == kind).cloned().collect() };
    o.act(&o.maker, "prepare", json!({"year": next})).await.unwrap();
    let has =
        |v: &Value| (proposals(v, "Entries").iter().any(|p| !p["body"]["shape"].is_null()), proposals(v, "Report answers").iter().any(|p| !p["body"]["answers"][&key].is_null()));
    assert_eq!(has(&o.year(next).await), (false, false), "an offer has no effect");
    for l in &all {
        o.act(&o.checker, "lesson_approve", json!({"id": l["id"]})).await.unwrap();
    }
    o.act(&o.maker, "prepare", json!({"year": next})).await.unwrap();
    let v = o.year(next).await;
    assert_eq!(has(&v), (true, true));
    assert!(proposals(&v, "Workings").is_empty(), "what nobody used in two years is not offered");
    let e = proposals(&v, "Entries").into_iter().find(|p| !p["body"]["shape"].is_null()).unwrap();
    assert!(e["body"]["lines"].as_array().unwrap().iter().all(|l| l["cy"].is_null()), "the amounts are blank");
    assert!(v["entries"].as_array().unwrap().is_empty(), "nothing is drafted by itself");
    assert_eq!(v["policies"].as_array().unwrap().iter().find(|x| x["subject"] == p["subject"]).map(|x| (x["text"].clone(), x["status"].clone())), Some((json!(own), json!("new"))));
    let r = o.get(&format!("/api/reports/{next}")).await.1;
    assert!(r["questions"].as_array().unwrap().iter().find(|q| q["key"] == json!(key)).unwrap()["answer"].is_null(), "an answer is never filled in");
    assert!(r["offers"].as_array().unwrap().iter().any(|x| x["key"] == json!(key)));
    // Another answer than last year's is a miss.
    o.act(&o.maker, "answers", json!({"year": next, "answers": {&key: false}})).await.unwrap();
    assert_eq!(of_kind(&lessons(&o).await, "report")[0]["down"], true);
}

/// The office answers what the assistant did not know. One client's words reach the others only when typed again.
#[tokio::test(flavor = "multi_thread")]
async fn the_office_answers_for_the_assistant() {
    let o = Office::new("asked").await;
    let y = o.mapped().await;
    let q = "Which courier brings the vouchers of the Hosur godown?";
    let ask = |year: Value| {
        let o = &o;
        async move { office::call(&o.app, "POST", "/api/ask", &o.maker, Some(json!({"question": q, "year": year})), &[]).await.1 }
    };
    assert_eq!(ask(json!(y)).await["known"], false);
    let id = o.act(&o.maker, "lesson_ask", json!({"year": y, "question": q})).await.unwrap()["id"].clone();
    assert!(o.act(&o.maker, "lesson_ask", json!({"year": y, "question": q})).await.is_err());
    assert!(o.act(&o.checker, "lesson_approve", json!({"id": id})).await.is_err(), "a question without an answer teaches nothing");
    o.act(&o.maker, "lesson_answer", json!({"id": id, "answer": "The Hosur godown sends them by the Monday courier."})).await.unwrap();
    assert_eq!(ask(json!(y)).await["known"], false, "not before the reviewer approves it");
    o.act(&o.checker, "lesson_approve", json!({"id": id})).await.unwrap();
    let a = ask(json!(y)).await;
    assert_eq!((a["known"].as_bool(), a["best"]["kind"].as_str(), a["best"]["source"].as_str()), (Some(true), Some("office"), Some("Written by this office, approved by Vikram")));
    assert_eq!(ask(Value::Null).await["known"], false, "it stays with its client");

    let general = o.act(&o.maker, "lesson_ask", json!({"year": y, "question": "How do godown vouchers reach us by courier?"})).await.unwrap()["id"].clone();
    let name = o.year(y).await["client"]["name"].as_str().unwrap().to_string();
    let b = |q: &str| json!({"id": general, "office": true, "question": q, "answer": "By the Monday courier."});
    assert!(o.act(&o.maker, "lesson_answer", b("")).await.is_err(), "the general question is typed again");
    assert!(o.act(&o.maker, "lesson_answer", b(&format!("How does {name} send vouchers?"))).await.unwrap_err().1.contains("without the name"));
    o.act(&o.maker, "lesson_answer", b("Which courier brings godown vouchers?")).await.unwrap();
    o.act(&o.checker, "lesson_approve", json!({"id": general})).await.unwrap();
    assert_eq!(ask(Value::Null).await["known"], true);
}
