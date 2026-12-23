'use strict';
/* The working trial balance: the sixteen columns of the office's own template. Full view shows all of them. */
SCREENS.W1 = {
  title: 'Working trial balance', sub: 'Final closing = closing in the books + adjustment debit − adjustment credit. The mapping decides columns A to E',
  draw() {
    const y = S.y;
    if (!y.ledgers.length) return { body: closed() };
    const open = y.ledgers.filter(l => !l.code);
    const tabs = [{ id: 'all', t: 'All ledgers', n: y.wtb.length + open.length }, { id: 'adj', t: 'With adjustments', n: y.wtb.filter(adjusted).length }, { id: 'open', t: 'Without a mapping', n: open.length, hot: true }], tab = tabOf(tabs);
    const n = v => v === null || v === undefined ? '' : v === 0 ? '–' : v < 0 ? `(${rs(v)})` : rs(v);
    const cell = (v, fo) => `<td class="num${fo ? ' fo' : ''}">${n(v)}</td>`, text = (t, fo = true) => `<td class="${fo ? 'fo' : ''}" title="${esc(t)}">${esc(t)}</td>`;
    const row = r => `<tr${r.id ? ` data-row="${r.id}"` : ''}>${text(r.ref_code)}${text(r.statement)}${text(r.group)}${text(r.sub_group)}${text(r.heading)}<td title="${esc(r.sub)}"><span class="fo-in">${esc(r.sub)}</span><span class="fo-out">${esc(r.sub.split(' > ').pop())}</span></td>${text(r.name, false)}${cell(r.open, true)}${cell(r.dr, true)}${cell(r.cr, true)}${cell(r.book)}${cell(r.file_adj[0] + r.our_adj[0])}${cell(r.file_adj[1] + r.our_adj[1])}${cell(r.fin)}${cell(r.py)}${text(r.flow)}</tr>`;
    const bare = open.map(l => ({ id: l.id, ref_code: '', statement: '', group: '', sub_group: '', heading: '', sub: 'Not confirmed yet', name: l.name, ...l.moves, book: l.cy - l.moves.adj_dr + l.moves.adj_cr, file_adj: [l.moves.adj_dr, l.moves.adj_cr], our_adj: [0, 0], fin: l.cy, py: l.py, flow: '' }));
    const list = tab === 'open' ? bare : tab === 'adj' ? y.wtb.filter(adjusted) : [...y.wtb, ...bare];
    const t = y.wtb_totals, foot = tab === 'all' && !open.length ? `<tfoot><tr class="tot">${'<td class="fo"></td>'.repeat(5)}<td>Total</td><td></td>${t.map((v, i) => cell(v, i < 3)).join('')}<td class="fo"></td></tr></tfoot>` : '';
    const cols = [['REF CODE', 90, '', true], ['BS / PL', 60, '', true], ['Sch III group', 170, '', true], ['Sub-group', 190, '', true], ['Heading', 190, '', true], ['Sub-heading (mapping)'], ['Name as per books'], ['Opening', 130, 'num', true], ['Debit', 130, 'num', true], ['Credit', 130, 'num', true], ['Book closing', 126, 'num'], ['Adj debit', 104, 'num'], ['Adj credit', 104, 'num'], ['Final closing', 126, 'num'], ['Last year', 126, 'num'], ['Cash flow class', 110, '', true]];
    const cmd = btn('Save as Excel', 'xlsx', { main: true, off: open.length ? 'Confirm the mapping first' : '' }) + btn('Go to mapping', 'go', { arg: 'M1' }) + why('Full view shows all sixteen columns');
    return { tabs, tab, cmd, body: gridWrap('Working trial balance', table(cols, list.map(row), foot), `In rupees, credits in brackets · ${esc(y.format_name)}`, 'wtb') };
  },
  open: id => { S.sel.M1 = id; S.tab.M1 = undefined; go('M1'); },
  on: { xlsx: () => save('tb', 'xlsx') },
};
const adjusted = r => r.file_adj.some(Boolean) || r.our_adj.some(Boolean);
