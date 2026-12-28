//! What version 4.1 adds to the statements, on the ten invented clients of `tests/files/v4/key.json`: the notes it asks
//! for, and the figures told in two ways that it stops at. A year signed in version 4.0 has none of it.
use finstruct_engine::books::{ENTITY, LAYOUT, LAYOUT_NOW};
use finstruct_engine::{build, facts, Books, Entry, EntryLine, Format, Ledger, Moves, Pack, Reclass, Unit};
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

/// What the program can know by itself is asked about when a person said it otherwise.
#[test]
fn what_one_place_proves_is_asked_about_in_the_other() {
    // Work in progress that was there a year ago and was not finished is older than a year.
    let mut b = books("company_as", true);
    let l = b.ledgers.iter_mut().find(|l| l.name.starts_with("Capital work-in-progress")).unwrap();
    l.moves = Moves { open: Some(l.py), dr: Some(l.cy - l.py), cr: Some(0), ..Default::default() };
    let (all, old) = (l.cy, l.py);
    nil(&mut b, &["cwip"]);
    say(&mut b, &[("t.cwip.going0.0", &all.to_string())]);
    assert!(raises(&b, "cwip-age"));
    say(&mut b, &[("t.cwip.going0.0", &(all - old).to_string()), ("t.cwip.going0.1", &old.to_string())]);
    assert!(!raises(&b, "cwip-age"));

    // A loan that is paid until 2033 has a part after five years, and what is current falls due within one.
    let mut b = books("company_indas", true);
    nil(&mut b, &["liquidity0", "liquidity1"]);
    say(&mut b, &[("list.terms", "Term loan|Term loan|8.9%|Quarterly instalments until June 2033|Charge|100000|100000")]);
    assert!(raises(&b, "loan-end-0") && raises(&b, "loan-end-1") && raises(&b, "loan-now-0"));
    say(&mut b, &[("t.liquidity0.0.later", "5"), ("t.liquidity0.0.one", "90000000000")]);
    assert!(!raises(&b, "loan-end-0") && !raises(&b, "loan-now-0"));
    use finstruct_engine::paid_until;
    assert_eq!(paid_until("Monthly instalments until October 2030, the last in Nov 2030"), Some((2030, 11)));
    assert_eq!((paid_until("On demand, renewed in March 2027"), paid_until("In 24 instalments")), (None, None));

    // An allowance stands against doubtful debts.
    let mut b = books("llp", true);
    nil(&mut b, &["split-receivables"]);
    assert!(raises(&b, "split-receivables-0"));
    let held = build(&b).values["t.split-receivables.allowance.0"][0].unwrap().abs().to_string();
    say(&mut b, &[("t.split-receivables.doubtful.0", &held)]);
    assert!(!raises(&b, "split-receivables-0"));

    // The average number of shares lies between the opening and the closing number.
    let mut b = books("company_as", true);
    nil(&mut b, &["shares"]);
    say(&mut b, &[("t.shares.open.n1", "1000"), ("eps.shares.cy", "1000"), ("eps.shares.py", "900")]);
    assert!(!raises(&b, "eps-shares-0") && raises(&b, "eps-shares-1"));
}

