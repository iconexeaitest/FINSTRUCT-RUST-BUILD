'use strict';
/* Workings behind the adjustments. The server works everything out from the page; the screen only shows it. */
const WST = { open: ['r', 'To be filled in'], ready: ['r', 'Entry to be drafted'], draft: ['o', 'With the reviewer'], stale: ['r', 'Out of date'], differs: ['r', 'Differs from the books'], waived: ['o', 'Left unadjusted'], done: ['g', 'Agrees'] };
const isNumber = k => ['money', 'percent', 'number'].includes(k);
const usedField = f => !f.formats?.length || f.formats.includes(S.y.kind);
const ledgerText = t => String(t || '').split(';').map(x => x.split('|')[0].trim()).join('; ');
/* ---------- papers, also used on M2 ---------- */
const papersPart = (of, off) => { const l = (S.y.work?.papers || []).filter(p => p.of === of); return part('Papers', `${l.map(p => `<div class="vote"><b>${esc(p.name)}</b><span>${esc(p.by)}, ${esc(p.at.slice(0, 10))}</span><span><button class="tb" data-act="paper" data-arg="${p.id}">Open a copy</button>${off ? '' : ` <button class="tb" data-act="paper_drop" data-arg="${p.id}">Remove</button>`}</span></div>`).join('') || '<p class="nt">Nothing is attached.</p>'}`); };
const attach = of => pickFile('*', f => act('paper_add', { ...f, of }, 'Attached'));
const PAPERS = { paper: id => download(`paper/${S.y.id}/${id}`), paper_drop: id => dialog('Remove the paper', '<p>The copy kept here is deleted. The audit trail keeps its name and fingerprint.</p>', 'Remove', () => act('paper_drop', { id: +id }, 'Removed')) };

