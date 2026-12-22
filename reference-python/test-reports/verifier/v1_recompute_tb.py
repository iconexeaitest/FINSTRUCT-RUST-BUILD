"""Verifier script 1: recompute every answer_key figure from MAPPED_TB.csv by Schedule III logic,
independent of the workbook, and compare to the published answer key (which was itself checked
against the annual report text by v2). Rupees -> crore = /1e7. TB sign: +Dr / -Cr."""
import csv, json, sys, pathlib
from collections import defaultdict

ROOT = pathlib.Path(__file__).resolve().parents[2]
TB = ROOT / "live-test/indian-terrain-fy26/MAPPED_TB.csv"

cy, py = defaultdict(float), defaultdict(float)
with open(TB, encoding="utf-8-sig") as f:
    for r in csv.DictReader(f):
        cy[r["Ref code"]] += float(r["Final Closing CY"])
        py[r["Ref code"]] += float(r["Prev Year Figure"])

def s(d, pred):
    return sum(v for k, v in d.items() if pred(k)) / 1e7

EQUITY = {"IA_EL001", "IA_EL002", "IA_EL004", "IA_EL016", "IA_EL006"}
OTHER_INC = {"IA_PL049", "IA_PL009", "IA_PL004"}
REV = {"IA_PL001"}
EXC = {"IA_PL041"}
TAX = {"IA_PL042", "IA_PL043"}
DEP = {"IA_PL023", "IA_PL024"}
FIN = {"IA_PL019", "IA_PL020", "IA_PL021"}

def figs(d):
    o = {}
    o["tb_sum"] = sum(d.values())
    o["Total assets"] = s(d, lambda k: k.startswith("IA_AS"))
    o["Revenue from operations"] = -s(d, lambda k: k in REV)
    o["Other income"] = -s(d, lambda k: k in OTHER_INC)
    o["Total income"] = o["Revenue from operations"] + o["Other income"]
    exp_codes = lambda k: k.startswith("IA_PL") and k not in REV | OTHER_INC | EXC | TAX
    o["Total expenses (Sch III incl D&A, fin)"] = s(d, exp_codes)
    o["Total expenses"] = o["Total expenses (Sch III incl D&A, fin)"] - s(d, lambda k: k in DEP | FIN)  # published excl D&A/fin
    o["PBT before exceptional items"] = o["Total income"] - o["Total expenses (Sch III incl D&A, fin)"]
    o["EBITDA"] = o["PBT before exceptional items"] + s(d, lambda k: k in DEP | FIN)
    o["Exceptional items"] = -s(d, lambda k: k in EXC)
    o["PBT after exceptional items"] = o["PBT before exceptional items"] + o["Exceptional items"]
    o["Current tax"] = s(d, lambda k: k == "IA_PL042")
    o["Deferred tax"] = s(d, lambda k: k == "IA_PL043")
    o["Total tax expense"] = o["Current tax"] + o["Deferred tax"]
    o["PAT"] = o["PBT after exceptional items"] - o["Total tax expense"]
    o["OCI before tax"] = -s(d, lambda k: k == "IA_OC001")
    o["OCI tax"] = -s(d, lambda k: k == "IA_OC005")
    o["OCI net"] = o["OCI before tax"] + o["OCI tax"]
    o["TCI"] = o["PAT"] + o["OCI net"]
    o["Total equity"] = -s(d, lambda k: k in EQUITY) + o["TCI"]  # RE in TB is opening
    o["Total liabilities"] = -s(d, lambda k: k.startswith("IA_EL") and k not in EQUITY)
    o["Total equity and liabilities"] = o["Total equity"] + o["Total liabilities"]
    o["Cash and cash equivalents - closing"] = s(d, lambda k: k in {"IA_AS046", "IA_AS047"})
    return o

KEY = {  # answer_key.md, CY, PY (crore); EPS in rupees
    "Total assets": (438.98, 442.34), "Total equity": (183.92, 182.82), "Total liabilities": (255.06, 259.52),
    "Total equity and liabilities": (438.98, 442.34), "Revenue from operations": (377.67, 340.60),
    "Other income": (4.14, 4.76), "Total income": (381.81, 345.36), "Total expenses": (345.38, 347.47),
    "EBITDA": (36.43, -2.11), "PBT before exceptional items": (3.29, -41.01), "Exceptional items": (-0.58, 0.0),
    "PBT after exceptional items": (2.71, -41.01), "Current tax": (0.0, 0.0), "Deferred tax": (7.62, 1.65),
    "Total tax expense": (7.62, 1.65), "PAT": (-4.91, -42.66), "OCI before tax": (-0.39, -0.13),
    "OCI tax": (0.10, 0.03), "OCI net": (-0.29, -0.10), "TCI": (-5.20, -42.76),
    "Cash and cash equivalents - closing": (0.05, 12.85),
}
EPS_SH = (49908139, 44995483)  # weighted shares as carried in workbook Company_Info (to be checked vs Note 34)

c, p = figs(cy), figs(py)
print(f"TB sums (rupees): CY {c['tb_sum']:.0f}  PY {p['tb_sum']:.0f}")
rows = []
for k, (kc, kp) in KEY.items():
    dc, dp = round(c[k] - kc, 4), round(p[k] - kp, 4)
    rows.append((k, round(c[k], 4), kc, dc, round(p[k], 4), kp, dp))
    flag = "OK" if abs(dc) < 0.005 and abs(dp) < 0.005 else ("ROUND" if abs(dc) <= 0.0101 and abs(dp) <= 0.0101 else "FAIL")
    print(f"{k:42s} CY {c[k]:9.4f} key {kc:8.2f} d {dc:+.4f} | PY {p[k]:9.4f} key {kp:8.2f} d {dp:+.4f}  {flag}")
for i, (lab, kc, kp) in enumerate([("EPS basic", -0.98, -9.48)]):
    ec, ep = c["PAT"] * 1e7 / EPS_SH[0], p["PAT"] * 1e7 / EPS_SH[1]
    print(f"{lab:42s} CY {ec:9.4f} key {kc:8.2f} | PY {ep:9.4f} key {kp:8.2f}")
json.dump({"cy": c, "py": p}, open(pathlib.Path(__file__).with_name("v1_tb_figures.json"), "w"), indent=1)