#[test]
fn tax_is_told_in_one_way() {
    let policy = |b: &mut Books, t: &str| say(b, &[("note.policies", t)]);
    // A profit without tax needs a reason that is printed.
    let mut b = books("company_small", true);
    policy(&mut b, "Historical cost.");
    assert!(raises(&b, "no-tax-1") && !raises(&b, "no-tax-0"));
    policy(&mut b, "There is no provision for income tax, because losses were brought forward.");
    assert!(!raises(&b, "no-tax-1"));
    // A proprietor pays the tax as a person, and a trust is exempt.
    for case in ["proprietorship", "trust"] {
        let mut b = books(case, true);
        policy(&mut b, "Historical cost.");
        assert!(!raises(&b, "no-tax-0"), "{case}");
    }
    // Deferred tax that the policy recognises stands in the statements.
    for case in ["llp", "partnership", "aop"] {
        let mut b = books(case, true);
        policy(&mut b, "Deferred tax is recognised on timing differences.");
        assert!(raises(&b, "deferred-policy"), "{case}");
        policy(&mut b, "Deferred tax is not recognised, because the entity is small.");
        assert!(!raises(&b, "deferred-policy"), "{case}");
    }
    // Advance tax beside the provision for the same tax.
    let mut b = books("company_as", true);
    policy(&mut b, "Deferred tax is not recognised, because there are no timing differences.");
    assert!(raises(&b, "deferred-none"));
    assert!(!raises(&b, "tax-gross"));
    code_of(&mut b, "GST input", "CO_AS040");
    assert!(raises(&b, "tax-gross"));
}

#[test]
fn an_exemption_that_was_not_used_is_not_claimed() {
    let mut b = books("llp", true);
    say(
        &mut b,
        &[
            ("t.size.status.0", "Yes. It used the exemptions from AS 3, AS 17 and AS 18, and from parts of AS 15 and AS 22."),
            ("list.parties", "A. Partner|Partner"),
            ("t.control.parent.0", "None"),
        ],
    );
    let all = apart(&b);
    assert!(["exempt-3", "exempt-18"].iter().all(|k| all.iter().any(|a| a == k)) && !all.iter().any(|a| a == "exempt-17" || a == "exempt-22"), "{all:?}");
    say(&mut b, &[("t.size.status.0", "Not a small entity. No exemption is used, and AS 18 is followed in full.")]);
    assert!(!raises(&b, "exempt-18"));
    say(&mut b, &[("cf.omit", "Small"), ("t.size.status.0", "Yes. It used the exemptions from AS 3.")]);
    assert!(!raises(&b, "exempt-3"));
}

/// Gratuity and loans of the formats without Schedule III have a long-term and a current part too.
#[test]
fn what_is_paid_later_stands_apart_in_every_format() {
    let mut b = books("trust", true);
    let p = build(&b);
    assert!(p.bs.lines.iter().any(|l| l.label == "Long-term provisions") && !raises(&b, "gratuity-current") && !raises(&b, "maturities"));
    assert_eq!(p.cy("bs.assets"), p.cy("bs.el"));
    code_of(&mut b, "Provision for gratuity", "TR_EL101");
    code_of(&mut b, "Current maturities", "TR_EL026");
    assert!(raises(&b, "gratuity-current") && raises(&b, "maturities"));
}

#[test]
fn the_notes_give_what_the_standards_ask_of_every_client() {
    for (case, format) in CASES {
        let b = books(case, true);
        let p = build(&b);
        let title = |t: &str| p.notes.iter().find(|n| n.title == t);
        let note = title("Contingent liabilities and commitments").unwrap_or_else(|| panic!("{case}")).note.unwrap();
        assert!(note > 2 && p.notes.windows(2).all(|w| w[0].note.unwrap() + 1 == w[1].note.unwrap()), "{case}");
        assert_eq!(title("Earnings per share").is_some(), format.is_company(), "{case}");
        let last = p.notes.last().unwrap().note.unwrap();
        assert!(b.with_notes(&p).unwrap().contains(&format!("notes 1 to {last} form part")));
        assert!(build(&books(case, false)).notes.iter().all(|n| n.title != "Contingent liabilities and commitments") && books(case, false).with_notes(&p).is_none(), "{case}");
        // Only a client with foreign contributions has an account for them.
        let words = format!("{:?}", p.notes);
        assert_eq!(words.contains("FCRA account"), case == "trust", "{case}");
    }
    // The only loan of the section 8 company is from a director.
    let rows = |case: &str| {
        build(&books(case, true))
            .notes
            .iter()
            .flat_map(|n| n.tables.clone())
            .find(|t| t.id == "regulatory")
            .unwrap()
            .rows
            .iter()
            .map(|r| r.label.clone())
            .collect::<Vec<_>>()
            .join("|")
    };
    assert!(!rows("section8").contains("Use of the borrowings") && rows("company_as").contains("Use of the borrowings"));
    // The accounts of the partners for both years.
    for case in ["llp", "partnership"] {
        assert!(tables(&build(&books(case, true))).contains(&"partners1"), "{case}");
    }
    // An amount that a person moved says what it is.
    let mut b = books("llp", true);
    let to = |b: &Books| build(b).cfs.get("cf.noncash").unwrap().label.clone();
    assert_eq!(to(&b), "Other non-cash items");
    b.reclass.push(Reclass {
        description: "Remuneration credited to partners".into(),
        from_line: "cf.fin.funds".into(),
        to_line: "cf.noncash".into(),
        amount: 1,
        reason: "Not paid".into(),
    });
    assert_eq!(to(&b), "Remuneration credited to partners");
}

