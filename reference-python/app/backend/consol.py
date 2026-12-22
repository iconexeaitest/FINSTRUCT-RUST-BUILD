"""Consolidated statements for a company group (AS 21 / AS 23 for Division I, Ind AS 110 / Ind AS 28 for Division II).

Method (all in Decimal, signed debit-positive per master code, summed line by line across consolidated members):
  1. Each member (parent, subsidiaries, associates/JVs) must have current generated statements (statements.fs_current);
     its per-code figures are re-read from the same confirmed TB those statements came from.
  2. Intercompany pairs (code in member A against code in member B) are removed from both sides.
  3. Subsidiaries are consolidated line-by-line with mid-year time-apportionment of pre/post-acquisition P&L, OCI,
     and acquisition-date net assets, goodwill/capital reserve, NCI, and AS 21 excess-loss allocation & recovery.
  4. Intra-group dividends and unrealised profit in inventory/fixed assets (with deferred tax & upstream NCI
     adjustment) are eliminated.
  5. Associates and joint ventures are accounted for under the equity method (AS 23 / Ind AS 28).
  6. Prior-year comparatives (when PY columns exist in the TBs), Consolidated Cash Flow Statement (AS 3 / Ind AS 7),
     and Consolidated Statement of Changes in Equity (Division II) are produced.
"""
import datetime as _dt
import hashlib
import json
from decimal import Decimal, InvalidOperation

from . import consol_ext, db, intake, masters_loader, statements
from .harness import tool
from .intake import _eng_or_403

ZERO = Decimal(0)
ONE = Decimal(1)
HUNDRED = Decimal(100)
PAISA = Decimal("0.005")
EQUITY_GROUPS = ("Shareholders' funds", "Equity")
NCI_LABEL = {"DIV1": "Minority interest", "DIV2": "Non-controlling interests"}


def _now():
    return _dt.datetime.now().isoformat(timespec="seconds")


def _dec(v, what):
    if v is None or (isinstance(v, str) and not v.strip()):
        raise ValueError(f"{what} is required")
    if isinstance(v, bool):
        raise ValueError(f"{what} must be a number")
    try:
        d = Decimal(repr(v)) if isinstance(v, float) else Decimal(str(v).replace(",", "").strip())
    except InvalidOperation:
        raise ValueError(f"{what} must be a number") from None
    if not d.is_finite():
        raise ValueError(f"{what} must be a number")
    return d


def _opt_dec(v, default, what):
    if v is None or (isinstance(v, str) and not v.strip()):
        return default
    return _dec(v, what)


def _date(v, what):
    try:
        return _dt.date.fromisoformat(str(v).strip())
    except ValueError:
        raise ValueError(f"{what} must be a date as yyyy-mm-dd") from None


def _company(eng_id, actor):
    e = _eng_or_403(eng_id, actor)
    if e["entity_type"] != "COMPANY" or e["division"] not in ("DIV1", "DIV2"):
        raise ValueError(f"Engagement {eng_id} is not a company (Division I or II); only companies are consolidated here")
    return e


def _lines(fmt):
    return {ln["code"]: ln for ln in masters_loader.master_lines(fmt)}


def _is_equity(ln):
    return ln["statement"] == "BS" and ln["side"] == "EQUITY_LIAB" and ln["group"] in EQUITY_GROUPS


def _find(lines, side, sub_heading):
    return next((c for c, ln in sorted(lines.items(), key=lambda x: x[1]["order"])
                 if ln["statement"] == "BS" and ln["side"] == side and ln["sub_heading"].lower() == sub_heading), None)


def _group(eng_id):
    consol_ext.ensure_tables()
    g = db.q1("SELECT * FROM consol_group WHERE parent_eng_id=?", (eng_id,))
    if not g:
        raise ValueError("No consolidation group is set up for this engagement as parent; create it first")
    g["members"] = db.q("SELECT * FROM consol_member WHERE group_id=? ORDER BY eng_id", (g["id"],))
    g["elims"] = db.q("SELECT * FROM consol_elim WHERE group_id=? ORDER BY id", (g["id"],))
    g["associates"] = db.q("SELECT * FROM consol_associate WHERE group_id=? ORDER BY eng_id", (g["id"],))
    g["unrealised"] = db.q("SELECT * FROM consol_unrealised WHERE group_id=? ORDER BY id", (g["id"],))
    g["dividends"] = db.q("SELECT * FROM consol_dividend WHERE group_id=? ORDER BY id", (g["id"],))
    return g


def _validate_investees(items, parent, fmt, lines, actor, kind_label, seen_ids, is_assoc=False):
    _, fy_end = consol_ext.fy_bounds(parent["fy"])
    rows, warnings = [], []
    for i, s in enumerate(items, start=1):
        tag = f"{kind_label} {i}"
        sid = int(_dec(s.get("eng_id"), f"{tag}: engagement"))
        if sid == parent["id"]:
            raise ValueError(f"{tag}: the parent cannot be its own {kind_label.lower()}")
        if sid in seen_ids:
            raise ValueError(f"{tag}: engagement {sid} is listed twice")
        seen_ids.add(sid)
        se = _company(sid, actor)
        if se["division"] != fmt:
            raise ValueError(f"{tag}: it is in {se['division']}, the parent in {fmt}; members must use the same format")
        if se["fy"] != parent["fy"]:
            raise ValueError(f"{tag}: its year is {se['fy']}, the parent's {parent['fy']}; members must be for the same year")
        pct = _dec(s.get("ownership_pct"), f"{tag}: ownership %")
        if not ZERO < pct <= HUNDRED:
            raise ValueError(f"{tag}: ownership % must be more than 0 and at most 100")
        if not is_assoc and pct <= 50:
            warnings.append(f"{tag}: ownership is {pct}%; record how control exists (board control, agreement) in the working papers.")
        if is_assoc and pct > 50:
            warnings.append(f"{tag}: ownership is {pct}%; verify whether this is a subsidiary rather than an associate/joint venture.")
        acq = _date(s.get("acquisition_date"), f"{tag}: acquisition date")
        if acq > fy_end:
            raise ValueError(f"{tag}: acquisition date {acq.isoformat()} is after the end of financial year {parent['fy']}")
        code = (s.get("investment_code") or "").strip()
        ln = lines.get(code)
        if not ln or ln["statement"] != "BS" or ln["side"] != "ASSETS":
            raise ValueError(f"{tag}: investment_code must be an asset line of the {fmt} master (the parent's investment)")
        cost = s.get("cost")
        cost = None if cost is None or str(cost).strip() == "" else _dec(cost, f"{tag}: cost of investment")
        if cost is not None and cost <= ZERO:
            raise ValueError(f"{tag}: cost of investment must be more than nil")
        sc = _dec(s.get("share_capital_at_acq"), f"{tag}: share capital at acquisition")
        if sc <= ZERO:
            raise ValueError(f"{tag}: share capital at acquisition must be more than nil")
        res = _dec(s.get("reserves_at_acq"), f"{tag}: reserves at acquisition")
        if is_assoc:
            kind = (s.get("kind") or "associate").strip().lower()
            if kind not in ("associate", "joint_venture"):
                raise ValueError(f"{tag}: kind must be 'associate' or 'joint_venture'")
            up = _opt_dec(s.get("unrealised_profit"), ZERO, f"{tag}: unrealised profit")
            if up < ZERO:
                raise ValueError(f"{tag}: unrealised profit cannot be negative")
            rows.append((sid, kind, str(pct), acq.isoformat(), code, None if cost is None else str(cost),
                         str(sc), str(res), str(up)))
        else:
            prior_ex = _opt_dec(s.get("prior_excess_loss"), ZERO, f"{tag}: prior excess loss")
            if prior_ex < ZERO:
                raise ValueError(f"{tag}: prior excess loss cannot be negative")
            binding = 1 if s.get("minority_binding_obligation") else 0
            rows.append((sid, str(pct), acq.isoformat(), code, None if cost is None else str(cost),
                         str(sc), str(res), str(prior_ex), binding))
    return rows, warnings


