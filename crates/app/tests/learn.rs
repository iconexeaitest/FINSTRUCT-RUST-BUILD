//! Due dates of the office with the agent that looks for changed ones, and what the program has learnt.
mod office;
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
