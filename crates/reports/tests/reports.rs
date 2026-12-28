//! The reports on invented clients: what applies, what is missing, what the figures speak against, and the Word file.
use finstruct_engine::{build as pack_of, tb, Books, Format, Ledger, Pack, Unit};
use finstruct_reports::{build, clean, decide, docx, opinion, opinion::Decision, question, wording, Given, Kind, Report, KINDS};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Formats of the office's own, on the same invented clients.
#[path = "format/mod.rs"]
mod format;

type Answers = BTreeMap<String, Value>;

const ENTITIES: [(&str, Format, &str); 9] = [
    ("COMPANY", Format::Div2, "meridian.csv"),
    ("COMPANY", Format::Div1, "formats/div1_two_years.csv"),
    ("SECTION8", Format::Div1, "formats/div1_two_years.csv"),
    ("LLP", Format::Llp, "formats/llp_two_years.csv"),
    // Without last year's figures.
    ("LLP", Format::Llp, "formats/llp_two_years.csv#first"),
    ("PROPRIETORSHIP", Format::Prop, "formats/prop_two_years.csv"),
    ("PARTNERSHIP", Format::Part, "formats/part_two_years.csv"),
    ("AOP_BOI", Format::Aop, "formats/aop_two_years.csv"),
    ("TRUST", Format::Npo, "formats/npo_two_years.csv"),
];

fn books(format: Format, file: &str) -> Books {
    let (file, last) = file.split_once('#').map_or((file, true), |f| (f.0, false));
    let t = tb::read(&std::fs::read(format!("{}/../../tests/data/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap(), file).unwrap();
    let ledgers = t
        .rows
        .into_iter()
        .enumerate()
        .map(|(i, r)| Ledger {
            id: i as i64 + 1,
            name: r.name,
            code: r.code.unwrap(),
            category: None,
            flow: None,
            cy: r.cy,
            py: if last { r.py } else { 0 },
            moves: Default::default(),
        })
        .collect();
    Books {
        company: "Test & Co <Limited>".into(),
        format,
        year_end: 2026,
        unit: Unit::Lakh,
        ledgers,
        entries: vec![],
        reclass: vec![],
        facts: BTreeMap::new(),
        tolerance: 0,
        look: Default::default(),
        group: None,
        signer: Default::default(),
        moves_note: String::new(),
    }
}

/// An answer to every question, as a person would type it.
fn full(day: &dyn Fn(&str) -> &'static str) -> Answers {
    let mut a = Answers::new();
    for q in &wording().questions {
        let v = match q.kind {
            Kind::Yes => json!(false),
            Kind::Amount => json!("1000000"),
            Kind::Count => json!("4"),
            Kind::Date => json!(day(&q.key)),
            // Some answers end with a full stop, and the sentence around them has its own.
            Kind::Text => json!(format!("Words of {}{}", q.key, if ["board_meeting_dates", "annual_return_url", "evsn"].contains(&q.key.as_str()) { "." } else { "" })),
            Kind::Choice => json!(q.choices[0].0),
            Kind::Status => json!({"status": q.choices[0].0, "words": "A remark."}),
        };
        a.insert(q.key.clone(), clean(q, &v).unwrap_or_else(|e| panic!("{}: {e}", q.key)));
    }
    a
}

fn day(key: &str) -> &'static str {
    match key {
        "report_date" | "board_approval_date" => "16-05-2026",
        "board_report_date" | "notice_date" => "2026-08-01",
        "agm_date" => "09-09-2026",
        "previous_agm_date" => "29-09-2025",
        "book_closure_from" => "03-09-2026",
        "book_closure_to" => "09-09-2026",
        "evoting_from" => "04-09-2026",
        "evoting_to" => "08-09-2026",
        "cutoff_date" => "02-09-2026",
        _ => "16-05-2020",
    }
}

fn listed() -> Answers {
    let mut a = full(&day);
    for k in [
        "is_public",
        "is_listed",
        "directors_not_disqualified",
        "independent_directors_declaration",
        "evoting_offered",
        "report_on_standalone",
        "maternity_benefit",
        "audit_elected",
    ] {
        a.insert(k.into(), json!(true));
    }
    for (k, v) in [
        ("agm_mode", json!("vc_oavm")),
        ("agm_number", json!(17)),
        ("firm_name", json!("ABC & Co, Chartered Accountants")),
        ("key_audit_matters", json!("Revenue recognition\nTiming of revenue at the year end.\n||\nWe tested the cut-off on a sample.")),
        ("ordinary_business_extra", json!("To re-appoint Mr. A as a director retiring by rotation\n---\nTo appoint the statutory auditors")),
        (
            "special_business",
            json!(
                "Related party transaction\nSpecial resolution\nRESOLVED THAT approval is given.\n---\nBorrowing powers\nOrdinary resolution\nRESOLVED THAT the Board may borrow."
            ),
        ),
        ("explanatory_statement", json!("Facts about the transaction.\n---\nFacts about the borrowing.")),
        ("caro_vii_b", json!({"status": "affirmative", "words": "Statute | Nature of dues | Forum | Period | Amount\nIncome-tax Act | Tax | CIT(A) | AY 2022-23 | 12.40"})),
    ] {
        a.insert(k.into(), v);
    }
    a
}

fn decision(kind: &str) -> Decision {
    let basis = if kind == "unmodified" { "" } else { "Inventories are carried at cost although their market value is lower." };
    Decision { opinion: kind.into(), basis: basis.into(), by: "R".into(), ..Default::default() }
}

fn given<'a>(books: &'a Books, pack: &'a Pack, entity: &'a str, answers: &'a Answers, opinion: Option<&'a Decision>) -> Given<'a> {
    Given { books, pack, entity, answers, opinion, family: None }
}

