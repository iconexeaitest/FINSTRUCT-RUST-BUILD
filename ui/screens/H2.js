'use strict';
/* Help: every screen in simple words, a full year for each type of client, and an assistant that answers from what the
   program holds. The help card beside the menu is here too. */
const HELP = { q: '', answer: null, at: null };
function helpText() {
  if (!HELP.all && !HELP.asked) {
    HELP.asked = true;
    api('help').then(v => { HELP.all = v; if (S.screen === 'H2') draw(); }).catch(() => { HELP.asked = false; });
  }
  return HELP.all;
}
const helpPic = (name, alt) => `<img class="hpic" src="/ui/help/${esc(name)}" alt="${esc(alt)}" loading="lazy">`;
/* The walk that fits the open client comes first. */
const myWalk = () => S.y && HELP.all.walks.find(w => w.entity === S.y.client.entity && (!w.division || w.division === S.y.client.division || w.entity === 'SECTION8'));
const KINDS = { office: 'Answer of this office', help: 'Help', library: 'Reference library', policy: 'Accounting policy', question: 'Question of the reports', date: 'Date under the law', check: 'Check', figure: 'Figure in the statements', next: 'This client' };
const answerView = p => `<div class="ans"><small>${esc(KINDS[p.kind] || '')}</small><h3 class="eh">${esc(p.title)}</h3><p>${esc(p.text)}</p>${p.points.length ? `<ul class="lib">${p.points.map(t => `<li>${esc(t)}</li>`).join('')}</ul>` : ''}<p class="nay">Source: ${esc(p.source)}</p>${p.entry ? btn('Read it in the library', 'readentry', { arg: p.entry }) : p.screen && p.screen !== 'H2' ? btn(`Open ${p.screen} ${SCREENS[p.screen].title}`, 'go', { arg: p.screen }) : ''}</div>`;
function screenHelp(code) {
  const h = HELP.all.screens[code], hint = S.y?.hints?.[code], open = OFFICE.includes(code) || (S.y && screens().includes(code));
  return `<h3 class="eh">${code} ${esc(SCREENS[code].title)}</h3><p>${esc(h.what)}</p>${hint?.next ? `<div class="msg">Now for ${esc(S.y.client.name)}: ${esc(hint.next)}</div>` : ''}${code !== 'H2' && open ? btn('Open this screen', 'go', { arg: code }) : ''}
<h3 class="eh">What to do</h3><ol class="lib">${h.steps.map(t => `<li>${esc(t)}</li>`).join('')}</ol><h3 class="eh">Good to know</h3><ul class="lib">${h.tips.map(t => `<li>${esc(t)}</li>`).join('')}</ul>${helpPic(h.picture, `The screen ${SCREENS[code].title} with an invented client`)}<p class="nay">The client in the picture is invented.</p>`;
}
const walkHelp = w => `<h3 class="eh">${esc(w.title)}</h3><p>${esc(w.lead)}</p>${w.steps.map((s, i) => `<section class="wk"><h3 class="eh">${i + 1}. ${s.screen} ${esc(SCREENS[s.screen].title)}</h3><p>${esc(s.text)}</p>${s.picture ? helpPic(s.picture, `${SCREENS[s.screen].title} of an invented client: ${w.title}`) : ''}</section>`).join('')}<p class="nay">The client in the pictures is invented.</p>`;
async function askNow(q) {
  HELP.q = q;
  if (!q.trim()) throw new Error('Type a question first');
  HELP.answer = await api('ask', { question: q, year: S.y?.id });
  S.tab.H2 = 'answer';
  draw();
}
SCREENS.H2 = {
  title: 'Help', sub: 'Every screen in simple words, a full year for each type of client, and answers with their source',
  draw() {
    if (!helpText()) return { body: '<div class="grid"><div class="empty"><p>Opening the help…</p></div></div>' };
    const a = HELP.answer, all = RAIL.flatMap(r => r[1]), mine = myWalk();
    if (HELP.at) { S.sel.H2 = HELP.at; S.tab.H2 = 'screens'; HELP.at = null; }
    const tabs = [{ id: 'screens', t: 'Screens', n: all.length }, { id: 'walks', t: 'A full year', n: HELP.all.walks.length }, ...(a ? [{ id: 'answer', t: 'Answer' }] : []), { id: 'about', t: 'About' }], tab = tabOf(tabs);
    const cmd = `<input data-ask value="${esc(HELP.q)}" maxlength="300" placeholder="Ask, for example: how do I post an entry?" aria-label="Ask a question" class="askbox">${btn('Ask', 'ask', { main: true })}` + why(S.y ? `Also answers about ${S.y.client.name}` : 'Open a client to ask about it as well');
    if (tab === 'about') return { tabs, tab, body: `<div class="pagebody">${aboutPage()}</div>` };
    if (tab === 'answer') return { tabs, tab, cmd, body: `<div class="pagebody">${a.known ? answerView(a.best) + (a.others.length ? `<details class="ds"><summary>Other passages that fit</summary>${a.others.map(answerView).join('')}</details>` : '') : `<div class="ans"><h3 class="eh">No answer</h3><p>${esc(a.says)}</p>${btn('Ask the office to answer it', 'askoffice')}</div>`}<p class="nay">The assistant works on this computer. It shows passages as they stand and changes nothing.</p></div>` };
    const list = tab === 'walks' ? [...(mine ? [mine] : []), ...HELP.all.walks.filter(w => w !== mine)].map(w => [w.key, w.title, w === mine ? 'Like the client that is open' : w.lead]) : all.map(c => [c, SCREENS[c].title, '']);
    const cur = list.some(x => x[0] === S.sel.H2) ? S.sel.H2 : list[0][0];
    const rows = list.map(([k, t, more]) => `<tr data-row="${k}" class="${k === cur ? 'sel' : ''}"><td>${tab === 'walks' ? '' : `<span class="mono">${k}</span> `}${esc(t)}${more ? `<br><small class="nay">${esc(more)}</small>` : ''}</td></tr>`);
    return { tabs, tab, cmd, body: `<div class="n2"><div class="grid wrap" style="border-right:1px solid var(--line)">${table([[tab === 'walks' ? 'Type of client' : 'Screen']], rows)}</div><div id="note" class="pagebody">${tab === 'walks' ? walkHelp(HELP.all.walks.find(w => w.key === cur)) : screenHelp(cur)}</div></div>` };
  },
  on: {
    ask: () => askNow($('[data-ask]').value),
    licences: () => download('licences'),
    async support() {
      const v = await api('support', { agent: navigator.userAgent, size: `${innerWidth} x ${innerHeight}, ${Math.round(zoomed() * 100)}%`, errors: TROUBLE });
      dialog('Support file', `<p>Read it before you save it. This is all it holds; you can add or delete lines. Nothing is sent: you send the file yourself.</p><textarea name="text" class="support" maxlength="50000" spellcheck="false" aria-label="Text of the support file">${esc(v.text)}</textarea>`, 'Save the file', f => download('support_file', { text: f.elements.text.value }), true);
    },
    askoffice: () => act('lesson_ask', { question: HELP.q }, 'Kept. It waits on G1, What it has learnt'),
    readentry: id => { LIB.q = ''; LIB.from = 'all'; S.sel.L1 = id; go('L1'); $('#liblist .sel')?.scrollIntoView({ block: 'center' }); },
  },
};
/* Version, maker, licences and the support file. What the maker has not filled in is said, never made up. */
function aboutPage() {
  if (!HELP.about) { api('about').then(v => { HELP.about = v; if (S.screen === 'H2') draw(); }, e => say(e.message, true)); return '<p class="nt">Opening…</p>'; }
  const v = HELP.about, m = v.maker, row = (t, x) => `<tr><td>${t}</td><td>${x ? esc(x) : '<span class="nay">Not filled in by the maker yet</span>'}</td></tr>`;
  return `<h3 class="eh">FinStruct ${esc(v.version)}</h3><p>It works on this computer only: no account, no internet and no usage reports. Outside services are off until the reviewer turns them on (S1).</p>
<h3 class="eh">Maker and support</h3>${table([['', 220], ['']], [row('Maker', m.maker), row('Support by e-mail', m.support_email), row('Support by telephone', m.support_phone), row('Support hours', m.support_hours), row('Licence terms', m.licence_terms), row('Privacy notice', m.privacy_notice)]).replace('<table', '<table class="wrap"')}
<h3 class="eh">When something goes wrong</h3><p>The support file holds the version, this system and the last messages of the program. Client names, ledgers, numbers and passwords are left out, and you read it before it is saved.</p><div class="acts">${btn('Make a support file', 'support')}</div>
<h3 class="eh">Licences of others</h3><p>FinStruct is built with ${v.parts} outside parts and three fonts. Each keeps its own licence.</p><div class="acts">${btn('Save the list with the licence texts', 'licences')}</div>`;
}
Object.assign(COMMON, {
  askbar: () => { go('H2'); $('[data-ask]')?.select(); },
  helphere: () => { shut(); HELP.at = S.screen; go('H2'); },
});
document.addEventListener('keydown', ev => { if (ev.key === 'Enter' && !ev.ctrlKey && ev.target.matches?.('[data-ask]')) { ev.preventDefault(); guard(() => askNow(ev.target.value)); } });

