"""Opinion engine: from the generated statements and the CARO answers it proposes the type of audit opinion (SA 700 / SA 705), Emphasis of
Matter and Other Matter paragraphs (SA 706) and a going-concern paragraph (SA 570), with the figures behind every proposal.

It only proposes. A person confirms or changes the proposal with apply_override(); the Independent Auditor's Report (word_reports.py)
reads that confirmed decision (get_decision) and, until one exists, uses the opinion facts as before. The agent role cannot confirm:
opinion.confirm is a write tool and the agent role holds read and propose only.

Rules are plain data (default_rules()): {id, name, metric, operator, threshold, consequence, text, enabled}. A rule fires when
`metric operator threshold` holds on the metrics computed from the statements; its consequence says what it adds to the proposal:
  info          listed as a trigger, changes nothing
  gc_indicator  one going-concern indicator; the rule "gc_indicator_count >= n" turns enough of them into a going-concern paragraph
  gc            a going-concern paragraph (material uncertainty, SA 570.22) is proposed
  eom / om      Emphasis of Matter / Other Matter paragraph with the rule's text
  mild          a suggested short comment for the opinion paragraph (the person decides whether to use it)
  qualified / adverse / disclaimer   the opinion type is proposed (the most severe fired rule wins)
Rule text may use {metric} placeholders; amounts print in the statements' unit.
"""
import datetime as _dt
import json
import operator as _op
import re

from . import applicability, db
from .harness import PermissionDenied, tool
from .intake import _eng_or_403

OPINIONS = ("unmodified", "qualified", "adverse", "disclaimer")
CONSEQUENCES = ("info", "gc_indicator", "gc", "eom", "om", "mild", "qualified", "adverse", "disclaimer")
OPERATORS = {"<": _op.lt, "<=": _op.le, ">": _op.gt, ">=": _op.ge, "==": _op.eq, "!=": _op.ne}
OPINION_RANK = {"unmodified": 0, "qualified": 1, "adverse": 2, "disclaimer": 3}
RULES_KEY, DECISION_KEY = "_opinion_rules", "_opinion_decision"
UNIT_WORD = {"rupees": "", "thousands": " thousand", "lakhs": " lakh", "crores": " crore"}

METRICS = {
    "net_worth_cy": "Net worth (total equity / shareholders' funds), current year",
    "net_worth_py": "Net worth, previous year",
    "net_worth_negative": "Net worth is negative at the year end (true / false)",
    "net_worth_trend": "Net worth against the previous year: improving, declining or flat",
    "net_worth_declining": "Net worth is lower than the previous year (true / false)",
    "net_worth_negative_increasing": "Net worth is negative and lower than the previous year (true / false)",
    "net_worth_erosion": "Fall in net worth over the year (previous year less current year)",
    "pat_cy": "Profit / (loss) for the year", "pat_py": "Profit / (loss) for the previous year",
    "loss_cy": "The year shows a loss (true / false)", "loss_py": "The previous year shows a loss (true / false)",
    "consecutive_losses": "Loss in both the year and the previous year (true / false)",
    "current_ratio_cy": "Current assets / current liabilities, current year", "current_ratio_py": "Current ratio, previous year",
    "net_current_liabilities": "Current liabilities exceed current assets (true / false)",
    "cash_profit_cy": "Profit for the year plus depreciation, amortisation and impairment", "cash_profit_py": "Same, previous year",
    "cash_loss_cy": "Cash profit is negative in the year (true / false)", "cash_loss_py": "Cash profit is negative in the previous year (true / false)",
    "borrowings_cy": "Borrowings (current and non-current) at the year end", "debt_equity_cy": "Borrowings / net worth",
    "interest_cover_cy": "(Profit before tax and exceptional items + finance costs) / finance costs",
    "loan_default_reported": "CARO 3(ix)(a)-(b) report a default or a wilful defaulter (true / false)",
    "statutory_dues_arrears": "CARO 3(vii)(a) reports undisputed statutory dues in arrears (true / false)",
    "fraud_reported": "CARO 3(xi)(a) reports a fraud (true / false)",
    "cash_loss_reported": "CARO 3(xvii) reports cash losses (true / false)",
    "material_uncertainty_reported": "CARO 3(xix) reports a material uncertainty on meeting liabilities (true / false)",
    "auditor_resigned": "CARO 3(xviii) reports a resignation of the statutory auditors (true / false)",
    "caro_adverse_count": "Number of CARO clauses answered with an adverse or qualified report",
    "gc_indicator_count": "Number of going-concern indicator rules that fired",
}

