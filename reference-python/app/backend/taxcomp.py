"""Current tax, deferred tax and the effective tax rate reconciliation for companies (Schedule III Division I / II).

Every figure is computed here with Decimal from the generated statements, the fixed asset register and the inputs
stored per engagement (tax_setting, tax_item); every rate comes from rules.json with its status. Nothing here posts
an entry: the tools return a schedule and the difference against the trial balance, and the user posts any
adjustment through Adjustments.

Inputs:
* tax_setting: regime (normal / 115BAA / 115BAB), whether turnover is within the 25% limit (normal regime), tax
  depreciation (used only when the register has no tax blocks), book depreciation override, MAT book profit,
  deferred tax rate override (percent) and the opening deferred tax on PPE (signed: + asset, - liability).
* tax_item kinds: disallowance (added back), allowance (deducted), exempt (exempt income, deducted) - each with a
  section and reason; temporary (a deferred tax item): amount of the difference, direction deductible (asset) or
  taxable (liability), whether a deferred tax asset is recognised, opening deferred tax and the part of the year's
  movement recognised in OCI.
"""
import datetime as _dt
import json
import re
from decimal import ROUND_HALF_UP, Decimal

from . import db, fixedassets, intake, rules_loader, statements
from .harness import tool
from .intake import _eng_or_403

ZERO = Decimal(0)
HUNDRED = Decimal(100)
REGIMES = ("normal", "115BAA", "115BAB")
KINDS = ("disallowance", "allowance", "exempt", "temporary")
DIRECTIONS = ("deductible", "taxable")
NOT_COMPUTED = "Not computed — enter tax-block data"
_LEDGER_NOTE_REF = re.compile(r"\s*\(\s*note\s+[0-9]+[A-Za-z]?(\s*\([a-z]+\))?\s*\)", re.IGNORECASE)
DT_HEADS = ("Deferred tax liabilities (net)", "Deferred tax assets (net)")


def _now():
    return _dt.datetime.now().isoformat(timespec="seconds")


def _p(x):
    return x.quantize(Decimal("0.01"), rounding=ROUND_HALF_UP)


def _r10(x):
    return (x / 10).quantize(Decimal(1), rounding=ROUND_HALF_UP) * 10


def _dec(v):
    return None if v is None else Decimal(repr(float(v)))


def _num(v, what, negative=False):
    if v in (None, ""):
        return None
    try:
        d = Decimal(str(v).replace(",", ""))
    except Exception:  # noqa: BLE001
        raise ValueError(f"{what} is not a number") from None
    if not d.is_finite() or abs(d) > Decimal("1e15"):
        raise ValueError(f"{what} is not a usable amount")
    if d < 0 and not negative:
        raise ValueError(f"{what} cannot be negative")
    return d


def _f(x):
    return None if x is None else float(_p(x))


def _company(eng_id, actor):
    e = _eng_or_403(eng_id, actor)
    if e["entity_type"] not in ("COMPANY", "SECTION8"):
        raise ValueError("Tax computation here covers companies (Schedule III Division I / II) only")
    return e


# ---------------------------------------------------------------------------------------------- inputs
def _settings(eng_id):
    return db.q1("SELECT * FROM tax_setting WHERE eng_id=?", (eng_id,))


def _items(eng_id):
    return db.q("SELECT * FROM tax_item WHERE eng_id=? ORDER BY id", (eng_id,))


@tool("tax.inputs", "read", "Tax computation inputs saved for this engagement (settings and items)")
def inputs(eng_id: int, actor=None):
    _company(eng_id, actor)
    return {"settings": _settings(eng_id), "items": _items(eng_id), "regimes": list(REGIMES), "kinds": list(KINDS)}


@tool("tax.save_settings", "write", "Save the tax regime and the tax computation settings")
def save_settings(eng_id: int, regime: str, evidence: str, turnover_within_limit: bool = None, tax_depreciation: float = None,
                  book_depreciation: float = None, mat_book_profit: float = None, dt_rate: float = None,
                  ppe_opening_dt: float = None, actor=None):
    _company(eng_id, actor)
    if regime not in REGIMES:
        raise ValueError(f"Regime must be one of {', '.join(REGIMES)}")
    if len((evidence or "").strip()) < 3:
        raise ValueError("Say where the regime comes from (Form 10-IC, last return...)")
    if turnover_within_limit is not None and not isinstance(turnover_within_limit, bool):
        raise ValueError("turnover_within_limit must be true or false")
    vals = {"tax_depreciation": _num(tax_depreciation, "Tax depreciation"),
            "book_depreciation": _num(book_depreciation, "Book depreciation"),
            "mat_book_profit": _num(mat_book_profit, "Book profit", negative=True),
            "dt_rate": _num(dt_rate, "Deferred tax rate"),
            "ppe_opening_dt": _num(ppe_opening_dt, "Opening deferred tax on PPE", negative=True)}
    if vals["dt_rate"] is not None and vals["dt_rate"] > 100:
        raise ValueError("Deferred tax rate is a percentage up to 100")
    with db.tx():
        db.x("INSERT OR REPLACE INTO tax_setting(eng_id, regime, turnover_within_limit, tax_depreciation, book_depreciation, "
             "mat_book_profit, dt_rate, ppe_opening_dt, evidence, actor, updated) VALUES (?,?,?,?,?,?,?,?,?,?,?)",
             (eng_id, regime, None if turnover_within_limit is None else int(turnover_within_limit),
              *[None if vals[k] is None else float(vals[k]) for k in ("tax_depreciation", "book_depreciation", "mat_book_profit",
                                                                       "dt_rate", "ppe_opening_dt")],
              evidence.strip(), actor, _now()))
        db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) VALUES (?,?,?,?,?,?,?,?,?,?)",
             (eng_id, "tax_setting", eng_id, "save", None, regime, actor, None, evidence.strip(), _now()))
    return {"ok": True}


