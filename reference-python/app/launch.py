"""FinStruct browser mode (fallback when the desktop window cannot start: Start menu > FinStruct (browser mode)):
local-only server + app window.

* binds 127.0.0.1 only (never the network); picks a free port from 8765 upward
* opens Microsoft Edge or Google Chrome in app mode (no address bar, own profile under data/browser) and falls
  back to the default browser
* stops when this window is closed
"""
import os
import socket
import subprocess
import sys
import threading
import time
import urllib.request
import webbrowser

ROOT = os.path.dirname(os.path.abspath(__file__))
os.chdir(ROOT)
sys.path.insert(0, ROOT)


def free_port(start=8765):
    for p in range(start, start + 40):
        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
            if s.connect_ex(("127.0.0.1", p)) != 0:
                return p
    raise SystemExit("No free local port between 8765 and 8805")


def app_window(url):
    from backend import db
    prof = os.path.join(db.DATA_DIR, "browser")
    cands = [os.path.expandvars(r"%ProgramFiles(x86)%\Microsoft\Edge\Application\msedge.exe"),
             os.path.expandvars(r"%ProgramFiles%\Microsoft\Edge\Application\msedge.exe"),
             os.path.expandvars(r"%ProgramFiles%\Google\Chrome\Application\chrome.exe"),
             os.path.expandvars(r"%LocalAppData%\Google\Chrome\Application\chrome.exe")]
    for c in cands:
        if os.path.exists(c):
            subprocess.Popen([c, f"--app={url}", f"--user-data-dir={prof}", "--no-first-run", "--disable-extensions"])
            return
    webbrowser.open(url)


def main():
    from desktop import single_instance
    lock = single_instance()  # noqa: F841 - one FinStruct per data folder, desktop or browser mode: one writer on the database
    port = int(os.environ.get("FINSTRUCT_PORT") or free_port())
    os.environ["FINSTRUCT_PORT"] = str(port)
    url = f"http://127.0.0.1:{port}/"

    def opener():
        for _ in range(60):
            try:
                urllib.request.urlopen(url + "api/status", timeout=1)
                break
            except Exception:  # noqa: BLE001
                time.sleep(0.5)
        app_window(url)
        print(f"FinStruct is running at {url}  (local only; close this window to stop FinStruct)")
    threading.Thread(target=opener, daemon=True).start()
    import uvicorn
    uvicorn.run("backend.main:app", host="127.0.0.1", port=port, log_level="warning", server_header=False, date_header=False,
                proxy_headers=False)


if __name__ == "__main__":
    main()
