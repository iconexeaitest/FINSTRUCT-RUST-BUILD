"""Language-model layer (S9). Off by default; the app is fully usable with it Off.

Rules (PLAN.md):
* Numbers are computed by code, never by a model. A model only proposes: mapping codes and wording. Its output reaches
  a statement or a report only after a person accepts it.
* Settings: provider Off / Claude API / Local (Ollama-compatible endpoint), and a per-engagement switch (default off).
* Masking when a remote model is on: party names, PAN, CIN, GSTIN, e-mail, phone, addresses and the firm's identifiers
  are replaced before anything leaves the machine. Ledger names and amounts are sent, with the part of a ledger name
  after a " - " separator (usually a party) masked unless the office turns that off. Every call is logged with the exact
  masked text that was sent.
* Checks: a returned mapping code must exist in the master and suit the balance side; drafted text is kept only if every
  number, section, rule and date in it is found in the source data, otherwise the template text is used.
* Claude is called through the official Anthropic SDK: claude-haiku-5-5 for mapping and extraction, claude-opus-5-5 for
  drafting and chat (office-changeable). Opus calls enable the server-side refusal fallback; a refusal is treated as "no
  answer" and the template text is used.
"""
import datetime as _dt
import hashlib
import json
import re
import urllib.error
import urllib.request

from . import applicability, db, mapping_engine, masters_loader, rules_loader, settings, statements, vault
from . import textsafe
from .agents import graph
from .harness import tool
from .intake import _eng_or_403

PROVIDERS = ("off", "claude", "local")
DEFAULTS = {"model_provider": "off", "model_mapping_model": "claude-haiku-5-5", "model_draft_model": "claude-opus-5-5",
            "model_local_url": "http://127.0.0.1:11434", "model_local_name": "", "model_mask_party_suffix": True,
            "model_mask_terms": []}
KEY_KIND = "anthropic_api_key"
MAP_CAP = 0.80                      # a model proposal never outranks the rule engine's confident ones
_TRANSPORT = None                   # tests inject fn(provider, model, system, user, max_tokens) -> str | None


def _now():
    return _dt.datetime.now().isoformat(timespec="seconds")


def cfg():
    c = {k: settings.office_get(k, v) for k, v in DEFAULTS.items()}
    if c["model_provider"] not in PROVIDERS:
        c["model_provider"] = "off"
    return c


def engagement_enabled(eng_id):
    r = db.q1("SELECT settings FROM engagement WHERE id=?", (eng_id,))
    return bool(json.loads((r or {}).get("settings") or "{}").get("model_enabled"))


# ------------------------------------------------------------------------------------------------- masking
CIN = re.compile(r"\b[LU]\d{5}[A-Z]{2}\d{4}[A-Z]{3}\d{6}\b", re.I)
GSTIN = re.compile(r"\b\d{2}\s?[A-Z]{5}\s?\d{4}\s?[A-Z][1-9A-Z]Z[0-9A-Z]\b", re.I)
PAN = re.compile(r"\b[A-Z]{5}\s?\d{4}\s?[A-Z]\b", re.I)
EMAIL = re.compile(r"[\w.+-]{1,64}@[\w-]{1,63}(?:\.[\w-]{1,63}){1,5}")
AADHAAR = re.compile(r"(?<!\d)\d{4}\s\d{4}\s\d{4}(?!\d)")
PHONE = re.compile(r"(?<!\d)(?:\+?91[\s-]?)?[6-9]\d{4}[\s-]?\d{5}(?!\d)")
LANDLINE = re.compile(r"(?<!\d)0\d{2,4}[\s-]\d{6,8}(?!\d)")
NAME_STOP = {"pvt", "ltd", "llp", "the", "and", "co", "inc", "limited", "private", "company", "india", "corp", "of", "for", "mr", "mrs", "ms", "dr", "ca", "cs"}
MAX_PROMPT = 400_000

_VOCAB = None
EXTRA_VOCAB = set("""a c ac account accounts bank cash loan loans tds gst igst cgst sgst pf esi tax interest salary salaries wages rent stock capital reserve
reserves drawings provision provisions advance advances deposit deposits expenses expense income sales purchase purchases depreciation insurance audit fees commission
discount freight telephone electricity repairs printing stationery travelling conveyance bonus gratuity director directors remuneration debtors creditors sundry
suspense prepaid outstanding payable receivable receivables payables cc od fd fixed current term unsecured secured from to on in of and the for by with dr cr less add
net gross total other others misc miscellaneous pvt ltd limited private llp co software hardware vehicle vehicles furniture fittings building buildings land plant
machinery equipment office staff welfare postage courier travel legal professional charges charge fee tax taxes duty cess royalty dividend share shares""".split())


