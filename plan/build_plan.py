"""Build plan/index.html (one self-contained file) from plan/template.html, plan/progress.json and the pictures named in plan/screens/captions.json."""
import base64
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
progress = json.loads((HERE / "progress.json").read_text(encoding="utf-8"))
screens = json.loads((HERE / "screens" / "captions.json").read_text(encoding="utf-8"))
for s in screens:
    s["built"] = s["file"].startswith("built/")
    s["img"] = "data:image/webp;base64," + base64.b64encode((HERE / s["file"]).read_bytes()).decode()
page = (HERE / "template.html").read_text(encoding="utf-8")
for key, value in (("__PROGRESS__", progress), ("__SCREENS__", screens)):
    page = page.replace(key, json.dumps(value, ensure_ascii=False).replace("</", "<\\/"))
(HERE / "index.html").write_text(page, encoding="utf-8")
print("plan/index.html", len(page) // 1024, "KB")
