"""User-designed statement layouts (S5): let an office keep its own face-statement pattern and notes order while it
migrates to the standard Schedule III layout.

A layout maps master line codes (the confirmed mapping stays the single source of truth) onto the office's own lines.
Statement figures are still computed by statements.py from the TB; a layout only decides grouping, labels, order and
which lines carry a note. Nothing can be dropped: every master line with a balance (either year) and the derived
profit / OCI items must sit on exactly one line, or generation is refused with the uncovered items named.

Spec (JSON):
  {"notes": "numbered" | "none", "note_start": 3,
   "statements": {"BS": [item...], "PL": [item...], "OCI": [item...]}}
  item = {"type": "section", "label": ...}
       | {"type": "line", "label": ..., "codes": ["CO_EL001", "@PAT", ...], "note": true|false, "op": "+"|"-"}
       | {"type": "subtotal", "label": ...}   sum (with each line's op) of the lines since the previous subtotal / total / section
       | {"type": "total", "label": ...}      sum of the lines since the previous total
  "@PAT" = profit for the year, "@OCI" = other comprehensive income (credit-positive equity items).
Codes inside a noted line are listed in the order given, so the note follows the order of items disclosed; an item
with no mapped ledger is shown blank. Lines with "note": false carry no note (small companies need not tie every
line to a note).
"""
import json
import datetime as _dt
from decimal import Decimal

from . import db, masters_loader
from .harness import tool
from .intake import _eng_or_403

ZERO = Decimal(0)
DERIVED = {"@PAT": "Profit for the year", "@OCI": "Other comprehensive income for the year"}
ITEM_TYPES = ("section", "line", "subtotal", "total")
STATEMENT_KEYS = ("BS", "PL", "OCI")


class LayoutError(ValueError):
    pass


def validate(spec, fmt):
    """Structure and code checks that do not need balances. Returns the cleaned spec."""
    if not isinstance(spec, dict) or not isinstance(spec.get("statements"), dict):
        raise LayoutError("A layout needs a 'statements' section")
    lines = {ln["code"]: ln for ln in masters_loader.master_lines(fmt)}
    out = {"notes": spec.get("notes", "numbered"), "note_start": int(spec.get("note_start", 3)), "statements": {}}
    if out["notes"] not in ("numbered", "none"):
        raise LayoutError("notes must be 'numbered' or 'none'")
    seen = {}
    for key, items in spec["statements"].items():
        if key not in STATEMENT_KEYS:
            raise LayoutError(f"Unknown statement {key!r}; use BS, PL or OCI")
        if key == "OCI" and fmt != "DIV2":
            raise LayoutError("OCI exists only for Division II (Ind AS)")
        clean = []
        for i, it in enumerate(items or [], 1):
            t = it.get("type")
            if t not in ITEM_TYPES:
                raise LayoutError(f"{key} item {i}: type must be one of {', '.join(ITEM_TYPES)}")
            label = (it.get("label") or "").strip()
            if not label:
                raise LayoutError(f"{key} item {i}: a label is needed")
            c = {"type": t, "label": label}
            if t == "line":
                c["op"] = it.get("op", "+")
                if c["op"] not in ("+", "-"):
                    raise LayoutError(f"{key} '{label}': op must be + or -")
                c["note"] = bool(it.get("note", False))
                c["codes"] = list(it.get("codes") or [])
                if not c["codes"]:
                    raise LayoutError(f"{key} '{label}': pick at least one master line")
                for code in c["codes"]:
                    if code in DERIVED:
                        if code == "@OCI" and fmt != "DIV2":
                            raise LayoutError("@OCI is for Division II only")
                    elif code not in lines:
                        raise LayoutError(f"{key} '{label}': {code!r} is not a line in the {fmt} master")
                    elif key == "BS" and lines[code]["statement"] != "BS" or key != "BS" and lines[code]["statement"] != key and code not in DERIVED:
                        raise LayoutError(f"{key} '{label}': {code} belongs to the {lines[code]['statement']} statement")
                    if code in seen:
                        raise LayoutError(f"{code} is used twice ({seen[code]} and {key} '{label}')")
                    seen[code] = f"{key} '{label}'"
                if key in ("PL", "OCI"):
                    pos = set()
                    for code in c["codes"]:
                        if code in DERIVED:
                            continue
                        ln = lines[code]
                        pos.add("+" if (key == "OCI" or ln["group"] == "Income" or ln["group"].lower().startswith("discontinu")) else "-")
                    if len(pos) > 1:
                        raise LayoutError(f"{key} '{label}': income and expense lines are mixed; put them on separate lines")
                    if pos and c["op"] not in pos:
                        raise LayoutError(f"{key} '{label}': this line is {'income' if '+' in pos else 'an expense'}, so op must be {pos.copy().pop()}")
            clean.append(c)
        out["statements"][key] = clean
    return out


