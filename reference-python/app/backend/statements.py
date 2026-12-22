"""Company statements (Schedule III Division I and Division II): Balance Sheet, Statement of Profit and Loss,
OCI and Statement of Changes in Equity (Division II), Notes, and the tie-outs.

Rules this module enforces (user decisions of 13-11-2026 on top of PLAN.md):

1. The trial balance is the single point of change. The TB carries one signed number per ledger: debit positive,
   credit negative. Nothing on a statement is typed; a figure changes only when the TB (import, adjustment entry) or
   a ledger's mapping changes, and the statements are re-generated from it.
2. Every figure brought into a statement is the absolute (normal-direction) value of the ledger balances on that
   master line. So a balance the wrong way round for its line (an asset ledger in credit, a liability ledger in
   debit, an expense in credit...) would be silently turned into the opposite thing. Generation therefore refuses
   to proceed while any ledger has such an adverse balance, until the user ties it: either reclassify it to a line
   of the right nature (a mapping change, so the TB-to-line link stays the source of truth) or confirm that it
   stays netted within its line, with a reason. A tie is void as soon as the ledger's amount or line changes.
3. Numbers are computed here with Decimal, never by a model. The agent role has no write tool in this module.

EPS (companies) is computed by eps.py from the share facts and shown on the face of the P&L with its note; a
Tax expense note is added from taxcomp.py when tax inputs are saved. Not here: consolidation.
"""
import datetime as _dt
import json
from decimal import ROUND_HALF_UP, Decimal

from . import db, intake, masters_loader
from .harness import tool
from .intake import _eng_or_403

ZERO = Decimal(0)
ADVERSE_TOL = Decimal("0.005")        # below half a paisa a balance is nil, not adverse (float noise)
UNITS = {"rupees": 1, "thousands": 1000, "lakhs": 100000, "crores": 10000000}
COMPANY_FORMATS = ("DIV1", "DIV2")
EXP_GROUPS = ("Expenses", "Expenditure")
# the equity head that carries the year's profit or surplus: the master's own heading for each entity family
EQ_HEAD = {"DIV1": "Reserves and surplus", "DIV2": "Other equity", "LLP": "Partners' current account", "PART": "Partners' current accounts",
           "PROP": "Capital account", "AOP": "Reserves and surplus", "NPO": "Reserves and surplus"}
PL_TITLE = {"AOP": "Income and Expenditure Account", "NPO": "Income and Expenditure Account"}
STATEMENTS_USED = ("BS", "PL", "OCI")
# Which lines may legitimately be negative (a deficit, an inventory build-up, an OCI loss, an exceptional gain) is
# master metadata: such lines carry "signed": true and are shown signed instead of being blocked as adverse.
MIN_REASON = 5


def _d(v):
    return Decimal(repr(float(v or 0)))


def _now():
    return _dt.datetime.now().isoformat(timespec="seconds")


def _gs(ln):
    """+1 when the line adds to its heading, -1 when it is a contra ("Less: accumulated depreciation", "Less: excise
    duty", MAT credit). A heading's nature: balance sheet by side, income / discontinued / OCI are credit-positive,
    every other profit and loss group is debit-positive."""
    nat = ln.get("normal_balance") or "DR"
    if ln["statement"] == "BS":
        pos = "DR" if ln["side"] == "ASSETS" else "CR"
    elif ln["statement"] == "OCI" or ln["group"] == "Income" or (ln["group"] or "").lower().startswith("discontinu"):
        pos = "CR"
    else:
        pos = "DR"
    return 1 if nat == pos else -1


def _is_signed_line(ln):
    return bool(ln.get("signed"))


def _signed_heads(lines):
    return {(ln["statement"], ln["group"], ln["heading"]) for ln in lines.values() if _is_signed_line(ln)}


def _label(ln):
    return f"{ln['heading']} — {ln['sub_heading']}"


# ------------------------------------------------------------------------------------------------- loading
def _load(eng_id, e):
    fmt = masters_loader.format_for_engagement(e["entity_type"], e["division"])
    lines = {ln["code"]: ln for ln in masters_loader.master_lines(fmt)}
    tb = db.q("SELECT * FROM tb_line WHERE eng_id=? ORDER BY id", (eng_id,))
    maps = {m["tb_line_id"]: m for m in db.q("SELECT * FROM mapping WHERE eng_id=?", (eng_id,))}
    decisions = {d["tb_line_id"]: d for d in db.q("SELECT * FROM adverse_decision WHERE eng_id=?", (eng_id,))}
    ledgers, unconfirmed, wrong_stmt = [], [], []
    for t in tb:
        m = maps.get(t["id"])
        ln = lines.get(m["code"]) if (m and m["status"] == "confirmed" and m["code"]) else None
        if ln is None:
            unconfirmed.append(t["ledger_name"])
            continue
        if ln["statement"] not in STATEMENTS_USED:
            wrong_stmt.append(t["ledger_name"])
            continue
        fin, opening = _d(t["final_closing"]), _d(t["opening"])
        pyv = _d(t["py_final"]) if t.get("py_final") is not None else None
        pyo = _d(t["py_opening"]) if t.get("py_opening") is not None else None
        sign = 1 if (ln.get("normal_balance") or "DR") == "DR" else -1
        norm = fin * sign
        adverse = norm < -ADVERSE_TOL and not _is_signed_line(ln)
        dec = decisions.get(t["id"])
        if dec and not (dec["decision"] == "net" and dec["mapped_code"] == ln["code"]
                        and abs(float(dec["amount"] or 0) - float(t["final_closing"] or 0)) < 1e-9):
            dec = None  # the ledger or its line changed after the tie: the tie is void
        ledgers.append({"tb_line_id": t["id"], "name": t["ledger_name"], "group": t["group_name"], "final": fin,
                        "opening": opening, "py": pyv, "py_open": pyo, "ln": ln, "sign": sign, "norm": norm, "adverse": adverse,
                        "decision": dec})
    return {"e": e, "fmt": fmt, "lines": lines, "ledgers": ledgers, "unconfirmed": unconfirmed,
            "wrong_stmt": wrong_stmt, "tb_rows": len(tb),
            "has_py": any(t.get("py_final") is not None for t in tb),
            "has_py_open": any(t.get("py_opening") is not None for t in tb)}


def _aggregate(ctx):
    """Normal-direction value per master line, and its ledgers."""
    val, led = {}, {}
    for L in ctx["ledgers"]:
        c = L["ln"]["code"]
        val[c] = val.get(c, ZERO) + L["norm"]
        led.setdefault(c, []).append(L)
    return val, led


def _gate(eng_id, ctx):
    reasons = []
    bal = intake.balance_state(eng_id)
    if bal["diff_status"] == "empty":
        reasons.append("No trial balance is loaded; load one in Intake.")
    elif bal["diff_status"] == "invalid":
        reasons.append(f"{bal['null_lines']} trial balance line(s) have no amount.")
    elif bal["diff_status"] == "unbalanced":
        reasons.append(f"The trial balance does not balance: debit and credit differ by {bal['diff_text']}.")
    if ctx["unconfirmed"]:
        reasons.append(f"{len(ctx['unconfirmed'])} ledger(s) are not confirmed on the Mapping screen.")
    if ctx["wrong_stmt"]:
        reasons.append(f"{len(ctx['wrong_stmt'])} ledger(s) are mapped to a statement-only line (the equity statement and the "
                       f"receipts and payments account are not mapped from the trial balance); remap: {', '.join(ctx['wrong_stmt'][:5])}.")
    open_adv = [L for L in ctx["ledgers"] if L["adverse"] and not L["decision"]]
    if open_adv:
        reasons.append(f"{len(open_adv)} ledger(s) carry a balance opposite to the nature of their line "
                       f"(asset in credit, liability in debit...). Each must be tied before statements are built: "
                       f"reclassify it, or confirm that it stays netted, with a reason.")
    line_adv = []
    if not open_adv:
        val, _ = _aggregate(ctx)
        for code, v in val.items():
            ln = ctx["lines"][code]
            if v < -ADVERSE_TOL and not _is_signed_line(ln):
                line_adv.append({"code": code, "label": _label(ln), "amount": float(v)})
        heads_sum, signed_heads = {}, _signed_heads(ctx["lines"])
        for code, v in val.items():
            ln = ctx["lines"][code]
            k = (ln["statement"], ln["group"], ln["heading"])
            heads_sum[k] = heads_sum.get(k, ZERO) + v * _gs(ln)
        for (st, grp, hd), v in heads_sum.items():
            if v < -ADVERSE_TOL and (st, grp, hd) not in signed_heads and st in ("BS", "PL"):
                line_adv.append({"code": hd, "label": f"{hd} (after contra lines)", "amount": float(v)})
        if line_adv:
            reasons.append(f"{len(line_adv)} line(s) net to a balance opposite to their nature after netting "
                           f"({', '.join(x['label'] for x in line_adv[:3])}); reclassify the ledgers so the "
                           f"line is not adverse.")
    return {"ok": not reasons, "reasons": reasons, "tb": bal, "unconfirmed": len(ctx["unconfirmed"]),
            "adverse_open": len(open_adv), "adverse_tied": sum(1 for L in ctx["ledgers"] if L["adverse"] and L["decision"]),
            "adverse_lines": line_adv}