# ------------------------------------------------------------------------------------------------- group
@tool("consol.group_create", "write", "Set up (or replace) a consolidation group: parent, subsidiaries, and optional associates/JVs")
def group_create(eng_id: int, subsidiaries: list, associates: list = None, actor=None):
    consol_ext.ensure_tables()
    parent = _company(eng_id, actor)
    fmt = parent["division"]
    lines = _lines(fmt)
    if not subsidiaries and not associates:
        raise ValueError("List at least one subsidiary or associate/joint venture")
    seen = set()
    sub_rows, warnings = _validate_investees(subsidiaries or [], parent, fmt, lines, actor, "Subsidiary", seen, is_assoc=False)
    assoc_rows, a_warn = _validate_investees(associates or [], parent, fmt, lines, actor, "Associate", seen, is_assoc=True)
    warnings.extend(a_warn)

    by_code = {}
    for r in sub_rows:
        by_code.setdefault(r[3], []).append(r[4])
    for r in assoc_rows:
        by_code.setdefault(r[4], []).append(r[5])
    for code, costs in by_code.items():
        if len(costs) > 1 and any(c is None for c in costs):
            raise ValueError(f"Several investees use investment line {code}; enter the cost of each")

    with db.tx():
        g = db.q1("SELECT id FROM consol_group WHERE parent_eng_id=?", (eng_id,))
        if g:
            gid = g["id"]
            db.x("UPDATE consol_group SET fmt=?, fy=?, updated_by=?, updated=? WHERE id=?", (fmt, parent["fy"], actor, _now(), gid))
        else:
            gid = db.x("INSERT INTO consol_group(parent_eng_id, fmt, fy, updated_by, updated) VALUES (?,?,?,?,?)",
                       (eng_id, fmt, parent["fy"], actor, _now()))
        db.x("DELETE FROM consol_member WHERE group_id=?", (gid,))
        db.xmany("INSERT INTO consol_member(group_id, eng_id, ownership_pct, acquisition_date, investment_code, cost, "
                 "share_capital_at_acq, reserves_at_acq, prior_excess_loss, minority_binding_obligation) "
                 "VALUES (?,?,?,?,?,?,?,?,?,?)", [(gid,) + r for r in sub_rows])
        if associates is not None:
            db.x("DELETE FROM consol_associate WHERE group_id=?", (gid,))
            db.xmany("INSERT INTO consol_associate(group_id, eng_id, kind, ownership_pct, acquisition_date, investment_code, "
                     "cost, share_capital_at_acq, reserves_at_acq, unrealised_profit) VALUES (?,?,?,?,?,?,?,?,?,?)",
                     [(gid,) + r for r in assoc_rows])
        members = [eng_id] + [r[0] for r in sub_rows]
        ph = ",".join("?" * len(members))
        dropped = db.q(f"SELECT id FROM consol_elim WHERE group_id=? AND (eng_a NOT IN ({ph}) OR eng_b NOT IN ({ph}))",
                       (gid, *members, *members))
        db.x(f"DELETE FROM consol_elim WHERE group_id=? AND (eng_a NOT IN ({ph}) OR eng_b NOT IN ({ph}))", (gid, *members, *members))
        db.x("DELETE FROM consol_result WHERE group_id=?", (gid,))
    if dropped:
        warnings.append(f"{len(dropped)} intercompany pair(s) referred to an engagement no longer in the group and were removed.")
    return {"ok": True, "group_id": gid, "format": fmt, "fy": parent["fy"], "subsidiaries": len(sub_rows),
            "associates": len(assoc_rows), "warnings": warnings}


@tool("consol.associates_set", "write", "Set or replace associates and joint ventures for equity-method consolidation (AS 23 / Ind AS 28)")
def associates_set(eng_id: int, associates: list, actor=None):
    parent = _company(eng_id, actor)
    g = _group(eng_id)
    lines = _lines(g["fmt"])
    seen = {m["eng_id"] for m in g["members"]}
    assoc_rows, warnings = _validate_investees(associates or [], parent, g["fmt"], lines, actor, "Associate", seen, is_assoc=True)
    with db.tx():
        db.x("DELETE FROM consol_associate WHERE group_id=?", (g["id"],))
        db.xmany("INSERT INTO consol_associate(group_id, eng_id, kind, ownership_pct, acquisition_date, investment_code, "
                 "cost, share_capital_at_acq, reserves_at_acq, unrealised_profit) VALUES (?,?,?,?,?,?,?,?,?,?)",
                 [(g["id"],) + r for r in assoc_rows])
        db.x("DELETE FROM consol_result WHERE group_id=?", (g["id"],))
    return {"ok": True, "associates": len(assoc_rows), "warnings": warnings}


# ------------------------------------------------------------------------------------------------- eliminations
@tool("consol.eliminations", "write", "Replace the intercompany pairs to eliminate (code in member A, code in member B, amount, optional py_amount)")
def eliminations(eng_id: int, pairs: list, actor=None):
    _company(eng_id, actor)
    g = _group(eng_id)
    lines = _lines(g["fmt"])
    members = {eng_id} | {m["eng_id"] for m in g["members"]}
    rows = []
    for i, p in enumerate(pairs or [], start=1):
        tag = f"Pair {i}"
        a, b = int(_dec(p.get("eng_a"), f"{tag}: member A")), int(_dec(p.get("eng_b"), f"{tag}: member B"))
        if a not in members or b not in members:
            raise ValueError(f"{tag}: both engagements must be members of this group")
        if a == b:
            raise ValueError(f"{tag}: the two sides must be different members")
        ca, cb = (p.get("code_a") or "").strip(), (p.get("code_b") or "").strip()
        la, lb = lines.get(ca), lines.get(cb)
        if not la or not lb:
            raise ValueError(f"{tag}: both codes must be lines of the {g['fmt']} master")
        if la["statement"] != lb["statement"] or la["statement"] not in ("BS", "PL"):
            raise ValueError(f"{tag}: pair a balance-sheet line with a balance-sheet line, or a profit and loss line with a profit and loss line")
        if _is_equity(la) or _is_equity(lb):
            raise ValueError(f"{tag}: equity is eliminated automatically against the investment; do not enter it as a pair")
        if (la.get("normal_balance") or "DR") == (lb.get("normal_balance") or "DR"):
            raise ValueError(f"{tag}: both lines carry a {la.get('normal_balance')} balance; an intercompany pair is a debit "
                             f"line against a credit line (receivable against payable, income against expense)")
        amt = _dec(p.get("amount"), f"{tag}: amount")
        amt_b = amt if p.get("amount_b") in (None, "") else _dec(p.get("amount_b"), f"{tag}: amount in B")
        if amt <= ZERO or amt_b <= ZERO:
            raise ValueError(f"{tag}: amounts must be more than nil")
        py_amt = None if p.get("py_amount") in (None, "") else _dec(p.get("py_amount"), f"{tag}: prior-year amount")
        py_amt_b = py_amt if p.get("py_amount_b") in (None, "") else _dec(p.get("py_amount_b"), f"{tag}: prior-year amount in B")
        if py_amt is not None and (py_amt < ZERO or (py_amt_b is not None and py_amt_b < ZERO)):
            raise ValueError(f"{tag}: prior-year amounts cannot be negative")
        _eng_or_403(a, actor)
        _eng_or_403(b, actor)
        rows.append((g["id"], a, ca, b, cb, str(amt), str(amt_b),
                     None if py_amt is None else str(py_amt), None if py_amt_b is None else str(py_amt_b),
                     (p.get("narration") or "").strip()[:200]))
    with db.tx():
        db.x("DELETE FROM consol_elim WHERE group_id=?", (g["id"],))
        db.xmany("INSERT INTO consol_elim(group_id, eng_a, code_a, eng_b, code_b, amount, amount_b, py_amount, py_amount_b, narration) "
                 "VALUES (?,?,?,?,?,?,?,?,?,?)", rows)
        db.x("DELETE FROM consol_result WHERE group_id=?", (g["id"],))
    out = _group(eng_id)
    auto = []
    fy_start, fy_end = consol_ext.fy_bounds(g["fy"])
    for m in out["members"]:
        p = Decimal(m["ownership_pct"]) / HUNDRED
        A = Decimal(m["share_capital_at_acq"]) + Decimal(m["reserves_at_acq"])
        entry = {"eng_id": m["eng_id"], "investment_code": m["investment_code"], "parent_share_of_equity_at_acq": float(p * A)}
        if m["cost"] is not None:
            gw = Decimal(m["cost"]) - p * A
            entry.update(cost=float(Decimal(m["cost"])), goodwill=float(max(gw, ZERO)), capital_reserve=float(max(-gw, ZERO)))
        else:
            entry["cost"] = "whole balance of the investment line at generation"
        acq = _date(m["acquisition_date"], "acquisition_date")
        if fy_start < acq <= fy_end:
            entry["note"] = "mid-year acquisition: goodwill/capital reserve will include pre-acquisition profit/OCI at generation"
        auto.append(entry)
    return {"ok": True, "pairs": out["elims"], "auto": auto}


