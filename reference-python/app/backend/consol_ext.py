"""Helper module for extended consolidation features (Decimal-only arithmetic):
  - Schema setup for associates/JVs, unrealised profit, intra-group dividends, and optional member/elim columns
  - Mid-year acquisition time-apportionment (pre/post P&L, OCI, acquisition-date net assets)
  - AS 21 excess losses beyond minority interest with profit recovery
  - Unrealised intra-group profit in inventory and fixed assets (with deferred tax & NCI adjustment)
  - Intra-group dividends elimination
  - Associates and joint ventures (equity method per AS 23 / Ind AS 28)
  - Consolidated Cash Flow Statement (AS 3 / Ind AS 7, indirect method)
  - Consolidated Statement of Changes in Equity (Division II / Ind AS)
"""
import datetime as _dt
from decimal import Decimal

from . import db, statements

ZERO = Decimal(0)
ONE = Decimal(1)
HUNDRED = Decimal(100)


def ensure_tables():
    """Idempotently create extended consolidation tables and columns."""
    db.x("""CREATE TABLE IF NOT EXISTS consol_associate (
      group_id INTEGER NOT NULL, eng_id INTEGER NOT NULL, kind TEXT NOT NULL DEFAULT 'associate',
      ownership_pct TEXT, acquisition_date TEXT, investment_code TEXT, cost TEXT,
      share_capital_at_acq TEXT, reserves_at_acq TEXT, unrealised_profit TEXT DEFAULT '0',
      PRIMARY KEY (group_id, eng_id))""")
    db.x("""CREATE TABLE IF NOT EXISTS consol_unrealised (
      id INTEGER PRIMARY KEY AUTOINCREMENT, group_id INTEGER NOT NULL,
      seller_eng_id INTEGER NOT NULL, buyer_eng_id INTEGER NOT NULL,
      asset_type TEXT NOT NULL, asset_code TEXT, pl_code TEXT,
      unrealised_profit TEXT NOT NULL, excess_depreciation TEXT DEFAULT '0',
      dep_code TEXT, tax_rate TEXT DEFAULT '0', narration TEXT)""")
    db.x("""CREATE TABLE IF NOT EXISTS consol_dividend (
      id INTEGER PRIMARY KEY AUTOINCREMENT, group_id INTEGER NOT NULL,
      payer_eng_id INTEGER NOT NULL, recipient_eng_id INTEGER NOT NULL,
      amount TEXT NOT NULL, income_code TEXT, equity_code TEXT,
      pre_acquisition INTEGER DEFAULT 0, narration TEXT)""")
    _ensure_col("consol_member", "prior_excess_loss", "TEXT DEFAULT '0'")
    _ensure_col("consol_member", "minority_binding_obligation", "INTEGER DEFAULT 0")
    _ensure_col("consol_elim", "py_amount", "TEXT")
    _ensure_col("consol_elim", "py_amount_b", "TEXT")


def _ensure_col(table, col, col_def):
    cols = {r["name"] for r in db.q(f"PRAGMA table_info({table})")}
    if col not in cols:
        db.x(f"ALTER TABLE {table} ADD COLUMN {col} {col_def}")


def fy_bounds(fy):
    """Return (start_date, end_date) for an Indian FY string like '2025-26'."""
    y = int(fy[:4])
    return _dt.date(y, 4, 1), _dt.date(y + 1, 3, 31)


def py_fy_str(fy):
    """Return the prior-year FY string for '2025-26' -> '2024-25'."""
    y = int(fy[:4]) - 1
    return f"{y}-{str(y + 1)[-2:]}"


def acq_fractions(acq_date, fy_start, fy_end):
    """Return (in_period, pre_frac, post_frac) for an acquisition date against [fy_start, fy_end]."""
    if acq_date > fy_end:
        return False, ZERO, ZERO
    if acq_date <= fy_start:
        return True, ZERO, ONE
    total_days = Decimal((fy_end - fy_start).days + 1)
    pre_days = Decimal((acq_date - fy_start).days)
    pre_frac = pre_days / total_days
    post_frac = ONE - pre_frac
    return True, pre_frac, post_frac


