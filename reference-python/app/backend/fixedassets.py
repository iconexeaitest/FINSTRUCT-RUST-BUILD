"""Fixed asset register, Companies Act (Schedule II) depreciation and Income-tax block depreciation (S4).

Numbers are computed here, never by a model. Statutory figures (useful lives, residual cap, tax rates, the 180-day
fraction) are read from rules.json through rules_loader; nothing statutory is typed in this file.

Conventions (stated so the user can check them against the office's practice):
* Each register row is one asset or one class with at most one addition and one disposal in the year; use more rows
  for more events.
* Days are counted inclusive of the day of addition and exclusive of the day of disposal, over the actual days in the
  financial year (365 or 366).
* Straight-line: depreciable amount = cost x (1 - residual%); yearly charge = depreciable amount / life. Written down
  value: rate = 1 - residual%^(1/life) on the opening net block; both are capped so the net block never goes below
  the residual value. Intangibles use the life the user enters (Schedule II does not cover them) with no catalogue.
* Residual value may not exceed the cap in rules.json (Schedule II); a life different from the catalogue life needs a
  reason, which is stored.
* Income-tax block: depreciation = rate x (opening WDV + additions used 180 days or more - sale proceeds) plus
  rate x 50% x additions used less than 180 days (fraction from rules.json). A block whose pool is nil or negative
  after sales gets no depreciation and is flagged (capital gain/loss on block ceasing is the user's call).
  Additional depreciation, and the Income-tax Act 2025 rate table, are not computed (flagged).
"""
import datetime as _dt
import json
from decimal import ROUND_HALF_UP, Decimal

from . import db, rules_loader
from .harness import tool
from .intake import _eng_or_403

ZERO = Decimal(0)
KINDS = ("PPE", "INTANGIBLE")
METHODS = ("SLM", "WDV", "NONE")  # NONE: not depreciated (freehold land, capital work in progress)
HEADINGS = {"PPE": ("Property, Plant and Equipment", "Fixed assets"), "INTANGIBLE": ("Intangible assets", "Other intangible assets")}


def _d(v):
    try:
        x = Decimal(str(v if v not in (None, "") else 0).replace(",", ""))
    except Exception:  # noqa: BLE001
        raise ValueError(f"{v!r} is not a number") from None
    if not x.is_finite() or abs(x) > Decimal("1e15"):
        raise ValueError(f"{v!r} is not a usable amount")
    return x


def _p(x):
    return x.quantize(Decimal("0.01"), rounding=ROUND_HALF_UP)


def _now():
    return _dt.datetime.now().isoformat(timespec="seconds")


def _fy_dates(fy):
    y = int(fy[:4])
    return _dt.date(y, 4, 1), _dt.date(y + 1, 3, 31)


def _date(s, what):
    try:
        return _dt.date.fromisoformat(s) if s else None
    except (TypeError, ValueError):
        raise ValueError(f"{what} must be a date like 2025-10-01") from None


def _catalog():
    return {c["key"]: c for c in rules_loader.value("schedule_ii.useful_life.catalog")}


