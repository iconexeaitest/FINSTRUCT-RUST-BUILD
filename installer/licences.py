"""Writes data/THIRD_PARTY.txt: every outside part in Cargo.lock, its licence and the licence texts it came with.
Run again after a change of Cargo.lock:  python3 installer/licences.py
A test in crates/app compares the list with the lock file."""
import json
import os
import re
import subprocess

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked"], cwd=ROOT, check=True, capture_output=True).stdout)
parts = sorted((p for p in meta["packages"] if p["source"]), key=lambda p: (p["name"], p["version"]))
IS_LICENCE = re.compile(r"^(licen[sc]e|copying|notice|unlicense)", re.I)
# Outside code in C that two of the parts carry inside them.
INSIDE = {"libsqlite3-sys": ("SQLCipher", "sqlcipher"), "openssl-src": ("OpenSSL", "openssl")}

texts = {}
def take(folder, who):
    if not os.path.isdir(folder):
        return
    for f in sorted(os.listdir(folder)):
        path = os.path.join(folder, f)
        if IS_LICENCE.match(f) and os.path.isfile(path):
            text = open(path, encoding="utf-8", errors="replace").read().replace("\r\n", "\n").strip()
            entry = texts.setdefault(re.sub(r"\s+", " ", text), (text, []))
            if text and who not in entry[1]:
                entry[1].append(who)

rows = []
for p in parts:
    who = f'{p["name"]} {p["version"]}'
    rows.append(f'{who} | {p["license"] or "see its licence text below"} | {p["repository"] or "https://crates.io/crates/" + p["name"]}')
    folder = os.path.dirname(p["manifest_path"])
    take(folder, who)
    if p["name"] in INSIDE:
        take(os.path.join(folder, INSIDE[p["name"]][1]), f'{INSIDE[p["name"]][0]}, inside {who}')

line = "=" * 100
out = ["Outside parts in FinStruct and their licences", "",
       "Made from Cargo.lock by installer/licences.py. The list holds every part that the build may use, also those for",
       "tests and for other systems. The source of each part is at its address, unchanged.", "",
       "FONTS", "Montserrat | SIL Open Font License 1.1 | https://github.com/JulietaUla/Montserrat",
       "Ubuntu and Ubuntu Mono | Ubuntu Font Licence 1.0 | https://design.ubuntu.com/font", "", "PARTS", *rows, "", "LICENCE TEXTS"]
for name in ("Montserrat-OFL.txt", "Ubuntu-licence.txt"):
    out += [line, name.split("-")[0] + " font", line, open(os.path.join(ROOT, "ui", "fonts", name), encoding="utf-8").read().strip(), ""]
for text, who in texts.values():
    if text:
        out += [line, ", ".join(who), line, text, ""]
with open(os.path.join(ROOT, "data", "THIRD_PARTY.txt"), "w", encoding="utf-8", newline="\n") as f:
    f.write("\n".join(out) + "\n")
print(len(rows), "parts,", len(texts), "texts")
