'use strict';
SCREENS.F4 = {
  title: 'Changes in equity', sub: 'Equity share capital and each reserve, from opening to closing',
  draw() {
    const c = closed();
    if (c) return { body: c };
    return { tabs: [], cmd: exportCmd() + why('The opening balance of last year is asked for on N1'), body: statement([S.y.pack.soce], 'Changes in equity', `Statement of changes in equity, year ended 31 March ${S.y.year_end}`, { dates: yearCols() }) };
  },
};
