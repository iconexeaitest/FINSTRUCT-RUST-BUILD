"""Trial balance readers: CSV, XLSX (generic and the office layout), Tally XML.

Sign convention used everywhere in this module and stored in `tb_line`: amounts are POSITIVE for a debit
balance, NEGATIVE for a credit balance - the same convention the office's own workbook uses (credit shown in
brackets). `debit` / `credit` / `adj_debit` / `adj_credit` hold unsigned movement or adjustment amounts (as in
the office layout's "Debit Transactions" / "Credit Transactions" / "Adj Debit" / "Adj Credit" columns);
`opening` / `closing` / `final_closing` are signed balances. Where a column is missing, the signed balance is
derived: `closing = opening + debit - credit`, `final_closing = closing + adj_debit - adj_credit`.

Money is parsed and summed as decimal.Decimal and only converted to float for storage. An amount that cannot be
read exactly is never turned into 0: the whole load fails with `TBParseError`, listing every row and cell.

No statutory figure lives here; `BALANCE_TOLERANCE` is only the default of the office setting
`tb_balance_tolerance` (a rounding allowance, not a threshold from rules.json).
"""
import csv
import io
import math
import re
import xml.etree.ElementTree as ET
import zipfile
from decimal import Decimal, InvalidOperation

BALANCE_TOLERANCE = Decimal("1.00")  # rupee; default of the office setting `tb_balance_tolerance`
DEFAULT_MAX_ROWS = 100_000

_SUMMARY_NAME = re.compile(
    r"^(sub\s*total|grand\s+total|totals?|check\s+totals?|(carried|brought)\s+(forward|down)|c\s*/\s*f|b\s*/\s*f)$"
    r"|^total\b|^sub\s*total\b|^net\b", re.IGNORECASE)

BALANCING_LINE_PATTERN = re.compile(
    r"^(current\s+year\s+)?(loss|profit|surplus|deficit)(\s+(transfer|for\s+the\s+year))?$|"
    r"^p\s*&?\s*l\s+transfer|^profit\s*&?\s*loss\s+transfer", re.IGNORECASE)

# role -> normalised header text this role is recognised by. "move" roles are year movement (unsigned);
# "bal" roles are a closing balance split across two columns (also unsigned per column; net = debit_bal - credit_bal).
ROLE_HEADERS = {
    "ledger": {"ledger", "account", "particulars", "name", "description", "account name", "accountname",
               "ledger name", "particulars name", "name as per books tb", "name as per books"},
    "group": {"group", "category", "parent", "type", "nature", "accounttype", "head", "grouping",
              "sch iii sub heading", "mapping", "sub type", "subtype", "sub heading"},
    "opening": {"opening balance", "opening", "ob", "opening bal"},
    "debit_move": {"debit transactions", "debit movement", "dr transactions", "transactions debit"},
    "credit_move": {"credit transactions", "credit movement", "cr transactions", "transactions credit"},
    "debit_bal": {"debit", "dr", "debit amount", "debit balance", "closing debit"},
    "credit_bal": {"credit", "cr", "credit amount", "credit balance", "closing credit"},
    "closing": {"closing bal book", "closing balance book", "closing", "closing balance", "balance", "net",
                "amount", "closing bal", "net amount", "cy net"},
    "adj_debit": {"adj debit", "adjustment debit", "adj dr", "adj debit amount"},
    "adj_credit": {"adj credit", "adjustment credit", "adj cr", "adj credit amount"},
    "final_closing": {"final closing cy", "final closing", "final closing current year", "closing cy",
                       "final closing balance"},
    "master_code": {"ref code", "ref", "master code", "line code", "fs code", "mapped code", "master ref",
                    "master line code"},
    "py_net": {"py", "previous", "prev year", "last year", "prior year", "py amount", "py net",
               "prev year figure", "previous year", "py closing"},
}
# a bare "Debit"/"Credit" next to an Opening column is the year's movement, not a closing balance
_PLAIN_DR_CR = {"debit", "dr", "debit amount", "credit", "cr", "credit amount"}
# first match wins when a header could plausibly mean more than one role
ROLE_ORDER = ["ledger", "master_code", "group", "opening", "debit_move", "credit_move", "final_closing", "closing",
              "adj_debit", "adj_credit", "debit_bal", "credit_bal", "py_net"]
AMOUNT_ROLES = ("opening", "debit_move", "credit_move", "closing", "adj_debit", "adj_credit", "final_closing",
                "debit_bal", "credit_bal")


