"""Receipts and Payments Account for trusts, NPOs, societies (NPO master) and AOPs / BOIs (AOP master).

The trial balance carries balances, not cash movements, so the receipts and payments come from a cash-book summary
the office imports (one row per head). The TB supplies only the opening and closing cash and bank: every ledger
mapped to a balance-sheet line whose cash-flow class is CASH.

Hard check, never forced: opening cash and bank + receipts - payments must equal the TB's closing cash and bank to
the paisa. A difference blocks the account and is reported as the gap.

Prior year: a separately imported prior-year cash-book. Its closing is the TB's prior-year column for the cash lines
(or, without one, this year's opening). Its opening is checked only when the office enters it at import; otherwise
it is derived and the account says so.
"""
import base64
import datetime as _dt
import hashlib
import json
import os
import re
from decimal import Decimal

from . import db, importer, intake, masters_loader, statements
from .harness import tool
from .intake import _eng_or_403

ZERO = Decimal(0)
PAISA = Decimal("0.005")
RP_FORMATS = ("NPO", "AOP")          # statutory-style account for trusts / NPOs / societies and AOPs / BOIs (master heads)
RP_CROSSCHECK_FORMATS = ("PROP", "PART")   # proprietor / firm: an optional cash cross-check, free heads (no master RP heads)
RP_ENTITIES_REFUSED = ("COMPANY", "SECTION8", "LLP")
YEARS = ("CY", "PY")
_TYPES = {"receipt": "R", "receipts": "R", "r": "R", "payment": "P", "payments": "P", "p": "P"}
_NATURES = {"capital": "Capital", "c": "Capital", "revenue": "Revenue", "r": "Revenue"}
_HEADER_ROLES = {
    "date": "date", "txndate": "date", "voucherdate": "date",
    "head": "head", "accounthead": "head", "particulars": "head", "ledger": "head",
    "type": "type", "receiptpayment": "type", "rp": "type",
    "amount": "amount", "amountrs": "amount", "amountinr": "amount",
    "capitalrevenue": "nature", "nature": "nature", "capitalorrevenue": "nature", "revenuecapital": "nature",
}


def _d(v):
    return Decimal(repr(float(v or 0)))


def _now():
    return _dt.datetime.now().isoformat(timespec="seconds")


def _norm(s):
    return re.sub(r"[^a-z0-9]", "", str(s or "").lower())


def _fy_bounds(fy, year):
    start = int(fy[:4]) - (1 if year == "PY" else 0)
    return _dt.date(start, 4, 1), _dt.date(start + 1, 3, 31)


def _parse_date(v):
    if isinstance(v, _dt.datetime):
        return v.date()
    if isinstance(v, _dt.date):
        return v
    s = str(v).strip()
    for f in ("%d-%m-%Y", "%d/%m/%Y", "%Y-%m-%d", "%d.%m.%Y", "%d-%b-%Y", "%d %b %Y", "%d-%b-%y"):
        try:
            return _dt.datetime.strptime(s, f).date()
        except ValueError:
            pass
    raise ValueError("not a date (use dd-mm-yyyy)")


def rp_scope(e):
    """(applies, kind, reason). The account is for non-company entities only: trusts, NPOs, societies and AOPs / BOIs
    (the account itself), and proprietors / partnership firms (a cross-check of cash and bank against the TB).
    It is refused for companies and LLPs, which prepare a cash flow statement instead."""
    if e["entity_type"] in RP_ENTITIES_REFUSED:
        return False, None, ("A Receipts and Payments Account is not prepared for companies or LLPs; they prepare a cash flow statement "
                             "(see the client master for its mode)")
    fmt = masters_loader.format_for_engagement(e["entity_type"], e["division"])
    if fmt in RP_FORMATS:
        return True, "account", ""
    if fmt in RP_CROSSCHECK_FORMATS:
        return True, "cross_check", "For a proprietor or firm this is a cross-check of cash and bank against the trial balance, not a statutory statement"
    return False, None, "A Receipts and Payments Account is not prepared for this entity"


