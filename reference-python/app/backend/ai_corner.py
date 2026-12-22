"""AI corner: a provider-agnostic assistant that explains and drafts. It is read-only by construction.

* It never calls a tool that changes the books: this module imports no write tool and gives the model no tool access.
  Its output is text for a person to read; the only thing it writes is its own call log.
* Providers: Anthropic (default model claude-sonnet-5-5), any OpenAI-compatible base URL (chat/completions), or a local
  endpoint (Ollama-style). Off by default.
* Keys live in the credential vault (AES-GCM), never in settings or logs. The Anthropic key is the one the language-model
  layer already stores; the OpenAI-compatible key has its own slot.
* Masking and the 'what was sent' log are the language-model layer's: model.mask() before anything leaves for a remote
  provider, and every call is recorded in model_call with the exact text sent (task starts with 'ai_corner').
* Engagement data is included only when the engagement's language-model switch is on, and any figure, date or section the
  answer uses that is not in that data is reported back.
"""
import ipaddress
import json
import socket
import urllib.error
import urllib.request
from urllib.parse import urlparse

from . import db, model, settings, vault
from .harness import tool
from .intake import _eng_or_403

PROVIDERS = ("off", "anthropic", "openai", "local")
DEFAULT_ANTHROPIC_MODEL = "claude-sonnet-5-5"
OPENAI_KEY_KIND = "ai_openai_key"
KEY_KIND = {"anthropic": model.KEY_KIND, "openai": OPENAI_KEY_KIND}
DEFAULTS = {"ai_provider": "off", "ai_model": DEFAULT_ANTHROPIC_MODEL, "ai_base_url": ""}
READ_ONLY = True
MAX_MESSAGE = 4000
MAX_HISTORY = 6
TASK = "ai_corner"
_TRANSPORT = None        # tests inject fn(provider, model, system, user, max_tokens) -> str | None

SYSTEM = ("You are the AI corner of FinStruct, a financial-statement builder for an Indian chartered accountant's office. You can "
          "explain and draft text for a person to read and edit. You cannot post, change or approve anything in the books and you "
          "have no tools: say so if asked to. Do not compute or invent figures, dates, sections or rules; use only what is in the "
          "context given. If the context does not hold the answer, say so. Be brief and plain.")


def cfg():
    return {k: settings.office_get(k, v) for k, v in DEFAULTS.items()}


def _is_private(ip):
    return ip.is_loopback or ip.is_private


def check_base_url(url):
    """(url, private). http is accepted only for this computer or the office network; anything else must be https.
    Link-local, multicast and unspecified addresses (cloud metadata and the like) are refused either way."""
    u = urlparse(str(url or "").strip())
    if u.scheme not in ("http", "https") or not u.hostname:
        raise ValueError("The base URL must be an http:// or https:// address")
    if u.username or u.password:
        raise ValueError("Do not put credentials in the URL; the key is stored separately")
    try:
        ips = [ipaddress.ip_address(u.hostname)]
    except ValueError:
        try:
            ips = [ipaddress.ip_address(a[4][0]) for a in socket.getaddrinfo(u.hostname, None)]
        except OSError:
            raise ValueError("That host name cannot be found") from None
    for ip in ips:
        if ip.is_link_local or ip.is_multicast or ip.is_unspecified or ip.is_reserved:
            raise ValueError("That address is not allowed")
    private = all(_is_private(ip) for ip in ips)
    if u.scheme == "http" and not private:
        raise ValueError("A remote endpoint must use https://")
    return str(url).strip(), private


def _remote(c):
    """Whether what is sent leaves the office network, so that masking applies."""
    if c["ai_provider"] == "anthropic":
        return True
    if c["ai_provider"] == "openai":
        try:
            return not check_base_url(c["ai_base_url"])[1]
        except ValueError:
            return True
    return False


class _NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *a, **k):
        return None


def _anthropic(mdl, system, user, max_tokens):
    import anthropic
    key = vault.get(0, KEY_KIND["anthropic"])
    if not key:
        raise RuntimeError("no_key")
    client = anthropic.Anthropic(api_key=key, max_retries=2, timeout=90.0)
    resp = client.messages.create(model=mdl, max_tokens=max_tokens, system=system, messages=[{"role": "user", "content": user}])
    if resp.stop_reason in ("refusal", "max_tokens"):
        return None
    return "".join(b.text for b in resp.content if b.type == "text")