@tool("tax.save_item", "write", "Add or change a tax computation item (disallowance, allowance, exempt income, temporary difference)")
def save_item(eng_id: int, item: dict, item_id: int = None, actor=None):
    _company(eng_id, actor)
    if not isinstance(item, dict):
        raise ValueError("Item is not valid")
    kind = item.get("kind")
    if kind not in KINDS:
        raise ValueError(f"Kind must be one of {', '.join(KINDS)}")
    desc, reason, section = ((item.get(k) or "").strip() for k in ("description", "reason", "section"))
    if not desc:
        raise ValueError("Describe the item")
    if len(reason) < 5:
        raise ValueError("Give the reason for the item (a few words at least)")
    if kind != "temporary" and not section:
        raise ValueError("Name the section (for example 37(1), 40(a)(ia), 43B, 10(34))")
    amount = _num(item.get("amount"), "Amount")
    if amount is None:
        raise ValueError("Enter the amount")
    direction, recognise, opening, oci = None, 1, ZERO, ZERO
    if kind == "temporary":
        direction = item.get("direction")
        if direction not in DIRECTIONS:
            raise ValueError("Direction must be 'deductible' (gives a deferred tax asset) or 'taxable' (a liability)")
        recognise = 0 if item.get("recognise") is False else 1
        opening = _num(item.get("opening_dt"), "Opening deferred tax", negative=True) or ZERO
        oci = _num(item.get("oci_dt"), "Deferred tax through OCI", negative=True) or ZERO
    temporary = 1 if (kind == "temporary" or item.get("temporary") is True) else 0
    cols = ("kind", "section", "description", "amount", "reason", "temporary", "direction", "recognise", "opening_dt", "oci_dt", "actor", "updated")
    vals = (kind, section, desc, float(amount), reason, temporary, direction, recognise, float(opening), float(oci), actor, _now())
    with db.tx():
        if item_id:
            if not db.q1("SELECT 1 x FROM tax_item WHERE id=? AND eng_id=?", (item_id, eng_id)):
                raise ValueError("No such item")
            db.x(f"UPDATE tax_item SET {', '.join(c + '=?' for c in cols)} WHERE id=? AND eng_id=?", (*vals, item_id, eng_id))
            rid = item_id
        else:
            rid = db.x(f"INSERT INTO tax_item(eng_id, {', '.join(cols)}) VALUES (?, {', '.join('?' * len(cols))})", (eng_id, *vals))
        db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) VALUES (?,?,?,?,?,?,?,?,?,?)",
             (eng_id, "tax_item", rid, "save", None, f"{kind} {section} {amount}", actor, None, reason, _now()))
    return {"ok": True, "item_id": rid}


@tool("tax.delete_item", "write", "Remove a tax computation item")
def delete_item(eng_id: int, item_id: int, actor=None):
    _company(eng_id, actor)
    with db.tx():
        db.x("DELETE FROM tax_item WHERE id=? AND eng_id=?", (item_id, eng_id))
        db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) VALUES (?,?,?,?,?,?,?,?,?,?)",
             (eng_id, "tax_item", item_id, "delete", None, None, actor, None, None, _now()))
    return {"ok": True}


# ---------------------------------------------------------------------------------------------- statement figures
def _base(eng_id, e):
    ctx = statements._load(eng_id, e)
    if ctx["fmt"] not in statements.COMPANY_FORMATS:
        raise ValueError("Tax computation here covers companies (Schedule III Division I / II) only")
    g = statements._gate(eng_id, ctx)
    if not g["ok"]:
        raise ValueError("Statements are blocked: " + " ".join(g["reasons"]))
    return ctx, statements._build(ctx, "rupees")["pack"]


def _note_no(eng_id, pack, heading):
    """The statement note number this heading carries as generated (not the master's, nor a ledger name's text)."""
    n = (pack.get("note_no") or {}).get(heading)
    if n is None:
        r = db.q1("SELECT note FROM fs_line WHERE eng_id=? AND label=? AND note IS NOT NULL ORDER BY sort_order", (eng_id, heading))
        n = r["note"] if r else None
    return n


