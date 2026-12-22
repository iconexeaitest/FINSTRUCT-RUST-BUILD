"""Mapping engine (PLAN.md agent #2, "propose" half only - confirming is a human-only write tool in mapping.py).

Proposal order for each ledger, restricted to the engagement's own format:
  1. client_last_year      - this client's confirmed mapping from an EARLIER financial year in the same format.
                              The code is one of this tool's own master codes and is used directly. Only when the
                              prior mapping is marked source='legacy_v1' (carried from FinStruct 1.0) is the S1
                              legacy-code crosswalk applied: "map" carries the target, "manual_review" stops with
                              no code at all and is sent to the user.
  2. office_learned         - the same ledger text has been confirmed, for the same format, by at least
                              `mapping_office_promote_min_clients` distinct clients (default 3, an
                              office_setting). Loaded once per run into a dict.
  3. exact                  - the ledger text equals a master line's sub_heading (or its heading, when that
                              heading has a single line). A heading with several sub-lines (ageing, MSME) is
                              proposed as the heading only: no code, the user picks the sub-line.
  4. fuzzy                  - difflib ratio against the format's heading/sub_heading text, reduced when the
                              direction words (to/from, receivable/payable, paid/received) point the other way or
                              no content word is shared; accepted only at/above FUZZY_FLOOR.
  5. none                   - no proposal; the user must pick one.
Every proposal with a code is then checked against the ledger's balance (Dr/Cr) and the line's normal_balance and
against direction words in the ledger text. A conflict adds a `warning` and caps the confidence below any bulk
confirm threshold (WARNED_CAP). Rule 2 of PLAN.md: this module only proposes; nothing here writes a confirmed
mapping.
"""
import difflib
import json
import re
from collections import defaultdict
from pathlib import Path

from . import db, masters_loader, settings

FUZZY_FLOOR = 0.72  # an engineering acceptance floor for the fuzzy tier, not a statutory figure
WARNED_CAP = 0.49   # below the lowest bulk-confirm threshold mapping.confirm_all_above accepts (0.5)
DIRECTION_PENALTY = 0.25
CONTENT_PENALTY = 0.2
LEGACY_SOURCE = "legacy_v1"
CROSSWALK_PATH = Path(__file__).resolve().parents[2] / "plan" / "evidence" / "S1-legacy-code-crosswalk.json"
_crosswalk_cache = None

_STOP = {"for", "of", "the", "and", "to", "from", "on", "in", "a", "an", "by", "with", "at", "as", "or"}
_GENERIC = {"provision", "provisions", "other", "others", "account", "accounts", "ac", "total", "net", "reserve"}
_DR_CUES = (re.compile(r"\b(advances?|loans?|deposits?|dues?)\s+to\b"), re.compile(r"\breceivables?\b"),
            re.compile(r"\bpaid\b"), re.compile(r"\bprepaid\b"))
_CR_CUES = (re.compile(r"\b(advances?|loans?|deposits?|dues?)\s+from\b"), re.compile(r"\bpayables?\b"),
            re.compile(r"\breceived\b"))


def _norm(s):
    s = (s or "").strip().lower()
    s = re.sub(r"[^\w\s]", " ", s)
    return re.sub(r"\s+", " ", s).strip()


def ledger_identity(name, group):
    """Stable identity of a ledger within an engagement: normalised name + normalised group."""
    return f"{_norm(name)}|{_norm(group)}"


def load_crosswalk():
    global _crosswalk_cache
    if _crosswalk_cache is None:
        with open(CROSSWALK_PATH, encoding="utf-8") as f:
            _crosswalk_cache = json.load(f)
    return _crosswalk_cache


def _tokens(text):
    return [t for t in _norm(text).split() if t not in _STOP]


def _stem(t):
    return t[:-2] if t.endswith("es") and len(t) > 4 else (t[:-1] if t.endswith("s") and len(t) > 3 else t)


def _shares_content_word(a_tokens, b_tokens):
    a = {_stem(t) for t in a_tokens if t not in _GENERIC}
    b = {_stem(t) for t in b_tokens if t not in _GENERIC}
    if not a or not b:
        return True  # nothing to compare on: do not penalise
    for x in a:
        for y in b:
            if x == y or (min(len(x), len(y)) >= 3 and (x.startswith(y) or y.startswith(x))):
                return True
    return False


def text_direction(key):
    """'DR' / 'CR' when direction words in a normalised ledger text point one way, else None."""
    dr = any(p.search(key) for p in _DR_CUES)
    cr = any(p.search(key) for p in _CR_CUES)
    if dr and not cr:
        return "DR"
    if cr and not dr:
        return "CR"
    return None


