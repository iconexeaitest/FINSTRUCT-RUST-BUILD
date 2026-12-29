//! The sample clients: synthetic figures that anybody can try the program with.
//!
//! Their trial balances are kept at once, not held back for a person to accept. Every head stays a proposal until a
//! person confirms it, as for any other client.

use crate::actions::{run_agents, User};
use crate::db::{self, audit, now};
use crate::model::{self, dberr, Res};
use crate::{intake, prepare};
use finstruct_engine::tb;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;

struct Sample {
    name: &'static str,
    entity: &'static str,
    division: &'static str,
    unit: &'static str,
    file: &'static str,
    data: &'static [u8],
}
macro_rules! sample {
    ($name:literal, $entity:literal, $division:literal, $unit:literal, $file:literal) => {
        Sample { name: concat!($name, " (sample)"), entity: $entity, division: $division, unit: $unit, file: $file, data: include_bytes!(concat!("../../../tests/", $file)) }
    };
}
/// One for each kind of client on H1. The first is the one that an own office is offered.
const SAMPLES: [Sample; 7] = [
    sample!("Meridian Home Appliances Limited", "COMPANY", "II", "lakh", "data/meridian.csv"),
    sample!("Tungabhadra Agro Foods Private Limited", "COMPANY", "I", "lakh", "files/v4/company_as.xlsx"),
    sample!("Indiranagar Design Studio LLP", "LLP", "", "thousand", "files/v4/llp.xlsx"),
    sample!("Malhotra Hardware Stores", "PARTNERSHIP", "", "rupee", "files/v4/partnership.xlsx"),
    sample!("Fernandes Marine Supplies", "PROPRIETORSHIP", "", "rupee", "files/v4/proprietorship.xlsx"),
    sample!("Palmgrove Apartment Owners Association", "AOP_BOI", "", "rupee", "files/v4/aop.xlsx"),
    sample!("Shantivan Hospital Trust", "TRUST", "", "lakh", "files/v4/trust.xlsx"),
];
const SEEN: &str = "samples_there";

/// Puts the sample company in place and returns its year. A year that lost its figures gets them again.
pub fn first(c: &Connection, u: &User) -> Res<i64> {
    put(c, u, &SAMPLES[0], true)?.ok_or_else(|| "The sample company has no year. Open one on C1, or erase the client and try again".into())
}

/// Every sample, asked for by a person.
pub fn all(c: &Connection, u: &User) -> Res<i64> {
    for s in &SAMPLES[1..] {
        put(c, u, s, true)?;
    }
    first(c, u)
}

/// The practice office starts with every sample. A client that somebody erased there does not come back by itself.
pub fn practice(c: &mut Connection) -> Res<()> {
    let fresh = db::setting(c, SEEN).is_empty();
    let u: User = c.query_row("SELECT name,role FROM users WHERE role='preparer'", [], |r| Ok(User { name: r.get(0)?, role: r.get(1)? })).map_err(dberr)?;
    let tx = c.transaction().map_err(dberr)?;
    for s in &SAMPLES {
        put(&tx, &u, s, fresh)?;
    }
    db::set_setting(&tx, SEEN, "yes").map_err(dberr)?;
    tx.commit().map_err(dberr)
}

fn put(c: &Connection, u: &User, s: &Sample, add: bool) -> Res<Option<i64>> {
    let client: Option<i64> = c.query_row("SELECT id FROM clients WHERE name=?1", [s.name], |r| r.get(0)).optional().map_err(dberr)?;
    let year = match client {
        Some(id) => {
            let (year, empty): (i64, bool) = match c
                .query_row("SELECT id,NOT EXISTS(SELECT 1 FROM ledgers l WHERE l.year=years.id) AND locked_by IS NULL FROM years WHERE client=?1 AND year_end=2026", [id], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
                .optional()
                .map_err(dberr)?
            {
                Some(y) => y,
                None => return Ok(None),
            };
            if !empty {
                return Ok(Some(year));
            }
            year
        }
        None if !add => return Ok(None),
        None => {
            c.execute("INSERT INTO clients(name,entity,division,sample,changed) VALUES(?1,?2,?3,1,?4)", params![s.name, s.entity, s.division, now()]).map_err(dberr)?;
            let client = c.last_insert_rowid();
            let format = model::format(&Value::Null, model::category(s.entity, s.division), 2026)?;
            c.execute("INSERT INTO years(client,year_end,unit,format,changed) VALUES(?1,2026,?2,?3,?4)", params![client, s.unit, format, now()]).map_err(dberr)?;
            let year = c.last_insert_rowid();
            audit(c, &u.name, Some(year), "Year opened", "Sample client with synthetic figures").map_err(dberr)?;
            year
        }
    };
    let id = model::load(c, year)?.client.id;
    let data = intake::whole(s.data.to_vec(), s.file)?;
    let (layout, _) = intake::layout(c, id, &data, s.file, &Value::Null)?;
    let mut t = tb::read_as(&data, s.file, &layout, 0).map_err(|e| e.join(". "))?;
    // Without its codes, so that the agents do the work.
    t.rows.iter_mut().for_each(|r| r.code = None);
    t.columns.retain(|c| c.0 != "Code in the file");
    intake::accept(c, year, "Sample file", &mut t)?;
    audit(c, &u.name, Some(year), "Trial balance accepted", &format!("Sample file. {} ledgers, synthetic", t.rows.len())).map_err(dberr)?;
    run_agents(c, u, year)?;
    prepare::by_itself(c, &u.name, year)?;
    Ok(Some(year))
}
