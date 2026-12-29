'use strict';
/* What all report screens share. The questions, decisions and the text of a report come from the server. */
function repData() {
  const y = S.y;
  if (S.repOf !== y) {
    if (S.rep?.id !== y.id) { S.rep = null; S.given = {}; }
    S.repOf = y;
    api('reports/' + y.id).then(v => { if (S.repOf === y) { S.rep = { ...v, id: y.id, of: y }; if (/^R/.test(S.screen)) draw(); } }).catch(e => say(e.message, true));
  }
  return S.rep;
}
/* Waits until the reports of the year on the screen are read again. */
const reread = async () => { for (let i = 0; i < 200 && (repData()?.of !== S.y); i++) await new Promise(f => setTimeout(f, 50)); };
const waiting = { body: '<div class="grid"><div class="empty"><p>Reading the reports…</p></div></div>' };
const repOf = kind => S.rep.reports.find(r => r.kind === kind);
/* What is typed but not yet saved is kept while the person moves between groups and screens. */
const typed = q => S.given[q.key] ?? was(q);
const was = q => {
  const v = q.answer?.value;
  if (v === undefined) return q.kind === 'status' ? { status: '', words: '' } : '';
  return q.kind === 'yes' ? (v ? 'yes' : 'no') : q.kind === 'amount' ? (v < 0 ? '-' : '') + paise(v) : q.kind === 'status' ? { status: v.status, words: v.words || '' } : String(v);
};
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const long = q => q.kind === 'text' && !/^(firm_|partner_|membership|udin|place|cin|agm_time|board_place|chairman|evs|evoting_agency|evoting_start|second_|company_|notice_|rta|scrut|pending_litigation_note)/.test(q.key);
const offered = q => S.rep.offers.find(o => o.key === q.key);
const offerText = (q, v) => q.kind === 'yes' ? (v ? 'Yes' : 'No') : q.kind === 'amount' ? '₹ ' + paise(v) : q.kind === 'choice' ? q.choices.find(c => c[0] === v)?.[1] : String(v);
function questionBox(q, off, need) {
  const v = typed(q), a = `data-q="${q.key}"${off ? ' disabled' : ''} aria-label="${esc(q.label)}"`, o = !q.answer && offered(q);
  const pick = (list, now) => `<select ${a}><option value="">Not answered</option>${list.map(([k, t]) => `<option value="${k}"${k === now ? ' selected' : ''}>${esc(t)}</option>`).join('')}</select>`;
  const box = q.kind === 'yes' ? pick([['yes', 'Yes'], ['no', 'No']], v) : q.kind === 'choice' ? pick(q.choices, v)
    : q.kind === 'status' ? `${pick(q.choices, v.status)}${!v.words && !q.words_for.includes(v.status) && !S.remark?.has(q.key) ? (off || !v.status ? '' : ` <button type="button" class="tb" data-act="remark" data-arg="${q.key}">Add a remark</button>`) : `<textarea data-w="${q.key}"${off ? ' disabled' : ''} maxlength="20000" aria-label="Words for: ${esc(q.label)}" placeholder="${v.status && q.words_for.includes(v.status) ? 'Your words. The report prints them' : 'Remark, if any. The report prints it'}">${esc(v.words)}</textarea>`}`
      : q.kind === 'date' ? `<input type="date" ${a} value="${esc(v)}">` : long(q) ? `<textarea ${a} maxlength="20000">${esc(v)}</textarea>` : `<input ${a}${q.kind === 'text' ? '' : ' inputmode="decimal" style="max-width:260px"'} value="${esc(v)}">${q.kind === 'amount' ? ' <span class="nay">₹, in full</span>' : ''}`;
  const about = q.answer ? `${esc(q.answer.by)}, ${esc(q.answer.at.slice(0, 10))}${q.answer.source ? '. From: ' + esc(q.answer.source) : ''}` : need === false ? 'Only if there is something to say' : '';
  return `<div class="factbox"><div><h4>${esc(q.label)}</h4><p>${about}</p></div><div>${box}${o && !off ? `<p class="offer">${esc(o.from)}: <b>${esc(offerText(q, o.value))}</b> <button type="button" class="tb" data-act="take" data-arg="${q.key}">Use it</button></p>` : ''}</div></div>`;
}
/* Groups on the left, the questions of one group on the right. `list` holds [key, may be left open]. */
function questionPage(list, off) {
  const all = Object.fromEntries(S.rep.questions.map(q => [q.key, q])), mine = list.map(([k, may]) => ({ q: all[k], may })).filter(x => x.q);
  if (!mine.length) return '<div class="grid"><div class="empty"><h3>Nothing to answer</h3><p>No question of this report applies to this client.</p></div></div>';
  const names = [...new Set(mine.map(x => x.q.group))], of = g => mine.filter(x => x.q.group === g), left = g => of(g).filter(x => !x.q.answer && !x.may).length;
  if (!names.includes(S.sel[S.screen])) S.sel[S.screen] = names.find(left) || names[0];
  const g = S.sel[S.screen];
  const rows = names.map(n => `<tr data-row="${esc(n)}" class="${n === g ? 'sel' : ''}"><td>${esc(n)}</td><td class="num"><span class="st">${left(n) || ''}</span> ${dot(left(n) ? 'r' : 'g')}</td></tr>`);
  const [now, later] = [of(g).filter(x => !x.may), of(g).filter(x => x.may)];
  return `<div class="n2"><div class="grid" style="border-right:1px solid var(--line)">${table([['Part'], ['Open', 60, 'num st']], rows)}</div><div id="note" class="pagebody"><h3 class="eh">${esc(g)}</h3>${now.map(x => questionBox(x.q, off)).join('')}${later.length ? `<h3 class="eh">If it applies</h3>${later.map(x => questionBox(x.q, off, false)).join('')}` : ''}</div></div>`;
}
const answerOff = () => preparer() ? '' : 'Only the preparer can answer';
const saveCmd = off => btn('Save the answers', 'answers', { main: true, off }) + (off ? '' : more(btn('Put in every offered answer', 'takeall'), S.y.client.sample && S.y.client.category === 'INDAS' ? btn('Fill the sample answers', 'sampleanswers') : ''));
document.addEventListener('input', ev => {
  const el = ev.target.closest('[data-q],[data-w]');
  if (!el || !S.rep) return;
  const q = S.rep.questions.find(x => x.key === (el.dataset.q || el.dataset.w));
  let v = el.value;
  if (q.kind === 'status') v = { ...typed(q), [el.dataset.w ? 'words' : 'status']: el.value };
  if (same(v, was(q))) delete S.given[q.key]; else S.given[q.key] = v;
  // Some choices ask for words, so the box appears or goes.
  if (q.kind === 'status' && el.dataset.q) draw();
});
const takeOffer = o => { const q = S.rep.questions.find(x => x.key === o.key); S.given[q.key] = was({ ...q, answer: { value: o.value } }); };
/* The actions that every report screen has. */
const REPORT = {
  remark: key => { (S.remark ||= new Set()).add(key); draw(); $(`[data-w="${key}"]`)?.focus(); },
  take: key => { takeOffer(offered({ key })); draw(); say('Put in. Save the answers to keep it'); },
  takeall: () => { const list = S.rep.offers.filter(o => !(o.key in S.given)); list.forEach(takeOffer); draw(); say(list.length ? `${list.length} put in. Check them, then save` : 'Nothing is offered'); },
  sampleanswers: () => { Object.assign(S.given, sampleAnswers(S.rep.questions.filter(q => !q.answer))); draw(); say('Invented answers put in. Save them to keep them'); },
  answers() {
    const keys = Object.keys(S.given);
    if (!keys.length) return say('Nothing was changed');
    const send = Object.fromEntries(keys.map(k => { const q = S.rep.questions.find(x => x.key === k), v = S.given[k]; return [k, v === '' || (q.kind === 'status' && !v.status) ? null : q.kind === 'yes' ? v === 'yes' : v]; }));
    dialog(`Save ${keys.length} ${keys.length === 1 ? 'answer' : 'answers'}`, `<div class="form">${field('Where these come from', input('source', '', 'maxlength="300" autofocus placeholder="Statutory registers, representation letter, minutes"'), true, 'Shown beside each answer and in the audit trail.')}</div>`, 'Save', async f => {
      await api('do/answers', { year: S.y.id, answers: send, source: val(f, 'source') });
      S.given = {};
      await refresh();
      say(`${keys.length} saved`);
    });
  },
  word: kind => save(kind, 'docx'),
  pdf: kind => save(kind, 'pdf'),
  open: kind => go({ auditor: 'R2', board: 'R3', notice: 'R4' }[kind]),
};
/* The dates under each law. A date that a person entered is compared; nothing is stopped by it. The office's own dates
   and changes stand in the same list, and the day of the program stays beside them. */