class AmountParseError(ValueError):
    pass


class TBParseError(ValueError):
    """The TB could not be read exactly. `.errors` = [{"row", "column", "value", "reason"}, ...] - every cell."""

    def __init__(self, errors):
        self.errors = errors
        shown = "; ".join(f"row {e['row']}, {e['column']}: {e['value']!r} ({e['reason']})" for e in errors[:10])
        more = f" (+{len(errors) - 10} more)" if len(errors) > 10 else ""
        super().__init__(f"{len(errors)} cell(s) could not be read: {shown}{more}")


class TBTooLarge(ValueError):
    pass


def normalise_header(s):
    s = (s or "").strip().lower()
    s = re.sub(r"[^\w\s]", " ", s)
    return re.sub(r"\s+", " ", s).strip()


def detect_columns(headers):
    """headers -> (col_map role->index, confident bool). Each header gets at most one role."""
    norm = [normalise_header(h) for h in headers]
    col_map = {}
    for role in ROLE_ORDER:
        wanted = ROLE_HEADERS[role]
        for i, h in enumerate(norm):
            if h in wanted and i not in col_map.values():
                col_map[role] = i
                break
    if ("opening" in col_map and "debit_move" not in col_map and "credit_move" not in col_map
            and "debit_bal" in col_map and "credit_bal" in col_map
            and norm[col_map["debit_bal"]] in _PLAIN_DR_CR and norm[col_map["credit_bal"]] in _PLAIN_DR_CR):
        col_map["debit_move"] = col_map.pop("debit_bal")
        col_map["credit_move"] = col_map.pop("credit_bal")
    has_closing = "closing" in col_map or "final_closing" in col_map
    has_bal_pair = "debit_bal" in col_map and "credit_bal" in col_map
    has_move_and_opening = "debit_move" in col_map and "credit_move" in col_map and "opening" in col_map
    confident = "ledger" in col_map and (has_closing or has_bal_pair or has_move_and_opening)
    return col_map, confident


# ---------------------------------------------------------------------------------------------- amounts
_CURRENCY = ("₹", "Rs.", "Rs", "INR")
_DASHES = {"-", "--", "–", "—"}
_LABEL_PREFIX = re.compile(r"^(credit|debit|cr|dr)\.?\s*(.*)$", re.IGNORECASE)
_LABEL_SUFFIX = re.compile(r"^(.*?)\s*(credit|debit|cr|dr)\.?$", re.IGNORECASE)


def _digits_ok(body):
    """Plain digits, western (1,234,567) or Indian (12,34,567) grouping with ',' or ' ', optional .decimals."""
    if body.count(".") > 1:
        return False
    int_part, _, dec = body.partition(".")
    if "." in body and not re.fullmatch(r"\d+", dec):
        return False
    if int_part == "":
        return "." in body
    if re.fullmatch(r"\d+", int_part):
        return True
    for sep, other in ((",", " "), (" ", ",")):
        if sep in int_part and other not in int_part:
            e = re.escape(sep)
            return bool(re.fullmatch(rf"\d{{1,3}}(?:{e}\d{{3}})+", int_part)
                        or re.fullmatch(rf"\d{{1,2}}(?:{e}\d{{2}})*{e}\d{{3}}", int_part))
    return False