NW = ("total equity", "total shareholders' funds", "total shareholders’ funds", "shareholders' funds", "shareholders’ funds", "net worth",
      "total capital and reserves", "partners' capital", "total funds")
PAT = ("profit for the year", "profit for the period", "profit / (loss) for the year", "profit/(loss) for the year", "surplus / (deficit) for the year",
       "surplus/(deficit) for the year", "excess of income over expenditure", "net profit for the year", "profit for the year from continuing operations")


def default_rules():
    """The built-in rules, as editable data."""
    r = lambda i, name, metric, op, thr, cons, text, enabled=True: {   # noqa: E731
        "id": i, "name": name, "metric": metric, "operator": op, "threshold": thr, "consequence": cons, "text": text, "enabled": enabled}
    return [
        r("NW_NEG", "Net worth is negative", "net_worth_negative", "==", True, "gc",
          "The Company's net worth as at the year end is negative at ₹ {net_worth_cy}{unit} (previous year ₹ {net_worth_py}{unit}), which indicates that the "
          "accumulated losses have eroded the whole of the shareholders' funds."),
        r("NW_NEG_INC", "Net worth is negative and falling", "net_worth_negative_increasing", "==", True, "eom",
          "Attention is drawn to the Company's net worth, which is negative at ₹ {net_worth_cy}{unit} against ₹ {net_worth_py}{unit} in the previous year, "
          "an increasing negative trend."),
        r("NW_DECLINE", "Net worth fell during the year", "net_worth_declining", "==", True, "gc_indicator",
          "Net worth fell from ₹ {net_worth_py}{unit} to ₹ {net_worth_cy}{unit}."),
        r("LOSS_CY", "Loss for the year", "loss_cy", "==", True, "gc_indicator", "The Company incurred a loss of ₹ {pat_cy_abs}{unit} during the year."),
        r("LOSS_2Y", "Losses in two successive years", "consecutive_losses", "==", True, "info",
          "The Company incurred losses in the year (₹ {pat_cy_abs}{unit}) and in the previous year (₹ {pat_py_abs}{unit})."),
        r("CURRENT_RATIO", "Current ratio below 1", "current_ratio_cy", "<", 1, "gc_indicator",
          "The Company's current liabilities exceeded its current assets (current ratio {current_ratio_cy})."),
        r("CASH_LOSS", "Cash loss for the year", "cash_loss_cy", "==", True, "gc_indicator",
          "The Company incurred a cash loss (profit for the year plus depreciation, amortisation and impairment) of ₹ {cash_profit_cy_abs}{unit}."),
        r("INT_COVER", "Interest cover below 1", "interest_cover_cy", "<", 1, "gc_indicator",
          "Profit before finance costs, tax and exceptional items does not cover the finance costs (interest cover {interest_cover_cy})."),
        r("DEFAULT", "Default in repayment or wilful defaulter (CARO)", "loan_default_reported", "==", True, "gc_indicator",
          "The audit report on CARO 3(ix) reports a default in the repayment of borrowings or a wilful defaulter declaration."),
        r("CARO_MU", "Material uncertainty reported under CARO 3(xix)", "material_uncertainty_reported", "==", True, "gc",
          "CARO 3(xix) reports a material uncertainty on the Company's capability of meeting its liabilities within one year of the balance sheet date."),
        r("GC_COUNT", "Two or more going-concern indicators", "gc_indicator_count", ">=", 2, "gc",
          "Events or conditions that may cast significant doubt on the Company's ability to continue as a going concern are indicated by the figures above."),
        r("CARO_CASH_LOSS", "Cash losses reported under CARO 3(xvii)", "cash_loss_reported", "==", True, "info",
          "CARO 3(xvii) reports cash losses in the year or the immediately preceding year."),
        r("CARO_DUES", "Statutory dues in arrears (CARO)", "statutory_dues_arrears", "==", True, "info",
          "CARO 3(vii)(a) reports undisputed statutory dues in arrears."),
        r("CARO_FRAUD", "Fraud reported (CARO)", "fraud_reported", "==", True, "info",
          "CARO 3(xi)(a) reports a fraud; consider the disclosure and, if material, an Emphasis of Matter or a modified opinion."),
        r("CARO_RESIGN", "Auditor resigned (CARO)", "auditor_resigned", "==", True, "info", "CARO 3(xviii) reports a resignation of the statutory auditors."),
        r("MILD_NW", "Suggested mild comment: shareholders' funds negative and increasing", "net_worth_negative_increasing", "==", True, "mild",
          "shareholders' funds being negative in an increasing trend", False),
    ]