def as21_nci_and_excess(fmt, p, binding, E, pre_pat, pre_oci, post_pat, post_oci, A_base):
    """Compute NCI, NCI share of profit/OCI, post-acquisition reserves, and AS 21 excess-loss tracking.

    For DIV1 (AS 21) when p < 1 and not binding:
      - Losses beyond minority's interest are absorbed by the majority (NCI floored at 0).
      - Subsequent profits are allocated to majority until prior excess losses are recovered.
    """
    NA_open = E + pre_pat + pre_oci
    NA = NA_open + post_pat + post_oci
    if fmt != "DIV1" or p == ONE or binding:
        nci = (ONE - p) * NA
        return {
            "nci": nci,
            "nci_profit": (ONE - p) * post_pat,
            "nci_oci": (ONE - p) * post_oci,
            "post_acq": p * (E - A_base),
            "excess_absorbed": ZERO,
            "excess_recovered": ZERO,
            "excess_unrecovered": ZERO,
        }

    prior_excess = max(ZERO, -(ONE - p) * NA_open)
    if NA < ZERO:
        nci = ZERO
        excess_unrecovered = (ONE - p) * (-NA)
        nci_open = max(ZERO, (ONE - p) * NA_open)
        if prior_excess == ZERO:
            nci_profit = -nci_open
            nci_oci = ZERO
            excess_absorbed = excess_unrecovered
            excess_recovered = ZERO
            post_acq = p * (E - A_base)
        else:
            nci_profit = ZERO
            nci_oci = ZERO
            post_acq = p * (E - A_base) - prior_excess
            if post_pat + post_oci > ZERO:
                excess_recovered = min(prior_excess, (ONE - p) * (post_pat + post_oci))
                excess_absorbed = ZERO
            else:
                excess_recovered = ZERO
                excess_absorbed = (ONE - p) * (-(post_pat + post_oci))
        return {
            "nci": nci,
            "nci_profit": nci_profit,
            "nci_oci": nci_oci,
            "post_acq": post_acq,
            "excess_absorbed": excess_absorbed,
            "excess_recovered": excess_recovered,
            "excess_unrecovered": excess_unrecovered,
        }

    # NA >= ZERO
    nci = (ONE - p) * NA
    if prior_excess > ZERO:
        return {
            "nci": nci,
            "nci_profit": (ONE - p) * post_pat - prior_excess,
            "nci_oci": (ONE - p) * post_oci,
            "post_acq": p * (E - A_base) - prior_excess,
            "excess_absorbed": ZERO,
            "excess_recovered": prior_excess,
            "excess_unrecovered": ZERO,
        }
    return {
        "nci": nci,
        "nci_profit": (ONE - p) * post_pat,
        "nci_oci": (ONE - p) * post_oci,
        "post_acq": p * (E - A_base),
        "excess_absorbed": ZERO,
        "excess_recovered": ZERO,
        "excess_unrecovered": ZERO,
    }


def default_codes(fmt):
    """Default master codes for unrealised profit, deferred tax, and dividends."""
    if fmt == "DIV2":
        return {
            "inventory_asset": "IA_AS037",
            "inventory_pl": "IA_PL013",
            "fixed_asset": "IA_AS004",
            "fixed_asset_pl": "IA_PL040",
            "dep_pl": "IA_PL024",
            "dta": "IA_AS030",
            "dt_pl": "IA_PL043",
            "div_income": "IA_PL005",
        }
    return {
        "inventory_asset": "CO_AS030",
        "inventory_pl": "CO_PL018",
        "fixed_asset": "CO_AS004",
        "fixed_asset_pl": "CO_PL057",
        "dep_pl": "CO_PL053",
        "dta": "CO_AS021",
        "dt_pl": "CO_PL059",
        "div_income": "CO_PL006",
    }