/* What is typed and not saved yet stays while the person looks around. */
const workData = w => S.wk?.id === w.id ? S.wk.data : w.data;
function workEdit() {
  const w = current();
  if (S.wk?.id !== w.id) S.wk = { id: w.id, title: w.title, data: structuredClone(w.data) };
  return S.wk;
}
const current = () => S.y.work.list.find(w => String(w.id) === S.sel.W2);
function cellBox(f, typed, shown, at, off) {
  const a = `data-w2="${at}"${off ? ' disabled' : ''} aria-label="${esc(f.label)}"`, v = typed ?? '', bad = shown?.problem && !f.formula ? ' bad-in' : '', start = f.start || '';
  if (f.formula) return `<span title="${esc(shown?.problem || '')}">${shown ? esc(shown.problem ? '–' : shown.text) : ''}</span>`;
  if (f.kind === 'choice') return `<select ${a}>${['', ...f.options].map(o => `<option${o === (v || start) ? ' selected' : ''}>${esc(o)}</option>`).join('')}</select>`;
  if (f.kind === 'ledger') return `<input ${a} class="led-in${bad}" list="ledgers" value="${esc(v.split('|')[0])}"${v.includes('|') ? ` data-code="${esc(v)}" title="New ledger under ${esc(headName(v.split('|')[1].trim()))}"` : ''}>`;
  if (f.kind === 'ledgers') return `<input ${a} class="led-in${bad}" value="${esc(v)}" placeholder="Names, split by ;" title="${esc(ledgerText(v))}">`;
  const hint = f.kind === 'date' ? 'dd-mm-yyyy' : f.kind === 'percent' ? '%' : start;
  return `<input ${a} class="${isNumber(f.kind) ? 'money' : ''}${bad}" value="${esc(v)}" placeholder="${esc(hint)}"${shown?.problem ? ` title="${esc(shown.problem)}"` : ''}>`;
}
function workPage(w, off) {
  const d = workData(w), dirty = S.wk?.id === w.id, s = w.spec;
  const asks = s.asks.filter(usedField), figs = s.figures.filter(f => w.figures[f.key]);
  const grid = t => {
    const cols = t.cols.filter(usedField), rows = d.rows[t.key] || [], out = w.tables.find(x => x.key === t.key);
    const right = f => isNumber(f.kind) ? ' class="num"' : '';
    return `<h3 class="eh">${esc(t.title)}</h3><div class="scrollx wk"><table><thead><tr>${cols.map(f => `<th${right(f)} title="${esc(f.help || '')}">${esc(f.label)}</th>`).join('')}${off ? '' : '<th></th>'}</tr></thead><tbody>${rows.map((r, i) => `<tr>${cols.map(f => `<td${f.formula ? right(f) : ''}>${cellBox(f, r[f.key], dirty ? (f.formula ? null : undefined) : out?.rows[i]?.[f.key], `${t.key}/${i}/${f.key}`, off)}</td>`).join('')}${off ? '' : `<td><button class="tb" data-act="row_drop" data-arg="${t.key}/${i}" aria-label="Remove row ${i + 1}">✕</button></td>`}</tr>`).join('')}</tbody>${rows.length && !dirty && out && Object.keys(out.totals).length ? `<tfoot><tr class="t">${cols.map((f, i) => `<td${right(f)}><b>${esc(out.totals[f.key] ?? (i ? '' : 'Total'))}</b></td>`).join('')}${off ? '' : '<td></td>'}</tr></tfoot>` : ''}</table></div>${off ? '' : `<p>${btn('Add a row', 'row_add', { arg: t.key })}</p>`}`;
  };
  const steps = (w.steps || []).filter(x => x.step || x.now);
  return `<h3 class="eh">${esc(dirty ? S.wk.title : w.title)}</h3><p class="nt">${esc(s.what)}${s.standard ? ` <b>${esc(s.standard)}</b>` : ''}</p>
${dirty ? '<div class="msg warn">Not saved yet. Save to work the figures out again.</div>' : w.problems.length ? `<div class="msg warn">${esc(w.problems[0])}${w.problems.length > 1 ? `, and ${w.problems.length - 1} more` : ''}</div>` : `<div class="msg${WST[w.state][0] === 'g' ? '' : ' warn'}">${esc(w.says)}</div>`}
${asks.length ? `<div class="asks">${asks.map(f => field(f.label + (f.optional ? ', if any' : ''), f.formula ? `<div><b>${esc(w.asks[f.key]?.text || '')}</b></div>` : cellBox(f, d.asks[f.key], dirty ? undefined : w.asks[f.key], `/${f.key}`, off), f.kind === 'text' && f.key === 'why', f.help)).join('')}</div>` : ''}
${s.tables.map(grid).join('')}
${figs.length && !dirty ? `<h3 class="eh">Result</h3><div class="figs">${figs.map(f => `<span>${esc(f.label)}</span><span>${esc(w.figures[f.key].text)}</span>`).join('')}</div>` : ''}
${steps.length && !dirty ? `<h3 class="eh">The books and this working</h3>${table([['Ledger'], ['In the books now ₹', 170, 'num'], ['Entry ₹', 160, 'num'], ['After it ₹', 160, 'num']], steps.map(x => `<tr><td>${esc(x.name)}</td><td class="num">${side(x.now)}</td><td class="num">${x.step ? side(x.step) : '–'}</td><td class="num">${side(x.after)}</td></tr>`))}` : ''}
<h3 class="eh">Remark and state</h3><div class="asks">${field('Remark', `<textarea data-w2="remark"${off ? ' disabled' : ''} maxlength="2000" style="min-height:60px">${esc(d.remark)}</textarea>`, true)}<label class="full"><input type="checkbox" data-w2="in_books" style="width:auto"${d.in_books ? ' checked' : ''}${off ? ' disabled' : ''}> The client's books already carry this adjustment. Compare only</label></div>
<datalist id="ledgers">${S.y.ledgers.map(l => `<option value="${esc(l.name)}">`).join('')}</datalist>`;
}
SCREENS.W2 = {
  title: 'Workings', sub: 'The page behind each adjustment. It proposes the entry, the preparer drafts it and the reviewer posts it',
  draw() {
    const y = S.y, c = closed();
    if (c) return { body: c };
    const off = noEdit(), all = y.work.list, sent = y.types.filter(t => t.status === 'sent').length;
    const tabs = [{ id: 'list', t: 'Workings', n: all.length }, { id: 'types', t: 'Own types', n: sent || y.types.length, hot: sent > 0 }];
    if (!S.tab.W2 && sent && !preparer()) S.tab.W2 = 'types';
    const tab = tabOf(tabs);
    if (tab === 'types') return typesPage(tabs);
    const open = btn('Open a working', 'open', { main: !all.length, off });
    if (!all.length) return { tabs, tab, cmd: open, body: empty('No working is open', 'Open one for depreciation, leases, tax, deferred tax or any other adjustment. Its result becomes a draft entry, and the reviewer sees what stands behind it.') };
    if (!current()) S.sel.W2 = String((all.find(w => WST[w.state][0] === 'r') || all[0]).id);
    const w = current(), dirty = S.wk?.id === w.id, reg = ['fa', 'itdep'].includes(w.spec.id);
    const rows = all.map(x => `<tr data-row="${x.id}" class="${x === w ? 'sel' : ''}"><td title="${esc(x.title)}">${esc(x.title)}</td><td title="${esc(x.says)}">${dot(WST[x.state][0])} ${WST[x.state][1]}</td></tr>`);
    const cmd = (off ? why(off) : dirty || w.state === 'open' ? btn('Save and work out', 'save', { main: true }) : btn('Draft the entry', 'draft', { main: true, off: ['ready', 'stale'].includes(w.state) ? '' : w.state === 'draft' ? 'It waits for the reviewer' : w.spec.lines.length ? 'The books agree' : 'This page has no entry of its own' }))
      + (off ? '' : open) + more(!off && reg && btn('Read an asset register', 'register'), !off && y.work.fills && btn(`Fill ${y.work.fills} cells of the notes`, 'notes'), !off && btn('Attach a paper', 'attach'), !off && w.spec.asks.concat(w.spec.tables.flatMap(t => t.cols)).some(f => f.kind === 'ledger') && btn('Use a new ledger', 'newledger'), !off && btn('Rename', 'rename'), btn('Save workings as Excel', 'file', { arg: 'xlsx' }), btn('Save workings as PDF', 'file', { arg: 'pdf' }), !off && btn('Remove this working', 'drop'));
    return { tabs, tab, cmd, body: `<div class="n2"><div class="grid" style="border-right:1px solid var(--line)">${table([['Working'], ['State', 160]], rows)}</div><div id="note" class="pagebody">${workPage(w, off)}</div></div>`, side: papersPart('w' + w.id, off) + part('Who', `<div class="kv"><span>Last saved</span><span>${esc(w.by)}<br>${esc(w.at)}</span><span>Law and rates</span><span>${esc(w.spec.source || 'As typed')}</span></div>`) };
  },
  on: {
    ...PAPERS,
    open() {
      dialog('Open a working', `<div class="form">${field('What for', select('spec', S.y.work.offered.map(s => [s.id, s.name + (s.standard ? ` (${s.standard})` : '')])), true, 'Fixed assets, leases and the rest come first. Current tax and deferred tax use their results, so open those last.')}</div>`, 'Open', async f => { const v = await act('work_open', { spec: val(f, 'spec') }); S.sel.W2 = String(v.id); S.tab.W2 = 'list'; draw(); });
    },
    async save() { const e = workEdit(), w = current(); for (const t in e.data.rows) e.data.rows[t] = e.data.rows[t].filter(r => Object.values(r).some(v => String(v).trim())); await api('do/work_save', { year: S.y.id, id: w.id, title: e.title, data: e.data }); S.wk = null; await refresh(); say(current()?.problems.length ? 'Saved. Something is still to be filled in' : 'Saved and worked out'); },
    draft: () => dialog('Draft the entry', `<p>${esc(current().title)}. The entry brings the books to this working.</p><div class="form">${field('What it is for', select('present', [['', 'The client passes it in the books'], ['1', 'Presentation only, not for the books']], ''), true)}</div>`, 'Draft', async f => { const v = await act('work_draft', { id: +S.sel.W2, present: !!val(f, 'present') }); say(`E-${String(v.no).padStart(2, '0')} drafted. The reviewer posts it on M2`); }),
    register: () => dialog('Read an asset register', '<p>An Excel file with one asset in a row, or the FAME CA workbook. The assets go to the depreciation working and the blocks to the income tax working. Ledgers you chose before stay chosen.</p>', 'Choose the file', () => pickFile(TB_FILES, async f => { const v = await act('work_assets', { ...f, id: +S.sel.W2 }); S.wk = null; draw(); dialog('Read', `<p>${v.assets} assets and ${v.blocks} tax blocks.</p>${v.notes.length ? `<ul class="errs">${v.notes.map(n => `<li>${esc(n)}</li>`).join('')}</ul>` : ''}`); })),
    notes: () => act('work_notes', {}, v => `${v.cells} cells of the notes are filled. Only empty ones were touched`),
    attach: () => attach('w' + S.sel.W2),
    rename: () => dialog('Rename the working', `<div class="form">${field('Title', input('title', current().title, 'maxlength="120" autofocus'), true)}</div>`, 'Save', f => act('work_save', { id: +S.sel.W2, title: val(f, 'title'), data: workData(current()) }, 'Saved')),
    drop: () => dialog('Remove the working', '<p>Its papers and its draft entry go with it.</p>', 'Remove', async () => { await act('work_drop', { id: +S.sel.W2 }); S.wk = null; S.sel.W2 = undefined; draw(); }),
    file: form => save('workings', form),
    row_add(t) { const e = workEdit(); (e.data.rows[t] ||= []).push({}); draw(); },
    row_drop(a) { const [t, i] = a.split('/'); workEdit().data.rows[t].splice(+i, 1); draw(); },
    newledger() {
      const w = current(), d = workData(w), spots = [...w.spec.asks.filter(f => usedField(f) && f.kind === 'ledger').map(f => ['/' + f.key, f.label]), ...w.spec.tables.flatMap(t => (d.rows[t.key] || []).flatMap((r, i) => t.cols.filter(f => usedField(f) && f.kind === 'ledger').map(f => [`${t.key}/${i}/${f.key}`, `${t.title}, row ${i + 1}: ${f.label}`])))];
      dialog('Use a new ledger', `<p>For a ledger that the trial balance does not have, such as Deferred tax expense.</p><div class="form">${field('Where', select('at', spots), true)}${field('Name of the ledger', input('name', '', 'maxlength="200"'), true)}${field('Head', headPicker('code').replace(' autofocus', ''), true)}</div>`, 'Put it in', async f => { if (!val(f, 'name') || !val(f, 'code')) throw new Error('Give the ledger a name and a head'); setCell(val(f, 'at'), `${val(f, 'name')}|${val(f, 'code')}`); draw(); });
    },
    type_new: () => typeDialog(null), type_edit: id => typeDialog(S.y.types.find(t => t.id === +id)),
    type_yes: id => act('type_approve', { id: +id, approve: true }, 'Approved. It is in the list of workings'),
    type_no: id => askReason('Send the type back', 'The preparer sees your reason.', 'Send back', reason => act('type_approve', { id: +id, approve: false, reason }, 'Sent back')),
    type_row: (k, el) => el.closest('div').querySelector('tbody').insertAdjacentHTML('beforeend', TYPE_ROWS[k]({})),
  },
};
function setCell(at, v) {
  const d = workEdit().data;
  if (at === 'remark') d.remark = v; else if (at === 'in_books') d.in_books = v;
  else { const [t, i, k] = at.split('/'); if (!t) d.asks[i] = v; else d.rows[t][+i][k] = v; }
}
document.addEventListener('change', ev => {
  const el = ev.target.closest('[data-w2]');
  if (!el) return;
  // A new ledger keeps its head as long as its name is not changed.
  const code = el.dataset.code, v = el.type === 'checkbox' ? el.checked : code && code.split('|')[0] === el.value.trim() ? code : el.value.trim();
  setCell(el.dataset.w2, v);
  const id = el.dataset.w2;
  // The redraw waits, so that a click on a button in the same moment still lands.
  setTimeout(() => { const to = document.activeElement?.dataset?.w2; draw(); if (to) $(`[data-w2="${CSS.escape(to)}"]`)?.focus(); else if (document.activeElement === document.body) $(`[data-w2="${CSS.escape(id)}"]`)?.focus({ preventScroll: true }); }, 180);
});

