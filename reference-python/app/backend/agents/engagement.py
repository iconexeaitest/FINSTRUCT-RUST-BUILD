"""S8: agents 0-9 of PLAN.md on the graph runner (agents/graph.py), the finding / precedent / fact tools, the closing
proposals, and the freeze and approve gates.

Rule 2 holds here: an agent reads and proposes; people approve. `agent.run` is a "propose" tool, so the agent role may
call it; the draft artefacts it writes (proposed entries, draft statements and documents, findings) are drafts only.
Everything that confirms, posts, freezes, approves, answers a fact or resolves a finding is a "write" or "approve"
tool that the agent role cannot call. A stage closes only when a person acts.

Gate vocabulary of a run: status = done | needs_input (questions queued) | blocked (a finding names the reason) |
not_started (its start condition is not met yet: the reason says what to do) | not_applicable. `gate` names the
human action that closes the stage.
"""
import datetime as _dt
import hashlib
import json

from .. import (applicability, client as _client, consol, db, eps, fixedassets, intake, mapping, mapping_engine,
                 masters_loader, reports, rp, settings, statements, taxcomp, word_reports)
from ..harness import tool
from ..intake import _eng_or_403
from . import graph

ORDER = [(1, "intake"), (2, "mapping"), (3, "applicability"), (4, "closing"), (5, "statements"), (6, "disclosure"),
         (7, "audit_report"), (8, "secretarial"), (9, "review")]
AGENT_KEYS = {"intake_confirmed": "bool", "nil_notes_ack": "bool", "open_items_accepted": "bool"}
PREFIXES = ("variance:", "regroup:")
STABLE = ("is_public", "is_listed", "is_opc", "is_section8", "is_dormant", "is_startup", "is_bank_or_insurance", "special_act",
          "holding_or_subsidiary", "holding_or_subsidiary_of_public", "cin", "registered_office", "firm_name", "firm_frn",
          "partner_name", "membership_no")
RULE11_KEYS = ["pending_litigation", "foreseeable_losses", "iepf_delay", "funds_representation", "dividend", "audit_trail"]
AUDIT_KEYS = RULE11_KEYS + ["opinion_type", "directors_not_disqualified", "firm_name", "firm_frn", "partner_name",
                            "membership_no", "udin", "place", "report_date", "board_approval_date"]
NCE_AUDIT_KEYS = ["opinion_type", "firm_name", "firm_frn", "partner_name", "membership_no", "udin", "place", "report_date"]
BOARD_COMMON = ["board_place", "board_meetings", "state_of_affairs", "frauds_reported", "auditor_remarks_reply", "material_changes",
                "director_changes", "significant_orders", "related_party_aoc2"]
BOARD_FULL = ["annual_return_url", "transfer_to_reserves", "dividend_recommended"]
AGM_KEYS = ["cin", "registered_office", "agm_date", "agm_time", "agm_venue", "notice_date", "board_place", "board_approval_date"]


def _now():
    return _dt.datetime.now().isoformat(timespec="seconds")


# ------------------------------------------------------------------------------------------------- engagement settings
def _eset(eng_id):
    r = db.q1("SELECT settings FROM engagement WHERE id=?", (eng_id,))
    return json.loads((r or {}).get("settings") or "{}")


def _eset_put(eng_id, **kv):
    s = _eset(eng_id)
    s.update(kv)
    db.x("UPDATE engagement SET settings=? WHERE id=?", (json.dumps(s), eng_id))


def is_frozen(eng_id):
    return _eset(eng_id).get("frozen") == statements.stamp(eng_id)


def is_approved(eng_id):
    s = _eset(eng_id)
    ok, _ = statements.fs_current(eng_id)
    return (bool(s.get("approved")) and s["approved"] == statements.stamp(eng_id)
            and s.get("approved_fs") == statements.fs_hash(eng_id) and ok)


def _hand_edited(eng_id, doc_type):
    r = db.q1("SELECT edited FROM document WHERE eng_id=? AND doc_type=?", (eng_id, doc_type))
    return bool(r and r["edited"])


def facts_hash(eng_id):
    f = {k: v["value"] for k, v in applicability.get_facts(eng_id).items()}
    f["_templates"] = [(t["part"], t["sha256"]) for t in db.q("SELECT part, sha256 FROM report_template WHERE eng_id=? ORDER BY part", (eng_id,))]
    return hashlib.sha256(json.dumps(f, sort_keys=True, default=str).encode()).hexdigest()[:16]


def _q(key):
    if key in applicability.DEFS:
        d = applicability.DEFS[key]
        return {"key": key, "text": d[1], "kind": d[0], "options": list(d[2]) if len(d) > 2 else None, "help": None, "law": None}
    return {"key": key, "text": key, "kind": AGENT_KEYS.get(key, "text"), "options": None, "help": None, "law": None}


# ------------------------------------------------------------------------------------------------- graph plumbing
def _graph(name, start, work):
    """start(ctx, eng) -> None or a reason string; work(ctx, eng, actor) fills ctx.findings / ctx.ask / ctx.state."""
    def n_start(ctx):
        eng = db.q1("SELECT * FROM engagement WHERE id=?", (ctx.eng_id,))
        ctx.state["eng"] = None
        why = start(ctx, eng)
        if why:
            ctx.state["not_started"] = why
            ctx.log("start", why)
            return ("end", None)
        return ("next", "work")

    def n_work(ctx):
        eng = db.q1("SELECT * FROM engagement WHERE id=?", (ctx.eng_id,))
        work(ctx, eng, ctx.state.get("_actor", "agent"))
        return ("end", None)
    return {"start": n_start, "work": n_work}