def _rp_engagement(eng_id, actor):
    e = _eng_or_403(eng_id, actor)
    ok, _, why = rp_scope(e)
    if not ok:
        raise ValueError(why)
    return e, masters_loader.format_for_engagement(e["entity_type"], e["division"])


@tool("rp.applies", "read", "Whether the Receipts and Payments Account applies to this engagement, and as what")
def applies(eng_id: int, actor=None):
    e = _eng_or_403(eng_id, actor)
    ok, kind, why = rp_scope(e)
    return {"applies": ok, "kind": kind, "reason": why}


def _rp_heads(fmt):
    """Master receipt / payment heads (the opening and closing cash lines are filled from the TB, never from the file)."""
    return [ln for ln in masters_loader.master_lines(fmt) if ln["statement"] == "RP" and ln["cf_class"] != "CASH"]


def _read_rows(filename, data):
    name = (filename or "").lower()
    if not name.endswith((".csv", ".txt", ".xlsx")):
        raise ValueError("The cash-book must be a CSV or XLSX file")
    d = os.path.join(db.DATA_DIR, "engagements", "_rp_tmp")
    os.makedirs(d, exist_ok=True)
    path = os.path.join(d, hashlib.sha256(data).hexdigest()[:16] + os.path.splitext(name)[1])
    with open(path, "wb") as f:
        f.write(data)
    try:
        if name.endswith(".xlsx"):
            headers, rows, _, _ = importer.read_xlsx(path, max_rows=importer.DEFAULT_MAX_ROWS)
        else:
            headers, rows = importer.read_csv(path, max_rows=importer.DEFAULT_MAX_ROWS)
    finally:
        os.remove(path)
    return headers, rows


def parse_cashbook(headers, rows, fmt, fy, year):
    """-> list of parsed rows; raises ValueError listing every bad row (nothing is stored when any row is bad)."""
    cols = {}
    for i, h in enumerate(headers):
        role = _HEADER_ROLES.get(_norm(h))
        if role and role not in cols:
            cols[role] = i
    missing = [r for r in ("head", "type", "amount") if r not in cols]
    if missing:
        raise ValueError(f"The cash-book needs the columns Head, Type (Receipt / Payment) and Amount; missing: {', '.join(missing)}")
    by_key = {}
    for ln in _rp_heads(fmt):
        by_key[_norm(ln["code"])] = ln
        by_key[_norm(ln["sub_heading"])] = ln
    cash_labels = {_norm(ln["sub_heading"]) for ln in masters_loader.master_lines(fmt) if ln["statement"] == "RP" and ln["cf_class"] == "CASH"}
    lo, hi = _fy_bounds(fy, year)
    errors, out = [], []

    def cell(r, role):
        i = cols.get(role)
        return r[i] if i is not None and i < len(r) else None

    for n, r in enumerate(rows, start=2):
        if all(v is None or not str(v).strip() for v in r):
            continue
        head = str(cell(r, "head") or "").strip()
        problems = []
        if not head:
            problems.append("Head is blank")
        elif importer.is_summary_row(head):
            problems.append(f"'{head}' looks like a total row; remove it (totals are computed)")
        elif _norm(head) in cash_labels or "openingbalance" in _norm(head) or "closingbalance" in _norm(head):
            problems.append("opening and closing cash and bank come from the trial balance; remove this row")
        typ = _TYPES.get(str(cell(r, "type") or "").strip().lower())
        if not typ:
            problems.append("Type must be Receipt or Payment")
        raw_amt = cell(r, "amount")
        amt = None
        if raw_amt is None or not str(raw_amt).strip():
            problems.append("Amount is blank")
        else:
            try:
                amt = importer.parse_amount_decimal(raw_amt)
            except importer.AmountParseError as ex:
                problems.append(f"Amount {raw_amt!r}: {ex}")
            else:
                if amt <= ZERO:
                    problems.append("Amount must be more than nil (enter a refund as the opposite Type)")
        nat_raw = str(cell(r, "nature") or "").strip()
        nature = None
        if nat_raw:
            nature = _NATURES.get(nat_raw.lower())
            if not nature:
                problems.append("Capital/Revenue must be Capital or Revenue")
        dt = None
        draw = cell(r, "date")
        if draw is not None and str(draw).strip():
            try:
                dt = _parse_date(draw)
                if not lo <= dt <= hi:
                    problems.append(f"Date {dt.isoformat()} is outside the year {lo.isoformat()} to {hi.isoformat()}")
            except ValueError as ex:
                problems.append(f"Date {draw!r}: {ex}")
        ln = by_key.get(_norm(head)) if head else None
        if ln and typ and (ln["group"] == "Receipts") != (typ == "R"):
            problems.append(f"'{ln['sub_heading']}' is a {ln['group'][:-1].lower()} head in the master; Type says otherwise")
        if problems:
            errors.append(f"Row {n}: " + "; ".join(problems))
            continue
        out.append({"line_no": n, "date": dt.isoformat() if dt else None, "head": ln["sub_heading"] if ln else head,
                    "code": ln["code"] if ln else None, "type": typ, "amount": amt, "nature": nature})
    if not errors and not out:
        errors.append("The cash-book has no rows")
    natures = {bool(x["nature"]) for x in out}
    if not errors and len(natures) > 1:
        errors.append("Capital/Revenue is filled on some rows and blank on others; fill it on every row or on none")
    if errors:
        raise ValueError("The cash-book was not loaded:\n" + "\n".join(errors[:50]) +
                         (f"\n... and {len(errors) - 50} more" if len(errors) > 50 else ""))
    return out