/* ---------- the office's own types ---------- */
const KINDS_OWN = [['money', 'Amount'], ['percent', 'Per cent'], ['number', 'Number'], ['date', 'Date'], ['text', 'Words'], ['ledger', 'Ledger']];
const box = (n, v, l, w) => `<td${w ? ` style="width:${w}px"` : ''}><input name="${n}" value="${esc(v || '')}" aria-label="${l}" spellcheck="false"></td>`;
const kindBox = v => `<td style="width:110px">${select('kind', KINDS_OWN, v || 'money')}</td>`;
const TYPE_ROWS = {
  asks: f => `<tr>${box('key', f.key, 'Short name', 120)}${box('label', f.label, 'Label')}${kindBox(f.kind)}</tr>`,
  cols: f => `<tr>${box('key', f.key, 'Short name', 120)}${box('label', f.label, 'Label')}${kindBox(f.kind)}${box('formula', f.formula, 'Formula')}</tr>`,
  figures: f => `<tr>${box('key', f.key, 'Short name', 120)}${box('label', f.label, 'Label')}${kindBox(f.kind)}${box('formula', f.formula, 'Formula')}</tr>`,
  lines: l => `<tr>${box('label', l.label, 'What')}${box('ledger', l.ledger, 'Short name of the ledger', 130)}<td style="width:190px">${select('basis', [['to', 'Bring the balance to'], ['add', 'Add'], ['rest', 'The other side']], l.basis || 'to')}</td>${box('amount', l.amount, 'Amount, debit positive')}</tr>`,
};
function typesPage(tabs) {
  const l = S.y.types, st = { sent: ['o', 'With the reviewer'], approved: ['g', 'Approved'], rejected: ['r', 'Sent back'], draft: ['', 'Draft'], retired: ['', 'Retired'] };
  const newest = {};
  l.forEach(t => { newest[t.code] = Math.max(newest[t.code] || 0, t.version); });
  const rows = l.map(t => `<tr><td><b>${esc(t.spec.name)}</b><br><span class="nay">${esc(t.spec.what)}</span></td><td class="num">${t.version}</td><td>${dot(st[t.status][0])} ${st[t.status][1]}${t.reason ? `<br><span class="nay">${esc(t.reason)}</span>` : ''}</td><td>${esc(t.maker)}${t.checker ? `<br><span class="nay">${esc(t.checker)}</span>` : ''}</td><td class="num">${preparer() ? (newest[t.code] === t.version ? btn('Change', 'type_edit', { arg: t.id }) : '') : t.status === 'sent' ? btn('Look', 'type_edit', { arg: t.id }) + ' ' + btn('Approve', 'type_yes', { arg: t.id }) + ' ' + btn('Send back', 'type_no', { arg: t.id }) : btn('Look', 'type_edit', { arg: t.id })}</td></tr>`);
  return { tabs, tab: 'types', cmd: btn('Make a type', 'type_new', { main: true, off: preparer() ? '' : 'The preparer makes a type. You approve it' }) + why('A type can be used only after the reviewer approves it. A change makes a new version'), body: l.length ? gridWrap('Own types', table([['Type'], ['Version', 80, 'num'], ['State', 200], ['Made and checked by', 170], ['', 270, 'num']], rows), 'A working keeps the version it began with', 'wrap') : empty('No type of your own yet', 'When a kind of adjustment comes back every year and is not in the list, make a page for it: what is asked, how it is worked out, and the entry that follows. The agents check it, and the reviewer approves it.') };
}
function typeDialog(t) {
  const s = t?.spec || { asks: [{ key: 'expense', label: 'Expense ledger', kind: 'ledger' }, { key: 'provision', label: 'Provision ledger', kind: 'ledger' }, { key: 'base', label: 'Amount it is worked out on', kind: 'money' }, { key: 'rate', label: 'Rate', kind: 'percent' }], tables: [], figures: [{ key: 'due', label: 'Provision needed', kind: 'money', formula: 'round(base * rate, 0)' }], lines: [{ label: 'Provision', ledger: 'provision', basis: 'to', amount: '-due' }, { label: 'Expense', ledger: 'expense', basis: 'rest' }] };
  const g = s.tables[0], head = { asks: ['Short name', 'Label', 'Kind'], cols: ['Short name', 'Label', 'Kind', 'Formula'], figures: ['Short name', 'Label', 'Kind', 'Formula'], lines: ['What', 'Ledger', 'What to do', 'Amount, debit positive'] };
  const rows = (k, title, list, hint) => `<div class="types" data-rows="${k}"><h3 class="eh">${title}</h3>${hint ? `<p class="nt">${hint}</p>` : ''}<table class="lines"><thead><tr>${head[k].map(h => `<th>${h}</th>`).join('')}</tr></thead><tbody>${list.map(TYPE_ROWS[k]).join('')}</tbody></table>${preparer() ? `<p><button type="button" class="tb" data-act="type_row" data-arg="${k}">Add a line</button></p>` : ''}</div>`;
  const html = `<div class="form">${field('Name', input('name', s.name || '', 'maxlength="80" autofocus'))}${field('Standard or law', input('standard', s.standard || '', 'maxlength="80"'))}${field('What it is for', input('what', s.what || '', 'maxlength="300"'), true)}</div>
${rows('asks', '1. What is asked', s.asks, 'The short name is what a formula uses: small letters, no spaces.')}
${rows('cols', '2. A table, if it needs one', g?.cols || [], `Title of the table: <input name="grid" value="${esc(g?.title || '')}" style="width:260px;display:inline-block"> A formula here uses the other columns of the same row. Outside, write sum(rows.amount).`)}
${rows('figures', '3. How it is worked out', s.figures, 'For example: round(base * rate, 0) · max(0, need - have) · if(days > 180, a, b)')}
${rows('lines', '4. The entry', s.lines, 'A credit is negative. "The other side" takes what is left, so the entry always balances.')}
<div class="form">${field('Narration', input('narration', s.narration || '', 'maxlength="300"'), true)}${field('Next year', select('reversing', [['', 'Stays'], ['1', 'Turned round on 1 April']], s.reversing ? '1' : ''))}</div>`;
  if (!preparer()) return dialog(s.name, html, '', null, true);
  dialog(t ? `Change "${s.name}"` : 'Make a type of adjustment', html, 'Send to the reviewer', async f => {
    const read = k => $$(`[data-rows="${k}"] tbody tr`, f).map(r => Object.fromEntries($$('input,select', r).map(i => [i.name, i.value.trim()]))).filter(r => r.key || r.label || r.ledger);
    const old = (list, k) => ({ ...(list || []).find(x => x.key === k.key), ...k }), cols = read('cols').map(k => old(g?.cols, k)), asks = read('asks').map(k => old(s.asks, k));
    const inRow = k => cols.some(c => c.key === k) && !asks.some(a => a.key === k);
    const spec = { ...s, name: val(f, 'name'), standard: val(f, 'standard'), what: val(f, 'what'), narration: val(f, 'narration'), reversing: !!val(f, 'reversing'), asks, tables: cols.length ? [{ key: 'rows', title: val(f, 'grid') || 'Rows', cols }] : [], figures: read('figures').map(k => old(s.figures, k)), lines: read('lines').map((l, i) => ({ ...(s.lines[i] || {}), ...l, amount: l.basis === 'rest' ? '' : l.amount, each: inRow(l.ledger) ? 'rows' : '' })) };
    await act('type_save', { code: t?.code || '', spec }, 'Sent to the reviewer');
    S.tab.W2 = 'types'; draw();
  }, true);
}