def run_agent(eng_id, name, actor="agent"):
    start, work = AGENT_FUNCS[name]
    nodes = _graph(name, start, work)
    nodes_wrapped = {k: (lambda c, f=f: (c.state.__setitem__("_actor", actor), f(c))[1]) for k, f in nodes.items()}
    r = graph.run(eng_id, "a_" + name, nodes_wrapped, "start")
    st = r["state"]
    r["agent"] = name
    if st.get("not_applicable"):
        r["status"] = "not_applicable"
    elif st.get("not_started"):
        r["status"] = "not_started"
    elif st.get("blocked"):
        r["status"] = "blocked"
    r["gate"] = st.get("gate")
    db.x("UPDATE agent_run SET status=? WHERE id=?", ("waiting" if (r["gate"] and r["status"] == "done") else r["status"], r["run_id"]))
    r["reason"] = st.get("not_started") or st.get("not_applicable")
    st.pop("_actor", None)
    return r


PY_ONLY_KEYS = {"turnover_prev_year", "eps_weighted_shares_basic_py", "eps_dilutive_potential_shares_py",
                "eps_profit_attributable_py", "previous_agm_date"}


def _is_first_year_fs(eng_id, eng=None):
    fn = getattr(_client, "is_first_year_fs", None)
    if callable(fn):
        try:
            return bool(fn(eng_id))
        except Exception:
            pass
    eng = eng or db.q1("SELECT * FROM engagement WHERE id=?", (eng_id,))
    if not eng:
        return False
    doi = dict(eng).get("date_of_incorporation")
    if not doi:
        c = db.q1("SELECT * FROM client WHERE id=?", (eng["client_id"],))
        doi = dict(c).get("date_of_incorporation") if c else None
    if not doi:
        return False
    try:
        d = _dt.date.fromisoformat(str(doi).strip()[:10])
        yr = int(eng["fy"][:4])
        return _dt.date(yr, 4, 1) <= d <= _dt.date(yr + 1, 3, 31)
    except (ValueError, TypeError):
        return False


def _run_verification(ctx, eng, stage):
    try:
        from .. import verification
    except ImportError:
        return
    fn = getattr(verification, "verify_stage", None) or getattr(verification, "run_checks", None) or getattr(verification, "verify", None)
    if not callable(fn):
        return
    try:
        res = fn(ctx.eng_id, stage=stage)
    except TypeError:
        res = fn(ctx.eng_id)
    except Exception:
        return
    for item in (res.get("findings") if isinstance(res, dict) else res) or []:
        if not item.get("ok", True) or item.get("status") == "fail":
            sev = item.get("severity", "warn")
            ctx.find(item.get("code", f"verify_{stage}"), sev, item.get("title", "Verification check failed"),
                     item.get("detail", ""), amount=item.get("amount"), law=item.get("law"))
            if sev == "error":
                ctx.state["blocked"] = True


def ask_keys(ctx, keys):
    first_yr = _is_first_year_fs(ctx.eng_id)
    for k in keys:
        if first_yr and k in PY_ONLY_KEYS:
            continue
        if ctx.fact(k) is None:
            ctx.ask(_q(k))


# ------------------------------------------------------------------------------------------------- agent 1: intake
def s1(ctx, eng):
    if not db.q1("SELECT 1 x FROM raw_file WHERE eng_id=?", (ctx.eng_id,)):
        return "No files yet: point to a folder or upload files, then press Run"


def w1(ctx, eng, actor):
    bal = intake.balance_state(ctx.eng_id)
    ctx.state["tb"] = bal
    if bal["diff_status"] in ("empty", "invalid", "unbalanced"):
        reason = {"empty": "No trial balance was loaded from the files", "invalid": f"{bal['null_lines']} trial balance line(s) have no amount",
                  "unbalanced": f"Debits and credits differ by {bal['diff_text']}"}[bal["diff_status"]]
        ctx.find("intake_blocked", "error", "Trial balance not usable", reason, amount=bal["diff"])
        ctx.state["blocked"] = True
        return
    for f in db.q("SELECT title, detail FROM finding WHERE eng_id=? AND source='intake' AND status='open' AND severity IN ('error','block','blocker','blocking')", (ctx.eng_id,)):
        ctx.find("intake_blocked", "error", f["title"], f["detail"])
        ctx.state["blocked"] = True
    if ctx.state.get("blocked"):
        return
    if ctx.fact("intake_confirmed") is False:
        ctx.find("intake_rejected", "error", "Entity type or financial year rejected", "You said the proposed entity type or financial year is wrong; correct the engagement and run again")
        ctx.state["blocked"] = True
        return
    if ctx.fact("intake_confirmed") is None:
        q = _q("intake_confirmed")
        q["text"] = f"Confirm: {eng['entity_type']}{' ' + eng['division'] if eng['division'] else ''}, FY {eng['fy']}, our role {eng['our_role']}, trial balance of {bal['lines']} ledgers"
        ctx.ask(q)
        ctx.state["gate"] = {"kind": "confirm_entity", "message": "Confirm entity type and financial year"}


# ------------------------------------------------------------------------------------------------- agent 2: mapping
def s2(ctx, eng):
    bal = intake.balance_state(ctx.eng_id)
    if not bal["balanced"] or not bal["lines"]:
        return "Load a balanced trial balance first (agent 1)"


def w2(ctx, eng, actor):
    mapping_engine.propose_for_engagement(ctx.eng_id)
    fmt, rows = mapping._rows(ctx.eng_id, eng)
    unprop = [r for r in rows if not r["code"]]
    unconf = [r for r in rows if r["status"] != "confirmed"]
    low = [r for r in unconf if r["code"] and (r["confidence"] or 0) < 0.85]
    warned = [r for r in rows if r["warning"]]
    ctx.state["counts"] = {"ledgers": len(rows), "unconfirmed": len(unconf), "no_proposal": len(unprop), "low_confidence": len(low)}
    if unprop:
        ctx.find("map_no_proposal", "warn", f"{len(unprop)} ledger(s) have no proposed line", "; ".join(r["ledger_name"] for r in unprop[:8]))
    if low:
        ctx.find("map_low_confidence", "warn", f"{len(low)} proposal(s) below 85% confidence", "; ".join(r["ledger_name"] for r in low[:8]))
    if warned:
        ctx.find("map_warning", "warn", f"{len(warned)} mapping(s) carry a warning (balance side or name)", "; ".join(f"{r['ledger_name']}: {r['warning']}" for r in warned[:5]))
    if unconf:
        ctx.state["gate"] = {"kind": "confirm_mappings", "message": f"Confirm or change {len(unconf)} mapping(s) on the Mapping screen"}


