//! After the person gate: the disclosure agent and the verifier.
use crate::{step, Step};
use finstruct_engine::{cashflow, checks, facts, Books, Pack};

/// What the workbook found when it was recalculated: cells compared, and cells that differ.
pub type Recalculated = Result<(usize, Vec<String>), String>;

pub fn finish(books: &Books, pack: &Pack, workbook: &Recalculated) -> Vec<Step> {
    let mut out = Vec::new();
    let asks = facts::asks(books, pack);
    let tables: Vec<_> = pack.notes.iter().flat_map(|n| &n.tables).filter(|t| t.left_out.is_none()).collect();
    let needed = asks.iter().filter(|a| !a.optional).count();
    let open = facts::still_open(&asks, pack).len();
    let wrong = asks.iter().filter(|a| a.problem.is_some()).count() + tables.iter().filter(|t| t.problem.is_some()).count();
    out.push(step(
        "Disclosure agent",
        "List what a trial balance cannot answer",
        format!("{needed} facts and {} note tables, {open} still open{}", tables.len(), if wrong > 0 { format!(", {wrong} do not agree with the books") } else { String::new() }),
        if open + wrong > 0 { "waiting" } else { "done" },
    ));
    let mut classes = [0usize; 4];
    let mut chosen = 0;
    for l in &books.ledgers {
        if let Some(f) = cashflow::flow_in(books, l) {
            classes[match f.class {
                "operating" => 0,
                "investing" => 1,
                "financing" => 2,
                _ => 3,
            }] += 1;
            chosen += usize::from(l.flow.is_some());
        }
    }
    let [op, inv, fin, none] = classes;
    out.push(step(
        "Knowledge agent",
        "Put each ledger under operating, investing or financing",
        format!("{op} operating, {inv} investing, {fin} financing, {none} cash or non-cash{}", if chosen > 0 { format!(". {chosen} chosen by a person") } else { String::new() }),
        "done",
    ));
    let side = books.wrong_side().len();
    out.push(step(
        "Guardrail agent",
        "Look for balances on the wrong side of their head",
        if side == 0 { "None left".into() } else { format!("{side} need a reclassification or a reason") },
        if side == 0 { "done" } else { "waiting" },
    ));
    let run = checks::run(books, pack);
    let failed: Vec<&str> = run.iter().filter(|c| !c.ok).map(|c| c.label.as_str()).collect();
    out.push(step(
        "Verifier agent",
        "Add up the books a second way and tie out",
        if failed.is_empty() { format!("All {} checks agree", run.len()) } else { format!("Does not agree: {}", failed.join(", ")) },
        if failed.is_empty() { "done" } else { "problem" },
    ));
    out.push(match workbook {
        Ok((n, d)) if d.is_empty() => step("Verifier agent", "Recalculate the Excel file and compare every figure", format!("{n} cells compared, none differ"), "done"),
        Ok((n, d)) => step(
            "Verifier agent",
            "Recalculate the Excel file and compare every figure",
            format!("{} of {n} cells differ: {}", d.len(), d.iter().take(3).cloned().collect::<Vec<_>>().join("; ")),
            "problem",
        ),
        Err(e) => step("Verifier agent", "Recalculate the Excel file and compare every figure", e.clone(), "problem"),
    });
    out
}
