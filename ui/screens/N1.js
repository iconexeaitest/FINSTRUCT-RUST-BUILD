'use strict';
const CONTINGENT = 'Contingent liabilities and commitments';
const fillSample = () => S.y.client.sample && S.y.client.category === 'INDAS' && canEdit() ? more(btn('Fill the sample records', 'sample')) : '';
SCREENS.N1 = {
  title: 'Notes', get sub() { return S.y.kind === 'div2' ? 'Laid out as listed companies publish them. The trial balance fills the notes; client records fill the placeholders' : 'The trial balance fills the notes; client records fill the placeholders'; },
  draw() {
    const y = S.y, c = closed();
    if (c) return { body: c };
    const need = y.asks.filter(a => (a.value === null && !a.optional) || a.problem), off = noOver();
    const tabs = [{ id: 'facts', t: 'Facts to enter', n: need.length, hot: true }, { id: 'done', t: 'Facts entered', n: y.asks.filter(a => a.value !== null && !a.problem).length }, { id: 'notes', t: 'Notes', n: y.pack.notes.length + (y.pack.notes.some(n => n.title === CONTINGENT) ? 2 : 3) }, { id: 'place', t: 'Placeholders', n: y.pack.notes.flatMap(n => n.tables || []).filter(tableOpen).length, hot: true }];
    const bare = y.asks.filter(a => a.optional && a.value === null);
    if (!S.tab.N1 && !need.length) S.tab.N1 = 'notes';
    const waits = y.pack.notes.filter(noteOpen);
    const tab = tabOf(tabs);
    if (tab === 'place') return placeholders(y, tabs, off);
    if (tab !== 'notes') {
      const list = tab === 'facts' ? [...need, ...bare] : y.asks.filter(a => !need.includes(a) && !bare.includes(a)), groups = [...new Set(list.map(a => a.group))];
      return { tabs, tab, cmd: btn('Save all on this page', 'save', { main: true, off: off || (list.length ? '' : 'Nothing to save') }) + fillSample() + (off ? '' : why('An empty box is left open. For nil, enter 0 or write Nil')), body: `<form class="pagebody" id="facts">${groups.map(g => `<h3 class="eh">${g}</h3>${list.filter(a => a.group === g).map(a => factBox(a, off)).join('')}`).join('') || '<div class="empty"><h3>Nothing left to enter</h3><p>Every fact that the statements need has an answer.</p></div>'}</form>` };
    }
    const word = (note, title, key) => ({ note, title, key, lines: [] });
    const notes = [word(1, 'Corporate information', 'note.corporate'), word(2, y.kind === 'div2' ? 'Material accounting policies' : 'Significant accounting policies', 'note.policies'), ...y.pack.notes.map(n => n.title === CONTINGENT ? word(n.note, n.title, 'note.contingent') : n), ...(y.pack.notes.some(n => n.title === CONTINGENT) ? [] : [word('', CONTINGENT, 'note.contingent')])];
    const id = n => n.key || String(n.note);
    if (!notes.some(n => id(n) === S.sel.N1)) S.sel.N1 = '3';
    const cur = notes.find(n => id(n) === S.sel.N1) || notes[0];
    const rows = notes.map(n => `<tr data-row="${id(n)}" class="${n === cur ? 'sel' : ''}"><td class="mono">${n.note}</td><td title="${esc(n.title)}">${esc(n.title)}</td></tr>`);
    const extra = n => (n.tables || []).map(t => tableOpen(t) ? placeLine(t) + (!t.problem && t.rows.some(r => r.cells.some(c => c.is === 'calc' && c.text !== '–')) ? noteTable(t, true) : '') : t.left_out && t.list && !t.rows.length ? '' : noteTable(t, true)).join('') + (['Equity share capital', 'Share capital'].includes(n.title) && y.asks.some(a => a.key === 'note.shares') ? `<h3 class="eh">Rights attached to the shares</h3><p style="white-space:pre-wrap">${esc(y.asks.find(a => a.key === 'note.shares')?.value ?? 'Not given yet. Enter it under Facts to enter.')}</p>` : '');
    const words = n => `<div class="grid"><div class="fp sheet" data-full="${esc(n.title)}">${fullBtn}<div class="sh"><b>${n.note ? n.note + '. ' : ''}${esc(n.title)}</b></div><p style="white-space:pre-wrap;line-height:1.6">${esc(y.asks.find(a => a.key === n.key)?.value ?? 'Not given yet. Enter it under Facts to enter.').replace(/\*\*(.+?)\*\*/g, '<b>$1</b>')}</p>${quotesOf(noteKey(n))}</div></div>`;
    return { tabs, tab, cmd: btn('Next note with a blank placeholder', 'next', { main: true, off: waits.length ? '' : 'Every note is complete' }) + btn('Save linked Excel', 'excel') + fillSample() + (waits.length ? why(`${waits.length} notes wait for client records`) : ''), body: `<div class="n2"><div class="grid" style="border-right:1px solid var(--line)">${table([['No.', 44], ['Note']], rows)}</div><div id="note" style="min-height:0;display:grid">${cur.key ? words(cur) : statement([cur], cur.title, `Note ${cur.note}: ${cur.title}`, { after: extra(cur) + quotesOf(cur.title) })}</div></div>` };
  },
  edit(id) { S.tab.N1 = 'done'; draw(); },
  on: {
    sample: () => dialog('Fill the sample records', '<p>Enters invented facts and note tables for this sample company. What you typed is replaced. This choice does not exist for a real client.</p>', 'Fill them', async () => {
      const send = cells => api('do/fact', { year: S.y.id, cells });
      await send(Object.fromEntries(Object.entries(sampleFacts()).filter(([k]) => S.y.asks.some(a => a.key === k) && !(k === 'note.policies' && S.y.policies.some(p => p.status !== 'new')))));
      await refresh();
      const all = Object.entries(sampleRecords());
      await send(Object.fromEntries(all.filter(([k]) => !k.startsWith('list.'))));
      for (const [key, value] of all.filter(([k]) => k.startsWith('list.'))) await api('do/fact', { year: S.y.id, key, value });
      await refresh();
      say('Invented records entered');
    }),
    next() {
      const list = S.y.pack.notes, open = list.filter(noteOpen), at = list.findIndex(n => String(n.note) === S.sel.N1);
      S.sel.N1 = String((open.find(n => list.indexOf(n) > at) || open[0]).note);
      draw();
      $('#note .grid')?.scrollTo(0, 0);
    },
    open(id) { S.tab.N1 = 'place'; S.sel.N1 = String(S.y.pack.notes.find(n => (n.tables || []).some(t => t.id === id)).note); draw(); $(`#place [data-t="${id}"]`)?.scrollIntoView({ block: 'start' }); },
    blank() {
      const list = S.y.pack.notes, open = list.filter(noteOpen), at = list.findIndex(n => String(n.note) === S.sel.N1);
      S.sel.N1 = String((open.find(n => list.indexOf(n) > at) || open[0]).note);
      draw();
      $('#place')?.scrollTo(0, 0);
    },
    custom() {
      const used = new Set(S.y.pack.notes.flatMap(n => n.tables || []).map(t => t.id)), free = [...Array(20).keys()].map(i => i + 1).find(i => !used.has('custom' + i));
      if (!free) return say('Twenty is the most one year can have', true);
      dialog('Add a placeholder', '<p>For a disclosure that has no place yet. Give it a name, then fill in particulars, both years and remarks.</p><input data-name maxlength="120" aria-label="Name" autofocus>', 'Add', async f => {
        await act('fact', { key: 'custom.' + free, value: $('[data-name]', f).value }, 'Added');
        SCREENS.N1.on.open('custom' + free);
      });
    },
    async drop(id) { await act('fact', { key: 'list.' + id, value: null }); await act('fact', { key: 'custom.' + id.slice(6), value: null }, 'Removed'); },
    fill: id => fillTable(S.y.pack.notes.flatMap(n => n.tables || []).find(t => t.id === id)),
    skip: id => askReason('Leave this table out', 'The reason is kept in the audit trail and shown to the reviewer.', 'Leave it out', r => act('fact', { key: 'skip:' + id, value: r }, 'Left out')),
    unskip: id => act('fact', { key: 'skip:' + id, value: null }, 'Put back'),
    async save() {
      const f = $('#facts'), todo = [];
      for (const b of $$('.factbox', f)) {
        const v = $('[data-v]', b).value.trim();
        if (v !== b.dataset.was) todo.push([b, v]);
      }
      if (!todo.length) return say('Nothing was changed');
      let saved = 0;
      const wrong = [];
      for (const [b, v] of todo) {
        try { await api('do/fact', { year: S.y.id, key: b.dataset.key, value: v === '' ? null : v }); saved++; } catch (e) { wrong.push([b.dataset.key, e.message, v]); }
      }
      await refresh();
      for (const [k, m, v] of wrong) { const b = $(`.factbox[data-key="${CSS.escape(k)}"]`); if (b) { $('.msg', b).hidden = false; $('.msg', b).textContent = m; $('[data-v]', b).value = v; } }
      say(wrong.length ? `${saved} saved, ${wrong.length} not accepted` : `${saved} saved`, wrong.length > 0);
    },
  },
};
function factBox(a, off) {
  const ro = off ? 'readonly' : '';
  const money = v => v === '' || v === undefined ? '' : (v < 0 ? '-' : '') + paise(+v);
  const shown = a.kind === 'amount' ? money(a.value ?? '') : a.kind === 'count' ? (a.value ? indian(a.value) : '') : a.value || '';
  const box = a.kind === 'text' ? `<textarea data-v ${ro} maxlength="4000">${esc(shown)}</textarea>` : `<input data-v inputmode="decimal" value="${esc(shown)}" ${ro} style="max-width:260px" aria-label="${esc(a.label)}">${a.kind === 'amount' ? ' <span class="nay">₹, in full</span>' : ''}`;
  return `<div class="factbox" data-key="${esc(a.key)}" data-was="${esc(shown)}"><div><h4>${esc(a.label)}</h4><p${a.differs ? ' class="nt err"' : ''}>${esc(a.why)}</p></div><div>${box}<div class="msg err"${a.problem ? '' : ' hidden'}>${esc(a.problem || '')}</div></div></div>`;
}
/* What client records fill, kept apart from what the trial balance fills. */
const fillable = t => !!t.list || !!t.left_out || t.rows.some(r => r.cells.some(c => c.fact));
const placeLine = t => `<div class="phl"><span>${esc(t.title)}</span><span class="chip">${t.problem ? 'Does not agree' : 'To fill'}</span><button class="btn" data-act="open" data-arg="${t.id}">Open placeholder</button></div>`;
function placeholders(y, tabs, off) {
  const list = y.pack.notes.filter(n => (n.tables || []).some(fillable)), blank = list.filter(noteOpen);
  const cur = list.find(n => String(n.note) === S.sel.N1) || blank[0] || list[0];
  const state = n => { const t = n.tables.filter(fillable), left = t.filter(tableOpen).length; return left ? (left === t.length ? 'Blank' : `${left} of ${t.length} blank`) : t.every(x => x.left_out) ? 'Not applicable' : 'Filled'; };
  const short = t => t.replace(/ of (\d+) blank/, '/$1').replace('Not applicable', 'N/A');
  const rows = list.map(n => `<tr data-row="${n.note}" class="${n === cur ? 'sel' : ''}"><td class="mono">${n.note}</td><td title="${esc(n.title)}">${esc(n.title)}</td><td class="num" title="${state(n)}"><span class="st">${short(state(n))}</span> ${dot(noteOpen(n) ? 'r' : 'g')}</td></tr>`);
  const tables = cur ? cur.tables.filter(fillable).map(t => `<div data-t="${t.id}">${noteTable(t, off)}</div>`).join('') : '';
  return { tabs, tab: 'place', cmd: btn('Next blank placeholder', 'blank', { main: true, off: blank.length ? '' : 'None is blank' }) + btn('Add your own', 'custom', { off }) + why(blank.length ? y.blanks_allowed ? 'The settings allow signing with a blank one. It is printed as To be filled' : 'The year cannot be signed while one is blank' : 'Filled tables are printed under their notes'), body: `<div class="n2"><div class="grid" style="border-right:1px solid var(--line)">${table([['No.', 40], ['Note'], ['', 84, 'num st']], rows)}</div><div class="grid" id="place"><div class="fp sheet" data-full="${esc(cur?.title || '')}">${fullBtn}<div class="sh"><b>${esc(cur?.title || '')}</b><span>${cur ? `Note ${cur.note} · ${esc(y.unit_label)}` : ''}</span></div>${tables}</div></div></div>` };
}
const tableOpen = t => !t.left_out && (t.needed > 0 || !!t.problem);
const noteOpen = n => (n.tables || []).some(tableOpen);
const shares = v => v === null ? '' : v === 0 ? '–' : v < 0 ? `(${indian(-v)})` : indian(v);
/* One table of a note, in the layout listed companies publish. Yellow cells are entered by a person. */
function noteTable(t, off) {
  if (t.left_out) return `<h3 class="eh">${esc(t.title)}</h3><p class="nt">Left out: ${esc(t.left_out)} ${off ? '' : `<button class="tb" data-act="unskip" data-arg="${t.id}">Put it back</button>`}</p>`;
  const cell = c => c.is === 'blank' ? '<td></td>' : c.is === 'text' ? `<td>${esc(c.text)}</td>` : c.is === 'calc' ? `<td class="num">${esc(c.text)}</td>` : c.is === 'words' ? (c.text ? `<td class="given">${esc(c.text)}</td>` : c.need ? '<td class="ask">To fill</td>' : '<td></td>') : c.line.cy === null ? `<td class="ask">${c.fact ? 'To fill' : ''}</td>` : `<td class="num${c.fact ? ' given' : ''}">${c.count ? shares(c.line.cy) : fig(c.line.cy)}</td>`;
  const n = t.cols.length;
  const rows = t.rows.map(r => r.kind === 'group' ? `<tr class="gh"><td colspan="${n + 1}">${esc(r.label)}</td></tr>` : `<tr class="${r.kind === 'total' ? 't gt' : r.kind === 'subtotal' ? 't' : ''}"><td>${esc(r.label)}</td>${r.cells.map(cell).join('')}</tr>`).join('');
  const state = t.problem ? `<p class="err nt">${esc(t.problem)}</p>` : t.rounding ? `<p class="nt">${esc(t.rounding)}</p>` : '';
  const words = i => t.list ? t.list.cols[i]?.[1] === 'text' : t.rows.some(r => ['text', 'words'].includes(r.cells[i]?.is));
  const can = t.list || t.rows.some(r => r.cells.some(c => c.fact));
  return `<div class="nthead"><h3 class="eh">${esc(t.title)}</h3>${off || !can ? '' : `<button class="tb" data-act="fill" data-arg="${t.id}">${t.needed ? 'Fill in' : 'Change'}</button>${t.needed ? `<button class="tb" data-act="skip" data-arg="${t.id}">Not applicable</button>` : ''}${t.id.startsWith('custom') ? `<button class="tb" data-act="drop" data-arg="${t.id}">Remove</button>` : ''}`}</div>${state}<div class="ntwrap"><table class="legs eg fs nt-t" style="min-width:${t.rows.some(r => r.cells.some(c => c.is === 'text' || c.is === 'words')) ? 180 + n * 90 : 150 + n * 60}px"><tr class="hd"><td style="width:${n > 5 ? 150 : 240}px">Particulars</td>${t.cols.map((c, i) => `<td${words(i) ? '' : ' class="num"'}>${esc(c)}</td>`).join('')}</tr>${rows}${t.list && !t.rows.some(r => r.kind === 'line') ? `<tr><td colspan="${n + 1}" class="ask" style="text-align:left">To fill</td></tr>` : ''}</table></div>`;
}
/* Fills a table in rupees. A block copied from Excel can be pasted into the first cell. */
function fillTable(t) {
  const money = c => c.line.cy === null ? '' : c.count ? String(c.line.cy) : (c.line.cy < 0 ? '-' : '') + paise(c.line.cy);
  const box = (attr, v, label) => `<input ${attr} inputmode="decimal" value="${esc(v)}" aria-label="${esc(label)}">`;
  const hint = '<p>Amounts in full rupees, shares in numbers. A block copied from Excel can be pasted into any cell. An empty cell stays open.</p>';
  if (t.list) {
    // A row that the program works out below the given ones is never taken for a given one.
    const was = t.rows.slice(0, t.list.rows);
    const line = r => `<tr><td><input data-n value="${esc(r?.label || '')}" maxlength="200" aria-label="Name"></td>${(own => t.list.cols.map(([c, is], i) => `<td>${box(is === 'text' ? 'data-c data-t' : 'data-c', own[i] ? (is === 'text' ? own[i].text : money(own[i])) : '', c)}</td>`).join(''))(r ? r.cells.filter(c => c.is === 'figure' || c.is === 'text') : [])}</tr>`;
    const f = dialog(t.title, `${hint}<table class="legs fillt"><tr class="hd"><td>Name</td>${t.list.cols.map(([c, is]) => `<td${is === 'text' ? '' : ' class="num"'}>${esc(c)}</td>`).join('')}</tr><tbody>${[...was, null, null, null].map(line).join('')}</tbody></table><button type="button" class="btn" data-more>Add a row</button>`, 'Save', f => {
      const rows = $$('.fillt tbody:last-of-type tr', f).map(r => [$('[data-n]', r).value.trim().replaceAll('|', '/'), ...$$('[data-c]', r).map(x => x.value.trim().replaceAll('|', '/') || ('t' in x.dataset ? '' : '0'))]).filter(r => r[0] || r.slice(1).some(v => v !== '0' && v !== ''));
      return act('fact', { key: t.list.key, value: rows.length ? rows.map(r => r.join('|')).join('\n') : null }, 'Saved');
    }, true);
    $('[data-more]', f).onclick = () => $('.fillt tbody:last-of-type', f).insertAdjacentHTML('beforeend', line(null));
    return pasteInto(f);
  }
  const has = t.rows.filter(r => r.kind === 'group' || r.cells.some(c => c.fact));
  const f = dialog(t.title, `${hint}<div class="ntwrap"><table class="legs fillt"><tr class="hd"><td>Particulars</td>${t.cols.map(c => `<td class="num">${esc(c)}</td>`).join('')}</tr>${has.map(r => r.kind === 'group' ? `<tr class="gh"><td colspan="${t.cols.length + 1}">${esc(r.label)}</td></tr>` : `<tr><td>${esc(r.label)}</td>${r.cells.map((c, i) => c.is === 'words' ? `<td><input data-t data-c data-k="${esc(c.fact)}" data-was="${esc(c.text || '')}" value="${esc(c.text || '')}" maxlength="1000" aria-label="${esc(r.label + ', ' + t.cols[i])}"></td>` : c.fact ? `<td>${box(`data-c data-k="${esc(c.fact)}" data-was="${esc(money(c))}"`, money(c), `${r.label}, ${t.cols[i]}`)}</td>` : `<td class="num">${c.is === 'figure' && c.line.cy !== null ? (c.count ? shares(c.line.cy) : paise(c.line.cy)) : ''}</td>`).join('')}</tr>`).join('')}</table></div><button type="button" class="btn" data-nil>Put nil in the empty cells</button>`, 'Save', f => {
    const cells = Object.fromEntries($$('[data-k]', f).filter(x => x.value.trim() !== x.dataset.was).map(x => [x.dataset.k, x.value.trim() || null]));
    if (!Object.keys(cells).length) return say('Nothing was changed');
    return act('fact', { cells }, 'Saved');
  }, true);
  $('[data-nil]', f).onclick = () => $$('[data-k]', f).forEach(x => { if (!x.value.trim() && !('t' in x.dataset)) x.value = '0'; });
  pasteInto(f);
}
function pasteInto(f) {
  f.addEventListener('paste', ev => {
    const text = ev.clipboardData.getData('text'), first = ev.target.closest('input');
    if (!first || !/[\t\n]/.test(text.trim())) return;
    ev.preventDefault();
    const rows = $$('tr', f).filter(r => $('input', r)), r0 = rows.indexOf(first.closest('tr')), c0 = $$('input', rows[r0]).indexOf(first);
    text.replace(/\r?\n$/, '').split(/\r?\n/).forEach((l, r) => l.split('\t').forEach((v, c) => { const x = rows[r0 + r] && $$('input', rows[r0 + r])[c0 + c]; if (x) x.value = v.trim(); }));
  });
}
