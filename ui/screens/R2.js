'use strict';
/* The three report screens: questions, checks against the figures, the opinion, and the report itself. */
const OPINIONS = [['unmodified', 'Unmodified (clean)'], ['qualified', 'Qualified'], ['adverse', 'Adverse'], ['disclaimer', 'Disclaimer of opinion']];
const marked = t => esc(t).replace(/\*\*(.+?)\*\*/g, '<b>$1</b>').replace(/\[Not yet answered: [^\]]*\]/g, m => `<mark>${m}</mark>`).replace(/\n/g, '<br>');
function reportSheet(r) {
  const own = new Map(r.doc.own.map(o => [o.block, o.standard])), formed = new Map((r.doc.formed || []).map(o => [o.block, o.standard])), can = preparer() && !r.signed;
  const change = (b, i) => own.has(i) ? `<span class="chip">Own words</span>${can ? `<button class="tb pen" data-act="pen" data-arg="${i}">Change</button>` : ''}` : formed.has(i) ? `<span class="chip">Your format</span>${can && formed.get(i) ? `<button class="tb pen" data-act="pen" data-arg="${i}">Change</button>` : ''}` : can && !b.text.includes('[Not yet answered: ') ? `<button class="tb pen" data-act="pen" data-arg="${i}">Change the words</button>` : '';
  const html = r.doc.blocks.map((b, i) => {
    if (b.is === 'title') return `<h2 class="rt">${marked(b.text)}</h2>`;
    if (b.is === 'heading') return b.level === 1 ? `<h3 class="rh">${marked(b.text)}</h3>` : `<h4 class="rh">${marked(b.text)}</h4>`;
    if (b.is === 'para') return `<div class="rp ${b.style}" style="margin-left:${b.level * 30}px"><p>${marked(b.text)}</p>${change(b, i)}</div>`;
    if (b.is === 'item') return `<div class="rp ri2 ${b.style}" style="margin-left:${b.level * 30}px"><span>${esc(b.mark)}</span><p>${marked(b.text)}</p>${change(b, i)}</div>`;
    if (b.is === 'table') return `<div class="ntwrap"><table class="legs eg rtab"><tr class="hd">${b.head.map((h, k) => `<td${b.figures.includes(k) ? ' class="num"' : ''} style="width:${Math.round(b.widths[k] * 100 / b.widths.reduce((a, x) => a + x, 0))}%">${marked(h)}</td>`).join('')}</tr>${b.rows.map((x, n) => `<tr${b.bold.includes(n) ? ' class="t"' : ''}>${x.map((c, k) => `<td${b.figures.includes(k) ? ' class="num"' : ''}>${marked(c)}</td>`).join('')}</tr>`).join('')}</table></div>`;
    if (b.is === 'sign') return `<div class="rsign"><div>${b.left.map(marked).join('<br>')}</div><div>${b.right.map(marked).join('<br>')}</div></div>`;
    return b.is === 'break' ? '<hr class="rbreak">' : '';
  }).join('');
  const top = (r.doc.look?.letterhead || []).map(esc).join('<br>');
  return `<div class="grid"><div class="fp sheet rep" data-full="${esc(r.title)}">${fullBtn}<div class="sh"><b>${esc(S.y.client.name)}</b><span>${r.signed ? `Signed by ${esc(r.signed.by)} on ${esc(r.signed.at)}` : '<span class="watermark">DRAFT</span>'}</span></div>${top ? `<p class="rhead">${top}</p>` : ''}${html}</div></div>`;
}
function opinionPage() {
  const r = S.rep, o = r.opinion || {}, p = r.proposal, off = preparer() ? 'Only the reviewer confirms the opinion' : repOf('auditor').signed ? 'The report is signed' : '', dis = off ? ' disabled' : '';
  const area = (n, l, h) => field(l, `<textarea name="${n}" maxlength="20000"${dis}>${esc(o[n] || '')}</textarea>`, true, h);
  const signs = p.signs.length ? `<ul class="signs">${p.signs.map(s => `<li>${dot(s.going_concern ? 'r' : 'o')}<span>${esc(s.text)}</span></li>`).join('')}</ul>` : '<p class="nt">The figures and the answers show nothing that calls for a modified opinion.</p>';
  return `<form class="pagebody" id="opinion">${r.stale ? '<div class="msg err">The figures have changed since the opinion was confirmed. The reviewer looks at it again and confirms it once more.</div>' : ''}
<h3 class="eh">What the figures and the answers show</h3>${signs}${p.cautions.map(c => `<div class="msg warn">${esc(c)}</div>`).join('')}
<h3 class="eh">The opinion</h3><p class="nt">${r.opinion ? `Confirmed by ${esc(o.by)} on ${esc(o.at)}.` : 'Not confirmed yet.'} The program only points to signs. The reviewer decides.</p>
<div class="form">${field('Opinion', select('opinion', [['', 'Not decided'], ...OPINIONS], o.opinion || '', off))}${area('basis', 'Basis for a modified opinion', 'The matter and its effect on the statements (SA 705). Leave it empty for a clean opinion.')}
${area('going_concern', 'Material uncertainty related to going concern', 'SA 570. Leave it empty if there is none.')}${p.going_concern && !off ? '<div class="f full"><button type="button" class="btn" data-act="proposed">Put in the proposed paragraph</button></div>' : ''}
${area('emphasis', 'Emphasis of matter', 'SA 706. Leave it empty if there is none.')}${area('other', 'Other matter', 'SA 706. Leave it empty if there is none.')}${isCompany() ? area('board', "The Board's explanation of the auditors' remarks", "Section 134(3)(f). Printed in the Board's report.") : ''}</div></form>`;
}
/* A reason closes most of them. Rule 'fix' asks for another answer. */
const openConflict = x => !x.why || x.rule === 'fix';
const isCompany = () => ['COMPANY', 'SECTION8'].includes(S.y.client.entity);
function reportScreen(kind, title, sub) {
  return {
    title, sub,
    draw() {
      const c = closed();
      if (c) return { body: c };
      if (!repData()) return waiting;
      const r = repOf(kind);
      if (r.not_needed) return { cmd: btn('About the client', 'client', { main: true }), body: `<div class="grid"><div class="empty"><h3>Not needed</h3><p>${esc(r.not_needed)}.</p></div></div>` };
      const left = r.conflicts.filter(openConflict).length, off = answerOff() || (r.signed ? 'The report is signed' : '');
      const q = r.asked.filter(([k]) => !S.rep.profile.includes(k)), waits = q.filter(([k, may]) => !may && !S.rep.questions.find(x => x.key === k)?.answer).length;
      const tabs = [{ id: 'ask', t: 'Questions', n: waits, hot: true }, ...(kind === 'auditor' ? [{ id: 'opinion', t: 'Opinion', n: S.rep.opinion && !S.rep.stale ? undefined : 1, hot: true }] : []), { id: 'against', t: 'Against the figures', n: left, hot: true }, { id: 'report', t: 'Report' }, { id: 'format', t: 'Format', n: formatsOpen(kind) || undefined, hot: true }], tab = tabOf(tabs);
      if (tab === 'ask') return { tabs, tab, cmd: saveCmd(off), body: questionPage(q, off) };
      if (tab === 'opinion') return { tabs, tab, cmd: btn('Confirm the opinion', 'opinion', { off: preparer() ? 'Only the reviewer confirms it' : r.signed ? 'The report is signed' : '' }), body: opinionPage() };
      if (tab === 'against') return { tabs, tab, cmd: why('Correct the answer, or say why both stand. Where two papers contradict each other, the explanation is printed'), body: gridWrap('Against the figures', table([['', 26], ['What does not agree'], ['Why the answer stays', 300], ['', 200]], r.conflicts.map(x => `<tr><td>${dot(openConflict(x) ? 'r' : 'g')}</td><td>${esc(x.text)}</td><td>${x.rule === 'fix' ? 'Only another answer closes this' : esc(x.why || '')}</td><td class="num">${off || x.rule === 'fix' ? '' : `<button class="btn" data-act="keep" data-arg="${x.id}">${x.why ? 'Change' : x.rule === 'print' ? 'Explain in the report' : 'Keep the answer'}</button>`}</td></tr>`)), 'The answers are compared with the statements and with each other', 'wrap') };
      if (tab === 'format') return { tabs, tab, ...formatPage(kind, r.signed ? 'The report is signed' : '') };
      const sign = preparer() ? '' : r.signed ? btn('Take the signature back', 'unsign') : btn('Sign the report', 'sign', { off: r.open[0] });
      return { tabs, tab, cmd: btn(r.signed ? 'Save the signed Word file' : 'Save a draft Word file', 'word', { arg: kind, main: true }) + sign + btn('PDF', 'pdf', { arg: kind }) + (r.gaps.length && preparer() ? why(`${r.gaps.length} open, in yellow`) : ''), body: reportSheet(r) };
    },
    on: {
      ...REPORT,
      ...formatActs(kind, title),
      client: () => { S.tab.R1 = 'about'; go('R1'); },
      keep(id) {
        const x = repOf(kind).conflicts.find(x => x.id === id), print = x.rule === 'print';
        dialog(print ? 'Explain in the report' : 'Keep the answer', `<p>${esc(x.text)}.</p><div class="form">${field(print ? `The explanation, as it is printed in ${kind === 'notice' ? 'the notice' : "the Board's report"}` : 'Why the answer is right', `<textarea name="reason" maxlength="1000" autofocus>${esc(x.why || '')}</textarea>`, true, print ? 'The members read this. Write full sentences. Empty it to take it out.' : 'Empty it to take the reason out.')}</div>`, 'Save', f => act('conflict_why', { conflict: id, reason: val(f, 'reason') }, 'Saved'));
      },
      pen(i) {
        const r = repOf(kind), formed = (r.doc.formed || []).find(o => o.block === +i), own = r.doc.own.find(o => o.block === +i) || formed, now = r.doc.blocks[i].text;
        dialog('Change the words', `<p>The change holds for this report. When an answer or a figure changes this paragraph, the standard words come back.</p><div class="form">${field('Paragraph', `<textarea name="words" maxlength="20000" style="min-height:220px" autofocus>${esc(now)}</textarea>`, true, 'Two stars on each side make a word bold. Empty it to put the standard words back.' + (S.rep.formats.some(f => f.kind === kind && f.chosen) ? ' Where your format has words for it, those come back.' : ''))}</div>`, 'Save', f => act('own_words', { kind, standard: own ? own.standard : now, words: val(f, 'words') }, 'Saved'), true);
      },
      proposed: () => { $('#opinion').elements.going_concern.value = S.rep.proposal.going_concern; say('Put in. Write the number of the note, then confirm'); },
      opinion() {
        const f = $('#opinion'), d = Object.fromEntries(['opinion', 'basis', 'going_concern', 'emphasis', 'other', 'board'].map(k => [k, val(f, k)]));
        if (!d.opinion) throw new Error('Choose the opinion');
        dialog('Confirm the opinion', `<p>You are confirming <b>${esc(OPINIONS.find(o => o[0] === d.opinion)[1])}</b> for <b>${esc(S.y.client.name)}</b>, ${fy(S.y.year_end)}. If a figure changes later, the program asks for it again.</p>`, 'Confirm', () => act('opinion', { decision: d }, 'The opinion is confirmed'));
      },
      sign: () => dialog(`Sign: ${title}`, `<p>The text is kept as it stands now for <b>${esc(S.y.client.name)}</b>, ${fy(S.y.year_end)}, and the Word file is no longer marked as a draft. The signature with ink or a digital certificate is still put on the Word file or its PDF.</p>`, 'Sign', () => act('report_sign', { kind }, 'Signed')),
      unsign: () => askReason('Take the signature back', 'The report becomes a draft again. The reason stays in the audit trail.', 'Take it back', reason => act('report_unsign', { kind, reason }, 'It is a draft again')),
    },
  };
}
/* ---------- the words of the report: the program's, or a format of the office's own ---------- */
const FST = { draft: ['o', 'Draft'], sent: ['o', 'With the reviewer'], returned: ['r', 'Sent back'], approved: ['g', 'Approved'] };
const PARA = { used: ['g', 'Yours is used'], check: ['o', 'Check'], old: ['r', 'Older law'], extra: ['', 'Only in yours'], program: ['', "Only the program's"] };
const formatsOf = kind => S.rep.formats.filter(f => f.kind === kind);
const extrasOpen = f => f.chosen ? (f.rows || []).filter(x => x.state === 'extra' && x.use && !x.answer).length : 0;
const formatsOpen = kind => formatsOf(kind).reduce((n, f) => n + (f.status === (preparer() ? 'returned' : 'sent') ? 1 : 0) + (preparer() ? extrasOpen(f) : 0), 0);
const openFormat = kind => formatsOf(kind).find(f => f.id === (S.fmt ||= {})[kind] && f.rows);
const begins = t => { const w = t.replace(/\*\*/g, '').split(/\s+/), n = w.slice(0, 11).join(' '); return esc(n) + (w.length > 11 ? ' …' : ''); };
/* The preparer decides on what the program did not take by itself. */
const undecided = x => ['check', 'old', 'extra'].includes(x.state) && !x.use;
function formatPage(kind, signed) {
  const f = openFormat(kind), all = formatsOf(kind), using = all.find(x => x.chosen), mine = preparer();
  if (!f) {
    const off = !mine ? 'Only the preparer chooses the format' : signed;
    const use = (on, id) => on ? '<b>In use</b>' : off ? '' : `<button class="btn" data-act="use" data-arg="${id}">Use</button>`;
    const rows = [`<tr><td><b>The program's words</b></td><td></td><td>${dot('g')} Always there</td><td class="num">${use(!using, '')}</td></tr>`, ...all.map(x => `<tr data-format="${x.id}"><td>${esc(x.title)}<span class="nay"> · version ${x.version} · from ${esc(x.source)}</span></td><td>${x.office ? 'Every client' : 'This client'}</td><td>${dot(FST[x.status][0])} ${FST[x.status][1]}</td><td class="num">${x.rows ? `<button class="btn" data-act="openformat" data-arg="${x.id}">Open</button> ` : ''}${x.status === 'approved' ? use(x.chosen, x.id) : ''}</td></tr>`)];
    return {
      cmd: mine ? btn('Read a Word file', 'readfile', { main: true }) + btn("Take last year's report", 'readlast') + more(btn('Add a reference file', 'addref'), btn('Change the look', 'look', { off: signed })) : why('The preparer brings a format in. You approve it here'),
      body: `<div class="pagebody"><p class="nt">A format changes words only. Figures, names, dates, the opinion, the order and the signatures stay with the program. A Word file of your own can be read here, also a draft that was saved on the tab Report and changed in Word.</p>${table([['Format'], ['For', 110], ['Status', 150], ['', 170, 'num']], rows)}${suggestedPage(kind, off)}${lookPage(kind, off)}</div>`,
    };
  }
  const edit = mine && ['draft', 'returned'].includes(f.status), show = (S.fshow ||= {})[f.id + f.status + f.chosen] || (edit && f.rows.some(undecided) ? 'todo' : extrasOpen(f) ? 'year' : f.rows.some(x => x.use) ? 'mine' : 'all');
  const sets = [['todo', edit ? 'To decide' : 'Not used', undecided], ['year', 'True this year?', x => x.state === 'extra' && x.use && f.chosen], ['mine', 'Yours, used', x => x.use], ['program', "Only the program's", x => x.state === 'program'], ['all', 'All paragraphs', () => true]].map(([k, t, on]) => [k, t, f.rows.filter(on)]);
  const list = (sets.find(x => x[0] === show) || sets[4])[2], x = list.find(r => r.id === S.sel[S.screen]) || list[0];
  if (x) S.sel[S.screen] = x.id;
  const rows = list.map(r => `<tr data-row="${esc(r.id)}" class="${r === x ? 'sel' : ''}"><td>${begins(r.mine || r.program)}</td><td>${dot(r.use ? 'g' : PARA[r.state][0])} ${r.use ? 'Yours is used' : PARA[r.state][1]}</td></tr>`);
  const own = x && x.state !== 'program', said = { true: 'True this year', out: 'Left out this year' }[x?.answer];
  const page = !x ? '<p class="nt">No paragraph here.</p>' : `${f.reason && f.status === 'returned' ? `<div class="msg err">Sent back by ${esc(f.checker)}: ${esc(f.reason)}</div>` : ''}${x.stops.map(t => `<div class="msg err">${esc(t)}.</div>`).join('')}${x.asks.map(t => `<div class="msg warn">${esc(t)}.</div>`).join('')}
${own ? `<h3 class="eh">Your words${x.under ? `, under “${esc(x.under)}”` : ''}</h3><p class="fw">${marked(x.mine)}</p>` : ''}
${x.program ? `<h3 class="eh">The program's words</h3><p class="fw">${marked(x.program)}</p>` : '<p class="nt">The program has no such paragraph. It is printed only when the preparer says, each year, that it is true.</p>'}${x.here ? '' : '<p class="nt">This paragraph is not in the report of this year. The format keeps it for a year that needs it.</p>'}
${own && edit ? `<div class="acts">${x.use ? `<button class="btn" data-act="decide" data-arg="no">${x.program ? "Use the program's words" : 'Leave it out'}</button>` : `<button class="btn pri" data-act="decide" data-arg="yes"${x.stops.length ? ' disabled title="Change your words first"' : ''}>Use my words</button>`} <button class="btn" data-act="reword">Change my words</button></div>` : ''}
${x.state === 'extra' && x.use && f.chosen ? `<h3 class="eh">Is it true for ${fy(S.y.year_end)}?</h3><p class="nt">${said || 'Not answered. The report cannot be signed before it is.'}</p>${mine && !signed ? `<div class="acts"><button class="btn" data-act="extra" data-arg="true">True this year</button> <button class="btn" data-act="extra" data-arg="out">Leave it out this year</button></div>` : ''}` : ''}`;
  const back = btn('All formats', 'allformats'), about = btn('What was read', 'about');
  const cmd = edit ? btn('Send to the reviewer', 'sendformat', { main: true, off: f.rows.some(r => r.use) ? '' : 'Use at least one paragraph first' }) + back + more(about, btn('Add another Word file', 'addfile'), btn('Throw the draft away', 'dropformat'))
    : !mine && f.status === 'sent' ? btn('Approve', 'approveformat', { main: true }) + btn('Send back', 'backformat') + more(back, about) : back + more(about, mine && f.status === 'approved' && btn('Start a new version', 'copyformat'));
  return { cmd, body: `<div class="n2 two"><div class="stackl"><div class="bar"><select data-fshow aria-label="Which paragraphs">${sets.filter(s => s[2].length || s[0] === show).map(([k, t, l]) => `<option value="${k}"${k === show ? ' selected' : ''}>${esc(t)} (${l.length})</option>`).join('')}</select></div><div class="grid">${table([['Paragraph'], ['Words', 130]], rows)}</div></div><div id="note" class="pagebody">${page}</div></div>` };
}
/* What the template agent says. It follows the figures and the answers; a person decides. */
function suggestedPage(kind, off) {
  const s = S.rep.templates[kind], t = s.template, open = s.missing.length;
  if (!t) return '';
  const why = s.reasons.map(r => `<tr><td><b>${esc(r.title)}</b></td><td>${esc(r.result)}</td><td>${esc(r.why)}.${r.source ? `<br><small class="nay">${esc(r.source)}</small>` : ''}</td></tr>`);
  const files = s.files.map(f => `<tr data-ref="${f.id}"><td>${esc(f.name)}</td><td>${s.set.includes(f.id) ? dot('g') + ' Closest' : f.near ? dot('o') + ' Partly fits' : dot('') + ' Does not fit'}</td><td>${[...f.fits, ...f.against].map(esc).join('. ')}.</td><td class="num"><button class="btn" data-act="seeref" data-arg="${f.id}">Read</button>${off ? '' : ` <button class="btn" data-act="useref" data-arg="${f.id}">Use</button>`}</td></tr>`);
  return `<h3 class="eh">The template agent suggests</h3><p><b>${esc(t.title)}</b></p><p class="nt">${esc(t.text)}. ${esc(t.source)}.</p><p><button class="tb" data-act="source" data-arg="${esc(t.id)}">Open the source</button></p>
${open ? `<div class="msg warn">${open} ${open === 1 ? 'question' : 'questions'} about the client ${open === 1 ? 'is' : 'are'} still open. The suggestion may change. <button class="btn" data-act="client">Answer on R1</button></div>` : ''}
<div class="grid wrap in">${table([['It looked at', 190], ['Result', 190], ['Why']], why)}</div>
<h3 class="eh">Reference files of the office</h3>${files.length ? `<div class="grid wrap in">${table([['File', 240], ['For this client', 120], ['What it is'], ['', 180, 'num']], files)}</div>` + (s.set.length && !off ? `<div class="acts"><button class="btn" data-act="useset">Make a format from the closest ${s.set.length === 1 ? 'file' : s.set.length + ' files'}</button></div>` : '') : '<p class="nt">None yet. Add the ICAI illustrative reports or model reports that your office keeps, as Word files. They stay in your own data. The agent then says which of them comes closest to each client.</p>'}`;
}
function lookPage(kind, off) {
  const l = S.rep.looks[kind] || { font: '', letterhead: [], order: [] };
  return `<h3 class="eh">Look on paper</h3><p class="nt">Letters: ${esc(l.font || 'Arial')}. Letterhead: ${l.letterhead.length ? l.letterhead.map(esc).join(' · ') : 'none'}. ${kind === 'board' ? `Sections: ${l.order.length ? 'in your order' : "in the program's order"}.` : kind === 'auditor' ? 'The sections follow the order of SA 700 (Revised).' : ''}</p>${off ? '' : '<div class="acts"><button class="btn" data-act="look">Change the look</button></div>'}`;
}
document.addEventListener('change', ev => {
  if (!ev.target.matches('[data-fshow]')) return;
  const f = openFormat({ R2: 'auditor', R3: 'board', R4: 'notice' }[S.screen]);
  if (f) { S.fshow[f.id + f.status + f.chosen] = ev.target.value; draw(); }
});
function formatActs(kind, title) {
  const f = () => openFormat(kind), row = () => f().rows.find(x => x.id === S.sel[S.screen]);
  const show = async id => { S.fmt = { ...S.fmt, [kind]: id }; await reread(); draw(); };
  const about = x => `<p>${esc(x.source)}</p>${x.read_as.length ? `<p class="nt">These were read as this client and its year: ${x.read_as.map(esc).join(', ')}.</p>` : ''}${x.warnings.map(t => `<div class="msg warn">${esc(t)}</div>`).join('')}${x.not_taken.length ? `<h3 class="eh">Not taken over</h3><ul class="lib">${x.not_taken.map(t => `<li>${esc(t)}</li>`).join('')}</ul>` : ''}`;
  const read = async (send, id) => {
    const v = await act('format_read', { kind, ...send, ...(id ? { id } : {}) });
    if (!v.id) return dialog('Nothing to take over', `<p>All ${v.same} paragraphs that were read say what the program says. No format is needed.</p>`);
    await show(v.id);
    const x = f(), left = x.rows.filter(undecided).length;
    dialog('The words were read', `<p><b>${x.rows.filter(r => r.use).length}</b> paragraphs of yours can be used as they are. <b>${left}</b> need your decision.</p>${about(x)}`);
  };
  const fromFile = id => dialog('Read a Word file', `<p>Choose the ${esc(title)} in your format, as a Word file (.docx). Names, dates and amounts in it are replaced by those of this client and year, and what cannot be placed is shown to you.</p><div class="form">${field('Name in the file, if it is of another client', input('company', '', 'maxlength="200" autofocus'), true)}</div>`, 'Choose the file', d => { const company = val(d, 'company'); pickFile('.docx', file => read({ source: 'file', company, ...file }, id)); });
  const decide = (use, words) => { const x = row(), l = [...$$('.work tr[data-row]')].map(r => r.dataset.row), next = l[l.indexOf(x.id) + 1]; return act('format_save', { id: f().id, row: x.id, use, ...(words === undefined ? {} : { words }) }, 'Saved').then(async v => { if (next && use !== x.use) S.sel[S.screen] = next; await reread(); draw(); return v; }); };
  return {
    readfile: () => fromFile(),
    addfile: () => fromFile(f().id),
    readlast: () => read({ source: 'last' }),
    addref: () => dialog('Add a reference file', '<p>Choose a model report as a Word file (.docx): an ICAI illustrative report, an annexure, or one of your own. Every client of the office sees it, so take one without the name of a client.</p>', 'Choose the file', () => pickFile('.docx', async file => { await act('template_add', file, 'Added'); })),
    seeref: async id => { const v = await api('reference/' + id), x = S.rep.templates[kind].files.find(f => f.id === +id); dialog(v.name, `<p class="nt">Added by ${esc(x.by)} on ${esc(x.at)}.</p><div class="refd">${v.text.map(([h, t]) => h ? `<h3 class="eh">${esc(t)}</h3>` : `<p>${esc(t)}</p>`).join('')}</div>${preparer() ? `<p><button type="button" class="tb" data-act="dropref" data-arg="${id}">Take this file out</button></p>` : ''}`, '', undefined, true); },
    dropref: id => { const x = S.rep.templates[kind].files.find(f => f.id === +id); dialog('Take the file out', `<p><b>${esc(x.name)}</b> leaves the list of the office. Formats made from it stay.</p>`, 'Take it out', () => act('template_drop', { id: +id }, 'Taken out')); },
    useref: id => read({ source: 'template', template: +id }),
    useset: async () => {
      const [first, ...rest] = S.rep.templates[kind].set, send = (template, id) => act('format_read', { kind, source: 'template', template, ...(id ? { id } : {}) });
      let v = await send(first);
      for (const t of rest) { const w = await send(t, v.id || undefined); v = { ...w, id: w.id || v.id }; }
      if (!v.id) throw new Error('These files say what the program says. No format is needed');
      await show(v.id);
      say('Read. Decide the paragraphs marked in the list');
    },
    source: async id => { const v = await api('official', { template: id }); if (v.url) window.open(v.url, '_blank', 'noopener'); },
    look() {
      const l = S.rep.looks[kind] || { font: '', letterhead: [], order: [] }, titles = [...l.order.filter(t => S.rep.sections.includes(t)), ...S.rep.sections.filter(t => !l.order.includes(t))];
      dialog('Change the look', `<div class="form">${field('Letters in the Word file', select('font', S.rep.fonts.map(f => [f === 'Arial' ? '' : f, f]), l.font), true, 'The PDF keeps the letters built into the program.')}${field('Letterhead', `<textarea name="head" maxlength="800">${esc(l.letterhead.join('\n'))}</textarea>`, true, kind === 'auditor' ? 'Up to 6 lines, on the first page of the auditor\'s report of every client.' : 'Up to 6 lines, on the first page, for this client. Leave it empty if you print on letterhead paper.')}${kind === 'board' ? field('Order of the sections', `<textarea name="order" style="min-height:200px">${esc(titles.join('\n'))}</textarea>`, true, 'One section on each line. Move a line to move its section. The numbers follow.') : ''}</div>`, 'Save', f => {
        const lines = n => val(f, n).split('\n').map(t => t.trim()).filter(Boolean), order = kind === 'board' ? lines('order') : [], wrong = order.find(t => !S.rep.sections.includes(t));
        if (wrong) throw new Error('There is no section “' + wrong + '”. Move the lines without changing them');
        return act('report_look', { kind, look: { font: val(f, 'font'), letterhead: lines('head'), order: order.join('|') === S.rep.sections.join('|') ? [] : order } }, 'Saved');
      }, true);
    },
    openformat: id => { S.fmt = { ...S.fmt, [kind]: +id }; draw(); },
    allformats: () => { S.fmt[kind] = 0; draw(); },
    use: id => act('format_use', { kind, id: id ? +id : null }, id ? 'The report uses this format' : "The report uses the program's words"),
    about: () => dialog('What was read', about(f())),
    decide: yes => decide(yes === 'yes'),
    reword: () => { const x = row(); dialog('Change my words', `<div class="form">${field('Paragraph', `<textarea name="words" maxlength="20000" style="min-height:220px" autofocus>${esc(x.words)}</textarea>`, true, 'A word in curly brackets, such as {company} or {year end}, is filled in for each client and year. Two stars on each side make a word bold.')}</div>${x.standard ? `<p class="nt">The program's paragraph: ${esc(x.standard)}</p>` : ''}`, 'Save and use', d => decide(true, val(d, 'words')), true); },
    sendformat: () => { const x = f(), left = x.rows.filter(undecided).length; dialog('Send to the reviewer', `${left ? `<p>${left} paragraphs are not used. For those the program's words stay.</p>` : ''}<div class="form">${field('Name of the format', input('title', x.title, 'maxlength="120" required autofocus'), true)}${x.version > 1 ? '' : field('Who may use it', select('office', [['', 'This client only'], ['1', 'Every client of the office']]), true, 'After approval, the format is chosen client by client.')}</div>`, 'Send', d => act('format_save', { id: x.id, send: true, title: val(d, 'title'), office: !!d.elements.office?.value }, 'Sent to the reviewer')); },
    dropformat: () => { const id = f().id; dialog('Throw the draft away', '<p>The decisions made on it are lost. No report changes.</p>', 'Throw away', () => act('format_drop', { id }, 'Thrown away')); },
    approveformat: () => { const x = f(); dialog('Approve the format', `<p><b>${esc(x.title)}</b>, version ${x.version}, for ${x.office ? 'every client' : esc(S.y.client.name)}. ${x.items} paragraphs in other words and ${x.extras} that only this format has. Once approved, this version never changes.</p>`, 'Approve', () => act('format_approve', { id: x.id, approve: true }, 'Approved. The preparer can use it now')); },
    backformat: () => { const id = f().id; askReason('Send the format back', 'The preparer sees your reason.', 'Send back', reason => act('format_approve', { id, approve: false, reason }, 'Sent back')); },
    copyformat: async () => { const v = await act('format_read', { kind, source: 'copy', id: f().id }, 'A new version is begun'); await show(v.id); },
    extra: a => act('format_extra', { kind, extra: row().id.slice(2), answer: a }, 'Saved'),
  };
}
SCREENS.R2 = reportScreen('auditor', "Auditor's report", 'The report with its annexures, from your answers and the confirmed opinion');
SCREENS.R3 = reportScreen('board', "Board's report", 'Section 134 of the Companies Act, 2013, with the figures of the statements');
SCREENS.R4 = reportScreen('notice', 'AGM notice', 'The notice of the annual general meeting with its explanatory statement');