def parse_amount_ex(v):
    """-> (Decimal signed, labelled). Positive = debit, negative = credit. `labelled` is True when the text itself
    said Dr/Cr (so a caller's sign convention must not be applied on top). Blank and a bare dash are 0.
    Raises AmountParseError for anything that is not read exactly (N/A, nan, inf, 1.234,56, 12,34, ...)."""
    if v is None:
        return Decimal(0), False
    if isinstance(v, bool):
        raise AmountParseError("not a number")
    if isinstance(v, Decimal):
        if not v.is_finite():
            raise AmountParseError("not a finite number")
        return v, False
    if isinstance(v, (int, float)):
        if isinstance(v, float) and not math.isfinite(v):
            raise AmountParseError("not a finite number")
        return Decimal(repr(v)), False
    s = str(v).replace("−", "-").replace(" ", " ").replace(" ", " ").replace(" ", " ").strip()
    for p in _CURRENCY:
        s = s.replace(p, "")
    s = s.strip()
    if not s or s in _DASHES:
        return Decimal(0), False
    label = None
    m = _LABEL_PREFIX.match(s)
    if m and m.group(2) and re.match(r"^[\d(.\-+]", m.group(2)):
        label, s = m.group(1).lower(), m.group(2).strip()
    m = _LABEL_SUFFIX.match(s)
    if m and m.group(1):
        if label:
            raise AmountParseError("two Dr/Cr markers")
        label, s = m.group(2).lower(), m.group(1).strip()
    bracket = False
    if s.startswith("(") or s.endswith(")"):
        if not (s.startswith("(") and s.endswith(")")):
            raise AmountParseError("unbalanced bracket")
        bracket, s = True, s[1:-1].strip()
    lead = s.startswith(("-", "+"))
    trail = s.endswith(("-", "+"))
    if lead and trail:
        raise AmountParseError("two signs")
    minus = (lead and s[0] == "-") or (trail and s[-1] == "-")
    if lead:
        s = s[1:].strip()
    if trail:
        s = s[:-1].strip()
    if not _digits_ok(s):
        raise AmountParseError("not a plain amount (check digit grouping and decimal point)")
    try:
        d = Decimal(s.replace(",", "").replace(" ", ""))
    except InvalidOperation:
        raise AmountParseError("not a number") from None
    if not d.is_finite():
        raise AmountParseError("not a finite number")
    credit_mark = label in ("cr", "credit")
    debit_mark = label in ("dr", "debit")
    if label and minus:
        raise AmountParseError("a minus sign together with Dr/Cr is ambiguous")
    if bracket and minus:
        raise AmountParseError("brackets together with a minus sign are ambiguous")
    if bracket and debit_mark:
        raise AmountParseError("brackets together with Dr are ambiguous")
    negative = minus or bracket or credit_mark
    return (-d if negative else d), bool(label)


def parse_amount_decimal(v):
    return parse_amount_ex(v)[0]


def parse_amount_signed(v):
    """Float view of `parse_amount_decimal`; raises AmountParseError on anything not read exactly."""
    return float(parse_amount_decimal(v))


def parse_amount_unsigned(v):
    return abs(parse_amount_signed(v))


def _is_blank_cell(v):
    return v is None or (isinstance(v, str) and not v.strip())


def is_summary_row(name):
    n = re.sub(r"\s+", " ", re.sub(r"^[^\w]+|[^\w]+$", "", name.strip()))
    return bool(_SUMMARY_NAME.search(n))


# ---------------------------------------------------------------------------------------------- readers
def _check_rows(count, max_rows, what):
    if max_rows is not None and count > max_rows:
        raise TBTooLarge(f"{what} has more than {max_rows:,} rows, the limit set by the office setting "
                         f"intake_max_rows. Split the file or raise the limit.")


def read_xlsx(path, sheet=None, max_rows=None, max_uncompressed=None):
    """-> (headers, data_rows, sheet_names, chosen_sheet). Default sheet = the first one whose first row has a
    recognisable ledger / amount header, else the first sheet."""
    from openpyxl import load_workbook
    if max_uncompressed:
        with zipfile.ZipFile(path) as z:
            if sum(i.file_size for i in z.infolist()) > max_uncompressed:
                raise TBTooLarge("The workbook expands to far more data than its file size suggests; refusing to read it.")
    wb = load_workbook(path, read_only=True, data_only=True)
    try:
        names = list(wb.sheetnames)
        if sheet is not None:
            if sheet not in names:
                raise ValueError(f"No sheet named {sheet!r}; the workbook has: {', '.join(names)}")
            chosen = sheet
        else:
            chosen = names[0]
            for n in names:
                first = next(wb[n].iter_rows(min_row=1, max_row=1, values_only=True), None)
                if first and detect_columns([str(c or "") for c in first])[1]:
                    chosen = n
                    break
        rows = []
        for r in wb[chosen].iter_rows(values_only=True):
            rows.append(r)
            _check_rows(len(rows) - 1, max_rows, f"Sheet {chosen!r}")
    finally:
        wb.close()
    if not rows:
        return [], [], names, chosen
    return [str(c or "") for c in rows[0]], rows[1:], names, chosen


def read_csv(path, max_rows=None):
    with open(path, "rb") as f:
        raw = f.read()
    text = raw.decode("utf-8-sig", errors="replace")
    try:
        dialect = csv.Sniffer().sniff(text[:4096], delimiters=",\t;|")
    except csv.Error:
        dialect = csv.excel
    rows = []
    for r in csv.reader(io.StringIO(text), dialect):
        rows.append(r)
        _check_rows(len(rows) - 1, max_rows, "The file")
    if not rows:
        return [], []
    return rows[0], rows[1:]