fn text(r: &Report) -> String {
    r.doc.text()
}

#[test]
fn what_applies_agrees_with_the_python_program() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("../../../tests/data/reports/applicability.json")).unwrap();
    assert_eq!(cases.len(), 400);
    let made: Vec<(Books, Pack)> =
        [(Format::Div1, "formats/div1_two_years.csv"), (Format::Llp, "formats/llp_two_years.csv")].map(|(f, n)| books(f, n)).map(|b| (b.clone(), pack_of(&b))).into();
    let mut compared = 0;
    for c in &cases {
        let entity = c["entity"].as_str().unwrap();
        let (mut b, p) = made[!matches!(entity, "COMPANY" | "SECTION8") as usize].clone();
        b.year_end = c["year_end"].as_i64().unwrap() as i32;
        let answers: Answers = c["facts"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_i64().map_or(v.clone(), |n| json!(n * 100)))).collect();
        let mine = decide::decide(&given(&b, &p, entity, &answers, None));
        for (name, want) in c["expect"].as_object().unwrap() {
            if name == "size" {
                let got = mine.iter().find(|d| d.name == "large").unwrap();
                let got = if got.result == "Micro, small or medium" { "MSME" } else { &got.result };
                match want.as_str() {
                    Some(w) => assert_eq!(got, w, "{c}"),
                    // Listing alone settles it, whatever else is missing.
                    None => assert!(["Open", "Large", "Level I"].contains(&got), "{c}"),
                }
            } else {
                let got = mine.iter().find(|d| d.name == name).unwrap_or_else(|| panic!("{name} {c}"));
                match (want.as_bool(), got.yes) {
                    (w, g) if w == g => {}
                    // The Python program settles CARO for a public company before it knows whether the Order leaves it out.
                    (Some(true), None) if name == "caro" => {}
                    // Before the present limits it leaves every company open. What cannot be small is settled here.
                    (None, Some(_)) if b.year_end < 2026 => {}
                    (None, Some(true)) if name == "cash_flow" && !matches!(entity, "COMPANY" | "SECTION8") => {}
                    other => panic!("{name}: {other:?} {c}"),
                }
                assert_eq!(got.yes.is_none(), got.result == "Open");
                assert!(got.yes.is_some() || !got.missing.is_empty() || (name != "agm" && b.year_end < 2026), "{name} is open and names nothing: {c}");
            }
            compared += 1;
        }
    }
    assert!(compared > 1500);
}

#[test]
fn every_report_for_every_client_can_be_written() {
    let mut read = BTreeSet::new();
    for (entity, format, file) in ENTITIES {
        let b = books(format, file);
        let p = pack_of(&b);
        let all = listed();
        // Nothing answered, everything answered, and each choice of each question once.
        let mut first = all.clone();
        first.insert("first_year".into(), json!(true));
        // Nothing was spent on CSR, so the annexure asks what became of the amount, and why.
        first.extend([("csr_applicable".to_string(), json!(true)), ("csr_spent".to_string(), json!(0))]);
        let mut sets = vec![Answers::new(), all.clone(), full(&day), first];
        assert!(decide::profile(entity).iter().all(|k| question(k).is_some()));
        for q in &wording().questions {
            for (choice, _) in &q.choices {
                let mut a = all.clone();
                a.insert(q.key.clone(), if q.kind == Kind::Status { json!({"status": choice, "words": "Our own words."}) } else { json!(choice) });
                sets.push(a);
            }
            if q.kind == Kind::Yes {
                sets.push(all.iter().map(|(k, v)| (k.clone(), if *k == q.key { json!(v != &json!(true)) } else { v.clone() })).collect());
            }
            let mut without = all.clone();
            without.remove(&q.key);
            sets.push(without);
        }
        for a in &sets {
            for (kind, _) in KINDS {
                for o in [None, Some(decision("unmodified"))] {
                    let r = build(&given(&b, &p, entity, a, o.as_ref()), kind).unwrap();
                    read.extend(r.asked.iter().map(|x| x.0.clone()));
                    let t = text(&r);
                    // A gap shows in the text, except where it decides whether the report is written.
                    let open: BTreeSet<String> = decide::decide(&given(&b, &p, entity, a, None)).into_iter().flat_map(|d| d.missing).collect();
                    let shown = r.gaps.iter().any(|g| {
                        g.key.as_ref().is_none_or(|k| !["our_role", "board_approval_date", "first_year"].contains(&k.as_str()) && !k.starts_with("is_") && !open.contains(k))
                    });
                    assert!(
                        t.contains("[Not yet answered: ") == shown || (r.not_needed.is_some() && t.is_empty()) || (!shown && !r.gaps.is_empty()),
                        "{entity} {kind} {:?}",
                        r.gaps
                    );
                    assert!(
                        !t.contains("  ") && !t.contains(" ,") && !t.contains(".."),
                        "{entity} {kind}: {}",
                        t.lines().find(|l| l.contains("  ") || l.contains(" ,") || l.contains("..")).unwrap_or("")
                    );
                    if r.not_needed.is_some() {
                        assert!(r.doc.blocks.is_empty());
                    }
                }
            }
        }
        for kind in opinion::OPINIONS {
            let o = decision(kind);
            o.check().unwrap();
            let r = build(&given(&b, &p, entity, &all, Some(&o)), "auditor").unwrap();
            let t = text(&r);
            assert_eq!(t.contains("Inventories are carried at cost"), kind != "unmodified");
            assert_eq!(t.contains("We do not express an opinion on the accompanying"), kind == "disclaimer");
            assert_eq!(t.contains("except for the effects of"), kind == "qualified");
            assert_eq!(t.contains("do not give a true and fair view"), kind == "adverse", "{entity} {kind}");
        }
    }
    // A question that no report reads would be asked for nothing. These are read by the decisions and the checks, or by the report on a group.
    let by_decisions = [
        "is_dormant",
        "is_startup",
        "special_act",
        "holding_or_subsidiary",
        "holding_or_subsidiary_of_public",
        "holding_or_subsidiary_of_larger",
        "total_revenue",
        "has_group",
        "rule6_members",
        "rule6_not_listed",
        "rule6_parent_files",
        "group_unaudited",
    ];
    let unread: Vec<&str> = wording().questions.iter().map(|q| q.key.as_str()).filter(|k| !read.contains(*k) && !by_decisions.contains(k)).collect();
    assert!(unread.is_empty(), "{unread:?}");
}