/// AS 20, paragraph 48: the profit, the number of shares and what a share is worth on paper.
#[test]
fn the_note_on_earnings_agrees_with_the_face() {
    for case in ["company_as", "company_indas", "company_small", "section8"] {
        let mut b = books(case, true);
        nil(&mut b, &["shares"]);
        say(&mut b, &[("eps.shares.cy", "250000"), ("eps.shares.py", "250000"), ("eps.dilutive.cy", "50000")]);
        let p = build(&b);
        let t = p.notes.iter().flat_map(|n| &n.tables).find(|t| t.id == "eps").unwrap();
        let row = |name: &str| -> Vec<String> {
            t.rows
                .iter()
                .find(|r| r.label.starts_with(name))
                .unwrap()
                .cells
                .iter()
                .map(|c| if let finstruct_engine::notes::Cell::Calc { text, .. } = c { text.clone() } else { String::new() })
                .collect()
        };
        let face = |v: [Option<i64>; 2]| v.map(|v| finstruct_engine::money::show(v.unwrap())).to_vec();
        assert_eq!((row("Basic"), row("Diluted")), (face(p.eps.basic), face(p.eps.diluted)), "{case}");
        // A loss is not made smaller by shares that may still be issued.
        assert_eq!(row("Basic")[0] == row("Diluted")[0], p.cy("pl.pat") < 0, "{case}");
        assert_eq!(t.needed, 0);
    }
}