def _vocab():
    global _VOCAB
    if _VOCAB is None:
        words = set(EXTRA_VOCAB)
        for fmt in masters_loader.FORMATS:
            for ln in masters_loader.master_lines(fmt):
                for part in (ln.get("group"), ln.get("heading"), ln.get("sub_heading")):
                    words |= set(re.findall(r"[a-z0-9]+", (part or "").lower()))
        _VOCAB = words
    return _VOCAB


def _term_patterns(term):
    """Whole-term pattern (case, spacing and punctuation tolerant, "and" = "&") and a pattern per distinctive word."""
    toks = [t for t in re.split(r"[\W_]+", str(term)) if t]
    if not toks:
        return []
    tp = lambda t: r"(?:and|&)" if t.lower() == "and" else re.escape(t)  # noqa: E731
    pats = [r"(?<!\w)" + r"[\W_]+".join(tp(t) for t in toks) + r"(?!\w)"]
    pats += [r"(?<!\w)" + re.escape(t) + r"(?!\w)" for t in toks if len(t) >= 3 and t.lower() not in NAME_STOP and not t.isdigit()]
    return pats


def _terms(eng_id, c):
    out = []
    e = db.q1("SELECT client_id FROM engagement WHERE id=?", (eng_id,)) if eng_id else None
    if e:
        out.append((db.q1("SELECT name FROM client WHERE id=?", (e["client_id"],))["name"], "[CLIENT]"))
        f = applicability.get_facts(eng_id)
        for k, lab in (("firm_name", "[FIRM]"), ("partner_name", "[PERSON]"), ("directors_names", "[PERSON]"), ("registered_office", "[ADDRESS]"),
                       ("place", "[PLACE]"), ("cin", "[CIN]"), ("udin", "[UDIN]"), ("membership_no", "[MEMBERSHIP]"), ("firm_frn", "[FRN]"),
                       ("agm_venue", "[ADDRESS]")):
            if k in f and str(f[k]["value"]).strip():
                for part in re.split(r"[\n;,]", str(f[k]["value"])) if k in ("directors_names", "registered_office") else [str(f[k]["value"])]:
                    if part.strip():
                        out.append((part.strip(), lab))
    out += [(t, "[MASKED]") for t in c["model_mask_terms"] if str(t).strip()]
    return out


def mask(text, eng_id=None, c=None):
    c = c or cfg()
    t = str(text)[:MAX_PROMPT]
    pats = []
    for term, lab in _terms(eng_id, c):
        for p in _term_patterns(term):
            pats.append((p, lab))
    for p, lab in sorted(pats, key=lambda x: -len(x[0])):
        t = re.sub(p, lab, t, flags=re.I)
    for rx, lab in ((CIN, "[CIN]"), (GSTIN, "[GSTIN]"), (PAN, "[PAN]"), (EMAIL, "[EMAIL]"), (AADHAAR, "[ID]"), (PHONE, "[PHONE]"), (LANDLINE, "[PHONE]")):
        t = rx.sub(lab, t)
    return t


def mask_ledger(name, c=None):
    """Keep only words an accountant's chart uses (the master's own words and common account words); every other word, which is
    where a party's name lives, becomes [PARTY]. Long digit strings (account numbers) become [NUM]."""
    c = c or cfg()
    if not c["model_mask_party_suffix"]:
        return name
    vocab, out = _vocab(), []
    for tok in re.findall(r"\w+|\W+", str(name)):
        if re.fullmatch(r"\w+", tok):
            if tok.lower() in vocab or (tok.isdigit() and len(tok) < 4):
                out.append(tok)
            else:
                lab = "[NUM]" if tok.isdigit() else "[PARTY]"
                if out and out[-1] == lab:
                    continue
                if len(out) >= 2 and out[-2] == lab and not out[-1].strip(" -&.,/()'") :
                    out.pop()
                    continue
                out.append(lab)
        else:
            out.append(tok)
    return re.sub(r"\s+", " ", "".join(out)).strip()


def _check_local_url(url):
    """The local endpoint must be on this computer or the office network: loopback or private addresses only."""
    import ipaddress
    import socket
    from urllib.parse import urlparse
    u = urlparse(str(url))
    if u.scheme not in ("http", "https") or not u.hostname:
        raise ValueError("The local endpoint must be an http:// or https:// address")
    try:
        ips = [ipaddress.ip_address(u.hostname)]
    except ValueError:
        try:
            ips = [ipaddress.ip_address(a[4][0]) for a in socket.getaddrinfo(u.hostname, None)]
        except OSError:
            raise ValueError("That host name cannot be found") from None
    for ip in ips:
        if ip.is_link_local or ip.is_multicast or ip.is_unspecified or not (ip.is_loopback or ip.is_private):
            raise ValueError("The local endpoint must be on this computer or your office network (loopback or private address); "
                             "use the Claude provider, which masks the data, for anything on the internet")
    return str(url)


