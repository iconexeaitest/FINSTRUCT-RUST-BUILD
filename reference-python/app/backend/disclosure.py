"""Disclosure checklist: every note and disclosure the entity's master expects, in master order, each marked
present / blank / not applicable / needs input. Read-only; it reads the mappings and facts as they stand.

Items beyond the master's notes are the Schedule III additional regulatory information named in
rules.json `schedule_iii.amendment_2021`, and nothing else. Each is answered as a fact (disc_*): "nothing_to_report"
or "disclosed". An unanswered one is "needs input"; the rule's effective date decides "not applicable" for earlier years.
"""
import datetime as _dt

from . import applicability, db, masters_loader, rules_loader
from .harness import tool
from .intake import _eng_or_403

PRESENT = "present"
BLANK = "blank – unmapped"
NOT_APPLICABLE = "not applicable"
NEEDS_INPUT = "needs input"
STATUSES = (PRESENT, BLANK, NOT_APPLICABLE, NEEDS_INPUT)

SCHEDULE_III_RULE = "schedule_iii.amendment_2021"
SCHEDULE_III_ITEMS = ("disc_title_deeds", "disc_ageing_receivables", "disc_ageing_payables", "disc_ageing_cwip", "disc_ageing_intangibles",
                      "disc_ratios", "disc_loans_related", "disc_promoter_shareholding", "disc_undisclosed_income", "disc_csr",
                      "disc_benami", "disc_crypto", "disc_msme_45day")
# the common items a reader may expect but rules.json does not list, so the checklist leaves them out
NOT_IN_RULES = ("Relationship with struck-off companies", "Wilful defaulter declaration")

_STMT_RANK = {"BS": 0, "PL": 1, "OCI": 2}


def _master_notes(fmt):
    lines = masters_loader.master_lines(fmt)
    notes = {}
    for ln in lines:
        if ln.get("note") is None or ln["statement"] not in _STMT_RANK:
            continue
        n = notes.setdefault((ln["statement"], ln["note"]), {"no": ln["note"], "statement": ln["statement"], "headings": [], "codes": set(),
                                                             "order": ln.get("order") or 0, "derived": False})
        if ln["heading"] not in n["headings"]:
            n["headings"].append(ln["heading"])
        n["codes"].add(ln["code"])
        n["order"] = min(n["order"], ln.get("order") or 0)
        if ln["statement"] == "BS" and ln.get("cf_class") == "PROFIT":
            n["derived"] = True
    return sorted(notes.values(), key=lambda n: (_STMT_RANK[n["statement"]], n["order"], n["no"]))


def _decision(decisions, name):
    return next((d for d in decisions if d["name"] == name), None)