def sniff(path, filename=None, sheet=None, max_rows=None, max_uncompressed=None):
    """Headers + up to 8 sample rows + the auto column map, for the wizard or for detect_and_parse."""
    name = (filename or path).lower()
    sheets, chosen = None, None
    if name.endswith((".xlsx", ".xls")):
        headers, rows, sheets, chosen = read_xlsx(path, sheet, max_rows, max_uncompressed)
    elif name.endswith((".csv", ".txt")):
        headers, rows = read_csv(path, max_rows)
    else:
        return None
    col_map, confident = detect_columns(headers)
    sample = [[("" if c is None else c) for c in r] for r in rows[:8]]
    return {"headers": headers, "sample_rows": sample, "auto_col_map": col_map, "confident": confident,
            "all_rows": rows, "sheets": sheets, "sheet": chosen}


# ---------------------------------------------------------------------------------------------- parsing
def _parse_rows(headers, data_rows, col_map, include_names=None, tolerance=BALANCE_TOLERANCE):
    """-> (tb_rows, warnings, excluded, diff Decimal). Raises TBParseError listing every unreadable cell."""
    li = col_map.get("ledger")
    out, warnings, excluded, errors = [], [], [], []
    current_group = None
    seen = {}
    skipped_balancing = 0
    mismatches = []
    include = {n.strip().lower() for n in (include_names or [])}
    diff = Decimal(0)
    for idx, row in enumerate(data_rows):
        row_no = idx + 2  # the header is row 1 in the source file
        row = list(row)
        if li is None or li >= len(row):
            continue
        name = ("" if row[li] is None else str(row[li])).strip()
        if not name:
            continue
        if is_summary_row(name) and name.lower() not in include:
            excluded.append({"row": row_no, "name": name})
            continue

        def cell(role):
            i = col_map.get(role)
            return row[i] if i is not None and i < len(row) else None

        amount_roles = [r for r in AMOUNT_ROLES if r in col_map]
        if amount_roles and all(_is_blank_cell(cell(r)) for r in amount_roles):
            current_group = name  # a group heading row: no amounts, carries forward as the group
            continue

        def amt(role):
            try:
                return parse_amount_decimal(cell(role))
            except AmountParseError as ex:
                hdr = headers[col_map[role]] if col_map[role] < len(headers) else role
                errors.append({"row": row_no, "column": str(hdr) or role, "value": str(cell(role)),
                               "reason": str(ex), "ledger": name})
                return Decimal(0)

        if BALANCING_LINE_PATTERN.search(name):
            skipped_balancing += 1

        group = ("" if cell("group") is None else str(cell("group"))).strip() or current_group or ""
        opening = amt("opening") if "opening" in col_map else Decimal(0)
        debit = abs(amt("debit_move")) if "debit_move" in col_map else Decimal(0)
        credit = abs(amt("credit_move")) if "credit_move" in col_map else Decimal(0)
        adj_debit = abs(amt("adj_debit")) if "adj_debit" in col_map else Decimal(0)
        adj_credit = abs(amt("adj_credit")) if "adj_credit" in col_map else Decimal(0)
        derived = opening + debit - credit

        if "closing" in col_map and _is_blank_cell(cell("closing")) and "final_closing" in col_map:
            closing = derived      # closing is blank (a formula column saved without values): opening + movement
        elif "closing" in col_map:
            closing = amt("closing")
            moved = any(not _is_blank_cell(cell(k)) for k in ("opening", "debit_move", "credit_move") if k in col_map)
            if moved and "opening" in col_map and ("debit_move" in col_map or "credit_move" in col_map) \
                    and abs(closing - derived) > tolerance:
                mismatches.append(f"{name} (closing {closing:,.2f} vs opening+movement {derived:,.2f})")
        elif "final_closing" in col_map:
            closing = derived
        elif "debit_bal" in col_map and "credit_bal" in col_map:
            closing = abs(amt("debit_bal")) - abs(amt("credit_bal"))
        else:
            closing = derived
        if "final_closing" in col_map and not _is_blank_cell(cell("final_closing")):
            final_closing = amt("final_closing")
        else:      # final closing is blank: closing + adjustments
            final_closing = closing + adj_debit - adj_credit

        mcode = ("" if cell("master_code") is None else str(cell("master_code"))).strip() or None
        py_final = float(amt("py_net")) if ("py_net" in col_map and not _is_blank_cell(cell("py_net"))) else None
        out.append({"ledger_name": name, "group_name": group, "opening": float(opening), "debit": float(debit), "py_final": py_final,
                     "master_code": mcode, "row": row_no,
                     "credit": float(credit), "closing": float(closing), "adj_debit": float(adj_debit),
                     "adj_credit": float(adj_credit), "final_closing": float(final_closing)})
        diff += final_closing
        seen[name.lower()] = seen.get(name.lower(), 0) + 1

    if errors:
        raise TBParseError(errors)
    dupes = sorted(n for n, c in seen.items() if c > 1)
    if dupes:
        warnings.append(f"Duplicate ledger name(s): {', '.join(dupes)}")
    if skipped_balancing:
        warnings.append(f"{skipped_balancing} balancing/profit-transfer row(s) were kept as ordinary ledger lines")
    if mismatches:
        shown = "; ".join(mismatches[:10]) + (f" (+{len(mismatches) - 10} more)" if len(mismatches) > 10 else "")
        warnings.append(f"Closing column differs from opening + debit - credit for {len(mismatches)} ledger(s); "
                        f"the closing column was used: {shown}")
    return out, warnings, excluded, diff