#[test]
fn a_listed_company_with_every_answer_has_no_gap() {
    let b = books(Format::Div2, "meridian.csv");
    let p = pack_of(&b);
    let (a, o) = (listed(), decision("unmodified"));
    let of = |k| build(&given(&b, &p, "COMPANY", &a, Some(&o)), k).unwrap();
    let (auditor, board, notice) = (of("auditor"), of("board"), of("notice"));
    for r in [&auditor, &board, &notice] {
        assert_eq!(r.gaps, vec![], "{}", r.title);
    }
    let t = text(&auditor);
    assert!(t.contains("To the Members of Test & Co <Limited>") && t.contains("16 May 2026"));
    assert!(t.contains("Annexure A") && t.contains("Annexure B") && t.contains("AY 2022-23"));
    assert_eq!(t.matches("Chartered Accountants\n").count(), 3, "once for each signature");
    // 16 May 2026 and 9 September 2026 are a Saturday and a Wednesday.
    let t = text(&notice);
    assert!(t.contains("Wednesday, 9 September 2026") && t.contains("Item No. 4: Related party") && t.contains("Item No. 5: Borrowing powers"), "{t}");
    assert!(t.contains("as a **Special Resolution**") && t.contains("as an **Ordinary Resolution**") && t.contains("under Item Nos. 4 and 5"));
    // A meeting held at a place comes with its papers, and with the details of the directors to be appointed.
    let mut at_place = a.clone();
    at_place.insert("agm_mode".into(), json!("physical"));
    let r = build(&given(&b, &p, "COMPANY", &at_place, Some(&o)), "notice").unwrap();
    let t = text(&r);
    assert!(r.gaps.is_empty() && ["MGT-11", "Attendance slip", "Route to the venue", "Borrowing powers", "three days from"].iter().all(|w| t.contains(w)), "{t}");
    at_place.remove("director_reappointment_details");
    assert_eq!(build(&given(&b, &p, "COMPANY", &at_place, Some(&o)), "notice").unwrap().gaps.len(), 1);
    let t = text(&board);
    assert!(t.contains("17th Annual Report") && t.contains("four (4) meetings") && t.contains("does not contain any qualification"));
    // The figures come from the statements.
    let row = |k: &str| finstruct_engine::money::show(b.unit.hundredths(p.cy(k)));
    for k in ["pl.income", "pl.pbt", "pl.pat", "oci.tci"] {
        assert!(t.contains(&row(k)), "{k} {}", row(k));
    }
}

#[test]
fn the_board_answers_what_the_auditors_said() {
    let b = books(Format::Div1, "formats/div1_two_years.csv");
    let p = pack_of(&b);
    let mut a = listed();
    a.remove("auditor_remarks_reply");
    let mut o = decision("qualified");
    let r = build(&given(&b, &p, "COMPANY", &a, Some(&o)), "board").unwrap();
    assert!(text(&r).contains("a qualified opinion") && text(&r).contains("Inventories are carried at cost"));
    assert!(r.gaps.iter().any(|g| g.key.as_deref() == Some("auditor_remarks_reply")));
    o.board = "The Board will write the inventories down in the next year.".into();
    let r = build(&given(&b, &p, "COMPANY", &a, Some(&o)), "board").unwrap();
    assert!(r.gaps.is_empty() && text(&r).contains("The Board will write the inventories down"), "{:?}", r.gaps);
    // A remark under CARO also needs the Board's explanation, even with a clean opinion.
    a.insert("caro_vii_a".into(), json!({"status": "qualified", "words": "Dues were paid late."}));
    let r = build(&given(&b, &p, "COMPANY", &a, Some(&decision("unmodified"))), "board").unwrap();
    assert!(!text(&r).contains("does not contain any qualification") && !r.gaps.is_empty());
}

#[test]
fn a_small_company_gets_the_short_form_and_no_annexures() {
    let b = books(Format::Div1, "formats/div1_two_years.csv");
    let p = pack_of(&b);
    let (a, o) = (full(&day), decision("unmodified"));
    let g = given(&b, &p, "COMPANY", &a, Some(&o));
    let t = text(&build(&g, "auditor").unwrap());
    assert!(!t.contains("Annexure A") && !t.contains("Annexure B"));
    let r = build(&g, "board").unwrap();
    assert!(r.gaps.is_empty(), "{:?}", r.gaps);
    let t = text(&r);
    assert!(t.contains("Directors' responsibility statement") && !t.contains("Risk management") && !t.contains("Conservation of energy"));
}