# ------------------------------------------------------------------------------------------------- providers
def _claude(model, system, user, max_tokens):
    import anthropic
    key = vault.get(0, KEY_KIND)
    if not key:
        raise RuntimeError("no_key")
    client = anthropic.Anthropic(api_key=key, max_retries=2, timeout=90.0)
    kw = dict(model=model, max_tokens=max_tokens, system=system, messages=[{"role": "user", "content": user}],
              output_config={"effort": "low"})
    if model == "claude-opus-5-5":      # opt in to the server-side refusal fallback (documented default for this model)
        resp = client.beta.messages.create(betas=["server-side-fallback-2026-07-01"], fallbacks="default", **kw)
    else:
        resp = client.messages.create(**kw)
    if resp.stop_reason in ("refusal", "max_tokens"):     # a refusal or a cut-off reply is not an answer
        return None
    return "".join(b.text for b in resp.content if b.type == "text")


def _local(model, system, user, max_tokens, url):
    _check_local_url(url)
    body = json.dumps({"model": model, "stream": False, "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}]}).encode()
    req = urllib.request.Request(url.rstrip("/") + "/api/chat", data=body, headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=120) as r:      # a local, office-run endpoint
        return json.loads(r.read())["message"]["content"]


def _provider_call(c, model, system, user, max_tokens):
    if _TRANSPORT is not None:
        return _TRANSPORT(c["model_provider"], model, system, user, max_tokens)
    if c["model_provider"] == "claude":
        return _claude(model, system, user, max_tokens)
    return _local(c["model_local_name"] or model, system, user, max_tokens, c["model_local_url"])


def ask(eng_id, task, system, user, model, actor, max_tokens=8000, require_engagement=True):
    """One logged model call. Returns (text | None, info). Never raises: any failure is a logged None."""
    c = cfg()
    if c["model_provider"] == "off":
        return None, {"reason": "The language model is Off (Settings)"}
    if require_engagement and not engagement_enabled(eng_id):
        return None, {"reason": "The language model is not switched on for this engagement"}
    if len(system) + len(user) > MAX_PROMPT:
        return None, {"reason": "The request is too long to send"}
    remote = c["model_provider"] == "claude"
    s, u = (mask(system, eng_id, c), mask(user, eng_id, c)) if remote else (system, user)
    outcome, text, err = "ok", None, None
    try:
        text = _provider_call(c, model, s, u, max_tokens)
        if text is None:
            outcome = "refused"
    except Exception as ex:  # noqa: BLE001 - a model failure must never break the app; only the class name is logged
        outcome, err = "error", type(ex).__name__
    db.x("INSERT INTO model_call(eng_id, ts, actor, provider, model, task, masked, sent, in_chars, out_chars, outcome, note) VALUES (?,?,?,?,?,?,?,?,?,?,?,?)",
         (eng_id, _now(), actor, c["model_provider"], model, task, 1 if remote else 0, f"{s}\n---\n{u}", len(s) + len(u), len(text or ""), outcome, err))
    return text, {"reason": None if text else (err or outcome), "provider": c["model_provider"], "model": model}


# ------------------------------------------------------------------------------------------------- grounding
MONTHS = {m: i for i, m in enumerate(["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"], 1)}
DATE_RES = [
    (re.compile(r"(?i)(?<!\d)(\d{1,2})(?:st|nd|rd|th)?[\s,/.-]+([a-z]{3,9})\.?,?[\s,/.-]+(\d{4})(?!\d)"), "dmy"),
    (re.compile(r"(?i)\b([a-z]{3,9})\.?\s+(\d{1,2})(?:st|nd|rd|th)?,?\s+(\d{4})(?!\d)"), "mdy"),
    (re.compile(r"(?<!\d)(\d{4})-(\d{2})-(\d{2})(?!\d)"), "iso"),
    (re.compile(r"(?<!\d)(\d{1,2})[/.-](\d{1,2})[/.-](\d{4})(?!\d)"), "num"),
]
UNIT = {"lakh": 1e5, "lakhs": 1e5, "lac": 1e5, "lacs": 1e5, "crore": 1e7, "crores": 1e7, "cr": 1e7, "million": 1e6, "thousand": 1e3, "billion": 1e9}
UNIT_NUM = re.compile(r"(?i)(\d[\d,]*(?:\.\d+)?)\s*(lakhs?|lacs?|crores?|cr|million|thousand|billion)\b")
WORD_MAGNITUDE = re.compile(r"(?i)\b(?:hundred|thousand|lakhs?|lacs?|crores?|million|billion)\b")
SEC = re.compile(r"(?i)\b(?:sections?|sec\.?|s\.)\s*\d+[A-Za-z]*(?:\s*\(\s*\w+\s*\))*")
RULE = re.compile(r"(?i)\brules?\s*\d+[A-Za-z]*(?:\s*\(\s*\w+\s*\))*")
NUM = re.compile(r"\d[\d,]*(?:\.\d+)?")


def _dates(text):
    """(set of ISO dates found, text with the date spans blanked)"""
    found = set()
    for rx, kind in DATE_RES:
        def sub(m, kind=kind):
            g = m.groups()
            try:
                if kind == "dmy":
                    d, mo, y = int(g[0]), MONTHS.get(g[1][:3].lower()), int(g[2])
                elif kind == "mdy":
                    mo, d, y = MONTHS.get(g[0][:3].lower()), int(g[1]), int(g[2])
                elif kind == "iso":
                    y, mo, d = int(g[0]), int(g[1]), int(g[2])
                else:
                    d, mo, y = int(g[0]), int(g[1]), int(g[2])
                if mo and 1 <= d <= 31 and 1 <= mo <= 12:
                    found.add(f"{y:04d}-{mo:02d}-{d:02d}")
                    return " "
            except (TypeError, ValueError):
                pass
            return m.group(0)
        text = rx.sub(sub, text)
    return found, text


def _values(text):
    out = set()
    for m in NUM.findall(text):
        try:
            out.add(round(float(m.replace(",", "")), 2))
        except ValueError:
            pass
    return out


def grounded(text, corpus):
    """Every date, section, rule and number in `text` must be in `corpus`; amounts are compared by value, so 6,80,000.00 equals
    680000 and 6.8 lakh equals 680000; an amount written in words is never accepted. One-digit whole numbers are ignored."""
    bad = []
    cd, corpus_nd = _dates(corpus)
    td, text_nd = _dates(text)
    for d in sorted(td - cd):
        bad.append(d)
    cnorm = re.sub(r"\s+", "", corpus.lower())
    for rx in (SEC, RULE):
        for m in rx.findall(text):
            if re.sub(r"\s+", "", m.lower()) not in cnorm:
                bad.append(m.strip())
    text_nd = SEC.sub(" ", RULE.sub(" ", text_nd))
    cvals = _values(corpus_nd) | _values(corpus)
    seen_spans = []
    for m in UNIT_NUM.finditer(text_nd):
        raw = float(m.group(1).replace(",", ""))
        v = raw * UNIT[m.group(2).lower()]
        if not (round(raw, 2) in cvals or any(abs(c - v) <= 0.005 * max(abs(v), 1.0) for c in cvals)):
            bad.append(m.group(0))
        seen_spans.append(m.span())
    for m in WORD_MAGNITUDE.finditer(text_nd):
        if not any(a <= m.start() < b for a, b in seen_spans):
            bad.append("amount in words: " + m.group(0))
    for m in NUM.finditer(text_nd):
        if any(a <= m.start() < b for a, b in seen_spans):
            continue
        s = m.group(0).rstrip(".,")
        v = float(s.replace(",", "") or 0)
        if v == int(v) and 0 <= v <= 9 and "." not in s:
            continue
        if round(v, 2) not in cvals:
            bad.append(s)
    return {"ok": not bad, "ungrounded": sorted(set(bad))}


# ------------------------------------------------------------------------------------------------- settings tools
@tool("model.configure", "admin", "Set the language-model provider, models and masking (administrator)")
def configure(provider: str, local_url: str = None, local_name: str = None, mapping_model: str = None, draft_model: str = None,
              mask_party_suffix: bool = None, mask_terms: list = None, actor=None):
    if provider not in PROVIDERS:
        raise ValueError("Provider must be off, claude or local")
    if local_url is not None:
        _check_local_url(local_url)
    settings.office_set("model_provider", provider)
    for k, v in (("model_local_url", local_url), ("model_local_name", local_name), ("model_mapping_model", mapping_model),
                 ("model_draft_model", draft_model), ("model_mask_party_suffix", mask_party_suffix), ("model_mask_terms", mask_terms)):
        if v is not None:
            settings.office_set(k, v)
    return {"ok": True}


@tool("model.set_key", "admin", "Store the Claude API key encrypted on this computer (administrator)")
def set_key(api_key: str, actor=None):
    k = (api_key or "").strip()
    if not k:
        vault.delete(0, KEY_KIND)
        return {"ok": True, "cleared": True}
    if len(k) < 20 or " " in k:
        raise ValueError("That does not look like an API key")
    vault.put(0, KEY_KIND, k)
    return {"ok": True}


@tool("model.status", "read", "Provider, models and the engagement switch (never the key)")
def status(eng_id: int = None, actor=None):
    c = cfg()
    out = {"provider": c["model_provider"], "mapping_model": c["model_mapping_model"], "draft_model": c["model_draft_model"],
           "local_url": c["model_local_url"], "local_name": c["model_local_name"], "mask_party_suffix": c["model_mask_party_suffix"],
           "mask_terms": c["model_mask_terms"], "has_key": vault.has(0, KEY_KIND)}
    if eng_id:
        _eng_or_403(eng_id, actor)
        out["engagement_enabled"] = engagement_enabled(eng_id)
    return out


@tool("model.enable", "write", "Switch the language model on or off for this engagement")
def enable(eng_id: int, enabled: bool, actor=None):
    _eng_or_403(eng_id, actor)
    r = db.q1("SELECT settings FROM engagement WHERE id=?", (eng_id,))
    s = json.loads(r["settings"] or "{}")
    s["model_enabled"] = bool(enabled)
    db.x("UPDATE engagement SET settings=? WHERE id=?", (json.dumps(s), eng_id))
    db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) VALUES (?,?,?,?,?,?,?,?,?,?)",
         (eng_id, "engagement", eng_id, "model_enabled", None, str(bool(enabled)), actor, None, "language model switch", _now()))
    return {"ok": True}


