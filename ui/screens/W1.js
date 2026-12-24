'use strict';
/* The working trial balance: opening, transactions, closing in the books, adjustments and final closing on the screen
   itself. Full view adds the columns that the mapping fills. */
SCREENS.W1 = {
  title: 'Working trial balance', sub: 'Opening + debit − credit = closing in the books. Then + adjustment debit − adjustment credit = final closing, from which the statements are made',
  draw() {
    const y = S.y;
    if (!y.ledgers.length) return { body: closed() };
    const open = y.ledgers.filter(l => !l.code), [noOpen, noMoves] = y.wtb_lacks;
    const bare = open.map(l => ({ id: l.id, ref_code: '', statement: '', group: '', sub_group: '', heading: '', sub: 'Not confirmed yet', name: l.name, ...l.moves, book: l.cy - l.moves.adj_dr + l.moves.adj_cr, file_adj: [l.moves.adj_dr, l.moves.adj_cr], our_adj: [0, 0], fin: l.cy, py: l.py, flow: '' }));
    const off = [...y.wtb, ...bare].filter(r => !leads(r));
    const tabs = [{ id: 'all', t: 'All ledgers', n: y.wtb.length + open.length }, { id: 'adj', t: 'With adjustments', n: y.wtb.filter(adjusted).length }, { id: 'open', t: 'Without a mapping', n: open.length, hot: true }, ...(off.length ? [{ id: 'off', t: 'Opening and transactions do not lead to closing', n: off.length, hot: true }] : [])], tab = tabOf(tabs);
    const n = v => v === null || v === undefined ? '' : v === 0 ? '–' : v < 0 ? `(${rs(v)})` : rs(v);
    const cell = (v, fo) => `<td class="num${fo ? ' fo' : ''}">${n(v)}</td>`, text = t => `<td class="fo" title="${esc(t)}">${esc(t)}</td>`;
    // As wide as the longest figure needs, so that no figure is cut. Last year joins when there is room for it.
    const tight = innerWidth / zoomed() < 1000, most = Math.max(10, ...[...y.wtb, ...bare].flatMap(r => [r.open, r.dr, r.cr, r.book, r.fin, r.py]).concat(y.wtb_totals).map(v => n(v).length)), w = Math.ceil(most * (tight ? 6.2 : 7.3)) + (tight ? 10 : 20), wide = innerWidth - 240 - 8 * w >= 200;
    const row = r => `<tr${r.id ? ` data-row="${r.id}"` : ''}>${text(r.ref_code)}${text(r.statement)}${text(r.group)}${text(r.sub_group)}${text(r.heading)}${text(r.sub)}<td class="nm">${esc(r.name)}<small class="fo-out">${esc(r.sub.split(' > ').pop())}</small></td>${cell(r.open)}${cell(r.dr)}${cell(r.cr)}${cell(r.book)}${cell(r.file_adj[0] + r.our_adj[0])}${cell(r.file_adj[1] + r.our_adj[1])}<td class="num fin">${n(r.fin)}</td>${cell(r.py, !wide)}${text(r.flow)}</tr>`;
    const list = { open: bare, adj: y.wtb.filter(adjusted), off }[tab] || [...y.wtb, ...bare];
    const t = y.wtb_totals, foot = tab === 'all' && !open.length ? `<tfoot><tr class="tot">${'<td class="fo"></td>'.repeat(6)}<td>Total</td>${t.map((v, i) => i < 3 && (i ? noMoves : noOpen) ? cell(null) : cell(v, i === 7 && !wide)).join('')}<td class="fo"></td></tr></tfoot>` : '';
    const cols = [['REF CODE', 90, '', true], ['BS / PL', 60, '', true], ['Sch III GROUP', 160, '', true], ['SUB-GROUP', 170, '', true], ['HEADING', 170, '', true], ['Sub-Heading (MAPPING)', 260, '', true], ['Name as per Books (TB)'], ['Opening Balance', w, 'num'], ['Debit Transactions', w, 'num'], ['Credit Transactions', w, 'num'], ['Closing Bal (Book)', w, 'num'], ['Adj Debit', w, 'num'], ['Adj Credit', w, 'num'], ['FINAL CLOSING (CY)', w, 'num'], ['Prev Year Figure', w, 'num', !wide], ['CFS classification', 110, '', true]];
    const locked = y.locked ? 'This year is locked' : S.state.user.role !== 'preparer' ? 'The preparer does this' : open.length ? 'Confirm the mapping first' : noOpen && !y.ledgers.some(l => l.py) ? 'Last year has no figures yet. Bring them in on C2' : '';
    const ask = noOpen || noMoves ? `<div class="msg">${esc(`This trial balance came without ${[noOpen && 'opening balances', noMoves && 'debit and credit transactions'].filter(Boolean).join(' and ')}.`)} Bring in one that has them on C2, or fill them in from last year's closing: ${noMoves ? 'debit or credit then shows the net movement of the year.' : 'the transactions stay as they are.'} ${btn('Fill in from last year', 'moves', { off: locked })}</div>` : y.wtb_note ? `<div class="msg">${esc(y.wtb_note)}.</div>` : '';
    const mark = (what, ok) => `<span class="${ok ? 'ok' : 'bad'}">${ok ? '✓' : '✕'} ${what}</span>`, nil = v => Math.abs(v) <= y.tolerance;
    const ties = open.length ? '' : [...(noOpen ? [] : [mark('Opening nil', nil(t[0]))]), ...(noMoves ? [] : [mark('Debit = credit', nil(t[1] - t[2]))]), mark('Book closing nil', nil(t[3])), mark('Adj debit = adj credit', nil(t[4] - t[5])), mark('Final closing nil', nil(t[6])), ...(noOpen && noMoves ? [] : [mark('Opening + debit − credit = closing', !off.length)])].join(' ');
    const drafts = y.entries.filter(e => e.status === 'draft').length, wait = drafts ? ` · ${drafts} draft ${drafts > 1 ? 'entries are' : 'entry is'} not in here until the reviewer posts ${drafts > 1 ? 'them' : 'it'}` : '';
    const cmd = btn('Save as Excel', 'xlsx', { main: true, off: open.length ? 'Confirm the mapping first' : '' }) + btn('Go to mapping', 'go', { arg: 'M1' });
    return { tabs, tab, cmd, body: `<div class="stack">${ask}${gridWrap('Working trial balance', table(cols, list.map(row), foot), `${ties}</span><span>In rupees, credits in brackets · ${esc(y.format_name)}${wait}`, tight ? 'wtb tight' : 'wtb')}</div>` };
  },
  open: id => { S.sel.M1 = id; S.tab.M1 = undefined; go('M1'); },
  on: { xlsx: () => save('tb', 'xlsx'), moves: () => act('fill_moves', {}, () => 'Opening balances and net movement are filled in') },
};
const adjusted = r => r.file_adj.some(Boolean) || r.our_adj.some(Boolean);
/* Opening and transactions lead to the closing balance. Nothing is said where the file gave neither. */
const leads = r => [r.open, r.dr, r.cr].every(v => v === null || v === undefined) || (r.open || 0) + (r.dr || 0) - (r.cr || 0) === r.book;
/* The columns are set for the width of the window, so a new width sets them again. */
addEventListener('resize', () => { if (S.screen === 'W1' && !document.querySelector('.fullv, .dlg')) draw(); });