_ASSET_GROUPS = ("fixed asset", "current asset", "investment", "bank account", "cash-in-hand", "cash in hand",
                 "stock-in-hand", "sundry debtor", "deposits (asset)", "loans & advances (asset)",
                 "loans and advances (asset)", "misc. expenses (asset)")
_LIABILITY_GROUPS = ("capital account", "reserves", "current liabilit", "secured loan", "unsecured loan",
                     "loans (liability)", "bank od", "bank overdraft", "sundry creditor", "duties & tax",
                     "duties and tax", "provisions")


def tally_preview(rows):
    """Group totals (debit positive) and an Assets-versus-Liabilities sanity check, so the user can see at import
    whether the sign convention is the right way round - an inverted sign still balances."""
    groups = {}
    assets = liabilities = Decimal(0)
    for r in rows:
        g = r["group_name"] or "(no group)"
        amt = Decimal(repr(r["final_closing"]))
        groups[g] = groups.get(g, Decimal(0)) + amt
        gl = g.lower()
        if any(k in gl for k in _LIABILITY_GROUPS):
            liabilities += amt
        elif any(k in gl for k in _ASSET_GROUPS):
            assets += amt
    if assets > 0 and liabilities < 0:
        sanity = "ok"
    elif assets < 0 and liabilities > 0:
        sanity = "inverted"
    else:
        sanity = "unknown"
    return {"groups": [{"group": g, "total": float(t)} for g, t in sorted(groups.items())],
            "assets_total": float(assets), "liabilities_total": float(liabilities), "sanity": sanity}


def read_tally_xml(path, debit_negative=True):
    """-> (rows, missing_closing_names). Unlabelled numbers follow `debit_negative` (Tally's documented export
    convention: debit balances negative); a number carrying its own Dr/Cr text is taken as written."""
    tree = ET.parse(path)
    root = tree.getroot()
    rows, missing, errors = [], [], []
    for n, ledger in enumerate(root.iter("LEDGER"), start=1):
        name = (ledger.get("NAME") or ledger.findtext("NAME") or "").strip()
        if not name:
            continue
        parent = ledger.findtext("PARENT") or ""

        def val(tag):
            text = ledger.findtext(tag)
            if text is None or not text.strip():
                return None
            try:
                d, labelled = parse_amount_ex(text)
            except AmountParseError as ex:
                errors.append({"row": n, "column": tag, "value": text, "reason": str(ex), "ledger": name})
                return Decimal(0)
            return -d if (debit_negative and not labelled) else d

        opening = val("OPENINGBALANCE")
        closing = val("CLOSINGBALANCE")
        if closing is None:
            missing.append(name)
        c = closing if closing is not None else Decimal(0)
        rows.append({"ledger_name": name, "group_name": parent, "opening": float(opening or 0), "debit": 0.0,
                     "credit": 0.0, "closing": float(c), "adj_debit": 0.0, "adj_credit": 0.0,
                     "final_closing": float(c)})
    if errors:
        raise TBParseError(errors)
    return rows, missing


