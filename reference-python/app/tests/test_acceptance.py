"""S11 acceptance (back end): a Division II (Ind AS) company goes from a folder to a signed-off, exported, rolled-over pack
through the same gates a person would use. The Division I case is in test_agents.py and test_finish.py. SYNTHETIC data only."""
import csv
import os

from tests.conftest import fresh_data_dir
from tests.test_statements import DIV2_PY, DIV2_TB


def test_division_two_company_end_to_end(tmp_path, monkeypatch):
    with fresh_data_dir():
        from backend import db, harness
        from tests import test_agents as ta
        monkeypatch.setattr(ta, "KNOWN", {n: c for n, c, _, _ in DIV2_TB})
        c = harness.call_as("client.create", "t", "admin", {"name": "Ind AS Acceptance Co"})
        eng = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type="COMPANY", division="DIV2",
                           fy="2025-26", our_role="AUDIT")["eng_id"]
        d = tmp_path / "incoming"
        d.mkdir()
        with open(d / "SYNTHETIC_TB.csv", "w", newline="", encoding="utf-8") as fh:
            w = csv.writer(fh)
            w.writerow(["Ledger", "Final Closing CY", "Prev Year Figure"])
            for name, code, fin, _ in DIV2_TB:
                w.writerow([name, fin, DIV2_PY.get(name, 0)])
        for kw in (dict(description="Plant", cost_open=1500000, accdep_open=100000, method="NONE", life_years=0),):
            from tests.test_fixedassets import A
            harness.call_as("fa.save_asset", "u", "maker", {"eng_id": eng, "asset": A(**kw)})
        r = ta._drive(harness, eng, str(d))
        assert r["complete"], r
        out = harness.call_as("statements.generate", "u", "maker", {"eng_id": eng})
        assert out["ties_ok"] and set(out["statements"]) == {"BS", "PL", "OCI", "SOCE", "CF"}
        rows = out["statements"]["BS"]["rows"]
        assert rows[0]["label"] == "Assets"                                           # Schedule III Division II shows assets first
        assert harness.call_as("finish.signoff", "d", "checker", {"eng_id": eng})["by"] == "d"
        for fmt in ("xlsx", "docx", "pdf"):
            x = harness.call_as("finish.export", "u", "maker", {"eng_id": eng, "fmt": fmt})
            assert os.path.getsize(x["path"]) > 2000 and x["signed_off"]
        new = harness.call_as("finish.rollover", "u", "maker", {"eng_id": eng})["eng_id"]
        nxt = harness.call_as("statements.generate", "u", "maker", {"eng_id": new})
        assert not nxt["blocked"]
        pl = lambda o: next(r for r in o["statements"]["PL"]["rows"] if r["label"] == "Profit for the year")  # noqa: E731
        assert pl(nxt)["py_amount"] == pl(out)["amount"]                              # next year's prior year = this year's closing
        assert db.q1("SELECT COUNT(*) n FROM finding WHERE eng_id=? AND status='open'", (eng,))["n"] == 0