@tool("consol.unrealised_set", "write", "Set or replace unrealised intra-group profit items in inventory or fixed assets (with deferred tax)")
def unrealised_set(eng_id: int, items: list, actor=None):
    _company(eng_id, actor)
    g = _group(eng_id)
    lines = _lines(g["fmt"])
    members = {eng_id} | {m["eng_id"] for m in g["members"]}
    rows = []
    for i, it in enumerate(items or [], start=1):
        tag = f"Unrealised item {i}"
        seller = int(_dec(it.get("seller_eng_id"), f"{tag}: seller"))
        buyer = int(_dec(it.get("buyer_eng_id"), f"{tag}: buyer"))
        if seller not in members or buyer not in members:
            raise ValueError(f"{tag}: seller and buyer must be members of this group")
        if seller == buyer:
            raise ValueError(f"{tag}: seller and buyer must be different members")
        atype = (it.get("asset_type") or "").strip().lower()
        if atype not in ("inventory", "fixed_asset"):
            raise ValueError(f"{tag}: asset_type must be 'inventory' or 'fixed_asset'")
        acode = (it.get("asset_code") or "").strip() or None
        if acode and (acode not in lines or lines[acode]["statement"] != "BS" or lines[acode]["side"] != "ASSETS"):
            raise ValueError(f"{tag}: asset_code must be a BS asset line of {g['fmt']}")
        pcode = (it.get("pl_code") or "").strip() or None
        if pcode and (pcode not in lines or lines[pcode]["statement"] != "PL"):
            raise ValueError(f"{tag}: pl_code must be a PL line of {g['fmt']}")
        dcode = (it.get("dep_code") or "").strip() or None
        if dcode and (dcode not in lines or lines[dcode]["statement"] != "PL"):
            raise ValueError(f"{tag}: dep_code must be a PL line of {g['fmt']}")
        up = _dec(it.get("unrealised_profit"), f"{tag}: unrealised profit")
        if up <= ZERO:
            raise ValueError(f"{tag}: unrealised profit must be more than nil")
        edep = _opt_dec(it.get("excess_depreciation"), ZERO, f"{tag}: excess depreciation")
        if edep < ZERO or edep >= up:
            raise ValueError(f"{tag}: excess depreciation must be >= 0 and less than unrealised profit")
        tr = _opt_dec(it.get("tax_rate"), ZERO, f"{tag}: tax rate")
        if not ZERO <= tr < HUNDRED:
            raise ValueError(f"{tag}: tax rate must be between 0 and 100")
        rows.append((g["id"], seller, buyer, atype, acode, pcode, str(up), str(edep), dcode, str(tr),
                     (it.get("narration") or "").strip()[:200]))
    with db.tx():
        db.x("DELETE FROM consol_unrealised WHERE group_id=?", (g["id"],))
        db.xmany("INSERT INTO consol_unrealised(group_id, seller_eng_id, buyer_eng_id, asset_type, asset_code, pl_code, "
                 "unrealised_profit, excess_depreciation, dep_code, tax_rate, narration) VALUES (?,?,?,?,?,?,?,?,?,?,?)", rows)
        db.x("DELETE FROM consol_result WHERE group_id=?", (g["id"],))
    return {"ok": True, "items": len(rows)}


@tool("consol.dividends_set", "write", "Set or replace intra-group dividend eliminations")
def dividends_set(eng_id: int, dividends: list, actor=None):
    _company(eng_id, actor)
    g = _group(eng_id)
    lines = _lines(g["fmt"])
    members = {eng_id} | {m["eng_id"] for m in g["members"]}
    rows = []
    for i, d in enumerate(dividends or [], start=1):
        tag = f"Dividend {i}"
        payer = int(_dec(d.get("payer_eng_id"), f"{tag}: payer"))
        recip = int(_dec(d.get("recipient_eng_id"), f"{tag}: recipient"))
        if payer not in members or recip not in members:
            raise ValueError(f"{tag}: payer and recipient must be members of this group")
        if payer == recip:
            raise ValueError(f"{tag}: payer and recipient must be different members")
        amt = _dec(d.get("amount"), f"{tag}: amount")
        if amt <= ZERO:
            raise ValueError(f"{tag}: amount must be more than nil")
        icode = (d.get("income_code") or "").strip() or None
        if icode and (icode not in lines or lines[icode]["statement"] != "PL"):
            raise ValueError(f"{tag}: income_code must be a PL line of {g['fmt']}")
        ecode = (d.get("equity_code") or "").strip() or None
        if ecode and (ecode not in lines or not _is_equity(lines[ecode])):
            raise ValueError(f"{tag}: equity_code must be an equity line of {g['fmt']}")
        pre = 1 if d.get("pre_acquisition") else 0
        rows.append((g["id"], payer, recip, str(amt), icode, ecode, pre, (d.get("narration") or "").strip()[:200]))
    with db.tx():
        db.x("DELETE FROM consol_dividend WHERE group_id=?", (g["id"],))
        db.xmany("INSERT INTO consol_dividend(group_id, payer_eng_id, recipient_eng_id, amount, income_code, equity_code, "
                 "pre_acquisition, narration) VALUES (?,?,?,?,?,?,?,?)", rows)
        db.x("DELETE FROM consol_result WHERE group_id=?", (g["id"],))
    return {"ok": True, "dividends": len(rows)}


# ------------------------------------------------------------------------------------------------- generate
def _signed_by_code(ctxs, use_py=False):
    out = {}
    for mid, ctx in ctxs.items():
        m = {}
        for L in ctx["ledgers"]:
            v = L["py"] if use_py else L["final"]
            if v is not None:
                c = L["ln"]["code"]
                m[c] = m.get(c, ZERO) + v
        out[mid] = m
    return out


def _stamp(g):
    all_ids = [g["parent_eng_id"]] + [m["eng_id"] for m in g["members"]] + [a["eng_id"] for a in g["associates"]]
    parts = {
        "members": [(mid, statements.stamp(mid)) for mid in all_ids],
        "inputs": [{k: v for k, v in m.items() if k != "group_id"} for m in g["members"]],
        "associates": [{k: v for k, v in a.items() if k != "group_id"} for a in g["associates"]],
        "elims": [{k: v for k, v in x.items() if k not in ("id", "group_id")} for x in g["elims"]],
        "unrealised": [{k: v for k, v in u.items() if k != "group_id"} for u in g["unrealised"]],
        "dividends": [{k: v for k, v in d.items() if k != "group_id"} for d in g["dividends"]],
    }
    return hashlib.sha256(json.dumps(parts, sort_keys=True, default=str).encode()).hexdigest()[:24]