class _Index:
    def __init__(self, lines):
        lines = [ln for ln in lines if ln.get("statement") not in ("RP", "SOCE")]     # statement-only lines are never proposed
        self.entries = []
        self.by_code = {}
        self.sub_count = defaultdict(list)
        self.head_count = defaultdict(list)
        for ln in lines:
            e = {"code": ln["code"], "heading": ln["heading"], "sub": ln["sub_heading"], "nh": _norm(ln["heading"]),
                 "ns": _norm(ln["sub_heading"]), "nb": ln.get("normal_balance"),
                 "tok_h": _tokens(ln["heading"]), "tok_s": _tokens(ln["sub_heading"])}
            self.entries.append(e)
            self.by_code[e["code"]] = e
            self.sub_count[e["ns"]].append(e)
            self.head_count[e["nh"]].append(e)


class Context:
    """Everything a proposal run needs, loaded once: this client's earlier confirmed mappings and the office's
    learned mappings. Built per run, never per ledger."""

    def __init__(self, client_id, eng_id, fmt, lines):
        self.fmt = fmt
        self.index = _Index(lines)
        self.codes = set(self.index.by_code)
        self.prior = {}
        self.learned = {}
        eng = db.q1("SELECT fy FROM engagement WHERE id=?", (eng_id,))
        if eng:
            self._load_prior(client_id, eng_id, eng["fy"])
        self._load_learned()

    def _load_prior(self, client_id, eng_id, fy):
        engs = db.q("SELECT id, entity_type, division FROM engagement WHERE client_id=? AND id<>? AND fy<? "
                    "ORDER BY fy DESC", (client_id, eng_id, fy))
        for pe in engs:
            try:
                if masters_loader.format_for_engagement(pe["entity_type"], pe["division"]) != self.fmt:
                    continue
            except ValueError:
                continue
            rows = db.q("SELECT t.ledger_name AS n, m.code AS code, m.source AS source FROM mapping m "
                        "JOIN tb_line t ON t.id=m.tb_line_id WHERE t.eng_id=? AND m.status='confirmed' "
                        "AND m.code IS NOT NULL", (pe["id"],))
            for r in rows:
                self.prior.setdefault(_norm(r["n"]), (r["code"], r["source"] == LEGACY_SOURCE))

    def _load_learned(self):
        min_clients = settings.office_get("mapping_office_promote_min_clients", 3)
        rows = db.q("SELECT m.code AS code, e.client_id AS client_id, e.entity_type AS entity_type, "
                    "e.division AS division, t.ledger_name AS ledger_name "
                    "FROM mapping m JOIN tb_line t ON t.id=m.tb_line_id JOIN engagement e ON e.id=t.eng_id "
                    "WHERE m.status='confirmed' AND m.code IS NOT NULL AND COALESCE(m.source,'') != 'model'")
        fmt_ok = {}
        tally = defaultdict(lambda: defaultdict(set))
        for r in rows:
            k = (r["entity_type"], r["division"])
            if k not in fmt_ok:
                try:
                    fmt_ok[k] = masters_loader.format_for_engagement(*k) == self.fmt
                except ValueError:
                    fmt_ok[k] = False
            if fmt_ok[k]:
                tally[_norm(r["ledger_name"])][r["code"]].add(r["client_id"])
        for key, by_code in tally.items():
            best_code, best_n = None, 0
            for code, clients in by_code.items():
                if len(clients) > best_n:
                    best_code, best_n = code, len(clients)
            if best_n >= min_clients:
                self.learned[key] = best_code


def _last_year(ctx, key):
    hit = ctx.prior.get(key)
    if not hit:
        return None
    code, legacy = hit
    if legacy:
        entry = load_crosswalk().get("formats", {}).get(ctx.fmt, {}).get(code)
        if entry is None:
            return None
        if entry["action"] == "manual_review":
            return {"code": None, "source": "manual_review", "confidence": 0.0}
        if entry["target"] in ctx.codes:
            return {"code": entry["target"], "source": "client_last_year_crosswalk", "confidence": 0.95}
        return None
    if code in ctx.codes:
        return {"code": code, "source": "client_last_year", "confidence": 1.0}
    return None


def _heading_only(entry_list, confidence):
    n = len(entry_list)
    return {"code": None, "source": "heading_only", "confidence": min(confidence, WARNED_CAP),
            "note": f"'{entry_list[0]['heading']}' has {n} sub-lines; choose the sub-line yourself"}


def _exact(idx, key):
    subs = idx.sub_count.get(key, [])
    if len(subs) == 1:
        return {"code": subs[0]["code"], "source": "exact", "confidence": 1.0}
    if len(subs) > 1:
        heads = ", ".join(sorted({e["heading"] for e in subs})[:5])
        return {"code": None, "source": "ambiguous", "confidence": 0.0,
                "note": f"{len(subs)} master lines are called '{subs[0]['sub']}' (under {heads}); choose one"}
    heads = idx.head_count.get(key, [])
    if len(heads) == 1:
        return {"code": heads[0]["code"], "source": "exact", "confidence": 1.0}
    if len(heads) > 1:
        return _heading_only(heads, 1.0)
    return None