# ------------------------------------------------------------------------------------------------- tools: gate
@tool("statements.gate", "read", "Whether statements can be built, and what blocks them")
def gate(eng_id: int, actor=None):
    e = _eng_or_403(eng_id, actor)
    ctx = _load(eng_id, e)
    return _gate(eng_id, ctx)


@tool("statements.adverse_list", "read", "Ledgers whose balance is opposite to their line's nature, and their tie")
def adverse_list(eng_id: int, actor=None):
    e = _eng_or_403(eng_id, actor)
    ctx = _load(eng_id, e)
    out = []
    for L in ctx["ledgers"]:
        if not L["adverse"]:
            continue
        actual = "DR" if L["final"] > 0 else "CR"
        cands = [{"code": c, "label": _label(ln)} for c, ln in ctx["lines"].items()
                 if ln["statement"] in STATEMENTS_USED and (ln.get("normal_balance") or "DR") == actual]
        out.append({"tb_line_id": L["tb_line_id"], "ledger_name": L["name"], "group_name": L["group"],
                    "amount": float(L["final"]), "balance_side": actual, "code": L["ln"]["code"],
                    "label": _label(L["ln"]), "expected_side": L["ln"].get("normal_balance") or "DR",
                    "decision": L["decision"]["decision"] if L["decision"] else None,
                    "reason": L["decision"]["reason"] if L["decision"] else None,
                    "decided_by": L["decision"]["decided_by"] if L["decision"] else None,
                    "candidates": cands})
    return {"rows": out, "open": sum(1 for r in out if not r["decision"])}


@tool("statements.adverse_resolve", "write", "Tie an adverse ledger balance: reclassify it, or confirm it stays netted")
def adverse_resolve(eng_id: int, tb_line_id: int, action: str, reason: str, code: str = None, actor=None):
    e = _eng_or_403(eng_id, actor)
    ctx = _load(eng_id, e)
    L = next((x for x in ctx["ledgers"] if x["tb_line_id"] == tb_line_id and x["adverse"]), None)
    if L is None:
        raise ValueError("That ledger has no adverse balance to tie (or it is not mapped and confirmed)")
    reason = (reason or "").strip()
    if len(reason) < MIN_REASON:
        raise ValueError("Give the reason for the classification (a few words at least)")
    if action == "reclass":
        tgt = ctx["lines"].get(code or "")
        if not tgt or tgt["statement"] not in STATEMENTS_USED:
            raise ValueError("Pick a balance sheet or profit and loss line from the master")
        want = "DR" if L["final"] > 0 else "CR"
        if (tgt.get("normal_balance") or "DR") != want:
            raise ValueError(f"That line normally carries a {tgt.get('normal_balance')} balance; this ledger is in "
                             f"{want}. Pick a line of the same nature, or confirm netting instead")
        from . import mapping  # local: mapping imports intake, which is already loaded
        with db.tx():
            mapping.confirm(eng_id, tb_line_id, code, actor=actor)
            db.x("DELETE FROM adverse_decision WHERE eng_id=? AND tb_line_id=?", (eng_id, tb_line_id))
            db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) "
                 "VALUES (?,?,?,?,?,?,?,?,?,?)", (eng_id, "mapping", tb_line_id, "adverse_reclass", L["ln"]["code"],
                                                   code, actor, None, reason, _now()))
        return {"ok": True, "action": "reclass", "code": code}
    if action == "net":
        with db.tx():
            db.x("INSERT OR REPLACE INTO adverse_decision(eng_id, tb_line_id, decision, mapped_code, amount, reason, "
                 "decided_by, decided_at) VALUES (?,?,?,?,?,?,?,?)",
                 (eng_id, tb_line_id, "net", L["ln"]["code"], float(L["final"]), reason, actor, _now()))
            db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) "
                 "VALUES (?,?,?,?,?,?,?,?,?,?)", (eng_id, "adverse_decision", tb_line_id, "net", None,
                                                   f"{L['ln']['code']}:{L['final']}", actor, None, reason, _now()))
        return {"ok": True, "action": "net"}
    raise ValueError("Action must be 'reclass' or 'net'")


# ------------------------------------------------------------------------------------------------- compute
def _q(x, div):
    return float((x / div).quantize(Decimal("0.01"), rounding=ROUND_HALF_UP))


def _py_adverse(pk, lines):
    """Prior-year lines or headings that net the wrong way (the current-year gate does not see the prior year)."""
    bad, signed_heads = [], _signed_heads(lines)
    signed_bs = {(g, h) for st, g, h in signed_heads if st == "BS"}
    for code, v in pk["val"].items():
        ln = lines[code]
        if v < -ADVERSE_TOL and not _is_signed_line(ln):
            bad.append(f"{ln['heading']} \u2014 {ln['sub_heading']}")
    for k, h in pk["heads"].items():
        if h["amount"] < -ADVERSE_TOL and (k[1], k[2]) not in signed_bs:
            bad.append(f"{k[2]} (after contra lines)")
    return sorted(set(bad))


def stamp(eng_id):
    """Fingerprint of everything the statements depend on: the TB (by stable ledger key, so a re-import of the same
    file keeps it), mappings, prior-year column, adverse ties and the fixed asset register."""
    import hashlib
    parts = {
        "tb": db.q("SELECT t.ledger_key, t.ledger_name, t.group_name, t.opening, t.final_closing, t.py_final, m.code, m.status "
                   "FROM tb_line t LEFT JOIN mapping m ON m.tb_line_id=t.id WHERE t.eng_id=? ORDER BY t.ledger_key, t.ledger_name, t.id", (eng_id,)),
        "adv": db.q("SELECT t.ledger_key, a.decision, a.mapped_code, a.amount FROM adverse_decision a JOIN tb_line t ON t.id=a.tb_line_id "
                    "WHERE a.eng_id=? ORDER BY t.ledger_key", (eng_id,)),
        "fa": db.q("SELECT kind, description, cost_open, accdep_open, add_cost, add_date, del_cost, del_accdep, del_date, proceeds, "
                   "life_years, residual_pct, method, it_rate_key FROM fa_asset WHERE eng_id=? ORDER BY id", (eng_id,)),
        "fb": db.q("SELECT rate_key, wdv_open, proceeds FROM fa_block WHERE eng_id=? ORDER BY rate_key", (eng_id,)),
        "fp": db.q("SELECT kind, amount FROM fa_post WHERE eng_id=? ORDER BY entry_no", (eng_id,)),
    }
    # added only when present, so engagements without EPS facts or tax inputs keep their earlier stamp
    eps = db.q("SELECT key, value FROM fact WHERE eng_id=? AND key LIKE 'eps!_%' ESCAPE '!' ORDER BY key", (eng_id,))
    if eps:
        parts["eps"] = eps
    pyo = db.q("SELECT ledger_key, py_opening FROM tb_line WHERE eng_id=? AND py_opening IS NOT NULL ORDER BY ledger_key, id", (eng_id,))
    if pyo:
        parts["pyo"] = pyo
    cfa = db.q("SELECT year, description, from_activity, from_line, to_activity, amount FROM cfs_adjustment WHERE eng_id=? ORDER BY id", (eng_id,))
    if cfa:
        parts["cfa"] = cfa
    tax = db.q("SELECT * FROM tax_setting WHERE eng_id=?", (eng_id,)) + db.q("SELECT * FROM tax_item WHERE eng_id=? ORDER BY id", (eng_id,))
    if tax:
        parts["tax"] = [{k: v for k, v in r.items() if k not in ("actor", "updated")} for r in tax]
    e = db.q1("SELECT * FROM engagement WHERE id=?", (eng_id,))
    if e:
        from . import client as _client
        mode = _client.master_settings(e["client_id"])["cfs_mode"]
        if mode != "auto":
            parts["cfs"] = mode
    return hashlib.sha256(json.dumps(parts, sort_keys=True, default=str).encode()).hexdigest()[:24]