# ------------------------------------------------------------------------------------------------- agent 3: applicability
def _mapping_done(eng_id, eng):
    _, rows = mapping._rows(eng_id, eng)
    return bool(rows) and all(r["status"] == "confirmed" for r in rows)


def s3(ctx, eng):
    return None


def w3(ctx, eng, actor):
    f = applicability.get_facts(ctx.eng_id)
    dec = applicability.decide(eng, f)
    ctx.state["decisions"] = {d["name"]: d["result"] for d in dec}
    prev = db.q1("SELECT id, fy FROM engagement WHERE client_id=? AND fy<? ORDER BY fy DESC LIMIT 1", (eng["client_id"], eng["fy"]))
    carried = {}
    if prev:
        for k, v in applicability.get_facts(prev["id"]).items():
            if k in STABLE:
                carried[k] = v["value"]
    first_yr = _is_first_year_fs(ctx.eng_id, eng)
    ctx.state["first_year_fs"] = first_yr
    for d in dec:
        if d["result"] is None and d["name"] != "ind_as_net_worth_test":
            for k in d["missing"]:
                if first_yr and k in PY_ONLY_KEYS:
                    continue
                if k in applicability.DEFS and ctx.fact(k) is None:
                    q = _q(k)
                    if k in carried:
                        q["suggestion"] = carried[k]
                        q["help"] = f"Last year ({prev['fy']}) you answered: {carried[k]}. Offered, not applied; answer to confirm."
                    ctx.ask(q)
    if ctx.pending:
        ctx.state["gate"] = {"kind": "answer_facts", "message": f"{len(ctx.pending)} fact(s) needed to decide what applies"}


# ------------------------------------------------------------------------------------------------- agent 4: closing
def _dep_defaults(eng_id, eng):
    fmt, rows = mapping._rows(eng_id, eng)
    lines = {ln["code"]: ln for ln in masters_loader.master_lines(fmt)}
    acc = [r for r in rows if r["code"] and r["status"] == "confirmed" and lines[r["code"]]["statement"] == "BS"
           and lines[r["code"]]["sub_heading"].lower().startswith("less: accumulated")]
    dep = [r for r in rows if r["code"] and r["status"] == "confirmed" and lines[r["code"]]["heading"] == "Depreciation and amortisation expense"]
    return (acc[0]["tb_line_id"] if len(acc) == 1 else None), (dep[0]["ledger_name"] if dep else "Depreciation")


def s4(ctx, eng):
    if not _mapping_done(ctx.eng_id, eng):
        return "Confirm every mapping first (agent 2)"
    fmt, mrows = mapping._rows(ctx.eng_id, eng)
    lines = {ln["code"]: ln for ln in masters_loader.master_lines(fmt)}
    has_ppe = any(r["code"] in lines and (r["amount"] or 0) != 0 and lines[r["code"]]["heading"] in
                  ("Property, Plant and Equipment", "Intangible assets", "Other intangible assets", "Fixed assets") for r in mrows)
    if has_ppe and not db.q1("SELECT 1 x FROM fa_asset WHERE eng_id=?", (ctx.eng_id,)):
        return "The trial balance has property, plant or intangibles: load the asset register (Fixed assets) first"


def w4(ctx, eng, actor):
    rows, out, tot, blocks, cite, warnings = fixedassets.compute_all(ctx.eng_id, eng["fy"])
    accdep, depname = _dep_defaults(ctx.eng_id, eng)
    still = set()
    rejected_rows = db.q("SELECT amount, payload FROM adjustment WHERE eng_id=? AND status='rejected' AND kind='DEPRECIATION'", (ctx.eng_id,))
    for kind, t in tot.items():
        rejected = [r for r in rejected_rows if json.loads(r["payload"] or "{}").get("kind") == kind and abs(r["amount"] - float(t["dep"])) < 0.005]
        if t["dep"] > 0 and not rejected and not db.q1("SELECT 1 x FROM fa_post WHERE eng_id=? AND kind=?", (ctx.eng_id, kind)):
            work = [f"{a['description']}: {a['dep']:,.2f}" for a in out if a["kind"] == kind and a["dep"]]
            payload = {"kind": kind, "dep_ledger": depname, "accdep_ledger_id": accdep, "amount": float(t["dep"]), "working": work}
            old = [r for r in db.q("SELECT id, payload FROM adjustment WHERE eng_id=? AND status='proposed' AND kind='DEPRECIATION'", (ctx.eng_id,))
                   if json.loads(r["payload"] or "{}").get("kind") == kind]
            if old:   # keep the id the screen shows
                db.x("UPDATE adjustment SET amount=?, payload=? WHERE id=?", (float(t["dep"]), json.dumps(payload), old[0]["id"]))
                still.add(old[0]["id"])
            else:
                still.add(db.x("INSERT INTO adjustment(eng_id, kind, narration, amount, status, created_by, payload) VALUES (?,?,?,?,'proposed',?,?)",
                               (ctx.eng_id, "DEPRECIATION", f"Depreciation for FY {eng['fy']} per register ({kind})", float(t["dep"]), "agent", json.dumps(payload))))
    for r in db.q("SELECT id FROM adjustment WHERE eng_id=? AND status='proposed' AND kind='DEPRECIATION'", (ctx.eng_id,)):
        if r["id"] not in still:
            db.x("DELETE FROM adjustment WHERE id=?", (r["id"],))
    pend = db.q("SELECT id, narration, amount FROM adjustment WHERE eng_id=? AND status='proposed'", (ctx.eng_id,))
    ctx.state["proposals"] = pend
    if eng["entity_type"] in ("COMPANY", "SECTION8") and taxcomp._settings(ctx.eng_id):
        try:
            tc = taxcomp.current(ctx.eng_id, actor=actor)
            td = taxcomp.deferred(ctx.eng_id, actor=actor)
            ctx.state["tax_current"] = tc.get("proposed_current_tax")
            ctx.state["tax_deferred"] = td.get("pl_charge")
        except ValueError as ex:
            ctx.find("tax_comp_error", "warn", "Tax computation could not run", str(ex))
    else:
        ctx.find("closing_tax_not_computed", "info", "Current tax and deferred tax are not computed by the app",
                 "Post them through Adjustments (current tax from the tax computation; deferred tax from the timing difference in Fixed assets), "
                 "then resolve this note.", law=["rules.json income_tax_depreciation.*"])
    for w in warnings[1:]:
        ctx.find("closing_register_note", "info", "Fixed asset register note", w)
    if pend:
        ctx.state["gate"] = {"kind": "post_or_reject", "message": f"Post or reject {len(pend)} proposed entry(ies)"}
    elif not is_frozen(ctx.eng_id):
        ctx.state["gate"] = {"kind": "freeze", "message": "Freeze the adjusted trial balance"}


