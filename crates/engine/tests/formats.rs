//! The formats outside Ind AS, against the answer keys of the invented trial balances in `tests/data/formats`.
use finstruct_engine::{build, checks, facts, tb, Books, Entry, EntryLine, Format, Ledger, Master, Pack, Unit};
use std::collections::BTreeMap;

const PLAIN: [(Format, &str); 6] = [(Format::Llp, "llp"), (Format::Prop, "prop"), (Format::Part, "part"), (Format::Aop, "aop"), (Format::Npo, "npo"), (Format::Div1, "div1")];

fn file(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/../../tests/data/formats/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn books(format: Format, name: &str) -> Books {
    let t = tb::read(&file(name), name).unwrap();
    let ledgers = t
        .rows
        .into_iter()
        .enumerate()
        .map(|(i, r)| Ledger { id: i as i64 + 1, name: r.name, code: r.code.unwrap(), category: None, flow: None, cy: r.cy, py: r.py, moves: Default::default() })
        .collect();
    Books {
        company: "Test".into(),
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

fn sound(b: &Books, p: &Pack, what: &str) {
    for c in checks::run(b, p) {
        assert!(c.ok, "{what}: {} {}", c.label, c.result);
    }
}

/// The keys are in whole rupees: this year, last year.
#[test]
fn every_format_matches_its_answer_key() {
    type Key = (&'static str, [i64; 2]);
    let keys: [(&str, &[Key]); 6] = [
        (
            "llp",
            &[
                ("bs.assets", [85_990_000, 70_540_000]),
                ("bs.equity", [56_790_000, 41_040_000]),
                ("sales", [79_000_000, 70_800_000]),
                ("pl.income", [79_700_000, 71_350_000]),
                ("pl.pbt", [19_050_000, 15_990_000]),
                ("tax", [4_100_000, 3_350_000]),
                ("pl.pat", [14_950_000, 12_640_000]),
                ("wear", [3_000_000, 2_900_000]),
            ],
        ),
        (
            "prop",
            &[
                ("bs.assets", [24_255_000, 22_800_000]),
                ("bs.equity", [5_235_000, 3_850_000]),
                ("sales", [60_000_000, 54_000_000]),
                ("pl.income", [61_460_000, 55_340_000]),
                ("pl.pbt", [3_885_000, 3_930_000]),
                ("tax", [0, 0]),
                ("pl.pat", [3_885_000, 3_930_000]),
                ("wear", [700_000, 600_000]),
            ],
        ),
        (
            "part",
            &[
                ("bs.assets", [104_220_000, 90_800_000]),
                ("bs.equity", [49_070_000, 37_400_000]),
                ("sales", [255_000_000, 230_000_000]),
                ("pl.income", [257_200_000, 231_850_000]),
                ("pl.pbt", [11_820_000, 11_000_000]),
                ("tax", [3_550_000, 3_300_000]),
                ("pl.pat", [8_270_000, 7_700_000]),
                ("wear", [2_100_000, 1_900_000]),
            ],
        ),
        (
            "aop",
            &[
                ("bs.assets", [35_790_000, 31_800_000]),
                ("bs.equity", [24_840_000, 20_630_000]),
                ("sales", [20_600_000, 18_750_000]),
                ("pl.income", [23_000_000, 20_820_000]),
                ("pl.pbt", [4_360_000, 4_145_000]),
                ("tax", [150_000, 120_000]),
                ("pl.pat", [4_210_000, 4_025_000]),
                ("wear", [800_000, 750_000]),
            ],
        ),
        (
            "npo",
            &[
                ("bs.assets", [90_950_000, 89_370_000]),
                ("bs.equity", [70_050_000, 68_170_000]),
                ("pl.income", [41_250_000, 35_420_000]),
                ("tax", [0, 0]),
                ("pl.pat", [880_000, -1_030_000]),
                ("wear", [1_600_000, 1_450_000]),
                ("cf.close", [5_750_000, 0]),
                ("cf.open", [6_930_000, 0]),
            ],
        ),
        (
            "div1",
            &[
                ("bs.assets", [276_700_000, 307_400_000]),
                ("bs.equity", [-37_800_000, -11_300_000]),
                ("sales", [243_000_000, 268_500_000]),
                ("pl.income", [243_900_000, 269_200_000]),
                ("pl.pbt", [-26_500_000, -1_150_000]),
                ("tax", [0, 0]),
                ("pl.pat", [-26_500_000, -1_150_000]),
                ("wear", [12_200_000, 12_700_000]),
            ],
        ),
    ];
    let mut figures = 0;
    for ((format, id), (same, key)) in PLAIN.into_iter().zip(keys) {
        assert_eq!(id, same);
        let b = books(format, &format!("{id}_two_years.csv"));
        assert!(b.ledgers.iter().all(|l| Master::of(format).get(&l.code).is_some()), "{id}: every code is in its own format");
        let p = build(&b);
        sound(&b, &p, id);
        let headed = |h: &str, y: usize| -> i64 { p.pl.lines.iter().filter(|l| l.label.starts_with(h)).filter_map(|l| [l.cy, l.py][y]).sum() };
        for (k, want) in key {
            for (y, want) in want.iter().enumerate() {
                let got = match *k {
                    "sales" => headed("Revenue from operations", y),
                    "tax" => headed("Tax expense", y),
                    "wear" => headed("Depreciation", y),
                    k if k.starts_with("cf.") && y == 1 => continue,
                    // One result only where there is no tax line.
                    "pl.pbt" if !p.values.contains_key(*k) => p.values["pl.pat"][y].unwrap(),
                    k => p.values[k][y].unwrap(),
                };
                assert_eq!(got, want * 100, "{id} {k}, year {y}");
                figures += 1;
            }
        }
        assert_eq!(p.values["bs.assets"], p.values["bs.el"], "{id}");
        // Notes are numbered in the order of the statements.
        let order: Vec<u32> = p.bs.lines.iter().chain(&p.pl.lines).filter_map(|l| l.note).collect();
        assert!(order.is_sorted(), "{id}: {order:?}");
        // Every balance is in a note, and every note is on the face.
        for n in p.notes.iter().filter(|n| n.lines.iter().any(|l| l.key.ends_with(".total"))) {
            assert!(p.bs.lines.iter().chain(&p.pl.lines).any(|l| l.note == n.note), "{id}: note {}", n.title);
        }
    }
    println!("{figures} figures match");
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn amount(&mut self) -> i64 {
        (self.next() % 20_000_000_000) as i64 - 10_000_000_000
    }
}

#[test]
fn every_check_holds_on_generated_books_of_every_format() {
    use finstruct_engine::cashflow::choices;
    for (format, id) in PLAIN {
        let codes: Vec<&str> = Master::of(format).lines.iter().filter(|l| l.mappable()).map(|l| l.code.as_str()).collect();
        for seed in 1..=400u64 {
            let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            let mut ledgers: Vec<Ledger> = Vec::new();
            for c in &codes {
                if r.next() % 100 < [5, 30, 100][(seed % 3) as usize] {
                    let lines = choices(Master::find(c).unwrap());
                    let flow = (!lines.is_empty() && r.next().is_multiple_of(4)).then(|| lines[(r.next() % lines.len() as u64) as usize].0.to_string());
                    let no = ledgers.len();
                    ledgers.push(Ledger {
                        id: no as i64 + 1,
                        name: format!("L{no}"),
                        code: c.to_string(),
                        category: None,
                        flow,
                        cy: r.amount(),
                        py: r.amount(),
                        moves: Default::default(),
                    });
                }
            }
            let [cy, py] = ledgers.iter().fold([0, 0], |a, l| [a[0] - l.cy, a[1] - l.py]);
            let last = codes[(r.next() % codes.len() as u64) as usize];
            ledgers.push(Ledger { id: 9999, name: "Balancing".into(), code: last.into(), category: None, flow: None, cy, py, moves: Default::default() });
            let mut b = books(format, &format!("{id}_two_years.csv"));
            b.ledgers = ledgers;
            let (x, y) = (r.amount(), r.amount());
            let mut side = |cy, py| EntryLine { name: "x".into(), code: codes[(r.next() % codes.len() as u64) as usize].into(), cy, py };
            b.entries = vec![Entry { no: 1, narration: "random".into(), lines: vec![side(x, y), side(-x, -y)] }];
            let p = build(&b);
            for c in checks::run(&b, &p).into_iter().filter(|c| c.id != "unit") {
                assert!(c.ok, "{id} seed {seed}: {} {}", c.label, c.result);
            }
            for s in p.sheets() {
                for l in s.lines.iter().filter(|l| l.cy.is_some() && ["bs", "pl"].contains(&s.id.as_str())) {
                    assert_eq!(finstruct_engine::behind(&b, &p, l).iter().map(|x| x.cy).sum::<i64>(), l.cy.unwrap(), "{id} {}", l.key);
                }
            }
        }
    }
}

#[test]
fn a_trial_balance_that_does_not_tally_is_refused() {
    for (name, out) in [("llp_small_does_not_tally.xlsx", "73,70,000"), ("llp_big_does_not_tally.xlsx", "1,68,00,000")] {
        let e = tb::read_within(&file(name), name, tb::USUAL_TOLERANCE).unwrap_err().join("; ");
        assert!(e.contains(out), "{name}: {e}");
    }
}

#[test]
fn a_missing_last_year_is_asked_for_and_never_taken_as_nil() {
    let mut b = books(Format::Llp, "llp_two_years.csv");
    let open = |b: &Books| facts::asks(b, &build(b)).into_iter().filter(|a| a.open()).map(|a| a.key).collect::<Vec<_>>();
    assert!(!open(&b).contains(&"py.none".to_string()));
    b.ledgers.iter_mut().for_each(|l| l.py = 0);
    assert!(open(&b).contains(&"py.none".to_string()));
    // Only companies are asked for shares.
    assert!(!open(&b).iter().any(|k| k.starts_with("eps.")));
}

#[test]
fn a_small_entity_may_leave_out_the_cash_flow_with_a_reason() {
    for (format, name, may) in [(Format::Llp, "formats/llp_two_years.csv", true), (Format::Div2, "meridian.csv", false)] {
        let mut b = books(format, &format!("../{name}"));
        b.facts.insert("cf.omit".into(), "Below the limits of AS 3".into());
        let asked = facts::asks(&b, &build(&b)).iter().any(|a| a.key.starts_with("py:cf."));
        assert_eq!(asked, !may);
    }
}

/// The cash book of the trust in the answer key: it opens at 69,30,000 and must close at 57,50,000.
#[test]
fn receipts_and_payments_close_at_the_cash_in_the_books() {
    let mut b = books(Format::Npo, "npo_two_years.csv");
    let table = |b: &Books| build(b).notes.iter().flat_map(|n| &n.tables).find(|t| t.id == "receipts").cloned().unwrap();
    assert!(table(&b).open(), "nothing entered yet, so it does not come to the closing cash");
    b.facts.insert("t.receipts.TR_RP002.0".into(), (30_000_000 * 100i64).to_string());
    b.facts.insert("t.receipts.TR_RP009.0".into(), (31_180_000 * 100i64).to_string());
    b.facts.insert("t.receipts.TR_RP001.1".into(), (6_930_000 * 100i64).to_string());
    let t = table(&b);
    assert!(!t.open(), "{:?}", t.problem);
    b.facts.insert("t.receipts.TR_RP009.0".into(), (31_190_000 * 100i64).to_string());
    assert!(table(&b).problem.is_some_and(|p| p.contains("does not come to the closing cash")));
}

#[test]
fn partners_accounts_come_to_the_balance_sheet() {
    let mut b = books(Format::Part, "part_two_years.csv");
    let table = |b: &Books| build(b).notes.iter().flat_map(|n| &n.tables).find(|t| t.id == "partners").cloned().unwrap();
    assert!(table(&b).open());
    let p = build(&b);
    let owed: i64 = p.notes.iter().filter(|n| n.title.starts_with("Partners' c")).map(|n| p.cy(&format!("{}.total", n.id))).sum();
    b.facts.insert("list.partners".into(), format!("A|{owed}|0|0|0|500|500\nB|0|0|0|0|0|0"));
    assert!(!table(&b).open(), "{:?}", table(&b).problem);
    b.facts.insert("list.partners".into(), format!("A|{owed}|0|0|0|5000000|0"));
    assert!(table(&b).problem.is_some());
}