@tool("model.test", "admin", "Send a harmless test message to the chosen provider (administrator)")
def test(actor=None):
    c = cfg()
    if c["model_provider"] == "off":
        return {"ok": False, "message": "The language model is Off"}
    text, info = ask(None, "test", "Reply with the single word OK.", "Say OK.", c["model_mapping_model"], actor, max_tokens=64, require_engagement=False)
    return {"ok": bool(text), "message": (text or info["reason"] or "")[:200]}


@tool("model.log", "read", "Recent model calls, with the masked text that was sent")
def log(eng_id: int, limit: int = 30, actor=None):
    _eng_or_403(eng_id, actor)
    return {"calls": db.q("SELECT id, ts, actor, provider, model, task, masked, in_chars, out_chars, outcome, note, sent FROM model_call "
                          "WHERE eng_id=? ORDER BY id DESC LIMIT ?", (eng_id, min(max(int(limit), 1), 200)))}


# ------------------------------------------------------------------------------------------------- task: mapping
def _json_obj(text):
    try:
        i, j = text.index("{"), text.rindex("}")
        return json.loads(text[i:j + 1])
    except (ValueError, json.JSONDecodeError):
        return None


def _map_prompt(lines, ledgers, c):
    cand = "\n".join(f"{ln['code']} | {ln['group']} > {ln['heading']} > {ln['sub_heading']} | {ln.get('normal_balance') or 'DR'}"
                     for ln in lines if ln["statement"] in ("BS", "PL", "OCI"))
    led = "\n".join(f"{i} | {mask_ledger(l['name'], c)} | {l['group']} | {'Dr' if l['amount'] > 0 else 'Cr'} {abs(l['amount']):,.2f}" for i, l in enumerate(ledgers))
    system = ("You map ledger names from an Indian company's trial balance to lines of the Companies Act Schedule III. Choose only a code from the "
              "candidate list. A debit balance suits DR lines and a credit balance suits CR lines. If unsure, give null. "
              'Answer with JSON only: {"mappings":[{"i":<ledger number>,"code":"<code or null>","confidence":<0 to 1>}]}')
    return system, f"Candidate lines (code | path | normal balance):\n{cand}\n\nLedgers (number | name | group | balance):\n{led}"


