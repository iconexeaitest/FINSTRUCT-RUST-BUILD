// Takes one client of each format outside Ind AS through the screens in a real browser.
//   node tests/e2e/formats.mjs <address> <folder for pictures>
// DATA_TO=<folder> keeps the data there from the first screen, and moves it to a second folder at the end.
// The program must be new (an empty data folder).
import { open, wait } from './chrome.mjs';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const [address, folder] = process.argv.slice(2);
const out = resolve(folder), data = fileURLToPath(new URL('../data/formats/', import.meta.url));
mkdirSync(out, { recursive: true });
const p = await open(address), stages = [];
const { js, click, type, until } = p;
const shot = async (name, text) => { const file = `${String(stages.length + 1).padStart(2, '0')}-${name}.png`; await p.shot(join(out, file)); stages.push({ file, text }); };
const is = async (code, want, what) => { const got = await js(code); if (JSON.stringify(got) !== JSON.stringify(want)) throw new Error(`${what}: wanted ${JSON.stringify(want)}, got ${JSON.stringify(got)}`); };
const goTo = async r => { await click(`.rail [data-go=${r}]`); await until(`S.screen==='${r}'`); };
const WIDTHS = [900, 1100, 1280, 1440];
// Nothing may run past its panel, and no name may be cut.
const fits = async what => {
  for (const width of WIDTHS) {
    await p.send('Emulation.setDeviceMetricsOverride', { width, height: 900, deviceScaleFactor: 1, mobile: false });
    await wait(40);
    const bad = await js("(()=>{const w=document.querySelector('.work');const over=[...w.querySelectorAll('.grid,.pagebody')].filter(e=>e.offsetParent&&e.scrollWidth>e.clientWidth+1).map(e=>'runs over by '+(e.scrollWidth-e.clientWidth));const cut=[...w.querySelectorAll('td:first-child,td:nth-child(2),h1,h3')].filter(e=>e.offsetParent&&e.scrollWidth>e.clientWidth+1&&getComputedStyle(e).overflow==='hidden').map(e=>'cut: '+e.textContent.slice(0,60));return [...over,...cut]})()");
    if (bad.length) throw new Error(`${what} at ${width} px: ${bad.slice(0, 4).join('; ')}`);
  }
};
const ALL = [
  ['llp', 'Nilgiri Advisory LLP', 'LLP', '', 'LLP format', 72], ['div1', 'Kaveri Fabricators Private Limited', 'COMPANY', 'I', 'Schedule III, Division I', 80],
  ['prop', 'Anand Medicals', 'PROPRIETORSHIP', '', 'Non-corporate format, proprietor', 58], ['part', 'Gupta Traders', 'PARTNERSHIP', '', 'Non-corporate format, partnership firm', 73],
  ['aop', 'Lakeview Residents Association', 'AOP_BOI', '', 'Non-corporate format, association of persons', 56], ['npo', 'Vidya Education Trust', 'TRUST', '', 'Not-for-profit format', 65],
];

