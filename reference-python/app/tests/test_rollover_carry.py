"""Rollover carries last year's profit (and OCI for Division II) into the opening reserves / capital / general fund, so
opening = prior closing + prior profit after tax in every format family. All data is SYNTHETIC."""
import csv

import pytest

from tests.conftest import fresh_data_dir
from tests.test_noncorporate import CASES, _setup as _setup_nc
from tests.test_statements import DIV1_TB, DIV2_TB, _setup as _setup_co

# format -> (entity_type, heading codes that receive the carry: the profit target and, where the master folds
# movement lines into it, the whole account)
TARGETS = {
    "DIV1": {"CO_EL007"},
    "DIV2": {"IA_EL006"},
    "LLP": {"LL_EL006"},
    "PARTNERSHIP": {"PT_EL002", "NC_EL002", "NC_AS003"},
    "PROPRIETORSHIP": {"NC_EL001", "PR_EL007", "NC_EL002", "NC_AS003"},
    "AOP_BOI": {"AO_EL001", "AO_EL016"},
    "NPO": {"TR_EL002"},
}


def _build(harness, key):
    if key in ("DIV1", "DIV2"):
        return _setup_co(harness, DIV1_TB if key == "DIV1" else DIV2_TB, key)[0]
    return _setup_nc(harness, key)[0]


def _norm_sum(eng, codes, col, fmt):
    """Normal-direction value of the lines in `codes` (opening or final closing column)."""
    from backend import db, masters_loader, statements
    lines = {ln["code"]: ln for ln in masters_loader.master_lines(fmt)}
    total = 0.0
    for t in db.q("SELECT t.*, m.code FROM tb_line t JOIN mapping m ON m.tb_line_id=t.id WHERE t.eng_id=?", (eng,)):
        if t["code"] in codes:
            ln = lines[t["code"]]
            sign = 1 if (ln.get("normal_balance") or "DR") == "DR" else -1
            total += float(t[col] or 0) * sign * statements._gs(ln)
    return round(total, 2)


@pytest.mark.parametrize("key", list(TARGETS))
def test_opening_reserve_is_prior_closing_plus_prior_profit(key):
    with fresh_data_dir():
        from backend import db, harness, masters_loader
        eng = _build(harness, key)
        out = harness.call_as("statements.generate", "u", "maker", {"eng_id": eng})
        assert not out["blocked"], out.get("reasons")
        profit = out["totals"]["profit_for_year"]
        assert profit != 0
        e = db.q1("SELECT entity_type, division FROM engagement WHERE id=?", (eng,))
        fmt = masters_loader.format_for_engagement(e["entity_type"], e["division"])
        py_close = _norm_sum(eng, TARGETS[key], "final_closing", fmt)
        db.x("UPDATE engagement SET status='locked' WHERE id=?", (eng,))
        r = harness.call_as("finish.rollover", "u", "maker", {"eng_id": eng})
        new = r["eng_id"]
        assert r["profit_carried"] == profit
        assert _norm_sum(new, TARGETS[key], "opening", fmt) == round(py_close + profit, 2)
        # the prior-year column still ties: the comparative profit and balance sheet are unchanged
        assert _norm_sum(new, TARGETS[key], "py_final", fmt) == py_close


def test_division_ii_oci_goes_to_its_reserve():
    with fresh_data_dir():
        from backend import db, harness
        eng = _build(harness, "DIV2")
        out = harness.call_as("statements.generate", "u", "maker", {"eng_id": eng})
        oci = next(r for r in out["statements"]["OCI"]["rows"] if r["label"] == "Other comprehensive income for the year")["amount"]
        assert oci == 30000.0
        db.x("UPDATE engagement SET status='locked' WHERE id=?", (eng,))
        new = harness.call_as("finish.rollover", "u", "maker", {"eng_id": eng})["eng_id"]
        assert _norm_sum(new, {"IA_EL013"}, "opening", "DIV2") == oci     # remeasurement of defined benefit plans
        assert _norm_sum(new, {"IA_EL054"}, "opening", "DIV2") == 0
        assert _norm_sum(new, {"IA_EL006"}, "opening", "DIV2") == round(80000 + out["totals"]["profit_for_year"], 2)


def test_opening_survives_the_next_years_trial_balance_import(tmp_path):
    with fresh_data_dir():
        from backend import db, harness
        eng = _build(harness, "DIV1")
        out = harness.call_as("statements.generate", "u", "maker", {"eng_id": eng})
        profit = out["totals"]["profit_for_year"]
        db.x("UPDATE engagement SET status='locked' WHERE id=?", (eng,))
        new = harness.call_as("finish.rollover", "u", "maker", {"eng_id": eng})["eng_id"]
        d = tmp_path / "next"
        d.mkdir()
        with open(d / "SYNTHETIC_TB.csv", "w", newline="", encoding="utf-8") as fh:
            w = csv.writer(fh)
            w.writerow(["Ledger", "Final Closing CY"])
            for name, code, fin, _ in DIV1_TB:
                w.writerow([name, fin])
        harness.call_as("intake.run", "u", "maker", {"eng_id": new, "folder": str(d)})
        assert _norm_sum(new, {"CO_EL007"}, "opening", "DIV1") == profit
        assert _norm_sum(new, {"CO_EL006"}, "opening", "DIV1") == 120000.0