def _lines(ctx, pack, pred):
    """(total, [{line, ledger, amount}]) over master lines matching pred, in the heading's own direction."""
    total, rows = ZERO, []
    for code, ln in ctx["lines"].items():
        if not pred(ln):
            continue
        for L in pack["led"].get(code, []):
            amt = L["norm"] * statements._gs(ln)
            rows.append({"line": ln["sub_heading"], "ledger": L["name"], "amount": float(amt)})
            total += amt
    return total, rows


def _tb_tax(ctx, pack):
    def pl_tax(sub):
        return lambda ln: ln["statement"] == "PL" and ln["group"] == "Tax expense" and sub(ln["sub_heading"])

    cur = _lines(ctx, pack, pl_tax(lambda s: s == "Current tax"))
    dfr = _lines(ctx, pack, pl_tax(lambda s: s == "Deferred tax"))
    mat = _lines(ctx, pack, pl_tax(lambda s: "MAT credit" in s))
    earlier = _lines(ctx, pack, pl_tax(lambda s: "earlier years" in s))
    dta = _lines(ctx, pack, lambda ln: ln["statement"] == "BS" and ln["heading"] == DT_HEADS[1] and "MAT credit" not in ln["sub_heading"])
    dtl = _lines(ctx, pack, lambda ln: ln["statement"] == "BS" and ln["heading"] == DT_HEADS[0])
    oci = _lines(ctx, pack, lambda ln: ln["statement"] == "OCI" and "Income tax" in ln["heading"])
    return {"current": cur, "deferred": dfr, "mat_credit": mat, "earlier": earlier, "dta": dta, "dtl": dtl, "oci_tax": oci}


# ---------------------------------------------------------------------------------------------- rates
def _surcharge(income, tax, base_rate, flat):
    """(surcharge, marginal relief, surcharge rate %)."""
    if flat is not None:
        return tax * flat / HUNDRED, ZERO, flat
    bands = sorted(rules_loader.value("income_tax.company_surcharge")["bands"], key=lambda b: b["over"])
    rate, thr, prev = ZERO, None, ZERO
    for b in bands:
        if income > b["over"]:
            prev, rate, thr = rate, Decimal(str(b["rate"])), Decimal(str(b["over"]))
    if thr is None:
        return ZERO, ZERO, ZERO
    sur = tax * rate / HUNDRED
    at_threshold = thr * base_rate / HUNDRED * (1 + prev / HUNDRED)
    relief = max(ZERO, tax + sur - (at_threshold + (income - thr)))
    return sur, relief, rate


def _is_2025_act(e):
    return int(str(e["fy"])[:4]) >= 2026


def _tax_on(income, base_rate, flat, cess_rate=None):
    if cess_rate is None:
        cess_rate = Decimal(str(rules_loader.value("income_tax.cess")))
    tax = income * base_rate / HUNDRED
    sur, relief, srate = _surcharge(income, tax, base_rate, flat)
    cess = (tax + sur - relief) * cess_rate / HUNDRED
    return {"tax": tax, "surcharge": sur, "relief": relief, "surcharge_rate": srate, "cess": cess, "cess_rate": cess_rate,
            "total": tax + sur - relief + cess}


def _regime(s, is_2025=False):
    """(base rate %, flat surcharge % or None, rule key, gap or None)."""
    if is_2025:
        r25 = rules_loader.value("income_tax_act_2025.company_rates")
        if s["regime"] == "115BAA":
            r = r25["s200"]
            return Decimal(str(r["rate"])), Decimal(str(r["surcharge"])), "income_tax_act_2025.company_rates", None
        if s["regime"] == "115BAB":
            r = r25["s201"]
            return Decimal(str(r["rate"])), Decimal(str(r["surcharge"])), "income_tax_act_2025.company_rates", None
        n = r25["normal"]
        if s["turnover_within_limit"] is None:
            return None, None, "income_tax_act_2025.company_rates", (
                f"Normal regime (Income-tax Act 2025): say whether turnover or gross receipts of the reference year is within Rs "
                f"{n['reduced_turnover_max'] / 10000000:,.0f} crore ({n['reduced_rate']}%) or not ({n['standard_rate']}%)")
        rate = n["reduced_rate"] if s["turnover_within_limit"] else n["standard_rate"]
        return Decimal(str(rate)), None, "income_tax_act_2025.company_rates", None
    if s["regime"] == "115BAA":
        r = rules_loader.value("income_tax.s115baa")
        return Decimal(str(r["rate"])), Decimal(str(r["surcharge"])), "income_tax.s115baa", None
    if s["regime"] == "115BAB":
        r = rules_loader.value("income_tax.s115bab")
        return Decimal(str(r["rate"])), Decimal(str(r["surcharge"])), "income_tax.s115bab", None
    n = rules_loader.value("income_tax.company_normal_rates")
    if s["turnover_within_limit"] is None:
        return None, None, "income_tax.company_normal_rates", (
            f"Normal regime: say whether turnover or gross receipts of the reference year is within Rs "
            f"{n['reduced_turnover_max'] / 10000000:,.0f} crore ({n['reduced_rate']}%) or not ({n['standard_rate']}%)")
    rate = n["reduced_rate"] if s["turnover_within_limit"] else n["standard_rate"]
    return Decimal(str(rate)), None, "income_tax.company_normal_rates", None


