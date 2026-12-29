'use strict';
/* The frame around every screen: data, layout, dialogs, full view and shortcuts.
   A screen registers itself in SCREENS and returns what to show. It never works out a figure. */
const SCREENS = {};
const S = { state: null, y: null, screen: 'H1', tab: {}, sel: {}, tick: new Set(), side: false, find: '' };
const RAIL = [['Office', ['H1']], ['Client', ['C1', 'C2', 'C3', 'C4']], ['Working', ['M1', 'W1', 'W2', 'M2']], ['Statements', ['N1', 'N2', 'F1', 'F2', 'F3', 'F4', 'F5']], ['Reports', ['R1', 'R2', 'R3', 'R4', 'O1']], ['Control', ['G1', 'G2']], ['Library', ['L1']], ['Settings', ['S1']], ['Testing', ['T1']], ['Help', ['H2']]];
/* Changes in equity is a statement of its own under Ind AS only. Elsewhere the capital and reserves notes hold it.
   Only a company has a Board's report and an annual general meeting. */
const screens = () => RAIL.flatMap(r => r[1]).filter(r => !S.y || (r === 'F4' ? S.y.kind === 'div2' : !['R3', 'R4', 'C4'].includes(r) || isCompany()));
/* Screens that need no client year. */
const OFFICE = ['H1', 'C1', 'L1', 'S1', 'T1', 'H2'];