def fs_hash(eng_id):
    """Fingerprint of the statements as generated (figures, labels, notes): units, layout and notes mode all show in it."""
    import hashlib
    rows = db.q("SELECT statement, head, label, amount, py_amount, sort_order FROM fs_line WHERE eng_id=? ORDER BY sort_order", (eng_id,))
    notes = db.q("SELECT code, body FROM note WHERE eng_id=? ORDER BY id", (eng_id,))
    return hashlib.sha256(json.dumps([rows, notes], sort_keys=True, default=str).encode()).hexdigest()[:24]


def fs_current(eng_id):
    """(ok, reason): the saved statements were generated from the present TB and all tie-outs passed."""
    r = db.q1("SELECT value FROM fact WHERE eng_id=? AND key='_fs_stamp'", (eng_id,))
    if not r:
        return False, "Statements have not been generated"
    s = json.loads(r["value"])
    if s["stamp"] != stamp(eng_id):
        return False, "The trial balance or mapping changed after the statements were generated; generate again"
    if not s["ties_ok"]:
        return False, "The last generated statements have a failing tie-out"
    return True, ""


def _build(ctx, units, py=False, full_notes=True, pyo=False):
    """One pass over the TB. py=True re-runs it on the prior-year column, pyo=True on the prior year's opening
    balances (only its balance sheet is used, as the cash flow's starting point). Every heading is emitted (show-all)
    so the passes have identical row structure; _merge prunes rows that are nil in both years."""
    if pyo:
        ctx = dict(ctx)
        ctx["ledgers"] = [dict(L, final=(L["py_open"] or ZERO), norm=(L["py_open"] or ZERO) * L["sign"], opening=ZERO)
                          for L in ctx["ledgers"]]
    elif py:
        ctx = dict(ctx)
        ctx["ledgers"] = [dict(L, final=(L["py"] or ZERO), norm=(L["py"] or ZERO) * L["sign"], opening=ZERO)
                          for L in ctx["ledgers"]]
    div = Decimal(UNITS[units])
    lines, fmt = ctx["lines"], ctx["fmt"]
    div2 = fmt == "DIV2"
    val, led = _aggregate(ctx)
    V = lambda code: val.get(code, ZERO)  # noqa: E731

    def lsum(stmt, pred):
        return sum((V(c) * _gs(ln) for c, ln in lines.items() if ln["statement"] == stmt and pred(ln)), ZERO)

    income = lsum("PL", lambda ln: ln["group"] == "Income")
    expenses = lsum("PL", lambda ln: ln["group"] in EXP_GROUPS)
    remun = lsum("PL", lambda ln: ln["group"] == "Partners' remuneration")
    approp = lsum("PL", lambda ln: ln["group"] == "Appropriation of profit")
    exceptional = lsum("PL", lambda ln: ln["group"].startswith("Exceptional"))
    tax = lsum("PL", lambda ln: ln["group"] == "Tax expense")
    disc = lsum("PL", lambda ln: ln["group"].lower().startswith("discontinu"))
    pbt_pre = income - expenses
    pbt = pbt_pre - exceptional
    pbt_rem = pbt - remun                  # after partners' remuneration (LLP, partnership)
    pat_cont = pbt_rem - tax
    pat = pat_cont + disc - approp          # after appropriation (partnership)
    oci = lsum("OCI", lambda ln: True)
    tci = pat + oci
    profit_signed = -sum((L["final"] for L in ctx["ledgers"] if L["ln"]["statement"] == "PL"), ZERO)
    oci_signed = -sum((L["final"] for L in ctx["ledgers"] if L["ln"]["statement"] == "OCI"), ZERO)

    # derived equity items: nominal ledgers in the TB are folded into equity by code, never typed
    eq_head = EQ_HEAD[fmt]
    pl_name = PL_TITLE.get(fmt, "Statement of Profit and Loss")
    derived = [(("Surplus / (deficit) for the year (from Income and Expenditure Account)" if fmt in PL_TITLE
                 else f"Profit for the year (from {pl_name})"), pat)]
    if div2:
        derived.append(("Other comprehensive income for the year", oci))

    # ---------------- Balance sheet
    bs_lines = sorted([ln for ln in lines.values() if ln["statement"] == "BS"], key=lambda x: x["order"])
    heads = {}  # (side, group, heading) -> info
    for ln in bs_lines:
        k = (ln["side"], ln["group"], ln["heading"])
        h = heads.setdefault(k, {"side": ln["side"], "group": ln["group"], "heading": ln["heading"], "current": ln["current"],
                                  "note": ln["note"], "amount": ZERO, "subs": [], "order": ln["order"]})
        h["amount"] += V(ln["code"]) * _gs(ln)
        h["subs"].append(ln)
    for k, h in heads.items():
        if k[2] == eq_head:
            h["amount"] += sum((d[1] for d in derived), ZERO)
            h["derived"] = derived

    def side_rows(side, title):
        rows, total = [], ZERO
        rows.append({"kind": "sec", "label": title})
        items = [h for h in sorted(heads.values(), key=lambda x: x["order"]) if h["side"] == side]
        parents = []
        for h in items:
            par = h["group"] if h["current"] is None else (
                ("Non-current " if h["current"] is False else "Current ") + ("assets" if side == "ASSETS" else "liabilities"))
            if not parents or parents[-1]["label"] != par:
                parents.append({"label": par, "items": []})
            parents[-1]["items"].append(h)
        for p in parents:
            shown = p["items"]
            if not shown:
                continue
            rows.append({"kind": "group", "label": p["label"][:1].upper() + p["label"][1:]})
            ptot = ZERO
            for h in shown:
                rows.append({"kind": "line", "label": h["heading"] + _fin_tag(h["group"]),
                             "note": h["note"], "amount": _q(h["amount"], div)})
                ptot += h["amount"]
            rows.append({"kind": "sub", "label": f"Total {p['label'].lower()}", "amount": _q(ptot, div)})
            total += ptot
        rows.append({"kind": "total", "label": f"Total {title.lower()}", "amount": _q(total, div)})
        return rows, total

    el_rows, el_total = side_rows("EQUITY_LIAB", "Equity and liabilities")
    as_rows, as_total = side_rows("ASSETS", "Assets")
    bs = {"title": "Balance Sheet", "rows": (as_rows + el_rows) if div2 else (el_rows + as_rows)}  # Div II: assets first

    # ---------------- Profit and loss
    pl_lines = sorted([ln for ln in lines.values() if ln["statement"] == "PL"], key=lambda x: x["order"])
    pl_heads = {}
    for ln in pl_lines:
        h = pl_heads.setdefault((ln["group"], ln["heading"]), {"group": ln["group"], "heading": ln["heading"], "note": ln["note"],
                                                               "amount": ZERO, "subs": [], "nature": ln.get("normal_balance"),
                                                               "order": ln["order"]})
        h["amount"] += V(ln["code"]) * _gs(ln)
        h["subs"].append(ln)

    def pl_group(pred):
        return [h for h in sorted(pl_heads.values(), key=lambda x: x["order"]) if pred(h["group"])]

    pl_rows = []

    def add_heads(hs):
        for h in hs:
            pl_rows.append({"kind": "line", "label": h["heading"], "note": h["note"], "amount": _q(h["amount"], div)})

    pl_rows.append({"kind": "sec", "label": "Income"})
    add_heads(pl_group(lambda g: g == "Income"))
    pl_rows.append({"kind": "sub", "label": "Total income", "amount": _q(income, div)})
    pl_rows.append({"kind": "sec", "label": "Expenditure" if fmt in PL_TITLE else "Expenses"})
    add_heads(pl_group(lambda g: g in EXP_GROUPS))
    pl_rows.append({"kind": "sub", "label": "Total expenditure" if fmt in PL_TITLE else "Total expenses", "amount": _q(expenses, div)})
    pl_rows.append({"kind": "total", "label": "Surplus / (deficit) before exceptional items and tax" if fmt in PL_TITLE else "Profit before exceptional items and tax",
                    "amount": _q(pbt_pre, div)})
    ex = pl_group(lambda g: g.startswith("Exceptional"))
    if ex:
        add_heads(ex)
    rem_h = pl_group(lambda g: g == "Partners' remuneration")
    if rem_h:
        pl_rows.append({"kind": "total", "label": "Profit before partners' remuneration and tax", "amount": _q(pbt, div)})
        add_heads(rem_h)
    pl_rows.append({"kind": "total", "label": "Surplus / (deficit) before tax" if fmt in PL_TITLE else "Profit before tax", "amount": _q(pbt_rem, div)})
    tx_h = pl_group(lambda g: g == "Tax expense")
    if tx_h:
        add_heads(tx_h)
    pl_rows.append({"kind": "total", "label": "Profit for the year from continuing operations", "amount": _q(pat_cont, div)})
    dh = pl_group(lambda g: g.lower().startswith("discontinu"))
    if dh:
        pl_rows.append({"kind": "sec", "label": "Discontinued operations"})
        add_heads(dh)
    ap_h = pl_group(lambda g: g == "Appropriation of profit")
    if ap_h:
        pl_rows.append({"kind": "total", "label": "Profit available for appropriation", "amount": _q(pat + approp, div)})
        add_heads(ap_h)
    pl_rows.append({"kind": "total", "label": "Surplus / (deficit) for the year" if fmt in PL_TITLE else "Profit for the year", "amount": _q(pat, div)})
    pl = {"title": pl_name, "rows": pl_rows}

    statements = {"BS": bs, "PL": pl}

    # ---------------- OCI (Division II)
    if div2:
        oci_rows = [{"kind": "sec", "label": "Other comprehensive income"}]
        heads_oci = {}
        for ln in sorted([x for x in lines.values() if x["statement"] == "OCI"], key=lambda x: x["order"]):
            h = heads_oci.setdefault(ln["heading"], {"amount": ZERO})
            h["amount"] += V(ln["code"]) * _gs(ln)
        for name, h in heads_oci.items():
            oci_rows.append({"kind": "line", "label": name, "amount": _q(h["amount"], div)})
        oci_rows.append({"kind": "sub", "label": "Other comprehensive income for the year", "amount": _q(oci, div)})
        oci_rows.append({"kind": "sub", "label": "Profit for the year", "amount": _q(pat, div)})
        oci_rows.append({"kind": "total", "label": "Total comprehensive income for the year", "amount": _q(tci, div)})
        statements["OCI"] = {"title": "Statement of Other Comprehensive Income", "rows": oci_rows}

    # ---------------- Notes (one per note number; detail from ledgers)
    notes_map = {}
    for k, h in heads.items():
        _add_note(notes_map, h["note"], h["heading"], h["subs"], led, val, h.get("derived"), div, "BS", h["amount"], full_notes)
    for k, h in pl_heads.items():
        _add_note(notes_map, h["note"], h["heading"], h["subs"], led, val, None, div, "PL", h["amount"], full_notes)
    notes = sorted([n for n in notes_map.values() if n["total_exact"] != ZERO or n["face_exact"] != ZERO], key=lambda n: n["no"])

    # ---------------- SOCE (Division II)
    warnings = []
    if div2:
        def eq_ledgers(head):
            return [L for L in ctx["ledgers"] if L["ln"]["statement"] == "BS" and L["ln"]["heading"] == head]
        soce_chk = {h: sum((L["norm"] for L in eq_ledgers(h)), ZERO)
                    for h in ("Equity share capital", "Instruments entirely equity in nature")}
        closing = sum((L["norm"] for L in eq_ledgers("Other equity")), ZERO) + pat + oci
        statements["SOCE"] = {"title": "Statement of Changes in Equity", "rows": []}     # filled by _soce, both years
        soce_equity_total = sum(soce_chk.values(), ZERO) + closing
        bs_equity_total = sum((h["amount"] for h in heads.values() if h["group"] == "Equity"), ZERO)
        soce_oci = oci
    # ---------------- tie-outs
    tol = intake.tolerance()
    ties = []

    def tie(name, left, right, what, tolerance=ZERO):
        ties.append({"name": name, "what": what, "left": float(left), "right": float(right),
                      "diff": float(left - right), "ok": abs(left - right) <= tolerance})

    tie("bs_balances", as_total, el_total, "Total assets = total equity and liabilities", tol)
    if not py:
        covered = sum((L["final"] for L in ctx["ledgers"]), ZERO)
        all_tb = sum((_d(r["final_closing"]) for r in db.q("SELECT final_closing FROM tb_line WHERE eng_id=?", (ctx["e"]["id"],))), ZERO)
        tie("ledgers_cover_tb", covered, all_tb, "Mapped ledgers add up to the trial balance total")
    tie("profit_ties", profit_signed, pat, "Profit per Statement of Profit and Loss = profit from the TB's P&L ledgers")
    nbad = [n for n in notes if n["total_exact"] != n["face_exact"]]
    ties.append({"name": "note_totals", "what": "Every note total = its face line", "left": len(notes) - len(nbad),
                  "right": len(notes), "diff": float(len(nbad)), "ok": not nbad})
    if div2:
        tie("soce_equity", soce_equity_total, bs_equity_total, "Statement of changes in equity closing = Balance Sheet equity")
        tie("oci_ties", soce_oci, oci_signed, "OCI per statement = OCI ledgers in the TB")
    if units != "rupees":
        warnings.append(f"Amounts are shown in {units}, rounded to 2 decimals per line; totals are computed on unrounded "
                        f"figures, so a column may differ from the sum of its rounded lines by a small amount.")
    warnings.append("Prior-year column, cash flow statement and EPS are not part of this stage (S4/S10, and EPS needs share data).")
    plcls = {}
    for c, ln in lines.items():
        if ln["statement"] == "PL" and (ln["group"] in ("Income",) + EXP_GROUPS + ("Partners' remuneration",) or ln["group"].startswith("Exceptional")):
            plcls[ln["cf_class"]] = plcls.get(ln["cf_class"], ZERO) + V(c) * _gs(ln) * (1 if ln["group"] == "Income" else -1)
    pack = {"heads": {k: {"amount": h["amount"], "cls": h["subs"][0]["cf_class"], "side": h["side"], "label": h["heading"] + _fin_tag(h["group"]),
                          "derived": sum((d[1] for d in h.get("derived", [])), ZERO)} for k, h in heads.items()},
            "val": val, "led": led, "lines": lines, "plcls": plcls, "pbt": pbt_rem, "approp": approp, "pat": pat, "pat_cont": pat_cont, "disc": disc, "tax": tax, "oci": oci}
    return {"pack": pack, "statements": statements, "notes_raw": notes, "notes": [_note_out(n, div) for n in notes], "tie_outs": ties, "warnings": warnings,
            "totals": {"profit_for_year": _q(pat, div), "total_assets": _q(as_total, div),
                       "total_equity_liabilities": _q(el_total, div)}}


