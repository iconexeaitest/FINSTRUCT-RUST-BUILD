"""Mapping screen tools. Proposing is mapping_engine.py's job (class "propose", agent-callable); every tool in
this file that changes a mapping's status is class "write", so PLAN.md rule 2 (the agent role can never
confirm) is enforced by harness.POLICY alone - no extra check is needed here.

Who confirmed what: every confirmation stores confirmed_by / confirmed_at on the mapping row and writes an
edit_log row; a bulk confirm also writes one summary edit_log row holding the count and the threshold.
"""
import datetime as _dt
import json

from . import db, intake, masters_loader, mapping_engine
from .harness import tool
from .intake import _eng_or_403  # same scope check every eng-scoped tool in this stage uses

MIN_BULK_CONFIDENCE, MAX_BULK_CONFIDENCE = 0.5, 1.0


def _now():
    return _dt.datetime.now().isoformat(timespec="seconds")


def _label(fmt, code):
    if not code:
        return None
    ln = masters_loader.line_by_code(fmt, code)
    return None if not ln else f"{ln['heading']} — {ln['sub_heading']}"


def _rows(eng_id, e):
    fmt = masters_loader.format_for_engagement(e["entity_type"], e["division"])
    idx = mapping_engine._Index(masters_loader.master_lines(fmt))
    tb = db.q("SELECT * FROM tb_line WHERE eng_id=? ORDER BY ledger_name", (eng_id,))
    maps = {m["tb_line_id"]: m for m in db.q("SELECT * FROM mapping WHERE eng_id=?", (eng_id,))}
    out = []
    for t in tb:
        m = maps.get(t["id"])
        code = m["code"] if m else None
        warning = None
        if code:
            w = mapping_engine.warnings_for(idx, code, t["final_closing"], mapping_engine._norm(t["ledger_name"]))
            warning = "; ".join(w) or None
        out.append({"tb_line_id": t["id"], "ledger_name": t["ledger_name"], "group_name": t["group_name"],
                     "amount": t["final_closing"], "code": code,
                     "label": _label(fmt, code) if m else None, "source": m["source"] if m else "none",
                     "confidence": m["confidence"] if m else 0.0, "status": m["status"] if m else "proposed",
                     "warning": warning, "note": m["note"] if m else None,
                     "confirmed_by": m["confirmed_by"] if m else None,
                     "confirmed_at": m["confirmed_at"] if m else None})
    return fmt, out


@tool("mapping.list", "read", "Every ledger with its proposed or confirmed master line")
def mapping_list(eng_id: int, actor=None):
    e = _eng_or_403(eng_id, actor)
    fmt, rows = _rows(eng_id, e)
    lines = [{"code": ln["code"], "heading": ln["heading"], "sub_heading": ln["sub_heading"],
              "normal_balance": ln.get("normal_balance")} for ln in masters_loader.master_lines(fmt) if ln["statement"] not in ("RP", "SOCE")]
    return {"format": fmt, "rows": rows, "lines": lines}


@tool("mapping.propose_all", "propose", "Refresh the proposal for every unconfirmed ledger")
def propose_all(eng_id: int, actor=None):
    _eng_or_403(eng_id, actor)
    out = mapping_engine.propose_for_engagement(eng_id)
    return out


def _log(eng_id, row_id, field, old, new, actor, reason):
    db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) "
         "VALUES (?,?,?,?,?,?,?,?,?,?)", (eng_id, "mapping", row_id, field, old, new, actor, None, reason, _now()))


@tool("mapping.confirm", "write", "Confirm (or override) one ledger's master line - human roles only")
def confirm(eng_id: int, tb_line_id: int, code: str, actor=None):
    e = _eng_or_403(eng_id, actor)
    fmt = masters_loader.format_for_engagement(e["entity_type"], e["division"])
    t = db.q1("SELECT ledger_name, group_name FROM tb_line WHERE id=? AND eng_id=?", (tb_line_id, eng_id))
    if not t:
        raise ValueError("No such ledger on this engagement")
    if not masters_loader.line_by_code(fmt, code):
        raise ValueError(f"{code!r} is not a line in the {fmt} master")
    key = mapping_engine.ledger_identity(t["ledger_name"], t["group_name"])
    now = _now()
    with db.tx():
        existing = db.q1("SELECT id, code, status FROM mapping WHERE eng_id=? AND tb_line_id=?", (eng_id, tb_line_id))
        if existing:
            db.x("UPDATE mapping SET code=?, source='user', confidence=1.0, status='confirmed', note=NULL, "
                 "ledger_key=?, confirmed_by=?, confirmed_at=? WHERE id=?", (code, key, actor, now, existing["id"]))
            mid, old = existing["id"], f"{existing['status']}:{existing['code']}"
        else:
            mid = db.x("INSERT INTO mapping(eng_id, tb_line_id, code, source, confidence, status, ledger_key, "
                       "confirmed_by, confirmed_at) VALUES (?,?,?,'user',1.0,'confirmed',?,?,?)",
                       (eng_id, tb_line_id, code, key, actor, now))
            old = None
        _log(eng_id, mid, "confirm", old, f"confirmed:{code}", actor, f"{t['ledger_name']} confirmed by {actor}")
    return {"ok": True}


