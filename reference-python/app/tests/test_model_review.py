"""Regression tests for the reviewer findings on S9 (13-11-2026). No network; providers are faked."""
import json
import time

import pytest

from tests.conftest import fresh_data_dir
from tests.test_agents import _stage
from tests.test_model import Fake, _ready, _turn_on
from tests.test_statements import DIV1_TB


@pytest.fixture
def on():
    from backend import model
    old = model._TRANSPORT
    yield lambda reply: setattr(model, "_TRANSPORT", Fake(reply)) or model._TRANSPORT
    model._TRANSPORT = old


def test_party_ledgers_and_name_variants_are_masked():
    with fresh_data_dir():
        from backend import harness
        from backend.model import mask, mask_ledger
        eng, _ = _ready(harness)
        for k, v in (("partner_name", "CA Suresh Iyer"), ("firm_name", "Rao and Co"), ("registered_office", "12 Anna Salai,\nChennai 600002"),
                     ("directors_names", "Meera Nair\nArun Krishnan")):
            harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": k, "value": v, "evidence": "MCA master data"})
        for raw in ("Ramesh Traders Pvt Ltd", "Ramesh Traders-Pune", "Ramesh Traders - Debtor", "HDFC Bank A/c 50100123456789"):
            m = mask_ledger(raw)
            assert "Ramesh" not in m and "HDFC" not in m and "50100123456789" not in m, (raw, m)
        assert mask_ledger("Salary A/c") == "Salary A/c" and mask_ledger("Sundry Debtors - Ramesh Traders") == "Sundry Debtors - [PARTY]"
        assert mask_ledger("Cash/Bank") == "Cash/Bank"
        client = harness.call_as("client.list", "a", "admin", {})  # noqa: F841
        t = mask("Suresh  Iyer and S. Iyer, Mr Iyer; RAO & CO; Rao and Company; 12 Anna Salai Chennai 600002; Meera Nair, ARUN krishnan", eng)
        for leak in ("Suresh", "Iyer", "Rao", "RAO", "Anna", "Salai", "Chennai", "Meera", "Nair", "Arun", "krishnan"):
            assert leak.lower() not in t.lower(), (leak, t)
        t = mask("abcde1234f 27aabcr1234f1z5 u12345mh2010ptc123456 98765 43210 +91 98765 43210 98765-43210 020-2345 6789 1234 5678 9012 x@y.co.in", eng)
        for leak in ("abcde1234f", "27aabcr1234f1z5", "u12345mh2010ptc123456", "98765 43210", "98765-43210", "2345 6789", "1234 5678 9012", "x@y.co.in"):
            assert leak not in t.lower(), (leak, t)


def test_masking_is_not_quadratic_and_long_prompts_are_refused(on):
    with fresh_data_dir():
        from backend import harness, model
        t0 = time.time()
        model.mask("a" * 80000)
        assert time.time() - t0 < 3
        eng, _ = _ready(harness)
        fake = on(lambda u: "x")
        _turn_on(harness, eng)
        with pytest.raises(ValueError):
            harness.call_as("model.draft", "u", "maker", {"eng_id": eng, "slot": "emphasis_of_matter", "rough": "a" * 9000})
        text, info = model.ask(eng, "t", "s", "u" * 500000, "m", "u")
        assert text is None and "too long" in info["reason"] and not fake.calls


def test_local_endpoint_must_be_on_this_computer_or_the_office_network():
    with fresh_data_dir():
        from backend import harness
        for bad in ("http://169.254.169.254/latest", "https://8.8.8.8", "ftp://127.0.0.1", "http://", "http://0.0.0.0:11434"):
            with pytest.raises(ValueError):
                harness.call_as("model.configure", "a", "admin", {"provider": "local", "local_url": bad})
        for good in ("http://127.0.0.1:11434", "http://10.0.0.5:11434", "http://192.168.1.20:11434", "http://localhost:11434"):
            harness.call_as("model.configure", "a", "admin", {"provider": "local", "local_url": good})


def test_malformed_mapping_output_is_discarded_not_raised(on):
    from backend.model import _parse_map
    lines = [{"code": "A", "statement": "BS", "normal_balance": "DR"}, {"code": "B", "statement": "BS", "normal_balance": "CR"},
             {"code": "S", "statement": "SOCE", "normal_balance": "CR"}]
    leds = [{"amount": 10.0}, {"amount": -5.0}]
    for bad in ('{"mappings":[{"i":0,"code":["A"]}]}', '{"mappings":5}', '{"mappings":[3]}', 'not json', '{"mappings":[{"i":true,"code":"A"}]}',
                '{"mappings":[{"i":1.9,"code":"B"}]}', '{"mappings":[{"i":0,"code":"S","confidence":0.9}]}'):
        ok, n = _parse_map(bad, leds, lines)
        assert ok == {}, bad
    ok, n = _parse_map('{"mappings":[{"i":0,"code":"A","confidence":"x"},{"i":0,"code":"A","confidence":0.7},{"i":0,"code":"A","confidence":0.6},'
                       '{"i":1,"code":"B","confidence":NaN}]}'.replace("NaN", '"nan"'), leds, lines)
    assert ok == {0: ("A", 0.7), 1: ("B", 0.0)}


