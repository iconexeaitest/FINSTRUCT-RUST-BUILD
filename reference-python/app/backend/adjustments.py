"""Adjustment entries against the trial balance. The TB is the single point of change: an entry moves a ledger's
adjustment columns and its final closing balance, and every statement is re-generated from the TB. Nothing is
edited on a statement.

An entry is balanced (total debits = total credits, exact to the paisa), has a narration, and each line is a
debit or a credit to one ledger. A line may name an existing ledger (tb_line_id) or a new ledger (ledger_name),
which is added to the TB at nil and waits for confirmation on the Mapping screen.

Re-importing a trial balance replaces the TB lines, so the entries posted against the old lines no longer apply;
`adjust.list` marks them "orphaned" and the user re-posts them.
"""
import datetime as _dt
from decimal import Decimal

from . import db, mapping_engine
from .harness import tool
from .intake import _eng_or_403

MAX_LINES = 50


def _now():
    return _dt.datetime.now().isoformat(timespec="seconds")


def _amt(v, what):
    try:
        d = Decimal(str(v if v not in (None, "") else 0))
        if d.is_finite() and abs(d) > Decimal("1e15"):
            raise ValueError
    except Exception:  # noqa: BLE001
        raise ValueError(f"{what} is not a number") from None
    if not d.is_finite() or d < 0:
        raise ValueError(f"{what} must be zero or a positive number")
    if d != d.quantize(Decimal("0.01")):
        raise ValueError(f"{what} has more than two decimal places")
    return d


def _log(eng_id, row_id, field, old, new, actor, reason):
    db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) "
         "VALUES (?,?,?,?,?,?,?,?,?,?)", (eng_id, "tb_adjustment", row_id, field, old, new, actor, None, reason, _now()))


def _apply(tb_line_id, dr, cr):
    """Move one ledger by dr/cr; final_closing = closing + adjustment debits - adjustment credits (signed: Dr +)."""
    db.x("UPDATE tb_line SET adj_debit=COALESCE(adj_debit,0)+?, adj_credit=COALESCE(adj_credit,0)+?, "
         "final_closing=COALESCE(final_closing,0)+?-? WHERE id=?", (float(dr), float(cr), float(dr), float(cr), tb_line_id))


@tool("adjust.post", "write", "Post a balanced adjustment entry against the trial balance")
def post(eng_id: int, narration: str, lines: list, actor=None):
    _eng_or_403(eng_id, actor)
    narration = (narration or "").strip()
    if len(narration) < 5:
        raise ValueError("Give the entry a narration")
    if not isinstance(lines, list) or len(lines) < 2:
        raise ValueError("An entry needs at least two lines")
    if len(lines) > MAX_LINES:
        raise ValueError(f"An entry may have at most {MAX_LINES} lines")
    parsed, tdr, tcr = [], Decimal(0), Decimal(0)
    for i, ln in enumerate(lines, 1):
        if not isinstance(ln, dict):
            raise ValueError(f"Line {i} is not valid")
        dr, cr = _amt(ln.get("debit"), f"Line {i} debit"), _amt(ln.get("credit"), f"Line {i} credit")
        if (dr > 0) == (cr > 0):
            raise ValueError(f"Line {i} must have either a debit or a credit, not both or neither")
        tid, name = ln.get("tb_line_id"), (ln.get("ledger_name") or "").strip()
        if tid:
            if not db.q1("SELECT 1 x FROM tb_line WHERE id=? AND eng_id=?", (tid, eng_id)):
                raise ValueError(f"Line {i}: no such ledger on this engagement")
        elif not name:
            raise ValueError(f"Line {i}: choose a ledger or name a new one")
        parsed.append((tid, name, dr, cr))
        tdr, tcr = tdr + dr, tcr + cr
    if tdr != tcr:
        raise ValueError(f"The entry does not balance: debits {tdr:,.2f}, credits {tcr:,.2f}")
    with db.tx():
        entry_no = (db.q1("SELECT COALESCE(MAX(entry_no),0)+1 n FROM tb_adjustment WHERE eng_id=?", (eng_id,)) or {"n": 1})["n"]
        new_ledgers = 0
        for tid, name, dr, cr in parsed:
            if not tid:
                ex = db.q1("SELECT id FROM tb_line WHERE eng_id=? AND LOWER(ledger_name)=LOWER(?)", (eng_id, name))
                if ex:
                    tid = ex["id"]
                else:
                    tid = db.x("INSERT INTO tb_line(eng_id, ledger_name, group_name, ledger_key, final_closing) VALUES (?,?,?,?,0)",
                               (eng_id, name, "Adjustment", mapping_engine.ledger_identity(name, "Adjustment")))
                    new_ledgers += 1
            _apply(tid, dr, cr)
            rid = db.x("INSERT INTO tb_adjustment(eng_id, entry_no, tb_line_id, debit, credit, narration, created_by, created) "
                       "VALUES (?,?,?,?,?,?,?,?)", (eng_id, entry_no, tid, float(dr), float(cr), narration, actor, _now()))
            _log(eng_id, rid, "post", None, f"Dr {dr} Cr {cr} ledger {tid}", actor, narration)
    if new_ledgers:
        mapping_engine.propose_for_engagement(eng_id)  # proposals for the new ledgers; the user still confirms
    return {"ok": True, "entry_no": entry_no, "new_ledgers": new_ledgers, "total": float(tdr)}


@tool("adjust.list", "read", "Adjustment entries posted on this engagement")
def list_entries(eng_id: int, actor=None):
    _eng_or_403(eng_id, actor)
    rows = db.q("SELECT a.entry_no, a.id, a.tb_line_id, a.debit, a.credit, a.narration, a.created_by, a.created, "
                "t.ledger_name FROM tb_adjustment a LEFT JOIN tb_line t ON t.id=a.tb_line_id "
                "WHERE a.eng_id=? ORDER BY a.entry_no, a.id", (eng_id,))
    entries = {}
    for r in rows:
        e = entries.setdefault(r["entry_no"], {"entry_no": r["entry_no"], "narration": r["narration"], "created_by": r["created_by"],
                                               "created": r["created"], "lines": [], "orphaned": False})
        e["orphaned"] = e["orphaned"] or r["ledger_name"] is None
        e["lines"].append({"tb_line_id": r["tb_line_id"], "ledger_name": r["ledger_name"], "debit": r["debit"], "credit": r["credit"]})
    return {"entries": list(entries.values())}


@tool("adjust.delete", "write", "Reverse and remove one adjustment entry")
def delete(eng_id: int, entry_no: int, reason: str, actor=None):
    _eng_or_403(eng_id, actor)
    if len((reason or "").strip()) < 5:
        raise ValueError("Give the reason for removing the entry")
    rows = db.q("SELECT * FROM tb_adjustment WHERE eng_id=? AND entry_no=?", (eng_id, entry_no))
    if not rows:
        raise ValueError("No such entry")
    with db.tx():
        for r in rows:
            if db.q1("SELECT 1 x FROM tb_line WHERE id=? AND eng_id=?", (r["tb_line_id"], eng_id)):
                _apply(r["tb_line_id"], -Decimal(str(r["debit"])), -Decimal(str(r["credit"])))
            _log(eng_id, r["id"], "delete", f"Dr {r['debit']} Cr {r['credit']}", None, actor, reason.strip())
        db.x("DELETE FROM tb_adjustment WHERE eng_id=? AND entry_no=?", (eng_id, entry_no))
    return {"ok": True}
