"""Reporting workflow: financial statements -> auditor's report -> Board's report.

The opinion engine (opinion.py) proposes: metrics -> triggers -> a proposed opinion type with emphasis-of-matter / other-matter /
going-concern paragraphs, from rules the office can edit. Nothing here decides the opinion. A person confirms or overrides it
(the agent role cannot), optionally with a free-text 'mild' comment for the opinion paragraph. The Board's report must answer any
modification (s.134(3)(f)), so on an audit engagement it waits for the confirmed opinion. Rules and the decision are stored by
opinion.py; this module adds the sequence, the staleness check and the screen's wrappers.
"""
import datetime as _dt
import json

from . import db, statements, textsafe
from .harness import tool
from .intake import _eng_or_403

STAMP_KEY = "_reporting_opinion_stamp"
MAX_COMMENT = 2000
AUDIT_ROLES = ("AUDIT", "AUDIT_WITH_DRAFTING")
TEXT_FIELDS = ("gc_para", "mild_comment", "basis", "board_explanation", "note")


def _now():
    return _dt.datetime.now().isoformat(timespec="seconds")


def _engine():
    """The opinion module, or None while it is not installed."""
    try:
        from . import opinion
    except ImportError:
        return None
    return opinion


def _fact(eng_id, key):
    r = db.q1("SELECT value FROM fact WHERE eng_id=? AND key=?", (eng_id, key))
    return json.loads(r["value"]) if r else None


def _log(eng_id, field, new, actor, reason):
    db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) VALUES (?,?,?,?,?,?,?,?,?,?)",
         (eng_id, "opinion", eng_id, field, None, json.dumps(new, default=str)[:4000], actor, None, reason, _now()))


def current_decision(eng_id):
    """The confirmed decision, only while the statements are unchanged since it was confirmed."""
    op = _engine()
    d = op.get_decision(eng_id) if op else None
    st = _fact(eng_id, STAMP_KEY)
    return d if d and st and st.get("stamp") == statements.stamp(eng_id) else None


def _paras(v):
    if isinstance(v, str):
        return [textsafe.clean(v)] if v.strip() else []
    return [textsafe.clean(x) for x in (v or []) if str(x).strip()]


@tool("reporting.opinion", "read", "Metrics, triggers, rules and the proposed opinion for the auditor's report (a proposal only)")
def opinion_view(eng_id: int, actor=None):
    e = _eng_or_403(eng_id, actor)
    op = _engine()
    out = {"available": op is not None, "audit_role": e["our_role"] in AUDIT_ROLES}
    if op is None:
        out["reason"] = "The opinion engine (opinion.py) is not installed in this build"
        return out
    out["decision"] = op.get_decision(eng_id)
    out["confirmed"] = current_decision(eng_id)
    out["confirmation_stale"] = bool(out["decision"]) and out["confirmed"] is None
    out["rules"] = op.get_rules(eng_id)
    out["default_rules"] = op.default_rules()
    out["rules_are_custom"] = out["rules"] != out["default_rules"]
    out["opinions"] = list(op.OPINIONS)
    ok, why = statements.fs_current(eng_id)
    res = op.evaluate(eng_id)
    out.update({"evaluated": True, "statements_current": ok, "metrics": res["metrics"], "triggers": res["triggers"],
                "proposal": res["proposal"], "rules_applied": [r["name"] for r in res["rules_applied"] if r.get("enabled")],
                "warnings": res["warnings"] + ([] if ok else [why])})
    return out


@tool("reporting.rules_save", "write", "Save this engagement's own opinion rules (an empty list goes back to the defaults)")
def rules_save(eng_id: int, rules: list = None, actor=None):
    _eng_or_403(eng_id, actor)
    op = _engine()
    if op is None:
        raise ValueError("The opinion engine (opinion.py) is not installed in this build")
    r = op.t_save_rules(eng_id, rules or [], actor=actor)
    _log(eng_id, "rules", {"default": r["default"], "count": len(r["rules"])}, actor, "opinion rules saved")
    return {"ok": True, "custom": not r["default"], "rules": r["rules"]}