# ---------------------------------------------------------------------------------------------- computation
def depreciate(a, fy):
    """Companies Act charge for one register row. Returns dict of Decimals plus notes."""
    start, end = _fy_dates(fy)
    ndays = Decimal((end - start).days + 1)
    cost_open, acc_open = _d(a["cost_open"]), _d(a["accdep_open"])
    add_cost, del_cost, del_acc = _d(a["add_cost"]), _d(a["del_cost"]), _d(a["del_accdep"])
    res = _d(a["residual_pct"]) / 100
    life = _d(a["life_years"])
    ad, dd = _date(a["add_date"], "Addition date"), _date(a["del_date"], "Disposal date")
    notes = []
    if a["method"] == "NONE":
        cc = cost_open + add_cost - del_cost
        return {"dep": ZERO, "dep_keep": ZERO, "dep_add": ZERO, "dep_del": ZERO, "cost_close": cc,
                "accdep_close": acc_open - del_acc, "net_close": cc - (acc_open - del_acc), "notes": notes}
    if life <= 0:
        raise ValueError("Useful life must be more than zero")
    add_days = Decimal((end - ad).days + 1) if (add_cost > 0 and ad) else ZERO
    del_days = Decimal((dd - start).days) if (del_cost > 0 and dd) else ndays
    keep_cost, keep_acc = cost_open - del_cost, acc_open - del_acc

    def slm(cost, acc, days):
        full = cost * (1 - res) / life * days / ndays
        room = max(ZERO, cost * (1 - res) - acc)
        return min(full, room)

    def wdv(cost, acc, days):
        if res <= 0:
            raise ValueError("Written down value needs a residual value above zero")
        rate = 1 - float(res) ** (1 / float(life))
        full = (cost - acc) * Decimal(rate) * days / ndays
        room = max(ZERO, (cost - acc) - cost * res)
        return min(full, room)

    f = slm if a["method"] == "SLM" else wdv
    dep_keep = f(keep_cost, keep_acc, ndays)
    dep_del = f(del_cost, del_acc, del_days) if del_cost > 0 else ZERO
    dep_add = f(add_cost, ZERO, add_days) if add_cost > 0 else ZERO
    dep_keep, dep_del, dep_add = _p(dep_keep), _p(dep_del), _p(dep_add)
    dep = dep_keep + dep_del + dep_add
    cost_close = cost_open + add_cost - del_cost
    # accumulated depreciation on the disposed part, including this year's charge, leaves the register
    acc_close = acc_open - del_acc + dep_keep + dep_add
    if del_cost > 0 and a["proceeds"] is not None:
        gain = _d(a["proceeds"]) - (del_cost - del_acc - dep_del)
        notes.append(f"Profit / (loss) on disposal: {_p(gain):,.2f} (proceeds less net block at disposal)")
    return {"dep": dep, "dep_keep": dep_keep, "dep_add": dep_add, "dep_del": dep_del, "cost_close": cost_close,
            "accdep_close": acc_close, "net_close": cost_close - acc_close, "notes": notes}


def it_block(b, adds_full, adds_half, fy):
    rates = {r["key"]: r for r in rules_loader.value("income_tax_depreciation.rates_table")}
    r = rates.get(b["rate_key"])
    if not r:
        raise ValueError(f"Unknown tax block {b['rate_key']!r}")
    rate = Decimal(str(r["rate"])) / 100
    half = Decimal(str(rules_loader.value("income_tax_depreciation.180_day_rule"))) / 100
    open_, proceeds = _d(b["wdv_open"]), _d(b["proceeds"])
    pool_full = open_ + adds_full - proceeds
    over = max(ZERO, -pool_full)
    base_full = max(ZERO, pool_full)
    base_half = max(ZERO, adds_half - over)
    flag = None
    if open_ + adds_full + adds_half - proceeds <= 0:
        base_full = base_half = ZERO
        flag = "Pool is nil or negative after sales: no depreciation; consider block-ceasing capital gain/loss"
    dep = _p(rate * base_full + rate * half * base_half)
    return {"rate_key": b["rate_key"], "label": r["label"], "rate": float(r["rate"]), "wdv_open": open_,
            "additions_full": adds_full, "additions_half": adds_half, "proceeds": proceeds, "dep": dep,
            "wdv_close": open_ + adds_full + adds_half - proceeds - dep, "flag": flag}


def _citation(fy):
    new = int(fy[:4]) >= 2026
    k = "income_tax_act_2025.depreciation_section" if new else "income_tax_depreciation.180_day_rule"
    return ("Income-tax Act 2025, s. 33" if new else "Income-tax Act 1961, s. 32"), rules_loader.verified(k), new


# ---------------------------------------------------------------------------------------------- tools
def _asset_rows(eng_id):
    return db.q("SELECT * FROM fa_asset WHERE eng_id=? ORDER BY id", (eng_id,))


@tool("fa.catalog", "read", "Useful-life catalogue, tax block rates and the residual cap, from rules.json")
def catalog(actor=None):
    return {"useful_life": rules_loader.value("schedule_ii.useful_life.catalog"),
            "tax_rates": rules_loader.value("income_tax_depreciation.rates_table"),
            "residual_max_pct": rules_loader.value("schedule_ii.residual_value_max_pct")}