#[test]
fn one_table_is_compared_with_the_other() {
    // Lease payments: what was due a year ago less what was paid is still due.
    let mut b = books("company_indas", true);
    nil(&mut b, &["leasemove", "leasedue"]);
    let paid = build(&b).values["t.leasemove.close.1"][0].unwrap();
    let text = |v: i64| v.to_string();
    say(&mut b, &[("t.leasemove.paid.0", &text(paid)), ("t.leasedue.one.1", &text(paid)), ("t.leasedue.five.1", &text(2 * paid)), ("t.leasedue.one.0", &text(2 * paid))]);
    assert!(!raises(&b, "lease-due"));
    say(&mut b, &[("t.leasedue.five.1", &text(3 * paid))]);
    assert!(raises(&b, "lease-due"));

    // One rate for every class, and an asset worn below nothing.
    let mut b = books("company_indas", true);
    let classes = ["IA_AS002", "IA_AS003", "IA_AS004"];
    let gross: Vec<i64> = classes.iter().map(|c| b.ledgers.iter().filter(|l| l.code == *c).map(|l| l.py).sum()).collect();
    nil(&mut b, &["ppe"]);
    let give = |b: &mut Books, row: &str, v: Vec<i64>| classes.iter().zip(v).for_each(|(c, v)| say(b, &[(&format!("t.ppe.{row}.{c}"), &v.to_string())]));
    give(&mut b, "add1", gross.clone());
    give(&mut b, "charge2", gross.iter().map(|g| g / 20).collect());
    assert!(raises(&b, "one-rate-0") && !raises(&b, "worn-0"));
    give(&mut b, "charge2", gross.iter().enumerate().map(|(i, g)| g / (20 - 5 * i as i64)).collect());
    assert!(!raises(&b, "one-rate-0"));
    give(&mut b, "charge2", gross.iter().map(|g| g * 2).collect());
    assert!(raises(&b, "worn-0"));

    // Provisions for employees carry deferred tax, or the reason why not.
    let mut b = books("company_indas", true);
    say(&mut b, &[("list.dtl", "Fixed assets|1|1|0")]);
    assert!(raises(&b, "deferred-staff"));
    say(&mut b, &[("list.dtl", "Fixed assets|1|1|0\nProvision for gratuity|1|1|0")]);
    assert!(!raises(&b, "deferred-staff"));
    let mut b = books("llp", true);
    say(&mut b, &[("note.policies", "Deferred tax is not recognised, because there are no timing differences.")]);
    assert!(raises(&b, "deferred-timing"));
    say(&mut b, &[("note.policies", "Deferred tax is not recognised, as a matter of prudence.")]);
    assert!(!raises(&b, "deferred-timing"));

    // Tax far below the rate of a company.
    let mut b = books("company_as", true);
    assert!(!raises(&b, "tax-low-0") && !raises(&b, "tax-low-1"));
    b.ledgers.iter_mut().find(|l| l.name == "Current income tax").unwrap().cy /= 4;
    assert!(raises(&b, "tax-low-0"));
}

#[test]
fn risks_small_suppliers_and_the_sharing_of_profit_are_asked_for() {
    let has = |case: &str, id: &str| tables(&build(&books(case, true))).contains(&id);
    assert!(["group-risk", "exposure0", "exposure1"].iter().all(|t| has("company_indas", t)));
    assert!(["trust", "npo", "aop"].iter().all(|c| has(c, "msmed")));
    assert!(has("llp", "sharing") && has("partnership", "sharing") && !has("proprietorship", "sharing"));
    let old = build(&books("company_indas", false));
    assert!(!tables(&old).contains(&"group-risk") && !tables(&old).contains(&"exposure0"));
    assert!(!tables(&build(&books("trust", false))).contains(&"msmed"));
    // The allowance by age comes to the balance sheet.
    let mut b = books("company_indas", true);
    nil(&mut b, &["exposure0"]);
    let p = build(&b);
    assert!(p.notes.iter().flat_map(|n| &n.tables).find(|t| t.id == "exposure0").unwrap().problem.is_some());
}

/// The third independent score: what the notes ask for and what the program questions.
#[test]
fn the_funds_come_to_the_balance_sheet() {
    for case in ["trust", "npo", "aop"] {
        let mut b = books(case, true);
        nil(&mut b, &["funds0", "funds1"]);
        let p = build(&b);
        for (y, all) in [(0, p.cy("bs.equity")), (1, p.py("bs.equity").unwrap())] {
            assert_eq!(p.values[&format!("t.funds{y}.total.close")][0], Some(all), "{case}, {y}");
            let v = |c: &str| p.values[&format!("t.funds{y}.free.{c}")][0].unwrap_or(0);
            assert_eq!(v("open") + v("in") - v("out"), v("close"), "{case}, {y}");
            assert_eq!(v("in"), if y == 0 { p.cy("pl.pat") } else { p.py("pl.pat").unwrap() }, "{case}, {y}");
        }
        assert_eq!(p.values["t.funds0.free.open"][0], p.values["t.funds1.free.close"][0], "{case}");
        assert!(!tables(&build(&books(case, false))).contains(&"funds0"), "{case}");
    }
}