@tool("mapping.confirm_all_above", "write", "Confirm every proposal at or above a confidence - human roles only")
def confirm_all_above(eng_id: int, min_confidence: float, actor=None):
    e = _eng_or_403(eng_id, actor)
    try:
        floor = float(min_confidence)
    except (TypeError, ValueError):
        raise ValueError("The confidence must be a number between 0.5 and 1.0") from None
    if not (MIN_BULK_CONFIDENCE <= floor <= MAX_BULK_CONFIDENCE):
        raise ValueError(f"The confidence must be between {MIN_BULK_CONFIDENCE} and {MAX_BULK_CONFIDENCE}; "
                         f"anything lower would confirm guesses in bulk")
    _, rows = _rows(eng_id, e)
    by_line = {r["tb_line_id"]: r for r in rows}
    cands = db.q("SELECT * FROM mapping WHERE eng_id=? AND status='proposed' AND code IS NOT NULL "
                 "AND confidence>=?", (eng_id, floor))
    ids, skipped_warned, skipped_manual = [], 0, 0
    now = _now()
    with db.tx():
        for m in cands:
            if m["source"] in ("manual_review", "model"):
                skipped_manual += 1
                continue
            row = by_line.get(m["tb_line_id"])
            if row is None or row["warning"]:
                skipped_warned += 1
                continue
            db.x("UPDATE mapping SET status='confirmed', confirmed_by=?, confirmed_at=? WHERE id=?",
                 (actor, now, m["id"]))
            ids.append(m["id"])
        summary = {"count": len(ids), "min_confidence": floor, "mapping_ids": ids,
                   "skipped_warned": skipped_warned, "skipped_manual_review": skipped_manual}
        _log(eng_id, 0, "bulk_confirm", None, json.dumps(summary), actor,
             f"Bulk confirm by {actor}: {len(ids)} mapping(s) at or above {floor:.2f}")
    return {"confirmed": len(ids), "min_confidence": floor, "skipped_warned": skipped_warned,
            "skipped_manual_review": skipped_manual}


@tool("mapping.summary", "read", "Confirmed / unconfirmed counts and amounts; whether they block the next step")
def summary(eng_id: int, actor=None):
    e = _eng_or_403(eng_id, actor)
    _, rows = _rows(eng_id, e)
    confirmed = [r for r in rows if r["status"] == "confirmed"]
    unconfirmed = [r for r in rows if r["status"] != "confirmed"]
    low_conf = [r for r in unconfirmed if (r["confidence"] or 0) < 0.85]
    bal = intake.balance_state(eng_id)
    reasons = []
    if bal["diff_status"] == "empty":
        reasons.append("No trial balance is loaded; load one in Intake first.")
    elif bal["diff_status"] == "invalid":
        reasons.append(f"{bal['null_lines']} trial balance line(s) have no amount.")
    elif bal["diff_status"] == "unbalanced":
        reasons.append(f"The trial balance does not balance: debit and credit differ by {bal['diff_text']}.")
    if unconfirmed:
        reasons.append(f"{len(unconfirmed)} ledger(s) are not confirmed yet.")
    return {"total": len(rows), "confirmed": len(confirmed), "unconfirmed": len(unconfirmed),
             "low_confidence": len(low_conf), "warned": sum(1 for r in rows if r["warning"]),
             "mapped_amount": sum(r["amount"] or 0 for r in confirmed),
             "unmapped_amount": sum(r["amount"] or 0 for r in unconfirmed), "blocks_next": bool(reasons),
             "block_reasons": reasons, "tb": bal}