# ------------------------------------------------------------------------------------------------- agent 5: statements
def s5(ctx, eng):
    if not is_frozen(ctx.eng_id):
        return "Freeze the adjusted trial balance first (agent 4)"


def w5(ctx, eng, actor):
    units = _eset(ctx.eng_id).get("units", "rupees")
    es = _eset(ctx.eng_id)
    out = statements.generate(ctx.eng_id, units=units, layout=es.get("layout") or None,
                              notes_mode=es.get("notes_mode") or "full", actor=actor)
    if out["blocked"]:
        for r in out["reasons"]:
            ctx.find("stmt_blocked", "error", "Statements could not be built", r)
        ctx.state["blocked"] = True
        return
    bad = [t for t in out["tie_outs"] if not t["ok"]]
    for t in bad:
        ctx.find("tie_" + t["name"], "error", f"Tie-out failed: {t['what']}", f"left {t['left']:,.2f}, right {t['right']:,.2f}, difference {t['diff']:,.2f}", amount=t["diff"])
    ctx.state.update({"draft_issued": not bad, "ties": len(out["tie_outs"]), "failed": len(bad)})
    if bad:
        ctx.state["blocked"] = True
        return
    fmt = masters_loader.format_for_engagement(eng["entity_type"], eng["division"])
    if eng["entity_type"] in ("COMPANY", "SECTION8"):
        try:
            er = eps.compute_tool(ctx.eng_id, actor=actor)
            by = {r["label"]: r["amount"] for r in er["rows"]}
            ctx.state["eps"] = {"basic": by.get("Basic EPS (Rs)"), "diluted": by.get("Diluted EPS (Rs)"), "gaps": er["gaps"]}
        except ValueError:
            pass
    if fmt in rp.RP_FORMATS:
        r = rp.get(ctx.eng_id)
        if r.get("imports"):
            if not r.get("generated") or not r.get("current"):
                r = rp.generate(ctx.eng_id, units=units, actor=actor)
            if r.get("blocked"):
                for reason in r.get("reasons") or ["Receipts and Payments Account is blocked"]:
                    ctx.find("rp_blocked", "error", "Receipts and Payments Account blocked", reason)
                ctx.state["blocked"] = True
                return
            ctx.state["rp_generated"] = True
    if db.q1("SELECT 1 x FROM consol_group WHERE parent_eng_id=?", (ctx.eng_id,)):
        c = consol.get(ctx.eng_id)
        if not c.get("generated") or not c.get("current"):
            c = consol.generate(ctx.eng_id, units=units, actor=actor)
        if c.get("blocked"):
            for reason in c.get("reasons") or ["Consolidated statements are blocked"]:
                ctx.find("consol_blocked", "error", "Consolidated statements blocked", reason)
            ctx.state["blocked"] = True
            return
        ctx.state["consol_generated"] = True
    _run_verification(ctx, eng, "statements")
    if ctx.state.get("blocked"):
        return
    if not is_approved(ctx.eng_id):
        ctx.state["gate"] = {"kind": "approve_statements", "message": "Review the statements and mark them approved (checker)"}


# ------------------------------------------------------------------------------------------------- agent 6: disclosure
def s6(ctx, eng):
    ok, why = statements.fs_current(ctx.eng_id)
    if not ok:
        return why