def _fin_tag(group):
    g = group or ""
    return " [financial assets]" if "Financial assets" in g else " [financial liabilities]" if "Financial liabilities" in g else ""


def _add_note(notes_map, no, heading, subs, led, val, derived, div, stmt, face, full=True):
    if no is None:
        return
    n = notes_map.setdefault(no, {"no": no, "titles": [], "rows": [], "total_exact": ZERO, "face_exact": ZERO})
    if heading not in n["titles"]:
        n["titles"].append(heading)
    n["face_exact"] += face
    for ln in subs:
        ls = led.get(ln["code"], [])
        g = _gs(ln)
        v = val.get(ln["code"], ZERO) * g
        blank = v == ZERO and not ls
        if blank and not full:
            continue
        n["rows"].append({"label": ln["sub_heading"], "amount": v, "blank": blank,
                          "ledgers": [(L["name"], L["norm"] * g) for L in ls]})
        n["total_exact"] += v
    for label, v in derived or []:
        if v != ZERO:
            n["rows"].append({"label": label, "amount": v, "ledgers": []})
            n["total_exact"] += v


def _note_out(n, div):
    return {"no": n["no"], "title": " / ".join(n["titles"]), "total": _q(n["total_exact"], div), "face": _q(n["face_exact"], div),
            "rows": [{"label": r["label"], "amount": None if r.get("blank") else _q(r["amount"], div),
                      "ledgers": [{"name": a, "amount": _q(b, div)} for a, b in r["ledgers"]]} for r in n["rows"]]}


# ------------------------------------------------------------------------------------------------- merge, prune
def _prune(rows):
    """Drop rows that are nil in both years, then group / subtotal blocks left with no line."""
    keep = [r for r in rows if not (r["kind"] == "line" and not r.get("amount") and not r.get("py_amount"))]
    out, i = [], 0
    while i < len(keep):
        r = keep[i]
        if r["kind"] == "group":
            j = i + 1
            while j < len(keep) and keep[j]["kind"] == "line":
                j += 1
            if j == i + 1:  # no line under this group
                i = j + 1 if j < len(keep) and keep[j]["kind"] == "sub" else j
                continue
        if r["kind"] == "sec" and (i + 1 >= len(keep) or keep[i + 1]["kind"] in ("sec", "total")):
            i += 1
            continue
        out.append(r)
        i += 1
    return out


