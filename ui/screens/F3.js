'use strict';
SCREENS.F3 = {
  title: 'Cash flow', get sub() { return `Indirect method, ${S.y.kind === 'div2' ? 'Ind AS 7' : 'AS 3'}. Worked out from the two balance sheets and the result of the year`; },
  draw() {
    const y = S.y, c = closed();
    if (c) return { body: c };
    const tabs = [{ id: 'cf', t: 'Cash flow statement' }, { id: 'ties', t: 'Tie-outs' }, { id: 'class', t: 'Class by ledger', n: y.ledgers.length }, { id: 'moves', t: 'Moves between lines', n: y.reclass.length }], tab = tabOf(tabs), off = noEdit();
    if (y.cash_flow_left_out) return { body: empty('The cash flow statement is left out', y.cash_flow_left_out, off ? '' : btn('Prepare it after all', 'keep')) };
    if (tab === 'cf') return { tabs, tab, cmd: exportCmd() + (y.kind === 'div2' || off ? '' : btn('Leave it out', 'omit')) + why('Lines that are nil in both years are in full view'), body: statement([y.pack.cfs], 'Cash flow statement', `Cash flow statement, year ended 31 March ${y.year_end}`, { dates: yearCols(), nil: true, parts: true }) };
    if (tab === 'ties') return { tabs, tab, cmd: btn('View the statement', 'show', { main: true }), body: tieOuts(y) };
    if (tab === 'class') return { tabs, tab, cmd: btn('View the statement', 'show', { main: true }) + (off ? why(off) : why('Each ledger has one class, and the statement follows at once. The cash flow always ties to cash')), body: classes(y, off) };
    const name = k => y.pack.cfs.lines.find(l => l.key === k)?.label || k;
    return { tabs, tab, cmd: btn('Move an amount', 'add', { main: true, off }) + why('For items that did not use cash, such as a new lease. Net cash never changes'), body: gridWrap('Moves between lines', table([['What', 260], ['From', 220], ['To', 220], ['Amount ₹', 150, 'num'], ['Reason'], ['', 90]], y.reclass.map(r => `<tr><td>${esc(r.description)}</td><td>${esc(name(r.from_line))}</td><td>${esc(name(r.to_line))}</td><td class="num">${paise(r.amount)}</td><td>${esc(r.reason)}</td><td>${off ? '' : `<button class="tb" data-act="remove" data-arg="${r.id}">Remove</button>`}</td></tr>`)), '', 'wrap') };
  },
  on: {
    omit: () => askReason('Leave out the cash flow statement', 'AS 3 and the Companies Act free some smaller entities from this statement. Say why this client is one of them. The reason goes to the reviewer and the audit trail.', 'Leave it out', r => act('fact', { key: 'cf.omit', value: r }, 'Left out')),
    keep: () => act('fact', { key: 'cf.omit', value: null }, 'The cash flow is back'),
    show() { S.tab.F3 = 'cf'; draw(); },
    flow: (id, el) => act('flow', { id: +id, line: el.value }, 'Class saved. The cash flow has been worked out again'),
    add() {
      const lines = S.y.pack.cfs.lines.filter(l => l.kind === 'line' && l.terms.some(t => t.t === 'reclass')).map(l => [l.key, l.label]);
      dialog('Move an amount between lines', `<div class="form">${field('What it is', input('description', '', 'maxlength="200" autofocus'), true)}${field('From', select('from', lines))}${field('To', select('to', lines, lines[1][0]))}${field('Amount ₹', input('amount', '', 'inputmode="decimal"'))}${field('Reason', '<textarea name="reason" maxlength="500" style="min-height:60px"></textarea>', true)}</div>`, 'Move it', f => act('reclass_add', Object.fromEntries(['description', 'from', 'to', 'amount', 'reason'].map(k => [k, val(f, k)])), 'Moved'));
    },
    remove: id => act('reclass_drop', { id: +id }, 'Removed'),
  },
};
/* Each figure of the cash flow beside the same figure in another statement. The server works out both. */
function tieOuts(y) {
  const [cy, py] = yearCols(), gap = (t, i) => t.here[i] === null || t.there[i] === null ? null : t.here[i] - t.there[i];
  const rows = y.ties.flatMap(t => [0, 1].filter(i => gap(t, i) !== null).map(i => `<tr><td>${dot(gap(t, i) ? 'r' : 'g')}</td><td><b>${esc(t.what)}</b><br><small class="nay">${esc(t.with)}</small></td><td>${[cy, py][i]}</td><td class="num">${paise(t.here[i])}</td><td class="num">${paise(t.there[i])}</td><td class="num">${gap(t, i) ? paise(gap(t, i)) : 'Nil'}</td></tr>`));
  return gridWrap('Tie-outs', table([['', 30], ['Figure'], ['Year', 90], ['Cash flow ₹', 170, 'num'], ['Other statement ₹', 170, 'num'], ['Difference ₹', 130, 'num']], rows), 'A difference stops the year from being signed', 'wrap');
}
const CLASS = { operating: 'Operating', investing: 'Investing', financing: 'Financing', non_cash: 'Non-cash', cash: 'Cash' };
function classes(y, off) {
  const lines = l => S.y.flow_lines[S.y.heads.find(h => h.code === l.code).statement === 'PL' ? 'PL' : 'BS'];
  const pick = l => {
    const list = lines(l), at = list.find(x => x.line === l.flow.line);
    if (off) return esc(at?.label);
    return `<select data-change="flow" data-arg="${l.id}" aria-label="Cash flow class of ${esc(l.name)}" style="width:100%">${['operating', 'investing', 'financing'].map(c => `<optgroup label="${CLASS[c]}">${list.filter(x => x.class === c).map(x => `<option value="${x.line}"${x === at ? ' selected' : ''}>${esc(x.label)}</option>`).join('')}</optgroup>`).join('')}</select>`;
  };
  const rows = y.ledgers.map((l, i) => `<tr${l.cy === l.py && S.y.heads.find(h => h.code === l.code).statement === 'BS' ? ' class="fo"' : ''} data-row="${l.id}"><td class="rn">${i + 1}</td><td>${esc(l.name)}</td><td class="fo">${esc(l.head)}</td><td class="num">${side(l.cy)}</td><td class="num">${side(l.py)}</td><td>${CLASS[l.flow.class]}</td><td>${l.flow.fixed ? `<span class="nay">${esc(l.flow.fixed)}</span>` : pick(l)}</td><td class="fo">${l.flow.chosen ? 'A person' : 'Its head'}</td></tr>`);
  return gridWrap('Cash flow class by ledger', table([['#', 40, 'num'], ['Ledger'], ['Head in the statements', 260, '', true], ['This year ₹', 160, 'num'], ['Last year ₹', 160, 'num'], ['Class', 110], ['Line of the cash flow', 380], ['Set by', 90, '', true]], rows), 'Balances that did not move are in full view. One item with cash in two classes: use Moves between lines', 'wrap');
}
