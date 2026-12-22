"""S5: notes follow the order of items disclosed and show unmapped items blank; face-only mode for small companies;
sequential note numbers; user-designed layouts (starter reproduces the standard, reorder, relabel, nothing can be dropped)."""
import copy

import pytest

from tests.conftest import fresh_data_dir
from tests.test_statements import DIV1_TB, DIV2_TB, _gen, _row, _setup


def _note(out, title):
    return next(n for n in out["notes"] if n["title"] == title)


def test_note_lists_every_item_in_master_order_and_unmapped_items_are_blank():
    with fresh_data_dir():
        from backend import harness, masters_loader
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        out = _gen(harness, eng)
        n = _note(out, "Property, Plant and Equipment")
        master = [ln["sub_heading"] for ln in sorted(masters_loader.master_lines("DIV1"), key=lambda x: x["order"])
                  if ln["heading"] == "Property, Plant and Equipment"]
        assert [r["label"] for r in n["rows"]] == master          # the order of items disclosed
        by = {r["label"]: r for r in n["rows"]}
        assert by["Buildings"]["amount"] is None                   # nothing mapped: blank, not zero
        assert by["Plant and machinery"]["amount"] == 600000.0
        assert n["total"] == n["face"] == 1400000.0


def test_notes_are_numbered_sequentially_and_face_rows_carry_the_same_numbers():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        out = _gen(harness, eng)
        nos = [n["no"] for n in out["notes"]]
        assert nos == list(range(3, 3 + len(nos)))
        face = sorted({r["note"] for k in ("BS", "PL") for r in out["statements"][k]["rows"] if r.get("note")})
        assert face == nos


def test_small_company_face_only_mode_has_no_notes_and_same_numbers():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        full = _gen(harness, eng)
        r = harness.call_as("statements.generate", "t", "maker", {"eng_id": eng, "notes_mode": "none"})
        assert r["notes"] == [] and not any(x.get("note") for x in r["statements"]["BS"]["rows"])
        assert _row(r["statements"]["BS"], "Total assets")["amount"] == _row(full["statements"]["BS"], "Total assets")["amount"]


def test_division_two_balance_sheet_shows_assets_first():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV2_TB, "DIV2")
        rows = _gen(harness, eng)["statements"]["BS"]["rows"]
        assert rows[0]["label"] == "Assets"
        assert [r["label"] for r in rows if r["kind"] == "sec"] == ["Assets", "Equity and liabilities"]


def _strip(rows):
    return [(r["kind"], r["label"], r.get("amount")) for r in rows if r["kind"] in ("line", "total")]


def test_starter_layout_reproduces_the_standard_statements():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        std = _gen(harness, eng)
        spec = harness.call_as("layout.starter", "t", "maker", {"eng_id": eng})["spec"]
        harness.call_as("layout.save", "t", "maker", {"eng_id": eng, "name": "Mine", "spec": spec})
        out = harness.call_as("statements.generate", "t", "maker", {"eng_id": eng, "layout": "Mine"})
        assert not out["blocked"] and out["ties_ok"], out.get("reasons") or [t for t in out["tie_outs"] if not t["ok"]]
        for k in ("BS", "PL"):
            have = {(r["label"]): r["amount"] for r in out["statements"][k]["rows"] if r["kind"] == "line"}
            want = {(r["label"]): r["amount"] for r in std["statements"][k]["rows"] if r["kind"] == "line"}
            for label, amt in want.items():
                assert have[label] == amt, (k, label)
        assert _row(out["statements"]["BS"], "Total assets")["amount"] == 2000000.0