def _parse_map(text, ledgers, lines):
    """Returns ({index: (code, confidence)}, discarded) after the master and balance-side checks. Malformed output is discarded,
    never raised."""
    byc = {ln["code"]: ln for ln in lines if ln["statement"] in ("BS", "PL", "OCI")}
    obj = _json_obj(text or "")
    maps = obj.get("mappings") if isinstance(obj, dict) else None
    if not isinstance(maps, list):
        return {}, 1 if text else 0
    ok, bad = {}, 0
    for m in maps:
        if not isinstance(m, dict):
            bad += 1
            continue
        i, code = m.get("i"), m.get("code")
        if isinstance(i, bool) or not isinstance(i, int) or not (0 <= i < len(ledgers)):
            bad += 1
            continue
        if code is None:
            continue
        if not isinstance(code, str) or code not in byc:
            bad += 1
            continue
        try:
            conf = float(m.get("confidence", 0))
        except (TypeError, ValueError):
            bad += 1
            continue
        if conf != conf:
            conf = 0.0
        amount = ledgers[i]["amount"]
        if i in ok or (amount and (byc[code].get("normal_balance") or "DR") != ("DR" if amount > 0 else "CR")):
            bad += 1
            continue
        ok[i] = (code, max(0.0, min(conf, MAP_CAP)))
    return ok, bad


