'use strict';
/* The reference library, and quoting an entry beside a note. The entries are in our own words; the official text is one click away. */
const LIB = { q: '', from: 'mine' };
function library() {
  if (!LIB.all && !LIB.asked) {
    LIB.asked = true;
    api('library').then(v => { LIB.all = v; LIB.by = Object.fromEntries(v.map(e => [e.id, e])); if (['L1', 'N1'].includes(S.screen)) draw(); }).catch(e => { LIB.asked = false; say(e.message, true); });
  }
  return LIB.all;
}
/* The frameworks of the client that is open. */
const mineOf = () => ({ div2: ['Schedule III, Division II', 'Other Ind AS', ...(S.y.new_format_applies ? ['Ind AS 118', 'Ind AS 7 (as amended by Ind AS 118)'] : [])], div1: ['Schedule III, Division I', 'Accounting Standards (AS)'], llp: ['ICAI: LLPs', 'ICAI: AS for non-company entities', 'Accounting Standards (AS)'] }[S.y.kind] || ['ICAI: non-corporate entities', 'ICAI: AS for non-company entities', 'Accounting Standards (AS)']);
/* Every word must be there. Entries that have them in the title come first. */
function findEntries(q, list) {
  const w = q.toLowerCase().split(/\s+/).filter(Boolean), text = e => [e.id, e.title, e.provision, ...e.supports, ...e.heads, ...e.simple_text, ...e.exceptions].join(' ').toLowerCase();
  if (!w.length) return list;
  const rank = e => w.every(x => (e.id + ' ' + e.title).toLowerCase().includes(x)) ? 0 : w.every(x => [e.provision, ...e.supports, ...e.heads].join(' ').toLowerCase().includes(x)) ? 1 : 2;
  return list.filter(e => w.every(x => text(e).includes(x))).map((e, i) => [rank(e), i, e]).sort((a, b) => a[0] - b[0] || a[1] - b[1]).map(x => x[2]);
}
const isoDate = d => d ? d.split('-').reverse().join('-') : '';
function entryView(e) {
  const list = t => `<ul class="lib">${t.map(x => `<li>${esc(x)}</li>`).join('')}</ul>`;
  const when = [e.applies_from && 'From ' + isoDate(e.applies_from), e.applies_to && 'up to ' + isoDate(e.applies_to), e.amended_by].filter(Boolean).join(', ');
  return `<h3 class="eh">${esc(e.title)}</h3><p class="nt"><b>${esc(e.provision)}</b></p>${list(e.simple_text)}${e.exceptions.length ? `<h3 class="eh">Note also</h3>${list(e.exceptions)}` : ''}${when ? `<h3 class="eh">When it applies</h3><p>${esc(when)}${e.date_basis ? `<br><span class="nay">${esc(e.date_basis)}</span>` : ''}</p>` : ''}
<h3 class="eh">Official text</h3>${e.links.map((l, i) => `<p class="phl plain"><span>${esc(l.label)}</span><button type="button" class="tb" data-act="official" data-arg="${e.id}|${i}">Open</button><button type="button" class="tb" data-act="copylink" data-arg="${e.id}|${i}">Copy link</button></p>`).join('')}
<p class="nay">A summary in simple words. The official text prevails.${e.source_note.map(x => ' ' + esc(x)).join('')} ${esc(e.id)}, version ${e.version}, checked ${isoDate(e.checked_on)}.</p>`;
}
const noteKey = n => n.key === 'note.policies' ? 'Accounting policies' : n.title;
const quotable = () => ['Corporate information', 'Accounting policies', ...S.y.pack.notes.map(n => n.title), 'Contingent liabilities and commitments'];
const quoteWhy = () => !S.y ? 'Open a client year to quote it' : !S.y.pack ? 'Confirm the mapping first' : noEdit();
/* What stands beside one note: the quotes, and what the memory agent recalls. It is working paper evidence and is not printed. */
function quotesOf(title) {
  const mine = S.y.study.quotes.filter(q => q.note === title), before = library() ? S.y.study.recalled[title] || [] : [], off = noEdit();
  if (!mine.length && off) return '';
  const line = (t, sub, b) => `<div class="phl plain"><span><b>${esc(t)}</b><br><small>${esc(sub)}</small></span>${b}</div>`;
  return `<div class="quotes"><div class="nthead"><h3 class="eh">Provisions quoted</h3>${off ? '' : `<button class="tb" data-act="quote" data-arg="${esc(title)}">Quote a provision</button>`}</div>${mine.length ? '' : '<p class="nt">None yet. A quote is evidence for the reviewer. It is not printed with the note.</p>'}
${mine.map(q => line(q.entry.title, `${q.entry.provision}${q.remark ? '. ' + q.remark : ''}`, `<button class="tb" data-act="readquote" data-arg="${q.id}">Read</button>${off ? '' : `<button class="tb" data-act="unquote" data-arg="${q.id}">Remove</button>`}`)).join('')}
${off ? '' : before.map(b => `<div class="recall">${line(LIB.by[b.entry].title, `Memory agent: quoted ${b.same_client ? 'for this client in another year' : `before for the same disclosure${b.times > 1 ? `, ${b.times} times` : ''}`}`, `<button class="tb" data-act="requote" data-arg="${esc(title)}|${b.entry}">Quote it</button><button class="tb" data-act="aside" data-arg="${esc(title)}|${b.entry}">Not here</button>`)}</div>`).join('')}</div>`;
}
/* Choose an entry for a note, or a note for an entry. */
function quoteDialog(note, id) {
  const remark = field('Remark for the reviewer (optional)', '<textarea name="remark" maxlength="1000"></textarea>', true);
  const save = f => { if (!val(f, 'entry')) throw new Error('Choose a provision'); return act('quote', { note: note || val(f, 'note'), entry: val(f, 'entry'), remark: val(f, 'remark') }, 'Quoted'); };
  if (id) return dialog('Quote beside a note', `<p><b>${esc(LIB.by[id].title)}</b><br>${esc(LIB.by[id].provision)}</p><input type="hidden" name="entry" value="${id}"><div class="form">${field('Note', select('note', quotable().map(n => [n, n]), quotable().find(n => S.y.study.fits[n]?.includes(id))), true)}${remark}</div>`, 'Quote it', save);
  const f = dialog('Quote a provision: ' + note, `<input type="hidden" name="entry"><input data-find placeholder="Search the library" aria-label="Search the library" autocomplete="off" autofocus><div class="heads" data-hits></div><div data-read></div><div class="form">${remark}</div>`, 'Quote it', save, true);
  const taken = new Set(S.y.study.quotes.filter(q => q.note === note).map(q => q.entry.id)), own = mineOf();
  const show = () => {
    const q = $('[data-find]', f).value.trim(), fits = (S.y.study.fits[note] || []).map(i => LIB.by[i]);
    const list = (q ? findEntries(q, [...LIB.all].sort((a, b) => own.includes(b.framework) - own.includes(a.framework))) : fits).filter(e => !taken.has(e.id)).slice(0, 40);
    $('[data-hits]', f).innerHTML = list.map(e => `<button type="button" data-e="${e.id}"><b>${esc(e.title)}</b><br><small>${esc(e.provision)}</small></button>`).join('') || `<button type="button" disabled>${q ? 'Nothing found' : 'Nothing is proposed for this note. Search the library'}</button>`;
  };
  show();
  $('[data-find]', f).oninput = show;
  $('[data-hits]', f).onclick = ev => {
    const b = ev.target.closest('[data-e]');
    if (!b) return;
    f.elements.entry.value = b.dataset.e;
    $$('[data-e]', f).forEach(x => x.classList.toggle('on', x === b));
    $('[data-read]', f).innerHTML = entryView(LIB.by[b.dataset.e]);
  };
}
const two = t => { const i = t.lastIndexOf('|'); return [t.slice(0, i), t.slice(i + 1)]; };
Object.assign(COMMON, {
  official: async a => { const [id, n] = two(a), v = await api('official', { entry: id, link: +n }); if (v.url) window.open(v.url, '_blank', 'noopener'); },
  copylink: async a => { const [id, n] = two(a); await navigator.clipboard.writeText(LIB.by[id].links[+n].url); say('Link copied'); },
  quote: note => { if (library()) quoteDialog(note); },
  requote: a => { const [note, entry] = two(a); return act('quote', { note, entry }, 'Quoted'); },
  aside: a => { const [note, entry] = two(a); return act('quote_aside', { note, entry }, 'Put aside for this year'); },
  unquote: id => act('unquote', { id: +id }, 'Removed'),
  readquote: id => { const q = S.y.study.quotes.find(x => x.id === +id); dialog('Quoted beside ' + q.note, `${entryView(q.entry)}${q.remark ? `<h3 class="eh">Remark</h3><p>${esc(q.remark)}</p>` : ''}<p class="nay">Quoted by ${esc(q.by)}, ${esc(q.at)}</p>`, '', null, true); },
  provisions: () => download(`word/${S.y.id}/provisions`),
});
const libList = () => {
  const pool = LIB.from === 'mine' && S.y ? LIB.all.filter(e => mineOf().includes(e.framework)) : LIB.from === 'all' || LIB.from === 'mine' ? LIB.all : LIB.all.filter(e => e.framework === LIB.from);
  return findEntries(LIB.q, pool);
};
const libRows = (list, cur) => table([['Provision']], list.map(e => `<tr data-row="${e.id}" class="${e === cur ? 'sel' : ''}"><td title="${esc(e.id)}">${esc(e.title)}<br><small class="nay">${esc(e.framework)}</small></td></tr>`));
document.addEventListener('input', ev => {
  if (!ev.target.matches('[data-lib]')) return;
  LIB.q = ev.target.value;
  const list = libList(), cur = list[0];
  S.sel.L1 = cur?.id;
  $('#liblist').innerHTML = libRows(list, cur);
  $('#note').innerHTML = cur ? entryView(cur) : '<p>Nothing found. Try fewer words, or all frameworks.</p>';
});
SCREENS.L1 = {
  title: 'Reference library', sub: 'Provisions in simple words, each with a link to the official text. Quote one beside a note as evidence',
  draw() {
    if (!library()) return { body: '<div class="grid"><div class="empty"><p>Opening the library…</p></div></div>' };
    const list = libList(), cur = list.find(e => e.id === S.sel.L1) || list[0], off = quoteWhy();
    const from = [...(S.y ? [['mine', 'For this client']] : []), ['all', 'All frameworks'], ...[...new Set(LIB.all.map(e => e.framework))].map(f => [f, f])];
    return {
      cmd: `<input data-lib value="${esc(LIB.q)}" placeholder="Search, for example ageing" aria-label="Search the library" style="width:230px"><select data-change="from" aria-label="Framework">${from.map(([v, t]) => `<option value="${esc(v)}"${v === LIB.from ? ' selected' : ''}>${esc(t)}</option>`).join('')}</select>${btn('Quote beside a note', 'quotethis', { main: true, off: cur ? off : 'Nothing is chosen' })}`,
      body: `<div class="n2"><div class="grid" id="liblist" style="border-right:1px solid var(--line)">${libRows(list, cur)}</div><div id="note" class="pagebody">${cur ? entryView(cur) : '<p>Nothing found. Try fewer words, or all frameworks.</p>'}</div></div>`,
    };
  },
  on: {
    from: (_, el) => { LIB.from = el.value; S.sel.L1 = null; draw(); },
    quotethis: () => quoteDialog(null, S.sel.L1 && LIB.by[S.sel.L1] ? S.sel.L1 : libList()[0].id),
  },
};
