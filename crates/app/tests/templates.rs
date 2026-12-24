//! The template agent and the look of a report, through the server.
mod office;
use finstruct_reports::doc::{Block, Doc};
use office::{sent, Office};
use serde_json::{json, Value};

async fn view(o: &Office, y: i64) -> Value {
    o.get(&format!("/api/reports/{y}")).await.1
}
fn doc(v: &Value, n: usize) -> Doc {
    serde_json::from_value(v["reports"][n]["doc"].clone()).unwrap()
}
fn heads(d: &Doc) -> Vec<String> {
    d.blocks.iter().filter_map(|b| if let Block::Heading { level: 1, text } = b { Some(text.clone()) } else { None }).collect()
}
/// A private company with these sums, in rupees.
fn about(y: i64, capital: &str, turnover: &str, loans: &str) -> Value {
    let no = ["is_public", "is_listed", "is_opc", "is_dormant", "is_startup", "is_bank_or_insurance", "special_act", "holding_or_subsidiary", "holding_or_subsidiary_of_public"];
    let mut a: serde_json::Map<String, Value> = no.iter().map(|k| (k.to_string(), json!(false))).collect();
    for (k, v) in [
        ("paid_up_capital", capital),
        ("reserves_surplus", "0"),
        ("turnover_prev_year", turnover),
        ("turnover_latest_audited", turnover),
        ("total_revenue", turnover),
        ("max_borrowings_bank_fi", loans),
        ("max_borrowings_any", loans),
    ] {
        a.insert(k.into(), json!(v));
    }
    json!({"year": y, "answers": a})
}

#[tokio::test]
async fn the_template_agent_follows_the_figures_and_the_offices_files() {
    let o = Office::new("templates").await;
    let y = o.mapped().await;
    let start = view(&o, y).await;
    assert_eq!(start["templates"]["auditor"]["template"]["id"], "company");
    assert!(!start["templates"]["auditor"]["missing"].as_array().unwrap().is_empty());

    o.act(&o.maker, "answers", about(y, "20000000", "500000000", "10000000")).await.unwrap();
    let small = view(&o, y).await["templates"].clone();
    assert_eq!((&small["auditor"]["template"]["id"], &small["board"]["template"]["id"]), (&json!("company-00"), &json!("board-short")));
    let short = doc(&view(&o, y).await, 0);

    o.act(&o.maker, "answers", about(y, "200000000", "3000000000", "500000000")).await.unwrap();
    let v = view(&o, y).await;
    assert_eq!((&v["templates"]["auditor"]["template"]["id"], &v["templates"]["board"]["template"]["id"]), (&json!("company-11"), &json!("board-full")));
    let full = doc(&v, 0);

    // The office's files: each is told by its words, and the closest one follows the client.
    let add = |name: &str, d: &Doc| json!({"year": y, "name": name, "data": sent(finstruct_reports::docx(d, "Report", "ABC Limited", None).unwrap())});
    assert_eq!(o.act(&o.checker, "template_add", add("Short.docx", &short)).await.unwrap_err().0, 403);
    o.act(&o.maker, "template_add", add("Short.docx", &short)).await.unwrap();
    o.act(&o.maker, "template_add", add("Full.docx", &full)).await.unwrap();
    let mut other = Doc::default();
    other.para("Minutes of a meeting about the office lunch.");
    assert!(o.act(&o.maker, "template_add", add("Lunch.docx", &other)).await.unwrap_err().1.contains("does not read like"));
    let v = view(&o, y).await;
    let a = &v["templates"]["auditor"];
    assert_eq!(a["files"][0]["name"], "Full.docx", "{a}");
    assert_eq!(a["set"], json!([a["files"][0]["id"]]));
    assert!(a["files"][1]["against"].to_string().contains("which this client needs"), "{a}");
    assert_eq!(v["templates"]["notice"]["set"], json!([]));

    // Reading one on the screen, taking it as a start, and taking it out. Nothing is chosen by the agent itself.
    let id = a["files"][1]["id"].clone();
    assert!(o.get(&format!("/api/reference/{id}")).await.1["text"].to_string().contains("audited"));
    assert_eq!(v["formats"], json!([]));
    let made = o.act(&o.maker, "format_read", json!({"year": y, "kind": "auditor", "source": "template", "template": id})).await.unwrap();
    assert!(made["same"].as_i64().unwrap() > 5, "{made}");
    o.act(&o.maker, "template_drop", json!({"year": y, "id": id})).await.unwrap();
    assert!(o.act(&o.maker, "format_read", json!({"year": y, "kind": "auditor", "source": "template", "template": id})).await.is_err());

    // A closing in another opinion asks for another kind of report.
    o.act(&o.checker, "opinion", json!({"year": y, "decision": {"opinion": "qualified", "basis": "Stock of ₹ 5 lakh was not counted."}})).await.unwrap();
    assert_eq!(view(&o, y).await["templates"]["auditor"]["template"]["id"], "company-qualified-11");
}