def _ledger_rows(eng_id, only_unconfirmed=True):
    rows = db.q("SELECT t.id, t.ledger_name, t.group_name, t.final_closing, m.code, m.source, m.confidence, m.status FROM tb_line t "
                "LEFT JOIN mapping m ON m.tb_line_id=t.id WHERE t.eng_id=? ORDER BY t.id", (eng_id,))
    return [{"id": r["id"], "name": r["ledger_name"], "group": r["group_name"] or "", "amount": r["final_closing"] or 0.0, "code": r["code"],
             "source": r["source"], "conf": r["confidence"] or 0.0, "status": r["status"]} for r in rows
            if not only_unconfirmed or r["status"] != "confirmed"]


@tool("model.map_ledgers", "write", "Ask the model to propose lines for ledgers the rules could not map confidently")
def map_ledgers(eng_id: int, actor=None):
    e = _eng_or_403(eng_id, actor)
    c = cfg()
    fmt = masters_loader.format_for_engagement(e["entity_type"], e["division"])
    lines = masters_loader.master_lines(fmt)
    if c["model_provider"] == "off":
        return {"asked": 0, "proposed": 0, "discarded": 0, "reason": "The language model is Off (Settings)"}
    if not engagement_enabled(eng_id):
        return {"asked": 0, "proposed": 0, "discarded": 0, "reason": "The language model is not switched on for this engagement"}
    hard = [l for l in _ledger_rows(eng_id) if (not l["code"] or l["conf"] < 0.85) and l["source"] != "user"]
    if not hard:
        return {"asked": 0, "proposed": 0, "discarded": 0, "reason": "Every unconfirmed ledger already has a confident proposal"}
    sysm, usr = _map_prompt(lines, hard, c)
    text, info = ask(eng_id, "map_ledgers", sysm, usr, c["model_mapping_model"], actor)
    if text is None:
        return {"asked": len(hard), "proposed": 0, "discarded": 0, "reason": info["reason"]}
    ok, bad = _parse_map(text, hard, lines)
    idx = mapping_engine._Index(lines)
    n = 0
    with db.tx():
        for i, (code, conf) in ok.items():
            l = hard[i]
            if l["code"] and l["conf"] >= conf:
                continue
            key = mapping_engine.ledger_identity(l["name"], l["group"])
            note = "Proposed by the language model: confirm or change"
            if db.q1("SELECT 1 x FROM mapping WHERE tb_line_id=?", (l["id"],)):
                db.x("UPDATE mapping SET code=?, source='model', confidence=?, status='proposed', note=?, ledger_key=? WHERE tb_line_id=? AND status!='confirmed'",
                     (code, conf, note, key, l["id"]))
            else:
                db.x("INSERT INTO mapping(eng_id, tb_line_id, code, source, confidence, status, note, ledger_key) VALUES (?,?,?,'model',?,'proposed',?,?)",
                     (eng_id, l["id"], code, conf, note, key))
            n += 1
    return {"asked": len(hard), "proposed": n, "discarded": bad, "reason": None}


@tool("model.eval_mapping", "write", "Measure the model against the mappings a person has already confirmed")
def eval_mapping(eng_id: int, actor=None):
    e = _eng_or_403(eng_id, actor)
    c = cfg()
    fmt = masters_loader.format_for_engagement(e["entity_type"], e["division"])
    lines = masters_loader.master_lines(fmt)
    truth = [l for l in _ledger_rows(eng_id, only_unconfirmed=False) if l["status"] == "confirmed" and l["code"] and l["source"] == "user"]
    if not truth:
        raise ValueError("No mappings confirmed one by one to measure against (bulk-confirmed proposals are not treated as truth)")
    ctx = mapping_engine.Context(e["client_id"], eng_id, fmt, lines)
    ctx.learned = {}                    # the engagement's own confirmations must not answer their own test
    base = {}
    for i, l in enumerate(truth):
        p = mapping_engine.propose_one(e["client_id"], eng_id, fmt, l["name"], lines, amount=l["amount"], ctx=ctx)
        base[i] = (p["code"], p["confidence"] or 0.0)
    hard = [i for i, (code, conf) in base.items() if not code or conf < 0.85]
    sysm, usr = _map_prompt(lines, [truth[i] for i in hard], c) if hard else ("", "")
    ok = {}
    if hard:
        text, info = ask(eng_id, "eval_mapping", sysm, usr, c["model_mapping_model"], actor)
        if text is None:
            return {"ok": False, "reason": info["reason"]}
        parsed, _ = _parse_map(text, [truth[i] for i in hard], lines)
        ok = {hard[j]: v for j, v in parsed.items()}
    hit = lambda code, i: code == truth[i]["code"]  # noqa: E731
    baseline = sum(1 for i, (code, _) in base.items() if hit(code, i))
    assisted = sum(1 for i, (code, conf) in base.items() if hit(ok[i][0] if (i in hard and i in ok) else code, i))
    n = len(truth)
    return {"ok": True, "ledgers": n, "hard_cases": len(hard), "baseline_correct": baseline, "assisted_correct": assisted,
            "baseline_accuracy": baseline / n, "assisted_accuracy": assisted / n, "not_worse": assisted >= baseline}