def _bs_rows(heads, fmt, q):
    def side_rows(side, title):
        rows, total = [{"kind": "sec", "label": title}], ZERO
        parents = []
        for h in sorted((h for h in heads.values() if h["side"] == side), key=lambda x: x["order"]):
            par = h["group"] if h["current"] is None else (
                ("Non-current " if h["current"] is False else "Current ") + ("assets" if side == "ASSETS" else "liabilities"))
            if not parents or parents[-1]["label"] != par:
                parents.append({"label": par, "items": []})
            parents[-1]["items"].append(h)
        for p in parents:
            items = [h for h in p["items"] if h["amount"] != ZERO]
            if not items:
                continue
            if len(items) == 1 and items[0]["label"] == p["label"]:
                rows.append({"kind": "line", "label": items[0]["label"], "amount": q(items[0]["amount"])})
                total += items[0]["amount"]
                continue
            rows.append({"kind": "group", "label": p["label"][:1].upper() + p["label"][1:]})
            ptot = ZERO
            for h in items:
                rows.append({"kind": "line", "label": h["label"], "amount": q(h["amount"])})
                ptot += h["amount"]
            rows.append({"kind": "sub", "label": f"Total {p['label'].lower()}", "amount": q(ptot)})
            total += ptot
        rows.append({"kind": "total", "label": f"Total {title.lower()}", "amount": q(total)})
        return rows, total

    el, el_t = side_rows("EQUITY_LIAB", "Equity and liabilities")
    asr, as_t = side_rows("ASSETS", "Assets")
    return (asr + el) if fmt == "DIV2" else (el + asr), as_t, el_t


