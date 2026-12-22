"""Earnings per share for companies: Ind AS 33 (Division II) and AS 20 (Division I).

Share data is not in a trial balance, so it comes from facts (applicability.DEFS, keys eps_*; the _py keys are the
comparative year). A missing share count leaves the EPS line blank and is reported as a gap: never a zero.
The profit is the profit for the year from the generated statements unless the user records the profit
attributable to equity holders. EPS is always in rupees, whatever the statements' units.
"""
from decimal import ROUND_HALF_UP, Decimal

from . import applicability, rules_loader
from .harness import tool
from .intake import _eng_or_403

ZERO = Decimal(0)
SHARE_KEYS = ("shares", "potential_shares", "diluted_shares")


def _p(x):
    return x.quantize(Decimal("0.01"), rounding=ROUND_HALF_UP)


def _year(f, sfx, pat, label):
    def g(k):
        v = f.get(k + sfx)
        return None if v is None else Decimal(str(v["value"]))

    shares, pot = g("eps_weighted_shares_basic"), g("eps_dilutive_potential_shares")
    override, pref, adj = g("eps_profit_attributable"), g("eps_preference_dividend"), g("eps_dilutive_profit_adjustment")
    gaps, notes = [], []
    profit = override if override is not None else pat
    num = profit - (pref or ZERO)
    if pref is None:
        notes.append(f"{label}: no preference dividend recorded; taken as nil")
    basic = diluted = None
    dnum = dden = None
    antidilutive = False
    if shares is None or shares <= 0:
        gaps.append(f"{label}: EPS not computed - record the weighted average number of equity shares (eps_weighted_shares_basic{sfx})")
    else:
        basic = _p(num / shares)
        if pot is None:
            gaps.append(f"{label}: diluted EPS not computed - record the dilutive potential equity shares, 0 if none "
                        f"(eps_dilutive_potential_shares{sfx})")
        else:
            dnum, dden = num + (adj or ZERO), shares + pot
            # potential shares that would raise EPS (or reduce a loss per share) are antidilutive and ignored
            if dnum / dden > num / shares:
                antidilutive = True
                diluted = basic
                notes.append(f"{label}: potential equity shares are antidilutive; diluted EPS is shown equal to basic")
            else:
                diluted = _p(dnum / dden)
    return {"profit": profit, "profit_source": "recorded fact" if override is not None else "profit for the year (statements)",
            "preference_dividend": pref or ZERO, "numerator": num, "shares": shares, "basic": basic,
            "dilutive_adjustment": adj or ZERO, "potential_shares": pot, "diluted_numerator": dnum, "diluted_shares": dden,
            "diluted": diluted, "antidilutive": antidilutive, "gaps": gaps, "notes": notes}


def compute(eng_id, fmt, pat, py_pat=None, discontinued=ZERO):
    f = applicability.get_facts(eng_id)
    rule = "eps.ind_as_33" if fmt == "DIV2" else "eps.as_20"
    cy = _year(f, "", pat, "Current year")
    py = _year(f, "_py", py_pat, "Prior year") if py_pat is not None else None
    gaps = list(cy["gaps"]) + (py["gaps"] if py else [])
    notes = list(cy["notes"]) + (py["notes"] if py else [])
    if discontinued != ZERO:
        gaps.append("EPS for continuing and discontinued operations separately is not produced; the EPS shown is on the "
                    "profit for the year")
    fv = f.get("eps_face_value")
    if fv is None:
        gaps.append("Face value per equity share not recorded (eps_face_value)")
    if not rules_loader.verified(rule):
        notes.append(f"The EPS standard reference ({rule}) is not verified in rules.json")
    return {"rule": rule, "standard": "Ind AS 33" if fmt == "DIV2" else "AS 20", "face_value": fv["value"] if fv else None,
            "cy": cy, "py": py, "gaps": gaps, "notes": notes}


def _f(x):
    return None if x is None else float(x)


def _cell(k, v):
    if v is None:
        return None
    return float(v) if k in SHARE_KEYS else float(_p(v))


def face_rows(res, note_no=None):
    fv = res["face_value"]
    head = "Earnings per equity share" + (f" (face value Rs {fv:,.2f} each)" if fv is not None else "")
    py = res["py"]
    rows = [{"kind": "sec", "label": head}]
    for lab, k in (("Basic (Rs)", "basic"), ("Diluted (Rs)", "diluted")):
        r = {"kind": "line", "label": lab, "amount": _f(res["cy"][k])}
        if py is not None:
            r["py_amount"] = _f(py[k])
        if note_no is not None:
            r["note"] = note_no
        rows.append(r)
    return rows


def note(res, no):
    cy, py = res["cy"], res["py"]
    spec = [("Profit for the year attributable to equity holders (" + cy["profit_source"] + ")", "profit"),
            ("Less: preference dividends and attributable tax", "preference_dividend"),
            ("Profit used for basic EPS", "numerator"),
            ("Weighted average number of equity shares (basic)", "shares"),
            ("Basic EPS (Rs)", "basic"),
            ("Add: effect on profit of dilutive potential equity shares", "dilutive_adjustment"),
            ("Profit used for diluted EPS", "diluted_numerator"),
            ("Weighted average dilutive potential equity shares", "potential_shares"),
            ("Weighted average number of equity shares (diluted)", "diluted_shares"),
            ("Diluted EPS (Rs)", "diluted")]
    rows = []
    for label, k in spec:
        r = {"label": label, "amount": _cell(k, cy[k]), "ledgers": []}
        if py is not None:
            r["py_amount"] = _cell(k, py[k])
        rows.append(r)
    if res["face_value"] is not None:
        rows.append({"label": "Face value per equity share (Rs)", "amount": float(res["face_value"]), "ledgers": []})
    basic = _f(cy["basic"])
    out = {"no": no, "title": f"Earnings per share ({res['standard']})", "total": basic, "face": basic, "rows": rows,
           "kind": "eps", "gaps": res["gaps"], "remarks": res["notes"]}
    if py is not None:
        out["py_total"] = out["py_face"] = _f(py["basic"])
    return out


@tool("eps.compute", "read", "Basic and diluted EPS (Ind AS 33 / AS 20) from the share facts and the profit for the year")
def compute_tool(eng_id: int, actor=None):
    from . import statements
    e = _eng_or_403(eng_id, actor)
    ctx = statements._load(eng_id, e)
    if ctx["fmt"] not in statements.COMPANY_FORMATS:
        raise ValueError("EPS applies to companies only")
    g = statements._gate(eng_id, ctx)
    if not g["ok"]:
        raise ValueError("Statements are blocked: " + " ".join(g["reasons"]))
    cy = statements._build(ctx, "rupees")["pack"]
    py = statements._build(ctx, "rupees", py=True)["pack"] if ctx["has_py"] else None
    res = compute(eng_id, ctx["fmt"], cy["pat"], py["pat"] if py else None, cy["disc"])
    return note(res, None) | {"face_rows": face_rows(res)}