def validate_rules(rules):
    out, seen = [], set()
    for i, x in enumerate(rules or []):
        if not isinstance(x, dict):
            raise ValueError(f"Rule {i + 1}: not a rule")
        if x.get("metric") not in METRICS:
            raise ValueError(f"Rule {i + 1}: unknown metric '{x.get('metric')}'")
        if x.get("operator") not in OPERATORS:
            raise ValueError(f"Rule {i + 1}: operator must be one of {', '.join(OPERATORS)}")
        if x.get("consequence") not in CONSEQUENCES:
            raise ValueError(f"Rule {i + 1}: consequence must be one of {', '.join(CONSEQUENCES)}")
        thr = x.get("threshold")
        if isinstance(thr, str) and thr.strip().lower() in ("true", "false"):
            thr = thr.strip().lower() == "true"
        elif isinstance(thr, str):
            try:
                thr = float(thr)
            except ValueError:
                thr = thr.strip()
        if thr is None or isinstance(thr, (dict, list)):
            raise ValueError(f"Rule {i + 1}: a threshold is needed")
        rid = str(x.get("id") or f"R{i + 1}")
        if rid in seen:
            raise ValueError(f"Rule {i + 1}: id '{rid}' used twice")
        seen.add(rid)
        out.append({"id": rid, "name": str(x.get("name") or rid), "metric": x["metric"], "operator": x["operator"], "threshold": thr,
                    "consequence": x["consequence"], "text": str(x.get("text") or "").strip(), "enabled": x.get("enabled", True) is not False})
    return out


# ------------------------------------------------------------------------------------------------- metrics
def _rows(eng_id):
    return db.q("SELECT statement, head, label, amount, py_amount FROM fs_line WHERE eng_id=? ORDER BY sort_order, id", (eng_id,))


def _find(rows, statements, names, kinds=("sub", "total", "line")):
    for want in names:
        for r in rows:
            if r["statement"] in statements and r["head"] in kinds and r["amount"] is not None and r["label"].strip().lower() == want:
                return r["amount"], r["py_amount"]
    return None, None


def _sum_prefix(rows, statements, prefixes):
    cy = py = 0.0
    hit = False
    for r in rows:
        if r["statement"] in statements and r["head"] == "line" and r["label"].strip().lower().startswith(prefixes) and r["amount"] is not None:
            cy += r["amount"]
            py += r["py_amount"] or 0
            hit = True
    return (cy, py) if hit else (None, None)


def _status(facts, key):
    v = (facts.get(key) or {}).get("value")
    return v.get("status") if isinstance(v, dict) else None