def _consolidate_period(eng_id, fmt, fy, lines, g, engs, S, period_start, period_end, div, is_py=False):
    """Run consolidation for one period (CY or PY). Returns (blocked_dict_or_None, result_dict)."""
    dcodes = consol_ext.default_codes(fmt)
    gw_code = _find(lines, "ASSETS", "goodwill")
    cr_code = _find(lines, "EQUITY_LIAB", "capital reserve")
    eq_codes = [c for c, ln in lines.items() if _is_equity(ln)]
    pl_codes = [c for c, ln in lines.items() if ln["statement"] == "PL"]
    oci_codes = [c for c, ln in lines.items() if ln["statement"] == "OCI"]
    cap_codes = [c for c in eq_codes if lines[c]["heading"] in ("Share capital", "Equity share capital")]

    # Determine active subsidiaries and associates for this period
    active_subs, sub_fracs = [], {}
    for m in g["members"]:
        acq = _date(m["acquisition_date"], "acquisition_date")
        in_p, pre_f, post_f = consol_ext.acq_fractions(acq, period_start, period_end)
        if in_p:
            active_subs.append(m)
            sub_fracs[m["eng_id"]] = (pre_f, post_f)

    active_ids = [eng_id] + [m["eng_id"] for m in active_subs]
    active_set = set(active_ids)

    def normal(mid, code):
        ln = lines[code]
        return S[mid].get(code, ZERO) * (1 if (ln.get("normal_balance") or "DR") == "DR" else -1)

    def reduce(code, amt):
        return -amt if (lines[code].get("normal_balance") or "DR") == "DR" else amt

    C = {}
    for mid in active_ids:
        for c, v in S[mid].items():
            C[c] = C.get(c, ZERO) + v

    journal, removed, gaps, warnings = [], {}, [], []

    def post(code, delta, narration):
        C[code] = C.get(code, ZERO) + delta
        journal.append({"code": code, "label": statements._label(lines[code]) if code in lines else code,
                        "debit": float(delta) if delta > 0 else 0.0, "credit": float(-delta) if delta < 0 else 0.0,
                        "narration": narration})

    # 1. Intercompany pairs
    for x in g["elims"]:
        if x["eng_a"] not in active_set or x["eng_b"] not in active_set:
            continue
        if is_py:
            if x.get("py_amount") is None:
                continue
            a = Decimal(x["py_amount"])
            b = Decimal(x["py_amount_b"]) if x.get("py_amount_b") is not None else a
            if a == ZERO and b == ZERO:
                continue
        else:
            a, b = Decimal(x["amount"]), Decimal(x["amount_b"])
        if a != b:
            gaps.append({"kind": "intercompany_mismatch", "pair_id": x["id"],
                         "what": f"{x['code_a']} in {x['eng_a']} against {x['code_b']} in {x['eng_b']}",
                         "amount_a": float(a), "amount_b": float(b), "difference": float(a - b)})
            continue
        for mid, code in ((x["eng_a"], x["code_a"]), (x["eng_b"], x["code_b"])):
            removed[(mid, code)] = removed.get((mid, code), ZERO) + a
        nar = x["narration"] or "Intercompany elimination"
        post(x["code_a"], reduce(x["code_a"], a), nar)
        post(x["code_b"], reduce(x["code_b"], a), nar)

    # 2. Subsidiaries
    work = []
    nci_total = nci_profit = nci_oci = postacq_total = ZERO
    nci_acq_total = ZERO
    goodwill_total = capres_total = ZERO
    sub_gw_map = {}

    for m in active_subs:
        sid, code = m["eng_id"], m["investment_code"]
        p = Decimal(m["ownership_pct"]) / HUNDRED
        sc_acq, r_acq = Decimal(m["share_capital_at_acq"]), Decimal(m["reserves_at_acq"])
        A_base = sc_acq + r_acq
        K = Decimal(m["cost"]) if m["cost"] is not None else normal(eng_id, code)
        removed[(eng_id, code)] = removed.get((eng_id, code), ZERO) + K
        E = -sum((S[sid].get(c, ZERO) for c in eq_codes), ZERO)
        pat_full = -sum((S[sid].get(c, ZERO) for c in pl_codes), ZERO)
        oci_full = -sum((S[sid].get(c, ZERO) for c in oci_codes), ZERO)
        NA = E + pat_full + oci_full
        sc_now = -sum((S[sid].get(c, ZERO) for c in cap_codes), ZERO)
        name = _client_name(engs[sid])

        if K <= ZERO:
            gaps.append({"kind": "no_investment", "eng_id": sid,
                         "what": f"{name}: the parent has no balance on investment line {code}"})
            continue
        if sc_now != sc_acq:
            warnings.append(f"{name}: share capital now ({sc_now:,.2f}) differs from share capital at acquisition ({sc_acq:,.2f}). "
                            f"A later issue changes the ownership and the cost; check the inputs.")

        pre_frac, post_frac = sub_fracs[sid]
        if pre_frac > ZERO:
            for c in pl_codes + oci_codes:
                val_c = S[sid].get(c, ZERO)
                if val_c != ZERO:
                    post(c, -pre_frac * val_c, f"{name}: pre-acquisition P&L/OCI excluded")
            pre_pat = pre_frac * pat_full
            pre_oci = pre_frac * oci_full
            post_pat = pat_full - pre_pat
            post_oci = oci_full - pre_oci
        else:
            pre_pat = pre_oci = ZERO
            post_pat, post_oci = pat_full, oci_full

        A_acq = A_base + pre_pat + pre_oci
        gw = K - p * A_acq
        for c in eq_codes:
            if S[sid].get(c, ZERO) != ZERO:
                post(c, -S[sid][c], f"{name}: subsidiary's equity removed")
        post(code, -K, f"{name}: parent's cost of investment removed")
        if gw > ZERO:
            post(gw_code, gw, f"{name}: goodwill = cost {K:,.2f} - {float(p * HUNDRED):g}% of equity at acquisition {A_acq:,.2f}")
            goodwill_total += gw
        elif gw < ZERO:
            post(cr_code, gw, f"{name}: capital reserve = {float(p * HUNDRED):g}% of equity at acquisition {A_acq:,.2f} - cost {K:,.2f}")
            capres_total += -gw
        sub_gw_map[sid] = gw

        binding = bool(m.get("minority_binding_obligation"))
        res_nci = consol_ext.as21_nci_and_excess(fmt, p, binding, E, pre_pat, pre_oci, post_pat, post_oci, A_base)
        nci = res_nci["nci"]
        s_nci_profit = res_nci["nci_profit"]
        s_nci_oci = res_nci["nci_oci"]
        post_acq = res_nci["post_acq"]

        for code_, label_, delta_, nar_ in (
                ("NCI", NCI_LABEL[fmt], -nci, f"{name}: {float((ONE - p) * HUNDRED):g}% of net assets {NA:,.2f}"),
                ("POST_ACQ", "Group reserves: share of post-acquisition reserves", -post_acq,
                 f"{name}: group share of post-acquisition reserves"),
                ("NCI_PROFIT", "Profit attributable to NCI (taken out of group profit)", s_nci_profit + s_nci_oci,
                 f"{name}: NCI share of post-acquisition profit and OCI")):
            if delta_ != ZERO:
                journal.append({"code": code_, "label": label_, "debit": float(delta_) if delta_ > 0 else 0.0,
                                "credit": float(-delta_) if delta_ < 0 else 0.0, "narration": nar_})

        nci_total += nci
        nci_profit += s_nci_profit
        nci_oci += s_nci_oci
        postacq_total += post_acq
        if pre_frac > ZERO:
            nci_acq_total += max(ZERO, (ONE - p) * A_acq) if (fmt == "DIV1" and not binding) else (ONE - p) * A_acq

        work.append({
            "eng_id": sid, "name": name, "ownership_pct": float(p * HUNDRED), "acquisition_date": m["acquisition_date"],
            "pre_acq_fraction": float(pre_frac), "post_acq_fraction": float(post_frac),
            "cost": float(K), "share_capital_at_acq": float(sc_acq), "reserves_at_acq": float(r_acq),
            "equity_at_acq": float(A_acq), "parent_share_at_acq": float(p * A_acq),
            "goodwill": float(max(gw, ZERO)), "capital_reserve": float(max(-gw, ZERO)),
            "equity_excluding_year_profit": float(E), "profit_after_tax": float(pat_full), "oci": float(oci_full),
            "pre_acq_profit": float(pre_pat), "post_acq_profit": float(post_pat),
            "pre_acq_oci": float(pre_oci), "post_acq_oci": float(post_oci),
            "net_assets": float(NA), "nci": float(nci), "nci_at_acq": float((ONE - p) * A_acq),
            "nci_post_acq": float(nci - (ONE - p) * A_acq),
            "nci_share_of_profit": float(s_nci_profit), "nci_share_of_oci": float(s_nci_oci),
            "group_share_post_acq_reserves": float(post_acq),
            "excess_loss_absorbed": float(res_nci["excess_absorbed"]),
            "excess_loss_recovered": float(res_nci["excess_recovered"]),
            "excess_loss_unrecovered": float(res_nci["excess_unrecovered"]),
        })

    # 3. Intra-group dividends (CY)
    div_work = []
    if not is_py:
        for d in g["dividends"]:
            if d["payer_eng_id"] not in active_set or d["recipient_eng_id"] not in active_set:
                continue
            amt = Decimal(d["amount"])
            inc_code = d["income_code"] or dcodes["div_income"]
            removed[(d["recipient_eng_id"], inc_code)] = removed.get((d["recipient_eng_id"], inc_code), ZERO) + amt
            nar = d["narration"] or "Intra-group dividend elimination"
            post(inc_code, amt, nar)
            if d["pre_acquisition"]:
                payer_id = d["payer_eng_id"]
                gw_p = sub_gw_map.get(payer_id, ZERO)
                if gw_p >= amt:
                    post(gw_code, -amt, f"{nar} (pre-acquisition: reduces goodwill)")
                    goodwill_total -= amt
                elif gw_p > ZERO:
                    post(gw_code, -gw_p, f"{nar} (pre-acquisition: reduces goodwill)")
                    post(cr_code, -(amt - gw_p), f"{nar} (pre-acquisition: capital reserve)")
                    goodwill_total -= gw_p
                    capres_total += (amt - gw_p)
                else:
                    post(cr_code, -amt, f"{nar} (pre-acquisition: increases capital reserve)")
                    capres_total += amt
            else:
                postacq_total += amt
                journal.append({"code": "POST_ACQ_DIV", "label": "Group reserves: intra-group dividend offset",
                                "debit": 0.0, "credit": float(amt), "narration": nar})
            div_work.append({"payer_eng_id": d["payer_eng_id"], "recipient_eng_id": d["recipient_eng_id"],
                             "amount": float(amt), "pre_acquisition": bool(d["pre_acquisition"])})

    # 4. Unrealised intra-group profit (CY)
    up_work = []
    sub_pct = {m["eng_id"]: Decimal(m["ownership_pct"]) / HUNDRED for m in active_subs}
    if not is_py:
        for u in g["unrealised"]:
            if u["seller_eng_id"] not in active_set or u["buyer_eng_id"] not in active_set:
                continue
            up = Decimal(u["unrealised_profit"])
            dep = Decimal(u["excess_depreciation"] or "0")
            net_up = up - dep
            tr = Decimal(u["tax_rate"] or "0")
            dt = (net_up * tr / HUNDRED) if tr > ZERO else ZERO
            net_after_tax = net_up - dt
            acode = u["asset_code"] or (dcodes["inventory_asset"] if u["asset_type"] == "inventory" else dcodes["fixed_asset"])
            pcode = u["pl_code"] or (dcodes["inventory_pl"] if u["asset_type"] == "inventory" else dcodes["fixed_asset_pl"])
            dcode = u["dep_code"] or dcodes["dep_pl"]
            nar = u["narration"] or f"Unrealised profit in {u['asset_type']}"
            post(acode, -net_up, nar)
            post(pcode, up, nar)
            if dep > ZERO:
                post(dcode, -dep, f"{nar}: excess depreciation reversal")
            if dt > ZERO:
                post(dcodes["dta"], dt, f"{nar}: deferred tax asset")
                post(dcodes["dt_pl"], -dt, f"{nar}: deferred tax credit")
            nci_adj = ZERO
            if u["seller_eng_id"] in sub_pct:
                p_sel = sub_pct[u["seller_eng_id"]]
                nci_adj = (ONE - p_sel) * net_after_tax
                nci_profit -= nci_adj
                nci_total -= nci_adj
                if fmt == "DIV1" and nci_total < ZERO:
                    excess = -nci_total
                    nci_total = ZERO
                    nci_profit += excess
                    nci_adj -= excess
                if nci_adj != ZERO:
                    journal.append({"code": "NCI_UP", "label": "NCI share of upstream unrealised profit",
                                    "debit": float(nci_adj) if nci_adj > 0 else 0.0,
                                    "credit": float(-nci_adj) if nci_adj < 0 else 0.0, "narration": nar})
                    journal.append({"code": "NCI_PROFIT", "label": "Profit attributable to NCI (taken out of group profit)",
                                    "debit": float(-nci_adj) if nci_adj < 0 else 0.0,
                                    "credit": float(nci_adj) if nci_adj > 0 else 0.0,
                                    "narration": f"{nar}: NCI share of the unrealised profit returned to owners"})
            up_work.append({"seller_eng_id": u["seller_eng_id"], "buyer_eng_id": u["buyer_eng_id"],
                            "asset_type": u["asset_type"], "gross_unrealised": float(up),
                            "excess_depreciation": float(dep), "net_unrealised": float(net_up),
                            "deferred_tax": float(dt), "nci_adjustment": float(nci_adj)})

    # 5. Associates & Joint Ventures (equity method)
    assoc_work = []
    assoc_profit_total = assoc_oci_total = ZERO
    assoc_inv_codes = set()
    for a in g["associates"]:
        aid = a["eng_id"]
        acq = _date(a["acquisition_date"], "acquisition_date")
        in_p, pre_f, post_f = consol_ext.acq_fractions(acq, period_start, period_end)
        if not in_p:
            continue
        code = a["investment_code"]
        assoc_inv_codes.add(code)
        p = Decimal(a["ownership_pct"]) / HUNDRED
        sc_acq, r_acq = Decimal(a["share_capital_at_acq"]), Decimal(a["reserves_at_acq"])
        A_base = sc_acq + r_acq
        K = Decimal(a["cost"]) if a["cost"] is not None else normal(eng_id, code)
        name = _client_name(engs[aid])
        if K <= ZERO:
            gaps.append({"kind": "no_investment", "eng_id": aid,
                         "what": f"{name}: the parent has no balance on investment line {code}"})
            continue
        E = -sum((S[aid].get(c, ZERO) for c in eq_codes), ZERO)
        pat_full = -sum((S[aid].get(c, ZERO) for c in pl_codes), ZERO)
        oci_full = -sum((S[aid].get(c, ZERO) for c in oci_codes), ZERO)
        pre_pat, pre_oci = pre_f * pat_full, pre_f * oci_full
        post_pat, post_oci = pat_full - pre_pat, oci_full - pre_oci
        A_acq = A_base + pre_pat + pre_oci
        gw = K - p * A_acq
        post_acq_res = p * (E - A_base)
        share_profit = p * post_pat
        share_oci = p * post_oci if fmt == "DIV2" else ZERO
        up_assoc = ZERO if is_py else Decimal(a.get("unrealised_profit") or "0")
        net_share_profit = share_profit - up_assoc
        raw_carrying = K + post_acq_res + net_share_profit + share_oci
        if raw_carrying < ZERO:
            carrying = ZERO
            unrec = -raw_carrying
            # Cap recognised profit so carrying = 0 and equity stays balanced
            net_share_profit = -K - post_acq_res - share_oci
        else:
            carrying = raw_carrying
            unrec = ZERO
        delta_inv = carrying - K
        post(code, delta_inv, f"{name}: equity-method adjustment ({a['kind']})")
        assoc_profit_total += net_share_profit
        assoc_oci_total += share_oci
        postacq_total += post_acq_res
        if net_share_profit + share_oci + post_acq_res != ZERO:
            journal.append({"code": "ASSOC_EQ", "label": f"Share of {a['kind']} reserves/profit/OCI",
                            "debit": float(-delta_inv) if delta_inv < 0 else 0.0,
                            "credit": float(delta_inv) if delta_inv > 0 else 0.0,
                            "narration": f"{name}: equity method"})
        assoc_work.append({
            "eng_id": aid, "name": name, "kind": a["kind"], "ownership_pct": float(p * HUNDRED),
            "cost": float(K), "goodwill_embedded": float(max(gw, ZERO)), "capital_reserve_embedded": float(max(-gw, ZERO)),
            "post_acq_reserves": float(post_acq_res), "share_of_profit": float(net_share_profit),
            "share_of_oci": float(share_oci), "unrealised_profit": float(up_assoc),
            "carrying_amount": float(carrying), "unrecognised_losses": float(unrec),
        })

    for (mid, code), amt in removed.items():
        have = normal(mid, code)
        if amt - have >= PAISA:
            gaps.append({"kind": "over_elimination", "eng_id": mid, "code": code,
                         "what": f"{_client_name(engs[mid])}: {amt:,.2f} is eliminated from {code} but the line carries only {have:,.2f}",
                         "difference": float(amt - have)})
    if gaps:
        return {"blocked": True,
                "reasons": [g_["what"] + (f" (difference {g_['difference']:,.2f})" if "difference" in g_ else "") for g_ in gaps],
                "gaps": gaps}, None

    def q(v):
        return statements._q(v, div)

    # Profit and Loss
    def ghead(ln):
        grp = ln["group"]
        return "CR" if grp == "Income" or grp.lower().startswith("discontinu") else "DR"

    pl_heads = {}
    plcls = {}
    for c in sorted(pl_codes, key=lambda c: lines[c]["order"]):
        ln = lines[c]
        h = pl_heads.setdefault((ln["group"], ln["heading"]), {"group": ln["group"], "heading": ln["heading"], "amount": ZERO})
        h["amount"] += C.get(c, ZERO) * (-1 if ghead(ln) == "CR" else 1)
        plcls[ln["cf_class"]] = plcls.get(ln["cf_class"], ZERO) - C.get(c, ZERO) * statements._gs(ln)

    def gsum(pred):
        return sum((h["amount"] for h in pl_heads.values() if pred(h["group"])), ZERO)

    income = gsum(lambda x: x == "Income")
    expenses = gsum(lambda x: x in statements.EXP_GROUPS)
    exceptional = gsum(lambda x: x.startswith("Exceptional"))
    tax = gsum(lambda x: x == "Tax expense")
    disc = gsum(lambda x: x.lower().startswith("discontinu"))
    pbt = income - expenses - exceptional
    pat_cont = pbt - tax + assoc_profit_total
    pat = pat_cont + disc
    pat_signed = -sum((C.get(c, ZERO) for c in pl_codes), ZERO) + assoc_profit_total
    owners_profit = pat - nci_profit
    oci_total = -sum((C.get(c, ZERO) for c in oci_codes), ZERO) + assoc_oci_total
    owners_oci = oci_total - nci_oci

    pl_rows = [{"kind": "sec", "label": "Income"}]

    def add(pred):
        for h in pl_heads.values():
            if pred(h["group"]) and h["amount"] != ZERO:
                pl_rows.append({"kind": "line", "label": h["heading"], "amount": q(h["amount"])})

    add(lambda x: x == "Income")
    pl_rows.append({"kind": "sub", "label": "Total income", "amount": q(income)})
    pl_rows.append({"kind": "sec", "label": "Expenses"})
    add(lambda x: x in statements.EXP_GROUPS)
    pl_rows.append({"kind": "sub", "label": "Total expenses", "amount": q(expenses)})
    pl_rows.append({"kind": "total", "label": "Profit before exceptional items and tax", "amount": q(income - expenses)})
    add(lambda x: x.startswith("Exceptional"))
    pl_rows.append({"kind": "total", "label": "Profit before tax", "amount": q(pbt)})
    add(lambda x: x == "Tax expense")
    if assoc_profit_total != ZERO:
        pl_rows.append({"kind": "line", "label": "Share of profit / (loss) of associates and joint ventures",
                        "amount": q(assoc_profit_total)})
    pl_rows.append({"kind": "total", "label": "Profit for the year from continuing operations", "amount": q(pat_cont)})
    add(lambda x: x.lower().startswith("discontinu"))
    pl_rows.append({"kind": "total", "label": "Profit for the year", "amount": q(pat)})
    pl_rows.append({"kind": "group", "label": "Profit for the year attributable to:"})
    pl_rows.append({"kind": "line", "label": "Owners of the parent", "amount": q(owners_profit)})
    pl_rows.append({"kind": "line", "label": NCI_LABEL[fmt], "amount": q(nci_profit)})
    statements_out = {"PL": {"title": "Consolidated Statement of Profit and Loss", "rows": pl_rows}}

    if fmt == "DIV2":
        oci_rows = [{"kind": "sec", "label": "Other comprehensive income"}]
        heads_oci = {}
        for c in sorted(oci_codes, key=lambda c: lines[c]["order"]):
            heads_oci[lines[c]["heading"]] = heads_oci.get(lines[c]["heading"], ZERO) - C.get(c, ZERO)
        for hd, v in heads_oci.items():
            if v != ZERO:
                oci_rows.append({"kind": "line", "label": hd, "amount": q(v)})
        if assoc_oci_total != ZERO:
            oci_rows.append({"kind": "line", "label": "Share of other comprehensive income of associates and joint ventures",
                             "amount": q(assoc_oci_total)})
        oci_rows += [{"kind": "sub", "label": "Other comprehensive income for the year", "amount": q(oci_total)},
                     {"kind": "total", "label": "Total comprehensive income for the year", "amount": q(pat + oci_total)},
                     {"kind": "group", "label": "Total comprehensive income attributable to:"},
                     {"kind": "line", "label": "Owners of the parent", "amount": q(owners_profit + owners_oci)},
                     {"kind": "line", "label": NCI_LABEL[fmt], "amount": q(nci_profit + nci_oci)}]
        statements_out["OCI"] = {"title": "Consolidated Statement of Other Comprehensive Income", "rows": oci_rows}

    # Balance Sheet
    heads = {}
    for c, ln in lines.items():
        if ln["statement"] != "BS":
            continue
        k = (ln["side"], ln["group"], ln["heading"])
        h = heads.setdefault(k, {"side": ln["side"], "group": ln["group"], "current": ln["current"], "order": ln["order"],
                                 "label": ln["heading"] + statements._fin_tag(ln["group"]), "amount": ZERO})
        h["order"] = min(h["order"], ln["order"])
        h["amount"] += C.get(c, ZERO) * (1 if ln["side"] == "ASSETS" else -1)
    eq_head = statements.EQ_HEAD[fmt]
    eq_key = next(k for k in heads if k[2] == eq_head and k[0] == "EQUITY_LIAB")
    heads[eq_key]["amount"] += owners_profit + owners_oci + postacq_total
    owners_eq_total = sum((h["amount"] for k, h in heads.items() if k[0] == "EQUITY_LIAB" and k[1] in EQUITY_GROUPS), ZERO)
    last_eq = max(ln["order"] for ln in lines.values() if _is_equity(ln))
    heads[("EQUITY_LIAB", "NCI", NCI_LABEL[fmt])] = {
        "side": "EQUITY_LIAB", "group": "Equity" if fmt == "DIV2" else NCI_LABEL[fmt], "current": None, "order": last_eq + 0.5,
        "label": NCI_LABEL[fmt], "amount": nci_total}
    bs_rows, as_t, el_t = _bs_rows(heads, fmt, q)
    statements_out["BS"] = {"title": "Consolidated Balance Sheet", "rows": bs_rows}

    return None, {
        "statements": statements_out,
        "C": C,
        "bs_heads": heads,
        "as_t": as_t,
        "el_t": el_t,
        "pat": pat,
        "pbt": pbt,
        "tax": tax,
        "disc": disc,
        "pat_signed": pat_signed,
        "owners_profit": owners_profit,
        "nci_profit": nci_profit,
        "oci_total": oci_total,
        "owners_oci": owners_oci,
        "nci_oci": nci_oci,
        "nci_total": nci_total,
        "nci_acq_total": nci_acq_total,
        "other_equity": heads[eq_key]["amount"],
        "owners_eq_total": owners_eq_total,
        "plcls": plcls,
        "assoc_profit_total": assoc_profit_total,
        "assoc_oci_total": assoc_oci_total,
        "assoc_inv_codes": assoc_inv_codes,
        "work": work,
        "assoc_work": assoc_work,
        "div_work": div_work,
        "up_work": up_work,
        "goodwill_total": goodwill_total,
        "capres_total": capres_total,
        "postacq_total": postacq_total,
        "journal": journal,
        "warnings": warnings,
    }