def effective_rate(base_rate, flat, income, cess_rate=None):
    """Rate incl. surcharge band (no marginal relief) and cess, as a percentage."""
    cess = Decimal(str(rules_loader.value("income_tax.cess"))) if cess_rate is None else Decimal(str(cess_rate))
    if flat is not None:
        srate = flat
    else:
        _, _, srate = _surcharge(max(income, ZERO), max(income, ZERO) * base_rate / HUNDRED, base_rate, None)
    return base_rate * (1 + srate / HUNDRED) * (1 + cess / HUNDRED)


def _warnings(e, rule_keys):
    w = []
    stale = [k for k in rule_keys if not rules_loader.verified(k)]
    if stale:
        w.append("Not verified in rules.json: " + ", ".join(stale))
    return w


# ---------------------------------------------------------------------------------------------- current tax
def compute_current(eng_id, e, ctx, pack):
    s = _settings(eng_id)
    if not s:
        raise ValueError("Save the tax regime first (tax.save_settings)")
    items = _items(eng_id)
    rows, gaps, warnings = [], [], []
    rules_used = ["income_tax.cess", "income_tax.rounding_288a_288b"]

    def row(ref, label, amount, source, sign=None):
        rows.append({"ref": ref, "label": label, "amount": None if amount is None else _f(amount), "source": source,
                     **({"sign": sign} if sign else {})})

    pbt = pack["pbt"]
    row("A", "Profit before tax as per the Statement of Profit and Loss", pbt, "statements: Profit before tax")
    if pack["disc"] != ZERO:
        warnings.append("The profit includes discontinued operations; their tax is not separated here.")

    if s["book_depreciation"] is not None:
        book_dep, src = _dec(s["book_depreciation"]), "entered (tax_setting.book_depreciation)"
    else:
        dep_pred = lambda ln: ln["statement"] == "PL" and "depreciation" in (ln["heading"] or "").lower()  # noqa: E731
        book_dep, led = _lines(ctx, pack, dep_pred)
        heads = sorted({ln["heading"] for ln in ctx["lines"].values() if dep_pred(ln)})
        cites = [f"Note {n}" for n in (_note_no(eng_id, pack, h) for h in heads) if n is not None]
        src = "Statement of Profit and Loss" + (f" ({', '.join(cites)})" if cites else "") + ": " + (
            "; ".join(f"{_LEDGER_NOTE_REF.sub('', r['ledger'])} {r['amount']:,.2f}" for r in led) or "no depreciation ledger")
    row("B", "Add: depreciation and amortisation charged in the accounts", book_dep, src, "+")

    _, _, _, blocks, cite, _ = fixedassets.compute_all(eng_id, e["fy"])
    tax_dep = None
    if blocks:
        tax_dep = sum((b["dep"] for b in blocks), ZERO)
        src = f"Fixed asset register tax blocks ({cite}): " + "; ".join(f"{b['label']} {float(b['dep']):,.2f}" for b in blocks)
        if s["tax_depreciation"] is not None:
            warnings.append("Tax depreciation was entered but the register carries tax blocks; the register figure is used.")
    elif s["tax_depreciation"] is not None:
        tax_dep, src = _dec(s["tax_depreciation"]), "entered (tax_setting.tax_depreciation)"
    else:
        src = "not available"
        gaps.append("Tax depreciation: the register has no tax blocks; enter the tax depreciation (tax_setting.tax_depreciation)")
    row("C", "Less: depreciation allowable under the Income-tax Act", tax_dep, src, "-")

    def block(kind, ref, title, sign):
        tot = ZERO
        for i, it in enumerate([x for x in items if x["kind"] == kind], 1):
            amt = _dec(it["amount"])
            row(f"{ref}{i}", f"{title}: s.{it['section']} - {it['description']}", amt, f"entered: {it['reason']}", sign)
            tot += amt
        row(ref, f"Total {title.lower()}", tot, "sum of the items above", sign)
        return tot

    dis = block("disallowance", "D", "Disallowances added back", "+")
    alw = block("allowance", "E", "Other deductions allowable", "-")
    exm = block("exempt", "F", "Exempt income", "-")

    is_2025 = _is_2025_act(e)
    act_label = "Income-tax Act 2025" if is_2025 else "Income-tax Act 1961"
    round_ti_sec = "s.516" if is_2025 else "s.288A"
    round_tax_sec = "s.516" if is_2025 else "s.288B"
    mat_sec = "s.206" if is_2025 else "s.115JB"
    regime_sec = ({"115BAA": "s.200", "115BAB": "s.201"}.get(s["regime"], s["regime"]) if is_2025
                  else f"s.{s['regime']}")
    cess_rate = Decimal(str(rules_loader.value("income_tax_act_2025.company_rates")["cess"] if is_2025
                            else rules_loader.value("income_tax.cess")))

    base_rate, flat, rule_key, gap = _regime(s, is_2025=is_2025)
    rules_used.append(rule_key)
    if gap:
        gaps.append(gap)
    out = {"regime": s["regime"], "act": act_label, "rows": rows, "gaps": gaps, "warnings": warnings, "rule": rule_key}
    if tax_dep is None:
        out.update(total_income=None, proposed_current_tax=None, status="WARN", status_text=NOT_COMPUTED)
        _finish_current(out, ctx, pack, e, rules_used)
        return out
    ti = pbt + book_dep - tax_dep + dis - alw - exm
    row("G", "Total income / (loss) (A + B - C + D - E - F)", ti, "computed")
    ti_r = _r10(ti) if ti > 0 else ZERO
    if ti <= 0:
        warnings.append("The computation shows a loss: no tax on total income; the loss may be carried forward "
                        "if the return is filed in time. Consider a deferred tax asset (recognition test applies).")
    row("H", f"Total income rounded off ({round_ti_sec})", ti_r, "nearest multiple of Rs 10")
    out["total_income"] = _f(ti)
    if base_rate is None:
        out["proposed_current_tax"] = None
        _finish_current(out, ctx, pack, e, rules_used)
        return out
    t = _tax_on(ti_r, base_rate, flat, cess_rate=cess_rate)
    row("I", f"Income-tax at {base_rate}% ({rule_key})", t["tax"], rule_key)
    row("J", f"Surcharge at {t['surcharge_rate']}%", t["surcharge"], "income_tax.company_surcharge")
    if t["relief"] > 0:
        row("J1", "Less: marginal relief on surcharge", t["relief"], "income_tax.surcharge_marginal_relief", "-")
        rules_used.append("income_tax.surcharge_marginal_relief")
    row("K", f"Health and education cess at {t['cess_rate']}%", t["cess"], "income_tax.cess")
    row("L", "Tax on total income (I + J - J1 + K)", t["total"], "computed")
    payable, basis = t["total"], "normal provisions"
    out["effective_rate"] = float(effective_rate(base_rate, flat, ti_r, cess_rate=cess_rate))
    if s["regime"] == "normal":
        mat_rule_key = "income_tax_act_2025.company_rates" if is_2025 else "income_tax.mat_s115jb"
        mat_rate = (rules_loader.value("income_tax_act_2025.company_rates")["mat_s206"]["rate"] if is_2025
                    else rules_loader.value("income_tax.mat_s115jb")["rate"])
        rules_used.append(mat_rule_key)
        bp = _dec(s["mat_book_profit"]) if s["mat_book_profit"] is not None else pbt
        if s["mat_book_profit"] is None:
            warnings.append(f"MAT book profit is taken as the profit before tax; the adjustments under {mat_sec} "
                            "are not computed. Enter the book profit to override.")
        m = _tax_on(max(bp, ZERO), Decimal(str(mat_rate)), None, cess_rate=cess_rate)
        row("M", f"MAT ({mat_sec}): book profit", bp, "entered" if s["mat_book_profit"] is not None else "profit before tax (proxy)")
        row("M1", f"MAT at {mat_rate}% with surcharge and cess", m["total"], mat_rule_key)
        out["mat"] = _f(m["total"])
        if m["total"] > t["total"]:
            payable, basis = m["total"], f"MAT under {mat_sec} (higher than tax on total income)"
            warnings.append(f"MAT exceeds tax on total income: MAT credit of {_f(m['total'] - t['total']):,.2f} arises; "
                            "recognise it only if the standard's test is met.")
    else:
        row("M", f"MAT ({mat_sec}) does not apply under {regime_sec}", None, rule_key)
        if s["regime"] == "115BAA":
            warnings.append(f"Under {regime_sec} the specified deductions and additional depreciation are not allowed; "
                            "check that none is included above.")
        if s["regime"] == "115BAB":
            warnings.append(f"Under {regime_sec} income other than business income is taxed at 22% and some items at special rates; "
                            "the app taxes the whole total income at 15%.")
    proposed = _r10(payable)
    row("N", f"Proposed current tax ({basis}), rounded off ({round_tax_sec})", proposed, "computed")
    out["proposed_current_tax"] = _f(proposed)
    out["basis"] = basis
    _finish_current(out, ctx, pack, e, rules_used)
    return out