def build_consol_cfs(lines, C_cy, C_py, pl_summary, nci_info, assoc_profit_cy, assoc_oci_cy,
                     assoc_inv_codes, div, div2):
    """Build Consolidated Cash Flow Statement (AS 3 / Ind AS 7, indirect method).

    `pl_summary` has keys: pbt, disc, tax, oci_total, plcls (dict of cf_class -> signed normal value),
    and `eq_cy`, `eq_py` (total owners' equity on BS), `owners_profit`, `owners_oci`.
    """
    mv = {}
    cash_cy = ZERO
    cash_py = ZERO
    head_cls = {}
    for ln in sorted(lines.values(), key=lambda x: x["order"]):
        if ln["statement"] == "BS" and ln["cf_class"] not in ("NONE", "OPERATING_NONCASH"):
            head_cls.setdefault((ln["side"], ln["group"], ln["heading"]), ln["cf_class"])

    eq_groups = ("Shareholders' funds", "Equity")
    for code, ln in lines.items():
        if ln["statement"] != "BS":
            continue
        if ln["side"] == "EQUITY_LIAB" and ln["group"] in eq_groups:
            continue
        cls = ln["cf_class"]
        k = (ln["side"], ln["group"], ln["heading"])
        if cls in ("NONE", "OPERATING_NONCASH"):
            cls = head_cls.get(k, cls)
        if cls == "PROFIT":
            cls = "FINANCING" if ln["side"] == "EQUITY_LIAB" and ln["current"] is None else "OPERATING_WC"
        gs = statements._gs(ln) * (1 if (ln.get("normal_balance") or "DR") == "DR" else -1)
        a = C_cy.get(code, ZERO) * gs
        b = C_py.get(code, ZERO) * gs
        if cls == "CASH":
            cash_cy += a
            cash_py += b
        key = (cls, ln["side"], ln["heading"] + statements._fin_tag(ln["group"]))
        mv[key] = mv.get(key, ZERO) + (a - b)

    def tot(cls, side):
        return sum((v for (cl, sd, _), v in mv.items() if cl == cls and sd == side), ZERO)

    def q(v):
        return statements._q(v, div)

    rows = []

    def section(title, items, total_label):
        t = ZERO
        rows.append({"kind": "sec", "label": title})
        for lab, amt in items:
            if amt != ZERO:
                rows.append({"kind": "line", "label": lab, "amount": q(amt)})
            t += amt
        rows.append({"kind": "total", "label": total_label, "amount": q(t)})
        return t

    plcls = pl_summary["plcls"]
    wc = []
    for (cl, sd, lab), d in mv.items():
        if cl == "OPERATING_WC" and d != ZERO:
            wc.append((("(Increase) / decrease in " if sd == "ASSETS" else "Increase / (decrease) in ") + lab.lower(),
                       -d if sd == "ASSETS" else d))

    ops = [
        ("Profit before tax", pl_summary["pbt"]),
        ("Profit from discontinued operations", pl_summary["disc"]),
        ("Add: depreciation, amortisation and impairment", -plcls.get("OPERATING_NONCASH", ZERO)),
        ("Add: finance costs", -plcls.get("FINANCING", ZERO)),
        ("Less: other income shown under investing activities", -plcls.get("INVESTING", ZERO)),
    ]
    if assoc_profit_cy != ZERO:
        ops.append(("Less: share of profit of associates and joint ventures", -assoc_profit_cy))
    ops += wc

    oci_cls = {}
    for cd, ln in lines.items():
        if ln["statement"] == "OCI":
            k = "INVESTING" if ln["cf_class"] == "INVESTING" else "TAX" if ln["cf_class"] == "TAX" else "OPERATING"
            oci_cls[k] = oci_cls.get(k, ZERO) - C_cy.get(cd, ZERO) * statements._gs(ln)
    if div2 and oci_cls.get("OPERATING", ZERO) != ZERO:
        ops.append(("Other comprehensive income items (non-cash)", oci_cls["OPERATING"]))

    ops.append(("Income taxes paid (net of refunds)",
                -(pl_summary["tax"] - oci_cls.get("TAX", ZERO) - tot("TAX", "EQUITY_LIAB") + tot("TAX", "ASSETS"))))
    cfo = section("A. Cash flows from operating activities", ops, "Net cash from operating activities")

    # Investing: exclude non-cash equity-method share of profit/OCI from investment movement
    inv_asset_mv = tot("INVESTING", "ASSETS") - assoc_profit_cy - assoc_oci_cy
    inv = [
        ("Purchase / (sale) of property, plant, equipment, intangibles and investments (net)",
         -(inv_asset_mv - tot("INVESTING", "EQUITY_LIAB")) + plcls.get("OPERATING_NONCASH", ZERO)),
        ("Interest, dividend and other income received", plcls.get("INVESTING", ZERO)),
    ]
    if div2 and oci_cls.get("INVESTING", ZERO) != ZERO:
        inv.append(("Fair value changes on instruments through other comprehensive income (non-cash)", oci_cls["INVESTING"]))
    cfi = section("B. Cash flows from investing activities", inv, "Net cash from investing activities")

    eq_other = (pl_summary["eq_cy"] - pl_summary["owners_profit"] - pl_summary["owners_oci"]) - pl_summary["eq_py"]
    nci_other = (nci_info["nci_cy"] - nci_info["nci_profit_cy"] - nci_info["nci_oci_cy"]) - nci_info["nci_py"]

    fin_items = [("Proceeds / (repayment) - " + lab.lower(), d) for (cl, sd, lab), d in mv.items()
                 if cl in ("FINANCING", "NONE") and sd == "EQUITY_LIAB"]
    fin_items += [("(Increase) / decrease in " + lab.lower(), -d) for (cl, sd, lab), d in mv.items()
                  if cl == "FINANCING" and sd == "ASSETS"]
    fin_items.append(("Dividends, share capital and other movements in owners' equity", eq_other))
    if nci_other != ZERO:
        fin_items.append(("Non-controlling interests: acquisitions / dividends / other movements", nci_other))
    fin_items.append(("Finance costs paid", plcls.get("FINANCING", ZERO)))
    cff = section("C. Cash flows from financing activities", fin_items, "Net cash from financing activities")

    net = cfo + cfi + cff
    rows.append({"kind": "total", "label": "Net increase / (decrease) in cash and cash equivalents (A+B+C)", "amount": q(net)})
    rows.append({"kind": "line", "label": "Cash and cash equivalents at the beginning of the year", "amount": q(cash_py)})
    rows.append({"kind": "total", "label": "Cash and cash equivalents at the end of the year", "amount": q(cash_py + net)})
    return {"title": "Consolidated Cash Flow Statement (indirect method)", "rows": rows}, net, cash_cy - cash_py