def _check(a):
    kind = (a.get("kind") or "PPE").upper()
    if kind not in KINDS:
        raise ValueError("Kind must be PPE or INTANGIBLE")
    method = (a.get("method") or "SLM").upper()
    if method not in METHODS:
        raise ValueError("Method must be SLM, WDV or NONE (not depreciated)")
    if not (a.get("description") or "").strip():
        raise ValueError("Describe the asset")
    out = {"kind": kind, "method": method, "category": (a.get("category") or "").strip(),
           "description": a["description"].strip()}
    for k in ("cost_open", "accdep_open", "add_cost", "del_cost", "del_accdep", "proceeds"):
        v = _d(a.get(k))
        if v < 0:
            raise ValueError(f"{k} cannot be negative")
        out[k] = float(v)
    if out["accdep_open"] > out["cost_open"]:
        raise ValueError("Opening accumulated depreciation exceeds opening cost")
    if out["del_cost"] > out["cost_open"]:
        raise ValueError("Disposed cost exceeds opening cost; record a same-year addition and disposal on separate rows")
    if out["del_accdep"] > out["accdep_open"] or out["del_accdep"] > out["del_cost"]:
        raise ValueError("Accumulated depreciation on the disposal is more than is held")
    out["add_date"], out["del_date"] = (a.get("add_date") or None), (a.get("del_date") or None)
    if out["add_cost"] > 0 and not out["add_date"]:
        raise ValueError("An addition needs its date")
    if out["del_cost"] > 0 and not out["del_date"]:
        raise ValueError("A disposal needs its date")
    life = _d(a.get("life_years"))
    if kind == "PPE" and a.get("life_key"):
        cat = _catalog().get(a["life_key"])
        if not cat:
            raise ValueError("Unknown useful-life class")
        if life == 0:
            life = Decimal(cat["years"])
        elif life != Decimal(cat["years"]) and len((a.get("life_reason") or "").strip()) < 5:
            raise ValueError(f"Schedule II gives {cat['years']} years for this class; give the reason for using {life}")
    if life <= 0 and method != "NONE":
        raise ValueError("Enter the useful life in years (or pick a class)")
    out["life_years"], out["life_key"], out["life_reason"] = float(life), a.get("life_key"), (a.get("life_reason") or "").strip()
    res = _d(a.get("residual_pct", 5 if kind == "PPE" else 0))
    cap = Decimal(str(rules_loader.value("schedule_ii.residual_value_max_pct")))
    if res < 0 or (kind == "PPE" and res > cap):
        raise ValueError(f"Residual value must be between 0 and {cap}% of cost for property, plant and equipment")
    if kind == "INTANGIBLE" and res > 100:
        raise ValueError("Residual value cannot exceed 100% of cost")
    if method == "WDV" and res <= 0:
        raise ValueError("Written down value needs a residual value above zero (use straight line for nil residual)")
    if out["del_cost"] > 0 and out["del_cost"] == out["cost_open"] and out["del_accdep"] != out["accdep_open"]:
        raise ValueError("A full disposal must remove all the accumulated depreciation held on the asset")
    out["residual_pct"] = float(res)
    out["it_rate_key"] = a.get("it_rate_key") or None
    if out["it_rate_key"] and out["it_rate_key"] not in {r["key"] for r in rules_loader.value("income_tax_depreciation.rates_table")}:
        raise ValueError("Unknown tax block")
    for k in ("add_date", "del_date"):
        _date(out[k], k)
    return out


@tool("fa.save_asset", "write", "Add or change one register row")
def save_asset(eng_id: int, asset: dict, asset_id: int = None, actor=None):
    e = _eng_or_403(eng_id, actor)
    o = _check(asset)
    start, end = _fy_dates(e["fy"])
    for k in ("add_date", "del_date"):
        if o[k] and not (start <= _dt.date.fromisoformat(o[k]) <= end):
            raise ValueError(f"{k.replace('_', ' ').capitalize()} is outside the financial year {e['fy']}")
    cols = ["kind", "category", "description", "cost_open", "accdep_open", "add_cost", "add_date", "del_cost", "del_accdep",
            "del_date", "proceeds", "life_key", "life_years", "life_reason", "residual_pct", "method", "it_rate_key"]
    vals = [o[c] for c in cols]
    with db.tx():
        if asset_id:
            if not db.q1("SELECT 1 x FROM fa_asset WHERE id=? AND eng_id=?", (asset_id, eng_id)):
                raise ValueError("No such register row")
            db.x(f"UPDATE fa_asset SET {', '.join(c + '=?' for c in cols)} WHERE id=?", (*vals, asset_id))
            rid = asset_id
        else:
            rid = db.x(f"INSERT INTO fa_asset(eng_id, {', '.join(cols)}) VALUES (?, {', '.join('?' * len(cols))})", (eng_id, *vals))
        db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) VALUES (?,?,?,?,?,?,?,?,?,?)",
             (eng_id, "fa_asset", rid, "save", None, o["description"], actor, None, o["life_reason"] or None, _now()))
    return {"ok": True, "asset_id": rid}