def _finish_current(out, ctx, pack, e, rules_used):
    tb = _tb_tax(ctx, pack)
    tb_cur, led = tb["current"]
    out["tb_current_tax"] = _f(tb_cur)
    out["tb_ledgers"] = led
    if out.get("proposed_current_tax") is not None:
        diff = Decimal(str(out["proposed_current_tax"])) - tb_cur
        out["difference"] = _f(diff)
        out["difference_flag"] = abs(diff) > intake.tolerance()
    else:
        out["difference"], out["difference_flag"] = None, None
    out["warnings"] = out["warnings"] + _warnings(e, rules_used)
    out["rules"] = sorted(set(rules_used))


# ---------------------------------------------------------------------------------------------- deferred tax
def compute_deferred(eng_id, e, ctx, pack, current=None):
    s = _settings(eng_id)
    if not s:
        raise ValueError("Save the tax regime first (tax.save_settings)")
    div2 = ctx["fmt"] == "DIV2"
    std_rule = "ind_as_12.deferred_tax" if div2 else "as_22.deferred_tax"
    gaps, warnings, rows = [], [], []
    if s["dt_rate"] is not None:
        rate, rate_src = _dec(s["dt_rate"]), "entered (tax_setting.dt_rate)"
    else:
        base_rate, flat, rule_key, gap = _regime(s, is_2025=_is_2025_act(e))
        if current is None:
            try:
                current = compute_current(eng_id, e, ctx, pack)
            except ValueError:
                current = None
        if base_rate is None:
            rate, rate_src = None, None
            gaps.append(gap)
        elif flat is None and (current is None or current.get("total_income") is None):
            rate, rate_src = None, None
            gaps.append("Deferred tax rate: the surcharge band needs the total income (complete the current tax) or enter the rate")
        else:
            ti = Decimal(str(current["total_income"])) if flat is None else ZERO
            rate = effective_rate(base_rate, flat, ti)
            rate_src = f"{rule_key} with surcharge and cess (enacted rate, " + ("Ind AS 12 para 47)" if div2 else "AS 22 para 21)")

    def add(ref, label, diff, direction, recognise, opening, oci, source):
        sign = 1 if direction == "deductible" else -1
        gross = None if rate is None else _p(diff * rate / HUNDRED) * sign
        rec = None if gross is None else (gross if (direction == "taxable" or recognise) else ZERO)
        rows.append({"ref": ref, "label": label, "difference": float(_p(diff)), "direction": direction,
                     "nature": "asset" if sign > 0 else "liability", "recognised": bool(direction == "taxable" or recognise),
                     "deferred_tax": _f(gross), "recognised_dt": _f(rec), "unrecognised_dt": _f(None if gross is None else gross - rec),
                     "opening_dt": float(_p(opening)), "oci_movement": float(_p(oci)), "source": source,
                     "_rec": rec, "_open": opening, "_oci": oci, "_gross": gross})

    rows_fa, _, _, blocks, _, _ = fixedassets.compute_all(eng_id, e["fy"])
    if blocks:
        in_blocks = [a for a in rows_fa if a["it_rate_key"]]
        net = {a["id"]: fixedassets.depreciate(a, e["fy"])["net_close"] for a in in_blocks}
        book = sum(net.values(), ZERO)
        taxw = sum((b["wdv_close"] for b in blocks), ZERO)
        excluded = [a["description"] for a in rows_fa if not a["it_rate_key"]]
        if excluded:
            warnings.append("Register rows without a tax block are left out of the PPE difference: " + ", ".join(excluded[:6]))
        if s["ppe_opening_dt"] is None:
            warnings.append("Opening deferred tax on PPE is not entered; taken as nil.")
        diff = book - taxw
        add("P", f"Property, plant and equipment: book WDV {float(_p(book)):,.2f} vs tax WDV {float(_p(taxw)):,.2f}",
            abs(diff), "taxable" if diff > 0 else "deductible", True, _dec(s["ppe_opening_dt"]) or ZERO, ZERO,
            "fixed asset register (rows in a tax block) and tax blocks")
    else:
        gaps.append("PPE: the register has no tax blocks, so the book vs tax WDV difference is not computed; "
                    "enter it as a temporary item")
    for i, it in enumerate([x for x in _items(eng_id) if x["kind"] == "temporary"], 1):
        if it["direction"] == "deductible" and not it["recognise"]:
            warnings.append(f"{it['description']}: deferred tax asset not recognised (" +
                            ("probable future taxable profit not established, Ind AS 12 paras 24, 34)" if div2 else
                             "reasonable / virtual certainty not established, AS 22 paras 15, 17)"))
        add(f"T{i}", f"{it['description']}" + (f" (s.{it['section']})" if it["section"] else ""), _dec(it["amount"]),
            it["direction"], bool(it["recognise"]), _dec(it["opening_dt"]) or ZERO, _dec(it["oci_dt"]) or ZERO,
            f"entered: {it['reason']}")
    out = {"rate": None if rate is None else float(rate.quantize(Decimal("0.0001"))), "rate_source": rate_src,
           "standard": "Ind AS 12" if div2 else "AS 22", "rule": std_rule, "gaps": gaps}
    tb = _tb_tax(ctx, pack)
    tb_net = tb["dta"][0] - tb["dtl"][0]
    out.update(tb_pl_deferred=_f(tb["deferred"][0]), tb_net_dt=_f(tb_net), tb_ledgers={k: tb[k][1] for k in ("deferred", "dta", "dtl", "oci_tax")})
    no_data = not blocks and not any(x["kind"] == "temporary" for x in _items(eng_id))
    if rate is None or no_data:
        # nothing to compute from: the TB's deferred tax stands as presented, and no difference is asserted
        out.update(rows=[{k: v for k, v in r.items() if not k.startswith("_")} for r in rows], closing_net=None,
                   pl_charge=None, warnings=warnings + _warnings(e, [std_rule]))
        if no_data:
            out.update(status="WARN", status_text=NOT_COMPUTED, pl_difference=None, pl_difference_flag=None,
                       bs_difference=None, bs_difference_flag=None)
        return out
    dta = sum((r["_rec"] for r in rows if r["_rec"] > 0), ZERO)
    dtl = -sum((r["_rec"] for r in rows if r["_rec"] < 0), ZERO)
    closing = dta - dtl
    opening = sum((r["_open"] for r in rows), ZERO)
    oci = sum((r["_oci"] for r in rows), ZERO)
    movement = closing - opening
    pl_move = movement - oci
    pl_charge = -pl_move   # an increase in the net asset is a deferred tax credit (income)
    out.update(rows=[{k: v for k, v in r.items() if not k.startswith("_")} for r in rows],
               dta=_f(dta), dtl=_f(dtl), closing_net=_f(closing), opening_net=_f(opening), movement=_f(movement),
               oci_movement=_f(oci), pl_movement=_f(pl_move), pl_charge=_f(pl_charge),
               unrecognised=_f(sum((r["_gross"] - r["_rec"] for r in rows), ZERO)))
    tol = intake.tolerance()
    d_pl, d_bs = pl_charge - tb["deferred"][0], closing - tb_net
    out.update(pl_difference=_f(d_pl), pl_difference_flag=abs(d_pl) > tol, bs_difference=_f(d_bs), bs_difference_flag=abs(d_bs) > tol)
    if div2:
        warnings.append("Ind AS 12 para 74: deferred tax assets and liabilities are offset only where there is a legally "
                        "enforceable right and the same taxation authority; shown net here.")
    out["warnings"] = warnings + _warnings(e, [std_rule])
    return out


