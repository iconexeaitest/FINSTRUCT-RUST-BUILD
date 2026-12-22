"""FinStruct FastAPI app. Local only: binds 127.0.0.1, refuses other Host / Origin headers (DNS-rebinding and
cross-site requests), sends strict security headers, keeps the session token out of URLs, and exposes no API docs.
Every business call goes through the harness (role policy + hash-chained audit).

Rule 1 of PLAN.md: numbers are computed by code, never by a language model (there is no model layer in S0 at all).
"""
import json
import logging
import logging.handlers
import os

from fastapi import FastAPI, Header, HTTPException, Request
from fastapi.responses import JSONResponse
from fastapi.staticfiles import StaticFiles

from . import client as _client  # noqa: F401 - registers client.* / engagement.* tools
from . import intake as _intake  # noqa: F401 - registers intake.* tools (S2)
from . import mapping as _mapping  # noqa: F401 - registers mapping.* tools (S2)
from . import adjustments as _adjustments  # noqa: F401 - registers adjust.* tools (S3)
from . import fixedassets as _fixedassets  # noqa: F401 - registers fa.* tools (S4)
from . import layout as _layout  # noqa: F401 - registers layout.* tools (S5)
from . import applicability as _applicability  # noqa: F401 - registers applicability.* tools (S7)
from . import reports as _reports  # noqa: F401 - registers reports.* tools (S7)
from . import model as _model  # noqa: F401 - registers model.* tools (S9)
from . import report_templates as _templates  # noqa: F401 - registers template.* tools (S9)
from . import finish as _finish  # noqa: F401 - registers finish.* tools (S10)
from . import word_reports as _word_reports  # noqa: F401 - registers reports.word_export
from .agents import engagement as _agents  # noqa: F401 - registers agent.*, finding.*, closing.* tools (S8)
from . import statements as _statements  # noqa: F401 - registers statements.* tools (S3/S6)
from . import disclosure as _disclosure  # noqa: F401 - registers disclosure.* tools
from . import eps as _eps  # noqa: F401 - registers eps.* tools
from . import taxcomp as _taxcomp  # noqa: F401 - registers tax.* tools
from . import rp as _rp  # noqa: F401 - registers rp.* tools
from . import xl_linked as _xl_linked  # noqa: F401
from . import reporting as _reporting  # noqa: F401 - registers reporting.* tools (FS -> auditor's report -> Board's report)
from . import ai_corner as _ai_corner  # noqa: F401 - registers ai.* tools (provider-agnostic, read-only assistant)
from . import consol as _consol  # noqa: F401 - registers consol.* tools
from . import db, harness, masters_loader, profile, settings  # noqa: F401

APP_DIR = os.path.dirname(os.path.dirname(__file__))
FRONT = os.path.join(APP_DIR, "frontend")
VERSION = "0.1.0"
PORT = int(os.environ.get("FINSTRUCT_PORT", "8765"))
ALLOWED_HOSTS = {f"127.0.0.1:{PORT}", f"localhost:{PORT}", "127.0.0.1", "localhost", "testserver"}
MAX_UPLOAD = 300 * 2 ** 20          # per request (no uploads yet in S0; kept for the middleware guard)

app = FastAPI(title="FinStruct", version=VERSION, docs_url=None, redoc_url=None, openapi_url=None)
app.mount("/static", StaticFiles(directory=FRONT), name="static")

os.makedirs(os.path.join(db.DATA_DIR, "logs"), exist_ok=True)
log = logging.getLogger("finstruct")
if not log.handlers:
    h = logging.handlers.RotatingFileHandler(os.path.join(db.DATA_DIR, "logs", "finstruct.log"), maxBytes=2 * 2 ** 20, backupCount=5)
    h.setFormatter(logging.Formatter("%(asctime)s %(levelname)s %(message)s"))
    log.addHandler(h)
    log.setLevel(logging.INFO)

SEC_HEADERS = {
    "Content-Security-Policy": "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; "
                               "connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'; object-src 'none'",
    "X-Frame-Options": "DENY", "X-Content-Type-Options": "nosniff", "Referrer-Policy": "no-referrer",
    "Permissions-Policy": "camera=(), microphone=(), geolocation=(), payment=()", "Cross-Origin-Opener-Policy": "same-origin",
    "Cross-Origin-Resource-Policy": "same-origin",
}


@app.middleware("http")
async def guard(request: Request, call_next):
    host = (request.headers.get("host") or "").lower()
    if host not in ALLOWED_HOSTS and not os.environ.get("FINSTRUCT_ALLOW_HOSTS"):
        return JSONResponse({"detail": "Host not allowed"}, status_code=421)
    if request.method not in ("GET", "HEAD", "OPTIONS"):
        origin = request.headers.get("origin")
        if origin and origin.lower() not in {f"http://{h}" for h in ALLOWED_HOSTS}:
            return JSONResponse({"detail": "Cross-site request refused"}, status_code=403)
        cl = request.headers.get("content-length")
        if cl and cl.isdigit() and int(cl) > MAX_UPLOAD:
            return JSONResponse({"detail": "Upload too large (300 MB per request)"}, status_code=413)
    try:
        resp = await call_next(request)
    except Exception:  # noqa: BLE001
        log.exception("unhandled error on %s", request.url.path)
        resp = JSONResponse({"detail": "Internal error; see data/logs/finstruct.log"}, status_code=500)
    for k, v in SEC_HEADERS.items():
        resp.headers.setdefault(k, v)
    if request.url.path.startswith("/api/"):
        resp.headers["Cache-Control"] = "no-store"
    return resp