/* ---------- the help card beside the menu ---------- */
let hintTimer, hintUsed;
function hintOff() {
  clearTimeout(hintTimer);
  $('#hint')?.remove();
  $$('.ri[aria-describedby]').forEach(e => e.removeAttribute('aria-describedby'));
}
function hintOn(el) {
  hintOff();
  const h = helpText()?.screens[el.dataset.go], now = S.y?.hints?.[el.dataset.go];
  if (!h || !el.isConnected) return;
  const d = document.createElement('div');
  d.id = 'hint'; d.setAttribute('role', 'tooltip');
  d.innerHTML = `<b>${el.dataset.go} ${esc(SCREENS[el.dataset.go].title)}</b><p>${esc(h.what)}</p>${now?.next ? `<p><small>Now for this client</small>${esc(now.next)}</p>` : ''}${now?.entry ? `<p><small>From the library</small>${esc(now.entry.title)}<br><span class="nay">${esc(now.entry.provision)}</span></p>` : ''}<p class="nay">F1 for more help</p>`;
  document.body.append(d);
  const r = el.getBoundingClientRect(), rail = $('.rail').getBoundingClientRect(), high = innerHeight / zoomed();
  d.style.left = rail.right + 8 + 'px';
  d.style.top = Math.max(8, Math.min(r.top, high - d.offsetHeight - 8)) + 'px';
  el.setAttribute('aria-describedby', 'hint');
}
const hintSoon = (el, ms) => { clearTimeout(hintTimer); hintTimer = setTimeout(() => hintOn(el), ms); };
document.addEventListener('mouseover', ev => {
  const e = ev.target.closest?.('.ri');
  if (!e) { hintUsed = null; if (!document.activeElement?.matches('.ri')) hintOff(); else clearTimeout(hintTimer); return; }
  // After a click the screen is what the person wants to see; the card waits until the pointer has been elsewhere.
  if (e.dataset.go === hintUsed) return;
  hintUsed = null;
  if (e.getAttribute('aria-describedby') !== 'hint') hintSoon(e, 450);
});
document.addEventListener('focusin', ev => { if (ev.target.matches('.ri:focus-visible')) hintSoon(ev.target, 0); else hintOff(); });
// The menu itself scrolls to a line that the keyboard reaches; the card then moves with it.
document.addEventListener('scroll', () => { const e = document.activeElement; if (e?.matches('.ri:focus-visible')) hintSoon(e, 0); else hintOff(); }, true);
document.addEventListener('mousedown', ev => { hintUsed = ev.target.closest?.('.ri')?.dataset.go; hintOff(); });
// Before the other handler, so that Esc closes the card first.
document.addEventListener('keydown', ev => { if (ev.key === 'Escape' && $('#hint')) { ev.stopImmediatePropagation(); hintOff(); } }, true);