#[test]
fn figures_and_dates_speak_against_an_answer() {
    let b = books(Format::Div2, "meridian.csv");
    let p = pack_of(&b);
    let mut a = listed();
    a.insert("dividend_recommended".into(), json!("The Board does not recommend a dividend."));
    let ids = |a: &Answers, kind: &str| -> Vec<(String, bool)> {
        build(&given(&b, &p, "COMPANY", a, None), kind).unwrap().conflicts.into_iter().map(|c| (c.id, c.why.is_some())).collect()
    };
    assert!(ids(&a, "notice").is_empty(), "{:?}", ids(&a, "notice"));
    a.insert("caro_ii_a".into(), json!({"status": "negative", "words": ""}));
    assert!(ids(&a, "auditor").contains(&("caro_ii_a".into(), false)));
    a.insert("why.caro_ii_a".into(), json!("Spares only"));
    assert!(ids(&a, "auditor").contains(&("caro_ii_a".into(), true)));
    a.insert("report_date".into(), json!("2026-05-15"));
    assert!(ids(&a, "auditor").contains(&("approval".into(), false)));
    for (key, value, id) in [
        ("notice_date", "2026-08-19", "notice_days"),
        ("agm_date", "2026-10-01", "agm_late"),
        ("previous_agm_date", "2025-06-08", "agm_gap"),
        ("evoting_to", "2026-09-07", "evoting_end"),
        ("evoting_from", "2026-09-07", "evoting_days"),
        ("cutoff_date", "2026-09-01", "cutoff"),
        ("book_closure_from", "2026-08-01", "closure"),
    ] {
        let mut x = a.clone();
        x.insert(key.into(), json!(value));
        assert!(ids(&x, "notice").iter().any(|c| c.0 == id), "{id}");
    }
    // Clauses, CSR, foreign exchange and dates, each against the books or another answer.
    let mut good = a.clone();
    let status = |s: &str| json!({"status": s, "words": "Loans to employees"});
    for (k, v) in [
        ("report_date", json!("2026-05-16")),
        ("caro_ii_a", status("affirmative")),
        ("caro_x_a", status("negative")),
        ("caro_x_b", status("negative")),
        ("caro_xvi_a", status("negative")),
        ("caro_xx_a", status("negative")),
        ("caro_xx_b", status("negative")),
        ("other_information", status("not_yet_received")),
        ("managerial_remuneration", status("compliant")),
        ("csr_applicable", json!(true)),
        ("csr_obligation", json!(100000000)),
        ("csr_spent", json!(200000000)),
        ("csr_average_profit", json!(5000000000_i64)),
        ("csr_admin", json!(0)),
        ("csr_impact_spent", json!(0)),
        ("frauds_reported", json!("The auditors reported no fraud under section 143(12) of the Act.")),
        ("forex_earnings", json!(0)),
        ("forex_outgo", json!(900000000)),
    ] {
        good.insert(k.into(), v);
    }
    assert_eq!((ids(&good, "auditor"), ids(&good, "board"), ids(&good, "notice")), (vec![], vec![], vec![]));
    for (kind, key, value, id) in [
        ("auditor", "caro_iii_a", status("negative"), "caro_iii_a"),
        ("auditor", "caro_x_a", status("affirmative"), "caro_x_a"),
        ("auditor", "caro_x_b", status("affirmative"), "caro_x_b"),
        ("auditor", "caro_xvi_a", status("affirmative"), "caro_xvi_a"),
        ("auditor", "caro_xx_a", status("affirmative"), "caro_xx_a"),
        ("auditor", "caro_xx_b", status("affirmative"), "caro_xx_b"),
        ("auditor", "csr_spent", json!(90000000), "caro_xx"),
        ("auditor", "other_information", status("nothing_to_report"), "other_information"),
        ("board", "csr_spent", json!(100000000), "csr_spent"),
        ("board", "forex_outgo", json!(0), "forex"),
        ("board", "related_party_aoc2", json!("The contracts are annexed in Form AOC-2."), "must.annexed"),
        ("board", "vigil_mechanism", json!("The policy is on the website."), "web_address"),
        (
            "notice",
            "special_business",
            json!("Cost auditor\nOrdinary resolution\nRESOLVED THAT under section 148 of the Companies Act, 2013 the remuneration fixed by the Directors is ratified."),
            "pay_unnamed",
        ),
        ("notice", "special_business", json!("Cost auditor\nOrdinary resolution\nRESOLVED THAT the pay of ₹ 1,00,000 is ratified."), "cost_audit"),
    ] {
        let mut x = good.clone();
        x.insert(key.into(), value);
        if id == "must.annexed" {
            x.remove("board_annexures");
        }
        assert!(ids(&x, kind).iter().any(|c| c.0 == id), "{id}: {:?}", ids(&x, kind));
    }
    // The pay of the managing director in the related party note, against five per cent of the profit.
    let mut paid = b.clone();
    paid.facts.insert("list.parties".into(), "Managing director|Key manager".into());
    for (pay, bad) in [("480000000", true), ("300000000", false)] {
        paid.facts.insert("list.dealings".into(), format!("Managing director|Remuneration|{pay}|0"));
        let r = build(&given(&paid, &p, "COMPANY", &good, None), "auditor").unwrap();
        assert_eq!(r.conflicts.iter().any(|c| c.id == "managerial_remuneration"), bad, "{pay}");
    }
    // Exactly 21 clear days and exactly fifteen months are enough.
    for (key, value) in [("notice_date", "2026-08-18"), ("previous_agm_date", "2025-06-09")] {
        let mut x = a.clone();
        x.insert(key.into(), json!(value));
        assert!(ids(&x, "notice").is_empty(), "{key}");
    }
}