def detect_and_parse(path, filename=None, column_map=None, sheet=None, include_names=None, tally_debit_negative=True,
                     max_rows=None, max_uncompressed=None, tolerance=BALANCE_TOLERANCE):
    """-> dict. {"needs_wizard": True, ...} when columns cannot be read confidently and no override was given;
    otherwise {"needs_wizard": False, "rows", "warnings", "diff" (float), "diff_decimal", "excluded_rows",
    "col_map", "layout", "sheets", "sheet"}. Raises TBParseError / TBTooLarge."""
    name = (filename or path).lower()
    if name.endswith(".xml"):
        rows, missing = read_tally_xml(path, tally_debit_negative)
        _check_rows(len(rows), max_rows, "The Tally export")
        diff = sum((Decimal(repr(r["final_closing"])) for r in rows), Decimal(0))
        return {"needs_wizard": False, "rows": rows, "warnings": [], "diff": float(diff), "diff_decimal": diff,
                "col_map": None, "layout": "tally_xml", "excluded_rows": [], "missing_closing": missing,
                "sheets": None, "sheet": None}
    sheets = chosen = None
    if name.endswith((".xlsx", ".xls")):
        headers, data_rows, sheets, chosen = read_xlsx(path, sheet, max_rows, max_uncompressed)
    elif name.endswith((".csv", ".txt")):
        headers, data_rows = read_csv(path, max_rows)
    else:
        return {"needs_wizard": False, "rows": [], "warnings": [f"Unsupported file type: {name}"], "diff": 0.0,
                 "diff_decimal": Decimal(0), "col_map": None, "layout": "unsupported", "excluded_rows": [],
                 "sheets": None, "sheet": None}
    if not headers:
        return {"needs_wizard": False, "rows": [], "warnings": ["Empty file"], "diff": 0.0, "diff_decimal": Decimal(0),
                 "col_map": None, "layout": "empty", "excluded_rows": [], "sheets": sheets, "sheet": chosen}
    if column_map is not None:
        col_map, confident = dict(column_map), True
    else:
        col_map, confident = detect_columns(headers)
    if not confident:
        sample = [[("" if c is None else c) for c in r] for r in data_rows[:8]]
        return {"needs_wizard": True, "headers": headers, "sample_rows": sample, "auto_col_map": col_map,
                "sheets": sheets, "sheet": chosen}
    rows, warnings, excluded, diff = _parse_rows(headers, data_rows, col_map, include_names, tolerance)
    office_layout = {"opening", "debit_move", "credit_move", "closing", "adj_debit", "adj_credit",
                      "final_closing"} <= set(col_map)
    return {"needs_wizard": False, "rows": rows, "warnings": warnings, "diff": float(diff), "diff_decimal": diff,
            "col_map": col_map, "excluded_rows": excluded, "sheets": sheets, "sheet": chosen,
            "layout": "office" if office_layout else ("xlsx" if name.endswith((".xlsx", ".xls")) else "csv")}


# ---------------------------------------------------------------------------------------------- proposals
def _fy(y):
    return f"{y}-{(y + 1) % 100:02d}"


def propose_fy(texts):
    """Financial-year candidates read from file names, headers and title text: 2025-26, FY25, 31 March 2026.
    -> [{"fy", "basis"}], best first. A proposal only; the user confirms."""
    out = []
    for t in texts:
        t = str(t or "")
        for m in re.finditer(r"(?<!\d)(20\d\d)\s*[-–/]\s*(\d{4}|\d{2})(?!\d)", t):
            y, nxt = int(m.group(1)), int(m.group(2)[-2:])
            if nxt == (y + 1) % 100:
                out.append({"fy": _fy(y), "basis": f"'{m.group(0)}' in {t[:60]!r}"})
        for m in re.finditer(r"(?<![a-z])fy\s*[-']?\s*(\d{4}|\d{2})(?!\d)", t, re.I):
            end = int(m.group(1)) if len(m.group(1)) == 4 else 2000 + int(m.group(1))
            out.append({"fy": _fy(end - 1), "basis": f"'{m.group(0)}' read as the year ending March {end}"})
        for m in re.finditer(r"31[\s./-]*(?:03|mar\w*)[\s./,-]*(20\d\d)", t, re.I):
            out.append({"fy": _fy(int(m.group(1)) - 1), "basis": f"'{m.group(0)}' as the year end"})
    seen, uniq = set(), []
    for c in out:
        if c["fy"] not in seen:
            seen.add(c["fy"])
            uniq.append(c)
    return uniq
