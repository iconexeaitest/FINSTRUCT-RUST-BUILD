"""Recalculates a workbook written by openpyxl (no cached values) with pycel, so tests and the live check can read
what Excel would show. pycel 1.0b30 reads defined names through an openpyxl API that 3.1 removed; patched here."""
from pycel import ExcelCompiler
from pycel import excelwrapper as _ew


def _defined_names(self):
    if self.workbook is not None and self._defined_names is None:
        self._defined_names = {}
        for d in self.workbook.defined_names.values():
            dest = [(alias, ws) for ws, alias in d.destinations if ws in self.workbook]
            if dest:
                self._defined_names[str(d.name)] = dest
    return self._defined_names


_ew.ExcelOpxWrapper.defined_names = property(_defined_names)


class Recalc:
    def __init__(self, path):
        self.x = ExcelCompiler(filename=path)
        self.names = dict(self.x.excel.defined_names)

    def ref(self, name):
        alias, ws = self.names[name][0]
        return f"{ws}!{alias.replace('$', '')}"

    def value(self, addr_or_name):
        addr = self.ref(addr_or_name) if addr_or_name in self.names else addr_or_name
        return self.x.evaluate(addr)

    def set(self, addr, value):
        self.x.set_value(addr, value)