def compute_metrics(eng_id):
    """Figures from the statements (in the statements' unit) and flags from the CARO answers; a figure the statements do not carry is None."""
    rows = _rows(eng_id)
    m = {k: None for k in METRICS}
    facts = applicability.get_facts(eng_id)
    m["units_key"] = "rupees"
    try:
        from . import finish
        m["units_key"] = finish._eset(eng_id).get("units") or "rupees"
    except Exception:
        pass
    if rows:
        nw, nwp = _find(rows, ("BS",), NW)
        pat, patp = _find(rows, ("PL",), PAT)
        ca, cap = _find(rows, ("BS",), ("total current assets",))
        cl, clp = _find(rows, ("BS",), ("total current liabilities",))
        da, dap = _find(rows, ("PL",), ("depreciation and amortisation expense", "depreciation and amortization expense", "depreciation"))
        imp, impp = _find(rows, ("PL",), ("impairment losses",))
        fc, _fp = _find(rows, ("PL",), ("finance costs",))
        pbe, _pp = _find(rows, ("PL",), ("profit before exceptional items and tax", "profit before exceptional and extraordinary items and tax", "profit before tax"))
        bor, _bp = _sum_prefix(rows, ("BS",), ("borrowings", "short-term borrowings", "long-term borrowings"))
        m.update(net_worth_cy=nw, net_worth_py=nwp, pat_cy=pat, pat_py=patp, borrowings_cy=bor)
        if nw is not None:
            m["net_worth_negative"] = nw < 0
            if nwp is not None:
                m["net_worth_trend"] = "declining" if nw < nwp - 1e-9 else "improving" if nw > nwp + 1e-9 else "flat"
                m["net_worth_declining"] = nw < nwp - 1e-9
                m["net_worth_negative_increasing"] = nw < 0 and nw < nwp - 1e-9
                m["net_worth_erosion"] = round(nwp - nw, 4)
        if pat is not None:
            m["loss_cy"] = pat < 0
        if patp is not None:
            m["loss_py"] = patp < 0
        if pat is not None and patp is not None:
            m["consecutive_losses"] = pat < 0 and patp < 0
        if ca is not None and cl:
            m["current_ratio_cy"] = round(ca / cl, 2)
            m["net_current_liabilities"] = cl > ca
        if cap is not None and clp:
            m["current_ratio_py"] = round(cap / clp, 2)
        if pat is not None:
            m["cash_profit_cy"] = round(pat + (da or 0) + (imp or 0), 4)
            m["cash_loss_cy"] = m["cash_profit_cy"] < 0
        if patp is not None:
            m["cash_profit_py"] = round(patp + (dap or 0) + (impp or 0), 4)
            m["cash_loss_py"] = m["cash_profit_py"] < 0
        if nw not in (None, 0) and bor is not None:
            m["debt_equity_cy"] = round(bor / nw, 2)
        if fc and pbe is not None:
            m["interest_cover_cy"] = round((pbe + fc) / fc, 2)
    caro = lambda k, *sts: (_status(facts, k) in sts) if k in facts else None   # noqa: E731
    m["loan_default_reported"] = _any([caro("caro_ix_a", "qualified"), caro("caro_ix_b", "qualified")])
    m["statutory_dues_arrears"] = caro("caro_vii_a", "negative", "qualified")
    m["fraud_reported"] = caro("caro_xi_a", "negative", "qualified")
    m["cash_loss_reported"] = caro("caro_xvii", "negative", "qualified")
    m["material_uncertainty_reported"] = caro("caro_xix", "negative", "qualified")
    m["auditor_resigned"] = caro("caro_xviii", "negative", "qualified")
    adverse = {"caro_i_b": ("negative",), "caro_i_e": ("negative",), "caro_v": ("negative",), "caro_vii_a": ("negative",), "caro_viii": ("negative",),
               "caro_xi_a": ("negative",), "caro_xi_c": ("negative",), "caro_xv": ("negative",), "caro_xvii": ("negative",), "caro_xviii": ("negative",),
               "caro_xix": ("negative",)}
    m["caro_adverse_count"] = sum(1 for k in facts if k.startswith("caro_") and (_status(facts, k) == "qualified" or _status(facts, k) in adverse.get(k, ())))
    return m


def _any(flags):
    known = [f for f in flags if f is not None]
    return any(known) if known else None


def _fmt(v):
    from .word_reports import fmt_amount
    if isinstance(v, bool) or v is None:
        return str(v)
    if isinstance(v, (int, float)):
        return fmt_amount(v, 2) if v else "0.00"
    return str(v)


class _Text(dict):
    def __missing__(self, key):
        return "{" + key + "}"


def _render(text, metrics):
    fm = _Text({k: _fmt(v) for k, v in metrics.items() if k != "units_key"})
    fm.update({k + "_abs": _fmt(abs(v)) for k, v in metrics.items() if isinstance(v, (int, float)) and not isinstance(v, bool)})
    fm["unit"] = UNIT_WORD.get(metrics.get("units_key") or "rupees", "")
    try:
        return re.sub(r"\s+", " ", text.format_map(fm)).strip()
    except (ValueError, KeyError, IndexError):
        return text


# ------------------------------------------------------------------------------------------------- evaluate
def get_rules(eng_id):
    r = db.q1("SELECT value FROM fact WHERE eng_id=? AND key=?", (eng_id, RULES_KEY))
    return json.loads(r["value"]) if r else default_rules()