#[test]
fn an_opinion_is_only_proposed() {
    let none = Answers::new();
    let b = books(Format::Div2, "meridian.csv");
    let p = pack_of(&b);
    assert!(opinion::propose(&given(&b, &p, "COMPANY", &none, None)).going_concern.is_empty());
    // This invented company has lost more than its capital.
    let b = books(Format::Div1, "formats/div1_two_years.csv");
    let p = pack_of(&b);
    let bad = opinion::propose(&given(&b, &p, "COMPANY", &none, None));
    assert!(p.cy("bs.equity") < 0 && bad.going_concern.contains("material uncertainty") && bad.going_concern.contains("[note number]"));
    // The text cannot be confirmed as it stands: a person fills in the note.
    let mut d = Decision { going_concern: bad.going_concern, ..decision("unmodified") };
    assert!(d.check().is_err());
    d.going_concern = d.going_concern.replace("[note number]", "41");
    assert!(d.check().is_ok());
    assert!(Decision { basis: String::new(), ..decision("adverse") }.check().is_err());
}

#[test]
fn answers_are_checked_before_they_are_kept() {
    let is = |k: &str, v: Value| clean(question(k).unwrap(), &v);
    assert_eq!(is("report_date", json!("29-02-2028")), Ok(json!("2028-02-29")));
    assert!(is("report_date", json!("29-02-2027")).is_err());
    assert_eq!(is("paid_up_capital", json!("1,00,000.50")), Ok(json!(10_000_050)));
    assert!(is("paid_up_capital", json!("-5")).is_err() && is("reserves_surplus", json!("-5")).is_ok());
    assert!(is("board_meetings", json!("4.5")).is_err() && is("is_public", json!("yes")).is_err());
    assert!(is("caro_vii_a", json!({"status": "qualified", "words": " "})).is_err());
    assert!(is("agm_mode", json!("online")).is_err() && is("cin", json!("  ")).is_err());
}

#[test]
fn a_person_can_word_a_paragraph_until_its_facts_change() {
    let b = books(Format::Div1, "formats/div1_two_years.csv");
    let p = pack_of(&b);
    let (mut a, o) = (listed(), decision("unmodified"));
    let of = |a: &Answers| build(&given(&b, &p, "COMPANY", a, Some(&o)), "auditor").unwrap();
    let standard = of(&a)
        .doc
        .blocks
        .iter()
        .find_map(|x| match x {
            finstruct_reports::doc::Block::Para { text, .. } if text.starts_with("We have audited") => Some(text.clone()),
            _ => None,
        })
        .unwrap();
    a.insert(finstruct_reports::doc::own_key("auditor", &standard), json!("Our own opening."));
    let r = of(&a);
    assert!(text(&r).contains("Our own opening.") && r.doc.own.len() == 1 && r.doc.own[0].standard == standard);
    a.insert("report_on_standalone".into(), json!(false));
    assert!(!text(&of(&a)).contains("Our own opening."));
}

#[test]
fn the_word_file_is_whole() {
    use std::io::Read;
    let b = books(Format::Div2, "meridian.csv");
    let p = pack_of(&b);
    let (a, o) = (listed(), decision("unmodified"));
    for (kind, title) in KINDS {
        let r = build(&given(&b, &p, "COMPANY", &a, Some(&o)), kind).unwrap();
        for draft in [true, false] {
            let bytes = docx(&r.doc, title, &b.company, draft.then_some("DRAFT, not signed")).unwrap();
            if let Ok(to) = std::env::var("REPORTS_TO") {
                std::fs::write(format!("{to}/{kind}{}.docx", if draft { "-draft" } else { "" }), &bytes).unwrap();
            }
            let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
            let mut all = String::new();
            for i in 0..z.len() {
                z.by_index(i).unwrap().read_to_string(&mut all).unwrap();
            }
            assert!(all.contains("Test &amp; Co &lt;Limited&gt;") && !all.contains("<Limited>"));
            assert_eq!(all.contains("DRAFT"), draft);
        }
    }
}

/// G.S.R. 466(E) of 5 June 2015 puts 14 days in place of 21 in section 101(1) for a section 8 company.
#[test]
fn a_section_8_company_needs_fourteen_clear_days_of_notice() {
    let b = books(Format::Div1, "formats/div1_two_years.csv");
    let p = pack_of(&b);
    let says = |entity: &str, notice: &str| {
        let mut a = full(&day);
        a.insert("notice_date".into(), json!(notice));
        build(&given(&b, &p, entity, &a, None), "notice").unwrap().conflicts.into_iter().find(|c| c.id == "notice_days").map(|c| c.text)
    };
    // The meeting is on 9 September 2026.
    assert_eq!(says("SECTION8", "2026-08-25"), None);
    assert!(says("SECTION8", "2026-08-26").unwrap().contains("fewer than 14 clear days"));
    assert_eq!(says("COMPANY", "2026-08-18"), None);
    assert!(says("COMPANY", "2026-08-25").unwrap().contains("fewer than 21 clear days"));
}

/// Fifteen months from the end of August end with November, as the tab Dates says too.
#[test]
fn fifteen_months_end_on_a_day_that_exists() {
    let b = books(Format::Div1, "formats/div1_two_years.csv");
    let p = pack_of(&b);
    let mut a = full(&day);
    a.insert("previous_agm_date".into(), json!("2025-08-31"));
    for (agm, late) in [("2026-11-30", false), ("2026-12-01", true)] {
        a.insert("agm_date".into(), json!(agm));
        assert_eq!(build(&given(&b, &p, "COMPANY", &a, None), "notice").unwrap().conflicts.iter().any(|c| c.id == "agm_gap"), late, "{agm}");
    }
}