@tool("disclosure.checklist", "read", "Every note and disclosure the entity's master expects, each marked present, blank, not applicable or needs input")
def checklist(eng_id: int, actor=None):
    e = _eng_or_403(eng_id, actor)
    fmt = masters_loader.format_for_engagement(e["entity_type"], e["division"])
    master = masters_loader.load_master(fmt)
    facts = applicability.get_facts(eng_id)
    decisions = applicability.decide(e, facts)

    lines = {ln["code"]: ln for ln in master["lines"]}
    mapped = {}
    profit_seen = False
    for t in db.q("SELECT t.final_closing, m.code FROM tb_line t JOIN mapping m ON m.tb_line_id=t.id "
                  "WHERE t.eng_id=? AND m.status='confirmed' AND m.code IS NOT NULL", (eng_id,)):
        ln = lines.get(t["code"])
        if ln is None:
            continue
        nonzero = abs(float(t["final_closing"] or 0)) > 1e-9
        mapped.setdefault(t["code"], []).append(nonzero)
        if ln["statement"] == "PL" and nonzero:
            profit_seen = True

    rows = []

    def add(kind, ref, title, status, detail="", rule=None, **extra):
        rows.append({"order": len(rows) + 1, "kind": kind, "ref": ref, "title": title, "status": status, "detail": detail, "rule": rule, **extra})

    # the numbers the generated statements give their notes (sequential, so not the master's); keyed by heading
    generated = {}
    for r in db.q("SELECT code, title FROM note WHERE eng_id=? ORDER BY id", (eng_id,)):
        for h in (r["title"] or "").split(" / "):
            generated.setdefault(h, int(r["code"]) if str(r["code"]).isdigit() else r["code"])
    for n in _master_notes(fmt):
        title = " / ".join(n["headings"])
        gen = next((generated[h] for h in n["headings"] if h in generated), None)
        if gen is not None:
            add_note = lambda status, detail: add("note", gen, title, status, detail, master_note=n["no"])  # noqa: E731
        else:
            add_note = lambda status, detail: add("note", "", title, status, detail + (  # noqa: E731
                "; not in the generated statements" if generated else "; statements not generated yet"), master_note=n["no"])
        has_values = any(any(mapped.get(c, [])) for c in n["codes"])
        any_mapped = any(mapped.get(c) for c in n["codes"])
        if has_values or (n["derived"] and profit_seen):
            add_note(PRESENT, "Ledgers with balances are mapped to this note" if has_values else "Carries the year's profit")
        elif any_mapped:
            add_note(BLANK, "Ledgers are mapped but every balance is nil")
        else:
            add_note(BLANK, "No confirmed ledger is mapped to any line of this note")

    if "CF" in master.get("statements", []):
        d = _decision(decisions, "cash_flow_required")
        has_cf = bool(db.q1("SELECT 1 x FROM fs_line WHERE eng_id=? AND statement='CF'", (eng_id,)))
        rule = d["rule"] if d else None
        if d is None or d["result"] is None:
            add("statement", "CF", "Cash flow statement", NEEDS_INPUT, (d or {}).get("why", "Cash flow decision not available"), rule)
        elif d["result"] is False:
            add("statement", "CF", "Cash flow statement", NOT_APPLICABLE, d["why"], rule)
        elif has_cf:
            add("statement", "CF", "Cash flow statement", PRESENT, "Generated from the two balance sheets", rule)
        else:
            add("statement", "CF", "Cash flow statement", NEEDS_INPUT, "Required, and not generated: supply the prior-year column and generate the statements", rule)

    if e["entity_type"] in ("COMPANY", "SECTION8"):
        rule = rules_loader.rule(SCHEDULE_III_RULE)
        fy_start = _dt.date(int(e["fy"][:4]), 4, 1).isoformat()
        before = bool(rule.get("effective_from")) and fy_start < rule["effective_from"]
        for key in SCHEDULE_III_ITEMS:
            label = applicability.DEFS[key][1]
            if before:
                add("schedule_iii", key, label, NOT_APPLICABLE, f"Applies to years commencing on or after {rule['effective_from']}", SCHEDULE_III_RULE)
                continue
            f = facts.get(key)
            if f is None:
                add("schedule_iii", key, label, NEEDS_INPUT, "Not yet answered: record whether there is anything to disclose, with evidence", SCHEDULE_III_RULE)
            elif f["value"] == "nothing_to_report":
                add("schedule_iii", key, label, NOT_APPLICABLE, f"Nothing to report. Evidence: {f.get('evidence') or ''}".strip(), SCHEDULE_III_RULE)
            else:
                add("schedule_iii", key, label, PRESENT, f"Disclosure recorded. Evidence: {f.get('evidence') or ''}".strip(), SCHEDULE_III_RULE)

    counts = {s: sum(1 for r in rows if r["status"] == s) for s in STATUSES}
    counts["total"] = len(rows)
    return {"format": fmt, "counts": counts, "rows": rows,
            "left_out": [{"item": x, "reason": "Not listed in rules.json, so not checked here"} for x in NOT_IN_RULES]
            if e["entity_type"] in ("COMPANY", "SECTION8") else []}