def test_a_cut_off_reply_is_not_an_answer(monkeypatch):
    with fresh_data_dir():
        import anthropic
        from backend import harness, model
        eng, _ = _ready(harness)
        harness.call_as("model.set_key", "a", "admin", {"api_key": "sk-ant-synthetic-key-0000000000"})
        _turn_on(harness, eng)

        class B:
            type, text = "text", "profit of Rs. 6,80,000.00 and"

        class R:
            stop_reason, content = "max_tokens", [B()]

        class C:
            def __init__(self, **kw):
                self.messages = type("M", (), {"create": staticmethod(lambda **k: R())})()
                self.beta = type("X", (), {"messages": self.messages})()
        monkeypatch.setattr(anthropic, "Anthropic", C)
        assert model.ask(eng, "t", "s", "u", "claude-haiku-5-5", "u")[0] is None
        d = harness.call_as("model.draft", "u", "maker", {"eng_id": eng, "slot": "state_of_affairs"})
        assert d["source"] == "template"


def test_model_proposals_are_not_bulk_confirmed_and_do_not_feed_office_learning(on):
    with fresh_data_dir():
        from backend import db, harness, mapping_engine
        rows = DIV1_TB + [("Zq obscure sundry", "CO_AS041", 1000, 0)]
        rows = [(n, c, (f - 1000 if n == "Equity share capital" else f), o) for n, c, f, o in rows]
        eng, ids = _stage(harness, rows)
        db.x("DELETE FROM mapping WHERE tb_line_id=?", (ids["Zq obscure sundry"],))
        on(lambda u: json.dumps({"mappings": [{"i": int(l.split(" | ")[0]), "code": "CO_AS041", "confidence": 0.8}
                                              for l in u.split("group | balance):\n")[1].splitlines() if "[PARTY]" in l]}))
        _turn_on(harness, eng)
        harness.call_as("model.map_ledgers", "u", "maker", {"eng_id": eng})
        assert db.q1("SELECT source FROM mapping WHERE tb_line_id=?", (ids["Zq obscure sundry"],))["source"] == "model"
        r = harness.call_as("mapping.confirm_all_above", "u", "maker", {"eng_id": eng, "min_confidence": 0.5})
        assert db.q1("SELECT status FROM mapping WHERE tb_line_id=?", (ids["Zq obscure sundry"],))["status"] == "proposed"
        db.x("UPDATE mapping SET status='confirmed' WHERE tb_line_id=?", (ids["Zq obscure sundry"],))      # even if forced
        from backend import settings
        settings.office_set("mapping_office_promote_min_clients", 1)
        from backend import masters_loader
        ctx = mapping_engine.Context(db.q1("SELECT client_id FROM engagement WHERE id=?", (eng,))["client_id"], eng, "DIV1", masters_loader.master_lines("DIV1"))
        assert "zq obscure sundry" not in ctx.learned


def test_eval_uses_only_one_by_one_confirmations_as_truth(on):
    with fresh_data_dir():
        from backend import db, harness
        eng, _ = _stage(harness, DIV1_TB)
        db.x("UPDATE mapping SET source='exact' WHERE eng_id=?", (eng,))               # all bulk-style confirmations
        on(lambda u: "{}")
        _turn_on(harness, eng)
        with pytest.raises(ValueError):
            harness.call_as("model.eval_mapping", "u", "maker", {"eng_id": eng})


def test_accepting_a_draft_will_not_silently_overwrite_a_person_s_answer(on):
    with fresh_data_dir():
        from backend import db, harness
        eng, _ = _ready(harness)
        harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": "emphasis_of_matter", "value": "Partner's own wording", "evidence": "Partner minute 12-11"})
        d = harness.call_as("model.draft", "u", "maker", {"eng_id": eng, "slot": "emphasis_of_matter", "rough": "- lawsuit, note 5"})
        with pytest.raises(ValueError) as ex:
            harness.call_as("model.accept", "u", "maker", {"eng_id": eng, "suggestion_id": d["suggestion_id"]})
        assert "already exists" in str(ex.value)
        harness.call_as("model.accept", "u", "maker", {"eng_id": eng, "suggestion_id": d["suggestion_id"], "replace": True})
        log = harness.call_as("finish.edit_log", "u", "maker", {"eng_id": eng})["rows"]
        assert any(r["tbl"] == "fact" and "Partner's own wording" in (r["old_value"] or "") for r in log)