# ------------------------------------------------------------------------------------------------- task: drafting wording
SLOTS = {"state_of_affairs": "Board's report: state of the company's affairs",
         "emphasis_of_matter": "Auditor's report: emphasis of matter paragraphs (needs the auditor's rough points)",
         "key_audit_matters": "Auditor's report: key audit matters (needs the auditor's rough points)"}


def _highlights(eng_id):
    ok, why = statements.fs_current(eng_id)
    if not ok:
        raise ValueError(why)
    rows = {}
    for r in db.q("SELECT statement, label, amount, py_amount FROM fs_line WHERE eng_id=? AND statement='PL' AND label IN ('Total income','Profit before tax','Profit for the year')", (eng_id,)):
        rows[r["label"]] = r
    return rows


def _fmt(v):
    from .finish import inr
    return inr(v)


def _template(eng_id, slot, rough, e):
    fy_end = f"31 March {int(e['fy'][:4]) + 1}"
    if slot == "state_of_affairs":
        h = _highlights(eng_id)
        units = json.loads(db.q1("SELECT settings FROM engagement WHERE id=?", (eng_id,))["settings"] or "{}").get("units", "rupees")
        parts = []
        for lab, phrase in (("Total income", "total income of Rs. {a}"), ("Profit before tax", "profit before tax of Rs. {a}"), ("Profit for the year", "profit for the year of Rs. {a}")):
            r = h.get(lab)
            if r and r["amount"] is not None:
                s = phrase.format(a=_fmt(r["amount"]))
                if r["py_amount"] is not None:
                    s += f" (previous year Rs. {_fmt(r['py_amount'])})"
                parts.append(s)
        if not parts:
            raise ValueError("The statements have no income or profit lines to describe")
        return f"During the year ended {fy_end}, the Company reported " + ", ".join(parts) + f". Amounts are in {units}.", "\n".join(parts)
    if not (rough or "").strip():
        raise ValueError("Give the auditor's rough points for this paragraph")
    pts = [x.strip(" -*•") for x in rough.splitlines() if x.strip()]
    return "\n".join(pts), rough


def _corpus(eng_id, e, extra):
    f = " ".join(str(v["value"]) for v in applicability.get_facts(eng_id).values())
    stm = " ".join(f"{r['label']} {r['amount']} {r['py_amount']} {_fmt(r['amount'])}" for r in db.q("SELECT label, amount, py_amount FROM fs_line WHERE eng_id=?", (eng_id,)) if r["amount"] is not None)
    return f"{extra} {f} {stm} {e['fy']} 31 March {int(e['fy'][:4]) + 1} 31 March {int(e['fy'][:4])}"


@tool("model.draft", "write", "Draft wording for a report slot; the template text is used if the model is off or ungrounded")
def draft(eng_id: int, slot: str, rough: str = "", actor=None):
    e = _eng_or_403(eng_id, actor)
    if slot not in SLOTS:
        raise ValueError(f"Slot must be one of {', '.join(SLOTS)}")
    if len(rough or "") > 8000:
        raise ValueError("The rough points are too long (8,000 characters at most)")
    tmpl, source_text = _template(eng_id, slot, textsafe.clean(rough or ""), e)
    c = cfg()
    text, source, details = tmpl, "template", None
    sysm = ("You polish wording for an Indian company's statutory report. Use ONLY the facts, figures, dates and legal references in the material "
            "given. Do not add any number, date, section or rule that is not in it. Keep it concise and formal. Output the paragraph text only.")
    usr = f"Slot: {SLOTS[slot]}\n\nMaterial:\n{tmpl}\n"
    out, info = ask(eng_id, "draft:" + slot, sysm, usr, c["model_draft_model"], actor, max_tokens=4000)
    if out:
        out = textsafe.clean(out)
        g = grounded(out, _corpus(eng_id, e, tmpl + " " + source_text))
        if g["ok"]:
            text, source = out, "model"
        else:
            details = {"rejected_model_text": True, "ungrounded": g["ungrounded"]}
    else:
        details = {"model": info["reason"]}
    sid = db.x("INSERT INTO model_suggestion(eng_id, slot, text, source, details, status, created, created_by) VALUES (?,?,?,?,?,'open',?,?)",
               (eng_id, slot, text, source, json.dumps(details) if details else None, _now(), actor))
    return {"suggestion_id": sid, "slot": slot, "text": text, "source": source, "details": details}