def w6(ctx, eng, actor):
    items = []
    for n in db.q("SELECT code, title FROM note WHERE eng_id=? ORDER BY CAST(code AS INTEGER)", (ctx.eng_id,)):
        items.append({"item": f"Note {n['code']} {n['title']}", "status": "disclosed"})
    f = applicability.get_facts(ctx.eng_id)
    dec = {d["name"]: d for d in applicability.decide(eng, f)}
    cf_row = db.q1("SELECT 1 x FROM fs_line WHERE eng_id=? AND statement='CF'", (ctx.eng_id,))
    cfr = dec["cash_flow_required"]["result"]
    first_yr = _is_first_year_fs(ctx.eng_id, eng)
    if cf_row:
        items.append({"item": "Cash flow statement", "status": "disclosed"})
    elif cfr is False:
        items.append({"item": "Cash flow statement", "status": "na", "detail": dec["cash_flow_required"]["why"]})
    elif first_yr:
        items.append({"item": "Cash flow statement", "status": "na", "detail": "First financial year since incorporation / formation: no prior-year comparative"})
    else:
        items.append({"item": "Cash flow statement", "status": "open", "detail": "Required or undetermined, and not produced: add the prior-year column"})
        ctx.find("disc_cashflow", "warn", "Cash flow statement missing", "Required or undetermined, and no prior-year column was supplied")
    fmt = masters_loader.format_for_engagement(eng["entity_type"], eng["division"])
    if fmt in rp.RP_FORMATS:
        r = rp.get(ctx.eng_id)
        if r.get("generated") and r.get("current") and not r.get("blocked"):
            items.append({"item": "Receipts and Payments Account", "status": "disclosed"})
        elif r.get("imports"):
            items.append({"item": "Receipts and Payments Account", "status": "open", "detail": "Imported cashbook has blocking gaps or is stale"})
        else:
            items.append({"item": "Receipts and Payments Account", "status": "na", "detail": "No cashbook imported"})
    if db.q1("SELECT 1 x FROM consol_group WHERE parent_eng_id=?", (ctx.eng_id,)):
        c = consol.get(ctx.eng_id)
        items.append({"item": "Consolidated Financial Statements",
                      "status": "disclosed" if (c.get("generated") and c.get("current") and not c.get("blocked")) else "open"})
    if eng["entity_type"] in ("COMPANY", "SECTION8"):
        if taxcomp._settings(ctx.eng_id):
            items.append({"item": "Tax computation and Tax expense note", "status": "disclosed"})
        if ctx.fact("eps_weighted_shares_basic") is not None and ctx.fact("eps_face_value") is not None:
            items.append({"item": "Earnings per share (EPS)", "status": "disclosed"})
    if eng["our_role"] in ("AUDIT", "AUDIT_WITH_DRAFTING") and eng["entity_type"] in ("COMPANY", "SECTION8"):
        for k in RULE11_KEYS:
            ok = ctx.fact(k) is not None
            items.append({"item": applicability.DEFS[k][1], "status": "disclosed" if ok else "open"})
            if not ok:
                ctx.ask(_q(k))
    if ctx.fact("nil_notes_ack") is None:
        items.append({"item": "Notes for headings that are nil" + ("" if first_yr else " in both years"), "status": "open", "detail": "Confirm they are not applicable"})
        nil_txt = ("Headings with a note number in the standard layout that are nil are omitted. Confirm they are not applicable."
                   if first_yr else "Headings with a note number in the standard layout that are nil in both years are omitted. Confirm they are not applicable.")
        ctx.ask(dict(_q("nil_notes_ack"), text=nil_txt))
    else:
        items.append({"item": "Notes for headings that are nil" + ("" if first_yr else " in both years"), "status": "na", "detail": "Confirmed not applicable"})
    openi = [i for i in items if i["status"] == "open"]
    ctx.state["checklist"] = items
    ctx.state["summary"] = {k: sum(1 for i in items if i["status"] == k) for k in ("disclosed", "na", "open")}
    if openi and ctx.fact("open_items_accepted") is not True:
        ctx.ask(dict(_q("open_items_accepted"), text="Accept the open checklist items onto the cover sheet instead of answering them?"))
        ctx.state["gate"] = {"kind": "answer_or_accept", "message": f"{len(openi)} checklist item(s) open: answer, or accept them onto the cover sheet"}
        ctx.find("disc_open", "warn", f"{len(openi)} disclosure item(s) open", "; ".join(i["item"] for i in openi[:8]))
    elif openi:
        ctx.find("disc_open_accepted", "info", f"{len(openi)} disclosure item(s) accepted as open on the cover sheet", "; ".join(i["item"] for i in openi[:8]))
        ctx.pending[:] = []


# ------------------------------------------------------------------------------------------------- agents 7 and 8
def _approved_or(ctx, eng):
    if not is_approved(ctx.eng_id):
        return "The statements are not approved yet (agent 5)"


def s7(ctx, eng):
    if eng["our_role"] not in ("AUDIT", "AUDIT_WITH_DRAFTING"):
        ctx.state["not_applicable"] = "Our role on this engagement does not include audit"
        return ctx.state["not_applicable"]
    return _approved_or(ctx, eng)


def w7(ctx, eng, actor):
    keys = list(AUDIT_KEYS) if eng["entity_type"] in ("COMPANY", "SECTION8") else list(NCE_AUDIT_KEYS)
    if ctx.fact("opinion_type") not in (None, "unmodified"):
        keys.append("opinion_basis")
    if ctx.fact("is_listed") is True and eng["entity_type"] in ("COMPANY", "SECTION8"):
        keys.append("key_audit_matters")
    ask_keys(ctx, keys)
    if _hand_edited(ctx.eng_id, "AUDITOR_REPORT"):
        ctx.find("doc_hand_edited", "info", "The auditor's report was edited by hand and is kept", "Draft it again yourself to replace it (the edited text is kept in history)")
    else:
        d = reports.auditor_draft(ctx.eng_id, actor=actor)
        ctx.state["draft_path"] = d["path"]
        try:
            wr = word_reports.word_export(ctx.eng_id, docs=["auditor"], allow_draft=True, actor=actor)
            ctx.state["word_auditor"] = wr["documents"]["auditor"].get("path")
        except Exception:
            pass
    bd, rd = ctx.fact("board_approval_date"), ctx.fact("report_date")
    if bd and rd and rd < bd:
        sev = "error" if eng["our_role"] == "AUDIT_WITH_DRAFTING" else "warn"
        ctx.find("report_before_board", sev, "Auditor's report is dated before the Board approved the statements", f"Report {rd}, Board approval {bd}")
    if eng["our_role"] == "AUDIT_WITH_DRAFTING" and eng["entity_type"] in ("COMPANY", "SECTION8"):
        ctx.find("s144_note", "info", "Section 144 note: we draft and audit this company", "Confirm independence; accounting and book keeping services are barred for an auditor", law=["s144.prohibited_services"])
    if ctx.pending:
        ctx.state["gate"] = {"kind": "signing_auditor", "message": "The signing auditor supplies the opinion, date, place and UDIN"}


def s8(ctx, eng):
    if eng["entity_type"] not in ("COMPANY", "SECTION8"):
        ctx.state["not_applicable"] = "No Board's report or AGM notice for this entity"
        return ctx.state["not_applicable"]
    return _approved_or(ctx, eng)


