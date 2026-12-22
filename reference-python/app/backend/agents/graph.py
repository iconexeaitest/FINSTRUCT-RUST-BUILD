"""A small, inspectable graph runner (state machine), in the spirit of agent graphs (LangGraph / Google ADK
SequentialAgent): nodes are plain functions, edges are returned by the node, and every step is traced.

A node returns one of:
  ("next", node_name)            continue
  ("ask", [question, ...])       pause: the user must answer these facts; the run resumes from the start next time
  ("end", None)                  finish
Facts live in the 'fact' table (eng_id, key) with evidence text, so answers are reused and audited.

Agents 1-9 of PLAN.md are registered in agents/engagement.py; this module is the runner itself, carried forward from ARW.
"""
import datetime as _dt
import json

from .. import db



class Ctx:
    def __init__(self, eng_id, graph):
        self.eng_id = eng_id
        self.graph = graph
        self.state = {}
        self.trace = []
        self.findings = []
        self.pending = []
        self.facts = {r["key"]: {"value": json.loads(r["value"]), "evidence": r["evidence"], "actor": r["actor"]}
                      for r in db.q("SELECT * FROM fact WHERE eng_id=?", (eng_id,))}

    def fact(self, key):
        f = self.facts.get(key)
        return None if f is None else f["value"]

    def ask(self, q):
        """Soft question: the path continues; the answer refines the result on the next run."""
        if self.fact(q["key"]) is None and all(x["key"] != q["key"] for x in self.pending):
            self.pending.append(q)

    def log(self, node, msg):
        self.trace.append({"node": node, "msg": msg})

    def find(self, code, severity, title, detail, amount=None, period=None, law=(), proposal=None):
        self.findings.append({"code": code, "severity": severity, "title": title, "detail": detail, "amount": amount,
                              "period": period, "law_refs": list(law), "proposal": proposal})


def run(eng_id, name, nodes, entry, max_steps=200):
    ctx = Ctx(eng_id, name)
    cur, steps, pending = entry, 0, []
    while cur and steps < max_steps:
        steps += 1
        kind, arg = nodes[cur](ctx)
        if kind == "next":
            ctx.log(cur, f"-> {arg}")
            cur = arg
        elif kind == "ask":
            pending = [q for q in arg if ctx.fact(q["key"]) is None]
            if pending:
                ctx.log(cur, "needs input: " + ", ".join(q["key"] for q in pending))
                break
            cur = None
        else:
            ctx.log(cur, "end")
            cur = None
    pending = pending + [q for q in ctx.pending if all(q["key"] != x["key"] for x in pending)]
    status = "needs_input" if pending else "done"
    now = _dt.datetime.now().isoformat(timespec="seconds")
    prev = {(r["code"], r["title"]): (r["status"], r["remark"], r["detail"])
            for r in db.q("SELECT code, title, status, remark, detail FROM finding WHERE eng_id=? AND source=?", (eng_id, name))}
    db.x("DELETE FROM finding WHERE eng_id=? AND source=?", (eng_id, name))
    for f in ctx.findings:  # how the office settled this kind of finding before (any client): offered, never applied
        pre = db.q("SELECT status, remark, uses FROM precedent WHERE code=? ORDER BY uses DESC, updated DESC LIMIT 3", (f["code"],))
        if pre:
            f["proposal"] = {**(f["proposal"] or {}), "precedents": pre}
        st, rm, old_detail = prev.get((f["code"], f["title"]), ("open", None, None))
        if st != "open" and old_detail != f["detail"]:   # the facts behind it changed: a settled finding is reopened
            st, rm = "open", None
        db.x("INSERT INTO finding(eng_id, source, code, severity, title, detail, amount, law_refs, proposal, status, remark, updated) "
             "VALUES (?,?,?,?,?,?,?,?,?,?,?,?)",
             (eng_id, name, f["code"], f["severity"], f["title"], f["detail"], f["amount"], json.dumps(f["law_refs"]),
              json.dumps(f["proposal"]) if f["proposal"] is not None else None, st, rm, now))
    ctx.state["_pending"] = [q["key"] for q in pending]
    rid = db.x("INSERT INTO agent_run(eng_id, graph, status, state, trace, started, finished) VALUES (?,?,?,?,?,?,?)",
               (eng_id, name, status, json.dumps(ctx.state, default=str)[:200000], json.dumps(ctx.trace), now, now))
    return {"run_id": rid, "graph": name, "status": status, "questions": pending, "findings": ctx.findings, "trace": ctx.trace,
            "state": ctx.state}


def set_fact(eng_id, key, value, evidence="", actor="user"):
    db.x("INSERT OR REPLACE INTO fact(eng_id, key, value, evidence, actor, updated) VALUES (?,?,?,?,?,?)",
         (eng_id, key, json.dumps(value), evidence, actor, _dt.datetime.now().isoformat(timespec="seconds")))