def starter(fmt):
    """The standard Schedule III layout as a layout spec: the migration starting point."""
    lines = sorted(masters_loader.master_lines(fmt), key=lambda x: x["order"])
    from .statements import EQ_HEAD
    eq_head = EQ_HEAD[fmt]
    st = {}
    for stmt in ("BS", "PL", "OCI"):
        if stmt == "OCI" and fmt != "DIV2":
            continue
        items, cur_group, seen_h = [], None, {}
        sides = ["ASSETS", "EQUITY_LIAB"] if (stmt == "BS" and fmt == "DIV2") else ["EQUITY_LIAB", "ASSETS"] if stmt == "BS" else [None]
        for side in sides:
            if stmt == "BS":
                items.append({"type": "section", "label": "Assets" if side == "ASSETS" else "Equity and liabilities"})
            cur_group = None
            for ln in [x for x in lines if x["statement"] == stmt and x["side"] == side]:
                if ln["group"] != cur_group:
                    cur_group = ln["group"]
                    items.append({"type": "section", "label": cur_group})
                k = (ln["group"], ln["heading"])
                if k not in seen_h:
                    seen_h[k] = {"type": "line", "label": ln["heading"] + _fin_tag(ln["group"]), "codes": [], "note": ln["note"] is not None,
                                 "op": "-" if (stmt == "PL" and ln["group"] != "Income" and not ln["group"].lower().startswith("discontinu")) else "+"}
                    items.append(seen_h[k])
                seen_h[k]["codes"].append(ln["code"])
                if ln["heading"] == eq_head and stmt == "BS" and "@PAT" not in seen_h[k]["codes"]:
                    seen_h[k]["codes"] += ["@PAT"] + (["@OCI"] if fmt == "DIV2" else [])
            if stmt == "BS":
                items.append({"type": "total", "label": "Total assets" if side == "ASSETS" else "Total equity and liabilities"})
        if stmt == "PL":
            items.append({"type": "total", "label": "Profit / (loss) for the year (before discontinued operations)"})
        st[stmt] = items
    return {"notes": "numbered", "note_start": 3, "statements": st}


def render(spec, pk, lines, div, q):
    """Render one year's custom statements and notes from a statements._build pack. Returns (statements, notes, assigned)."""
    val, led = pk["val"], pk["led"]
    note_no = spec["note_start"]
    stmts, notes, assigned = {}, [], set()
    sides = {}
    titles = {"BS": "Balance Sheet", "PL": "Statement of Profit and Loss", "OCI": "Statement of Other Comprehensive Income"}
    for key, items in spec["statements"].items():
        rows, acc_sub, acc_tot = [], ZERO, ZERO
        for it in items:
            if it["type"] == "section":
                rows.append({"kind": "sec", "label": it["label"]})
                acc_sub = ZERO
            elif it["type"] == "line":
                tot, nrows = ZERO, []
                for code in it["codes"]:
                    assigned.add(code)
                    if code in DERIVED:
                        v = pk["pat"] if code == "@PAT" else pk["oci"]
                        nrows.append({"label": DERIVED[code], "amount": v, "blank": False, "ledgers": []})
                    else:
                        ln = lines[code]
                        g = 1 if _gs_pos(ln) else -1
                        ls = led.get(code, [])
                        v = val.get(code, ZERO) * g
                        nrows.append({"label": ln["sub_heading"], "amount": v, "blank": not ls and v == ZERO,
                                      "ledgers": [(L["name"], L["norm"] * g) for L in ls]})
                    tot += v
                sign = 1 if it["op"] == "+" else -1
                acc_sub += sign * tot
                acc_tot += sign * tot
                if key == "BS":
                    real = [c for c in it["codes"] if c not in DERIVED]
                    sd = lines[real[0]]["side"] if real else "EQUITY_LIAB"
                    sides.setdefault("BS", {})
                    sides["BS"][sd] = sides["BS"].get(sd, ZERO) + sign * tot
                elif key == "PL":
                    sides["PL"] = sides.get("PL", ZERO) + sign * tot
                row = {"kind": "line", "label": it["label"], "amount": q(tot, div)}
                if it["note"] and spec["notes"] == "numbered":
                    row["note"] = note_no
                    notes.append({"no": note_no, "title": it["label"], "total": q(tot, div), "face": q(tot, div),
                                  "rows": [{"label": r["label"], "amount": None if r["blank"] else q(r["amount"], div),
                                            "ledgers": [{"name": a, "amount": q(b, div)} for a, b in r["ledgers"]]} for r in nrows]})
                    note_no += 1
                rows.append(row)
            elif it["type"] == "subtotal":
                rows.append({"kind": "sub", "label": it["label"], "amount": q(acc_sub, div)})
                acc_sub = ZERO
            else:
                rows.append({"kind": "total", "label": it["label"], "amount": q(acc_tot, div)})
                acc_tot = acc_sub = ZERO
        stmts[key] = {"title": titles[key], "rows": rows}
    return stmts, notes, assigned, sides