def _fuzzy(idx, key):
    want = text_direction(key)
    ktok = _tokens(key)
    best, best_score, best_is_heading = None, 0.0, False
    for e in idx.entries:
        for ntext, toks, is_head in ((e["ns"], e["tok_s"], False), (e["nh"], e["tok_h"], True)):
            m = difflib.SequenceMatcher(None, key, ntext)
            if m.real_quick_ratio() < FUZZY_FLOOR or m.quick_ratio() < FUZZY_FLOOR:
                continue
            score = m.ratio()
            if score < FUZZY_FLOOR:
                continue
            if want and e["nb"] and e["nb"] != want:
                score -= DIRECTION_PENALTY
            if not _shares_content_word(ktok, toks):
                score -= CONTENT_PENALTY
            if score > best_score:
                best, best_score, best_is_heading = e, score, is_head
    if best is None or best_score < FUZZY_FLOOR:
        return None
    if best_is_heading and len(idx.head_count[best["nh"]]) > 1:
        return _heading_only(idx.head_count[best["nh"]], round(best_score, 2))
    return {"code": best["code"], "source": "fuzzy", "confidence": round(best_score, 2)}


def warnings_for(idx, code, amount, key):
    """Visible warnings for a ledger mapped to `code`: balance direction and direction words. [] when fine."""
    entry = idx.by_code.get(code) if idx else None
    if not entry or not entry["nb"]:
        return []
    word = {"DR": "debit", "CR": "credit"}
    out = []
    if amount is not None and amount != 0:
        bal = "DR" if amount > 0 else "CR"
        if bal != entry["nb"]:
            out.append(f"Ledger has a {word[bal]} balance but {code} is a {word[entry['nb']]} line")
    want = text_direction(key)
    if want and want != entry["nb"]:
        out.append(f"The ledger name reads as a {word[want]} item but {code} is a {word[entry['nb']]} line")
    return out


def propose_one(client_id, eng_id, fmt, ledger_name, lines, amount=None, ctx=None):
    ctx = ctx or Context(client_id, eng_id, fmt, lines)
    key = _norm(ledger_name)

    p = _last_year(ctx, key)
    if p is None and key in ctx.learned:
        p = {"code": ctx.learned[key], "source": "office_learned", "confidence": 0.9}
    if p is None:
        p = _exact(ctx.index, key)
    if p is None:
        p = _fuzzy(ctx.index, key)
    if p is None:
        p = {"code": None, "source": "none", "confidence": 0.0}

    if p["code"]:
        w = warnings_for(ctx.index, p["code"], amount, key)
        if w:
            p["warning"] = "; ".join(w)
            p["confidence"] = min(p["confidence"], WARNED_CAP)
    return p


def propose_for_engagement(eng_id):
    e = db.q1("SELECT * FROM engagement WHERE id=?", (eng_id,))
    if not e:
        raise ValueError("No such engagement")
    fmt = masters_loader.format_for_engagement(e["entity_type"], e["division"])
    lines = masters_loader.master_lines(fmt)
    ctx = Context(e["client_id"], eng_id, fmt, lines)
    tb_rows = db.q("SELECT * FROM tb_line WHERE eng_id=?", (eng_id,))
    existing = {m["tb_line_id"]: m for m in db.q("SELECT * FROM mapping WHERE eng_id=?", (eng_id,))}
    n = 0
    with db.tx():
        for t in tb_rows:
            ex = existing.get(t["id"])
            if ex and ex["status"] == "confirmed":
                continue
            if ex and ex["source"] == "tb_file":      # the code came with the file the user supplied: keep it for them to confirm
                continue
            p = propose_one(e["client_id"], eng_id, fmt, t["ledger_name"], lines, amount=t["final_closing"], ctx=ctx)
            ident = ledger_identity(t["ledger_name"], t["group_name"])
            if ex:
                db.x("UPDATE mapping SET code=?, source=?, confidence=?, note=?, ledger_key=? WHERE id=?",
                     (p["code"], p["source"], p["confidence"], p.get("note"), ident, ex["id"]))
            else:
                db.x("INSERT INTO mapping(eng_id, tb_line_id, code, source, confidence, status, note, ledger_key) "
                     "VALUES (?,?,?,?,?,'proposed',?,?)",
                     (eng_id, t["id"], p["code"], p["source"], p["confidence"], p.get("note"), ident))
            n += 1
    return {"proposed": n, "format": fmt}