def _merge_py(cy_stmts, py_stmts):
    """Attach prior-year amounts to CY BS, PL, and OCI statements."""
    for key in ("BS", "PL", "OCI"):
        if key not in cy_stmts or key not in py_stmts:
            continue
        cy_rows, py_rows = cy_stmts[key]["rows"], py_stmts[key]["rows"]
        if len(cy_rows) == len(py_rows) and all(a["label"] == b["label"] for a, b in zip(cy_rows, py_rows)):
            for r, pr in zip(cy_rows, py_rows):
                r["py_amount"] = pr.get("amount")
        else:
            py_by = {}
            cur_sec = None
            for pr in py_rows:
                if pr["kind"] == "sec":
                    cur_sec = pr["label"]
                py_by[(cur_sec, pr["label"])] = pr.get("amount")
            cur_sec = None
            for r in cy_rows:
                if r["kind"] == "sec":
                    cur_sec = r["label"]
                if (cur_sec, r["label"]) in py_by:
                    r["py_amount"] = py_by[(cur_sec, r["label"])]


@tool("consol.generate", "write", "Build consolidated BS, PL, OCI (Div II), SOCE (Div II), CFS, and PY comparatives; blocks on any gap")
def generate(eng_id: int, units: str = "rupees", actor=None):
    consol_ext.ensure_tables()
    _company(eng_id, actor)
    if units not in statements.UNITS:
        raise ValueError(f"Units must be one of {', '.join(statements.UNITS)}")
    div = Decimal(statements.UNITS[units])
    g = _group(eng_id)
    fmt = g["fmt"]
    lines = _lines(fmt)
    reasons = []
    member_ids = [eng_id] + [m["eng_id"] for m in g["members"]]
    assoc_ids = [a["eng_id"] for a in g["associates"]]
    all_ids = member_ids + assoc_ids
    engs = {}
    for mid in all_ids:
        e = _company(mid, actor)
        engs[mid] = e
        if e["division"] != fmt or e["fy"] != g["fy"]:
            reasons.append(f"Engagement {mid} is no longer {fmt} for {g['fy']}; set the group up again.")
        ok, why = statements.fs_current(mid)
        if not ok:
            reasons.append(f"{_client_name(e)} ({e['fy']}): {why}.")
    if reasons:
        return {"blocked": True, "reasons": reasons, "gaps": []}

    ctxs = {mid: statements._load(mid, engs[mid]) for mid in all_ids}
    S_cy = _signed_by_code(ctxs, use_py=False)
    cy_start, cy_end = consol_ext.fy_bounds(g["fy"])
    blk, cy = _consolidate_period(eng_id, fmt, g["fy"], lines, g, engs, S_cy, cy_start, cy_end, div, is_py=False)
    if blk:
        return blk

    statements_out = cy["statements"]
    warnings = list(cy["warnings"])

    # Prior-year comparatives & Consolidated Cash Flow Statement
    py_res = None
    has_py = ctxs[eng_id]["has_py"]
    if has_py:
        py_fy = consol_ext.py_fy_str(g["fy"])
        py_start, py_end = consol_ext.fy_bounds(py_fy)
        S_py = _signed_by_code(ctxs, use_py=True)
        # Verify any active PY member actually has PY data
        missing_py = [mid for mid in all_ids if not ctxs[mid]["has_py"]]
        if missing_py:
            warnings.append("Some group members lack prior-year TB columns; prior-year comparatives and cash flow are omitted.")
        else:
            py_blk, py_res = _consolidate_period(eng_id, fmt, py_fy, lines, g, engs, S_py, py_start, py_end, div, is_py=True)
            if py_blk:
                warnings.append("Prior-year consolidation hit a gap; prior-year comparatives and cash flow are omitted.")
                py_res = None
            else:
                _merge_py(statements_out, py_res["statements"])
                pl_sum = {
                    "pbt": cy["pbt"], "disc": cy["disc"], "tax": cy["tax"], "oci_total": cy["oci_total"],
                    "plcls": cy["plcls"], "eq_cy": cy["owners_eq_total"], "eq_py": py_res["owners_eq_total"],
                    "owners_profit": cy["owners_profit"], "owners_oci": cy["owners_oci"],
                }
                nci_info = {
                    "nci_cy": cy["nci_total"], "nci_py": py_res["nci_total"],
                    "nci_profit_cy": cy["nci_profit"], "nci_oci_cy": cy["nci_oci"],
                }
                cfs_stmt, cfs_net, cfs_dcash = consol_ext.build_consol_cfs(
                    lines, cy["C"], py_res["C"], pl_sum, nci_info,
                    cy["assoc_profit_total"], cy["assoc_oci_total"], cy["assoc_inv_codes"],
                    div, fmt == "DIV2",
                )
                statements_out["CFS"] = cfs_stmt
    else:
        warnings.append("No prior-year column in the parent trial balance; prior-year comparatives and cash flow statement are omitted.")

    # Consolidated SOCE (Division II)
    soce_oe = soce_nci = None
    if fmt == "DIV2":
        soce_stmt, soce_oe, soce_nci = consol_ext.build_consol_soce(
            ctxs[eng_id], cy["bs_heads"], cy["owners_profit"], cy["owners_oci"],
            cy["nci_total"], cy["nci_profit"], cy["nci_oci"], py_res, div,
        )
        statements_out["SOCE"] = soce_stmt

    order = ("BS", "PL", "OCI", "SOCE", "CFS")
    statements_out = {k: statements_out[k] for k in order if k in statements_out}
    for st in statements_out.values():
        for r in st["rows"]:
            for k in ("note", "amount", "py_amount"):
                r.setdefault(k, None)

    tol = intake.tolerance() * len(member_ids)
    ties = [
        {"name": "consol_bs_balances", "what": "Consolidated total assets = total equity and liabilities (incl. NCI)",
         "left": float(cy["as_t"]), "right": float(cy["el_t"]), "diff": float(cy["as_t"] - cy["el_t"]),
         "ok": abs(cy["as_t"] - cy["el_t"]) <= tol},
        {"name": "consol_profit_ties", "what": "Consolidated profit = profit from members' P&L lines after eliminations + associates",
         "left": float(cy["pat"]), "right": float(cy["pat_signed"]), "diff": float(cy["pat"] - cy["pat_signed"]),
         "ok": abs(cy["pat"] - cy["pat_signed"]) < PAISA},
        {"name": "consol_profit_split", "what": "Owners' share + NCI share = consolidated profit",
         "left": float(cy["owners_profit"] + cy["nci_profit"]), "right": float(cy["pat"]),
         "diff": float(cy["owners_profit"] + cy["nci_profit"] - cy["pat"]),
         "ok": abs(cy["owners_profit"] + cy["nci_profit"] - cy["pat"]) < PAISA},
        {"name": "consol_journal_balances", "what": "Consolidation journal: debits = credits",
         "left": sum(j["debit"] for j in cy["journal"]), "right": sum(j["credit"] for j in cy["journal"]),
         "diff": sum(j["debit"] - j["credit"] for j in cy["journal"]),
         "ok": abs(sum(Decimal(repr(j["debit"])) - Decimal(repr(j["credit"])) for j in cy["journal"])) < PAISA},
        {"name": "consol_pairs_net_zero", "what": "Every intercompany pair agrees in both members and nets to nil",
         "left": float(len(g["elims"])), "right": float(len(g["elims"])), "diff": 0.0, "ok": True},
    ]
    if "CFS" in statements_out:
        ties.append({"name": "consol_cfs_cash", "what": "Consolidated net cash movement per CFS = change in consolidated cash",
                     "left": float(cfs_net), "right": float(cfs_dcash), "diff": float(cfs_net - cfs_dcash),
                     "ok": abs(cfs_net - cfs_dcash) < PAISA})
    if "SOCE" in statements_out:
        ties.append({"name": "consol_soce_equity", "what": "Consolidated SOCE closing (Other equity + NCI) = BS (Other equity + NCI)",
                     "left": float(soce_oe + soce_nci), "right": float(cy["other_equity"] + cy["nci_total"]),
                     "diff": float((soce_oe + soce_nci) - (cy["other_equity"] + cy["nci_total"])),
                     "ok": abs((soce_oe + soce_nci) - (cy["other_equity"] + cy["nci_total"])) < PAISA})

    if not ties[0]["ok"]:
        return {"blocked": True,
                "reasons": [f"The consolidated balance sheet does not balance: difference {cy['as_t'] - cy['el_t']:,.2f}"],
                "gaps": [{"kind": "bs_unbalanced", "what": "Consolidated balance sheet",
                          "difference": float(cy["as_t"] - cy["el_t"])}],
                "tie_outs": ties}
    if units != "rupees":
        warnings.append(f"Amounts are shown in {units}, rounded per line; totals are computed on unrounded figures.")
    warnings.append("NCI is measured at its proportionate share of net assets.")

    working = {
        "subsidiaries": cy["work"],
        "associates": cy["assoc_work"],
        "unrealised_profit": cy["up_work"],
        "intra_group_dividends": cy["div_work"],
        "goodwill": float(cy["goodwill_total"]),
        "capital_reserve": float(cy["capres_total"]),
        "nci": float(cy["nci_total"]),
        "nci_share_of_profit": float(cy["nci_profit"]),
        "nci_share_of_oci": float(cy["nci_oci"]),
        "group_share_post_acq_reserves": float(cy["postacq_total"]),
        "share_of_associate_profit": float(cy["assoc_profit_total"]),
        "share_of_associate_oci": float(cy["assoc_oci_total"]),
        "profit_for_year": float(cy["pat"]),
        "profit_owners": float(cy["owners_profit"]),
        "journal": cy["journal"],
    }
    out = {
        "blocked": False, "format": fmt, "fy": g["fy"], "units": units, "parent_eng_id": eng_id,
        "members": member_ids, "associates": assoc_ids, "has_py": py_res is not None,
        "statements": statements_out, "working": working, "tie_outs": ties, "warnings": warnings,
        "gaps": [], "ties_ok": all(t["ok"] for t in ties), "generated_at": _now(),
    }
    db.x("INSERT OR REPLACE INTO consol_result(group_id, payload, stamp, generated_by, generated_at) VALUES (?,?,?,?,?)",
         (g["id"], json.dumps(out), _stamp(g), actor, out["generated_at"]))
    return out