def test_custom_layout_reorders_relabels_and_must_not_drop_a_balance():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        spec = harness.call_as("layout.starter", "t", "maker", {"eng_id": eng})["spec"]
        bs = spec["statements"]["BS"]
        # the office calls share capital "Capital account", wants it last on its side, and keeps no note for cash
        cap = next(i for i in bs if i["type"] == "line" and i["label"] == "Share capital")
        cap["label"] = "Capital account"
        cash = next(i for i in bs if i["type"] == "line" and i["label"] == "Cash and bank balances")
        cash["note"] = False
        harness.call_as("layout.save", "t", "maker", {"eng_id": eng, "name": "Office", "spec": spec})
        out = harness.call_as("statements.generate", "t", "maker", {"eng_id": eng, "layout": "Office"})
        assert not out["blocked"] and out["ties_ok"]
        assert _row(out["statements"]["BS"], "Capital account")["amount"] == 500000.0
        assert _row(out["statements"]["BS"], "Cash and bank balances").get("note") is None
        assert next(n for n in out["notes"] if n["title"] == "Capital account")["rows"][0]["amount"] == 500000.0
        # remove the line that carries trade receivables: the balance would vanish, so generation is refused
        spec2 = copy.deepcopy(spec)
        spec2["statements"]["BS"] = [i for i in spec2["statements"]["BS"] if i.get("label") != "Trade receivables"]
        harness.call_as("layout.save", "t", "maker", {"eng_id": eng, "name": "Broken", "spec": spec2})
        out = harness.call_as("statements.generate", "t", "maker", {"eng_id": eng, "layout": "Broken"})
        assert out["blocked"] and "Trade receivables" in out["reasons"][0]


def test_layout_validation_and_import_rows_and_agent_cannot_save():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        with pytest.raises(ValueError):
            harness.call_as("layout.import_rows", "t", "maker", {"eng_id": eng, "name": "X", "rows": [
                {"statement": "BS", "type": "line", "label": "Bad", "codes": "NOT_A_CODE"}]})
        with pytest.raises(ValueError):                      # a code in two places
            harness.call_as("layout.import_rows", "t", "maker", {"eng_id": eng, "name": "X", "rows": [
                {"statement": "BS", "type": "line", "label": "A", "codes": "CO_EL001"},
                {"statement": "BS", "type": "line", "label": "B", "codes": "CO_EL001"}]})
        with pytest.raises(ValueError):                      # a P&L code on the balance sheet
            harness.call_as("layout.import_rows", "t", "maker", {"eng_id": eng, "name": "X", "rows": [
                {"statement": "BS", "type": "line", "label": "A", "codes": "CO_PL001"}]})
        ok = harness.call_as("layout.import_rows", "t", "maker", {"eng_id": eng, "name": "Imported", "rows": [
            {"statement": "BS", "type": "line", "label": "Capital", "codes": "CO_EL001, CO_EL002", "note": "Y"}]})
        assert ok["ok"]
        assert harness.call_as("layout.list", "t", "agent", {"eng_id": eng})["layouts"][0]["name"] == "Imported"
        with pytest.raises(harness.PermissionDenied):
            harness.call_as("layout.save", "t", "agent", {"eng_id": eng, "name": "Z", "spec": {}})


def test_division_two_starter_layout_reproduces_standard_including_oci():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV2_TB, "DIV2")
        std = _gen(harness, eng)
        spec = harness.call_as("layout.starter", "t", "maker", {"eng_id": eng})["spec"]
        harness.call_as("layout.save", "t", "maker", {"eng_id": eng, "name": "Mine", "spec": spec})
        out = harness.call_as("statements.generate", "t", "maker", {"eng_id": eng, "layout": "Mine"})
        assert not out["blocked"] and out["ties_ok"], out.get("reasons") or [t for t in out["tie_outs"] if not t["ok"]]
        for k in ("BS", "PL", "OCI"):
            have = [(r["label"], r["amount"]) for r in out["statements"][k]["rows"] if r["kind"] == "line" and r["amount"]]
            want = [(r["label"], r["amount"]) for r in std["statements"][k]["rows"] if r["kind"] == "line" and r["amount"]]
            assert have == want, k