def _openai(mdl, system, user, max_tokens, base_url):
    url, _ = check_base_url(base_url)
    key = vault.get(0, OPENAI_KEY_KIND)
    headers = {"Content-Type": "application/json"}
    if key:
        headers["Authorization"] = "Bearer " + key
    body = json.dumps({"model": mdl, "max_tokens": max_tokens, "stream": False,
                       "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}]}).encode()
    req = urllib.request.Request(url.rstrip("/") + "/chat/completions", data=body, headers=headers)
    with urllib.request.build_opener(_NoRedirect).open(req, timeout=120) as r:      # the office's chosen endpoint, validated above
        data = json.loads(r.read())
    choice = (data.get("choices") or [{}])[0]
    if choice.get("finish_reason") in ("length", "content_filter"):
        return None
    return (choice.get("message") or {}).get("content")


def _send(c, system, user, max_tokens):
    if _TRANSPORT is not None:
        return _TRANSPORT(c["ai_provider"], c["ai_model"], system, user, max_tokens)
    if c["ai_provider"] == "anthropic":
        return _anthropic(c["ai_model"], system, user, max_tokens)
    if c["ai_provider"] == "openai":
        return _openai(c["ai_model"], system, user, max_tokens, c["ai_base_url"])
    return model._local(c["ai_model"], system, user, max_tokens, c["ai_base_url"])


def ask(eng_id, task, system, user, actor, max_tokens=3000):
    """One logged call. Returns (text | None, reason). Never raises: any failure is a logged None."""
    c = cfg()
    if c["ai_provider"] == "off":
        return None, "The AI corner is Off (Settings, AI corner)"
    if len(system) + len(user) > model.MAX_PROMPT:
        return None, "The request is too long to send"
    remote = _remote(c)
    mc = model.cfg()
    s, u = (model.mask(system, eng_id, mc), model.mask(user, eng_id, mc)) if remote else (system, user)
    outcome, text, err = "ok", None, None
    try:
        text = _send(c, s, u, max_tokens)
        if text is None:
            outcome = "refused"
    except Exception as ex:  # noqa: BLE001 - a provider failure must never break the app; only the class name is logged
        outcome, err = "error", type(ex).__name__
    db.x("INSERT INTO model_call(eng_id, ts, actor, provider, model, task, masked, sent, in_chars, out_chars, outcome, note) VALUES (?,?,?,?,?,?,?,?,?,?,?,?)",
         (eng_id, model._now(), actor, c["ai_provider"], c["ai_model"], f"{TASK}:{task}", 1 if remote else 0, f"{s}\n---\n{u}",
          len(s) + len(u), len(text or ""), outcome, err))
    return text, (None if text else (err or outcome))


# ------------------------------------------------------------------------------------------------- tools
@tool("ai.configure", "admin", "Set the AI corner provider (off / anthropic / openai-compatible / local), model and base URL (administrator)")
def configure(provider: str, model_name: str = None, base_url: str = None, actor=None):
    if provider not in PROVIDERS:
        raise ValueError("Provider must be off, anthropic, openai or local")
    url = (base_url if base_url is not None else cfg()["ai_base_url"]) or ""
    if provider == "openai":
        check_base_url(url)
    elif provider == "local":
        model._check_local_url(url or model.DEFAULTS["model_local_url"])
    mdl = (model_name or "").strip() or (cfg()["ai_model"] if provider != "anthropic" else DEFAULT_ANTHROPIC_MODEL)
    if provider in ("openai", "local") and mdl == DEFAULT_ANTHROPIC_MODEL and not (model_name or "").strip():
        raise ValueError("Name the model to use at that endpoint")
    settings.office_set("ai_provider", provider)
    settings.office_set("ai_model", mdl)
    settings.office_set("ai_base_url", url.strip())
    return {"ok": True, "provider": provider, "model": mdl}


@tool("ai.set_key", "admin", "Store the provider's API key encrypted on this computer (administrator)")
def set_key(provider: str, api_key: str, actor=None):
    if provider not in KEY_KIND:
        raise ValueError("Only anthropic and openai use a key")
    k = (api_key or "").strip()
    if not k:
        vault.delete(0, KEY_KIND[provider])
        return {"ok": True, "cleared": True}
    if len(k) < 8 or " " in k:
        raise ValueError("That does not look like an API key")
    vault.put(0, KEY_KIND[provider], k)
    return {"ok": True}


@tool("ai.status", "read", "AI corner provider, model and whether a key is stored (never the key)")
def status(eng_id: int = None, actor=None):
    c = cfg()
    out = {"provider": c["ai_provider"], "model": c["ai_model"], "base_url": c["ai_base_url"], "read_only": READ_ONLY,
           "default_anthropic_model": DEFAULT_ANTHROPIC_MODEL, "providers": list(PROVIDERS),
           "has_key": {p: vault.has(0, k) for p, k in KEY_KIND.items()}, "masked_when_remote": True,
           "remote": c["ai_provider"] != "off" and _remote(c)}
    if eng_id:
        _eng_or_403(eng_id, actor)
        out["engagement_enabled"] = model.engagement_enabled(eng_id)
    return out


@tool("ai.test", "admin", "Send a harmless test message to the chosen provider (administrator)")
def test(actor=None):
    text, why = ask(None, "test", "Reply with the single word OK.", "Say OK.", actor, max_tokens=64)
    return {"ok": bool(text), "message": (text or why or "")[:200]}


@tool("ai.chat", "propose", "Ask the AI corner to explain or draft; read-only, it cannot change the books")
def chat(message: str, eng_id: int = None, history: list = None, actor=None):
    msg = (message or "").strip()
    if not msg:
        raise ValueError("Type a question")
    if len(msg) > MAX_MESSAGE:
        raise ValueError(f"Keep the question under {MAX_MESSAGE} characters")
    ctx = ""
    if eng_id:
        e = _eng_or_403(eng_id, actor)
        if not model.engagement_enabled(eng_id):
            return {"enabled": False, "answer": None, "reason": "The language model is not switched on for this engagement (Assistant screen)"}
        ctx = model._chat_context(eng_id, e)
    turns = []
    for h in (history or [])[-MAX_HISTORY:]:
        if isinstance(h, dict) and h.get("role") in ("user", "assistant") and str(h.get("content") or "").strip():
            turns.append(f"{'Person' if h['role'] == 'user' else 'AI corner'}: {str(h['content'])[:MAX_MESSAGE]}")
    user = (f"Context:\n{ctx}\n\n" if ctx else "") + ("Earlier in this conversation:\n" + "\n".join(turns) + "\n\n" if turns else "") + f"Question: {msg}"
    out, why = ask(eng_id, "chat", SYSTEM, user, actor)
    if out is None:
        return {"enabled": False, "answer": None, "reason": why}
    res = {"enabled": True, "answer": out.strip(), "read_only": READ_ONLY, "used_engagement_data": bool(ctx)}
    if ctx:
        g = model.grounded(out, ctx + " " + msg)
        res.update({"grounded": g["ok"], "ungrounded": g["ungrounded"]})
    return res


@tool("ai.log", "read", "Recent AI corner calls with the (masked) text that was sent")
def log(limit: int = 30, actor=None):
    ids = settings.visible_client_ids(actor)
    rows = db.q("SELECT c.id, c.eng_id, c.ts, c.actor, c.provider, c.model, c.task, c.masked, c.in_chars, c.out_chars, c.outcome, c.note, c.sent "
                "FROM model_call c WHERE c.task LIKE 'ai_corner:%' "
                "ORDER BY c.id DESC LIMIT 400")
    if ids is not None:
        eng_client = {r["id"]: r["client_id"] for r in db.q("SELECT id, client_id FROM engagement")}
        rows = [r for r in rows if (r["eng_id"] is None and r["actor"] == actor) or (r["eng_id"] is not None and eng_client.get(r["eng_id"]) in ids)]
    return {"calls": rows[:min(max(int(limit), 1), 200)]}