@tool("rp.import_cashbook", "write", "Load a cash-book summary (Date, Head, Type, Amount, Capital/Revenue) for the Receipts and Payments Account")
def import_cashbook(eng_id: int, filename: str, content_b64: str, year: str = "CY", opening: float = None, actor=None):
    e, fmt = _rp_engagement(eng_id, actor)
    year = (year or "CY").upper()
    if year not in YEARS:
        raise ValueError("year must be CY (this year) or PY (prior year)")
    if opening is not None and year != "PY":
        raise ValueError("The opening cash and bank for this year comes from the trial balance; enter an opening only for the prior year")
    data = base64.b64decode(content_b64 or "")
    if len(data) > intake.max_file_bytes():
        raise ValueError("The cash-book file is over the office's file size limit")
    headers, rows = _read_rows(filename, data)
    parsed = parse_cashbook(headers, rows, fmt, e["fy"], year)
    with db.tx():
        db.x("DELETE FROM rp_cashbook WHERE eng_id=? AND year=?", (eng_id, year))
        db.xmany("INSERT INTO rp_cashbook(eng_id, year, line_no, txn_date, head, code, type, amount, nature) VALUES (?,?,?,?,?,?,?,?,?)",
                 [(eng_id, year, p["line_no"], p["date"], p["head"], p["code"], p["type"], float(p["amount"]), p["nature"]) for p in parsed])
        db.x("INSERT OR REPLACE INTO rp_import(eng_id, year, file_name, sha256, rows, opening, imported_by, imported_at) VALUES (?,?,?,?,?,?,?,?)",
             (eng_id, year, os.path.basename(filename or ""), hashlib.sha256(data).hexdigest(), len(parsed),
              None if opening is None else float(_d(opening)), actor, _now()))
    rec = sum((p["amount"] for p in parsed if p["type"] == "R"), ZERO)
    pay = sum((p["amount"] for p in parsed if p["type"] == "P"), ZERO)
    return {"ok": True, "year": year, "rows": len(parsed), "receipts": float(rec), "payments": float(pay),
            "heads_not_in_master": sorted({p["head"] for p in parsed if not p["code"]})}