def _merge(cy, py):
    for key, st in cy["statements"].items():
        pst = py["statements"].get(key) if py else None
        if pst and key != "SOCE" and len(pst["rows"]) == len(st["rows"]):
            for r, pr in zip(st["rows"], pst["rows"]):
                if "amount" in r:
                    r["py_amount"] = pr.get("amount")
        if key != "SOCE":
            st["rows"] = _prune(st["rows"])
    notes = {n["no"]: n for n in cy["notes"]}
    for n in (py["notes"] if py else []):
        m = notes.setdefault(n["no"], {"no": n["no"], "title": n["title"], "total": 0.0, "face": 0.0, "rows": []})
        m["py_total"], m["py_face"] = n["total"], n["face"]
        by = {r["label"]: r for r in m["rows"]}
        for r in n["rows"]:
            if r["label"] not in by:
                nr = {"label": r["label"], "amount": 0.0, "ledgers": []}
                m["rows"].append(nr)
                by[r["label"]] = nr
            by[r["label"]]["py_amount"] = r["amount"]
    # a note whose face line rounds to nil in both years has no face line left to refer to
    return [n for _, n in sorted(notes.items()) if n.get("face") or n.get("py_face") or n.get("total") or n.get("py_total")]


def _renumber(cy, notes, start):
    """Sequential note numbers in order of the notes shown (the master numbers have gaps when a heading is nil)."""
    order = sorted({n["no"] for n in notes})
    new = {old: start + i for i, old in enumerate(order)}
    for k, st in cy["statements"].items():
        for r in st["rows"]:
            if r.get("note") in new:
                r["note"] = new[r["note"]]
    for n in notes:
        n["no"] = new[n["no"]]
    return notes


# ------------------------------------------------------------------------------------------------- SOCE
SOCE_OPEN, SOCE_END = "Balance at the beginning of the year", "Balance at the end of the year"
SOCE_UNEXPLAINED = "Unexplained difference"
SOCE_NO_OPENING = "Opening balance not in the trial balance (shown as a movement)"


def _soce_year(ctx, year, pat, oci):
    """Equity movements for one year from the TB. Opening comes from the TB's opening column, else from the prior
    column (last year's closing; for the prior year, the 'Opening PY' column). The retained-earnings ledger of a TB
    whose profit and loss is not yet closed already holds the opening balance, less any dividend booked to it."""
    cy = year == "cy"
    col_open = cy and any(L["opening"] != ZERO for L in ctx["ledgers"])
    prior_avail = ctx["has_py"] if cy else ctx["has_py_open"]

    def close_of(L):
        return (L["final"] if cy else (L["py"] or ZERO)) * L["sign"]

    def prior_of(L):
        if col_open:
            return L["opening"] * L["sign"]
        v = L["py"] if cy else L["py_open"]
        return None if v is None else v * L["sign"]

    def eq(head):
        return [L for L in ctx["ledgers"] if L["ln"]["statement"] == "BS" and L["ln"]["heading"] == head]

    caps = []
    for tag, head in (("A. Equity share capital", "Equity share capital"),
                      ("B. Instruments entirely equity in nature", "Instruments entirely equity in nature")):
        c = {"opening": ZERO, "change": ZERO, "gap": ZERO, "closing": ZERO}
        for L in eq(head):
            cl, op = close_of(L), prior_of(L)
            c["closing"] += cl
            if op is None:
                c["gap"] += cl
            else:
                c["opening"] += op
                c["change"] += cl - op
        caps.append((tag, c))
    o = {"opening": ZERO, "pat": pat, "oci": oci, "div": ZERO, "issue": ZERO, "transfer": ZERO, "gap": ZERO}
    for L in eq("Other equity"):
        cl = close_of(L)
        if col_open:
            o["opening"] += L["opening"] * L["sign"]
            o["transfer"] += cl - L["opening"] * L["sign"]
        elif L["ln"]["cf_class"] == "PROFIT":
            o["div" if "dividend" in L["name"].lower() else "opening"] += cl
        else:
            op = prior_of(L)
            if op is None:
                o["gap"] += cl
            else:
                o["opening"] += op
                o["issue" if L["ln"]["cf_class"] == "FINANCING" else "transfer"] += cl - op
    o["closing"] = sum((L["norm"] if cy else (L["py"] or ZERO) * L["sign"] for L in eq("Other equity")), ZERO) + pat + oci
    return {"caps": caps, "other": o, "prior_avail": prior_avail or col_open}


def _soce(ctx, cy_pack, py_pack, div):
    """Statement of changes in equity, current and prior year. -> (statement, warnings, findings)."""
    ys = [("cy", _soce_year(ctx, "cy", cy_pack["pat"], cy_pack["oci"]))]
    if py_pack:
        ys.append(("py", _soce_year(ctx, "py", py_pack["pat"], py_pack["oci"])))
    rows, warnings, findings = [], [], []

    def gap_label(y):
        return SOCE_UNEXPLAINED if y["prior_avail"] else SOCE_NO_OPENING

    def row(kind, label, vals):
        r = {"kind": kind, "label": label, "amount": None if vals[0] is None else _q(vals[0], div)}
        if len(vals) > 1:
            r["py_amount"] = None if vals[1] is None else _q(vals[1], div)
        rows.append(r)

    for i, (tag, _) in enumerate(ys[0][1]["caps"]):
        cs = [y["caps"][i][1] for _, y in ys]
        if all(c["closing"] == ZERO and c["opening"] == ZERO for c in cs):
            continue
        rows.append({"kind": "sec", "label": tag})
        unknown = [c["gap"] != ZERO and c["opening"] == ZERO for c in cs]     # no opening at all: blank, not nil
        row("line", SOCE_OPEN, [None if u else c["opening"] for c, u in zip(cs, unknown)])
        row("line", "Changes during the year (issues, buy-backs)", [None if u else c["change"] for c, u in zip(cs, unknown)])
        for (yk, y), c in zip(ys, cs):
            if c["gap"] != ZERO:
                row("line", gap_label(y), [c["gap"] if k == yk else None for k, _ in ys])
        row("total", SOCE_END, [c["closing"] for c in cs])
    os_ = [y["other"] for _, y in ys]
    rows.append({"kind": "sec", "label": "C. Other equity" if any(r["kind"] == "sec" and r["label"].startswith("B.") for r in rows) else "B. Other equity"})
    row("line", SOCE_OPEN, [o["opening"] for o in os_])
    row("line", "Profit for the year", [o["pat"] for o in os_])
    row("line", "Other comprehensive income for the year", [o["oci"] for o in os_])
    for key, label in (("div", "Dividends"), ("issue", "Issue of shares, warrants and other capital transactions"),
                       ("transfer", "Transfers and other movements in reserves")):
        if any(o[key] != ZERO for o in os_):
            row("line", label, [o[key] for o in os_])
    for yk, y in ys:
        gap = y["other"]["gap"] + sum((c["gap"] for _, c in y["caps"]), ZERO)
        if gap == ZERO:
            continue
        if y["other"]["gap"] != ZERO:
            row("line", gap_label(y), [y["other"]["gap"] if k == yk else None for k, _ in ys])
        yr = "current year" if yk == "cy" else "prior year"
        if y["prior_avail"]:
            findings.append(f"Statement of changes in equity ({yr}): {_q(gap, div):,.2f} of closing equity has no opening "
                            f"balance in the trial balance and is shown as an unexplained difference.")
        else:
            warnings.append(f"The trial balance has no opening balances for the {yr}, so equity components other than "
                            f"retained earnings cannot be split into opening and movement ({_q(gap, div):,.2f} shown as a "
                            f"movement). Add the " + ("opening or prior-year column" if yk == "cy" else "'Opening PY' column")
                            + " to the TB.")
    row("total", SOCE_END, [o["closing"] for o in os_])
    return {"title": "Statement of Changes in Equity", "rows": rows}, warnings, findings


def _soce_findings(eng_id, findings):
    """One open finding per unexplained SOCE difference; replaced on each generate."""
    db.x("DELETE FROM finding WHERE eng_id=? AND source='statements' AND code='SOCE_UNEXPLAINED' AND status='open'", (eng_id,))
    for f in findings:
        db.x("INSERT INTO finding(eng_id, source, code, severity, title, detail, status, updated) VALUES (?,?,?,?,?,?,'open',?)",
             (eng_id, "statements", "SOCE_UNEXPLAINED", "warning", "Unexplained difference in changes in equity", f, _now()))


# ------------------------------------------------------------------------------------------------- cash flow
CF_ACTIVITIES = {"OPERATING": "A.", "INVESTING": "B.", "FINANCING": "C."}