def _fin_tag(group):
    from .statements import _fin_tag as f
    return f(group)


def _gs_pos(ln):
    from .statements import _gs
    return _gs(ln) == 1


def uncovered(pk, assigned, lines):
    """Master lines and derived items with a balance that the layout does not place on any line."""
    miss = []
    for code, v in pk["val"].items():
        if v != ZERO and code not in assigned:
            miss.append(f"{code} {lines[code]['heading']} — {lines[code]['sub_heading']}")
    if pk["pat"] != ZERO and "@PAT" not in assigned:
        miss.append("@PAT profit for the year")
    if pk["oci"] != ZERO and "@OCI" not in assigned:
        miss.append("@OCI other comprehensive income")
    return miss


# ------------------------------------------------------------------------------------------------- tools
def _fmt(eng_id, actor):
    from .masters_loader import format_for_engagement
    e = _eng_or_403(eng_id, actor)
    return e, format_for_engagement(e["entity_type"], e["division"])


@tool("layout.starter", "read", "The standard layout as an editable spec (start of the migration path)")
def starter_tool(eng_id: int, actor=None):
    e, fmt = _fmt(eng_id, actor)
    return {"format": fmt, "spec": starter(fmt)}


@tool("layout.save", "write", "Save a client's own layout (validated against the master)")
def save(eng_id: int, name: str, spec: dict, actor=None):
    e, fmt = _fmt(eng_id, actor)
    name = (name or "").strip()
    if not name or name.lower() == "standard":
        raise ValueError("Give the layout a name (not 'standard')")
    clean = validate(spec, fmt)
    now = _dt.datetime.now().isoformat(timespec="seconds")
    with db.tx():
        ex = db.q1("SELECT id FROM layout WHERE client_id=? AND name=?", (e["client_id"], name))
        if ex:
            db.x("UPDATE layout SET spec=?, fmt=?, updated=?, updated_by=? WHERE id=?", (json.dumps(clean), fmt, now, actor, ex["id"]))
        else:
            db.x("INSERT INTO layout(client_id, name, fmt, spec, updated, updated_by) VALUES (?,?,?,?,?,?)",
                 (e["client_id"], name, fmt, json.dumps(clean), now, actor))
    return {"ok": True, "name": name}


@tool("layout.list", "read", "This client's saved layouts")
def list_(eng_id: int, actor=None):
    e, fmt = _fmt(eng_id, actor)
    rows = db.q("SELECT name, fmt, updated, updated_by FROM layout WHERE client_id=? ORDER BY name", (e["client_id"],))
    return {"layouts": rows, "format": fmt}


@tool("layout.get", "read", "One saved layout")
def get(eng_id: int, name: str, actor=None):
    e, fmt = _fmt(eng_id, actor)
    r = db.q1("SELECT * FROM layout WHERE client_id=? AND name=?", (e["client_id"], name))
    if not r:
        raise ValueError("No such layout")
    return {"name": name, "fmt": r["fmt"], "spec": json.loads(r["spec"])}


@tool("layout.delete", "write", "Delete a saved layout")
def delete(eng_id: int, name: str, actor=None):
    e, _ = _fmt(eng_id, actor)
    db.x("DELETE FROM layout WHERE client_id=? AND name=?", (e["client_id"], name))
    return {"ok": True}


@tool("layout.import_rows", "write", "Build a layout from rows the office already uses (statement, type, label, codes, note)")
def import_rows(eng_id: int, name: str, rows: list, notes: str = "numbered", note_start: int = 3, actor=None):
    """rows: [{"statement": "BS", "type": "line", "label": "Share capital", "codes": "CO_EL001, CO_EL002", "note": "Y", "op": "+"}]"""
    e, fmt = _fmt(eng_id, actor)
    st = {}
    for r in rows:
        item = {"type": (r.get("type") or "line").strip().lower(), "label": r.get("label"),
                "codes": [c.strip() for c in str(r.get("codes") or "").split(",") if c.strip()],
                "note": str(r.get("note") or "").strip().lower() in ("y", "yes", "true", "1"),
                "op": (r.get("op") or "+").strip()}
        st.setdefault((r.get("statement") or "").strip().upper(), []).append(item)
    return save(eng_id, name, {"notes": notes, "note_start": note_start, "statements": st}, actor=actor)
