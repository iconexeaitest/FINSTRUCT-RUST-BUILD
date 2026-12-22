"""S1 check: every mapping master in backend/masters loads and is internally consistent.

Standard library + pytest only. The cash flow statement ("CF" in a master's "statements") is derived from
cf_class, not from lines of its own, so it is satisfied by the format having at least one CASH line.
"""
import json
import re
from pathlib import Path

import pytest

MASTERS = Path(__file__).resolve().parents[1] / "backend" / "masters"
FORMATS = ["DIV1", "DIV2", "LLP", "PROP", "PART", "AOP", "NPO"]

LINE_STATEMENTS = {"BS", "PL", "IE", "RP", "OCI", "SOCE"}
DERIVED_STATEMENTS = {"CF"}
SIDES = {"EQUITY_LIAB", "ASSETS"}
BALANCES = {"DR", "CR"}
CF_CLASSES = {"OPERATING_WC", "OPERATING_NONCASH", "INVESTING", "FINANCING", "CASH", "TAX", "PROFIT", "NONE"}
ORIGINS = {"office", "added", "drafted", "verified-icai"}   # verified-icai: checked against the ICAI guide (second pass)
FIELDS = ["code", "statement", "side", "group", "heading", "sub_heading", "normal_balance", "current", "note",
          "cf_class", "order", "origin"]
OPTIONAL_FIELDS = ["signed"]   # signed: the line may legitimately carry either sign (OCI, exceptional items, reserves)
TOP_KEYS = ["format", "title", "authority", "statements", "lines"]


def load(fmt):
    with open(MASTERS / f"{fmt}.json", encoding="utf-8") as f:
        return json.load(f)


@pytest.fixture(params=FORMATS)
def master(request):
    return request.param, load(request.param)


def test_all_seven_files_present():
    present = sorted(p.stem for p in MASTERS.glob("*.json"))
    assert sorted(FORMATS) == present


def test_valid_json_and_header(master):
    fmt, m = master
    assert isinstance(m, dict)
    for k in TOP_KEYS:
        assert k in m, f"{fmt}: missing top-level key {k}"
    assert m["format"] == fmt
    for k in ("title", "authority"):
        assert isinstance(m[k], str) and m[k].strip()
    assert m["statements"] and set(m["statements"]) <= LINE_STATEMENTS | DERIVED_STATEMENTS
    assert isinstance(m["lines"], list) and m["lines"]


def test_codes_unique(master):
    fmt, m = master
    codes = [ln["code"] for ln in m["lines"]]
    dupes = sorted({c for c in codes if codes.count(c) > 1})
    assert not dupes, f"{fmt}: duplicate codes {dupes}"


def test_every_field_present_with_allowed_value(master):
    fmt, m = master
    errors = []
    for ln in m["lines"]:
        c = ln.get("code", "?")
        missing = [f for f in FIELDS if f not in ln]
        if missing:
            errors.append(f"{c}: missing {missing}")
            continue
        extra = sorted(set(ln) - set(FIELDS) - set(OPTIONAL_FIELDS))
        if "signed" in ln and ln["signed"] is not True:
            errors.append(f"{c}: signed must be true when present")
        if extra:
            errors.append(f"{c}: unexpected fields {extra}")
        if not (isinstance(c, str) and c.strip()):
            errors.append("blank code")
        if ln["statement"] not in LINE_STATEMENTS:
            errors.append(f"{c}: statement {ln['statement']!r}")
        elif ln["statement"] not in m["statements"]:
            errors.append(f"{c}: statement {ln['statement']} not listed in 'statements'")
        if ln["statement"] == "BS":
            if ln["side"] not in SIDES:
                errors.append(f"{c}: BS line without a valid side ({ln['side']!r})")
        elif ln["side"] is not None:
            errors.append(f"{c}: side set on a non-BS line")
        for f in ("group", "heading", "sub_heading"):
            if not (isinstance(ln[f], str) and ln[f].strip()):
                errors.append(f"{c}: {f} blank")
        if ln["normal_balance"] not in BALANCES:
            errors.append(f"{c}: normal_balance {ln['normal_balance']!r}")
        if ln["current"] not in (True, False, None):
            errors.append(f"{c}: current {ln['current']!r}")
        if ln["statement"] != "BS" and ln["current"] is not None:
            errors.append(f"{c}: current split set on a non-BS line")
        n = ln["note"]
        if n is not None and not (isinstance(n, int) and not isinstance(n, bool) and n > 0):
            errors.append(f"{c}: note {n!r}")
        if ln["cf_class"] not in CF_CLASSES:
            errors.append(f"{c}: cf_class {ln['cf_class']!r}")
        o = ln["order"]
        if not (isinstance(o, int) and not isinstance(o, bool)):
            errors.append(f"{c}: order {o!r}")
        if ln["origin"] not in ORIGINS:
            errors.append(f"{c}: origin {ln['origin']!r}")
    assert not errors, f"{fmt}:\n" + "\n".join(errors)


def test_order_unique_within_statement(master):
    fmt, m = master
    seen = {}
    for ln in m["lines"]:
        key = (ln["statement"], ln["order"])
        assert key not in seen, f"{fmt}: order {key} used by {seen[key]} and {ln['code']}"
        seen[key] = ln["code"]


def test_each_listed_statement_has_a_line(master):
    fmt, m = master
    present = {ln["statement"] for ln in m["lines"]}
    for st in m["statements"]:
        if st in DERIVED_STATEMENTS:
            assert any(ln["cf_class"] == "CASH" for ln in m["lines"]), f"{fmt}: CF listed but no CASH line"
        else:
            assert st in present, f"{fmt}: statement {st} listed but has no line"