def _cashbook(eng_id, year):
    return db.q("SELECT * FROM rp_cashbook WHERE eng_id=? AND year=? ORDER BY id", (eng_id, year))


def _stamp(eng_id):
    parts = {"tb": statements.stamp(eng_id),
             "cb": db.q("SELECT year, head, code, type, amount, nature FROM rp_cashbook WHERE eng_id=? ORDER BY year, id", (eng_id,)),
             "imp": db.q("SELECT year, sha256, opening FROM rp_import WHERE eng_id=? ORDER BY year", (eng_id,))}
    return hashlib.sha256(json.dumps(parts, sort_keys=True, default=str).encode()).hexdigest()[:24]


def _heads(rows, fmt):
    """[(nature, type, head, amount)] in master order, then the office's own heads in first-seen order."""
    order = {ln["code"]: ln["order"] for ln in _rp_heads(fmt)}
    agg, first = {}, {}
    for i, r in enumerate(rows):
        k = (r["nature"], r["type"], r["head"])
        agg[k] = agg.get(k, ZERO) + _d(r["amount"])
        first.setdefault(k, (order.get(r["code"], 10 ** 6), i))
    return agg, first


@tool("rp.generate", "write", "Build the Receipts and Payments Account; blocks when the cash-book does not reach the TB's closing cash and bank")
def generate(eng_id: int, units: str = "rupees", actor=None):
    e, fmt = _rp_engagement(eng_id, actor)
    if units not in statements.UNITS:
        raise ValueError(f"Units must be one of {', '.join(statements.UNITS)}")
    div = Decimal(statements.UNITS[units])
    reasons = []
    cy_rows = _cashbook(eng_id, "CY")
    if not cy_rows:
        reasons.append("No cash-book is loaded for this year; import one (Date, Head, Type, Amount, Capital/Revenue).")
    ctx = statements._load(eng_id, e)
    bal = intake.balance_state(eng_id)
    if bal["diff_status"] == "empty":
        reasons.append("No trial balance is loaded; the opening and closing cash and bank come from it.")
    if ctx["unconfirmed"]:
        reasons.append(f"{len(ctx['unconfirmed'])} ledger(s) are not confirmed on the Mapping screen; a cash or bank "
                       f"ledger among them would be left out of the opening and closing balances.")
    if reasons:
        return {"blocked": True, "reasons": reasons, "gaps": []}

    cash = [L for L in ctx["ledgers"] if L["ln"]["statement"] == "BS" and L["ln"]["cf_class"] == "CASH"]
    lines = sorted({L["ln"]["code"]: L["ln"] for L in cash}.values(), key=lambda ln: ln["order"])
    open_by = {ln["code"]: sum((L["opening"] for L in cash if L["ln"]["code"] == ln["code"]), ZERO) for ln in lines}
    close_by = {ln["code"]: sum((L["final"] for L in cash if L["ln"]["code"] == ln["code"]), ZERO) for ln in lines}
    has_py_tb = ctx["has_py"]
    py_close_by = ({ln["code"]: sum(((L["py"] or ZERO) for L in cash if L["ln"]["code"] == ln["code"]), ZERO) for ln in lines}
                   if has_py_tb else dict(open_by))
    opening, closing = sum(open_by.values(), ZERO), sum(close_by.values(), ZERO)

    cy_agg, cy_first = _heads(cy_rows, fmt)
    rec = sum((v for (n, t, h), v in cy_agg.items() if t == "R"), ZERO)
    pay = sum((v for (n, t, h), v in cy_agg.items() if t == "P"), ZERO)
    computed = opening + rec - pay
    gaps, ties, warnings = [], [], []
    if abs(computed - closing) >= PAISA:
        gaps.append({"year": "CY", "what": "Opening cash and bank + receipts - payments = closing cash and bank per TB",
                     "opening": float(opening), "receipts": float(rec), "payments": float(pay),
                     "computed_closing": float(computed), "tb_closing": float(closing), "difference": float(computed - closing)})
    ties.append({"name": "rp_cash_closing", "what": "Opening + receipts - payments = TB closing cash and bank",
                 "left": float(computed), "right": float(closing), "diff": float(computed - closing), "ok": abs(computed - closing) < PAISA})

    py_rows = _cashbook(eng_id, "PY")
    py_agg = {}
    py_open = py_close = None
    if py_rows:
        py_agg, py_first = _heads(py_rows, fmt)
        for k, v in py_first.items():
            cy_first.setdefault(k, v)
        py_rec = sum((v for (n, t, h), v in py_agg.items() if t == "R"), ZERO)
        py_pay = sum((v for (n, t, h), v in py_agg.items() if t == "P"), ZERO)
        py_close = sum(py_close_by.values(), ZERO)
        imp = db.q1("SELECT opening FROM rp_import WHERE eng_id=? AND year='PY'", (eng_id,))
        if imp and imp["opening"] is not None:
            py_open = _d(imp["opening"])
            py_comp = py_open + py_rec - py_pay
            if abs(py_comp - py_close) >= PAISA:
                gaps.append({"year": "PY", "what": "Prior year: opening + receipts - payments = prior-year closing cash and bank",
                             "opening": float(py_open), "receipts": float(py_rec), "payments": float(py_pay),
                             "computed_closing": float(py_comp), "tb_closing": float(py_close), "difference": float(py_comp - py_close)})
            ties.append({"name": "rp_cash_closing_py", "what": "Prior year: opening + receipts - payments = closing cash and bank",
                         "left": float(py_comp), "right": float(py_close), "diff": float(py_comp - py_close), "ok": abs(py_comp - py_close) < PAISA})
        else:
            py_open = py_close - py_rec + py_pay
            warnings.append("The prior-year opening cash and bank was not entered at import, so it is derived as closing - receipts "
                            "+ payments and the prior-year column is not checked. Re-import the prior-year cash-book with its opening to check it.")
        if not has_py_tb:
            warnings.append("The trial balance has no prior-year column; the prior-year closing cash and bank is taken as this year's opening.")
    if has_py_tb:
        py_tb_close = sum(py_close_by.values(), ZERO)
        ties.append({"name": "rp_opening_is_py_closing", "what": "This year's opening cash and bank = prior-year closing in the TB",
                     "left": float(opening), "right": float(py_tb_close), "diff": float(opening - py_tb_close),
                     "ok": abs(opening - py_tb_close) < PAISA})
    if gaps:
        return {"blocked": True, "reasons": [f"{'Prior year' if g['year'] == 'PY' else 'This year'}: the cash-book does not reach the TB's "
                                             f"closing cash and bank; difference {g['difference']:,.2f}" for g in gaps],
                "gaps": gaps, "tie_outs": ties}
    if not lines:
        warnings.append("No ledger is mapped to a cash or bank line, so the opening and closing balances are nil.")

    q = statements._q
    has_py = bool(py_rows)

    def amt(v):
        return q(v, div)

    def pyv(v):
        return amt(v) if has_py and v is not None else None

    rows = [{"kind": "sec", "label": "Receipts"}, {"kind": "group", "label": "Opening balances of cash and bank"}]
    for ln in lines:
        rows.append({"kind": "line", "label": ln["sub_heading"], "amount": amt(open_by[ln["code"]]), "py_amount": None})
    rows.append({"kind": "sub", "label": "Total opening cash and bank", "amount": amt(opening), "py_amount": pyv(py_open)})
    keys = sorted(set(cy_agg) | set(py_agg), key=lambda k: cy_first[k])
    natures = [n for n in ("Revenue", "Capital") if any(k[0] == n for k in keys)] or [None]

    def block(t):
        tot_c = tot_p = ZERO
        for n in natures:
            ks = [k for k in keys if k[1] == t and k[0] == n]
            if not ks:
                continue
            if n:
                rows.append({"kind": "group", "label": f"{n} {'receipts' if t == 'R' else 'payments'}"})
            for k in ks:
                rows.append({"kind": "line", "label": k[2], "amount": amt(cy_agg.get(k, ZERO)), "py_amount": pyv(py_agg.get(k, ZERO))})
                tot_c += cy_agg.get(k, ZERO)
                tot_p += py_agg.get(k, ZERO)
        return tot_c, tot_p

    r_c, r_p = block("R")
    rows.append({"kind": "sub", "label": "Total receipts", "amount": amt(r_c), "py_amount": pyv(r_p)})
    rows.append({"kind": "total", "label": "Total (opening balances and receipts)", "amount": amt(opening + r_c), "py_amount": pyv(py_open + r_p if has_py else None)})
    rows.append({"kind": "sec", "label": "Payments"})
    p_c, p_p = block("P")
    rows.append({"kind": "sub", "label": "Total payments", "amount": amt(p_c), "py_amount": pyv(p_p)})
    rows.append({"kind": "group", "label": "Closing balances of cash and bank"})
    for ln in lines:
        rows.append({"kind": "line", "label": ln["sub_heading"], "amount": amt(close_by[ln["code"]]),
                     "py_amount": pyv(py_close_by[ln["code"]])})
    rows.append({"kind": "sub", "label": "Total closing cash and bank", "amount": amt(closing), "py_amount": pyv(py_close)})
    rows.append({"kind": "total", "label": "Total (payments and closing balances)", "amount": amt(p_c + closing), "py_amount": pyv(p_p + py_close if has_py else None)})
    for r in rows:
        for k in ("note", "amount", "py_amount"):
            r.setdefault(k, None)
        r["statement"] = "RP"
    if units != "rupees":
        warnings.append(f"Amounts are shown in {units}, rounded per line; totals are computed on unrounded figures.")
    fy_end = f"31 March {int(e['fy'][:4]) + 1}"
    if fmt in RP_CROSSCHECK_FORMATS:
        warnings.append("Cross-check only: for a proprietor or a firm this account checks the cash book against the trial balance; "
                        "it is not a statutory statement and carries no master heads (the office's own heads are used).")
    out = {"blocked": False, "format": fmt, "units": units, "has_py": has_py,
           "statement": {"key": "RP", "title": f"Receipts and Payments Account for the year ended {fy_end}", "rows": rows},
           "tie_outs": ties, "warnings": warnings, "gaps": [],
           "totals": {"opening": float(opening), "receipts": float(rec), "payments": float(pay), "closing": float(closing)},
           "ties_ok": all(t["ok"] for t in ties), "generated_at": _now()}
    db.x("INSERT OR REPLACE INTO rp_result(eng_id, payload, stamp, generated_by, generated_at) VALUES (?,?,?,?,?)",
         (eng_id, json.dumps(out), _stamp(eng_id), actor, out["generated_at"]))
    return out


@tool("rp.get", "read", "The saved Receipts and Payments Account, the cash-books loaded, and whether it is still current")
def get(eng_id: int, actor=None):
    _rp_engagement(eng_id, actor)
    imports = db.q("SELECT year, file_name, rows, opening, imported_by, imported_at FROM rp_import WHERE eng_id=? ORDER BY year", (eng_id,))
    r = db.q1("SELECT * FROM rp_result WHERE eng_id=?", (eng_id,))
    if not r:
        return {"generated": False, "current": False, "imports": imports}
    current = r["stamp"] == _stamp(eng_id)
    return {"generated": True, "current": current, "kind": rp_scope(_eng_or_403(eng_id, actor))[1],
            "reason": "" if current else "The trial balance, mapping or cash-book changed after the account was generated; generate again",
            "imports": imports, **json.loads(r["payload"])}