@tool("fa.delete_asset", "write", "Remove one register row")
def delete_asset(eng_id: int, asset_id: int, actor=None):
    _eng_or_403(eng_id, actor)
    db.x("DELETE FROM fa_asset WHERE id=? AND eng_id=?", (asset_id, eng_id))
    return {"ok": True}


@tool("fa.save_block", "write", "Set a tax block's opening WDV and sale proceeds")
def save_block(eng_id: int, rate_key: str, wdv_open: float, proceeds: float = 0, actor=None):
    _eng_or_403(eng_id, actor)
    if rate_key not in {r["key"] for r in rules_loader.value("income_tax_depreciation.rates_table")}:
        raise ValueError("Unknown tax block")
    if _d(wdv_open) < 0 or _d(proceeds) < 0:
        raise ValueError("Amounts cannot be negative")
    db.x("INSERT OR REPLACE INTO fa_block(eng_id, rate_key, wdv_open, proceeds) VALUES (?,?,?,?)",
         (eng_id, rate_key, float(_d(wdv_open)), float(_d(proceeds))))
    return {"ok": True}


def compute_all(eng_id, fy):
    rows = _asset_rows(eng_id)
    start, end = _fy_dates(fy)
    out, tot = [], {k: {"dep": ZERO, "cost_close": ZERO, "accdep_close": ZERO, "net_close": ZERO} for k in KINDS}
    adds_full, adds_half = {}, {}
    for a in rows:
        r = depreciate(a, fy)
        out.append({"id": a["id"], "kind": a["kind"], "description": a["description"], "method": a["method"],
                    **{k: float(v) if isinstance(v, Decimal) else v for k, v in r.items()}})
        for k in ("dep", "cost_close", "accdep_close", "net_close"):
            tot[a["kind"]][k] += r[k]
        if a["it_rate_key"] and _d(a["add_cost"]) > 0:
            days = (end - _dt.date.fromisoformat(a["add_date"])).days + 1
            tgt = adds_full if days >= 180 else adds_half
            tgt[a["it_rate_key"]] = tgt.get(a["it_rate_key"], ZERO) + _d(a["add_cost"])
    blocks = []
    saved = {b["rate_key"]: b for b in db.q("SELECT * FROM fa_block WHERE eng_id=?", (eng_id,))}
    for rk in sorted(set(saved) | set(adds_full) | set(adds_half)):
        b = saved.get(rk) or {"rate_key": rk, "wdv_open": 0, "proceeds": 0}
        blocks.append(it_block(b, adds_full.get(rk, ZERO), adds_half.get(rk, ZERO), fy))
    cite, cite_ok, new_act = _citation(fy)
    warnings = ["Day count: inclusive of the day of addition, exclusive of the day of disposal."]
    if new_act:
        warnings.append("Tax year 2026-27 onward falls under the Income-tax Act 2025 (s. 33); the block rates used here are those "
                        "verified for the 1961 Act and have not been checked against the 2025 Act's rules.")
    if not cite_ok:
        warnings.append("The tax-depreciation citation is not verified in rules.json.")
    warnings.append("Additional depreciation and deferred tax are not computed; post those through Adjustments.")
    return rows, out, tot, blocks, cite, warnings


@tool("fa.compute", "read", "Depreciation for the year (Companies Act and tax blocks) and the register totals")
def compute(eng_id: int, actor=None):
    e = _eng_or_403(eng_id, actor)
    rows, out, tot, blocks, cite, warnings = compute_all(eng_id, e["fy"])
    book_wdv = sum((t["net_close"] for t in tot.values()), ZERO)
    tax_wdv = sum((b["wdv_close"] for b in blocks), ZERO)
    tc = {k: {a: float(b) for a, b in v.items()} for k, v in tot.items()}
    bl = [{k: (float(v) if isinstance(v, Decimal) else v) for k, v in b.items()} for b in blocks]
    return {"fy": e["fy"], "assets": out, "totals": tc, "blocks": bl, "tax_citation": cite,
            "tax_depreciation": float(sum((b["dep"] for b in blocks), ZERO)),
            "timing_difference": float(book_wdv - tax_wdv) if blocks else None, "warnings": warnings}