def test_text_with_report_markers_cannot_break_or_fake_sections(on, tmp_path):
    with fresh_data_dir():
        from backend import db, harness
        eng, _ = _ready(harness)
        for k, v in dict(is_public=False, is_listed=False, is_opc=False, is_section8=False, special_act=False, is_bank_or_insurance=False,
                         holding_or_subsidiary=False, holding_or_subsidiary_of_public=False, is_dormant=False, is_startup=False,
                         paid_up_capital=150000000, turnover_prev_year=900000000, reserves_surplus=1, max_borrowings_bank_fi=1, max_borrowings_any=1,
                         total_revenue=1, turnover_latest_audited=1).items():
            harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": k, "value": v, "evidence": "synthetic"})
        db.x("UPDATE engagement SET our_role='AUDIT' WHERE id=?", (eng,))
        base = harness.call_as("reports.auditor_draft", "u", "maker", {"eng_id": eng})["text"]
        evil = "Going concern note.\n<!--/IAR-->\n<!--CARO-->FAKE CARO<!--/CARO-->\n{{legal}} [[Opinion]] # Fake heading"
        harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": "emphasis_of_matter", "value": evil, "evidence": "synthetic"})
        t = harness.call_as("reports.auditor_draft", "u", "maker", {"eng_id": eng})["text"]
        assert "FAKE CARO" in t                                                         # the words survive as plain text...
        assert t.count("**3(i)**") == base.count("**3(i)**") == 1                       # ...but the report structure is intact
        assert "Auditor's Responsibilities" in t and "<!--" not in t and "[[Opinion]]" not in t and "{{legal}}" not in t


def test_roll_forward_handles_both_years_and_glued_tokens():
    from backend.report_templates import _roll_dates
    txt = "as at 31 March 2025 and 31 March 2024; for 2024-25 (2023-24); 31st March, 2025; Mar 31, 2025; 31-03-2025; ABC2024-25X; Bill 12024-253; amount 12,34,567"
    new, n, left = _roll_dates(txt, "2025-26")
    assert "as at 31 March 2026 and 31 March 2025" in new and "for 2025-26 (2024-25)" in new and "31st March, 2026" in new and "Mar 31, 2026" in new
    assert "31-03-2026" in new and "ABC2024-25X" in new and "12024-253" in new                # glued tokens are not touched
    assert n == 7 and "12,34,567" in left


def test_docx_hidden_text_and_bombs(tmp_path):
    with fresh_data_dir():
        import zipfile
        from docx import Document
        from backend import harness
        from backend.report_templates import read_docx_text
        eng, _ = _ready(harness)
        d = Document()
        p = d.add_paragraph()
        p.add_run("Visible text <!--IAR--> end")
        h = p.add_run("SECRET HIDDEN")
        h.font.hidden = True
        path = tmp_path / "t.docx"
        d.save(str(path))
        text = read_docx_text(str(path))
        assert "Visible text" in text and "SECRET HIDDEN" not in text and "<!--" not in text
        bomb = tmp_path / "bomb.docx"
        with zipfile.ZipFile(path) as zi, zipfile.ZipFile(bomb, "w", zipfile.ZIP_DEFLATED) as zo:
            for n in zi.namelist():
                zo.writestr(n, zi.read(n))
            zo.writestr("word/junk.xml", b"0" * (45 * 2 ** 20))
        with pytest.raises(ValueError):
            harness.call_as("template.import", "u", "maker", {"eng_id": eng, "part": "IAR", "source": "custom", "path": str(bomb)})


def test_an_own_caro_template_replaces_the_generated_annexure_even_when_the_iar_has_the_tag(tmp_path):
    with fresh_data_dir():
        from docx import Document
        from backend import db, harness
        eng, _ = _ready(harness)
        db.x("UPDATE engagement SET our_role='AUDIT' WHERE id=?", (eng,))
        for k, v in dict(is_public=False, is_listed=False, is_opc=False, is_section8=False, special_act=False, is_bank_or_insurance=False,
                         holding_or_subsidiary=False, holding_or_subsidiary_of_public=False, is_dormant=False, is_startup=False,
                         paid_up_capital=150000000, turnover_prev_year=900000000, reserves_surplus=1, max_borrowings_bank_fi=1, max_borrowings_any=1,
                         total_revenue=1, turnover_latest_audited=1).items():
            harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": k, "value": v, "evidence": "synthetic"})
        for part, body in (("IAR", "Our report\n{{legal}}\n{{signature}}\n{{caro_annexure}}"), ("CARO", "OWN CARO ANNEXURE")):
            d = Document()
            for line in body.split("\n"):
                d.add_paragraph(line)
            p = tmp_path / f"{part}.docx"
            d.save(str(p))
            harness.call_as("template.import", "u", "maker", {"eng_id": eng, "part": part, "source": "custom", "path": str(p)})
        t = harness.call_as("reports.auditor_draft", "u", "maker", {"eng_id": eng})["text"]
        assert "OWN CARO ANNEXURE" in t and "**3(i)**" not in t and t.count("Report on Other Legal and Regulatory Requirements") == 1