def evaluate(eng_id, rules=None):
    """metrics, the triggers (rules that fired, with the figure behind each), the proposal and the rules applied. A proposal only."""
    rules = validate_rules(rules) if rules is not None else get_rules(eng_id)
    metrics = compute_metrics(eng_id)
    warnings = []
    if not _rows(eng_id):
        warnings.append("The statements have not been generated; only the CARO-based triggers can be evaluated")
    triggers = []

    def fire(rule):
        val = metrics.get(rule["metric"])
        if val is None:
            return None
        try:
            ok = OPERATORS[rule["operator"]](val, rule["threshold"])
        except TypeError:
            return None
        if not ok:
            return None
        return {"rule_id": rule["id"], "name": rule["name"], "metric": rule["metric"], "operator": rule["operator"], "threshold": rule["threshold"],
                "value": val, "consequence": rule["consequence"], "text": _render(rule["text"], metrics) if rule["text"] else "",
                "evidence": f"{rule['metric']} = {val if not isinstance(val, float) else round(val, 4)} (rule: {rule['operator']} {rule['threshold']})"}
    active = [r for r in rules if r["enabled"]]
    first = [r for r in active if r["metric"] != "gc_indicator_count"]
    for r in first:
        t = fire(r)
        if t:
            triggers.append(t)
    metrics["gc_indicator_count"] = sum(1 for t in triggers if t["consequence"] == "gc_indicator")
    for r in (x for x in active if x["metric"] == "gc_indicator_count"):
        t = fire(r)
        if t:
            triggers.append(t)

    opinion = "unmodified"
    for t in triggers:
        if t["consequence"] in OPINIONS and OPINION_RANK[t["consequence"]] > OPINION_RANK[opinion]:
            opinion = t["consequence"]
    eom = [t["text"] for t in triggers if t["consequence"] == "eom" and t["text"]]
    om = [t["text"] for t in triggers if t["consequence"] == "om" and t["text"]]
    mild = [t["text"] for t in triggers if t["consequence"] == "mild" and t["text"]]
    gc_triggers = [t for t in triggers if t["consequence"] == "gc"]
    gc_para = _gc_paragraph(metrics, triggers, gc_triggers) if gc_triggers else ""
    cautions = []
    if mild:
        cautions.append("SA 705 recognises only qualified, adverse and disclaimer opinions: a 'subject to' comment in the opinion paragraph is not a form of "
                        "modified opinion. Consider an Emphasis of Matter, or a qualified opinion if the matter is material and unresolved.")
    if gc_para:
        cautions.append("If the going-concern disclosure in the notes is inadequate, SA 570 requires a qualified or adverse opinion instead of this paragraph.")
    proposal = {"opinion": opinion, "eom": eom, "om": om, "gc_para": gc_para, "mild": "; ".join(mild), "cautions": cautions, "proposal_only": True}
    metrics_out = {k: v for k, v in metrics.items() if k != "units_key"}
    return {"metrics": metrics_out, "units": metrics.get("units_key"), "triggers": triggers, "proposal": proposal, "rules_applied": rules, "warnings": warnings}


def _gc_paragraph(metrics, triggers, gc_triggers):
    """SA 570.22 wording; the note reference is a placeholder the person must fill, shown as a gap in the report so the file stays a draft."""
    facts = [t["text"] for t in triggers if t["consequence"] in ("gc", "gc_indicator") and t["text"] and t["rule_id"] != "GC_COUNT"]
    custom = next((t["text"] for t in gc_triggers if t["rule_id"] == "GC_COUNT" or t["text"]), "")
    body = " ".join(dict.fromkeys(facts)) or custom
    note = "[Not yet answered: number of the note disclosing the going-concern assessment]"
    return (f"We draw attention to Note {note} to the financial statements, which indicates the following: {body} As stated in the note, these events or "
            f"conditions, along with other matters set out there, indicate that a material uncertainty exists that may cast significant doubt on the "
            f"Company's ability to continue as a going concern.")


# ------------------------------------------------------------------------------------------------- the person's decision
def get_decision(eng_id):
    r = db.q1("SELECT value FROM fact WHERE eng_id=? AND key=?", (eng_id, DECISION_KEY))
    return json.loads(r["value"]) if r else None


def _text_list(v, label):
    if v is None or v == "":
        return []
    if isinstance(v, str):
        v = [x for x in re.split(r"\n\s*-{3,}\s*\n|\n{2,}", v) if x.strip()]
    if not isinstance(v, (list, tuple)) or not all(isinstance(x, str) for x in v):
        raise ValueError(f"{label} must be a list of paragraphs")
    return [x.strip() for x in v if x.strip()]