#[test]
fn revenue_stands_by_product_and_the_promise_is_asked_for() {
    let p = build(&books("company_indas", true));
    let t = p.notes.iter().flat_map(|n| &n.tables).find(|t| t.id == "products").unwrap();
    assert_eq!(p.values["t.products.total.0"][0], Some(339000035756 + 74200038035 + 5200004615 + 4190080531));
    assert!(t.problem.is_none() && t.needed == 0);
    let shown = |name: &str| t.rows.iter().find(|r| r.label.contains(name)).map(|r| r.label.clone());
    assert!(shown("couplers").is_some() && shown("wheel sets").is_some() && shown("Machining").is_some());
    let has = tables(&p);
    assert!(has.contains(&"promise") && has.contains(&"fairnear"));
    let old = build(&books("company_indas", false));
    assert!(["products", "promise", "fairnear"].iter().all(|t| !tables(&old).contains(t)));
}

#[test]
fn an_unsuitable_answer_is_questioned() {
    // An allowance and a warranty carry deferred tax, or the reason why not.
    let mut b = books("company_indas", true);
    say(&mut b, &[("list.dtl", "Fixed assets|1|1|0\nProvision for gratuity|1|1|0")]);
    assert!(raises(&b, "deferred-allowance") && raises(&b, "deferred-warranty"));
    say(&mut b, &[("list.dtl", "Fixed assets|1|1|0\nProvision for gratuity|1|1|0\nAllowance for credit losses|1|1|0\nProvision for warranty|1|1|0")]);
    assert!(!raises(&b, "deferred-allowance") && !raises(&b, "deferred-warranty"));

    // Debts of two to three years were one to two years old a year ago.
    nil(&mut b, &["receivables0", "receivables1"]);
    say(&mut b, &[("t.receivables0.good0.4", "15600"), ("t.receivables1.good0.4", "14200")]);
    assert!(raises(&b, "receivables-age-4"));
    say(&mut b, &[("t.receivables1.good0.3", "15600")]);
    assert!(!raises(&b, "receivables-age-4") && !raises(&b, "receivables-age-5"));

    // Prudence does not leave out a deferred tax asset that profits will use.
    let mut b = books("company_as", true);
    say(&mut b, &[("note.policies", "Income tax\nThe deferred tax asset on gratuity is left out as a matter of prudence.")]);
    assert!(raises(&b, "deferred-prudence"));
    say(&mut b, &[("note.policies", "Basis\nThe accounts follow prudence.\nIncome tax\nDeferred tax is recognised on timing differences.")]);
    assert!(!raises(&b, "deferred-prudence"));

    // Gratuity that is paid within the year is current.
    let mut b = books("company_indas", true);
    let now = b.ledgers.iter().position(|l| l.name.to_lowercase().contains("gratuity") && l.code == "IA_EL048");
    if let Some(i) = now {
        b.ledgers[i].code = "IA_EL027".into();
    }
    nil(&mut b, &["payouts"]);
    assert!(!raises(&b, "gratuity-soon"));
    say(&mut b, &[("t.payouts.one.0", "40000000")]);
    assert!(raises(&b, "gratuity-soon"));

    // Lives are told by class, and the straight-line charge on one cost stays the same.
    let mut b = books("npo", true);
    say(&mut b, &[("note.policies", "Depreciation is charged by the straight line method over the useful lives that the management expects.")]);
    assert!(raises(&b, "lives-told"));
    nil(&mut b, &["ppe"]);
    say(&mut b, &[("t.ppe.gross0.TR_AS103", "210000000"), ("t.ppe.charge1.TR_AS103", "4952000"), ("t.ppe.charge2.TR_AS103", "5471000")]);
    assert!(raises(&b, "charge-same"));
    say(&mut b, &[("t.ppe.charge2.TR_AS103", "4952000"), ("note.policies", "Depreciation is charged by the straight line method: buildings 42 years.")]);
    assert!(!raises(&b, "charge-same") && !raises(&b, "lives-told"));
}
