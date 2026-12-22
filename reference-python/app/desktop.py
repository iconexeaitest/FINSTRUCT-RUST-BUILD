"""FinStruct desktop app: one window (Microsoft Edge WebView2), the engine in the same process, no network port.

* one copy per data folder: a second start shows a message instead of opening a second writer on the same database
* the page is built from frontend/ at start (styles and scripts inlined) and talks to the engine through the bridge
* data folder: data\\ inside the FinStruct folder (install.bat installs in place)
"""
import os
import re
import shutil
import sys

FROZEN = getattr(sys, "frozen", False)
ROOT = getattr(sys, "_MEIPASS", os.path.dirname(os.path.abspath(__file__)))
APP_DIR = os.path.dirname(os.path.abspath(sys.executable)) if FROZEN else os.path.dirname(os.path.abspath(__file__))
os.chdir(APP_DIR)
if ROOT not in sys.path:
    sys.path.insert(0, ROOT)
TITLE = "FinStruct · Financial Statement Builder"

# Legacy application files/folders from earlier .bat / source / onedir distributions that can be
# safely removed when upgrading in place. The data/ folder is NEVER in this list and is always preserved.
LEGACY_APP_DIRS = (
    ".venv",
    "backend",
    "frontend",
    "templates",
    "tools",
    "tests",
    "__pycache__",
    ".pytest_cache",
    "_internal",
)
LEGACY_APP_FILES = (
    "desktop.py",
    "launch.py",
    "install.bat",
    "FinStruct.bat",
    "FinStruct2.bat",
    "requirements.txt",
    "requirements-dev.txt",
)


def _message(text):
    if sys.platform == "win32":
        import ctypes
        ctypes.windll.user32.MessageBoxW(None, text, TITLE, 0x40)
    else:
        print(text)


def _ask_yes_no(text):
    """Prompt the user with Yes/No. Uses Win32 MessageBoxW on Windows, or stdin elsewhere."""
    env_ans = os.environ.get("FINSTRUCT_UPGRADE_CLEANUP", "").strip().lower()
    if env_ans in ("1", "y", "yes", "true"):
        return True
    if env_ans in ("0", "n", "no", "false"):
        return False
    if sys.platform == "win32":
        import ctypes
        # MB_YESNO (0x04) | MB_ICONQUESTION (0x20) | MB_DEFBUTTON1 (0x00) -> IDYES == 6
        return ctypes.windll.user32.MessageBoxW(None, text, TITLE, 0x04 | 0x20) == 6
    ans = input(f"{text} [y/N]: ").strip().lower()
    return ans in ("y", "yes")


def find_legacy_app_items(app_dir=APP_DIR):
    """Return (dirs, files) of earlier application artifacts present in app_dir (never touches data/)."""
    dirs = [d for d in LEGACY_APP_DIRS if os.path.isdir(os.path.join(app_dir, d))]
    files = [f for f in LEGACY_APP_FILES if os.path.isfile(os.path.join(app_dir, f))]
    return dirs, files


def check_and_cleanup_upgrade(app_dir=APP_DIR, prompt_fn=_ask_yes_no):
    """If earlier application files exist alongside the executable, prompt to remove them while preserving data/.

    Returns a dict: {"found": bool, "removed": list[str], "errors": list[str], "skipped": bool}.
    """
    dirs, files = find_legacy_app_items(app_dir)
    if not dirs and not files:
        return {"found": False, "removed": [], "errors": [], "skipped": False}

    preview_items = dirs + files
    preview = ", ".join(preview_items[:8]) + (f" (+{len(preview_items) - 8} more)" if len(preview_items) > 8 else "")
    msg = (
        "An earlier FinStruct installation was found in this folder:\n"
        f"{app_dir}\n\n"
        f"Earlier application items: {preview}\n\n"
        "Remove these earlier application files now?\n"
        "(Your data/ folder and client databases will be preserved.)"
    )
    if not prompt_fn(msg):
        return {"found": True, "removed": [], "errors": [], "skipped": True}

    removed, errors = [], []
    for d in dirs:
        if d.lower() == "data":
            continue
        target = os.path.join(app_dir, d)
        try:
            shutil.rmtree(target)
            removed.append(d)
        except OSError as ex:
            errors.append(f"{d}: {ex}")
    for f in files:
        target = os.path.join(app_dir, f)
        try:
            os.remove(target)
            removed.append(f)
        except OSError as ex:
            errors.append(f"{f}: {ex}")
    return {"found": True, "removed": removed, "errors": errors, "skipped": False}


