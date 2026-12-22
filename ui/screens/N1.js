'use strict';
SCREENS.N1 = {
  title: 'Notes', sub: 'Every note is built from the trial balance. What the trial balance cannot say is asked for',
  draw() {
    const y = S.y, c = closed();
    if (c) return { body: c };
    const need = y.asks.filter(a => a.value === null || a.problem), off = noEdit();
    const tabs = [{ id: 'facts', t: 'Facts to enter', n: need.length, hot: true }, { id: 'done', t: 'Facts entered', n: y.asks.length - need.length }, { id: 'notes', t: 'Notes', n: y.pack.notes.length + 2 }];
    if (!S.tab.N1 && !need.length) S.tab.N1 = 'notes';
    const tab = tabOf(tabs);
    if (tab !== 'notes') {
      const list = tab === 'facts' ? need : y.asks.filter(a => !need.includes(a)), groups = [...new Set(list.map(a => a.group))];
      return { tabs, tab, cmd: btn('Save all on this page', 'save', { main: true, off: off || (list.length ? '' : 'Nothing to save') }) + (off ? '' : why('An empty box is left open. For nil, enter 0 or write Nil')), body: `<form class="pagebody" id="facts">${groups.map(g => `<h3 class="eh">${g}</h3>${list.filter(a => a.group === g).map(a => factBox(a, off)).join('')}`).join('') || '<div class="empty"><h3>Nothing left to enter</h3><p>Every fact that the statements need has an answer.</p></div>'}</form>` };
    }
    const word = (note, title, key) => ({ note, title, key, lines: [] });
    const notes = [word(1, 'Corporate information', 'note.corporate'), word(2, 'Material accounting policies', 'note.policies'), ...y.pack.notes, ...[['Contingent liabilities and commitments', 'note.contingent'], ['Related parties and transactions', 'note.related']].map(([t, k]) => word('', t, k))];
    const id = n => n.key || String(n.note);
    if (!notes.some(n => id(n) === S.sel.N1)) S.sel.N1 = '3';
    const cur = notes.find(n => id(n) === S.sel.N1) || notes[0];
    const total = n => n.lines.filter(l => l.kind === 'total').pop() || n.lines.filter(l => l.cy !== null).pop();
    const rows = notes.map(n => `<tr data-row="${id(n)}" class="${n === cur ? 'sel' : ''}"><td class="mono">${n.note}</td><td title="${esc(n.title)}">${esc(n.title)}</td><td class="num">${n.key ? '' : fig(total(n)?.cy)}</td></tr>`);
    const words = n => `<div class="grid"><div class="fp sheet" data-full="${esc(n.title)}">${fullBtn}<div class="sh"><b>${n.note ? n.note + '. ' : ''}${esc(n.title)}</b></div><p style="white-space:pre-wrap;line-height:1.6">${esc(y.asks.find(a => a.key === n.key)?.value ?? 'Not given yet. Enter it under Facts to enter.')}</p></div></div>`;
    return { tabs, tab, cmd: btn('Export linked Excel', 'excel', { main: true }), body: `<div class="n2"><div class="grid" style="border-right:1px solid var(--line)">${table([['No.', 44], ['Note'], [y.unit_label, 104, 'num']], rows)}</div><div id="note" style="min-height:0;display:grid">${cur.key ? words(cur) : statement([cur], cur.title, `Note ${cur.note}: ${cur.title}`)}</div></div>` };
  },
  edit(id) { S.tab.N1 = 'done'; draw(); },
  on: {
    async save() {
      const f = $('#facts'), todo = [];
      for (const b of $$('.factbox', f)) {
        const parts = $$('[data-v]', b).map(x => x.value.trim());
        const v = parts.length > 1 ? (parts.some(Boolean) ? parts.join('|') : '') : parts[0];
        if (v !== b.dataset.was) todo.push([b, v]);
      }
      if (!todo.length) return say('Nothing was changed');
      let saved = 0;
      const wrong = [];
      for (const [b, v] of todo) {
        try { await api('do/fact', { year: S.y.id, key: b.dataset.key, value: v === '' ? null : v }); saved++; } catch (e) { wrong.push([b.dataset.key, e.message, v]); }
      }
      await refresh();
      for (const [k, m, v] of wrong) { const b = $(`.factbox[data-key="${CSS.escape(k)}"]`); if (b) { $('.msg', b).hidden = false; $('.msg', b).textContent = m; const i = $$('[data-v]', b), p = i.length > 1 ? v.split('|') : [v]; i.forEach((x, n) => { x.value = p[n] ?? ''; }); } }
      say(wrong.length ? `${saved} saved, ${wrong.length} not accepted` : `${saved} saved`, wrong.length > 0);
    },
  },
};
const AGES = ['Not due', 'Under 6 months', '6 to 12 months', '1 to 2 years', '2 to 3 years', 'Over 3 years'];
function factBox(a, off) {
  const ro = off ? 'readonly' : '', p = (a.value || '').split('|');
  const money = v => v === '' || v === undefined ? '' : (v < 0 ? '-' : '') + paise(+v);
  const shown = a.kind === 'ageing' ? p.map(money).join('|') : a.kind === 'amount' ? money(a.value ?? '') : a.kind === 'count' ? (a.value ? indian(a.value) : '') : a.value || '';
  const box = a.kind === 'text' ? `<textarea data-v ${ro} maxlength="4000">${esc(shown)}</textarea>` : a.kind === 'ageing' ? `<div class="six">${AGES.map((t, i) => `<label>${t} ₹<input data-v inputmode="decimal" value="${money(a.value ? p[i] : '')}" ${ro}></label>`).join('')}</div>` : `<input data-v inputmode="decimal" value="${esc(shown)}" ${ro} style="max-width:260px" aria-label="${esc(a.label)}">${a.kind === 'amount' ? ' <span class="nay">₹, in full</span>' : ''}`;
  return `<div class="factbox" data-key="${esc(a.key)}" data-was="${esc(a.kind === 'ageing' && !a.value ? '' : shown)}"><div><h4>${esc(a.label)}</h4><p>${esc(a.why)}</p></div><div>${box}<div class="msg err"${a.problem ? '' : ' hidden'}>${esc(a.problem || '')}</div></div></div>`;
}