def test_balance_sheet_has_both_sides(master):
    fmt, m = master
    sides = {ln["side"] for ln in m["lines"] if ln["statement"] == "BS"}
    assert sides == SIDES, f"{fmt}: BS sides present {sides}"


def test_at_least_one_cash_line(master):
    fmt, m = master
    assert any(ln["cf_class"] == "CASH" for ln in m["lines"]), f"{fmt}: no CASH line"


def test_origin_rules(master):
    fmt, m = master
    origins = {ln["origin"] for ln in m["lines"]}
    if fmt == "DIV2":
        # No office source exists for DIV2: lines are drafted, confirmed against the ICAI Division II guidance
        # note (verified-icai), or added in that check. An office origin would be wrong.
        assert "office" not in origins and origins <= {"drafted", "verified-icai", "added"}, \
            f"DIV2 origins must be drafted / verified-icai / added, found {origins}"
    else:
        assert "office" in origins, f"{fmt}: no office line"


# --- Legacy code crosswalk (plan/evidence/S1-legacy-code-crosswalk.json) -------------------------------
# A later stage uses the crosswalk to carry a continuing client's confirmed mappings into the new year, so a
# wrong "map" entry puts a balance on the wrong line. These checks are heuristics on the labels: they catch an
# old net-of-contra or aggregate line pointed at a gross-cost, "Other" or ageing / MSME bucket line.

CROSSWALK = Path(__file__).resolve().parents[2] / "plan" / "evidence" / "S1-legacy-code-crosswalk.json"
CW_ACTIONS = {"map", "manual_review"}
NET_OLD = re.compile(r"net block|\(net\)|opening\s*[-–]\s*closing", re.I)   # net of a contra or of a movement
AGG_OLD = re.compile(r"gross block|[&/]|\band\b", re.I)                          # several items in one old line
OTHER_OLD = re.compile(r"\bother|miscellaneous", re.I)                            # old line was itself a residual
GROSS_NEW = re.compile(r"at cost|gross|^opening stock", re.I)
OTHER_NEW = re.compile(r"^(less:\s*)?others?\b|—\s*others?$", re.I)
BUCKET_NEW = re.compile(r"six months|micro enterprises", re.I)
BUCKET_OLD = re.compile(r"months|msme|micro|\bothers\b", re.I)


def load_crosswalk():
    with open(CROSSWALK, encoding="utf-8") as f:
        return json.load(f)


def test_crosswalk_entries_well_formed_and_targets_exist():
    cw = load_crosswalk()
    assert set(cw["formats"]) <= set(FORMATS)
    errors = []
    for fmt, block in cw["formats"].items():
        codes = {ln["code"] for ln in load(fmt)["lines"]}
        for old, e in block.items():
            where = f"{fmt}/{old}"
            for k in ("old_heading", "old_sub_heading"):
                if not (isinstance(e.get(k), str) and e[k].strip()):
                    errors.append(f"{where}: {k} blank")
            if e.get("action") not in CW_ACTIONS:
                errors.append(f"{where}: action {e.get('action')!r}")
            elif e["action"] == "map":
                if e.get("target") not in codes:
                    errors.append(f"{where}: target {e.get('target')!r} not in {fmt} master")
            else:
                if e.get("target") is not None:
                    errors.append(f"{where}: manual_review must have target null")
                r = e.get("reason")
                if not (isinstance(r, str) and r.strip() and "\n" not in r):
                    errors.append(f"{where}: manual_review needs a one-line reason")
    assert not errors, "\n".join(errors)


def test_crosswalk_no_net_or_aggregate_line_mapped_to_gross_other_or_bucket():
    cw = load_crosswalk()
    errors = []
    for fmt, block in cw["formats"].items():
        lines = {ln["code"]: ln for ln in load(fmt)["lines"]}
        for old, e in block.items():
            if e["action"] != "map":
                continue
            old_sub, new_sub = e["old_sub_heading"], lines[e["target"]]["sub_heading"]
            net_or_agg = bool(NET_OLD.search(old_sub) or AGG_OLD.search(old_sub))
            to_gross = bool(GROSS_NEW.search(new_sub))
            to_other = bool(OTHER_NEW.search(new_sub)) and not OTHER_OLD.search(old_sub)
            if net_or_agg and (to_gross or to_other):
                errors.append(f"{fmt}/{old} {old_sub!r} -> {e['target']} {new_sub!r}")
            if BUCKET_NEW.search(new_sub) and not BUCKET_OLD.search(old_sub):
                errors.append(f"{fmt}/{old} {old_sub!r} -> bucket line {e['target']} {new_sub!r}")
    assert not errors, "map these via action manual_review:\n" + "\n".join(errors)


@pytest.mark.parametrize("fmt,old", [
    ("LLP", "LL_AS010"), ("LLP", "LL_AS011"),      # review finding 2: net block -> gross-cost line
    ("DIV1", "CO_AS001"), ("DIV1", "CO_AS004"),    # review finding 1: all-class gross block -> "Other" class
    ("DIV1", "CO_EX021A"),                         # review finding 3: commission -> bonus and incentives
    ("LLP", "LL_AS015"),                           # review finding 4: unaged receivables -> < 6 months bucket
])
def test_crosswalk_review_findings_are_manual_review(fmt, old):
    e = load_crosswalk()["formats"][fmt][old]
    assert e["action"] == "manual_review" and e["target"] is None