const esc = v => String(v ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const $ = (q, el = document) => el.querySelector(q);
const $$ = (q, el = document) => [...el.querySelectorAll(q)];

/* ---------- figures: layout only ---------- */
const indian = n => { const s = String(n); return s.length < 4 ? s : s.slice(0, -3).replace(/\B(?=(\d\d)+$)/g, ',') + ',' + s.slice(-3); };
const western = n => String(n).replace(/\B(?=(\d{3})+$)/g, ',');
const paise = v => { const a = Math.abs(v); return indian(Math.floor(a / 100)) + '.' + String(a % 100).padStart(2, '0'); };
/* For reading: paise only where an amount has them. */
const rs = v => paise(v).replace(/\.00$/, '');
const side = v => rs(v) + (v < 0 ? ' Cr' : ' Dr');
/* A statement figure in the unit of presentation, rounded half away from zero as the engine does. */
/* A person can see the same statement rounded or in full rupees. A year kept in rupees shows lakhs as its rounded set. */
const fullRupees = () => S.full ?? S.y.unit === 'rupee';
const roundedUnit = () => S.y.unit === 'rupee' ? { id: 'lakh', rupees: 100000, label: '₹ lakh' } : { id: S.y.unit, rupees: S.y.unit_rupees, label: S.y.unit_label };
const unitNow = () => fullRupees() ? { id: 'rupee', rupees: 1, label: '₹' } : roundedUnit();
const unitBtn = () => btn(fullRupees() ? `Show in ${roundedUnit().label}` : 'Show in full rupees', 'units');
const fig = v => {
  if (v === null || v === undefined) return '';
  const k = S.y.look, now = unitNow(), ten = 10 ** k.decimals, u = now.rupees * 100 / ten, a = Math.abs(v), h = Math.floor(a / u) + ((a % u) * 2 >= u ? 1 : 0);
  const t = (now.id === 'million' ? western : indian)(Math.floor(h / ten)) + (k.decimals ? '.' + String(h % ten).padStart(k.decimals, '0') : '');
  if (h === 0) return k.zero ? t : '–';
  return v < 0 ? (k.minus ? '-' + t : `(${t})`) : t;
};
const fy = e => `FY ${e - 1}-${String(e % 100).padStart(2, '0')}`;
const dot = c => `<span class="dot ${c}"></span>`;

/* ---------- server ---------- */
async function api(path, body) {
  if (body && path.startsWith('do/') && overriding() && !body.why) body = { ...body, why: overriding() };
  let r;
  try {
    r = await fetch('/api/' + path, body === undefined ? {} : { method: 'POST', headers: { 'content-type': 'application/json', 'x-finstruct': '1' }, body: JSON.stringify(body) });
  } catch { throw new Error('FinStruct is not running. Open it again'); }
  const v = await r.json().catch(() => ({}));
  if (r.status === 401 && S.state?.user) await leave();
  if (!r.ok) throw new Error(v.error || 'Something went wrong. Nothing was saved');
  return v;
}
/* Sends one change for the open year, then draws the year again from the server. */
async function act(name, body = {}, done) {
  const v = await api('do/' + name, { year: S.y?.id, ...body });
  await refresh();
  if (done) say(typeof done === 'function' ? done(v) : done);
  return v;
}
async function refresh() {
  S.state = await api('state');
  if (S.state.user && S.y) S.y = await api('year/' + S.y.id);
  else if (!S.state.user) S.y = null;
  draw();
}
async function openYear(id, screen) {
  S.y = await api('year/' + id);
  S.sel = {}; S.tick.clear(); S.tab = {}; S.find = ''; S.file = S.tbErrors = S.wk = null; S.full = undefined;
  go(screen || S.y.stage.screen);
}
let busy = false;
/* Runs a handler once at a time and shows what went wrong. */
async function guard(f) {
  if (busy) return;
  busy = true;
  document.body.style.cursor = 'progress';
  try { await f(); } catch (e) { say(e.message, true); } finally { busy = false; document.body.style.cursor = ''; }
}

/* ---------- small parts ---------- */
let sayTimer;
/* The last messages of this window, for the support file on H2. They are kept nowhere else. */
const TROUBLE = [];
function trouble(text) { TROUBLE.push({ at: new Date().toTimeString().slice(0, 8), screen: S.screen || '', text: String(text) }); if (TROUBLE.length > 20) TROUBLE.shift(); }
addEventListener('error', e => trouble(e.message));
addEventListener('unhandledrejection', e => trouble(e.reason?.message || 'Unknown'));
function say(text, bad) {
  if (bad) trouble(text);
  $$('.toast').forEach(x => x.remove());
  const d = document.createElement('div');
  d.className = 'toast' + (bad ? ' err' : ''); d.setAttribute('role', 'status'); d.textContent = text;
  document.body.append(d);
  clearTimeout(sayTimer); sayTimer = setTimeout(() => d.remove(), bad ? 9000 : 3500);
}
/* A dialog. `ok` gets the form and returns a promise; the dialog stays open when it fails. */
function dialog(title, html, okText, ok, wide) {
  shut();
  const w = document.createElement('div');
  w.className = 'scrim';
  w.innerHTML = `<form class="dlg${wide ? ' wide' : ''}" role="dialog" aria-label="${esc(title)}"><h3>${esc(title)}</h3><div class="in">${html}<div class="msg err" hidden></div></div><div class="ft"><button type="button" class="btn" data-shut>${ok ? 'Cancel' : 'Close'}</button>${ok ? `<button class="btn pri">${esc(okText)}</button>` : ''}</div></form>`;
  document.body.append(w);
  const f = $('form', w);
  f.onsubmit = ev => {
    ev.preventDefault();
    if (!ok) return shut();
    guard(async () => {
      try { await ok(f); if (w.isConnected) w.remove(); } catch (e) { trouble(e.message); const m = $('.in > .msg:last-child', f); m.hidden = false; m.textContent = e.message; m.scrollIntoView({ block: 'nearest' }); }
    });
  };
  ($('[autofocus]', f) || $('input,select,textarea', f) || $('.ft .btn:last-child', f)).focus();
  return f;
}
const val = (f, n) => f.elements[n]?.type === 'checkbox' ? f.elements[n].checked : (f.elements[n]?.value ?? '').trim();
const field = (label, input, full, hint) => `<div class="f${full ? ' full' : ''}"><label>${esc(label)}${input}</label>${hint ? `<div class="hint">${esc(hint)}</div>` : ''}</div>`;
const input = (name, value = '', more = '') => `<input name="${name}" value="${esc(value)}" ${more}>`;
const select = (name, list, value, off) => `<select name="${name}"${off ? ' disabled' : ''}>${list.map(([v, t]) => `<option value="${esc(v)}"${String(v) === String(value) ? ' selected' : ''}>${esc(t)}</option>`).join('')}</select>`;
const askReason = (title, text, okText, f) => dialog(title, `<p>${esc(text)}</p><div class="form">${field('Reason', '<textarea name="reason" maxlength="500" autofocus></textarea>', true)}</div>`, okText, fm => f(val(fm, 'reason')));
const pickFile = (accept, f) => {
  const i = document.createElement('input');
  i.type = 'file'; i.accept = accept;
  i.onchange = () => i.files[0] && guard(() => sendFile(i.files[0], f));
  i.click();
};
async function sendFile(file, f) {
  if (file.size > 30 * 1024 * 1024) throw new Error('The file is larger than 30 MB');
  const bytes = new Uint8Array(await file.arrayBuffer());
  let s = '';
  for (let i = 0; i < bytes.length; i += 32768) s += String.fromCharCode(...bytes.subarray(i, i + 32768));
  await f({ name: file.name, data: btoa(s) });
}
const headName = code => S.y.heads.find(h => h.code === code)?.head || code;
/* Search box over the heads of this year's format. The chosen code is in the hidden field. */
function headPicker(name, value = '') {
  return `<div data-heads><input type="hidden" name="${name}" value="${esc(value)}"><input data-headfind value="${esc(value ? headName(value) : '')}" placeholder="Type a part of the head" autocomplete="off" aria-label="Head in the statements" autofocus><div class="heads" hidden></div></div>`;
}
function headList(el) {
  const box = el.closest('[data-heads]'), q = el.value.trim().toLowerCase().split(/\s+/);
  const hits = S.y.heads.filter(h => q.every(w => (h.head + ' ' + h.code).toLowerCase().includes(w))).slice(0, 60);
  const l = $('.heads', box);
  l.hidden = false;
  l.innerHTML = hits.map(h => `<button type="button" data-head="${h.code}">${esc(h.head)}</button>`).join('') || '<button type="button" disabled>No head matches</button>';
}
const btn = (text, act, o = {}) => `<button class="btn${o.main ? ' pri' : ''}" data-act="${act}"${o.arg !== undefined ? ` data-arg="${esc(o.arg)}"` : ''}${o.off ? ' disabled' : ''}>${esc(text)}${o.main ? '<kbd>Ctrl ↵</kbd>' : ''}</button>${o.off ? `<span class="why">${esc(o.off)}</span>` : ''}`;
const more = (...b) => b.filter(Boolean).length ? `<details class="more"><summary class="btn">More ▾</summary><div>${b.filter(Boolean).join('')}</div></details>` : '';
const why = t => `<span class="why">${esc(t)}</span>`;
/* A warning beside the buttons. Unlike a hint, it stays on a narrow screen. */
const must = t => `<span class="why must">${esc(t)}</span>`;
const part = (title, html, open = true) => `<details class="ds"${open ? ' open' : ''}><summary>${esc(title)}</summary>${html}</details>`;
const fullBtn = '<button class="fb" data-full-btn title="View on the full screen (Alt+Enter)">⤢ Full view</button>';
const empty = (title, text, buttons = '') => `<div class="grid"><div class="empty"><h3>${esc(title)}</h3><p>${esc(text)}</p><div class="acts">${buttons}</div></div></div>`;
/* A date that is kept as 2026-03-31, as a person reads it. */
const isoDate = d => d ? d.split('-').reverse().join('-') : '';
const preparer = () => S.state.user.role === 'preparer';
const canEdit = () => preparer() && !S.y?.locked;
/* On the screens where the reviewer may change the preparer's work with a reason. */
const noOver = () => S.y?.locked ? 'The year is locked' : preparer() || overriding() ? '' : 'The preparer does this. You can change it with a reason';
const noEdit = () => S.y?.locked ? 'The year is locked' : preparer() ? '' : 'Only the preparer can change this';
/* A table that rows can be chosen in. cols: [title, width, class, only in full view] */
function table(cols, rows, foot = '') {
  const c = cols.map(([, w, , fo]) => `<col${w ? ` style="width:${w}px"` : ''}${fo ? ' class="fo"' : ''}>`).join('');
  const h = cols.map(([t, , k, fo]) => `<th class="${k || ''}${fo ? ' fo' : ''}">${esc(t)}</th>`).join('');
  return `<table style="width:100%"><colgroup>${c}</colgroup><thead><tr>${h}</tr></thead><tbody>${rows.join('') || `<tr class="none"><td colspan="${cols.filter(c => !c[3]).length}" style="color:var(--ink2)">Nothing here</td></tr>`}</tbody>${foot}</table>`;
}
const gridWrap = (title, html, note = '', cls = '') => `<div class="gridwrap fp" data-full="${esc(title)}"><div class="grid ${cls}">${html}</div><div class="fitnote"><span>${note}</span></div>${fullBtn}</div>`;

/* ---------- one vertical statement ---------- */
function statement(sheets, title, sub, o = {}) {
  const [d1, d2] = o.dates || [`31-03-${S.y.year_end}`, `31-03-${S.y.year_end - 1}`];
  let n = -1, rows = '';
  for (const sheet of sheets) {
    if (sheet.head) rows += `<tr class="sd"><td colspan="4">${esc(sheet.head)}</td></tr>`;
    for (const l of sheet.lines) {
      if (l.kind === 'section') { rows += `<tr class="sd"><td colspan="4">${esc(l.label)}</td></tr>`; continue; }
      if (l.kind === 'group') {
        n++;
        rows += `<tr class="gh" data-s="${n}"><td colspan="4">${esc(l.label)}${o.parts ? `<button class="pb2" data-part="${n}" aria-label="View ${esc(l.label)} fully" title="View this part with its ledgers">⤢</button>` : ''}</td></tr>`;
        continue;
      }
      const nil = o.nil && l.kind === 'line' && l.cy === 0 && l.py === 0 ? ' fo' : '';
      const cls = l.kind === 'total' ? 't gt dbl' : l.kind === 'subtotal' ? 't' : '';
      const py = l.py === null && l.py_fact ? '<td class="ask">Asked for</td>' : `<td class="num">${fig(l.py)}</td>`;
      rows += `<tr class="${cls}${nil}" data-s="${n}"><td>${esc(l.label)}</td><td class="num nn">${l.note ?? ''}</td><td class="num">${fig(l.cy)}</td>${py}</tr>`;
      if (o.parts) for (const b of S.y.behind[l.key] || []) rows += `<tr class="led" data-s="${n}"><td>${esc(b.label)}</td><td></td><td class="num">${fig(b.cy)}</td><td class="num">${fig(b.py)}</td></tr>`;
    }
  }
  return `<div class="grid"><div class="fp sheet" data-full="${esc(title)}">${fullBtn}<div class="sh"><b>${esc(S.y.client.name)}</b><span>${esc(sub)}${o.mark ? ` <span class="watermark">${esc(o.mark)}</span>` : S.y.locked ? '' : ' <span class="watermark">DRAFT</span>'}</span></div>
<table class="legs eg fs vs"><tr class="hd"><td>Particulars, ${esc(unitNow().label)}</td><td class="num nn">Note</td><td class="num">${d1}</td><td class="num">${d2}</td></tr>${rows}${o.under || ''}</table>${S.y.footnotes.map(t => `<p class="nt foot">${esc(t)}</p>`).join('')}${o.after || ''}</div></div>`;
}
/* Statements open only when every ledger is confirmed. */
function closed() {
  if (S.y.pack) return '';
  const left = S.y.ledgers.filter(l => !l.code).length;
  return S.y.ledgers.length ? empty('The statements are closed', `${left} of ${S.y.ledgers.length} ledgers still need a person to confirm their head.`, btn('Go to mapping', 'go', { arg: 'M1', main: true })) : empty('No trial balance yet', 'Import the trial balance first.', btn('Go to import', 'go', { arg: 'C2', main: true }));
}

/* ---------- frame ---------- */
function rail() {
  const y = S.y, n = {};
  if (y) {
    const open = y.ledgers.filter(l => !l.code).length;
    if (open) n.M1 = open;
    if (y.awaiting) n.C2 = 1;
    const m2 = (y.wrong_side?.length || 0) + y.entries.filter(e => e.status === 'draft').length;
    if (m2) n.M2 = m2;
    const asks = (y.asks || []).filter(a => (a.value === null && !a.optional) || a.problem).length + (y.pack ? y.pack.notes.filter(noteOpen).length : 0);
    if (asks) n.N1 = asks;
    const asked = y.entries.filter(e => e.asked).length;
    if (asked) n.M2 = (n.M2 || 0) + asked;
    const w = (y.work?.list || []).filter(x => !['done', 'waived', 'draft'].includes(x.state)).length + (preparer() ? 0 : y.types.filter(t => t.status === 'sent').length);
    if (w) n.W2 = w;
    const p = (y.policies || []).filter(x => x.status === (preparer() ? 'returned' : 'draft')).length;
    if (p) n.N2 = p;
    for (const [k, r] of [['auditor', 'R2'], ['board', 'R3'], ['notice', 'R4']]) n[r] = y.report_formats?.[preparer() ? 'returned' : 'sent']?.[k];
  }
  const todo = S.state.trial.filter(t => t.result !== 'passed').length;
  if (todo) n.T1 = todo;
  return RAIL.map(([h, list]) => `<h6>${h}</h6>` + list.filter(r => screens().includes(r)).map(r => {
    const off = !y && !OFFICE.includes(r);
    return `<div class="ri${r === S.screen ? ' on' : ''}" data-go="${r}" tabindex="0" role="button"${off ? ' style="color:var(--ink3)" aria-disabled="true"' : ''}><span class="ref">${r}</span><span>${SCREENS[r].title}</span><span class="n${n[r] ? ' hot' : ''}">${n[r] || ''}</span></div>`;
  }).join('')).join('');
}
function signBox() {
  const y = S.y, u = S.state.user;
  if (!y || ['H1', 'L1', 'S1', 'H2'].includes(S.screen) || S.screen === 'T1') return `Signed in as <b>${esc(u.name)}</b><br>${esc(S.state.today)}`;
  return `Prepared by <b>${y.submitted ? esc(y.submitted[0]) : 'not sent yet'}</b><br>Signed by <b>${y.locked ? esc(y.locked[0]) + ' · ' + esc(y.locked[1].slice(0, 10)) : 'not yet'}</b>`;
}
function foot() {
  const y = S.y, out = [];
  if (y?.client.sample) out.push('<span><b>Synthetic data</b></span>');
  if (!y) out.push('<span>No client file is open</span>');
  else {
    const c = y.ledgers.filter(l => l.code).length;
    if (y.ledgers.length) out.push(`<span><b>${c}</b> of ${y.ledgers.length} confirmed</span>`);
    if (y.pack) out.push(`<span>Checks: <b>${y.gates.filter(g => g.ok).length}</b> of ${y.gates.length} pass</span>`);
    out.push(`<span>${y.locked ? 'Signed and locked' : 'Draft, not signed'}</span>`);
    out.push(`<span class="next" title="${esc(y.stage.next)}">Next: ${esc(y.stage.next)}</span>`);
  }
  return out.join('') + `<span class="zoom"><button data-whole aria-pressed="${!!S.whole}" title="This screen without the menu">${S.whole ? 'Close full view' : '⤢ Full view'}</button><button data-zoom="-" title="Smaller (Ctrl -)" aria-label="Smaller">−</button><output>${Math.round(zoomed() * 100)}%</output><button data-zoom="+" title="Larger (Ctrl +)" aria-label="Larger">+</button><button data-zoom="fit" aria-pressed="${!!S.fit}" title="Show each screen without scrolling where it can be read. Ctrl 0 for 100%">Fit</button></span>` + '<button class="ghost" data-keys>Shortcuts <span class="kbd">F1</span></button>';
}
const shutSide = '<button class="dx" data-hide aria-label="Close details">✕</button>';
const detailsBtn = v => v.side ? `<button class="btn" data-hide aria-pressed="${S.side}">Details</button>` : '';
function draw() {
  const root = $('#root'), st = S.state;
  hintOff();
  if (!st.user) { signIn(root); return; }
  helpText();
  if (!S.y && !OFFICE.includes(S.screen)) S.screen = 'H1';
  if (!screens().includes(S.screen)) S.screen = 'F1';
  const sc = SCREENS[S.screen], keep = $$('.grid,.pagebody,.drawer').map(e => e.scrollTop), v = sc.draw();
  const tabs = v.tabs || [];
  root.innerHTML = `<div class="app${S.whole ? ' whole' : ''}"><header class="top"><span class="mark">FinStruct</span>${st.practice ? '<span class="chip practice">Practice office</span>' : ''}<button class="ws" data-act="go" data-arg="H1">${S.y ? `<b>${esc(S.y.client.name)}</b> · ${fy(S.y.year_end)}` : '<b>All clients</b>'}</button>
<label class="search"><span>⌕</span><input data-pal placeholder="Go to screen…" readonly aria-label="Go to screen"><span class="kbd">Ctrl K</span></label><button class="tb" data-act="askbar" title="Ask a question. The answer names its source">Ask</button><span class="grow"></span>
<span class="pill"><i${st.office.settings.ai.mode === 'off' ? ' class="off"' : ''}></i>AI · ${{ off: 'off', local: 'local model', cloud: 'cloud, masked' }[st.office.settings.ai.mode]}</span><span class="pill"><i${st.audit_ok ? '' : ' style="background:var(--open)"'}></i>Audit chain${st.audit_ok ? '' : ' broken'}</span>
<button class="tb" data-theme-btn>${document.documentElement.dataset.theme === 'dark' ? 'Light' : 'Dark'}</button><button class="tb" data-act="who">${esc(st.user.name)} · ${st.user.role}</button></header>
<div class="body"><nav class="rail">${rail()}</nav><main class="main"><div class="head"><span class="stamp">${S.screen}</span><div class="title"><h1>${sc.title}</h1><p>${sc.sub}</p></div><div class="sign">${signBox()}</div></div>
<div class="cmd">${v.cmd || ''}${canOverride() && !overriding() ? '<button class="btn" data-over="on">Change as the reviewer</button>' : ''}${detailsBtn(v)}</div>${canOverride() && overriding() ? overBar() : ''}
<div class="strip"${tabs.length ? '' : ' hidden'}>${tabs.map(t => `<button data-tab="${t.id}" aria-selected="${t.id === v.tab}"${t.hot && t.n ? ' class="flag"' : ''}>${esc(t.t)}${t.n === undefined ? '' : `<b>${t.n}</b>`}</button>`).join('')}</div>
<div class="work${v.side && S.side ? '' : ' nodrawer'}">${v.body}${v.side ? `<aside class="drawer" aria-label="Details">${shutSide}${v.side}</aside>` : ''}</div></main></div><footer class="status">${foot()}</footer></div>`;
  // A row that leads somewhere is reached with Tab and opened with Enter.
  $$('.work tr[data-go],.work tr[data-act]').forEach(e => { e.tabIndex = 0; });
  $$('.grid,.pagebody,.drawer').forEach((e, i) => { if (S.last === S.screen + v.tab) e.scrollTop = keep[i] || 0; });
  S.last = S.screen + v.tab;
  if (S.fit) fitNow();
  if (S.find) applyFind();
}
/* ---------- the size of the screen: chosen, or fitted to what stands on it ---------- */
const SMALLEST = 0.7, LARGEST = 1.6;
function zoomed() { return +document.documentElement.style.getPropertyValue('--z') || 1; }
function zoomTo(z) {
  // Below 900 px of width the screens no longer have room.
  const room = Math.max(1, Math.floor(innerWidth / 900 * 20) / 20), v = Math.min(LARGEST, room, Math.max(SMALLEST, Math.round(z * 20) / 20));
  document.documentElement.style.setProperty('--z', v);
  const o = $('.zoom output'); if (o) o.textContent = Math.round(v * 100) + '%';
}
/* The largest size up to 100% that shows the whole screen without scrolling. A long list stays readable and scrolls. */
function fitNow() {
  const over = () => $$('.work .grid,.work .pagebody,.work .hw').some(e => e.scrollHeight > e.clientHeight + 2 && getComputedStyle(e).overflowY !== 'visible');
  for (let n = 20; n >= SMALLEST * 20; n--) { zoomTo(n / 20); if (!over()) return; }
}
function setZoom(how) {
  S.fit = how === 'fit' && !S.fit;
  if (S.fit) fitNow(); else zoomTo('+-'.includes(how) ? zoomed() + (how === '+' ? 0.1 : -0.1) : 1);
  $('[data-zoom=fit]')?.setAttribute('aria-pressed', S.fit);
  try { localStorage.setItem('zoom', S.fit ? 'fit' : zoomed()); } catch { /* the choice lasts until the window closes */ }
  dispatchEvent(new Event('resize'));
}
try { const z = localStorage.getItem('zoom'); if (z === 'fit') S.fit = true; else if (+z) zoomTo(+z); } catch { /* first use */ }
let fitSoon;
addEventListener('resize', ev => { if (ev.isTrusted) { clearTimeout(fitSoon); fitSoon = setTimeout(() => S.fit ? fitNow() : zoomTo(zoomed()), 120); } });
/* The reviewer may change the preparer's workings and notes. The reason goes with every change into the audit trail. */
function overriding() { return S.state?.user?.role === 'reviewer' && S.y && S.over?.year === S.y.id ? S.over.why : ''; }
const canOverride = () => S.state?.user?.role === 'reviewer' && S.y?.pack && !S.y.locked && ['W2', 'N1', 'N2'].includes(S.screen) && S.tab[S.screen] !== 'types';
const overBar = () => `<div class="overbar"><b>Changing as the reviewer</b><span>${esc(S.over.why)}</span><button class="btn" data-over="off">Stop</button></div>`;
function startOver() {
  dialog('Change as the reviewer', `<p>This is the preparer's work. Each change is recorded in the audit trail with your name, the old and the new value, and this reason. The entry from a changed working is still drafted by the preparer and posted by you.</p><div class="form">${field('Reason', '<textarea name="why" maxlength="500" required autofocus></textarea>', true)}</div>`, 'Start', f => { if (!val(f, 'why')) throw new Error('A reason is needed'); S.over = { year: S.y.id, why: val(f, 'why') }; shut(); draw(); });
}
function go(r) {
  if (!SCREENS[r]) return;
  if (!S.y && !OFFICE.includes(r)) return say('Open a client year first');
  if (r !== 'S1') S.draft = S.guards = null;
  S.side = false;
  unfull(); S.screen = r; S.tick.clear(); S.find = ''; $$('.findbar').forEach(x => x.remove());
  history.replaceState(null, '', '#' + r);
  draw();
  $('.rail .on')?.scrollIntoView({ block: 'nearest' });
}
/* Signs out and lets go of everything that was on the screen, dialogs and files read but not saved included. */
const FRESH = Object.keys(S), VIEW = ['whole', 'fit'];
async function leave(told) {
  await api('logout', {}).catch(() => {});
  shut(); unfull(); $$('.findbar,.toast').forEach(x => x.remove());
  for (const k in S) if (!FRESH.includes(k) && !VIEW.includes(k)) delete S[k];
  Object.assign(S, { state: null, y: null, screen: 'H1', tab: {}, sel: {}, side: false, find: '' });
  S.tick.clear();
  $('#root').textContent = '';
  await refresh();
  if (told) say(told);
}
/* An unattended screen shows no client. The server ends the sign-in by itself, but it cannot clear this window. */
let used = Date.now();
for (const e of ['pointerdown', 'keydown']) document.addEventListener(e, () => { used = Date.now(); }, true);
function idleLock() {
  const min = S.state?.user && S.state.office.settings.idle;
  if (!min || busy || Date.now() - used < min * 60000) return;
  used = Date.now();
  guard(() => leave(`Signed out after ${min} minutes without use. What was not saved is gone`));
}
setInterval(idleLock, 30000);
addEventListener('focus', idleLock);
function tabOf(list) { const t = S.tab[S.screen]; return list.some(x => x.id === t) ? t : list[0].id; }

/* A folder: typed, or chosen in a window of the system when the program has its own window. */
const folderField = (value, hint, more = '') => field('Folder', `<span class="withbtn">${input('folder', value, 'spellcheck="false"' + more)}${S.state.window && !more.includes('readonly') ? '<button type="button" class="btn" data-folder>Browse</button>' : ''}</span>`, true, hint || 'Any folder or drive you trust. The client data in it is encrypted. On a network or synced folder, open FinStruct on one computer at a time.');
document.addEventListener('click', ev => { const b = ev.target.closest('[data-folder]'); if (b) guard(async () => { const v = await api('pick_folder', {}); if (v.folder) b.parentElement.querySelector('input').value = v.folder; }); });

const secretField = (name, label, more = '', hint) => field(label, `<input name="${name}" type="password" required ${more}>`, true, hint);
const RULE = 'At least 10 characters. It is stored only as a one-way hash.';
const twice = (f, a, b) => { if (f.elements[a].value !== f.elements[b].value) throw new Error('The two new passwords are not the same'); return f.elements[a].value; };
const practice = async on => { await api('practice', { on }); S.y = null; S.screen = 'H1'; await refresh(); };

function signIn(root) {
  const st = S.state, setup = st.setup;
  const place = setup ? `<h2>Where the data is kept</h2><div class="form">${folderField(st.folder)}</div>` : '';
  const pass = (n, l) => secretField(n, l, `autocomplete="${setup ? 'new-password' : 'current-password'}"`);
  const people = (st.people || []).map(p => `<b>${esc(p.name)}</b> (${p.role})`).join(' and ');
  const body = st.practice
    ? `<h1>Practice office</h1><p>Try FinStruct here with sample clients of every kind. Their trial balances are already in place. Everybody can read these sign-ins, so never enter a client's data here. Your own office is not touched.</p>
<table class="ready"><thead><tr><th>Name</th><th>Password</th><th></th></tr></thead><tbody>${st.sign_ins.map(p => `<tr><td>${esc(p.name)}</td><td class="mono">${esc(p.password)}</td><td><button type="button" class="btn pri" data-enter="${esc(p.name)}">Sign in</button></td></tr>`).join('')}</tbody></table>
<div class="msg err" hidden></div><button type="button" class="btn" data-practice="">Back to my own office</button>`
    : setup
      ? `<h1>FinStruct</h1><div class="gate"><p>Only trying it out? The practice office has its sign-ins ready. You can set up your own office later.</p><button type="button" class="btn" data-practice="1">Open the practice office</button></div><p>Two people work on every client. One prepares, the other checks and signs. Neither can do the other's part.</p><h2>Preparer</h2><div class="form">${field('Name', input('p', '', 'required autofocus'), true)}${pass('pp', 'Password')}</div><h2>Reviewer</h2><div class="form">${field('Name', input('r', '', 'required'), true)}${pass('rp', 'Password')}</div><p>${RULE} Write both down.</p>${place}<div class="msg err" hidden></div><button class="btn pri">Save and start</button><button type="button" class="btn" data-existing>Use data already in this folder</button><button type="button" class="btn" data-bring>Bring in a copy of version 3 data</button>`
      : `<h1>FinStruct</h1><p>Sign in to your office. The people set up on this computer are ${people}.</p><div class="form">${field('Name', input('p', '', 'required autofocus autocomplete="username"'), true)}${pass('pp', 'Password')}</div><div class="msg err" hidden></div><button class="btn pri">Sign in</button><button type="button" class="btn" data-forgot>Forgot the password</button><div class="gate"><p>Only trying it out? The practice office has its sign-ins ready, for sample data only.</p><button type="button" class="btn" data-practice="1">Open the practice office</button></div>`;
  root.innerHTML = `<div class="gate-in"><form>${body}</form></div>`;
  const f = $('form', root), wrong = e => { const m = $('.msg', f); m.hidden = false; m.textContent = e.message; };
  const enter = async (name, password) => {
    const v = await api('login', { name, password });
    S.screen = 'H1';
    await refresh();
    if (v.published) changePassword('This password is printed in the practice office, so everybody can read it. Change it before you add a client.');
  };
  const on = (q, fn) => $$(q, f).forEach(b => b.addEventListener('click', () => guard(async () => { try { await fn(b); } catch (e) { wrong(e); } })));
  $('[autofocus]', f)?.focus();
  on('[data-practice]', b => practice(!!b.dataset.practice));
  on('[data-enter]', b => enter(b.dataset.enter, st.sign_ins.find(p => p.name === b.dataset.enter).password));
  on('[data-forgot]', () => forgot());
  // After a new computer or a new installation: the people and their passwords are in that data.
  on('[data-existing]', async () => { await api('open_data', { folder: val(f, 'folder') }); await refresh(); say('The data is open. Sign in with a name and password from that office'); });
  on('[data-bring]', () => bring(val(f, 'folder')));
  f.onsubmit = ev => {
    ev.preventDefault();
    if (st.practice) return;
    guard(async () => {
      try {
        if (!setup) return await enter(val(f, 'p'), f.elements.pp.value);
        await api('setup', { folder: val(f, 'folder'), preparer: { name: val(f, 'p'), password: f.elements.pp.value }, reviewer: { name: val(f, 'r'), password: f.elements.rp.value } });
        await refresh();
        say('Both people are saved. Sign in as the preparer to begin');
      } catch (e) { wrong(e); }
    });
  };
}
// The copy goes into the folder that the first screen shows.
const bring = folder => dialog('Bring in a copy of version 3 data', `<p>Close version 3 first. Its program and data stay as they are, and you can go on using it. The copy goes into <b>${esc(folder)}</b>. Work done in one version later does not reach the other.</p><div class="form">${folderField(S.state.version_3 || '', 'The data folder that version 3 shows in Settings.')}${field('Recovery key of version 3', input('key', '', 'class="mono" autocomplete="off" spellcheck="false"'), true, 'Leave it empty if you use version 3 on this computer with this Windows sign-in.')}</div><p>Names, passwords, clients and signed years come over. Enter the keys of Zoho Books and AI again, and choose the client and backup folders again.</p>`, 'Bring in the copy', async f => {
  await api('bring_data', { from: val(f, 'folder'), key: val(f, 'key'), folder });
  await refresh();
  say('The copy is ready. Sign in with your name and password of version 3');
});
const newTwice = secretField('a', 'New password', 'autocomplete="new-password"', RULE) + secretField('b', 'New password again', 'autocomplete="new-password"');
const forgot = () => dialog('Set a new password', `<p>This needs the recovery key of this office: 64 letters and digits, which the reviewer finds in Settings under Office and security. The clients and their work stay as they are, and the change goes into the audit trail.</p><div class="form">${field('Whose password', select('name', S.state.people.map(p => [p.name, `${p.name} (${p.role})`])), true)}${field('Recovery key', input('key', '', 'required class="mono" autocomplete="off" spellcheck="false"'), true)}${newTwice}</div>`, 'Save the new password', async f => {
  await api('reset', { name: val(f, 'name'), key: val(f, 'key'), password: twice(f, 'a', 'b') });
  say('The new password is saved. Sign in with it');
});
const changePassword = why => dialog('Change my password', `${why ? `<p>${esc(why)}</p>` : ''}<div class="form">${secretField('old', 'Present password', 'autofocus autocomplete="current-password"')}${newTwice}</div>`, 'Save the new password', async f => {
  await api('password', { old: f.elements.old.value, new: twice(f, 'a', 'b') });
  say('Your password is changed');
});

/* ---------- full view ---------- */
function unfull() {
  $$('.fullv').forEach(x => x.classList.remove('fullv', 'part'));
  $$('.fbar').forEach(x => x.remove());
  $$('tr.off').forEach(x => x.classList.remove('off'));
}
function full(p, n) {
  unfull();
  let t = p.dataset.full;
  p.classList.add('fullv');
  if (n !== undefined) {
    p.classList.add('part');
    $$('tr[data-s]', p).forEach(x => x.classList.toggle('off', x.dataset.s !== n));
    t += ' · ' + $(`.gh[data-s="${n}"] td`, p).firstChild.textContent;
  }
  const b = document.createElement('div');
  b.className = 'fbar';
  b.innerHTML = `<button class="btn" data-back>← Back <kbd>Esc</kbd></button><b>${esc(t)}</b><span>${S.y ? esc(S.y.client.name) + ' · ' + fy(S.y.year_end) : ''}</span>`;
  document.body.append(b);
  p.scrollTop = 0;
}

/* ---------- find on this screen ---------- */
function applyFind() {
  const q = S.find.toLowerCase();
  $$('.work tbody tr:not(.none):not(.hd)').forEach(r => { r.style.display = !q || r.textContent.toLowerCase().includes(q) ? '' : 'none'; });
}
function find() {
  if (!$('.findbar')) {
    const d = document.createElement('div');
    d.className = 'pal findbar';
    d.innerHTML = '<input aria-label="Find on this screen" placeholder="Find a ledger, client or figure on this screen. Esc to clear">';
    document.body.append(d);
    $('input', d).oninput = e => { S.find = e.target.value.trim(); applyFind(); };
  }
  $('.findbar input').focus();
}

/* ---------- shortcuts ---------- */
const KEYS = [['Ctrl K', 'Go to a screen: type its name or its reference, such as M1'], ['Ctrl F', 'Find a client, ledger or figure on this screen'], ['F1', 'Show these shortcuts, and the help for this screen'], ['Alt ↑  Alt ↓', 'Previous or next screen'], ['↑  ↓', 'Move through the rows'], ['Ctrl ↑  Ctrl ↓', 'First or last row'], ['Shift ↑  Shift ↓', 'Select several rows'], ['Space', 'Tick or untick the row'], ['Enter', 'Open the row'], ['F2', 'Change the head, or edit the fact'], ['Ctrl Enter', 'Press the main button on the screen'], ['Ctrl +  Ctrl -', 'Larger or smaller'], ['Ctrl 0', 'Back to 100%'], ['Alt Enter', 'View this part on the full screen'], ['Esc', 'Go back, close a panel or cancel']];
const keysHelp = () => dialog('Keyboard shortcuts', `<table class="legs keys">${KEYS.map(k => `<tr><td>${k[0].split('  ').map(x => `<span class="kbd">${x}</span>`).join('')}</td><td>${k[1]}</td></tr>`).join('')}</table><p class="nt">Signing, locking and unlocking a year have no shortcut.</p><div class="acts">${btn('Help for this screen', 'helphere')}</div>`);
const shut = () => $$('.pal,.scrim').forEach(x => x.remove());
function palette() {
  shut();
  const w = document.createElement('div');
  w.className = 'pal';
  w.innerHTML = '<input aria-label="Go to screen" placeholder="Type a screen name or reference"><div></div>';
  document.body.append(w);
  const i = w.firstChild, b = w.lastChild, all = screens().map(r => [r, SCREENS[r].title]);
  let n = 0, h = [];
  const list = () => { h = all.filter(x => x.join(' ').toLowerCase().includes(i.value.trim().toLowerCase())); n = Math.max(0, Math.min(n, h.length - 1)); b.innerHTML = h.map((x, k) => `<a data-pick="${x[0]}" class="${k === n ? 'on' : ''}"><span>${x[0]}</span>${x[1]}</a>`).join('') || '<a>No screen matches</a>'; };
  i.oninput = () => { n = 0; list(); };
  i.onkeydown = e => {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); n += e.key === 'ArrowDown' ? 1 : -1; list(); }
    if (e.key === 'Enter' && h[n]) { e.preventDefault(); e.stopPropagation(); shut(); go(h[n][0]); }
  };
  list(); i.focus();
}
const rowsNow = () => $$('.work tr[data-row]').filter(r => r.offsetParent);
function selectRow(r, extend) {
  if (!r) return;
  const was = S.sel[S.screen];
  S.sel[S.screen] = r.dataset.row;
  if (extend) { S.tick.add(r.dataset.row); if (was) S.tick.add(was); }
  $$('tr.sel').forEach(x => x.classList.remove('sel'));
  r.classList.add('sel');
  $$('.work tr[data-row]').forEach(x => x.classList.toggle('tick', S.tick.has(x.dataset.row)));
  r.scrollIntoView({ block: 'nearest' });
  const v = SCREENS[S.screen].draw();
  const d = $('.drawer'), cmd = $('.cmd');
  if (d && v.side) d.innerHTML = shutSide + v.side;
  // The note beside the list follows the row that was chosen.
  if ($('#note') && v.body) { const t = document.createElement('template'); t.innerHTML = v.body; $('#note').innerHTML = t.content.querySelector('#note').innerHTML; }
  if ($('#place') && v.body) { const t = document.createElement('template'); t.innerHTML = v.body; $('#place').innerHTML = t.content.querySelector('#place').innerHTML; $('#place').scrollTop = 0; }
  if (cmd) cmd.innerHTML = (v.cmd || '') + detailsBtn(v);
}
const run = (name, arg, el) => {
  const f = SCREENS[S.screen].on?.[name] || COMMON[name];
  if (f) guard(async () => f(arg, el));
};
const COMMON = {
  go: r => go(r),
  excel: () => save('statements', 'xlsx'),
  word_fs: () => save('statements', 'docx'),
  pdf_fs: () => save('statements', 'pdf'),
  units: () => { S.full = !fullRupees(); draw(); },
  print: () => { window.print(); },
  who: () => {
    const f = dialog('Signed in', `<p>${esc(S.state.user.name)}, ${S.state.user.role}. FinStruct ${esc(S.state.version)}.</p>${S.state.practice ? '<p>This is the practice office. After signing out you can go back to your own office.</p>' : '<div class="acts"><button type="button" class="btn" data-change>Change my password</button></div>'}`, 'Sign out', () => leave());
    $('[data-change]', f)?.addEventListener('click', () => changePassword());
  },
};
/* One file of the open year. `S.set` says which figures Word and PDF carry: both, rounded or rupees. */
const save = (what, form) => download(`out/${S.y.id}/${what}/${form}?set=${S.set || 'both'}`);
async function download(path, body) {
  const r = await fetch('/api/' + path, body ? { method: 'POST', headers: { 'content-type': 'application/json', 'x-finstruct': '1' }, body: JSON.stringify(body) } : {});
  if (!r.ok) throw new Error((await r.json().catch(() => ({}))).error || 'The file could not be made');
  // The program's own window saves the file itself and says where.
  if (S.state.window) { const v = await r.json(); return say(v.cancelled ? 'Not saved' : v.problem || 'Saved to ' + v.saved, !!v.problem); }
  const a = document.createElement('a');
  a.href = URL.createObjectURL(await r.blob());
  a.download = /filename="([^"]+)"/.exec(r.headers.get('content-disposition') || '')?.[1] || 'FinStruct';
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 30000);
  say(a.download + ' saved to your downloads');
}

