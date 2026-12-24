//! The swarm on the formats outside Ind AS, marked against the codes in the invented trial balances.
use finstruct_agents::{map_ledgers, opposite, Item, Knowledge, AGREED};
use finstruct_engine::{tb, Format, Master};

const PLAIN: [(Format, &str); 6] = [(Format::Llp, "llp"), (Format::Prop, "prop"), (Format::Part, "part"), (Format::Aop, "aop"), (Format::Npo, "npo"), (Format::Div1, "div1")];

fn items(name: &str) -> (Vec<Item>, Vec<Option<String>>) {
    let path = format!("{}/../../tests/data/formats/{name}", env!("CARGO_MANIFEST_DIR"));
    let rows = tb::read(&std::fs::read(&path).unwrap(), name).unwrap().rows;
    let codes = rows.iter().map(|r| r.code.clone()).collect();
    (rows.into_iter().enumerate().map(|(i, r)| Item { id: i as i64, name: r.name, group: r.group, file_code: None, cy: r.cy, py: r.py, hint: Default::default() }).collect(), codes)
}

#[test]
fn no_ledger_is_agreed_under_a_wrong_head() {
    let mut agreed_wrong = vec![];
    for (format, id) in PLAIN {
        let (items, codes) = items(&format!("{id}_two_years.csv"));
        let run = map_ledgers(&items, &Knowledge { format, ..Default::default() });
        let (mut right, mut check, mut held) = (0, 0, 0);
        for ((i, code), p) in items.iter().zip(&codes).zip(&run.proposals) {
            let agreed = p.score >= AGREED && p.hold.is_none();
            if p.hold.is_some() {
                held += 1;
                println!("held  {id} {:<58} {code:?} {:?} {:?}", i.name, p.code, p.hold);
            } else if p.code == *code {
                right += 1;
            } else {
                check += 1;
                println!("{} {id} {:<58} {code:?} {:?} {}", if agreed { "WRONG" } else { "check" }, i.name, p.code, p.score);
                // The key keeps this credit balance under receivables; a liability is the head it belongs to.
                let better = i.name == "Members with advance credit balances" && p.code.as_deref() == Some("AO_EL008");
                if agreed && !better {
                    agreed_wrong.push(format!("{id}: {}", i.name));
                }
            }
        }
        println!("== {id}: {right} right, {check} marked to check, {held} held, of {}", items.len());
    }
    assert!(agreed_wrong.is_empty(), "{agreed_wrong:#?}");
}

#[test]
fn the_balancing_figure_is_held_for_a_person() {
    for (format, id) in [(Format::Llp, "llp"), (Format::Prop, "prop"), (Format::Part, "part"), (Format::Div1, "div1")] {
        let (items, _) = items(&format!("{id}_one_year.csv"));
        let run = map_ledgers(&items, &Knowledge { format, ..Default::default() });
        for (i, p) in items.iter().zip(&run.proposals) {
            println!(
                "{id} {:<45} {:<34} {:?} {} {}",
                i.name,
                i.group.as_deref().unwrap_or(""),
                p.code.as_deref().and_then(|c| Master::of(format).get(c)).map(|l| l.label()),
                p.score,
                p.hold.as_deref().unwrap_or("")
            );
            assert_eq!(i.name == "Current Year Loss", p.hold.as_deref().is_some_and(|h| h.contains("balancing figure")), "{}", i.name);
        }
    }
}

#[test]
fn every_head_of_the_crosswalk_exists_in_its_format() {
    for (format, id) in PLAIN {
        let mut n = 0;
        for l in Master::of(format).lines.iter().filter(|l| l.mappable()) {
            if let Some(o) = opposite(format, &l.code) {
                let o = Master::of(format).get(o).unwrap();
                assert!(o.statement == "BS" && o.is_debit() != l.is_debit(), "{id}: {} and {}", l.code, o.code);
                n += 1;
            }
        }
        assert!(n > 0, "{id}");
    }
}

#[test]
fn a_machine_that_burns_diesel_is_an_asset() {
    for (format, asset) in [(Format::Aop, "AO_AS009"), (Format::Div1, "CO_AS004"), (Format::Llp, "LL_AS003")] {
        let k = Knowledge { format, ..Default::default() };
        let item = |id, name: &str, group: Option<&str>, amount| Item {
            id,
            name: name.into(),
            group: group.map(Into::into),
            file_code: None,
            cy: amount,
            py: amount,
            hint: Default::default(),
        };
        let run = map_ledgers(
            &[
                item(1, "Diesel generator", Some("Property, plant and equipment"), 100),
                item(2, "Diesel generator", None, 100),
                item(3, "Diesel for generator", Some("Indirect Expenses"), 100),
                item(4, "Suspense", None, -300),
            ],
            &k,
        );
        let [with, without, fuel, _] = &run.proposals[..] else { panic!("{:?}", run.proposals.len()) };
        for p in [with, without] {
            assert!(p.code.as_deref() == Some(asset) && p.hold.is_none(), "{format:?} {:?} {:?}", p.code, p.hold);
        }
        // The fuel is a cost. The same two words must not carry it to the assets unseen.
        assert!(fuel.hold.is_some() || fuel.code.as_deref().is_some_and(|c| !c.contains("_AS")), "{format:?} {:?} {}", fuel.code, fuel.score);
    }
}
