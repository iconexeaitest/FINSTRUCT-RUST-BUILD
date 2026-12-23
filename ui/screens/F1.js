'use strict';
const exportCmd = () => btn('Save linked Excel', 'excel', { main: true }) + unitBtn() + more(btn('Save as Word', 'word_fs'), btn('Save as PDF', 'pdf_fs'), btn('Print this page', 'print'));
const checksTable = list => table([['#', 40, 'num'], ['Check', 230], ['Result'], ['Status', 100]], list.map((g, i) => `<tr${g.ok ? '' : ` data-go="${g.screen}"`}><td class="rn">${i + 1}</td><td><b>${esc(g.label)}</b></td><td>${esc(g.result)}</td><td>${dot(g.warn ? 'o' : g.ok ? 'g' : 'r')} ${g.warn ? 'Warning' : g.ok ? 'Passed' : 'Open'}</td></tr>`));
SCREENS.F1 = {
  title: 'Balance sheet', get sub() { return `${S.y.format_name}. Built from the trial balance and read only`; },
  draw() {
    const c = closed();
    if (c) return { body: c };
    const tabs = [{ id: 'bs', t: 'Balance sheet' }, { id: 'ties', t: 'Tie-outs', n: S.y.gates.length }], tab = tabOf(tabs);
    return { tabs, tab, cmd: exportCmd() + why('To change a figure, post an entry on M2'), body: tab === 'bs' ? statement([S.y.pack.bs], 'Balance sheet', `Balance sheet as at 31 March ${S.y.year_end}`, { parts: true }) : gridWrap('Tie-outs', checksTable(S.y.gates), 'Every check is worked out again whenever the books change', 'wrap') };
  },
};