def _sess(token, allow_must_change=False):
    s = settings.session(token)
    if not s:
        raise HTTPException(401, "Sign in again")
    if s.get("must_change") and not allow_must_change:
        raise HTTPException(403, "Change your password first (a temporary or initial password is in use)")
    return s


def _check_scope(s, body):
    if not settings.can_access(s["user"], s["role"], client_id=body.get("client_id"), eng_id=body.get("eng_id")):
        raise HTTPException(403, "This client is not assigned to you")


@app.on_event("startup")
def _startup():
    try:
        if settings.ensure_default_admin():
            log.info("no users found: created the default administrator (forced password change at first sign-in)")
    except Exception:  # noqa: BLE001
        log.exception("default administrator could not be created")
    try:
        profile.daily_backup()
    except Exception:  # noqa: BLE001
        log.exception("daily backup failed")


@app.get("/")
def index():
    from fastapi.responses import FileResponse
    return FileResponse(os.path.join(FRONT, "index.html"))


@app.get("/api/download/{eng_id}/{name}")
def download(eng_id: int, name: str, x_finstruct_token: str = Header(None)):
    from fastapi.responses import FileResponse
    s = _sess(x_finstruct_token)
    if not settings.can_access(s["user"], s["role"], eng_id=eng_id):
        raise HTTPException(403, "This client is not assigned to you")
    if name != os.path.basename(name) or name.startswith("."):
        raise HTTPException(400, "Bad file name")
    path = os.path.join(db.DATA_DIR, "engagements", str(eng_id), "exports", name)
    if not os.path.isfile(path):
        raise HTTPException(404, "No such file")
    return FileResponse(path, filename=name, headers={"Content-Disposition": f'attachment; filename="{name}"'})


TEMPLATE_DIR = os.path.join(APP_DIR, "templates")
TEMPLATE_FILES = {f"Mapped-TB-template-{f}.{x}" for f in masters_loader.FORMATS for x in ("xlsx", "csv")} | {f"Master-codes-{f}.csv" for f in masters_loader.FORMATS}


@app.get("/api/template/{name}")
def template(name: str, x_finstruct_token: str = Header(None)):
    from fastapi.responses import FileResponse
    _sess(x_finstruct_token)
    if name not in TEMPLATE_FILES:
        raise HTTPException(404, "No such template")
    path = os.path.join(TEMPLATE_DIR, name)
    if not os.path.isfile(path):
        raise HTTPException(404, "No such template")
    return FileResponse(path, filename=name, headers={"Content-Disposition": f'attachment; filename="{name}"'})


@app.get("/api/status")
def status():
    return {"version": VERSION, "users_exist": settings.users_exist(), "default_admin_pending": settings.default_admin_pending()}


@app.post("/api/setup")
async def setup(req: Request):
    """First run: create the administrator and one normal user together."""
    if settings.users_exist():
        raise HTTPException(400, "Already set up")
    b = await req.json()
    try:
        settings.create_user(b["admin_user"], b["admin_password"], "admin")
        if b.get("user") and b.get("user_password"):
            settings.create_user(b["user"], b["user_password"], b.get("user_role") or "maker", must_change=True)
    except (KeyError, ValueError) as ex:
        db.x("DELETE FROM app_user")
        raise HTTPException(400, str(ex))
    return settings.login(b["admin_user"], b["admin_password"])


@app.post("/api/login")
async def do_login(req: Request):
    b = await req.json()
    r = settings.login(str(b.get("username", ""))[:64], str(b.get("password", ""))[:256])
    if not r:
        raise HTTPException(401, "Wrong user name or password")
    if "error" in r:
        raise HTTPException(403, r["error"])
    return r


@app.post("/api/logout")
def do_logout(x_finstruct_token: str = Header(None)):
    settings.logout(x_finstruct_token)
    return {"ok": True}


@app.post("/api/password")
async def password(req: Request, x_finstruct_token: str = Header(None)):
    s = _sess(x_finstruct_token, allow_must_change=True)
    b = await req.json()
    try:
        return settings.change_password(s["user"], b.get("old", ""), b.get("new", ""))
    except ValueError as ex:
        raise HTTPException(400, str(ex))


@app.get("/api/tools")
def tool_list(x_finstruct_token: str = Header(None)):
    _sess(x_finstruct_token)
    return {"tools": harness.listing()}


@app.post("/api/tool/{name}")
async def call_tool(name: str, req: Request, x_finstruct_token: str = Header(None)):
    s = _sess(x_finstruct_token)
    body = await req.json() if (await req.body()) else {}
    if not isinstance(body, dict):
        raise HTTPException(400, "JSON object expected")
    _check_scope(s, body)
    role = s["role"]
    body.pop("actor", None)  # the harness sets the actor from the session, never from the request
    try:
        out = harness.call_as(name, s["user"], role, body)
        if isinstance(out, (bytes, bytearray)):
            raise HTTPException(400, "Use a download endpoint for files")
        return JSONResponse(json.loads(json.dumps(out, default=str)))
    except harness.PermissionDenied as ex:
        raise HTTPException(403, str(ex))
    except KeyError as ex:
        raise HTTPException(404, str(ex))
    except (ValueError, TypeError) as ex:
        raise HTTPException(400, str(ex))