def w8(ctx, eng, actor):
    kind = applicability.decide(eng, applicability.get_facts(ctx.eng_id))
    kind = {d["name"]: d for d in kind}
    if kind["board_report"]["result"] is None or kind["agm_required"]["result"] is None:
        ctx.find("sec_undetermined", "error", "Board's report type or AGM requirement is undetermined", "Answer the applicability facts (agent 3)")
        ctx.state["blocked"] = True
        return
    ask_keys(ctx, BOARD_COMMON + (BOARD_FULL if kind["board_report"]["result"] == "full" else []))
    if kind["agm_required"]["result"]:
        ask_keys(ctx, AGM_KEYS)
    if _hand_edited(ctx.eng_id, "BOARD_REPORT"):
        ctx.find("doc_hand_edited", "info", "The Board's report was edited by hand and is kept", "Draft it again yourself to replace it (the edited text is kept in history)")
    else:
        ctx.state["board"] = reports.board_draft(ctx.eng_id, actor=actor)["path"]
    if kind["agm_required"]["result"]:
        if _hand_edited(ctx.eng_id, "AGM_NOTICE"):
            ctx.find("doc_hand_edited_agm", "info", "The AGM notice was edited by hand and is kept", "Draft it again yourself to replace it")
        else:
            ctx.state["agm"] = reports.agm_draft(ctx.eng_id, actor=actor)["path"]
    try:
        wdocs = ["board"] + (["notice"] if kind["agm_required"]["result"] else [])
        wr = word_reports.word_export(ctx.eng_id, docs=wdocs, allow_draft=True, actor=actor)
        ctx.state["word_docs"] = {k: v.get("path") for k, v in wr["documents"].items()}
    except Exception:
        pass
    c = reports.Ctx(ctx.eng_id, actor)
    for x in reports.check_dates_for(c):
        if x["severity"] in ("error", "warn"):
            ctx.find("date_" + x["code"], x["severity"], x["message"][:90], x["message"])
            if x["severity"] == "error":
                ctx.state["blocked"] = True
    if ctx.pending:
        ctx.state["gate"] = {"kind": "answer_facts", "message": f"{len(ctx.pending)} fact(s) for the Board's report and AGM notice"}


# ------------------------------------------------------------------------------------------------- agent 9: review
def s9(ctx, eng):
    if not db.q1("SELECT 1 x FROM fs_line WHERE eng_id=?", (ctx.eng_id,)):
        return "Nothing to review yet: statements have not been generated"


def _fs_map(eng_id):
    """label -> list of (statement, kind, amount, py) in order, lines and totals only."""
    out = {}
    for r in db.q("SELECT statement, head, label, amount, py_amount FROM fs_line WHERE eng_id=? ORDER BY sort_order", (eng_id,)):
        if r["head"] in ("line", "total", "sub"):
            out.setdefault((r["statement"], r["label"]), []).append(r)
    return out


def w9(ctx, eng, actor):
    cur, tol = _fs_map(ctx.eng_id), intake.tolerance()
    ok, why = statements.fs_current(ctx.eng_id)
    if not ok:
        ctx.find("review_statements_stale", "error", "Statements are not current", why)
    # documents: stale, unfilled, wrong name
    now = f"{statements.stamp(ctx.eng_id)}|{facts_hash(ctx.eng_id)}"
    client = db.q1("SELECT name FROM client WHERE id=?", (eng["client_id"],))["name"]
    for d in db.q("SELECT doc_type, path, stamp FROM document WHERE eng_id=?", (ctx.eng_id,)):
        try:
            text = open(d["path"], encoding="utf-8").read()
        except OSError:
            ctx.find("review_doc_missing", "error", f"{d['doc_type']} file is missing", d["path"])
            continue
        if d["stamp"] != now:
            ctx.find("review_doc_stale", "error", f"{d['doc_type']} was drafted before the statements or facts last changed", "Draft it again")
        n = text.count("[[")
        if n:
            ctx.find("review_placeholders", "warn", f"{d['doc_type']} still has {n} unfilled item(s)", "Complete the facts, then draft again")
        if client not in text and "imported_from_file" not in _eset(ctx.eng_id):
            ctx.find("review_name", "error", f"{d['doc_type']} does not carry the company name", client)
        if d["doc_type"] == "BOARD_REPORT" and "| Total income |" in text:
            for lab in ("Total income", "Profit before tax", "Profit for the year"):
                row = cur.get(("PL", lab))
                if row and row[0]["amount"] is not None and f"{row[0]['amount']:,.2f}" not in text:
                    ctx.find("review_figures", "error", f"Board's report {lab} differs from the statements", f"Statements show {row[0]['amount']:,.2f}")
    # current year against prior year: movements above the office threshold need an explanation
    pct = float(settings.office_get("review_variance_pct", 20))
    floor = float(settings.office_get("review_variance_min_rupees", 10000)) / statements.UNITS[(_eset(ctx.eng_id).get("units") or "rupees")]
    for (st, lab), rows in cur.items():
        for r in rows[:1]:
            if st in ("BS", "PL", "OCI") and r["py_amount"] is not None and r["amount"] is not None:
                diff = r["amount"] - r["py_amount"]
                if abs(diff) >= floor and abs(diff) > abs(r["py_amount"]) * pct / 100 and ctx.fact(f"variance:{st}:{lab}") is None:
                    chg = f"{diff / abs(r['py_amount']) * 100:,.0f}%" if r["py_amount"] else "nil last year"
                    ctx.find("variance_unexplained", "warn", f"{st}: {lab} moved {diff:,.2f} ({chg})",
                             f"Explain with the fact variance:{st}:{lab} (threshold {pct:g}% and Rs {floor * statements.UNITS[(_eset(ctx.eng_id).get('units') or 'rupees')]:,.0f})",
                             amount=diff)
    # prior-year column against last year's approved statements
    if not _is_first_year_fs(ctx.eng_id, eng):
        yr = int(eng["fy"][:4]) - 1
        prev = db.q1("SELECT id FROM engagement WHERE client_id=? AND fy=?", (eng["client_id"], f"{yr}-{str(yr + 1)[2:]}"))
        if prev:
            pst = _eset(prev["id"])
            if not is_approved(prev["id"]):
                ctx.find("py_not_approved", "info", "Last year's statements were not approved in this app", "The prior-year column cannot be checked against approved figures")
            else:
                pf = _fs_map(prev["id"])
                if (pst.get("units") or "rupees") != (_eset(ctx.eng_id).get("units") or "rupees"):
                    ctx.find("py_units", "warn", "Last year and this year use different units", "Compare after regenerating in the same units")
                else:
                    for (st, lab), rows in cur.items():
                        if st not in ("BS", "PL") or not rows or rows[0]["py_amount"] is None or (st, lab) not in pf:
                            continue
                        a, b = rows[0]["py_amount"], pf[(st, lab)][0]["amount"]
                        if b is not None and abs(a - b) > tol and ctx.fact(f"regroup:{lab}") is None:
                            ctx.find("py_differs", "error", f"Prior-year {lab} differs from last year's approved closing",
                                     f"Prior-year column {a:,.2f}; last year's approved {b:,.2f}. If it is a regrouping, give the reason as the fact regroup:{lab}", amount=a - b)
    _run_verification(ctx, eng, "review")
    ctx.state["checked"] = True
    # the stage ends only when no finding of this engagement is open
    mine = {(f["code"], f["title"]) for f in ctx.findings}
    others = [r for r in db.q("SELECT code, title FROM finding WHERE eng_id=? AND status='open' AND source!='a_review'", (ctx.eng_id,))]
    opn = len(others) + len([f for f in ctx.findings if graph_prev_status(ctx.eng_id, f) == "open"])
    ctx.state["open_findings"] = opn
    if opn:
        ctx.state["gate"] = {"kind": "resolve_findings", "message": f"{opn} finding(s) are open: accept, reject or resolve each"}