@tool("fa.list", "read", "Register rows and tax blocks as saved")
def list_(eng_id: int, actor=None):
    _eng_or_403(eng_id, actor)
    return {"assets": _asset_rows(eng_id), "blocks": db.q("SELECT * FROM fa_block WHERE eng_id=? ORDER BY rate_key", (eng_id,))}


@tool("fa.post_depreciation", "write", "Post the Companies Act depreciation as an adjustment entry against the TB")
def post_depreciation(eng_id: int, dep_ledger: str, accdep_ledger_id: int, kind: str = "PPE", actor=None):
    e = _eng_or_403(eng_id, actor)
    kind = (kind or "PPE").upper()
    if kind not in KINDS:
        raise ValueError("Kind must be PPE or INTANGIBLE")
    rows, out, tot, _, _, _ = compute_all(eng_id, e["fy"])
    amt = tot[kind]["dep"]
    if amt <= 0:
        raise ValueError("The register shows no depreciation to post for this kind")
    if db.q1("SELECT 1 x FROM tb_adjustment a JOIN fa_post p ON p.eng_id=a.eng_id AND p.entry_no=a.entry_no "
             "WHERE a.eng_id=? AND p.kind=? LIMIT 1", (eng_id, kind)):
        raise ValueError("Depreciation for this kind has already been posted; remove that entry first to post again")
    from . import adjustments
    r = adjustments.post(eng_id, f"Depreciation for FY {e['fy']} per fixed asset register ({kind})",
                         [{"ledger_name": dep_ledger, "debit": str(amt)}, {"tb_line_id": accdep_ledger_id, "credit": str(amt)}],
                         actor=actor)
    db.x("INSERT INTO fa_post(eng_id, entry_no, kind, amount) VALUES (?,?,?,?)", (eng_id, r["entry_no"], kind, float(amt)))
    return {**r, "amount": float(amt)}


def register_vs_bs(eng_id, fy, bs_heads):
    """Tie-out helper for statements.generate: register closing net block per kind vs the balance sheet heading."""
    rows = _asset_rows(eng_id)
    if not rows:
        return []
    _, _, tot, _, _, _ = compute_all(eng_id, fy)
    res = []
    for kind, heads in HEADINGS.items():
        if not any(a["kind"] == kind for a in rows):
            continue
        bs = sum((h["amount"] for k, h in bs_heads.items() if k[2] in heads), ZERO)
        if kind == "PPE" and not any(k[2] in HEADINGS["INTANGIBLE"] for k in bs_heads):
            bs = sum((h["amount"] for k, h in bs_heads.items() if k[2] in heads), ZERO)       # one fixed-assets line (trust, AOP): the register total ties to it
            net = tot["PPE"]["net_close"] + tot["INTANGIBLE"]["net_close"]
            res.append((kind, net, bs))
            continue
        if kind == "INTANGIBLE" and not any(k[2] in heads for k in bs_heads):
            continue
        res.append((kind, tot[kind]["net_close"], bs))
    return res


# ------------------------------------------------------------------------------------------------- TB is the source
# The trial balance is the single source of truth for fixed assets in the statements. The register (schedule) is a working
# schedule: it never writes into a statement. Gross block, accumulated depreciation and the depreciation charge are routed
# from the TB by the master line each ledger is confirmed to; the schedule is tied to them and every difference is flagged.
# Only an adjustment entry changes the TB, and a tie difference is closed by a proposal that a different person approves.
TIE_KIND = "FA_TB_TIE"
_DEP_HEADINGS = ("Depreciation and amortisation expense", "Depreciation")


def _route_of(ln):
    """(bucket, kind) for a master line: bucket gross / accdep / dep, kind PPE / INTANGIBLE / BOTH; None when not a fixed asset line."""
    sub = (ln.get("sub_heading") or "").lower()
    if ln["statement"] == "BS":
        for kind, heads in HEADINGS.items():
            if ln["heading"] in heads:
                return ("accdep" if sub.startswith("less: accumulated") else "gross"), kind
        return None
    if ln["statement"] == "PL" and ln["heading"] in _DEP_HEADINGS:
        if "right-of-use" in sub or "investment property" in sub:
            return None
        if sub.startswith("amortisation") or "intangible" in sub:
            return "dep", "INTANGIBLE"
        if "and amortisation" in sub:
            return "dep", "BOTH"
        return "dep", "PPE"
    return None


