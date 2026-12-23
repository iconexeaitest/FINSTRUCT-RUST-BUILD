//! The user's own trial balance, unedited: its account class, mapping key and standard place almost every ledger.
use finstruct_agents::{map_ledgers, Item, Knowledge, AGREED};
use finstruct_engine::{tb, Master};

#[test]
fn the_columns_of_the_file_place_its_ledgers() {
    let bytes = std::fs::read(format!("{}/../../tests/files/users/TB.xlsx", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let t = tb::read(&bytes, "TB.xlsx").unwrap();
    let items: Vec<Item> = t
        .rows
        .iter()
        .enumerate()
        .map(|(i, r)| Item { id: i as i64, name: r.name.clone(), group: r.group.clone(), file_code: None, cy: r.cy, py: r.py, hint: r.hint.clone() })
        .collect();
    let run = map_ledgers(&items, &Knowledge::default());
    let held: Vec<_> = t.rows.iter().zip(&run.proposals).filter(|(_, p)| p.hold.is_some() || p.score < AGREED).map(|(r, _)| r.name.as_str()).collect();
    assert!(held.len() <= 4, "{} of {} are left to a person: {held:#?}", held.len(), items.len());
    let code = |name: &str| run.proposals[items.iter().position(|i| i.name.starts_with(name)).unwrap()].code.clone().unwrap_or_default();
    for (name, want) in [
        ("Accum. Dep. — Plant", "IA_AS008"),
        ("Accum. Dep. — ROU", "IA_AS010"),
        ("Allowance for ECL", "IA_AS045"),
        ("Bank Balances", "IA_AS047"),
        ("OCI — Revaluation Gain", "IA_OC003"),
        ("OCI — Deferred Tax Credit", "IA_OC005"),
        ("Provision for Leave", "IA_EL048"),
        ("Allowance for Inventory", "IA_AS037"),
    ] {
        assert_eq!(code(name), want, "{name}: {}", Master::div2().get(want).unwrap().label());
    }
}