def graph_prev_status(eng_id, f):
    r = db.q1("SELECT status FROM finding WHERE eng_id=? AND source='a_review' AND code=? AND title=?", (eng_id, f["code"], f["title"]))
    return r["status"] if r else "open"


AGENT_FUNCS = {"intake": (s1, w1), "mapping": (s2, w2), "applicability": (s3, w3), "closing": (s4, w4), "statements": (s5, w5),
               "disclosure": (s6, w6), "audit_report": (s7, w7), "secretarial": (s8, w8), "review": (s9, w9)}


def _summary(r):
    return {"agent": r["agent"], "status": r["status"], "gate": r["gate"], "reason": r["reason"],
            "questions": [q["key"] for q in r["questions"]], "findings": len(r["findings"])}


# ------------------------------------------------------------------------------------------------- tools
@tool("agent.run", "propose", "Run one agent (graph) and return its result, questions and findings")
def agent_run(eng_id: int, graph_name: str, actor=None):
    _eng_or_403(eng_id, actor)
    if graph_name not in AGENT_FUNCS:
        raise ValueError(f"Unknown agent; choose one of {', '.join(AGENT_FUNCS)}")
    return run_agent(eng_id, graph_name, actor="agent")


@tool("agent.autopilot", "write", "Run agents 1-9 in order; stops at the first stage that needs a person")
def autopilot(eng_id: int, folder: str = None, actor=None):
    _eng_or_403(eng_id, actor)
    results = []
    if folder:
        res = intake.run(eng_id, folder=folder, actor=actor)
        if res.get("status") == "blocked":
            return {"complete": False, "stopped_at": "intake", "number": 1,
                    "gate": {"kind": "blocked", "message": res.get("reason") or "Intake is blocked: see the findings"},
                    "intake": res, "results": [], "questions": [], "findings": []}
        if res.get("status") in ("needs_wizard", "needs_tally_sign"):
            return {"complete": False, "stopped_at": "intake", "gate": {"kind": res["status"], "message": "Intake needs your input"}, "intake": res, "results": [], "questions": []}
    for no, name in ORDER:
        r = run_agent(eng_id, name, actor="agent")
        results.append(_summary(r))
        if r["status"] == "not_applicable":
            continue
        if r["status"] in ("blocked", "needs_input", "not_started") or r["gate"]:
            return {"complete": False, "stopped_at": name, "number": no, "gate": r["gate"] or {"kind": r["status"], "message": r["reason"] or "See the findings"},
                    "questions": r["questions"], "findings": r["findings"], "results": results}
    return {"complete": True, "stopped_at": None, "results": results, "questions": []}


@tool("agent.runs", "read", "Latest run of each agent for this engagement")
def agent_runs(eng_id: int, actor=None):
    _eng_or_403(eng_id, actor)
    out = []
    for no, name in ORDER:
        r = db.q1("SELECT id, status, trace, finished FROM agent_run WHERE eng_id=? AND graph=? ORDER BY id DESC LIMIT 1", (eng_id, "a_" + name))
        out.append({"number": no, "agent": name, "status": r["status"] if r else None, "finished": r["finished"] if r else None})
    return {"runs": out}


@tool("agent.answer", "write", "Answer a question (a fact) with its evidence")
def answer(eng_id: int, key: str, value, evidence: str, actor=None):
    _eng_or_403(eng_id, actor)
    if len((evidence or "").strip()) < 3:
        raise ValueError("Say where the answer comes from")
    if key in applicability.DEFS:
        v = applicability._coerce(key, value)
    elif key in AGENT_KEYS:
        v = applicability._coerce_bool(value)
    elif key.startswith(PREFIXES):
        v = str(value or "").strip()
        if len(v) < 5:
            raise ValueError("Give the explanation")
    else:
        raise ValueError("Unknown question")
    graph.set_fact(eng_id, key, v, evidence.strip(), actor=actor)
    return {"ok": True}