@tool("reporting.confirm_opinion", "write", "A person confirms or overrides the proposed opinion (the agent role cannot)")
def confirm_opinion(eng_id: int, opinion: str, eom=None, om=None, gc_para: str = "", mild_comment: str = "", basis: str = "",
                    board_explanation: str = "", note: str = "", actor=None):
    e = _eng_or_403(eng_id, actor)
    if e["our_role"] not in AUDIT_ROLES:
        raise ValueError("The auditor's report applies only when we are the auditor on this engagement")
    op = _engine()
    if op is None:
        raise ValueError("The opinion engine (opinion.py) is not installed in this build")
    ok, why = statements.fs_current(eng_id)
    if not ok:
        raise ValueError(why)
    d = {"opinion": (opinion or "").strip(), "eom": _paras(eom), "om": _paras(om)}
    for k, v in (("gc_para", gc_para), ("mild_comment", mild_comment), ("basis", basis), ("board_explanation", board_explanation), ("note", note)):
        d[k] = textsafe.clean(v or "")
        if len(d[k]) > MAX_COMMENT:
            raise ValueError(f"{k.replace('_', ' ').capitalize()} may be at most {MAX_COMMENT} characters")
    p = op.evaluate(eng_id)["proposal"]
    differs = d["opinion"] != p["opinion"] or d["eom"] != p["eom"] or d["om"] != p["om"] or bool(d["gc_para"]) != bool(p["gc_para"])
    if differs and len(d["note"]) < 5:
        raise ValueError("The decision differs from the proposal: say why in the note")
    saved = op.apply_override(eng_id, d, actor=actor)
    db.x("INSERT OR REPLACE INTO fact(eng_id, key, value, evidence, actor, updated) VALUES (?,?,?,?,?,?)",
         (eng_id, STAMP_KEY, json.dumps({"stamp": statements.stamp(eng_id)}), "statements the opinion was confirmed against", actor, _now()))
    _log(eng_id, "confirm", {"opinion": saved["opinion"], "differs": saved["differs_from_proposal"]}, actor, d["note"] or "opinion confirmed as proposed")
    return {"ok": True, **saved}


@tool("reporting.workflow", "read", "The reporting sequence: statements, then the auditor's report, then the Board's report, with what blocks each")
def workflow(eng_id: int, actor=None):
    from .agents import engagement as ag
    e = _eng_or_403(eng_id, actor)
    company = e["entity_type"] in ("COMPANY", "SECTION8")
    audit = e["our_role"] in AUDIT_ROLES
    fs_ok, fs_why = statements.fs_current(eng_id)
    docs = {r["doc_type"]: r for r in db.q("SELECT doc_type, title, edited FROM document WHERE eng_id=?", (eng_id,))}
    conf = current_decision(eng_id)
    steps = [{"key": "fs", "label": "Financial statements", "done": fs_ok, "blocked_by": [] if fs_ok else [fs_why],
              "frozen": ag.is_frozen(eng_id), "approved": ag.is_approved(eng_id)}]
    iar_block = [] if fs_ok else ["Generate the statements first"]
    if not audit:
        steps.append({"key": "iar", "label": "Auditor's report", "applicable": False, "done": False,
                      "blocked_by": ["Our role on this engagement is compilation: no auditor's report"]})
    else:
        if _engine() is None:
            iar_block.append("The opinion engine is not installed in this build")
        nxt = None if iar_block else ("Confirm the opinion" if not conf else ("Draft the auditor's report" if "AUDITOR_REPORT" not in docs else None))
        steps.append({"key": "iar", "label": "Auditor's report", "applicable": True, "drafted": "AUDITOR_REPORT" in docs,
                      "opinion_confirmed": bool(conf), "done": bool(conf) and "AUDITOR_REPORT" in docs, "blocked_by": iar_block, "next": nxt})
    if not company:
        steps.append({"key": "br", "label": "Board's report", "applicable": False, "done": False,
                      "blocked_by": ["The Board's report is for companies"]})
    else:
        br_block = [] if fs_ok else ["Generate the statements first"]
        if audit and not conf:
            br_block.append("Confirm the auditor's opinion first: the Board must answer any modification (s.134(3)(f))")
        modified = bool(conf and conf.get("opinion") != "unmodified")
        steps.append({"key": "br", "label": "Board's report", "applicable": True, "drafted": "BOARD_REPORT" in docs,
                      "done": "BOARD_REPORT" in docs and not br_block, "blocked_by": br_block, "must_address_modification": modified,
                      "board_explanation_given": bool(conf and conf.get("board_explanation"))})
    return {"steps": steps, "entity_type": e["entity_type"], "our_role": e["our_role"]}
