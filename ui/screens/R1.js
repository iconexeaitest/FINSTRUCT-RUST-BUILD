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
const saveCmd = off => btn('Save the answers', 'answers', { main: true, off }) + (off ? '' : more(btn('Put in every offered answer', 'takeall'), S.y.client.sample ? btn('Fill the sample answers', 'sampleanswers') : ''));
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
/* The dates under each law. A date that a person entered is compared; nothing is stopped by it. */
function datesTable(list) {
  const day = d => d ? d.split('-').reverse().join('-') : '', days = n => `${n} ${n === 1 ? 'day' : 'days'}`;
  const state = d => d.late ? ['r', `${days(d.late)} late`] : d.entered ? ['g', 'In time'] : d.left === null ? ['', 'Not known yet'] : d.left < 0 ? ['', `Passed ${days(-d.left)} ago`] : ['o', d.left ? `In ${days(d.left)}` : 'Today'];
  let law = '';
  const rows = list.map(d => {
    const [c, t] = state(d), head = d.law === law ? '' : `<tr class="hd sd"><td colspan="5">${esc(law = d.law)}</td><td class="fo"></td></tr>`;
    return `${head}<tr><td><b>${esc(d.what)}</b><br><span class="nay">${esc(d.condition)}</span></td><td>${day(d.due) || '–'}${d.extended ? `<br><span class="nay">${d.extended.fee_only ? 'No extra fee up to' : 'Extended to'} ${day(d.extended.date)}</span>` : ''}</td><td>${day(d.entered) || '–'}</td><td>${c ? dot(c) + ' ' : ''}${esc(t)}</td><td class="nay">${esc(d.assumed || '')}</td><td class="fo">${esc(d.source)}${d.extended ? '. ' + esc(d.extended.source) : ''}<br><span class="nay">${esc(d.url)}. Checked ${day(d.checked_on)}</span></td></tr>`;
  });
  return table([['What'], ['Last day', 170], ['Entered', 100], ['State', 150], ['Note', 210], ['Law and page', 340, '', true]], rows);
}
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
    if (tab === 'dates') return { tabs, tab, cmd: why('Dates only remind and warn. The last day after an extension is shown under the day in the Act'), body: gridWrap('Dates under the law', datesTable(r.dates), esc(r.dates_not_listed || 'Full view shows the law behind each date and the day it was checked'), 'wrap') };
    const state = x => x.signed ? ['g', `Signed by ${x.signed.by}, ${x.signed.at.slice(0, 10)}`] : x.not_needed ? ['', x.not_needed] : x.open.length ? ['r', x.open[0]] : ['g', 'Ready for the reviewer to sign'];
    const rows = mine.map(x => { const [d, t] = state(x), id = { auditor: 'R2', board: 'R3', notice: 'R4' }[x.kind]; return `<tr><td>${d ? dot(d) : ''}</td><td><b>${esc(x.title)}</b></td><td>${esc(t)}</td><td class="num">${x.not_needed ? '' : `<button class="btn" data-act="open" data-arg="${x.kind}">Open ${id}</button>`}</td></tr>`; });
    return { tabs, tab, cmd: btn('About the client', 'about', { main: true }) + why(open ? `${open} questions about the client are open` : 'The questions about the client are answered'), body: gridWrap('Reports', table([['', 26], ['Report', 230], ['State'], ['', 110]], rows), 'The figures come from the statements, the rest from answers a person gave', 'wrap') };
  },
  on: { ...REPORT, about: () => { S.tab.R1 = 'about'; draw(); } },
};
