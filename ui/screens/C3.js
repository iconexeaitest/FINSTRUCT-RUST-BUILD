'use strict';
/* Branches of one legal entity. Each brings its own trial balance, which must tally on its own. */
const MODES = [['', 'No branches'], ['combine', 'One trial balance'], ['separate', 'Branch statements, then combined'], ['both', 'Both']];
SCREENS.C3 = {
  title: 'Branches', sub: 'For one legal entity with offices in several places. Accounts between branches are paired and taken out',
  draw() {
    const y = S.y, b = y.branches, off = noEdit();
    if (y.group?.is) return { cmd: btn('Open the group', 'group', { main: true }), body: empty('A group has entities, not branches', 'Its figures come from the entities on C4. If one of them has branches, add them in the year of that entity.') };
    if (S.file?.open && S.file.use === 'branch') return matchView();
    const name = id => b.list.find(x => x.id === id)?.name || '';
    if (!b.list.length && !b.mode) return { cmd: btn('Add a branch', 'add', { main: true, off }), body: empty('This client has no branches', 'If each branch keeps its own books, add the trial balance of each here. The head office is a branch too. Subsidiaries are separate companies and do not belong here.') };
    const open = b.pairs.filter(p => (p.left[0] || p.left[1]) && !p.reason).length;
    const tabs = [{ id: 'list', t: 'Branches', n: b.list.length }, { id: 'pairs', t: 'Between branches', n: b.offers.length + open || b.pairs.length, hot: b.offers.length + open > 0 }, { id: 'side', t: 'Side by side' }], tab = tabOf(tabs);
    const combine = btn(b.in_step ? 'Added together' : 'Add them together', 'combine', { main: true, off: off || (b.list.length < 2 ? 'Add at least two branches' : b.in_step ? 'The year already carries these branches' : '') });
    if (tab === 'list') {
      const how = seg('mode', MODES, b.mode, !!off).replaceAll('type="radio"', 'type="radio" data-change="mode"');
      const rows = b.list.map(x => `<tr><td><b>${esc(x.name)}</b></td><td>${esc(x.state)}</td><td class="num">${x.ledgers.length}</td><td class="num">${rs(x.ledgers.reduce((a, l) => a + Math.max(0, l[1]), 0))}</td><td>${esc(x.source)}</td><td class="num">${off ? '' : btn('New file', 'again', { arg: x.id }) + ' ' + btn('Remove', 'drop', { arg: x.id })}</td></tr>`);
      return { tabs, tab, cmd: btn('Add a branch', 'add', { off }) + combine, body: `<div class="stack"><div class="bar"><span class="nt">What to prepare</span> ${how}</div>${gridWrap('Branches', table([['Branch', 140], ['State', 110], ['Ledgers', 80, 'num'], ['Total debits ₹', 130, 'num'], ['File'], ['', 200, 'num']], rows), 'Each file tallies on its own, within the limit of the office')}</div>` };
    }
    if (tab === 'pairs') {
      const side1 = (id, l, v) => `<b>${esc(l)}</b><br><span class="nay">${esc(name(id))}, ${side(v)}</span>`;
      const kind = k => k === 'trade' ? 'Billing' : 'Balance';
      const mine = b.pairs.map(p => `<tr><td>${dot(p.left[0] || p.left[1] ? (p.reason ? 'o' : 'r') : 'g')} ${kind(p.kind)}</td><td>${side1(p.a, p.a_ledger, p.amounts[0])}</td><td>${side1(p.b, p.b_ledger, p.amounts[1])}</td><td class="num">${p.left[0] ? side(p.left[0]) : 'None'}</td><td>${p.reason ? esc(p.reason) : p.left[0] || p.left[1] ? '<span class="susp">Needs an explanation</span>' : ''}</td><td class="num">${off ? '' : `${p.left[0] || p.left[1] ? btn(p.reason ? 'Change' : 'Explain', 'explain', { arg: p.id }) : ''} ${btn('Undo', 'unpair', { arg: p.id })}`}</td></tr>`);
      const offered = b.offers.map((p, i) => `<tr><td><span class="nay">Offered</span><br>${kind(p.kind)}</td><td>${side1(p.a, p.a_ledger, p.amounts[0])}</td><td>${side1(p.b, p.b_ledger, p.amounts[1])}</td><td class="num">${p.left ? side(p.left) : 'None'}</td><td></td><td class="num">${off ? '' : btn('Pair them', 'take', { arg: i })}</td></tr>`);
      return { tabs, tab, cmd: btn('Pair two ledgers', 'pair', { off: off || (b.list.length < 2 ? 'Add at least two branches' : '') }) + (b.offers.length > 1 && !off ? btn(`Pair all ${b.offers.length} offered`, 'takeall') : '') + combine, body: gridWrap('Between branches', table([['Kind', 100], ['One side'], ['Other side'], ['Difference ₹', 150, 'num'], ['Explanation'], ['', 170, 'num']], [...offered, ...mine]), 'A difference is never written off. It becomes a ledger of its own, with a name that says where it comes from', 'wrap') };
    }
    const s = b.sides;
    if (!s) return { tabs, tab, cmd: combine, body: empty(b.mode === 'combine' ? 'One trial balance was chosen' : 'Not ready yet', b.mode === 'combine' ? 'Choose branch statements on the first tab to see the branches side by side.' : 'Add the branches together, accept the trial balance on C2 and confirm the mapping.') };
    const page = rows => `<div class="scrollx"><table class="legs eg rtab"><tr class="hd"><td style="min-width:220px">Particulars, ${esc(unitNow().label)}</td>${s.cols.map(c => `<td class="num">${esc(c)}</td>`).join('')}</tr>${rows.map(r => r.kind === 'group' ? `<tr class="gh"><td colspan="${s.cols.length + 1}"><b>${esc(r.label)}</b></td></tr>` : `<tr class="${r.kind === 'total' ? 't' : ''}"><td>${esc(r.label)}</td>${r.cells.map(v => `<td class="num">${fig(v)}</td>`).join('')}</tr>`).join('')}</table></div>`;
    return { tabs, tab, cmd: btn('Save as Excel', 'file', { arg: 'xlsx', main: true }) + unitBtn() + more(btn('Save as Word', 'file', { arg: 'docx' }), btn('Save as PDF', 'file', { arg: 'pdf' })), body: `<div class="grid"><div class="fp pagebody" data-full="Side by side" style="overflow:visible">${fullBtn}${s.unmapped.length ? `<div class="msg warn">Without a confirmed head, so not in the columns: ${esc(s.unmapped.join(', '))}</div>` : ''}<h3 class="eh">${esc(y.result_title)}</h3>${page(s.pl)}<h3 class="eh">Balance sheet</h3>${page(s.bs)}</div></div>` };
  },
  on: {
    ...MATCH,
    group: () => go('C4'),
    add: () => branchFile({}),
    again: id => branchFile(S.y.branches.list.find(x => x.id === +id)),
    drop: id => dialog('Remove the branch', '<p>Its trial balance and its pairs go. The year keeps its ledgers until the rest is added together again.</p>', 'Remove', () => act('branch_drop', { id: +id }, 'Removed')),
    mode: (_, el) => act('branch_mode', { mode: el.value }),
    async combine() { await act('branch_combine'); S.tab.C2 = 'tb'; S.tbErrors = null; go('C2'); say('Check the combined trial balance, then accept it'); },
    file: form => save('branches', form),
    take: i => { const { kind, a, a_ledger, b, b_ledger } = S.y.branches.offers[i]; return act('pair_save', { kind, a, a_ledger, b, b_ledger }, 'Paired'); },
    async takeall() { for (const { kind, a, a_ledger, b, b_ledger } of S.y.branches.offers) await api('do/pair_save', { year: S.y.id, kind, a, a_ledger, b, b_ledger }); await refresh(); say('Paired'); },
    unpair: id => act('pair_drop', { id: +id }, 'The pair is undone'),
    explain(id) { const p = S.y.branches.pairs.find(x => x.id === +id); dialog('Explain the difference', `<p>${esc(p.into)}, ${side(p.left[0])}.</p><div class="form">${field('Explanation', `<textarea name="reason" maxlength="500" autofocus>${esc(p.reason)}</textarea>`, true, 'For example: goods sent on 30 March and received on 2 April.')}</div>`, 'Save', f => act('pair_save', { ...p, reason: val(f, 'reason') }, 'Saved')); },
    pair() {
      const l = S.y.branches.list, one = (k, n) => field(n, select(k, l.map(x => [x.id, x.name]), l[k === 'a' ? 0 : 1].id).replace('<select', '<select data-change="ledgers"')) + `<div data-of="${k}">${pickLedger(k, l[k === 'a' ? 0 : 1])}</div>`;
      dialog('Pair two ledgers', `<div class="form">${group('What they are', seg('kind', [['balance', 'Balances with each other'], ['trade', 'Goods or services billed']], 'balance'))}${one('a', 'One branch')}${one('b', 'Other branch')}${field('Explanation, if they do not cancel', input('reason', '', 'maxlength="500"'), true)}</div>`, 'Pair them', f => act('pair_save', { kind: pick(f, 'kind'), a: +val(f, 'a'), a_ledger: val(f, 'a_ledger'), b: +val(f, 'b'), b_ledger: val(f, 'b_ledger'), reason: val(f, 'reason') }, 'Paired'), true);
    },
    ledgers: (_, el) => { $(`[data-of="${el.name}"]`, el.closest('form')).innerHTML = pickLedger(el.name, S.y.branches.list.find(x => x.id === +el.value)); },
  },
};
const pickLedger = (k, b) => field('Ledger', select(k + '_ledger', b.ledgers.filter(l => l[1] || l[2]).map(l => [l[0], `${l[0]}, ${side(l[1])}`])));
const branchFile = b => dialog(b.id ? 'New file for this branch' : 'Add a branch', `<div class="form">${field('Branch', input('branch', b.name || '', `maxlength="80" ${b.id ? 'readonly' : 'autofocus'} placeholder="Head office, or the place"`))}${field('State', input('state', b.state || '', 'maxlength="60"'))}</div><p class="nt">Next, choose its trial balance. The columns are matched as on C2.</p>`, 'Choose the file', async f => {
  const extra = { branch: val(f, 'branch'), state: val(f, 'state') };
  if (!extra.branch) throw new Error('Enter the name of the branch');
  pickFile(TB_FILES, x => openFile(x, 'branch', extra));
});