document.addEventListener('click', ev => {
  const t = ev.target, on = q => t.closest(q);
  if (!on('.more')) $$('.more[open]').forEach(x => { x.open = false; });
  if (on('[data-back]')) return unfull();
  if (on('[data-shut]') || t.classList.contains('scrim')) return shut();
  let e;
  if ((e = on('[data-head]'))) { const b = e.closest('[data-heads]'); $('input[type=hidden]', b).value = e.dataset.head; $('[data-headfind]', b).value = headName(e.dataset.head); $('.heads', b).hidden = true; return; }
  if ((e = on('[data-pick]'))) { shut(); return go(e.dataset.pick); }
  if (!on('.pal')) $$('.pal:not(.findbar)').forEach(x => x.remove());
  if (on('[data-pal]')) return palette();
  if (on('[data-keys]')) return keysHelp();
  if ((e = on('[data-zoom]'))) return setZoom(e.dataset.zoom);
  if (on('[data-whole]')) { S.whole = !S.whole; return draw(); }
  if ((e = on('[data-over]'))) { if (e.dataset.over === 'on') return startOver(); S.over = null; S.wk = null; return draw(); }
  if ((e = on('[data-part]'))) return full(e.closest('.fp'), e.dataset.part);
  if ((e = on('[data-full-btn]'))) return full(e.closest('.fp'));
  if (on('[data-hide]')) { S.side = !S.side; return draw(); }
  if ((e = on('.sw [data-accent]'))) { document.documentElement.dataset.accent = e.dataset.accent; keepLook(); return draw(); }
  if (on('[data-theme-btn]')) { const h = document.documentElement; h.dataset.theme = h.dataset.theme === 'dark' ? 'light' : 'dark'; keepLook(); return draw(); }
  if ((e = on('[data-go]'))) return go(e.dataset.go);
  if ((e = on('[data-tab]'))) { S.tab[S.screen] = e.dataset.tab; S.sel[S.screen] = undefined; S.tick.clear(); return draw(); }
  if ((e = on('[data-act]'))) { const m = e.closest('.more'); if (m) m.open = false; return run(e.dataset.act, e.dataset.arg, e); }
  if ((e = on('tr[data-row]')) && !on('select,input,button')) { if (ev.ctrlKey || ev.metaKey) { S.tick.has(e.dataset.row) ? S.tick.delete(e.dataset.row) : S.tick.add(e.dataset.row); } return selectRow(e, ev.shiftKey); }
});
document.addEventListener('submit', ev => ev.preventDefault());
document.addEventListener('dblclick', ev => { const r = ev.target.closest('tr[data-row]'); if (r && SCREENS[S.screen].open) guard(async () => SCREENS[S.screen].open(r.dataset.row)); });
document.addEventListener('input', ev => { if (ev.target.matches('[data-headfind]')) { $('input[type=hidden]', ev.target.closest('[data-heads]')).value = ''; headList(ev.target); } });
document.addEventListener('focusin', ev => { if (ev.target.matches('[data-headfind]') && !ev.target.value) headList(ev.target); });
document.addEventListener('change', ev => { const e = ev.target.closest('[data-change]'); if (e) run(e.dataset.change, e.dataset.arg, e); });
document.addEventListener('dragover', ev => { ev.preventDefault(); $('.drop')?.classList.toggle('over', !!ev.target.closest('.drop')); });
document.addEventListener('drop', ev => { ev.preventDefault(); $('.drop')?.classList.remove('over'); const f = ev.dataTransfer.files[0], h = SCREENS[S.screen].dropped; if (f && h && S.y) guard(() => sendFile(f, h)); });
document.addEventListener('keydown', ev => {
  const k = ev.key, c = ev.ctrlKey || ev.metaKey, sc = SCREENS[S.screen];
  if (!S.state?.user) return;
  if (k === 'Escape') { if ($('.pal,.scrim')) { shut(); if (S.find) { S.find = ''; applyFind(); } } else if ($('.fullv')) unfull(); else if (S.whole) { S.whole = false; draw(); } else if (S.side) { S.side = false; draw(); } return; }
  if (c && ['+', '=', '-', '0'].includes(k)) { ev.preventDefault(); return setZoom(k === '=' ? '+' : k); }
  if (k === 'F1') { ev.preventDefault(); return keysHelp(); }
  if (c && k.toLowerCase() === 'k') { ev.preventDefault(); return palette(); }
  if ($('.scrim')) return;
  if (c && k.toLowerCase() === 'f') { ev.preventDefault(); return find(); }
  if (ev.altKey && k === 'Enter') { ev.preventDefault(); if ($('.fullv')) return unfull(); const p = $('.work .fp'); if (p) return full(p); S.whole = !S.whole; return draw(); }
  if (ev.altKey && (k === 'ArrowUp' || k === 'ArrowDown')) { ev.preventDefault(); const all = screens(), i = all.indexOf(S.screen) + (k === 'ArrowDown' ? 1 : -1); return all[i] && go(all[i]); }
  if (c && k === 'Enter') { const b = $('.cmd .btn.pri:not([disabled])'); if (b) { ev.preventDefault(); b.click(); } return; }
  if (ev.target.closest('input,select,textarea') && !ev.target.closest('.findbar')) return;
  if (ev.target.matches('.ri') && (k === 'Enter' || k === ' ')) { ev.preventDefault(); return go(ev.target.dataset.go); }
  if (ev.target.matches('tr[data-go],tr[data-act]') && (k === 'Enter' || k === ' ')) { ev.preventDefault(); return ev.target.click(); }
  const rows = rowsNow(), at = rows.findIndex(r => r.dataset.row === S.sel[S.screen]);
  if (k === 'ArrowDown' || k === 'ArrowUp') {
    if (!rows.length) return;
    ev.preventDefault();
    const to = c ? (k === 'ArrowDown' ? rows.length - 1 : 0) : Math.max(0, Math.min(rows.length - 1, at + (k === 'ArrowDown' ? 1 : -1)));
    return selectRow(rows[to], ev.shiftKey);
  }
  if (ev.target.closest('button,summary,input')) return;
  if (at < 0) return;
  if (k === ' ') { ev.preventDefault(); const r = rows[at].dataset.row; S.tick.has(r) ? S.tick.delete(r) : S.tick.add(r); return selectRow(rows[at]); }
  if (k === 'Enter' && !sc.open && $('.drawer')) { ev.preventDefault(); S.side = true; return draw(); }
  if (k === 'Enter' && sc.open) { ev.preventDefault(); return guard(async () => sc.open(rows[at].dataset.row)); }
  if (k === 'F2' && sc.edit) { ev.preventDefault(); return guard(async () => sc.edit(rows[at].dataset.row)); }
});
function keepLook() { try { localStorage.setItem('look', JSON.stringify({ a: document.documentElement.dataset.accent, t: document.documentElement.dataset.theme || 'light' })); } catch { /* the choice lasts until the window closes */ } }
try { const l = JSON.parse(localStorage.getItem('look')); if (l) { document.documentElement.dataset.accent = l.a; document.documentElement.dataset.theme = l.t; } } catch { /* first use */ }
window.addEventListener('DOMContentLoaded', () => { const h = location.hash.slice(1); if (SCREENS[h]) S.screen = h; guard(refresh); });
