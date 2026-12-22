'use strict';
const EST = { draft: ['Draft', 'o'], posted: ['Posted', 'g'], rejected: ['Rejected', 'r'] };
SCREENS.M2 = {
  title: 'Adjustments', sub: 'Balances on the wrong side, and entries. The preparer drafts and the reviewer posts',
  draw() {
    const y = S.y, c = closed();
    if (c) return { body: c };
    const off = noEdit(), drafts = y.entries.filter(e => e.status === 'draft').length;
    const drafted = w => y.entries.some(e => e.status === 'draft' && e.lines.some(l => l.name === w.name && l.code === w.code));
    const tabs = [{ id: 'side', t: 'Wrong side', n: y.wrong_side.length, hot: true }, { id: 'entries', t: 'Entries', n: y.entries.length }];
    if (!S.tab.M2 && y.entries.length && (!y.wrong_side.length || (drafts && !preparer()))) S.tab.M2 = 'entries';
    const tab = tabOf(tabs);
    if (tab === 'side') {
      const rows = y.wrong_side.map(w => `<tr><td>${esc(w.name)}</td><td class="num">${side(w.cy)}</td><td>${esc(w.head)}</td><td>${drafted(w) ? 'Drafted. The reviewer posts it' : off ? 'Waiting for the preparer' : btn('Draft an entry', 'fix', { arg: w.id }) + ' ' + btn('Keep it, with a reason', 'keep', { arg: w.id })}</td></tr>`);
      const kept = y.kept.map(k => `<tr><td>${esc(k.name)}</td><td class="num">${side(k.cy)}</td><td colspan="1">Kept: ${esc(k.reason)}</td><td>${off ? '' : btn('Reopen', 'reopen', { arg: k.id })}</td></tr>`);
      return { tabs, tab, cmd: btn('New entry', 'new', { main: true, off }), body: gridWrap('Balances on the wrong side', table([['Ledger'], ['Balance ₹', 170, 'num'], ['Head', 300], ['What to do', 350]], [...rows, ...kept]), 'A credit in receivables or a debit in payables is shown gross unless the law allows setting it off', 'wrap') };
    }
    if (!y.entries.some(e => String(e.id) === S.sel.M2)) S.sel.M2 = y.entries.length ? String((y.entries.find(e => e.status === 'draft') || y.entries[0]).id) : undefined;
    const cur = y.entries.find(e => String(e.id) === S.sel.M2);
    const rows = y.entries.map(e => `<tr data-row="${e.id}" class="${e === cur ? 'sel' : ''}"><td class="mono">E-${String(e.no).padStart(2, '0')}</td><td>${esc(e.narration)}</td><td class="num">${paise(e.lines.reduce((a, l) => a + Math.max(0, l.cy), 0))}</td><td>${esc(e.maker)}</td><td>${dot(EST[e.status][1])} ${EST[e.status][0]}</td></tr>`);
    const lines = cur && cur.lines.map(l => `<div class="vote"><b>${esc(l.name)}</b><span>${esc(headName(l.code))}</span><span class="mono">${side(l.cy)}${l.py ? '<br>Last year ' + side(l.py) : ''}</span></div>`).join('');
    const draft = cur?.status === 'draft';
    const cmd = preparer() ? btn('New entry', 'new', { main: true, off }) + (draft && !off ? btn('Withdraw this draft', 'withdraw') : '') + (off ? '' : why('A posted entry is never changed. Post another to correct it'))
      : btn('Post this entry', 'post', { main: true, off: y.locked ? 'The year is locked' : draft ? '' : 'No draft is selected' }) + (draft ? btn('Reject', 'reject') : '');
    return { tabs, tab, cmd, body: gridWrap('Entries', table([['No.', 64], ['Narration'], ['Debit ₹', 150, 'num'], ['Made by', 150], ['Status', 110]], rows), `${drafts} waiting for the reviewer`, 'wrap'), side: cur ? part('Entry', `<p class="nt">${esc(cur.narration)}</p>${lines}`) + part('Who', `<div class="kv"><span>Made by</span><span>${esc(cur.maker)}</span><span>Checked by</span><span>${esc(cur.checker || 'not yet')}</span>${cur.reason ? `<span>Reason</span><span>${esc(cur.reason)}</span>` : ''}</div>`) : '' };
  },
  on: {
    new: () => entryDialog([{}, {}], ''),
    fix(id) { const w = S.y.wrong_side.find(x => x.id === +id); entryDialog([{ name: w.name, code: w.code, cy: -w.cy, py: -(Math.sign(w.py) === Math.sign(w.cy) ? w.py : 0) }, { name: w.name, code: w.to || '', cy: w.cy, py: Math.sign(w.py) === Math.sign(w.cy) ? w.py : 0 }], `${w.name}: shown under ${w.to_head || 'its own head'}`); },
    keep(id) { const w = S.y.wrong_side.find(x => x.id === +id); askReason('Keep this balance where it is', `${w.name}, ${side(w.cy)}. The reason goes to the reviewer and the audit trail.`, 'Keep it', reason => act('keep_side', { id: +id, reason }, 'Kept, with your reason')); },
    reopen: id => act('keep_side', { id: +id, undo: true }),
    withdraw: () => act('entry_drop', { id: +S.sel.M2 }, 'Draft withdrawn'),
    post() { const e = S.y.entries.find(x => String(x.id) === S.sel.M2); dialog(`Post E-${String(e.no).padStart(2, '0')}`, `<p>${esc(e.narration)}</p><p>The statements change at once. A posted entry cannot be edited.</p>`, 'Post entry', () => act('entry_post', { id: e.id }, 'Entry posted')); },
    reject: () => askReason('Reject this entry', 'The preparer sees your reason.', 'Reject', reason => act('entry_reject', { id: +S.sel.M2, reason }, 'Entry rejected')),
    addline(_, el) { const b = $('tbody', el.closest('form')); b.insertAdjacentHTML('beforeend', entryLine({})); },
  },
};
const plainAmt = v => v ? paise(Math.abs(v)) : '';
const entryLine = l => `<tr class="el"><td><input name="name" maxlength="200" value="${esc(l.name || '')}" aria-label="Ledger"></td><td>${headPicker('code', l.code || '').replace(' autofocus', '')}</td>${['cy', 'py'].map(k => `<td><select name="${k}s" aria-label="Side"><option value="1">Dr</option><option value="-1"${l[k] < 0 ? ' selected' : ''}>Cr</option></select></td><td><input name="${k}" inputmode="decimal" value="${plainAmt(l[k])}" aria-label="Amount" style="text-align:right"></td>`).join('')}</tr>`;
function entryDialog(lines, narration) {
  dialog('Draft an entry', `<table class="lines"><colgroup><col><col style="width:34%"><col style="width:64px"><col style="width:130px"><col style="width:64px"><col style="width:130px"></colgroup><thead><tr><th>Ledger</th><th>Schedule III head</th><th colspan="2">This year ₹</th><th colspan="2">Last year ₹</th></tr></thead><tbody>${lines.map(entryLine).join('')}</tbody></table><p><button type="button" class="tb" data-act="addline">Add a line</button></p><div class="form">${field('Narration', `<textarea name="narration" maxlength="500" style="min-height:52px">${esc(narration)}</textarea>`, true)}</div><p class="nt">Debits and credits must be equal for each year. The reviewer posts it.</p>`, 'Save draft', async f => {
    const g = (r, n) => $(`[name=${n}]`, r).value.trim();
    const out = $$('.el', f).filter(r => g(r, 'cy') || g(r, 'py')).map(r => ({ name: g(r, 'name') || headName(g(r, 'code')), code: g(r, 'code'), ...Object.fromEntries(['cy', 'py'].map(k => [k, g(r, k) ? (g(r, k + 's') === '-1' ? '-' : '') + g(r, k).replace(/^[-+]/, '') : '0'])) }));
    S.tab.M2 = 'entries';
    await act('entry_save', { narration: val(f, 'narration'), lines: out }, v => `E-${String(v.no).padStart(2, '0')} drafted. The reviewer posts it`);
  }, true);
}