@tool("finding.list", "read", "Findings for the engagement, with how the office settled the same kind before")
def finding_list(eng_id: int, source: str = None, status: str = None, actor=None):
    _eng_or_403(eng_id, actor)
    sql, args = "SELECT * FROM finding WHERE eng_id=?", [eng_id]
    if source:
        sql, args = sql + " AND source=?", args + [source]
    if status:
        sql, args = sql + " AND status=?", args + [status]
    rows = db.q(sql + " ORDER BY CASE severity WHEN 'error' THEN 0 WHEN 'warn' THEN 1 ELSE 2 END, id", tuple(args))
    for r in rows:
        r["proposal"] = json.loads(r["proposal"]) if r["proposal"] else None
        r["law_refs"] = json.loads(r["law_refs"]) if r["law_refs"] else []
    return {"findings": rows, "open": sum(1 for r in rows if r["status"] == "open")}


@tool("finding.resolve", "write", "Accept, reject or resolve a finding; the settlement is remembered as a precedent")
def finding_resolve(eng_id: int, finding_id: int, status: str, remark: str, actor=None):
    _eng_or_403(eng_id, actor)
    if status not in ("resolved", "accepted", "rejected"):
        raise ValueError("Status must be resolved, accepted or rejected")
    if len((remark or "").strip()) < 5:
        raise ValueError("Give a remark")
    f = db.q1("SELECT * FROM finding WHERE id=? AND eng_id=?", (finding_id, eng_id))
    if not f:
        raise ValueError("No such finding")
    now = _now()
    with db.tx():
        db.x("UPDATE finding SET status=?, remark=?, updated=? WHERE id=?", (status, remark.strip(), now, finding_id))
        db.x("INSERT INTO precedent(code, status, remark, uses, updated) VALUES (?,?,?,1,?) "
             "ON CONFLICT(code, status, remark) DO UPDATE SET uses=uses+1, updated=excluded.updated", (f["code"], status, remark.strip(), now))
        db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) VALUES (?,?,?,?,?,?,?,?,?,?)",
             (eng_id, "finding", finding_id, "status", f["status"], status, actor, None, remark.strip(), now))
    return {"ok": True}


@tool("closing.proposals", "read", "Entries the closing agent proposes, with their working")
def closing_proposals(eng_id: int, actor=None):
    _eng_or_403(eng_id, actor)
    rows = db.q("SELECT id, kind, narration, amount, status, payload FROM adjustment WHERE eng_id=? ORDER BY id", (eng_id,))
    for r in rows:
        r["payload"] = json.loads(r["payload"]) if r["payload"] else None
    return {"proposals": rows, "frozen": is_frozen(eng_id)}


@tool("closing.post", "write", "Post one proposed depreciation entry to the trial balance")
def closing_post(eng_id: int, proposal_id: int, accdep_ledger_id: int = None, actor=None):
    e = _eng_or_403(eng_id, actor)
    p = db.q1("SELECT * FROM adjustment WHERE id=? AND eng_id=? AND status='proposed'", (proposal_id, eng_id))
    if not p:
        raise ValueError("No such open proposal")
    if p["kind"] == fixedassets.TIE_KIND:
        raise ValueError("This is a fixed asset tie entry: a different person approves it with fa.approve_tb_entry")
    pl = json.loads(p["payload"])
    acc = accdep_ledger_id or pl.get("accdep_ledger_id")
    if not acc:
        raise ValueError("Choose the accumulated depreciation ledger")
    _, _, tot, _, _, _ = fixedassets.compute_all(eng_id, e["fy"])
    if abs(float(tot[pl["kind"]]["dep"]) - p["amount"]) > 0.005:
        raise ValueError("The register changed since this was proposed; run the closing agent again")
    r = fixedassets.post_depreciation(eng_id, pl["dep_ledger"], acc, pl["kind"], actor=actor)
    db.x("UPDATE adjustment SET status='posted' WHERE id=?", (proposal_id,))
    return r


@tool("closing.reject", "write", "Reject one proposed entry")
def closing_reject(eng_id: int, proposal_id: int, reason: str, actor=None):
    _eng_or_403(eng_id, actor)
    if len((reason or "").strip()) < 5:
        raise ValueError("Give the reason")
    db.x("UPDATE adjustment SET status='rejected' WHERE id=? AND eng_id=? AND status='proposed'", (proposal_id, eng_id))
    return {"ok": True}


@tool("closing.freeze", "approve", "Freeze the adjusted trial balance")
def closing_freeze(eng_id: int, actor=None):
    e = _eng_or_403(eng_id, actor)
    if not _mapping_done(eng_id, e):
        raise ValueError("Every ledger must be confirmed before the trial balance is frozen")
    if db.q1("SELECT 1 x FROM adjustment WHERE eng_id=? AND status='proposed'", (eng_id,)):
        raise ValueError("Post or reject every proposed entry first")
    if not intake.balance_state(eng_id)["balanced"]:
        raise ValueError("The trial balance does not balance")
    _eset_put(eng_id, frozen=statements.stamp(eng_id), frozen_by=actor, frozen_at=_now())
    return {"ok": True}


@tool("closing.unfreeze", "approve", "Lift the freeze (also withdraws statement approval)")
def closing_unfreeze(eng_id: int, reason: str, actor=None):
    _eng_or_403(eng_id, actor)
    if len((reason or "").strip()) < 5:
        raise ValueError("Give the reason")
    _eset_put(eng_id, frozen=None, approved=None)
    return {"ok": True}


@tool("statements.approve", "approve", "Mark the generated statements approved (maker's draft, checker's approval)")
def statements_approve(eng_id: int, units: str = None, actor=None):
    _eng_or_403(eng_id, actor)
    ok, why = statements.fs_current(eng_id)
    if not ok:
        raise ValueError(why)
    if not is_frozen(eng_id):
        raise ValueError("The trial balance is not frozen")
    _eset_put(eng_id, approved=statements.stamp(eng_id), approved_fs=statements.fs_hash(eng_id), approved_by=actor, approved_at=_now())
    return {"ok": True}