@tool("model.suggestions", "read", "Drafts waiting for a person to accept or reject")
def suggestions(eng_id: int, actor=None):
    _eng_or_403(eng_id, actor)
    rows = db.q("SELECT * FROM model_suggestion WHERE eng_id=? ORDER BY id DESC LIMIT 40", (eng_id,))
    for r in rows:
        r["details"] = json.loads(r["details"]) if r["details"] else None
    return {"suggestions": rows}


@tool("model.accept", "write", "Accept a draft: it becomes the engagement's fact for that slot, with evidence")
def accept(eng_id: int, suggestion_id: int, text: str = None, replace: bool = False, actor=None):
    _eng_or_403(eng_id, actor)
    s = db.q1("SELECT * FROM model_suggestion WHERE id=? AND eng_id=? AND status='open'", (suggestion_id, eng_id))
    if not s:
        raise ValueError("No such open draft")
    final = textsafe.clean(text if text is not None else s["text"])
    if not final:
        raise ValueError("The text cannot be empty")
    old = db.q1("SELECT value, evidence, actor FROM fact WHERE eng_id=? AND key=?", (eng_id, s["slot"]))
    if old and json.loads(old["value"]) != final:
        if not replace:
            raise ValueError(f"An answer already exists for this ({old['evidence']}, by {old['actor']}); accept with 'replace' to overwrite it")
        db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) VALUES (?,?,?,?,?,?,?,?,?,?)",
             (eng_id, "fact", 0, s["slot"], old["value"][:500], final[:500], actor, None, "model draft replaced an existing answer", _now()))
    graph.set_fact(eng_id, s["slot"], final, f"Draft ({s['source']}) accepted by {actor}" + (" after editing" if text is not None and final != s["text"] else ""), actor=actor)
    db.x("UPDATE model_suggestion SET status='accepted', decided_by=?, decided_at=? WHERE id=?", (actor, _now(), suggestion_id))
    return {"ok": True}


@tool("model.reject", "write", "Reject a draft")
def reject(eng_id: int, suggestion_id: int, actor=None):
    _eng_or_403(eng_id, actor)
    db.x("UPDATE model_suggestion SET status='rejected', decided_by=?, decided_at=? WHERE id=? AND eng_id=? AND status='open'", (actor, _now(), suggestion_id, eng_id))
    return {"ok": True}


# ------------------------------------------------------------------------------------------------- chat panel
def _chat_context(eng_id, e):
    f = applicability.get_facts(eng_id)
    dec = applicability.decide(e, f)
    parts = [f"Engagement: {e['entity_type']} {e['division'] or ''}, FY {e['fy']}, our role {e['our_role']}, status {e['status']}.",
             "What applies: " + "; ".join(f"{d['name']}={d['result']}" for d in dec)]
    fl = db.q("SELECT source, severity, title, status FROM finding WHERE eng_id=? AND status='open' ORDER BY id LIMIT 15", (eng_id,))
    parts.append("Open findings: " + ("; ".join(f"[{x['severity']}] {x['title']}" for x in fl) or "none"))
    ok, why = statements.fs_current(eng_id)
    if ok:
        try:
            h = _highlights(eng_id)
            parts.append("Statements (current): " + "; ".join(f"{k}: {_fmt(v['amount'])} (previous {_fmt(v['py_amount'])})" for k, v in h.items()))
        except ValueError:
            pass
    else:
        parts.append(f"Statements: {why}")
    texts = {}
    for d in dec:
        for key in str(d["rule"]).split(" / "):
            try:
                texts[key.strip()] = rules_loader.rule(key.strip())["text"][:500]
            except KeyError:
                pass
    parts.append("Verified rule texts:\n" + "\n".join(f"- {k}: {v}" for k, v in texts.items()))
    return "\n".join(parts)


@tool("model.chat", "write", "Ask a question about this engagement; the answer is checked against the data it was given")
def chat(eng_id: int, message: str, actor=None):
    e = _eng_or_403(eng_id, actor)
    msg = (message or "").strip()
    if not msg:
        raise ValueError("Type a question")
    ctx = _chat_context(eng_id, e)
    sysm = ("You help a chartered accountant's office with one engagement. Answer only from the context given. If the context does not contain the answer, "
            "say so. Do not compute or invent figures, dates or legal references. Be brief.")
    out, info = ask(eng_id, "chat", sysm, f"Context:\n{ctx}\n\nQuestion: {msg[:2000]}", cfg()["model_draft_model"], actor, max_tokens=3000)
    if out is None:
        return {"enabled": False, "answer": None, "reason": info["reason"], "digest": ctx.split("\n")[0:3]}
    g = grounded(out, ctx + " " + msg)
    return {"enabled": True, "answer": out.strip(), "ungrounded": g["ungrounded"], "grounded": g["ok"]}