def _client_name(e):
    r = db.q1("SELECT name FROM client WHERE id=?", (e["client_id"],))
    return r["name"] if r else f"engagement {e['id']}"


@tool("consol.get", "read", "The consolidation group, its pairs, associates, unrealised profit, dividends, and saved statements")
def get(eng_id: int, actor=None):
    consol_ext.ensure_tables()
    _company(eng_id, actor)
    g = db.q1("SELECT * FROM consol_group WHERE parent_eng_id=?", (eng_id,))
    if not g:
        return {"group": None, "generated": False}
    g = _group(eng_id)
    for m in g["members"]:
        _eng_or_403(m["eng_id"], actor)
    for a in g["associates"]:
        _eng_or_403(a["eng_id"], actor)
    r = db.q1("SELECT * FROM consol_result WHERE group_id=?", (g["id"],))
    base = {
        "group": {"id": g["id"], "parent_eng_id": eng_id, "format": g["fmt"], "fy": g["fy"],
                  "subsidiaries": g["members"], "associates": g["associates"]},
        "pairs": g["elims"],
        "unrealised": g["unrealised"],
        "dividends": g["dividends"],
    }
    if not r:
        return {**base, "generated": False, "current": False}
    current = r["stamp"] == _stamp(g)
    return {**base, "generated": True, "current": current,
            "reason": "" if current else "A member's statements or the group inputs changed after consolidation; generate again",
            **json.loads(r["payload"])}