/// What the books show about CSR, exports, a director who retires and audits by size.
#[test]
fn the_size_of_a_company_speaks_against_an_answer() {
    let mut b = books(Format::Div2, "meridian.csv");
    let mut a = listed();
    let ids =
        |b: &Books, a: &Answers, kind: &str| -> Vec<String> { build(&given(b, &pack_of(b), "COMPANY", a, None), kind).unwrap().conflicts.into_iter().map(|c| c.id).collect() };
    let has = |b: &Books, a: &Answers, kind: &str, id: &str| ids(b, a, kind).iter().any(|x| x == id);
    a.insert("csr_applicable".into(), json!(false));
    let profit = pack_of(&b).py("pl.pbt").unwrap();
    assert_eq!(has(&b, &a, "board", "csr_applicable"), profit >= 5_00_00_000_00, "{profit}");
    for l in b.ledgers.iter_mut().filter(|l| l.cy < 0 && l.code == "IA_PL001") {
        l.name = "Export sales".into();
        l.py -= 5_00_00_000_00;
    }
    assert!(has(&b, &a, "board", "csr_applicable"));
    a.insert("csr_applicable".into(), json!(true));
    assert!(!has(&b, &a, "board", "csr_applicable"));
    a.insert("forex_earnings".into(), json!(0));
    a.insert("forex_outgo".into(), json!(90_00_000_00));
    assert!(has(&b, &a, "board", "forex_earnings"));
    a.insert("forex_earnings".into(), json!(1_00_000_00));
    assert!(!has(&b, &a, "board", "forex_earnings"));
    a.insert("is_public".into(), json!(true));
    a.remove("ordinary_business_extra");
    assert!(has(&b, &a, "notice", "both.rotation"));
    a.insert("ordinary_business_extra".into(), json!("Re-appointment of Ms A, who retires by rotation"));
    assert!(!has(&b, &a, "notice", "both.rotation"));
    // Cost records and a turnover of ₹ 100 crore point to a cost auditor, whose pay the members ratify.
    a.insert("cost_records".into(), json!("The Company maintains the cost records prescribed under section 148(1)."));
    a.insert("turnover_prev_year".into(), json!(100_00_00_000_00_i64));
    assert!(has(&b, &a, "notice", "cost_auditor_pay"));
    a.insert("special_business".into(), json!("Remuneration of the cost auditor\nOrdinary resolution\nRESOLVED THAT ₹ 1,00,000 be ratified."));
    assert!(!has(&b, &a, "notice", "cost_auditor_pay"));
    // An unlisted private company is asked for its secretarial audit when it owes a bank ₹ 100 crore.
    a.insert("is_public".into(), json!(false));
    a.remove("secretarial_auditor");
    // Too large for the short form of the report.
    a.insert("paid_up_capital".into(), json!(25_00_00_000_00_i64));
    let gap = |a: &Answers| build(&given(&b, &pack_of(&b), "COMPANY", a, None), "board").unwrap().gaps.iter().any(|g| g.key.as_deref() == Some("secretarial_auditor"));
    a.insert("max_borrowings_bank_fi".into(), json!(99_00_00_000_00_i64));
    assert!(!gap(&a));
    a.insert("max_borrowings_bank_fi".into(), json!(100_00_00_000_00_i64));
    assert!(gap(&a), "{:?}", build(&given(&b, &pack_of(&b), "COMPANY", &a, None), "board").unwrap().gaps);
}

/// The findings of the score of version 4: each contradiction is found, and what closes it.
#[test]
fn two_papers_of_a_year_do_not_contradict_each_other() {
    let b = books(Format::Div2, "meridian.csv");
    let p = pack_of(&b);
    let of = |a: &Answers, kind: &str| build(&given(&b, &p, "COMPANY", a, None), kind).unwrap();
    let status = |s: &str| json!({"status": s, "words": "Our words."});
    let mut good = listed();
    for (k, v) in [
        ("cost_records", json!("The products of the Company are not covered by the rules on cost records.")),
        ("caro_vi", status("negative")),
        ("related_party_aoc2", json!("All contracts with related parties were at arm's length.")),
        ("dividend_recommended", json!("The Board does not recommend a dividend.")),
        ("frauds_reported", json!("The auditors reported no fraud.")),
        ("subsidiaries_jv", json!("The Company has no subsidiary, joint venture or associate company.")),
        ("caro_ix_e", status("negative")),
        ("caro_ix_f", status("negative")),
        ("internal_auditor", json!("I. Sample & Co are the internal auditors.")),
        ("deposits_board", status("none")),
        ("caro_v", status("affirmative")),
        ("csr_applicable", json!(true)),
        ("caro_xx_a", status("negative")),
        ("caro_xx_b", status("negative")),
        ("director_changes", json!("Mr. A retires by rotation and offers himself for re-appointment.")),
    ] {
        good.insert(k.into(), v);
    }
    let crossed = |a: &Answers, kind: &str| of(a, kind).conflicts.into_iter().filter(|c| c.id.starts_with("both.")).map(|c| c.id).collect::<Vec<_>>();
    for kind in ["auditor", "board", "notice"] {
        assert_eq!(crossed(&good, kind), Vec::<String>::new(), "{kind}");
    }
    for (kind, key, value, id) in [
        ("auditor", "caro_vi", status("affirmative"), "both.cost_records"),
        ("auditor", "cost_records", json!("The Company maintains the cost records prescribed under section 148(1)."), "both.cost_records"),
        ("auditor", "caro_v", status("negative"), "both.deposits"),
        ("auditor", "loans_guarantees_186", json!("The Company gave no loan or guarantee and made no investment."), "both.loans"),
        ("auditor", "caro_ix_e", status("affirmative"), "both.subsidiaries"),
        ("auditor", "caro_xiv_b", status("negative"), "both.internal_audit"),
        ("auditor", "caro_xiii", status("negative"), "both.related"),
        ("auditor", "frauds_reported", json!("The auditors reported one fraud by an employee."), "both.fraud"),
        ("auditor", "caro_xx_a", status("not_applicable"), "both.csr"),
        ("notice", "ordinary_business_extra", json!("To appoint the statutory auditors"), "both.rotation"),
        ("notice", "cost_records", json!("The cost records are kept. Sample Cost & Co are the cost auditors."), "both.cost_auditor"),
        ("notice", "dividend_recommended", json!("The Board recommends a dividend of ₹ 1 for each share."), "both.dividend"),
    ] {
        let mut a = good.clone();
        a.insert(key.into(), value);
        let papers: &[&str] = if kind == "auditor" { &["auditor", "board"] } else { &["notice"] };
        for paper in papers {
            assert_eq!(crossed(&a, paper), [id], "{key} on {paper}");
        }
        // A reason closes it only as an explanation that the reader finds in the paper.
        let why = "The two statements deal with different periods of the same year.";
        a.insert(format!("why.{id}"), json!(why));
        for paper in papers {
            assert!(of(&a, paper).conflicts.iter().any(|c| c.id == id && c.rule == "print" && !c.open()));
        }
        assert!(text(&of(&a, if kind == "auditor" { "board" } else { "notice" })).contains(why), "{id}");
    }
    // What only another answer can put right stays open whatever the reason.
    for (key, value, id) in [
        ("csr_average_profit", json!(9_00_00_000_00_i64), "must.csr_average"),
        ("csr_admin", json!(50_00_000_00_i64), "must.csr_parts"),
        ("related_party_aoc2", json!("The contracts are annexed."), "must.annexed"),
    ] {
        let mut a = good.clone();
        a.remove("board_annexures");
        a.insert(key.into(), value);
        a.insert(format!("why.{id}"), json!("Checked, and the answer stands as it is."));
        assert!(of(&a, "board").conflicts.iter().any(|c| c.id == id && c.open()), "{id}: {:?}", of(&a, "board").conflicts);
    }
}