const OWN_STATE = { waiting: ['o', 'Waits for the reviewer'], approved: ['g', 'Counts'], returned: ['r', 'Returned'] };
const ownButtons = o => (o.status === 'waiting' && !preparer() ? btn('Approve', 'date_yes', { arg: o.id }) + ' ' + btn('Return', 'date_no', { arg: o.id }) : '') + (o.status !== 'approved' || !preparer() ? ' ' + btn('Take back', 'date_drop', { arg: o.id }) : '');
const ownBy = o => `${o.office ? 'For all clients' : 'For this client'}. Entered by ${esc(o.maker)}${o.checker ? `, ${o.status === 'returned' ? 'returned' : 'approved'} by ${esc(o.checker)}` : ''}${o.status === 'returned' ? `: ${esc(o.reason)}` : ''}`;
function datesTable(list) {
  const days = n => `${n} ${n === 1 ? 'day' : 'days'}`;
  const state = d => d.own && d.own.status !== 'approved' ? OWN_STATE[d.own.status] : d.late ? ['r', `${days(d.late)} late`] : d.entered ? ['g', 'In time'] : d.left === null ? ['', 'Not known yet'] : d.left < 0 ? ['', `Passed ${days(-d.left)} ago`] : ['o', d.left ? `In ${days(d.left)}` : 'Today'];
  let law = '';
  const link = (d, more = '') => `${esc(d.source)}${more}${d.url ? `<br><span class="nay">${esc(d.url)}${d.checked_on ? `. Checked ${isoDate(d.checked_on)}` : ''}</span>` : ''}`;
  const rows = [...list.filter(d => !d.own), ...list.filter(d => d.own)].map(d => {
    const [c, t] = state(d), name = d.own ? 'Dates of the office' : d.law, head = name === law ? '' : `<tr class="hd sd"><td colspan="5">${esc(law = name)}</td><td class="fo"></td></tr>`;
    const own = d.changes.map(o => `<tr class="own"><td><span class="nay">Changed by the office</span><br>${ownBy(o)}</td><td><b>${isoDate(o.date)}</b>${o.fee_only ? '<br><span class="nay">Additional fee only</span>' : ''}</td><td></td><td>${dot(OWN_STATE[o.status][0])} ${OWN_STATE[o.status][1]}</td><td>${ownButtons(o)}</td><td class="fo">${link(o)}</td></tr>`).join('');
    return `${head}<tr><td><b>${esc(d.what)}</b><br><span class="nay">${d.own ? `${esc(d.law)}. ${ownBy(d.own)}` : esc(d.condition)}</span></td><td>${isoDate(d.due) || '–'}${d.extended ? `<br><span class="nay">${d.extended.fee_only ? 'No extra fee up to' : 'Extended to'} ${isoDate(d.extended.date)}</span>` : ''}</td><td>${isoDate(d.entered) || '–'}</td><td>${c ? dot(c) + ' ' : ''}${esc(t)}</td><td class="nay">${esc(d.assumed || '')} ${d.own ? ownButtons(d.own) : preparer() ? btn('Change', 'date_change', { arg: d.id }) : ''}</td><td class="fo">${link(d, d.extended ? '. ' + esc(d.extended.source) : '')}</td></tr>${own}`;
  });
  return table([['What'], ['Last day', 150], ['Entered', 95], ['State', 150], ['', 200], ['Law and page', 340, '', true]], rows);
}
const seg2 = (name, list, value) => `<div class="seg" role="radiogroup">${list.map(([v, t]) => `<label><input type="radio" name="${name}" value="${v}"${v === value ? ' checked' : ''}><span>${esc(t)}</span></label>`).join('')}</div>`;
const segVal = (f, n) => $(`input[name="${n}"]:checked`, f)?.value;
const yearsNear = () => [-1, 0, 1].map(n => [S.y.year_end + n, `31-03-${S.y.year_end + n}`]);
/* The fields that every date has. `x` is what the agent read, or nothing. */
const dateFoot = (x, office) => field('Source', input('source', x.source || '', 'maxlength="300" placeholder="Circular No. 7/2026 of 28-09-2026"'), true, 'The number and the day of the circular, or who said it.') + field('Link', input('url', x.url || '', 'maxlength="500" placeholder="https://"'), true) + `<div class="f full"><div class="lb">For</div>${seg2('scope', [['one', S.y.client.name], ['office', 'All clients']], office ? 'office' : 'one')}</div>`;
const readFoot = f => ({ source: val(f, 'source'), url: val(f, 'url'), office: segVal(f, 'scope') === 'office' });
const saveDate = b => act('date_save', b, 'Saved. It counts when the reviewer approves it');
function changeDate(ids, x = {}) {
  const all = repData().dates.filter(d => !d.own), rows = ids.map(i => all.find(d => d.id === i)).filter(Boolean);
  if (!rows.length) throw new Error('This date does not apply to the open client. Open a client that it is for');
  dialog(rows.length === 1 ? `Change the day: ${rows[0].what}` : 'Take the date over', `${x.sentence ? `<div class="src">${esc(x.sentence)}</div>` : ''}<div class="form">${rows.length > 1 ? field('Which date', select('of', rows.map(d => [d.id, d.what]), rows[0].id), true) : ''}${field('New last day', input('date', isoDate(x.date), 'placeholder="dd-mm-yyyy" maxlength="10"'))}${field('For the year ended', select('year_end', yearsNear(), x.year_end || S.y.year_end), false, x.sentence && !x.year_end ? 'The text does not name the year. Check it.' : '')}<div class="f full"><label class="ck"><input type="checkbox" name="fee_only"${x.fee_only ? ' checked' : ''}> Only the additional fee is waived. The day in the Act stays</label></div>${dateFoot(x, !!x.sentence)}</div>`, 'Save', f =>
    saveDate({ of: val(f, 'of') || rows[0].id, date: val(f, 'date'), year_end: +val(f, 'year_end'), fee_only: val(f, 'fee_only'), ...readFoot(f) }), true);
}
function addDate(x = {}) {
  const how = { date: ['One day', `${field('Last day', input('date', isoDate(x.date), 'placeholder="dd-mm-yyyy" maxlength="10"'))}${field('For the year ended', select('year_end', yearsNear(), x.year_end || S.y.year_end))}`], yearly: ['The same day every year', field('Day', input('day', '', 'placeholder="dd-mm" maxlength="5"'), false, 'A day from January to March falls in the next year.')], close: ['Months after the year end', field('Months', input('m', '', 'inputmode="numeric" maxlength="2"'))], agm: ['Days after the annual meeting', field('Days', input('d', '', 'inputmode="numeric" maxlength="3"'))] };
  const f = dialog('Add a date', `${x.sentence ? `<div class="src">${esc(x.sentence)}</div>` : ''}<div class="form">${field('What is due', input('what', x.other?.[1] || '', 'maxlength="200" autofocus'), true)}${field('Law or reason', input('law', x.other?.[0] || '', 'maxlength="200"'), true)}<div class="f full"><label>How the day is worked out${select('how', Object.entries(how).map(([k, v]) => [k, v[0]]), 'date')}</label></div>${Object.entries(how).map(([k, v]) => `<div class="full form" data-how="${k}"${k === 'date' ? '' : ' hidden'}>${v[1]}</div>`).join('')}${dateFoot(x, !!x.sentence)}<div class="f full" data-kinds hidden><div class="lb">Kinds of client</div>${Object.entries(ENTITY_NAMES()).map(([k, t]) => `<label class="ck"><input type="checkbox" name="e_${k}"${k === S.y.client.entity || x.other ? ' checked' : ''}> ${esc(t)}</label>`).join('')}</div></div>`, 'Save', f => {
    const h = val(f, 'how');
    return saveDate({ what: val(f, 'what'), law: val(f, 'law'), how: h, date: val(f, 'date'), day: val(f, 'day'), year_end: +val(f, 'year_end'), count: val(f, h === 'agm' ? 'd' : 'm'), entities: Object.keys(ENTITY_NAMES()).filter(k => val(f, 'e_' + k)), ...readFoot(f) });
  }, true);
  const show = () => { $$('[data-how]', f).forEach(d => { d.hidden = d.dataset.how !== val(f, 'how'); }); $('[data-kinds]', f).hidden = segVal(f, 'scope') !== 'office'; };
  f.addEventListener('change', show); show();
}
/* The agent. What it found is read by a person, who takes it over or leaves it. */
function lookDates(text) {
  const on = S.state.office.settings.look_dates && !S.state.practice, pages = repData().date_pages;
  const f = dialog('Look for changed dates', `<p>Reads one page and shows each sentence that names a listed form with a new date. Only the address of the page leaves this computer. Nothing changes until you take a date over and the reviewer approves it.</p>${text ? `<div class="msg warn">${esc(text)}</div>` : ''}<div class="form">${on ? field('Read', select('page', [...pages.map(p => [p.id, p.name]), ['own', 'Another address'], ['paste', 'A text that I paste']], text ? 'paste' : pages[0].id), true) + `<div class="full" data-own hidden>${field('Address', input('address', '', 'maxlength="500" placeholder="https://"'), true, 'Only sites that end with .gov.in or .nic.in, and icai.org.')}</div>` : `<div class="msg full">${S.state.practice ? 'The practice office reads no site.' : 'Reading a site is off. The reviewer can turn it on in S1, Tally and Zoho.'} You can paste a text here.</div>`}<div class="full" data-paste${on ? ' hidden' : ''}>${field('Text of the circular or the page', '<textarea name="text" rows="7"></textarea>', true, 'From a PDF: open it, select all, copy, and paste it here.')}</div></div>`, 'Look', async f => {
    const p = on ? val(f, 'page') : 'paste', body = p === 'paste' ? ['dates_read', { text: val(f, 'text') }] : ['dates_look', p === 'own' ? { address: val(f, 'address') } : { page: p }];
    const v = await api('do/' + body[0], body[1]);
    if (v.problem) return lookDates(v.problem);
    S.found = v; foundDates();
  }, true);
  const show = () => { if (!on) return; $('[data-own]', f).hidden = val(f, 'page') !== 'own'; $('[data-paste]', f).hidden = val(f, 'page') !== 'paste'; };
  f.addEventListener('change', show); show();
}
function foundDates() {
  const v = S.found, r = repData();
  const known = x => r.dates.some(d => x.rows.includes(d.id) && (d.extended?.date === x.date || d.changes.some(o => o.date === x.date)));
  const rows = v.finds.map((x, i) => { const here = x.rows.filter(k => r.dates.some(d => d.id === k)), names = here.map(k => r.dates.find(d => d.id === k).what); return `<tr><td style="white-space:normal">${esc(x.sentence)}${x.paper ? `<br><span class="nay">${esc(x.paper)}</span>` : ''}</td><td><b>${isoDate(x.date)}</b>${x.fee_only ? '<br><span class="nay">Additional fee only</span>' : ''}${x.year_end ? `<br><span class="nay">Year ended 31-03-${x.year_end}</span>` : ''}</td><td style="white-space:normal">${esc(names.join('; ') || x.other?.[1] || 'Not a date of this client')}</td><td>${known(x) ? 'Already listed' : !preparer() ? '' : names.length || x.other ? btn('Take over', 'found_take', { arg: i }) : ''}</td></tr>`; });
  dialog('What the page says', `<p class="nt">${v.at ? `Read: ${esc(v.at)}` : 'Read from the pasted text'}. The program may have read a sentence wrongly. Open the circular before you take a date over.</p>${rows.length ? `<div class="wrap">${table([['Sentence'], ['Date', 150], ['What it changes', 190], ['', 110]], rows)}</div>` : `<div class="msg">No sentence names a listed form with a new date.${v.short ? ' This page has little text of its own: it builds the rest in a browser. Open it yourself and paste its text here.' : ''}</div>`}`, null, null, true);
}
const ENTITY_NAMES = () => Object.fromEntries(ENT);
SCREENS.R1 = {
  title: 'Reports', sub: 'Which reports this client needs, why, and how far each one is',
  draw() {
    const c = closed();
    if (c) return { body: c };
    const r = repData();
    if (!r) return waiting;
    const mine = r.reports.filter(x => x.kind === 'auditor' || isCompany()), about = r.profile.map(k => [k, false]);
    const open = r.questions.filter(q => r.profile.includes(q.key) && !q.answer).length;
    const tabs = [{ id: 'list', t: 'Reports', n: mine.length }, { id: 'about', t: 'About the client', n: open, hot: true }, { id: 'why', t: 'What applies', n: r.decisions.length }, { id: 'dates', t: 'Dates', n: r.dates.length }], tab = tabOf(tabs);
    if (tab === 'about') return { tabs, tab, cmd: saveCmd(answerOff()) + why('These answers decide which reports and annexures apply'), body: questionPage(about, answerOff()) };
    if (tab === 'why') return { tabs, tab, cmd: btn('Answer the questions', 'about', { main: true }), body: gridWrap('What applies', table([['', 26], ['Question', 210], ['Result', 130], ['Why'], ['Source', 260, '', true]], r.decisions.map(d => `<tr><td>${dot(d.yes === null ? 'r' : 'g')}</td><td><b>${esc(d.title)}</b></td><td>${esc(d.result)}</td><td>${esc(d.why)}${d.missing.length ? `<br><span class="nay">Needs: ${esc(d.missing.map(k => r.questions.find(q => q.key === k)?.label || k).join('; '))}</span>` : ''}</td><td class="fo">${esc(d.source)}</td></tr>`)), 'Full view shows the law behind each result', 'wrap') };
    if (tab === 'dates') return { tabs, tab, cmd: (preparer() ? btn('Add a date', 'date_add', { main: true }) : '') + btn('Look for changed dates', 'date_look') + why('Dates only remind and warn. A change by the office counts once the reviewer approves it'), body: gridWrap('Dates under the law', datesTable(r.dates), esc(r.dates_not_listed || 'Full view shows the law behind each date and the day it was checked'), 'wrap') };
    const state = x => x.signed ? ['g', `Signed by ${x.signed.by}, ${x.signed.at.slice(0, 10)}`] : x.not_needed ? ['', x.not_needed] : x.open.length ? ['r', x.open[0]] : ['g', 'Ready for the reviewer to sign'];
    const rows = mine.map(x => { const [d, t] = state(x), id = { auditor: 'R2', board: 'R3', notice: 'R4' }[x.kind]; return `<tr><td>${d ? dot(d) : ''}</td><td><b>${esc(x.title)}</b></td><td>${esc(t)}</td><td class="num">${x.not_needed ? '' : `<button class="btn" data-act="open" data-arg="${x.kind}">Open ${id}</button>`}</td></tr>`; });
    return { tabs, tab, cmd: btn('About the client', 'about', { main: true }) + why(open ? `${open} questions about the client are open` : 'The questions about the client are answered'), body: gridWrap('Reports', table([['', 26], ['Report', 230], ['State'], ['', 110]], rows), 'The figures come from the statements, the rest from answers a person gave', 'wrap') };
  },
  on: {
    ...REPORT,
    about: () => { S.tab.R1 = 'about'; draw(); },
    date_add: () => addDate(),
    date_change: id => changeDate([id]),
    date_look: () => lookDates(),
    found_take: i => { const x = { ...S.found.finds[+i] }; Object.assign(x, { source: x.paper || '', url: S.found.at }); return x.rows.length ? changeDate(x.rows, x) : addDate(x); },
    date_yes: id => act('date_approve', { id: +id, accept: true }, 'Approved. The date counts now'),
    date_no: id => dialog('Return the date', `<div class="form">${field('Reason', input('reason', '', 'maxlength="500" autofocus'), true)}</div>`, 'Return', f => act('date_approve', { id: +id, accept: false, reason: val(f, 'reason') }, 'Returned to the preparer')),
    date_drop: id => dialog('Take this date back', '<p>It leaves the list. The audit trail keeps what it was.</p>', 'Take back', () => act('date_drop', { id: +id }, 'Taken back')),
  },
};