def _cfs(cy, py, div, div2, adjustments=()):
    """Indirect cash flow (AS 3 / Ind AS 7) from two balance sheets and the year's profit. Each master LINE is
    classified by its own cf_class (headings can mix classes). The reconciliation to balance-sheet cash is a tie-out.
    `adjustments` are the preparer's cash flow adjustments (cfs_adjustment rows) for non-cash items the two balance
    sheets cannot show; each moves an amount between activities, so net cash is unchanged."""
    c, p = cy["pack"], py["pack"]
    lines, vc, vp = c["lines"], c["val"], p["val"]
    eq_heads = {k for k, h in c["heads"].items() if h["derived"] != ZERO or k[2] in ("Reserves and surplus", "Other equity")}
    # movement per (class, side, label) in each line's own heading direction
    mv, cash_cy, cash_py = {}, ZERO, ZERO
    head_cls = {}
    for ln in sorted(lines.values(), key=lambda x: x["order"]):
        if ln["statement"] == "BS" and ln["cf_class"] not in ("NONE", "OPERATING_NONCASH"):
            head_cls.setdefault((ln["side"], ln["group"], ln["heading"]), ln["cf_class"])
    for code, ln in lines.items():
        if ln["statement"] != "BS":
            continue
        k = (ln["side"], ln["group"], ln["heading"])
        cls = ln["cf_class"]
        if cls in ("NONE", "OPERATING_NONCASH"):      # contra lines (accumulated depreciation, allowances) follow their heading
            cls = head_cls.get(k, cls)
        if cls == "PROFIT":                            # e.g. an AOP's members' fund: equity and liabilities finance the entity
            cls = "FINANCING" if ln["side"] == "EQUITY_LIAB" and ln["current"] is None else "OPERATING_WC"
        a, b = vc.get(code, ZERO) * _gs(ln), vp.get(code, ZERO) * _gs(ln)
        if cls == "CASH":
            cash_cy += a
            cash_py += b
        if k in eq_heads:
            continue
        key = (cls, ln["side"], ln["heading"] + _fin_tag(ln["group"]))
        mv[key] = mv.get(key, ZERO) + (a - b)
    eq_other = sum(((c["heads"][k]["amount"] - c["heads"][k]["derived"]) - p["heads"][k]["amount"] for k in eq_heads), ZERO)

    def tot(cls, side):
        return sum((v for (cl, sd, _), v in mv.items() if cl == cls and sd == side), ZERO)

    rows = []
    adj_by = {k: [] for k in CF_ACTIVITIES}
    for a in adjustments:
        amt = _d(a["amount"])
        adj_by[a["from_activity"]].append((f"Adjustment: {a['description']}", -amt))
        adj_by[a["to_activity"]].append((f"Adjustment: {a['description']}", amt))

    def section(title, items, total_label):
        t = ZERO
        rows.append({"kind": "sec", "label": title})
        items = list(items) + adj_by[next(k for k, p in CF_ACTIVITIES.items() if title.startswith(p))]
        for lab, amt in items:
            if amt != ZERO:
                rows.append({"kind": "line", "label": lab, "amount": _q(amt, div)})
            t += amt
        rows.append({"kind": "total", "label": total_label, "amount": _q(t, div)})
        return t

    pl = c["plcls"]
    wc = []
    for (cl, sd, lab), d in mv.items():
        if cl == "OPERATING_WC" and d != ZERO:
            wc.append((("(Increase) / decrease in " if sd == "ASSETS" else "Increase / (decrease) in ") + lab.lower(),
                       -d if sd == "ASSETS" else d))
    ops = [("Profit before tax", c["pbt"]), ("Profit from discontinued operations", c["disc"]),
           ("Add: depreciation, amortisation and impairment", -pl.get("OPERATING_NONCASH", ZERO)),
           ("Add: finance costs", -pl.get("FINANCING", ZERO)),
           ("Less: other income shown under investing activities", -pl.get("INVESTING", ZERO))] + wc
    # OCI is outside profit before tax but its balance-sheet side is not: a remeasurement sits in the provisions
    # movement and its tax in deferred tax, so it is reversed where that movement is (operating), not in investing.
    # Only lines the master classes as INVESTING (instruments through OCI) belong with the investment movement.
    oci_cls = {}
    for cd, ln in lines.items():
        if ln["statement"] == "OCI":
            k = "INVESTING" if ln["cf_class"] == "INVESTING" else "TAX" if ln["cf_class"] == "TAX" else "OPERATING"
            oci_cls[k] = oci_cls.get(k, ZERO) + vc.get(cd, ZERO) * _gs(ln)
    if div2 and oci_cls.get("OPERATING", ZERO) != ZERO:
        ops.append(("Other comprehensive income items (non-cash; part of the provisions movement)", oci_cls["OPERATING"]))
    ops.append(("Income taxes paid (net of refunds)", -(c["tax"] - oci_cls.get("TAX", ZERO) - tot("TAX", "EQUITY_LIAB") + tot("TAX", "ASSETS"))))
    cfo = section("A. Cash flows from operating activities", ops, "Net cash from operating activities")
    inv = [("Purchase / (sale) of property, plant, equipment, intangibles and investments (net)",
            -(tot("INVESTING", "ASSETS") - tot("INVESTING", "EQUITY_LIAB")) + pl.get("OPERATING_NONCASH", ZERO)),
           ("Interest, dividend and other income received", pl.get("INVESTING", ZERO))]
    if div2 and oci_cls.get("INVESTING", ZERO) != ZERO:
        inv.append(("Fair value changes on instruments through other comprehensive income (non-cash)", oci_cls["INVESTING"]))
    cfi = section("B. Cash flows from investing activities", inv, "Net cash from investing activities")
    fin_items = [("Proceeds / (repayment) - " + lab.lower(), d) for (cl, sd, lab), d in mv.items()
                 if cl in ("FINANCING", "NONE") and sd == "EQUITY_LIAB"]
    fin_items += [("(Increase) / decrease in " + lab.lower(), -d) for (cl, sd, lab), d in mv.items() if cl == "FINANCING" and sd == "ASSETS"]
    fin_items.append(("Dividends, share premium and other movements in reserves", eq_other))
    if c.get("approp", ZERO) != ZERO:
        fin_items.append(("Appropriations of profit (drawings, transfers)", -c["approp"]))
    fin_items.append(("Finance costs paid", pl.get("FINANCING", ZERO)))
    cff = section("C. Cash flows from financing activities", fin_items, "Net cash from financing activities")
    net = cfo + cfi + cff
    rows.append({"kind": "total", "label": "Net increase / (decrease) in cash and cash equivalents (A+B+C)", "amount": _q(net, div)})
    rows.append({"kind": "line", "label": "Cash and cash equivalents at the beginning of the year", "amount": _q(cash_py, div)})
    rows.append({"kind": "total", "label": "Cash and cash equivalents at the end of the year", "amount": _q(cash_py + net, div)})
    if adjustments:
        rows.append({"kind": "sec", "label": "Non-cash transactions and reclassifications adjusted above (Ind AS 7.43 / AS 3.40)"})
        for a in adjustments:
            rows.append({"kind": "line", "label": f"{a['description']} ({a['from_activity'].lower()} to {a['to_activity'].lower()}): {a['reason']}",
                         "amount": _q(_d(a["amount"]), div)})
    cf_warn = []
    if pl.get("PROFIT", ZERO) != ZERO and any(ln["group"].startswith("Exceptional") and (vc.get(cd, ZERO) != ZERO)
                                               for cd, ln in lines.items() if ln["statement"] == "PL"):
        cf_warn.append("Exceptional items are treated as operating cash items. If any is non-cash (impairment, write-off), "
                       "the cash flow is misstated: adjust through the register or reclassify the ledger to impairment.")
    if any(ln["heading"] in ("Assets classified as held for sale", "Liabilities directly associated with assets classified as held for sale")
           and (vc.get(cd, ZERO) != vp.get(cd, ZERO)) for cd, ln in lines.items() if ln["statement"] == "BS"):
        cf_warn.append("Held-for-sale balances moved: a reclassification from another line is shown as an investing cash flow. "
                       "Review it; the true cash effect of a reclassification is nil.")
    return {"title": "Cash Flow Statement (indirect method)", "rows": rows}, net, cash_cy - cash_py, cf_warn


