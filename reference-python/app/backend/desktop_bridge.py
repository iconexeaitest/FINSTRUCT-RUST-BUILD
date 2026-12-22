"""Desktop bridge: the window's requests run through the FinStruct app inside this process (ASGI call in memory,
no socket).

Nothing listens on any port, so no other program on the PC or the network can reach FinStruct. The same security
middleware, session tokens, roles and audit apply, because each call goes through the same FastAPI app as before.
"""
import base64
import json
import os
import secrets

import anyio

from . import db
from .main import app

PREFS = os.path.join(db.DATA_DIR, "ui_prefs.json")


def _multipart(parts):
    bnd = "finstruct" + secrets.token_hex(12)
    out = bytearray()
    for p in parts:
        out += f"--{bnd}\r\n".encode()
        if "b64" in p:
            fn = os.path.basename(p.get("filename") or "file").replace('"', "")
            out += f'Content-Disposition: form-data; name="{p["name"]}"; filename="{fn}"\r\nContent-Type: application/octet-stream\r\n\r\n'.encode()
            out += base64.b64decode(p["b64"])
        else:
            out += f'Content-Disposition: form-data; name="{p["name"]}"\r\n\r\n{p.get("value", "")}'.encode()
        out += b"\r\n"
    out += f"--{bnd}--\r\n".encode()
    return bytes(out), f"multipart/form-data; boundary={bnd}"


def call(method, path, headers=None, body=b""):
    """One HTTP-shaped call into the app; returns (status, headers, body bytes)."""
    path, _, qs = path.partition("?")
    hdr = [(k.lower().encode(), str(v).encode()) for k, v in (headers or {}).items() if k.lower() not in ("host", "content-length")]
    hdr += [(b"host", b"testserver"), (b"content-length", str(len(body)).encode())]
    scope = {"type": "http", "asgi": {"version": "3.0"}, "http_version": "1.1", "method": method, "scheme": "http", "path": path,
             "raw_path": path.encode(), "query_string": qs.encode(), "headers": hdr, "client": ("desktop", 0),
             "server": ("testserver", 80), "root_path": ""}
    out = {"status": 500, "headers": [], "body": bytearray()}

    async def run():
        done, sent = anyio.Event(), False

        async def receive():
            nonlocal sent
            if not sent:
                sent = True
                return {"type": "http.request", "body": body, "more_body": False}
            await done.wait()
            return {"type": "http.disconnect"}

        async def send(m):
            if m["type"] == "http.response.start":
                out["status"], out["headers"] = m["status"], m.get("headers", [])
            elif m["type"] == "http.response.body":
                out["body"] += m.get("body", b"")
                if not m.get("more_body"):
                    done.set()
        await app(scope, receive, send)
    anyio.run(run)
    return out["status"], {k.decode(): v.decode() for k, v in out["headers"]}, bytes(out["body"])


class Bridge:
    """Methods the page calls as window.pywebview.api.<name>(...)."""

    def __init__(self):
        self._window = None
        from . import profile
        try:
            profile.daily_backup()
        except Exception:  # noqa: BLE001 - same as the server start-up: a failed backup is logged, never blocks the app
            import logging
            logging.getLogger("finstruct").exception("daily backup failed")

    def request(self, method, path, headers, payload):
        headers = dict(headers or {})
        if not payload:
            raw = b""
        elif "json" in payload:
            raw = json.dumps(payload["json"]).encode()
            headers.setdefault("Content-Type", "application/json")
        elif "form" in payload:
            raw, headers["Content-Type"] = _multipart(payload["form"])
        else:
            raw = base64.b64decode(payload["b64"])
        st, hd, bd = call(method, path, headers, raw)
        return {"status": st, "headers": hd, "body": base64.b64encode(bd).decode()}

    def save(self, path, token):
        """Downloads: fetch the file in process, then a Windows Save dialog."""
        st, hd, bd = call("GET", path, {"X-FinStruct-Token": token})
        if st != 200:
            try:
                return {"ok": False, "message": json.loads(bd).get("detail", f"Error {st}")}
            except ValueError:
                return {"ok": False, "message": f"Error {st}"}
        name = (hd.get("content-disposition", "").split('filename="')[-1].rstrip('"')) or "download.xlsx"
        import webview
        dest = self._window.create_file_dialog(webview.FileDialog.SAVE, save_filename=name)
        if not dest:
            return {"ok": False, "message": "Not saved"}
        dest = dest if isinstance(dest, str) else dest[0]
        with open(dest, "wb") as f:
            f.write(bd)
        return {"ok": True, "file": dest}

    def prefs(self, values):
        tmp = PREFS + ".tmp"
        with open(tmp, "w", encoding="utf-8") as f:
            json.dump(values, f)
        os.replace(tmp, PREFS)  # atomic: a crash never leaves half a file
        return True


def load_prefs():
    try:
        with open(PREFS, encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError):
        return {}