/// Clauses of the Order on loans and intangibles, both ways, against a balance sheet with and without them.
#[test]
fn a_clause_speaks_of_what_the_books_hold() {
    let full = books(Format::Div2, "meridian.csv");
    let mut empty = full.clone();
    let loans: Vec<String> = pack_of(&full).bs.lines.iter().filter(|l| l.label.to_lowercase().contains("loans")).map(|l| l.key.clone()).collect();
    assert!(!loans.is_empty());
    let ids = |b: &Books, key: &str, s: &str| -> Vec<String> {
        let mut a = listed();
        a.insert("caro_iii_a".into(), json!({"status": "negative", "words": ""}));
        a.insert(key.into(), json!({"status": s, "words": ""}));
        build(&given(b, &pack_of(b), "COMPANY", &a, None), "auditor").unwrap().conflicts.into_iter().map(|c| c.id).collect()
    };
    let has_loans = |l: &finstruct_engine::Ledger| l.name.to_lowercase().contains("loan") && (l.cy > 0 || l.py > 0);
    assert!(empty.ledgers.iter().any(has_loans));
    empty.ledgers.retain(|l| !has_loans(l));
    for key in ["caro_iii_c", "caro_iii_d", "caro_iii_e", "caro_iii_f"] {
        assert!(ids(&full, key, "negative").contains(&key.to_string()), "{key}");
        assert!(!ids(&empty, key, "negative").contains(&key.to_string()), "{key}");
        assert!(ids(&empty, key, "affirmative").contains(&key.to_string()), "{key}: {:?}", ids(&empty, key, "affirmative"));
    }
}

/// Rule 19(1), section 2(40) and the exemptions of 5 June 2015 for a company licensed under section 8.
#[test]
fn a_section_8_company_has_its_own_words() {
    let b = books(Format::Div1, "formats/div1_two_years.csv");
    let p = pack_of(&b);
    let a = full(&day);
    let o = decision("unmodified");
    let of = |entity: &str, kind: &str| text(&build(&given(&b, &p, entity, &a, Some(&o)), kind).unwrap());
    let notice = of("SECTION8", "notice");
    assert!(notice.contains("ONLY ANOTHER MEMBER OF THE COMPANY CAN BE APPOINTED AS PROXY") && !notice.contains("NEED NOT BE A MEMBER"));
    assert!(of("COMPANY", "notice").contains("NEED NOT BE A MEMBER"));
    for kind in ["auditor", "board"] {
        let t = of("SECTION8", kind);
        assert!(t.contains(if kind == "auditor" { "Income and Expenditure Account" } else { "Surplus / (deficit) for the year" }), "{kind}");
        assert!(!t.contains("Profit and Loss") && !t.contains("Profit / (loss)") && !t.contains("its loss"), "{kind}");
        assert!(!t.contains("Secretarial Standards"), "{kind}");
    }
}

