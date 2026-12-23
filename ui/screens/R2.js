'use strict';
/* The three report screens: questions, checks against the figures, the opinion, and the report itself. */
const OPINIONS = [['unmodified', 'Unmodified (clean)'], ['qualified', 'Qualified'], ['adverse', 'Adverse'], ['disclaimer', 'Disclaimer of opinion']];
const marked = t => esc(t).replace(/\*\*(.+?)\*\*/g, '<b>$1</b>').replace(/\[Not yet answered: [^\]]*\]/g, m => `<mark>${m}</mark>`).replace(/\n/g, '<br>');
function reportSheet(r) {
  const own = new Map(r.doc.own.map(o => [o.block, o.standard])), can = preparer() && !r.signed;
  const change = (b, i) => own.has(i) ? `<span class="chip">Own words</span>${can ? `<button class="tb pen" data-act="pen" data-arg="${i}">Change</button>` : ''}` : can && !b.text.includes('[Not yet answered: ') ? `<button class="tb pen" data-act="pen" data-arg="${i}">Change the words</button>` : '';
  const html = r.doc.blocks.map((b, i) => {
    if (b.is === 'title') return `<h2 class="rt">${marked(b.text)}</h2>`;
    if (b.is === 'heading') return b.level === 1 ? `<h3 class="rh">${marked(b.text)}</h3>` : `<h4 class="rh">${marked(b.text)}</h4>`;
    if (b.is === 'para') return `<div class="rp ${b.style}" style="margin-left:${b.level * 30}px"><p>${marked(b.text)}</p>${change(b, i)}</div>`;
    if (b.is === 'item') return `<div class="rp ri2 ${b.style}" style="margin-left:${b.level * 30}px"><span>${esc(b.mark)}</span><p>${marked(b.text)}</p>${change(b, i)}</div>`;
    if (b.is === 'table') return `<div class="ntwrap"><table class="legs eg rtab"><tr class="hd">${b.head.map((h, k) => `<td${b.figures.includes(k) ? ' class="num"' : ''} style="width:${Math.round(b.widths[k] * 100 / b.widths.reduce((a, x) => a + x, 0))}%">${marked(h)}</td>`).join('')}</tr>${b.rows.map((x, n) => `<tr${b.bold.includes(n) ? ' class="t"' : ''}>${x.map((c, k) => `<td${b.figures.includes(k) ? ' class="num"' : ''}>${marked(c)}</td>`).join('')}</tr>`).join('')}</table></div>`;
    if (b.is === 'sign') return `<div class="rsign"><div>${b.left.map(marked).join('<br>')}</div><div>${b.right.map(marked).join('<br>')}</div></div>`;
    return b.is === 'break' ? '<hr class="rbreak">' : '';
  }).join('');
  return `<div class="grid"><div class="fp sheet rep" data-full="${esc(r.title)}">${fullBtn}<div class="sh"><b>${esc(S.y.client.name)}</b><span>${r.signed ? `Signed by ${esc(r.signed.by)} on ${esc(r.signed.at)}` : '<span class="watermark">DRAFT</span>'}</span></div>${html}</div></div>`;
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
      const left = r.conflicts.filter(x => !x.why).length, off = answerOff() || (r.signed ? 'The report is signed' : '');
      const q = r.asked.filter(([k]) => !S.rep.profile.includes(k)), waits = q.filter(([k, may]) => !may && !S.rep.questions.find(x => x.key === k)?.answer).length;
      const tabs = [{ id: 'ask', t: 'Questions', n: waits, hot: true }, ...(kind === 'auditor' ? [{ id: 'opinion', t: 'Opinion', n: S.rep.opinion && !S.rep.stale ? undefined : 1, hot: true }] : []), { id: 'against', t: 'Against the figures', n: left, hot: true }, { id: 'report', t: 'Report' }], tab = tabOf(tabs);
      if (tab === 'ask') return { tabs, tab, cmd: saveCmd(off), body: questionPage(q, off) };
      if (tab === 'opinion') return { tabs, tab, cmd: btn('Confirm the opinion', 'opinion', { off: preparer() ? 'Only the reviewer confirms it' : r.signed ? 'The report is signed' : '' }), body: opinionPage() };
      if (tab === 'against') return { tabs, tab, cmd: why('Correct the answer, or say why both stand'), body: gridWrap('Against the figures', table([['', 26], ['What does not agree'], ['Why the answer stays', 300], ['', 150]], r.conflicts.map(x => `<tr><td>${dot(x.why ? 'g' : 'r')}</td><td>${esc(x.text)}</td><td>${esc(x.why || '')}</td><td class="num">${off ? '' : `<button class="btn" data-act="keep" data-arg="${x.id}">${x.why ? 'Change' : 'Keep the answer'}</button>`}</td></tr>`)), 'The answers are compared with the statements and with each other', 'wrap') };
      const sign = preparer() ? '' : r.signed ? btn('Take the signature back', 'unsign') : btn('Sign the report', 'sign', { off: r.open[0] });
      return { tabs, tab, cmd: btn(r.signed ? 'Save the signed Word file' : 'Save a draft Word file', 'word', { arg: kind, main: true }) + sign + btn('PDF', 'pdf', { arg: kind }) + (r.gaps.length && preparer() ? why(`${r.gaps.length} open, in yellow`) : ''), body: reportSheet(r) };
    },
    on: {
      ...REPORT,
      client: () => { S.tab.R1 = 'about'; go('R1'); },
      keep: id => dialog('Keep the answer', `<p>${esc(repOf(kind).conflicts.find(x => x.id === id).text)}.</p><div class="form">${field('Why the answer is right', `<textarea name="reason" maxlength="1000" autofocus>${esc(repOf(kind).conflicts.find(x => x.id === id).why || '')}</textarea>`, true, 'Empty it to take the reason out.')}</div>`, 'Save', f => act('conflict_why', { conflict: id, reason: val(f, 'reason') }, 'Saved')),
      pen(i) {
        const r = repOf(kind), own = r.doc.own.find(o => o.block === +i), now = r.doc.blocks[i].text;
        dialog('Change the words', `<p>The change holds for this report. When an answer or a figure changes this paragraph, the standard words come back.</p><div class="form">${field('Paragraph', `<textarea name="words" maxlength="20000" style="min-height:220px" autofocus>${esc(now)}</textarea>`, true, 'Two stars on each side make a word bold. Empty it to put the standard words back.')}</div>`, 'Save', f => act('own_words', { kind, standard: own ? own.standard : now, words: val(f, 'words') }, 'Saved'), true);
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
SCREENS.R2 = reportScreen('auditor', "Auditor's report", 'The report with its annexures, from your answers and the confirmed opinion');
SCREENS.R3 = reportScreen('board', "Board's report", 'Section 134 of the Companies Act, 2013, with the figures of the statements');
SCREENS.R4 = reportScreen('notice', 'AGM notice', 'The notice of the annual general meeting with its explanatory statement');
