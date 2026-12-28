//! What version 4.1 adds to the statements, on the ten invented clients of `tests/files/v4/key.json`: the notes it asks
//! for, and the figures told in two ways that it stops at. A year signed in version 4.0 has none of it.
use finstruct_engine::books::{ENTITY, LAYOUT, LAYOUT_NOW};
use finstruct_engine::{build, facts, Books, Entry, EntryLine, Format, Ledger, Pack, Unit};
use serde_json::Value;
use std::collections::BTreeMap;

const CASES: [(&str, Format); 10] = [
    ("company_as", Format::Div1),
    ("company_small", Format::Div1),
    ("section8", Format::Div1),
    ("company_indas", Format::Div2),
    ("llp", Format::Llp),
    ("partnership", Format::Part),
    ("proprietorship", Format::Prop),
    ("trust", Format::Npo),
    ("npo", Format::Npo),
    ("aop", Format::Aop),
];

fn key(case: &str) -> Value {
    let path = format!("{}/../../tests/files/v4/key.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_slice::<Value>(&std::fs::read(path).unwrap()).unwrap()[case].clone()
}

/// The books of a case after its entry. `new` puts the marks that the program puts on every year but a signed 4.0 one.
fn books(case: &str, new: bool) -> Books {
    let (c, text) = (key(case), |v: &Value| v.as_str().unwrap().to_string());
    let ledgers = c["ledgers"].as_array().unwrap().iter().enumerate();
    let ledgers = ledgers
        .map(|(i, l)| Ledger {
            id: i as i64 + 1,
            name: text(&l["name"]),
            code: text(&l["code"]),
            category: None,
            flow: None,
            cy: l["cy"].as_i64().unwrap(),
            py: l["py"].as_i64().unwrap(),
            moves: Default::default(),
        })
        .collect();
    let lines =
        c["entry"]["lines"].as_array().unwrap().iter().map(|l| EntryLine { name: text(&l["name"]), code: text(&l["code"]), cy: l["cy"].as_i64().unwrap(), py: 0 }).collect();
    let mut facts = BTreeMap::new();
    if new {
        facts.extend([(LAYOUT.to_string(), LAYOUT_NOW.to_string()), (ENTITY.to_string(), text(&c["entity"]))]);
    }
    Books {
        company: text(&c["name"]),
        format: CASES.iter().find(|x| x.0 == case).unwrap().1,
        year_end: 2026,
        unit: Unit::Lakh,
        ledgers,
        entries: vec![Entry { no: 1, narration: text(&c["entry"]["narration"]), lines }],
        reclass: vec![],
        facts,
        tolerance: 0,
        look: Default::default(),
        group: None,
        signer: Default::default(),
        moves_note: String::new(),
    }
}
fn say(b: &mut Books, cells: &[(&str, &str)]) {
    b.facts.extend(cells.iter().map(|(k, v)| (k.to_string(), v.to_string())));
}
/// Every cell of a table that nobody has given yet, as nil.
fn nil(b: &mut Books, tables: &[&str]) {
    let p = build(b);
    for t in p.notes.iter().flat_map(|n| &n.tables).filter(|t| tables.contains(&t.id.as_str())) {
        for (_, _, line, _, fact) in t.figures() {
            if let (Some(k), None) = (fact, line.cy) {
                b.facts.entry(k.to_string()).or_insert_with(|| "0".into());
            }
        }
    }
}
/// The questions "these two differ" that the books now raise.
fn apart(b: &Books) -> Vec<String> {
    facts::asks(b, &build(b)).into_iter().filter_map(|a| a.key.strip_prefix("why.").map(String::from)).collect()
}
fn raises(b: &Books, id: &str) -> bool {
    apart(b).iter().any(|k| k == id)
}
fn tables(p: &Pack) -> Vec<&str> {
    p.notes.iter().flat_map(|n| &n.tables).map(|t| t.id.as_str()).collect()
}
fn code_of(b: &mut Books, name: &str, code: &str) {
    b.ledgers.iter_mut().find(|l| l.name.starts_with(name)).unwrap_or_else(|| panic!("no ledger {name}")).code = code.into();
}

/// The new notes add no figure to the statements, and a year of version 4.0 gets none of them.
#[test]
fn a_year_without_the_mark_stays_as_it_was() {
    const NEW: [&str; 22] = [
        "regulatory",
        "approval",
        "size",
        "segments",
        "places",
        "finmove0",
        "finmove1",
        "provmove",
        "provwhy",
        "contracts",
        "price",
        "pay",
        "control",
        "dtl1",
        "reserve0",
        "reserve1",
        "funds0",
        "funds1",
        "grants",
        "foreign",
        "misc",
        "sundry",
    ];
    for (case, _) in CASES {
        let (old, new) = (build(&books(case, false)), build(&books(case, true)));
        assert!(tables(&old).iter().all(|t| !NEW.contains(t)), "{case}: {:?}", tables(&old));
        assert!(tables(&new).iter().any(|t| NEW.contains(t)), "{case}");
        for key in ["bs.assets", "bs.el", "pl.income", "pl.pat", "cf.close", "cf.open"] {
            assert_eq!((old.cy(key), old.py(key)), (new.cy(key), new.py(key)), "{case}: {key}");
        }
        assert!(facts::asks(&books(case, false), &old).iter().all(|a| !a.key.starts_with("sign.")), "{case}");
        assert_eq!(old.pl.title, books(case, false).format.result_title(), "{case}");
    }
}

/// Each kind of client is asked for the notes that its law asks for, and not for those of another.
#[test]
fn the_right_notes_are_asked_for() {
    let of = |case: &str| -> Vec<String> { tables(&build(&books(case, true))).into_iter().map(String::from).collect() };
    let has = |case: &str, want: &[&str], not: &[&str]| {
        let t = of(case);
        assert!(want.iter().all(|w| t.iter().any(|t| t == w)), "{case}: wants {want:?}, has {t:?}");
        assert!(not.iter().all(|w| t.iter().all(|t| t != w)), "{case}: must not have {not:?}, has {t:?}");
    };
    has("company_as", &["regulatory", "size", "foreign", "dtl", "terms", "approval"], &["segments", "finmove0", "funds0"]);
    has("company_small", &["regulatory", "size", "terms"], &["foreign", "segments"]);
    has(
        "company_indas",
        &["regulatory", "segments", "places", "finmove0", "finmove1", "provmove", "provwhy", "contracts", "price", "pay", "control", "dtl", "dtl1", "approval"],
        &["size", "foreign"],
    );
    has("llp", &["terms", "partners", "size"], &["regulatory", "receipts"]);
    has("trust", &["receipts", "funds0", "funds1", "grants", "terms"], &["regulatory"]);
    has("npo", &["receipts", "funds0", "grants"], &["terms"]);
    has("aop", &["receipts", "funds0"], &["grants", "terms"]);
}

/// Section 134(1): the chief financial officer and the company secretary sign where there is one. A person says so.
#[test]
fn a_company_is_asked_for_its_four_signatures() {
    let mut b = books("company_indas", true);
    let open = |b: &Books| facts::asks(b, &build(b)).iter().filter(|a| a.key.starts_with("sign.") && a.open()).count();
    assert_eq!(open(&b), 4);
    say(
        &mut b,
        &[
            ("sign.first", "C. Sample, Managing Director, 01234567"),
            ("sign.second", "F. Sample, Director, 07654321"),
            ("sign.cfo", "E. Sample, Chief Financial Officer"),
            ("sign.cs", "None"),
        ],
    );
    assert_eq!(open(&b), 0);
    let words: Vec<String> = b.signatures().into_iter().flatten().collect();
    let has = |t: &str| words.iter().any(|w| w.contains(t));
    assert!(has("C. Sample") && has("DIN: 01234567") && has("E. Sample") && has("Chief Financial Officer"), "{words:?}");
    assert!(!has("Company Secretary") && !has("None"), "{words:?}");
    assert_eq!(books("llp", true).facts.len(), 2);
    assert!(!facts::asks(&books("llp", true), &build(&books("llp", true))).iter().any(|a| a.key == "sign.cfo"));
}

/// Section 2(40) of the Companies Act, 2013.
#[test]
fn a_section_8_company_has_an_income_and_expenditure_account() {
    let mut b = books("section8", true);
    let p = build(&b);
    assert_eq!(p.pl.title, "Income and Expenditure Account");
    let lines: Vec<&str> = p.pl.lines.iter().chain(p.bs.lines.iter()).chain(p.notes.iter().flat_map(|n| &n.lines)).map(|l| l.label.as_str()).collect();
    assert!(!lines.iter().any(|l| l.contains("Statement of Profit and Loss") || l.starts_with("Profit")), "{lines:?}");
    say(&mut b, &[("note.corporate", "A private company that trains young people.")]);
    assert!(raises(&b, "licence"));
    say(&mut b, &[("note.corporate", "A private company licensed under section 8 of the Companies Act, 2013.")]);
    assert!(!raises(&b, "licence"));
    assert!(!books("company_as", true).section8());
}

/// Interest credited to the partners is a finance cost in the result, and no cash either way (AS 3, paragraph 20).
#[test]
fn interest_credited_to_partners_is_counted_once() {
    let b = books("llp", true);
    let (p, bank) = (build(&b), b.ledgers.iter().filter(|l| ["LL_PL019", "LL_PL020", "LL_PL021", "LL_PL022"].contains(&l.code.as_str())).map(|l| l.cy).sum::<i64>());
    let credited: i64 = b.ledgers.iter().filter(|l| l.name.starts_with("Interest on partners")).map(|l| l.cy).sum();
    assert_eq!(credited, 90_000_000);
    assert_eq!((p.cy("cf.partners-interest"), p.cy("cf.finance-costs"), p.cy("cf.fin.costs")), (credited, bank, -bank));
}

/// A capital grant taken to income moves no cash (AS 3, paragraph 20(b)).
#[test]
fn a_grant_released_to_income_is_not_financing() {
    let mut b = books("trust", true);
    nil(&mut b, &["grants"]);
    say(&mut b, &[("t.grants.released.0", "60000000")]);
    let p = build(&b);
    let line = p.cfs.lines.iter().find(|l| l.label == "Capital grants taken to income").unwrap();
    assert_eq!(line.cy, Some(-60_000_000));
    assert_eq!(p.cy("cf.close"), build(&books("trust", false)).cy("cf.close"));
    assert_eq!(p.cfs.get("cf.fin.grants").and_then(|l| l.cy).unwrap_or(0), 0);
}

/// Notes against statements: each wrong answer raises its question, and the right one does not.
#[test]
fn figures_told_in_two_ways_are_asked_about() {
    // A gain on sale, and nothing sold in the movement of fixed assets.
    let mut b = books("company_indas", true);
    nil(&mut b, &["ppe"]);
    assert!(raises(&b, "sale-0") && raises(&b, "sale-1"), "{:?}", apart(&b));
    say(&mut b, &[("t.ppe.less2.IA_AS003", "1800000000")]);
    assert!(!raises(&b, "sale-0"), "{:?}", apart(&b));

    // An expense that is not allowed cannot lower the tax.
    say(&mut b, &[("t.tax.disallowed.0", "-66928000")]);
    assert!(raises(&b, "disallowed-0"));
    say(&mut b, &[("t.tax.disallowed.0", "66928000")]);
    assert!(!raises(&b, "disallowed-0"));

    // An office is not a name, and the pay is that of the books.
    say(&mut b, &[("list.parties", "Managing director|Key manager"), ("list.dealings", "Managing director|Remuneration|100|100")]);
    assert!(raises(&b, "party-names") && raises(&b, "pay-0"), "{:?}", apart(&b));
    let pay: [i64; 2] = b.ledgers.iter().filter(|l| l.name.starts_with("Managerial remuneration")).fold([0, 0], |a, l| [a[0] + l.cy, a[1] + l.py]);
    say(&mut b, &[("list.parties", "C. Sample|Managing Director"), ("list.dealings", &format!("C. Sample|Remuneration|{}|{}", pay[0], pay[1]))]);
    assert!(!raises(&b, "party-names") && !raises(&b, "pay-0"), "{:?}", apart(&b));

    // Last year's opening equity is not its closing.
    let mut b = books("company_as", true);
    let close = build(&b).py("bs.equity").unwrap();
    say(&mut b, &[("t.ratios.equity-open.1", &close.to_string())]);
    assert!(raises(&b, "equity-open"));
    say(&mut b, &[("t.ratios.equity-open.1", &key("company_as")["opening_equity"].as_i64().unwrap_or(close / 2).to_string())]);
    assert!(!raises(&b, "equity-open"), "{:?}", apart(&b));

    // The cash book of a trust against the corpus and the fixed assets.
    let mut b = books("trust", true);
    nil(&mut b, &["receipts", "ppe"]);
    assert!(raises(&b, "rp-corpus-0") && raises(&b, "rp-corpus-1") && raises(&b, "rp-assets-0"), "{:?}", apart(&b));
}

/// What a mapping hides: interest to small suppliers under loans, one head for every asset, no part of a loan due.
#[test]
fn a_head_that_hides_something_is_asked_about() {
    let mut b = books("company_small", true);
    assert!(!raises(&b, "small-interest"));
    code_of(&mut b, "Interest payable to MSME", "CO_EL110");
    assert!(raises(&b, "small-interest"));

    let mut b = books("partnership", true);
    assert!(!raises(&b, "maturities") && !raises(&b, "asset-classes"), "{:?}", apart(&b));
    let long = b.ledgers.iter().find(|l| l.name.starts_with("Term loan - Yamuna")).unwrap().code.clone();
    code_of(&mut b, "Term loan - instalments due", &long);
    assert!(raises(&b, "maturities"), "{:?}", apart(&b));

    let mut b = books("trust", true);
    let one = finstruct_engine::Master::of(Format::Npo).lines.iter().find(|l| l.sub_heading.ends_with("at cost")).unwrap().code.clone();
    for name in ["Building", "Ambulances"] {
        code_of(&mut b, name, &one);
    }
    assert!(raises(&b, "asset-classes"), "{:?}", apart(&b));
}

/// Schedule III: a vague expense above one per cent of the revenue is not left as one line.
#[test]
fn a_large_miscellaneous_expense_is_taken_apart() {
    let mut b = books("company_as", true);
    assert!(!tables(&build(&b)).contains(&"sundry"));
    let l = b.ledgers.iter_mut().find(|l| l.name == "Miscellaneous expenses").unwrap();
    l.cy += 50_000_000_00;
    assert!(tables(&build(&b)).contains(&"sundry"));
}

/// Deferred tax and gratuity must come to the figures of the statements.
#[test]
fn deferred_tax_and_gratuity_tie_to_the_books() {
    let problem = |b: &Books, id: &str| build(b).notes.iter().flat_map(|n| &n.tables).find(|t| t.id == id).unwrap().problem.clone();
    let mut b = books("company_indas", true);
    let of = |code: &str, y: usize| -> i64 { b.by_code().get(code).map_or(0, |v| v[y]) };
    let (held, was, charge, oci) = (-of("IA_EL029", 0), -of("IA_EL029", 1), of("IA_PL043", 0), of("IA_OC005", 0));
    assert_eq!(held, was + charge + oci, "the test data agrees with itself");
    // The whole movement as a charge: what version 4.0 let through.
    say(&mut b, &[("list.dtl", &format!("Fixed assets|{was}|{}|0", held - was))]);
    assert!(problem(&b, "dtl").unwrap().contains("deferred tax in profit and loss"));
    say(&mut b, &[("list.dtl", &format!("Fixed assets|{was}|{charge}|{oci}"))]);
    assert_eq!(problem(&b, "dtl"), None);
    assert!(!raises(&b, "oci-tax-0"), "{:?}", apart(&b));

    nil(&mut b, &["gratuity"]);
    say(&mut b, &[("t.gratuity.open.1", "93102000")]);
    assert!(problem(&b, "gratuity").is_some());
}

/// The opening of last year is asked for. It is never taken from last year's closing.
#[test]
fn the_ratios_ask_for_last_years_opening() {
    for case in ["company_as", "company_small", "section8"] {
        let p = build(&books(case, true));
        let t = p.notes.iter().flat_map(|n| &n.tables).find(|t| t.id == "ratios").unwrap();
        let open = t.figures().find(|f| f.4.is_some_and(|k| k == "t.ratios.equity-open.1")).unwrap_or_else(|| panic!("{case}"));
        assert_eq!(open.2.cy, None, "{case}");
        assert!(t.needed > 0);
    }
}