def apply_override(eng_id, decision, actor=None, role=None):
    """Store the opinion the person confirms (the proposal as it stands, or changed). decision: {opinion, eom: [...], om: [...], gc_para, mild_comment,
    basis (required for a modified opinion), board_explanation (the Board's s.134(3)(f) reply), note}. The agent role cannot confirm."""
    if role == "agent":
        raise PermissionDenied("An agent may propose an opinion but a person must confirm it")
    if not isinstance(decision, dict):
        raise ValueError("The decision must be an object")
    op = decision.get("opinion")
    if op not in OPINIONS:
        raise ValueError(f"opinion must be one of {', '.join(OPINIONS)}")
    basis = str(decision.get("basis") or "").strip()
    if op != "unmodified" and not basis:
        raise ValueError(f"A {op} opinion needs its basis (SA 705): state the matter and its effect")
    mild = str(decision.get("mild_comment") or "").strip()
    if mild and op != "unmodified" and op != "qualified":
        raise ValueError("A mild comment goes into an unmodified or qualified opinion paragraph only")
    ev = evaluate(eng_id)
    saved = {"opinion": op, "eom": _text_list(decision.get("eom"), "eom"), "om": _text_list(decision.get("om"), "om"),
             "gc_para": str(decision.get("gc_para") or "").strip(), "mild_comment": mild, "basis": basis,
             "board_explanation": str(decision.get("board_explanation") or "").strip(), "note": str(decision.get("note") or "").strip(),
             "confirmed_by": actor or "unknown", "confirmed_at": _dt.datetime.now().isoformat(timespec="seconds"),
             "proposal_at_confirmation": {k: ev["proposal"][k] for k in ("opinion", "eom", "om", "gc_para", "mild")},
             "differs_from_proposal": (op != ev["proposal"]["opinion"] or _text_list(decision.get("eom"), "eom") != ev["proposal"]["eom"]
                                       or bool(str(decision.get("gc_para") or "").strip()) != bool(ev["proposal"]["gc_para"]))}
    db.x("INSERT OR REPLACE INTO fact(eng_id, key, value, evidence, actor, updated) VALUES (?,?,?,?,?,?)",
         (eng_id, DECISION_KEY, json.dumps(saved), f"Opinion decision confirmed by {saved['confirmed_by']}", actor, saved["confirmed_at"]))
    return saved


def clear_override(eng_id):
    db.x("DELETE FROM fact WHERE eng_id=? AND key=?", (eng_id, DECISION_KEY))


# ------------------------------------------------------------------------------------------------- tools
@tool("opinion.evaluate", "read", "Proposed audit opinion, Emphasis of Matter and going-concern paragraph from the statements and CARO answers (a proposal only)")
def t_evaluate(eng_id: int, rules: list = None, actor=None):
    _eng_or_403(eng_id, actor)
    return evaluate(eng_id, rules)


@tool("opinion.default_rules", "read", "The built-in opinion rules and the metrics a rule can use")
def t_default_rules(actor=None):
    return {"rules": default_rules(), "metrics": METRICS, "consequences": list(CONSEQUENCES), "operators": list(OPERATORS)}


@tool("opinion.rules", "read", "The opinion rules in force for this engagement")
def t_rules(eng_id: int, actor=None):
    _eng_or_403(eng_id, actor)
    return {"rules": get_rules(eng_id)}


@tool("opinion.save_rules", "write", "Save the user-defined opinion rules for this engagement (empty list restores the defaults)")
def t_save_rules(eng_id: int, rules: list, actor=None):
    _eng_or_403(eng_id, actor)
    if not rules:
        db.x("DELETE FROM fact WHERE eng_id=? AND key=?", (eng_id, RULES_KEY))
        return {"rules": default_rules(), "default": True}
    ok = validate_rules(rules)
    db.x("INSERT OR REPLACE INTO fact(eng_id, key, value, evidence, actor, updated) VALUES (?,?,?,?,?,?)",
         (eng_id, RULES_KEY, json.dumps(ok), "User-defined opinion rules", actor, _dt.datetime.now().isoformat(timespec="seconds")))
    return {"rules": ok, "default": False}


@tool("opinion.decision", "read", "The opinion decision a person confirmed for this engagement, if any")
def t_decision(eng_id: int, actor=None):
    _eng_or_403(eng_id, actor)
    return {"decision": get_decision(eng_id)}


@tool("opinion.confirm", "write", "A person confirms the audit opinion, Emphasis of Matter and going-concern paragraph that the reports will print")
def t_confirm(eng_id: int, decision: dict, actor=None):
    _eng_or_403(eng_id, actor)
    return {"decision": apply_override(eng_id, decision, actor=actor)}