/// Pay of directors, Secretarial Standards, money from a director, CSR and Form MR-3.
#[test]
fn the_reports_ask_for_what_the_law_wants_in_them() {
    let b = books(Format::Div1, "formats/div1_two_years.csv");
    let p = pack_of(&b);
    let of = |a: &Answers, kind: &str| build(&given(&b, &p, "COMPANY", a, None), kind).unwrap();
    let asked = |r: &Report, k: &str| r.asked.iter().any(|a| a.0 == k && !a.1);
    // Section 197 limits the pay in a public company, and in a private one that belongs to it.
    let mut a = listed();
    a.insert("managerial_remuneration".into(), json!({"status": "none", "words": ""}));
    assert!(text(&of(&a, "auditor")).contains("has not paid any remuneration to its directors"));
    a.insert("is_public".into(), json!(false));
    let r = of(&a, "auditor");
    assert!(text(&r).contains("The Company is a private company and accordingly the requirements of section 197") && !asked(&r, "managerial_remuneration"));
    a.insert("holding_or_subsidiary_of_public".into(), json!(true));
    assert!(asked(&of(&a, "auditor"), "managerial_remuneration"));

    let mut a = listed();
    a.extend([("csr_applicable".to_string(), json!(true)), ("secretarial_standards".to_string(), json!(true))]);
    let r = of(&a, "board");
    let t = text(&r);
    for k in ["director_loans", "secretarial_standards", "mr3_report", "csr_policy", "csr_average_profit", "csr_committee", "csr_chair"] {
        assert!(asked(&r, k), "{k}");
    }
    assert!(t.contains("complied with the applicable Secretarial Standards") && !t.contains("except as follows"));
    assert!(t.contains("Mr K Venkatesan") && t.contains("450.00") && t.contains("Rule 2(1)(c)(viii)"));
    assert!(t.contains("Annual Report on CSR Activities for the Financial Year 2025-26") && t.contains("Secretarial Audit Report in Form MR-3"));
    // ₹ 450 lakh against ₹ 350 lakh a year ago: something came from the director. And one person signs only as the chairperson.
    let against = |a: &Answers, id: &str| of(a, "board").conflicts.iter().any(|c| c.id == id);
    assert!(!against(&a, "director_loans") && !against(&a, "chair_signs"));
    a.insert("director_loans".into(), json!("Nothing was accepted in the year."));
    a.insert("chairman_designation".into(), json!("Director"));
    assert!(against(&a, "director_loans") && against(&a, "chair_signs"));
    a.insert("board_signing".into(), json!("two"));
    assert!(!against(&a, "chair_signs"));
    a.insert("notice_signatory_designation".into(), json!("Director"));
    assert!(text(&of(&a, "notice")).contains("\nDIN: "));
    // The report stays open until the page for the secretarial audit report is filled.
    a.remove("mr3_report");
    assert!(of(&a, "board").gaps.iter().any(|g| g.key.as_deref() == Some("mr3_report")));
    // An annexure of the client's own takes the place of the program's.
    a.insert("board_annexures".into(), json!("Annual report on CSR activities\nA line.\n---\nSecretarial audit report, Form MR-3\nA line."));
    let r = of(&a, "board");
    assert!(!asked(&r, "csr_policy") && !asked(&r, "mr3_report") && !text(&r).contains("Average net profit of the three"), "{:?}", r.asked);
}

/// A year of version 4.1: what the reports say of the people and of the books.
#[test]
fn the_papers_name_the_same_people_and_only_what_there_is() {
    use finstruct_engine::books::{LAYOUT, LAYOUT_NOW};
    let mark = |b: &mut Books| drop(b.facts.insert(LAYOUT.into(), LAYOUT_NOW.into()));
    let mut b = books(Format::Div2, "meridian.csv");
    mark(&mut b);
    b.facts.insert("list.parties".into(), "C. Sample|Managing Director\nAsha Example|Independent director".into());
    let p = pack_of(&b);
    let mut a = listed();
    a.insert("director_changes".into(), json!("Ms Asha Example retires by rotation at the meeting."));
    a.insert("csr_committee".into(), json!("C. Sample | Chairperson, director | 2 | 2\nF. Sample | Member, independent director | 2 | 2"));
    a.insert("audit_committee".into(), json!("The members are G. Sample (independent, chairperson) and C. Sample."));
    let ids = |b: &Books, a: &Answers, kind: &str| -> Vec<String> { build(&given(b, &p, "COMPANY", a, None), kind).unwrap().conflicts.iter().map(|c| c.id.clone()).collect() };
    let board = ids(&b, &a, "board");
    assert!(board.contains(&"must.rotation".into()) && board.contains(&"related_names".into()), "{board:?}");
    assert!(ids(&b, &a, "notice").contains(&"must.rotation".into()));
    b.facts
        .insert("list.parties".into(), "C. Sample|Managing Director\nAsha Example|Non-executive director\nF. Sample|Independent director\nG. Sample|Independent director".into());
    let board = ids(&b, &a, "board");
    assert!(!board.contains(&"must.rotation".into()) && !board.contains(&"related_names".into()), "{board:?}");

    // Clause 3(iii)(b): the investments by name, and that there was nothing else.
    a.insert("caro_iii_a".into(), json!({"status": "negative", "words": ""}));
    a.insert("caro_iii_b".into(), json!({"status": "affirmative", "words": ""}));
    let said = text(&build(&given(&b, &p, "COMPANY", &a, Some(&decision("unmodified"))), "auditor").unwrap());
    let old = "The investments made, the guarantees provided";
    let bought = b.ledgers.iter().any(|l| l.cy > l.py && l.name.to_lowercase().contains("invest") && l.code.contains("_AS"));
    assert_eq!(said.contains("The Company made investments during the year ("), bought);
    assert_eq!(said.contains(old), !bought);

    // An association whose president signs has a committee that answers for the accounts, and the cash flow is named.
    let mut b = books(Format::Aop, "formats/aop_two_years.csv");
    mark(&mut b);
    b.facts.insert("sign.first".into(), "V. Example, President".into());
    let p = pack_of(&b);
    let said = text(&build(&given(&b, &p, "AOP_BOI", &a, Some(&decision("unmodified"))), "auditor").unwrap());
    assert!(said.contains("The Managing Committee is responsible for the preparation") && said.contains("and the Cash Flow Statement dealt with by this report"), "{said}");
}