def _merge_cf(cy_rows, py_rows):
    """Current-year cash flow rows with the prior year's amounts set by section and label; a line only the prior
    year has is inserted at the end of its section's lines."""
    def sect(rows):
        out, cur = {}, None
        for r in rows:
            if r["kind"] == "sec":
                cur = r["label"]
            out[(cur, r["label"])] = r
        return out
    by = sect(cy_rows)
    out, cur = [dict(r) for r in cy_rows], None
    idx = {}
    for i, r in enumerate(out):
        if r["kind"] == "sec":
            cur = r["label"]
        idx[(cur, r["label"])] = i
        if "amount" in r:
            r["py_amount"] = None
    for key, pr in sect(py_rows).items():
        if key in by:
            out[idx[key]]["py_amount"] = pr.get("amount")
        elif pr["kind"] == "line":
            last = max((i for (sc, _), i in idx.items() if sc == key[0] and out[i]["kind"] in ("line", "sec")), default=len(out) - 1)
            out.insert(last + 1, {"kind": "line", "label": pr["label"], "amount": None if pr.get("amount") is None else 0.0,
                                  "py_amount": pr.get("amount")})
            idx = {k: (i + 1 if i > last else i) for k, i in idx.items()}
            idx[key] = last + 1
    return out


def _cfs_adjustments(eng_id, year):
    return db.q("SELECT * FROM cfs_adjustment WHERE eng_id=? AND year=? ORDER BY id", (eng_id, year))


@tool("cfs.adjustments_list", "read", "Cash flow adjustments for non-cash items the trial balance cannot show")
def cfs_adjustments_list(eng_id: int, actor=None):
    _eng_or_403(eng_id, actor)
    return {"rows": db.q("SELECT id, year, description, from_activity, from_line, to_activity, amount, reason, actor, updated "
                         "FROM cfs_adjustment WHERE eng_id=? ORDER BY year, id", (eng_id,)),
            "activities": list(CF_ACTIVITIES)}


@tool("cfs.adjustments_save", "write", "Add or change a cash flow adjustment (non-cash item or reclassification between activities)")
def cfs_adjustments_save(eng_id: int, description: str, from_activity: str, to_activity: str, amount: float, reason: str,
                         year: str = "CY", from_line: str = None, id: int = None, actor=None):
    _eng_or_403(eng_id, actor)
    description, reason = (description or "").strip(), (reason or "").strip()
    from_activity, to_activity, year = (from_activity or "").upper(), (to_activity or "").upper(), (year or "CY").upper()
    if not description:
        raise ValueError("Describe the adjustment (for example: Right-of-use assets acquired under new leases)")
    if from_activity not in CF_ACTIVITIES or to_activity not in CF_ACTIVITIES:
        raise ValueError(f"Activities must be one of {', '.join(CF_ACTIVITIES)}")
    if from_activity == to_activity:
        raise ValueError("Pick two different activities: the adjustment moves an amount from one to the other")
    if year not in ("CY", "PY"):
        raise ValueError("Year must be CY or PY")
    try:
        amt = float(amount)
    except (TypeError, ValueError):
        raise ValueError("Amount must be a number (in rupees)")
    if amt != amt or amt in (float("inf"), float("-inf")) or amt == 0:
        raise ValueError("Amount must be a non-zero number (in rupees)")
    if len(reason) < MIN_REASON:
        raise ValueError("Give the reason for the adjustment (a few words at least)")
    vals = (year, description[:300], from_activity, (from_line or "").strip()[:200] or None, to_activity, amt, reason[:500], actor, _now())
    with db.tx():
        if id:
            if not db.q1("SELECT id FROM cfs_adjustment WHERE id=? AND eng_id=?", (id, eng_id)):
                raise ValueError("No such cash flow adjustment in this engagement")
            db.x("UPDATE cfs_adjustment SET year=?, description=?, from_activity=?, from_line=?, to_activity=?, amount=?, reason=?, "
                 "actor=?, updated=? WHERE id=? AND eng_id=?", vals + (id, eng_id))
            rid = id
        else:
            rid = db.x("INSERT INTO cfs_adjustment(year, description, from_activity, from_line, to_activity, amount, reason, actor, updated, eng_id) "
                       "VALUES (?,?,?,?,?,?,?,?,?,?)", vals + (eng_id,))
        db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) VALUES (?,?,?,?,?,?,?,?,?,?)",
             (eng_id, "cfs_adjustment", rid, "save", None, f"{year} {from_activity}->{to_activity} {amt}", actor, None, reason, _now()))
    return {"ok": True, "id": rid}


@tool("cfs.adjustments_delete", "write", "Remove a cash flow adjustment")
def cfs_adjustments_delete(eng_id: int, id: int, actor=None):
    _eng_or_403(eng_id, actor)
    with db.tx():
        n = db.x("DELETE FROM cfs_adjustment WHERE id=? AND eng_id=?", (id, eng_id))
        db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) VALUES (?,?,?,?,?,?,?,?,?,?)",
             (eng_id, "cfs_adjustment", id, "delete", None, None, actor, None, "removed", _now()))
    return {"ok": True}


# ------------------------------------------------------------------------------------------------- tool: generate
def cfs_policy(eng_id, e, has_py):
    """Whether the cash flow statement is prepared. The client master's `cfs_mode` decides: mandatory / optional / off, or
    `auto`, which follows the exemption in applicability (small company, OPC, dormant, start-up: optional; otherwise
    mandatory; for other entities the size rule, undetermined meaning optional)."""
    from . import applicability, client as _client
    mode = _client.master_settings(e["client_id"])["cfs_mode"]
    known = mode == "mandatory"
    if mode != "auto":
        eff, why = mode, f"client master sets the cash flow statement to '{mode}'"
    else:
        d = {x["name"]: x for x in applicability.decide(e, applicability.get_facts(eng_id))}.get("cash_flow_required")
        res = d["result"] if d else None
        company = e["entity_type"] in ("COMPANY", "SECTION8")
        if res is True:
            eff, why, known = "mandatory", d["why"], True
        elif res is False:
            eff, why = "optional", d["why"]
        elif company:
            eff, why = "mandatory", "exemption not yet established, so treated as mandatory"
        else:
            eff, why = "optional", (d["why"] if d else "no rule for this entity") + " (treated as optional)"
    produced = eff != "off" and has_py
    if eff == "off":
        why = "switched off in the client master"
    elif not has_py:
        why = "no prior-year column in the trial balance"
    return {"mode": mode, "effective": eff, "produced": produced, "why": why, "required_known": known and eff == "mandatory"}


