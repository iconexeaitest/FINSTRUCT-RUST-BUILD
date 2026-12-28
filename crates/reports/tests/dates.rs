//! The statutory dates: every client has some, each names its source, and the counting is right at month ends.
use finstruct_engine::{build as pack_of, Books, Format, Ledger, Unit};
use finstruct_reports::{
    dates::{add_days, add_months, all, dates, not_listed, Due},
    question, Given,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

fn of(entity: &str, format: Format, year_end: i32, last_year: bool, answers: Value) -> (Vec<Due>, bool) {
    let l = |id, code: &str, v: i64| Ledger {
        id,
        name: code.into(),
        code: code.into(),
        category: None,
        flow: None,
        cy: v,
        py: if last_year { v } else { 0 },
        moves: Default::default(),
    };
    let books = Books {
        company: "Test".into(),
        format,
        year_end,
        unit: Unit::Lakh,
        ledgers: vec![l(1, "CO_AS035", 100), l(2, "CO_EL001", -100)],
        entries: vec![],
        reclass: vec![],
        facts: BTreeMap::new(),
        tolerance: 0,
        group: None,
        look: Default::default(),
        signer: Default::default(),
        moves_note: String::new(),
    };
    let pack = pack_of(&books);
    let answers: BTreeMap<String, Value> = serde_json::from_value(answers).unwrap();
    let g = Given { books: &books, pack: &pack, entity, answers: &answers, opinion: None, family: None };
    (dates(&g, (2026, 12, 24)), not_listed(&g).is_some())
}
fn row<'a>(v: &'a [Due], id: &str) -> &'a Due {
    v.iter().find(|d| d.id == id).unwrap_or_else(|| panic!("no {id}"))
}

#[test]
fn every_row_names_its_law_its_page_and_the_day_it_was_checked() {
    let mut ids = BTreeSet::new();
    for r in &all().rows {
        assert!(ids.insert(&r.id), "{} twice", r.id);
        assert!(!r.what.is_empty() && !r.condition.is_empty() && !r.source.is_empty() && r.url.starts_with("https://"), "{}", r.id);
        assert!(finstruct_reports::date(&r.checked_on).is_some(), "{}", r.id);
        assert!(["", "first", "not_first", "meeting", "opc"].contains(&r.when.as_str()), "{}", r.id);
        assert!(r.rule.day.is_some() || ["close", "agm", "previous_agm"].contains(&format!("{}{}", r.rule.after, r.rule.before).as_str()), "{}", r.id);
        assert!(r.against.as_deref().is_none_or(|k| question(k).is_some()), "{}", r.id);
        for x in &r.extended {
            assert!(finstruct_reports::date(&x.date).is_some() && x.url.starts_with("https://") && !x.source.is_empty(), "{}", r.id);
        }
        // The rows of the Income-tax Act 1961 stop with the last year under it.
        assert!(!r.law.contains("1961") || r.to.as_deref() == Some("2026-03-31"), "{}", r.id);
    }
}

#[test]
fn every_entity_has_dates_under_its_own_law() {
    for (e, f, law) in [
        ("COMPANY", Format::Div2, "Companies Act 2013"),
        ("COMPANY", Format::Div1, "Companies Act 2013"),
        ("SECTION8", Format::Div1, "Companies Act 2013"),
        ("LLP", Format::Llp, "LLP Act 2008"),
        ("PARTNERSHIP", Format::Part, "Income-tax Act 1961"),
        ("PROPRIETORSHIP", Format::Prop, "Income-tax Act 1961"),
        ("AOP_BOI", Format::Aop, "Income-tax Act 1961"),
        ("TRUST", Format::Npo, "Income-tax Act 1961"),
        ("NPO", Format::Npo, "Income-tax Act 1961"),
    ] {
        let (v, gap) = of(e, f, 2026, true, json!({}));
        assert!(v.iter().any(|d| d.law == law) && v.iter().any(|d| d.law.starts_with("Income-tax")) && !gap, "{e}");
        assert!(v.iter().all(|d| d.due.is_some() || d.assumed.is_some()), "{e}");
        let (next, gap) = of(e, f, 2027, true, json!({}));
        assert!(gap && next.iter().all(|d| !d.law.starts_with("Income-tax")), "{e}");
    }
}

#[test]
fn a_company_counts_from_its_meeting() {
    let (v, _) = of("COMPANY", Format::Div2, 2026, true, json!({"is_opc": false, "agm_date": "2026-10-05", "notice_date": "2026-09-14", "previous_agm_date": "2025-09-29"}));
    let agm = row(&v, "agm");
    assert_eq!((agm.due.as_deref(), agm.entered.as_deref(), agm.late), (Some("2026-09-30"), Some("2026-10-05"), Some(5)));
    assert_eq!(row(&v, "agm_gap").due.as_deref(), Some("2026-12-29"));
    // 21 whole days lie between 13 September and 5 October.
    let n = row(&v, "notice");
    assert_eq!((n.due.as_deref(), n.late), (Some("2026-09-13"), Some(1)));
    let a = row(&v, "aoc4");
    assert_eq!((a.due.as_deref(), a.extended.as_ref().map(|x| (x.date.as_str(), x.fee_only)), a.left), (Some("2026-11-04"), Some(("2026-12-31", true)), Some(7)));
    assert_eq!(row(&v, "mgt7").due.as_deref(), Some("2026-12-04"));
    assert_eq!(row(&v, "adt1").due.as_deref(), Some("2026-10-20"));
    assert_eq!(row(&v, "return_company").due.as_deref(), Some("2026-10-31"));
    assert!(v.iter().all(|d| !["aoc4_opc", "agm_first", "notice_s8", "return_unaudited"].contains(&d.id.as_str())));
}