# ---------------------------------------------------------------------------------------------- reconciliation
def compute_reconciliation(eng_id, e, ctx, pack):
    s = _settings(eng_id)
    if not s:
        raise ValueError("Save the tax regime first (tax.save_settings)")
    div2 = ctx["fmt"] == "DIV2"
    cur = compute_current(eng_id, e, ctx, pack)
    base_rate, flat, rule_key, gap = _regime(s, is_2025=_is_2025_act(e))
    if s["dt_rate"] is not None and cur.get("effective_rate") is None:
        rate, src = _dec(s["dt_rate"]), "entered deferred tax rate"
    elif cur.get("effective_rate") is not None:
        rate, src = Decimal(str(cur["effective_rate"])), f"{rule_key} with surcharge and cess"
    else:
        raise ValueError("The applicable rate cannot be set: " + "; ".join(cur["gaps"] or [gap or "complete the current tax inputs"]))
    tb = _tb_tax(ctx, pack)
    pbt, expense = pack["pbt"], pack["tax"]
    expected = pbt * rate / HUNDRED
    rows = [{"label": "Profit before tax", "amount": _f(pbt), "source": "statements"},
            {"label": f"Tax at the applicable rate of {float(rate.quantize(Decimal('0.001')))}% ({src})", "amount": _f(expected), "source": "computed"}]
    explained = ZERO
    perm = [x for x in _items(eng_id) if x["kind"] != "temporary" and not x["temporary"]]
    for kind, label, sign in (("disallowance", "Tax effect of expenses not deductible", 1),
                              ("exempt", "Tax effect of income exempt from tax", -1),
                              ("allowance", "Tax effect of other permanent deductions", -1)):
        for it in [x for x in perm if x["kind"] == kind]:
            eff = sign * _dec(it["amount"]) * rate / HUNDRED
            rows.append({"label": f"{label}: s.{it['section']} - {it['description']}", "amount": _f(eff), "source": "tax item"})
            explained += eff
    if tb["earlier"][0] != ZERO:
        rows.append({"label": "Tax relating to earlier years", "amount": _f(tb["earlier"][0]), "source": "trial balance"})
        explained += tb["earlier"][0]
    if tb["mat_credit"][0] != ZERO:
        rows.append({"label": "MAT credit entitlement", "amount": _f(tb["mat_credit"][0]), "source": "trial balance"})
        explained += tb["mat_credit"][0]
    other = expense - expected - explained
    rows.append({"label": "Other differences (not explained by the items entered; review)", "amount": _f(other), "source": "balancing figure"})
    rows.append({"label": "Tax expense as per the Statement of Profit and Loss", "amount": _f(expense), "source": "statements"})
    std = "ind_as_12.deferred_tax" if div2 else "as_22.deferred_tax"
    warnings = [] if div2 else ["AS 22 does not require this reconciliation; it is shown for information."]
    return {"rate": float(rate), "rate_source": src, "rows": rows, "expected_tax": _f(expected), "tax_expense": _f(expense),
            "effective_tax_rate": None if pbt == ZERO else float((expense / pbt * HUNDRED).quantize(Decimal("0.01"))),
            "unexplained": _f(other), "unexplained_flag": abs(other) > intake.tolerance(),
            "standard": "Ind AS 12 para 81(c)" if div2 else "AS 22 (information only)", "rule": std,
            "warnings": warnings + _warnings(e, [std])}


