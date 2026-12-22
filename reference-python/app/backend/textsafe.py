"""Text that comes from a model, a Word file or a person is put into report drafts. These characters have meaning to the
report builder (section markers, template tags, [[placeholders]], markdown headings), so they are neutralised first."""
import re

_CTRL = re.compile(r"[\x00-\x08\x0b\x0c\x0e-\x1f​-‏  ﻿]")


def clean(s):
    t = _CTRL.sub("", str(s))
    t = t.replace("<!--", "").replace("-->", "").replace("{{", "{ {").replace("}}", "} }")
    t = t.replace("[[", "[").replace("]]", "]")
    return "\n".join(re.sub(r"^\s*[#>]+\s*", "", line) for line in t.splitlines()).strip()


def clean_template(s):
    """For the office's own Word templates: tags ({{company}}) and [[placeholders]] are theirs and stay; report-builder markers go."""
    return _CTRL.sub("", str(s)).replace("<!--", "").replace("-->", "")