def tb_routes(eng_id, e):
    """Per bucket, the TB ledgers that feed it: {bucket: [{tb_line_id, name, code, kind, amount}]} with amounts in the line's
    normal direction (gross block Dr, accumulated depreciation Cr, charge Dr), plus the count of unconfirmed ledgers."""
    from . import statements
    ctx = statements._load(eng_id, e)
    out = {"gross": [], "accdep": [], "dep": []}
    for L in ctx["ledgers"]:
        r = _route_of(L["ln"])
        if r:
            out[r[0]].append({"tb_line_id": L["tb_line_id"], "name": L["name"], "code": L["ln"]["code"], "kind": r[1],
                              "amount": L["norm"]})
    return out, len(ctx["unconfirmed"])


def tb_tie(eng_id, e):
    from . import intake
    routes, unconfirmed = tb_routes(eng_id, e)
    rows, _, tot, _, _, _ = compute_all(eng_id, e["fy"])
    tol = Decimal(str(intake.tolerance()))
    tb = {b: sum((_d(x["amount"]) for x in routes[b]), ZERO) for b in routes}
    sched = {"gross": sum((t["cost_close"] for t in tot.values()), ZERO),
             "accdep": sum((t["accdep_close"] for t in tot.values()), ZERO),
             "dep": sum((t["dep"] for t in tot.values()), ZERO)}
    label = {"gross": "Gross block (closing cost)", "accdep": "Accumulated depreciation and amortisation (closing)",
             "dep": "Depreciation and amortisation charge for the year"}
    ties = []
    for b in ("gross", "accdep", "dep"):
        diff = sched[b] - tb[b]
        ties.append({"name": f"fa_tb_{b}", "what": label[b], "tb": float(tb[b]), "schedule": float(sched[b]), "diff": float(diff),
                     "ok": abs(diff) <= tol, "tb_ledgers": [x["name"] for x in routes[b]],
                     "by_kind": {k: {"schedule": float(tot[k][{"gross": "cost_close", "accdep": "accdep_close", "dep": "dep"}[b]]),
                                     "tb": float(sum((_d(x["amount"]) for x in routes[b] if x["kind"] == k), ZERO))} for k in KINDS}})
    notes = []
    if not rows:
        notes.append("No asset schedule is loaded; the figures above come from the trial balance alone.")
    if unconfirmed:
        notes.append(f"{unconfirmed} ledger(s) are not confirmed on the Mapping screen and are not routed; a fixed asset ledger among them would show as a difference.")
    for b in ("gross", "accdep", "dep"):
        if not routes[b] and sched[b] != 0:
            notes.append(f"No ledger is mapped to a {label[b].lower()} line, but the schedule shows {float(sched[b]):,.2f}.")
    open_prop = [{"id": p["id"], "amount": p["amount"], "created_by": p["created_by"], "reason": json.loads(p["payload"] or "{}").get("reason", "")}
                 for p in db.q("SELECT id, amount, created_by, payload FROM adjustment WHERE eng_id=? AND kind=? AND status='proposed'", (eng_id, TIE_KIND))]
    return {"ties": ties, "all_tie": all(t["ok"] for t in ties), "schedule_loaded": bool(rows), "notes": notes,
            "routes": {b: [{k: (float(v) if isinstance(v, Decimal) else v) for k, v in x.items()} for x in routes[b]] for b in routes},
            "open_proposals": open_prop,
            "policy": "The trial balance is the source. The schedule never overrides it: a difference is closed only by an adjustment "
                      "entry that one person proposes and another approves."}


@tool("fa.tb_tie", "read", "Fixed assets routed from the TB (gross block, accumulated depreciation, charge) tied to the asset schedule")
def tb_tie_tool(eng_id: int, actor=None):
    return tb_tie(eng_id, _eng_or_403(eng_id, actor))