def build_consol_soce(parent_ctx, bs_heads, owners_profit, owners_oci, nci_total, nci_profit, nci_oci,
                      py_working, div):
    """Build Consolidated Statement of Changes in Equity for Division II (Ind AS)."""
    def q(v):
        return statements._q(v, div)

    rows = []
    # A. Equity share capital (from parent's TB, since subsidiary share capital is eliminated)
    sc_ledgers = [L for L in parent_ctx["ledgers"]
                  if L["ln"]["statement"] == "BS" and L["ln"]["heading"] == "Equity share capital"]
    sc_close = sum((L["norm"] for L in sc_ledgers), ZERO)
    col_open = any(L["opening"] != ZERO for L in parent_ctx["ledgers"])
    sc_open = ZERO
    has_sc_open = True
    for L in sc_ledgers:
        if col_open:
            sc_open += L["opening"] * L["sign"]
        elif L["py"] is not None:
            sc_open += L["py"] * L["sign"]
        else:
            has_sc_open = False
    sc_change = sc_close - sc_open if has_sc_open else sc_close
    rows.append({"kind": "sec", "label": "A. Equity share capital"})
    rows.append({"kind": "line", "label": "Balance at the beginning of the reporting period",
                 "amount": q(sc_open) if has_sc_open else None})
    rows.append({"kind": "line", "label": "Changes in equity share capital during the year",
                 "amount": q(sc_change)})
    rows.append({"kind": "total", "label": "Balance at the end of the reporting period",
                 "amount": q(sc_close)})

    # B. Other equity (attributable to owners of the parent)
    oe_key = next((k for k in bs_heads if k[2] == "Other equity" and k[0] == "EQUITY_LIAB"), None)
    oe_close = bs_heads[oe_key]["amount"] if oe_key else ZERO
    if py_working is not None:
        oe_open = Decimal(str(py_working["other_equity"]))
    else:
        oe_ledgers = [L for L in parent_ctx["ledgers"]
                      if L["ln"]["statement"] == "BS" and L["ln"]["heading"] == "Other equity"]
        oe_open = ZERO
        for L in oe_ledgers:
            if col_open:
                oe_open += L["opening"] * L["sign"]
            elif L["py"] is not None:
                oe_open += L["py"] * L["sign"]
            elif L["ln"]["cf_class"] == "PROFIT":
                oe_open += L["norm"]
    oe_other_mv = oe_close - oe_open - owners_profit - owners_oci
    rows.append({"kind": "sec", "label": "B. Other equity (attributable to owners of the parent)"})
    rows.append({"kind": "line", "label": "Balance at the beginning of the reporting period", "amount": q(oe_open)})
    rows.append({"kind": "line", "label": "Profit for the year", "amount": q(owners_profit)})
    rows.append({"kind": "line", "label": "Other comprehensive income for the year", "amount": q(owners_oci)})
    if oe_other_mv != ZERO:
        rows.append({"kind": "line", "label": "Transfers, acquisition reserves and other movements", "amount": q(oe_other_mv)})
    rows.append({"kind": "total", "label": "Balance at the end of the reporting period", "amount": q(oe_close)})

    # C. Non-controlling interests
    nci_open = Decimal(str(py_working["nci_total"])) if py_working is not None else ZERO
    nci_other_mv = nci_total - nci_open - nci_profit - nci_oci
    rows.append({"kind": "sec", "label": "C. Non-controlling interests"})
    rows.append({"kind": "line", "label": "Balance at the beginning of the reporting period", "amount": q(nci_open)})
    rows.append({"kind": "line", "label": "Profit for the year", "amount": q(nci_profit)})
    rows.append({"kind": "line", "label": "Other comprehensive income for the year", "amount": q(nci_oci)})
    if nci_other_mv != ZERO:
        rows.append({"kind": "line", "label": "Acquisitions, dividends and other movements", "amount": q(nci_other_mv)})
    rows.append({"kind": "total", "label": "Balance at the end of the reporting period", "amount": q(nci_total)})

    return {"title": "Consolidated Statement of Changes in Equity", "rows": rows}, oe_close, nci_total