# ---------------------------------------------------------------------------------------------- findings, tools
def _refresh_findings(eng_id, source, found):
    now = _now()
    with db.tx():
        db.x("DELETE FROM finding WHERE eng_id=? AND source=? AND status='open' AND remark IS NULL", (eng_id, source))
        for code, sev, title, detail, amount in found:
            if db.q1("SELECT 1 y FROM finding WHERE eng_id=? AND source=? AND code=? AND detail=?", (eng_id, source, code, detail)):
                continue
            db.x("INSERT INTO finding(eng_id, source, code, severity, title, detail, amount, status, updated) VALUES (?,?,?,?,?,?,?,'open',?)",
                 (eng_id, source, code, sev, title[:80], detail, amount, now))


def _keep(eng_id, key, out, actor):
    db.x("INSERT OR REPLACE INTO fact(eng_id, key, value, evidence, actor, updated) VALUES (?,?,?,?,?,?)",
         (eng_id, key, json.dumps(out, default=str), "proposed", actor, _now()))


@tool("tax.current", "propose", "Proposed current tax: computation of total income from book profit, compared with the TB")
def current(eng_id: int, actor=None):
    e = _company(eng_id, actor)
    ctx, pack = _base(eng_id, e)
    out = compute_current(eng_id, e, ctx, pack)
    found = [("tax_gap", "warn", g, g, None) for g in out["gaps"]]
    if out["difference_flag"]:
        found.append(("tax_current_diff", "error", "Current tax in the TB differs from the computation",
                      f"Proposed {out['proposed_current_tax']:,.2f}; trial balance {out['tb_current_tax']:,.2f}; difference "
                      f"{out['difference']:,.2f}. Post an adjustment or correct the inputs.", out["difference"]))
    _refresh_findings(eng_id, "tax_current", found)
    _keep(eng_id, "_tax_current", out, actor)
    return out