#[test]
fn what_is_not_answered_shows_both_cases_and_says_what_it_assumes() {
    let (v, _) = of("COMPANY", Format::Div1, 2026, false, json!({}));
    assert_eq!((row(&v, "agm").due.as_deref(), row(&v, "agm_first").due.as_deref()), (Some("2026-09-30"), Some("2026-12-31")));
    assert!(row(&v, "aoc4_opc").due.as_deref() == Some("2026-09-27") && row(&v, "aoc4").assumed.is_some());
    assert!(row(&v, "agm_gap").due.is_none() && row(&v, "agm_gap").assumed.is_some());
    let (v, _) = of("COMPANY", Format::Div1, 2026, false, json!({"is_opc": true}));
    assert!(v.iter().all(|d| !d.id.starts_with("agm") && d.id != "notice" && d.id != "aoc4"));
    let (v, _) = of("SECTION8", Format::Div1, 2026, false, json!({"first_year": true, "agm_date": "2026-12-20"}));
    assert_eq!((row(&v, "agm_first").late, row(&v, "notice_s8").due.as_deref()), (None, Some("2026-12-05")));
    assert!(v.iter().all(|d| d.id != "agm" && d.id != "notice"));
}

#[test]
fn an_llp_and_a_trust_have_their_own_days() {
    let (v, _) = of("LLP", Format::Llp, 2026, true, json!({}));
    let day = |id| row(&v, id).due.clone().unwrap();
    assert_eq!([day("llp11"), day("llp_sas"), day("llp8")], ["2026-05-30", "2026-09-30", "2026-10-30"]);
    let (v, _) = of("TRUST", Format::Npo, 2026, true, json!({}));
    assert_eq!(row(&v, "trust_audit").extended.as_ref().unwrap().date, "2026-10-21");
    assert!(["return_audited", "return_unaudited", "return_other"].iter().all(|id| v.iter().any(|d| d.id == *id)));
}

#[test]
fn months_end_on_a_day_that_exists() {
    assert_eq!(add_months((2026, 3, 31), 6), (2026, 9, 30));
    assert_eq!(add_months((2026, 3, 31), 9), (2026, 12, 31));
    assert_eq!(add_months((2022, 11, 30), 15), (2024, 2, 29));
    assert_eq!(add_months((2023, 11, 30), 15), (2025, 2, 28));
    assert_eq!(add_days((2028, 2, 28), 1), (2028, 2, 29));
    assert_eq!(add_days((2026, 12, 31), 60), (2027, 3, 1));
    assert_eq!(add_days((2026, 1, 5), -22), (2025, 12, 14));
}

/// A date that the office entered counts once it is approved, for the clients it is meant for, beside the program's row.
#[test]
fn the_office_can_change_a_date_and_add_its_own() {
    use finstruct_reports::dates::{with_own, Own};
    let books = Books {
        company: "Test".into(),
        format: Format::Div2,
        year_end: 2026,
        unit: Unit::Lakh,
        ledgers: vec![],
        entries: vec![],
        reclass: vec![],
        facts: BTreeMap::new(),
        tolerance: 0,
        look: Default::default(),
        signer: Default::default(),
        moves_note: String::new(),
        group: None,
    };
    let pack = pack_of(&books);
    let answers: BTreeMap<String, Value> = serde_json::from_value(json!({"first_year": false, "agm_date": "2026-09-20"})).unwrap();
    let g = Given { books: &books, pack: &pack, entity: "COMPANY", answers: &answers, opinion: None, family: None };
    let change = |id, status: &str, date: &str, office| Own {
        id,
        of: "tax_audit".into(),
        year_end: 2026,
        how: "date".into(),
        date: date.into(),
        status: status.into(),
        office,
        ..Default::default()
    };
    let left = |own: &[Own]| row(&with_own(&g, (2026, 10, 1), own), "tax_audit").left;
    assert_eq!(left(&[]), Some(20), "the extension of the list");
    assert_eq!(left(&[change(1, "waiting", "2026-11-30", true)]), Some(20), "a date that waits changes nothing");
    assert_eq!(left(&[change(1, "approved", "2026-10-31", true)]), Some(30));
    assert_eq!(left(&[change(1, "approved", "2026-10-11", false), change(2, "approved", "2026-10-31", true)]), Some(10), "this client before all clients");
    let own = change(1, "approved", "2026-10-31", true);
    let list = with_own(&g, (2026, 10, 1), &[own]);
    let r = row(&list, "tax_audit");
    assert_eq!((r.due.as_deref(), r.extended.as_ref().map(|x| x.date.as_str()), r.changes.len()), (Some("2026-09-30"), Some("2026-10-21"), 1), "the program's row stays");

    let mine = |id, how: &str, day, count, entity: &str| Own {
        id,
        office: true,
        entities: vec![entity.into()],
        how: how.into(),
        day,
        count,
        what: "Own".into(),
        status: "approved".into(),
        ..Default::default()
    };
    let list = with_own(
        &g,
        (2026, 10, 1),
        &[
            mine(1, "yearly", Some((12, 31)), 0, "COMPANY"),
            mine(2, "yearly", Some((2, 29)), 0, "COMPANY"),
            mine(3, "close", None, 6, "COMPANY"),
            mine(4, "agm", None, 30, "COMPANY"),
            mine(5, "yearly", Some((12, 31)), 0, "LLP"),
        ],
    );
    let due: Vec<_> = list.iter().filter(|d| d.own.is_some()).map(|d| d.due.clone().unwrap()).collect();
    assert_eq!(due, ["2026-10-20", "2026-09-30", "2027-02-28", "2026-12-31"]);
}