#[tokio::test]
async fn a_person_sets_the_letters_the_letterhead_and_the_order() {
    let o = Office::new("look").await;
    let y = o.mapped().await;
    let v = view(&o, y).await;
    assert!(v["reports"][1]["doc"].get("look").is_none());
    let was = doc(&v, 1);
    let mut order: Vec<String> = serde_json::from_value(v["sections"].clone()).unwrap();
    assert!(order.len() > 5);
    let moved = order.remove(4);
    order.insert(0, moved.clone());
    let set = |kind: &str, look: Value| json!({"year": y, "kind": kind, "look": look});
    assert!(o.act(&o.maker, "report_look", set("auditor", json!({"order": order}))).await.unwrap_err().1.contains("SA 700"));
    assert!(o.act(&o.maker, "report_look", set("board", json!({"font": "Wingdings"}))).await.is_err());
    assert!(o.act(&o.maker, "report_look", set("board", json!({"letterhead": vec!["x"; 7]}))).await.is_err());
    o.act(&o.maker, "report_look", set("board", json!({"font": "Cambria", "letterhead": ["Deccan & Co", "12 MG Road"], "order": order}))).await.unwrap();

    let v = view(&o, y).await;
    let now = doc(&v, 1);
    let titles: Vec<String> = heads(&now).iter().map(|h| h.split_once(". ").unwrap().1.to_string()).collect();
    assert_eq!(titles[0], moved);
    assert_eq!(heads(&now)[1].split('.').next(), Some("2"));
    // Every paragraph is still there, once.
    let sorted = |d: &Doc| {
        let mut t: Vec<String> = d.blocks.iter().filter(|b| !matches!(b, Block::Heading { .. })).map(|b| json!(b).to_string()).collect();
        t.sort();
        t
    };
    assert_eq!(sorted(&was), sorted(&now));
    assert_eq!(v["sections"].as_array().unwrap().len(), titles.len());

    let word = finstruct_reports::docx(&now, "Board's Report", "Deccan", None).unwrap();
    let read = finstruct_reports::read_docx::read("b.docx", &word).unwrap();
    assert!(read.pieces[0].text.contains("Deccan & Co"), "{:?}", read.pieces[0]);
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(word)).unwrap();
    let styles = std::io::read_to_string(z.by_name("word/styles.xml").unwrap()).unwrap();
    assert!(styles.contains("Cambria") && !styles.contains("Arial"));
    assert!(finstruct_reports::pdf(&now, "Board's Report", "Deccan", None).unwrap().starts_with(b"%PDF"));
    // The auditor's report of the same client is untouched, and an empty look brings the program's back.
    assert!(v["reports"][0]["doc"].get("look").is_none());
    o.act(&o.maker, "report_look", set("board", json!({}))).await.unwrap();
    assert_eq!(heads(&doc(&view(&o, y).await, 1)), heads(&was));
}