@tool("tax.deferred", "propose", "Proposed deferred tax (Ind AS 12 / AS 22) by item, movement, and comparison with the TB")
def deferred(eng_id: int, actor=None):
    e = _company(eng_id, actor)
    ctx, pack = _base(eng_id, e)
    out = compute_deferred(eng_id, e, ctx, pack)
    found = [("tax_gap", "warn", g, g, None) for g in out["gaps"]]
    if out.get("pl_difference_flag"):
        found.append(("tax_deferred_pl_diff", "error", "Deferred tax charge in the TB differs from the computation",
                      f"Proposed {out['pl_charge']:,.2f}; trial balance {out['tb_pl_deferred']:,.2f}.", out["pl_difference"]))
    if out.get("bs_difference_flag"):
        found.append(("tax_deferred_bs_diff", "error", "Net deferred tax balance in the TB differs from the computation",
                      f"Proposed net {out['closing_net']:,.2f} (asset +); trial balance {out['tb_net_dt']:,.2f}.", out["bs_difference"]))
    _refresh_findings(eng_id, "tax_deferred", found)
    _keep(eng_id, "_tax_deferred", out, actor)
    return out


@tool("tax.reconciliation", "read", "Effective tax rate reconciliation (Ind AS 12 para 81(c))")
def reconciliation(eng_id: int, actor=None):
    e = _company(eng_id, actor)
    ctx, pack = _base(eng_id, e)
    return compute_reconciliation(eng_id, e, ctx, pack)


def note_feed(eng_id, e, ctx, pack, py_pack=None, no=None):
    """The 'Tax expense' note for statements.generate: the TB's tax lines (they tie to the face), with the proposed
    computation and the reconciliation attached. None when no tax inputs are saved for the engagement."""
    if not _settings(eng_id):
        return None
    rows = []
    for code, ln in sorted(((c, ln) for c, ln in ctx["lines"].items() if ln["statement"] == "PL" and ln["group"] == "Tax expense"),
                           key=lambda x: x[1]["order"]):
        g = statements._gs(ln)
        amt = pack["val"].get(code, ZERO) * g
        pamt = py_pack["val"].get(code, ZERO) * g if py_pack else None
        if amt == ZERO and not pamt:
            continue
        r = {"label": ln["sub_heading"], "amount": _f(amt),
             "ledgers": [{"name": L["name"], "amount": _f(L["norm"] * g)} for L in pack["led"].get(code, [])]}
        if py_pack:
            r["py_amount"] = _f(pamt)
        rows.append(r)
    out = {"no": no, "title": "Tax expense", "total": _f(pack["tax"]), "face": _f(pack["tax"]), "rows": rows, "kind": "tax"}
    if py_pack:
        out["py_total"] = out["py_face"] = _f(py_pack["tax"])
    comp = {}
    for k, fn in (("current", compute_current), ("deferred", compute_deferred), ("reconciliation", compute_reconciliation)):
        try:
            comp[k] = fn(eng_id, e, ctx, pack)
        except ValueError as ex:
            comp[k] = {"error": str(ex)}
    out["computation"] = comp
    return out


@tool("tax.note", "read", "Tax expense note feed: TB tax lines with the current, deferred and reconciliation workings")
def note(eng_id: int, actor=None):
    e = _company(eng_id, actor)
    ctx, pack = _base(eng_id, e)
    py = statements._build(ctx, "rupees", py=True)["pack"] if ctx["has_py"] else None
    out = note_feed(eng_id, e, ctx, pack, py)
    if out is None:
        raise ValueError("Save the tax regime first (tax.save_settings)")
    return out