def _tie_entry(eng_id, e, dep_ledger=None, accdep_ledger_id=None):
    t = tb_tie(eng_id, e)
    dep = next(x for x in t["ties"] if x["name"] == "fa_tb_dep")
    short = _p(_d(dep["schedule"]) - _d(dep["tb"]))
    if short <= 0:
        raise ValueError("The schedule's charge is not above the TB's: there is no depreciation to propose "
                         "(a TB charge above the schedule is for you to investigate, not to adjust)" if dep["diff"] < 0 else
                         "The TB already carries the schedule's depreciation")
    routes = t["routes"]
    acc = accdep_ledger_id or (routes["accdep"][0]["tb_line_id"] if len(routes["accdep"]) == 1 else None)
    if not acc:
        raise ValueError("Choose the accumulated depreciation ledger (more than one, or none, is mapped)")
    name = (dep_ledger or "").strip() or (routes["dep"][0]["name"] if routes["dep"] else "Depreciation")
    return short, name, acc


@tool("fa.propose_tb_entry", "propose", "Propose the adjustment entry that brings the TB's depreciation up to the schedule (a different person approves)")
def propose_tb_entry(eng_id: int, reason: str, dep_ledger: str = None, accdep_ledger_id: int = None, actor=None):
    e = _eng_or_403(eng_id, actor)
    if len((reason or "").strip()) < 5:
        raise ValueError("Give the reason for the entry")
    short, name, acc = _tie_entry(eng_id, e, dep_ledger, accdep_ledger_id)
    if db.q1("SELECT 1 x FROM adjustment WHERE eng_id=? AND kind=? AND status='proposed'", (eng_id, TIE_KIND)):
        raise ValueError("A proposal is already waiting for approval; approve or reject it first")
    payload = {"dep_ledger": name, "accdep_ledger_id": acc, "amount": float(short), "reason": reason.strip()}
    pid = db.x("INSERT INTO adjustment(eng_id, kind, narration, amount, status, created_by, payload) VALUES (?,?,?,?,'proposed',?,?)",
               (eng_id, TIE_KIND, f"Depreciation to agree the TB to the asset schedule, FY {e['fy']}", float(short), actor, json.dumps(payload)))
    return {"ok": True, "proposal_id": pid, **payload}


@tool("fa.approve_tb_entry", "approve", "Approve and post a proposed tie entry (not by the person who proposed it)")
def approve_tb_entry(eng_id: int, proposal_id: int, actor=None):
    from . import adjustments, settings
    e = _eng_or_403(eng_id, actor)
    p = db.q1("SELECT * FROM adjustment WHERE id=? AND eng_id=? AND kind=? AND status='proposed'", (proposal_id, eng_id, TIE_KIND))
    if not p:
        raise ValueError("No such open proposal")
    same_ok = str(settings.office_get("signoff_same_person_allowed", "")).strip().lower() in ("1", "true", "yes")
    if p["created_by"] == actor and not same_ok:
        raise ValueError("The person who proposed this entry cannot approve it; ask another checker or administrator "
                         "(a one-person office may set the office setting signoff_same_person_allowed)")
    pl = json.loads(p["payload"])
    short, _, _ = _tie_entry(eng_id, e, pl["dep_ledger"], pl["accdep_ledger_id"])
    if abs(float(short) - p["amount"]) > 0.005:
        raise ValueError("The trial balance or the schedule changed since this was proposed; reject it and propose again")
    with db.tx():
        r = adjustments.post(eng_id, f"{p['narration']} (proposed by {p['created_by']}, approved by {actor}): {pl['reason']}",
                             [{"ledger_name": pl["dep_ledger"], "debit": str(short)}, {"tb_line_id": pl["accdep_ledger_id"], "credit": str(short)}],
                             actor=actor)
        db.x("INSERT INTO fa_post(eng_id, entry_no, kind, amount) VALUES (?,?,?,?)", (eng_id, r["entry_no"], "TIE", float(short)))
        db.x("UPDATE adjustment SET status='posted' WHERE id=?", (proposal_id,))
    return {**r, "amount": float(short), "approved_by": actor, "proposed_by": p["created_by"]}


@tool("fa.reject_tb_entry", "approve", "Reject a proposed tie entry")
def reject_tb_entry(eng_id: int, proposal_id: int, reason: str, actor=None):
    _eng_or_403(eng_id, actor)
    if len((reason or "").strip()) < 5:
        raise ValueError("Give the reason")
    n = db.x("UPDATE adjustment SET status='rejected' WHERE id=? AND eng_id=? AND kind=? AND status='proposed'", (proposal_id, eng_id, TIE_KIND))
    return {"ok": True}