@tool("statements.generate", "write", "Build the company statements and notes from the TB; refuses while gates are open")
def generate(eng_id: int, units: str = "rupees", layout: str = None, notes_mode: str = "full", actor=None):
    e = _eng_or_403(eng_id, actor)
    if units not in UNITS:
        raise ValueError(f"Units must be one of {', '.join(UNITS)}")
    ctx = _load(eng_id, e)
    g = _gate(eng_id, ctx)
    if not g["ok"]:
        return {"blocked": True, "reasons": g["reasons"], "gate": g}
    if notes_mode not in ("full", "none"):
        raise ValueError("notes_mode must be 'full' or 'none'")
    cy = _build(ctx, units)
    py = _build(ctx, units, py=True) if ctx["has_py"] else None
    notes = _merge(cy, py)
    soce_findings = []
    if "SOCE" in cy["statements"]:
        cy["statements"]["SOCE"], soce_warn, soce_findings = _soce(ctx, cy["pack"], py["pack"] if py else None, Decimal(UNITS[units]))
        cy["warnings"] += soce_warn
    custom = None
    if layout and layout != "standard":
        from . import layout as _lay
        lrow = db.q1("SELECT * FROM layout WHERE client_id=? AND name=?", (e["client_id"], layout))
        if not lrow:
            raise ValueError("No such layout for this client")
        spec = _lay.validate(json.loads(lrow["spec"]), ctx["fmt"])
        if notes_mode == "none":
            spec["notes"] = "none"
        div = Decimal(UNITS[units])
        c_st, c_notes, assigned, sides = _lay.render(spec, cy["pack"], ctx["lines"], div, _q)
        miss = _lay.uncovered(cy["pack"], assigned, ctx["lines"]) + (_lay.uncovered(py["pack"], assigned, ctx["lines"]) if py else [])
        if miss:
            return {"blocked": True, "reasons": [f"Layout '{layout}' leaves {len(set(miss))} balance(s) off the statements; "
                                                 f"place each on a line: " + "; ".join(sorted(set(miss))[:8])], "gate": g}
        if py:
            p_st, p_notes, _, _ = _lay.render(spec, py["pack"], ctx["lines"], div, _q)
            for k, st in c_st.items():
                for r, pr in zip(st["rows"], p_st[k]["rows"]):
                    if "amount" in r:
                        r["py_amount"] = pr["amount"]
            for n, pn in zip(c_notes, p_notes):
                n["py_total"], n["py_face"] = pn["total"], pn["face"]
                for r, pr in zip(n["rows"], pn["rows"]):
                    r["py_amount"] = pr["amount"]
        custom = {"statements": c_st, "notes": c_notes, "sides": sides["BS"], "plsum": sides.get("PL", ZERO)}
        notes = c_notes
    elif notes_mode == "none":
        notes = []
    else:
        notes = _renumber(cy, notes, 3)
    if custom:
        for k, st in custom["statements"].items():
            cy["statements"][k] = st
    elif notes_mode == "none":
        for k, st in cy["statements"].items():
            for r in st["rows"]:
                r.pop("note", None)
    out = {"statements": cy["statements"], "notes": notes, "tie_outs": cy["tie_outs"], "warnings": cy["warnings"],
           "totals": cy["totals"], "has_py": bool(py)}
    cfs = cfs_policy(eng_id, e, bool(py))
    out["cfs"] = cfs
    if cfs["required_known"] and not py:
        out.setdefault("gaps", []).append("Cash flow statement is required for this client but cannot be built: add the prior-year column to the trial balance")
    out["warnings"] = [w for w in out["warnings"] if not w.startswith("Prior-year column")]
    if py:
        bad = _py_adverse(py["pack"], ctx["lines"])
        out["tie_outs"].append({"name": "py_no_adverse", "what": "Prior-year balances: none nets the wrong way for its line"
                                + (": " + "; ".join(bad[:4]) if bad else ""), "left": float(len(bad)), "right": 0.0,
                                "diff": float(len(bad)), "ok": not bad})
        for t in py["tie_outs"]:
            if t["name"] in ("bs_balances", "profit_ties"):
                out["tie_outs"].append(dict(t, name=t["name"] + "_py", what=t["what"] + " (prior year)"))
        if cfs["produced"]:
            cf, net, dcash, cfw = _cfs(cy, py, Decimal(UNITS[units]), ctx["fmt"] == "DIV2", _cfs_adjustments(eng_id, "CY"))
            out["warnings"] += cfw
            if ctx["has_py_open"]:
                pyo = _build(ctx, units, pyo=True)
                pcf, pnet, pdcash, _ = _cfs(py, pyo, Decimal(UNITS[units]), ctx["fmt"] == "DIV2", _cfs_adjustments(eng_id, "PY"))
                cf["rows"] = _merge_cf(cf["rows"], pcf["rows"])
                pd_ = pnet - pdcash
                out["tie_outs"].append({"name": "cfs_cash_py", "what": "Prior year: net cash movement per cash flow = change in cash per balance sheet",
                                        "left": float(pnet), "right": float(pdcash), "diff": float(pd_), "ok": abs(pd_) <= intake.tolerance()})
            else:
                for r in cf["rows"]:
                    if "amount" in r:
                        r["py_amount"] = None
                out["warnings"].append("Prior-year cash flow not computed: the trial balance has no prior-year opening balances. "
                                       "Add an 'Opening PY' column (each ledger's balance at the start of the prior year) to the TB "
                                       "and re-import; the prior-year column of the cash flow is left blank until then.")
                out.setdefault("gaps", []).append("Prior-year cash flow: add an 'Opening PY' column to the trial balance")
            out["statements"]["CF"] = cf
            d = net - dcash
            out["tie_outs"].append({"name": "cfs_cash", "what": "Net cash movement per cash flow = change in cash per balance sheet",
                                    "left": float(net), "right": float(dcash), "diff": float(d), "ok": abs(d) <= intake.tolerance()})
            out["warnings"].append("Cash flow is derived from the two balance sheets using the master's cash-flow classes; "
                                   "review the reserves line (dividends vs non-cash transfers) and the cash definition "
                                   "(bank deposits that are not cash equivalents) before use.")
        else:
            out["warnings"].append(f"Cash flow statement not prepared: {cfs['why']}")
    else:
        out["warnings"].append("No prior-year column in the trial balance, so the prior-year comparatives and the cash "
                               "flow statement are not produced. Add a prior-year column to the TB and re-import.")
    from . import fixedassets
    for kind, reg, bs in fixedassets.register_vs_bs(eng_id, e["fy"], cy["pack"]["heads"]):
        out["tie_outs"].append({"name": "register_" + kind.lower(),
                                "what": f"Fixed asset register ({kind}) closing net block = Balance Sheet",
                                "left": float(reg), "right": float(bs), "diff": float(reg - bs),
                                "ok": abs(reg - bs) <= intake.tolerance()})
    out["warnings"].append("Consolidation is out of scope.")
    if ctx["fmt"] in COMPANY_FORMATS:
        from . import eps, taxcomp
        nos = [n["no"] for n in out["notes"] if isinstance(n.get("no"), int)]
        nxt = max(nos) + 1 if nos else 3
        with_notes = notes_mode != "none"
        er = eps.compute(eng_id, ctx["fmt"], cy["pack"]["pat"], py["pack"]["pat"] if py else None, cy["pack"]["disc"])
        if "PL" in out["statements"]:
            out["statements"]["PL"]["rows"] += eps.face_rows(er, nxt if with_notes else None)
        out["gaps"] = out.get("gaps", []) + er["gaps"]
        out["warnings"] += [f"EPS: {g}" for g in er["gaps"] + er["notes"]]
        cy["pack"]["note_no"] = {r["label"]: r["note"] for st in out["statements"].values() for r in st["rows"]
                                 if r.get("note") is not None}
        if with_notes:
            out["notes"].append(eps.note(er, nxt))
            tn = taxcomp.note_feed(eng_id, e, ctx, cy["pack"], py["pack"] if py else None, nxt + 1)
            if tn:
                out["notes"].append(tn)
                for r in out["statements"].get("PL", {}).get("rows", []):
                    if r["kind"] == "line" and r["label"] == "Tax expense" and r.get("note") is None:
                        r["note"] = nxt + 1
    if custom:
        s_a, s_e = custom["sides"].get("ASSETS", ZERO), custom["sides"].get("EQUITY_LIAB", ZERO)
        out["tie_outs"].append({"name": "layout_bs_balances", "what": f"Layout '{layout}': assets = equity and liabilities",
                                "left": float(s_a), "right": float(s_e), "diff": float(s_a - s_e),
                                "ok": abs(s_a - s_e) <= intake.tolerance()})
        pl_sum = custom["plsum"]
        if "PL" in custom["statements"]:
            out["tie_outs"].append({"name": "layout_profit", "what": f"Layout '{layout}': profit lines add up to the profit for the year",
                                    "left": float(pl_sum), "right": float(cy["pack"]["pat"]), "diff": float(pl_sum - cy["pack"]["pat"]),
                                    "ok": abs(pl_sum - cy["pack"]["pat"]) <= ZERO + Decimal("0.005")})
        out["warnings"].append(f"Layout '{layout}' is in use: the face statements and notes follow it; the other checks are computed on the standard grouping.")
    all_ok = all(t["ok"] for t in out["tie_outs"])
    with db.tx():
        db.x("DELETE FROM fs_line WHERE eng_id=?", (eng_id,))
        order = 0
        for key, st in out["statements"].items():
            for r in st["rows"]:
                order += 1
                db.x("INSERT INTO fs_line(eng_id, statement, head, label, amount, py_amount, sort_order, note) VALUES (?,?,?,?,?,?,?,?)",
                     (eng_id, key, r["kind"], r["label"], r.get("amount"), r.get("py_amount"), order, None if r.get("note") is None else str(r["note"])))
        db.x("INSERT OR REPLACE INTO fact(eng_id, key, value, evidence, actor, updated) VALUES (?,?,?,?,?,?)",
             (eng_id, "_fs_stamp", json.dumps({"stamp": stamp(eng_id), "ties_ok": all_ok, "units": units}), "generated", actor, _now()))
        es = json.loads((db.q1("SELECT settings FROM engagement WHERE id=?", (eng_id,)) or {}).get("settings") or "{}")
        es["units"], es["layout"], es["notes_mode"] = units, (layout or ""), notes_mode
        db.x("UPDATE engagement SET settings=? WHERE id=?", (json.dumps(es), eng_id))
        db.x("INSERT OR REPLACE INTO fact(eng_id, key, value, evidence, actor, updated) VALUES (?,?,?,?,?,?)",
             (eng_id, "_fs_ties", json.dumps(out["tie_outs"]), "generated", actor, _now()))
        if ctx["fmt"] == "DIV2":
            _soce_findings(eng_id, soce_findings)
        db.x("DELETE FROM note WHERE eng_id=?", (eng_id,))
        for n in out["notes"]:
            db.x("INSERT INTO note(eng_id, code, title, body, status) VALUES (?,?,?,?,'draft')",
                 (eng_id, str(n["no"]), n["title"], json.dumps(n)))
    return {"blocked": False, "units": units, "format": ctx["fmt"], "ties_ok": all_ok, "generated_at": _now(), **out}