try {
  await until("document.querySelector('.gate-in')");
  for (const [n, v] of [['p', 'Asha Rao'], ['pp', 'prepare-2026'], ['r', 'Vikram Shah'], ['rp', 'review-2026x']]) await type(`[name=${n}]`, v);
  const to = process.env.DATA_TO;
  if (to) await type('[name=folder]', to);
  await shot('first-start', 'The first start: the two people, and the folder for the data.');
  await click('.btn.pri'); await until('!S.state.setup');
  await type('[name=p]', 'Asha Rao'); await type('[name=pp]', 'prepare-2026'); await click('.gate-in .btn.pri'); await until('S.state.user');
  for (const [id, name, entity, division, format, n] of ALL) {
    await goTo('H1'); await click('.btn.pri', 'New client');
    await type('[name=name]', name); await type('[name=entity]', entity); if (division) await type('[name=division]', division);
    await type('[name=year_end]', '2026'); await fits(`${id} C1`);
    if (id === 'llp') await shot('client', 'The entity type decides the format. An LLP gets the LLP format.');
    await click('.btn.pri', 'Add client'); await until("S.screen==='C2'"); await is('S.y.format_name', format, 'the format of the year');
    await p.file(join(data, `${id}_two_years.csv`), () => click('.cmd .btn.pri')); await until('S.y.pending');
    await click('.btn.pri', 'Accept'); await until("S.screen==='M1'"); await is('S.y.ledgers.length', n, 'ledgers'); await fits(`${id} M1`); await wait(3600);
    await shot(`${id}-mapping`, `${format}: heads proposed from the format's own list.`);
    // The file carries the answer for each ledger, so the ones held are confirmed with it.
    await js("(async()=>{const old=refresh;for(const l of S.y.ledgers.filter(l=>!l.code))await api('do/confirm',{year:S.y.id,ids:[l.id],code:(l.proposal.votes.find(v=>v.agent==='F')||{}).code||l.proposal.code});await refresh()})()");
    await until('S.y.pack', 'the statements open');
    await is("S.y.gates.filter(g=>!g.ok).map(g=>g.label).filter(l=>!['Notes and facts','Balances on the wrong side'].includes(l))", [], `${id}: open checks`);
    await is("!!document.querySelector('.rail [data-go=F4]')", false, 'no separate changes in equity');
    // Opening, transactions, adjustments and closing stand on the screen, and every control agrees.
    await goTo('W1'); await fits(`${id} W1`); await is("[document.querySelectorAll('.fitnote .ok').length,document.querySelectorAll('.fitnote .bad').length]", [6, 0], 'controls of the working trial balance');
    for (const [r, what] of [['F1', 'Balance sheet'], ['F2', id === 'aop' || id === 'npo' ? 'Income and expenditure' : 'Profit and loss'], ['F3', 'Cash flow']]) {
      await goTo(r); await until(`document.querySelector('.head h1').textContent===${JSON.stringify(what)}`); await fits(`${id} ${r}`); await shot(`${id}-${r}`, `${format}: ${what.toLowerCase()}.`);
    }
    await goTo('N1'); await fits(`${id} N1 facts`); await click('.strip button', 'Notes'); await fits(`${id} N1`);
    await js("selectRow([...document.querySelectorAll('.work tr[data-row]')][3])"); await shot(`${id}-notes`, `${format}: the notes.`);
    await click('.strip button', 'Placeholders'); await fits(`${id} N1 placeholders`);
    for (const t of ['partners', 'receipts']) {
      const note = await js(`(S.y.pack.notes.find(n=>(n.tables||[]).some(t=>t.id==='${t}'))||{}).note??null`);
      if (note !== null) { await js(`(S.sel.N1='${note}',draw())`); await fits(`${id} ${t}`); await shot(`${id}-${t}`, `${format}: ${t === 'partners' ? 'each partner\'s account' : 'receipts and payments from the cash book'}.`); }
    }
    if (id === 'llp') {
      await goTo('F3'); await click('.cmd .btn', 'Leave it out'); await type('.dlg [name=reason]', 'A small LLP is free from this statement'); await click('.dlg .btn.pri');
      await until("document.body.innerText.includes('is left out')"); await shot('cash-flow-left-out', 'A cash flow statement left out, with the reason.'); await click('.btn', 'Prepare it after all'); await until('S.y.pack.cfs.lines.length');
    }
    await goTo('G2'); await fits(`${id} G2`);
    await js("fetch('/api/out/'+S.y.id+'/statements/xlsx').then(r=>{if(!r.ok)throw new Error('no Excel')})");
  }
  await goTo('H1'); await fits('H1'); await shot('home', 'The home dashboard with every category at work.');
  if (to) {
    await is('S.state.office.data', to, 'the folder chosen at the first start');
    await js("api('logout',{}).then(()=>{S.y=null;return refresh()})"); await until('!S.state.user');
    await type('[name=p]', 'Vikram Shah'); await type('[name=pp]', 'review-2026x'); await click('.gate-in .btn.pri'); await until('S.state.user');
    await goTo('S1'); await click('.strip button', 'Office and security'); await click('[data-act=move]');
    await type('.dlg [name=folder]', to + ' 2'); await shot('move-data', 'The reviewer moves the data to another folder.');
    await click('.dlg .btn.pri', 'Move the data'); await until(`S.state.office.data===${JSON.stringify(to + ' 2')}`);
    await is('[S.state.clients.length,S.state.audit_ok]', [6, true], 'everything is in the new folder');
  }
  if (p.problems.length) throw new Error('Browser errors: ' + p.problems.join('\n'));
  writeFileSync(join(out, 'stages.json'), JSON.stringify(stages, null, 1));
  console.log(`Passed. ${stages.length} pictures in ${out}`);
} catch (e) {
  await p.shot(join(out, 'failed.png')); console.error('FAILED after picture', stages.length, '\n' + e.message, p.problems); process.exitCode = 1;
} finally { await p.close(); }