def single_instance():
    """Returns a handle that must stay alive while the app runs; exits if another copy is open."""
    from backend import db
    if sys.platform == "win32":
        import ctypes
        import hashlib
        tag = hashlib.sha1(os.path.normcase(os.path.abspath(db.DATA_DIR)).encode()).hexdigest()[:16]
        h = ctypes.windll.kernel32.CreateMutexW(None, False, f"Local\\FinStruct-{tag}")  # one writer per data folder
        if ctypes.windll.kernel32.GetLastError() == 183:  # ERROR_ALREADY_EXISTS
            _message("FinStruct is already open. Use the open window (check the taskbar).")
            sys.exit(0)
        return h
    import fcntl
    os.makedirs(db.DATA_DIR, exist_ok=True)
    f = open(os.path.join(db.DATA_DIR, ".desktop.lock"), "w")
    try:
        fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        _message("FinStruct is already open.")
        sys.exit(0)
    return f


def page(prefs):
    """index.html with its CSS / JS inlined and the bridge first (the window has no server to load them from)."""
    fe = os.path.join(ROOT, "frontend")
    html = open(os.path.join(fe, "index.html"), encoding="utf-8").read()
    rd = lambda n: open(os.path.join(fe, n), encoding="utf-8").read().replace("</script", "<\\/script")  # noqa: E731
    html = re.sub(r'<link rel="stylesheet" href="/static/([\w.]+)">', lambda m: f"<style>{rd(m.group(1))}</style>", html)
    html = re.sub(r'<script src="/static/([\w.]+)"></script>', lambda m: f"<script>{rd(m.group(1))}</script>", html)
    import json
    boot = f"<script>window.__FINSTRUCT_DESKTOP__={json.dumps({'prefs': prefs})};</script><script>{rd('bridge.js')}</script>"
    return html.replace("<head>", "<head>" + boot, 1)


def _no_browser_zoom(w):
    """pywebview turns WebView2's own Ctrl +/- zoom on; FinStruct zooms itself (top-bar buttons), so switch it off
    to avoid zooming twice."""
    try:
        from System import Action
        w.native.Invoke(Action(lambda: setattr(w.native.webview.CoreWebView2.Settings, "IsZoomControlEnabled", False)))
    except Exception:  # noqa: BLE001 - cosmetic; FinStruct's own zoom still works
        import logging
        logging.getLogger("finstruct").exception("could not switch off the window's built-in zoom")


def _parse_cli_flags(argv=None):
    args = set(sys.argv[1:] if argv is None else argv)
    if "--upgrade-cleanup=yes" in args:
        os.environ["FINSTRUCT_UPGRADE_CLEANUP"] = "yes"
    elif "--upgrade-cleanup=no" in args:
        os.environ["FINSTRUCT_UPGRADE_CLEANUP"] = "no"
    return {"check_only": "--check-only" in args}


def main():
    flags = _parse_cli_flags()
    if FROZEN:
        res = check_and_cleanup_upgrade(APP_DIR)
        if res["errors"]:
            _message("Some earlier application files could not be removed:\n" + "\n".join(res["errors"][:10]))
    if flags["check_only"]:
        from backend import db
        from backend.desktop_bridge import Bridge, load_prefs
        import webview  # noqa: F401
        html = page(load_prefs())
        assert "<html" in html.lower() and "__FINSTRUCT_DESKTOP__" in html
        import json
        print(json.dumps({"ok": True, "frozen": FROZEN, "app_dir": APP_DIR, "root": ROOT, "data_dir": db.DATA_DIR}))
        return
    lock = single_instance()  # noqa: F841 - held for the life of the process
    if sys.platform == "win32":  # own taskbar entry and icon, not grouped under Python
        import ctypes
        ctypes.windll.shell32.SetCurrentProcessExplicitAppUserModelID("FinStruct.FinancialStatementBuilder")
    import webview
    from backend import db
    from backend.desktop_bridge import Bridge, load_prefs
    bridge = Bridge()
    w = webview.create_window(TITLE, html=page(load_prefs()), js_api=bridge, width=1366, height=860, min_size=(1024, 640),
                              text_select=True)
    bridge._window = w
    if sys.platform == "win32":
        w.events.loaded += lambda: _no_browser_zoom(w)
    webview.start(gui="edgechromium" if sys.platform == "win32" else None, private_mode=True,
                  storage_path=os.path.join(db.DATA_DIR, "webview"), icon=os.path.join(ROOT, "frontend", "icon", "finstruct.ico"))


if __name__ == "__main__":
    try:
        main()
    except Exception as ex:  # noqa: BLE001 - a windowed app has no console: say what happened, then exit
        import traceback
        from backend import db
        os.makedirs(os.path.join(db.DATA_DIR, "logs"), exist_ok=True)
        with open(os.path.join(db.DATA_DIR, "logs", "desktop-error.log"), "a", encoding="utf-8") as f:
            traceback.print_exc(file=f)
        _message(f"FinStruct could not start: {ex}\n\nDetails: data\\logs\\desktop-error.log\n"
                 "If the window engine is missing, use the 'FinStruct (browser mode)' shortcut.")
        sys.exit(1)
