//! Generated books: whatever sums to zero must balance, and the cash flow must equal the movement in cash.
use finstruct_engine::{build, cashflow, checks, Books, Category, Entry, EntryLine, Ledger, Master, RowKind, Unit};
use std::collections::{BTreeMap, HashSet};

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

fn random(seed: u64, share: u64) -> Books {
    let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let codes: Vec<&str> = Master::div2().lines.iter().filter(|l| l.mappable()).map(|l| l.code.as_str()).collect();
    let cats = [Category::Operating, Category::Investing, Category::Financing];
    let mut ledgers = Vec::new();
    for c in &codes {
        for _ in 0..=r.next() % 2 {
            if r.next() % 100 < share {
                let category = (c.starts_with("IA_PL") && r.next().is_multiple_of(5)).then(|| cats[(r.next() % 3) as usize]);
                // One ledger in four gets another cash flow class than its head gives.
                let lines = cashflow::choices(Master::div2().get(c).unwrap());
                let flow = (!lines.is_empty() && r.next().is_multiple_of(4)).then(|| lines[(r.next() % lines.len() as u64) as usize].0.to_string());
                ledgers.push(Ledger {
                    id: ledgers.len() as i64 + 1,
                    name: format!("L{}", ledgers.len()),
                    code: c.to_string(),
                    category,
                    flow,
                    cy: r.amount(),
                    py: r.amount(),
                    moves: Default::default(),
                });
            }
        }
    }
    let total = ledgers.iter().fold((0, 0), |a, l| (a.0 + l.cy, a.1 + l.py));
    ledgers.push(Ledger {
        id: ledgers.len() as i64 + 1,
        name: "Balancing".into(),
        code: codes[(r.next() % codes.len() as u64) as usize].into(),
        category: None,
        flow: None,
        cy: -total.0,
        py: -total.1,
        moves: Default::default(),
    });
    let (a, b) = (r.amount(), r.amount());
    let mut pick = |cy, py| EntryLine { name: "x".into(), code: codes[(r.next() % codes.len() as u64) as usize].into(), cy, py };
    let mut lines = vec![pick(a, b), pick(-a, -b)];
    // And one line on a ledger that is there.
    (lines[0].name, lines[0].code) = (ledgers[0].name.clone(), ledgers[0].code.clone());
    let entries = vec![Entry { no: 1, narration: "random".into(), lines }];
    Books {
        company: "R".into(),
        format: Default::default(),
        year_end: 2026,
        unit: Unit::Rupee,
        ledgers,
        entries,
        reclass: vec![],
        facts: BTreeMap::new(),
        tolerance: 0,
        look: Default::default(),
        group: None,
        signer: Default::default(),
        moves_note: String::new(),
    }
}

#[test]
fn every_check_holds_on_two_thousand_generated_books() {
    for seed in 1..=2000 {
        let b = random(seed, [3, 15, 50, 100][(seed % 4) as usize]);
        let p = build(&b);
        for c in checks::run(&b, &p) {
            assert!(c.ok, "seed {seed}: {} {}", c.label, c.result);
        }
        // A trial balance out by a rupee or two is carried openly: every check knows the exact difference.
        if seed % 4 == 0 && !b.ledgers.is_empty() {
            let mut out = b.clone();
            let at = (seed as usize) % out.ledgers.len();
            (out.ledgers[at].cy, out.ledgers[at].py, out.tolerance) = (out.ledgers[at].cy + 150, out.ledgers[at].py - 70, 200);
            let q = build(&out);
            for c in checks::run(&out, &q) {
                assert!(c.ok, "seed {seed}, out by 1.50: {} {}", c.label, c.result);
            }
            out.tolerance = 0;
            assert!(checks::run(&out, &q).iter().any(|c| !c.ok));
        }
        // The ledgers behind each line of the cash flow add up to it.
        for l in p.cfs.lines.iter().filter(|l| l.kind == RowKind::Line) {
            let sum: i64 = finstruct_engine::cash_behind(&b, &p, l).iter().map(|x| x.1).sum();
            assert_eq!(Some(sum), l.cy, "seed {seed} {}", l.key);
        }
        for t in checks::ties(&b, &p) {
            assert_eq!(t.here[0], t.there[0], "seed {seed} {}", t.what);
        }
        for n in p.notes.iter().filter(|n| n.lines.last().unwrap().kind == RowKind::Total) {
            let sum: i64 = n.lines.iter().filter(|l| l.kind == RowKind::Line).filter_map(|l| l.cy).sum();
            assert_eq!(sum, n.lines.last().unwrap().cy.unwrap(), "seed {seed} {}", n.title);
        }
        // Each Division II heading is the sum of where Ind AS 118 puts it, in both years.
        let (mut cy, mut py) = (0, 0);
        for l in &p.recon.lines {
            match l.kind {
                RowKind::Group => (cy, py) = (0, 0),
                RowKind::Line => (cy, py) = (cy + l.cy.unwrap(), py + l.py.unwrap()),
                _ => assert_eq!((l.cy, l.py), (Some(cy), Some(py)), "seed {seed} {}", l.key),
            }
        }
        let keys: Vec<_> = p.sheets().flat_map(|s| &s.lines).map(|l| &l.key).collect();
        assert_eq!(keys.iter().collect::<HashSet<_>>().len(), keys.len(), "seed {seed}: a line key is used twice");
    }
}

#[test]
fn an_empty_year_builds() {
    let b = Books {
        company: "E".into(),
        format: Default::default(),
        year_end: 2026,
        unit: Unit::Rupee,
        ledgers: vec![],
        entries: vec![],
        reclass: vec![],
        facts: BTreeMap::new(),
        tolerance: 0,
        look: Default::default(),
        group: None,
        signer: Default::default(),
        moves_note: String::new(),
    };
    assert_eq!(build(&b).cy("bs.assets"), 0);
}
