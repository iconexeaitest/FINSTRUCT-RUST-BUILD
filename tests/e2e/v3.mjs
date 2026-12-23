// Walks what version 3 added, with the user's own files, and takes a picture of each stage.
//   node tests/e2e/v3.mjs <address> <folder for pictures>
// The program must be new (an empty data folder).
import { open, wait } from './chrome.mjs';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join, resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const [address, folder] = process.argv.slice(2);
const out = resolve(folder), files = join(dirname(fileURLToPath(import.meta.url)), '..', 'files', 'users');
mkdirSync(join(out, 'files'), { recursive: true });
const p = await open(address, { downloads: join(out, 'files') });
const { js, click, type, until } = p;
const stages = [];
// A name in a table, or in a box of a table, is never cut.
const CUT = "[...document.querySelectorAll('td:not(.num),td input:not(.num)')].filter(e=>e.offsetParent&&!e.closest('.before')&&e.scrollWidth>e.clientWidth+1&&!e.querySelector('input,select,button')).map(e=>(e.value||e.textContent).trim()).filter(Boolean).slice(0,5)";
const shot = async (name, text) => {
  const file = `${String(stages.length + 1).padStart(2, '0')}-${name}.png`;
  await js("document.querySelectorAll('.toast').forEach(t=>t.remove())"); await p.shot(join(out, file));
  // Nothing may be wider than the window, at any of the four widths.
  const wide = [], cut = new Set();
  for (const w of [900, 1100, 1280, 1440]) { await p.send('Emulation.setDeviceMetricsOverride', { width: w, height: 900, deviceScaleFactor: +process.env.SCALE || 1, mobile: false }); await wait(40); if (await js('document.documentElement.scrollWidth>innerWidth+1')) wide.push(w); for (const t of await js(CUT)) cut.add(`${w} ${t}`); if (w === 900 && process.env.NARROW) await p.shot(join(out, file.replace('.png', '-900.png'))); }
  if (wide.length) throw new Error(`${name} is wider than the window at ${wide}`);
  if (cut.size) { console.log(`${name}: cut ${[...cut].slice(0, 6).join(' | ')}`); process.exitCode = 1; }
  stages.push({ file, text });
};
const is = async (code, want, what) => { const got = await js(code); if (JSON.stringify(got) !== JSON.stringify(want)) throw new Error(`${what}: wanted ${JSON.stringify(want)}, got ${JSON.stringify(got)}`); };
const said = text => until(`[...document.querySelectorAll('.toast')].some(t => t.textContent.includes(${JSON.stringify(text)}))`, `message "${text}"`);
const goTo = async r => { await click(`.rail [data-go=${r}]`); await until(`S.screen==='${r}'`); };
const tab = t => click('.strip button', t);
const more = async t => { await click('.cmd details summary, .cmd [data-act=more], .cmd .more>button'); await click('.cmd .btn, .menu .btn, .more .btn', t); };
const signIn = async (name, pass) => { await type('[name=p]', name); await type('[name=pp]', pass); await click('.gate-in .btn.pri'); await until('S.state.user'); };
const signOut = async () => { await click('.top [data-act=who]'); await click('.dlg .btn.pri'); await until("document.querySelector('.gate-in')"); };
const ok = () => click('.dlg .btn.pri');
const total = key => `S.y.pack.bs.lines.find(l=>l.key==='${key}').cy`;
const MAKER = ['Asha Rao', 'prepare-2026'], CHECKER = ['Vikram Shah', 'review-2026x'];
const as = async who => { const at = await js('S.y?.id'); await signOut(); await signIn(...who); if (at) { await js(`openYear(${at}, 'C2')`); await p.idle(); } };

try {
  await until("document.querySelector('.gate-in')");
  for (const [n, v] of [['p', MAKER[0]], ['pp', MAKER[1]], ['r', CHECKER[0]], ['rp', CHECKER[1]]]) await type(`[name=${n}]`, v);
  await click('.btn.pri'); await said('Both people are saved');
  await signIn(...MAKER);

  // The client, its folder and the question about ratios.
  await click('.btn.pri', 'New client');
  await type('[name=name]', 'Deccan Precision Limited');
  await type('[name=folder]', join(out, 'client'));
  await js("document.querySelector('[name=print_ratios]').scrollIntoView({block:'center'})");
  await shot('client', 'The client master asks whether to print the ratios, and where the client\'s folder is.');
  await click('.btn.pri', 'Add client'); await until("S.screen==='C2'");

  // The user's workbook as it is.
  await p.file(join(files, 'Deccan_Precision_IndAS_TB_and_FS_FY25-26.xlsx'), () => click('.cmd .btn.pri'));
  await until('S.y.pending');
  await shot('trial-balance', 'The trial balance from the user\'s own workbook, read without any change to the file.');
  await click('.cmd .btn', 'Match the columns'); await until("document.querySelector('.match')");
  await shot('match-columns', 'Which column holds what. The suggestion can be corrected, and is remembered for this client.');
  await click('.cmd .btn.pri', 'Read it this way'); await until("S.y.pending && !document.querySelector('.match')");
  await click('.cmd .btn.pri', 'Accept'); await until("S.screen==='M1'");
  await is('S.y.ledgers.length', 91, 'ledgers');
  await shot('mapping', 'The heads the agents propose. A person confirms them.');
  await js(`(async()=>{for(const l of S.y.ledgers.filter(l=>!l.code)){await api('do/confirm',{year:S.y.id,ids:[l.id],code:l.proposal.code||'IA_PL041'})}await refresh()})()`);
  await until('S.y.ledgers.every(l=>l.code)');

  // This file holds closing balances only, so W1 asks for the opening balances and the transactions.
  await goTo('W1'); await is('S.y.wtb_lacks.join()', 'true,true', 'the file has no openings'); await shot('working-tb-ask', 'The file holds no opening balances and no transactions, and W1 says so.');
  await is("document.querySelector('.msg .btn').disabled", true, 'nothing is filled in without last year');

  // A working, its entry, and the reviewer.
  await goTo('W2'); await shot('workings-empty', 'No working is open yet.');
  await click('.cmd .btn.pri', 'Open a working'); await type('.dlg [name=spec]', 'fa'); await ok(); await until('S.y.work.list.length===1');
  await click('.cmd [data-more], .cmd summary, .cmd .btn', 'More').catch(() => {});
  await p.file(join(files, 'asset register.xlsx'), async () => { await js("document.querySelector('.dlg')||SCREENS.W2.on.register()"); await ok(); });
  await until("document.querySelector('.dlg')&&document.body.innerText.includes('tax blocks')"); await js('shut()');
  await shot('assets', 'Fixed assets and depreciation, read from the asset register.');
  await click('tr[data-row]', 'Depreciation for income tax'); await shot('tax-depreciation', 'Depreciation for income tax, block by block.');

  // An own type of adjustment.
  await tab('Own types'); await click('.cmd .btn.pri', 'Make a type');
  await type('.dlg [name=name]', 'Warranty provision'); await type('.dlg [name=what]', 'A share of sales kept for repairs'); await type('.dlg [name=narration]', 'Provision for warranty');
  await shot('own-type', 'The office builds its own type of adjustment: what is asked, the formula and the entry.');
  await ok(); await said('Sent to the reviewer');
  await as(CHECKER); await goTo('W2'); await tab('Own types'); await shot('own-type-review', 'The reviewer approves it before the first use.');
  await click('.work .btn', 'Approve'); await said('Approved');
  await as(MAKER); await goTo('W2'); await tab('Workings');
  await click('.cmd .btn', 'Open a working'); await js("{const s=document.querySelector('.dlg [name=spec]');s.value=[...s.options].find(o=>o.text.startsWith('Warranty')).value}"); await ok();
  await until("S.y.work.list.some(w=>w.spec.name==='Warranty provision')");
  await click('.wk input, .asks input');
  await js(`(async()=>{const w=current();setCell('/base','10,00,000');setCell('/rate','2');setCell('/expense','Warranty cost|IA_PL034');setCell('/provision','Provision for warranty|IA_EL049');draw()})()`);
  await click('.cmd .btn.pri', 'Save and work out'); await said('Saved');
  await shot('own-working', 'The new page at work. It shows the books, the entry and the balance after it.');
  await click('.cmd .btn.pri', 'Draft the entry'); await ok(); await said('drafted');
  await goTo('M2'); await js('selectRow(document.querySelector(".work tr[data-row]"))'); await shot('entries', 'The entry waits for the reviewer, with its working behind it.');
  await as(CHECKER); await goTo('M2'); await js('selectRow(document.querySelector(".work tr[data-row]"))'); await click('.cmd .btn.pri', 'Post'); await js("document.querySelector('.dlg .btn.pri')&&0"); await p.idle();
  if (await js("!!document.querySelector('.dlg .btn.pri')")) await ok();
  await until("S.y.entries[0].status==='posted'");
  await as(MAKER);

  // Policies, statements in both units, ratios.
  await goTo('N2'); await shot('policies', 'Accounting policies, offered only where the client has the balance.');
  for (const [r, n, t] of [['F1', 'balance-sheet', 'The balance sheet in lakh.'], ['F2', 'profit', 'The statement of profit and loss.']]) { await goTo(r); await shot(n, t); }
  await click('.cmd .btn', 'Show in full rupees'); await shot('profit-rupees', 'The same statement in full rupees.');
  await goTo('F5'); await shot('ratios', 'The ratios are always worked out. The client decides whether they are printed.');
  await goTo('O1'); await shot('files', 'Every file of the year, in Excel, Word and PDF.');
  await goTo('C3'); await shot('branches', 'Branches: combine, branch-wise, or both.');

  // The next year.
  await goTo('C1'); await click('.cmd .btn', 'Start 2026-27').catch(() => click('.cmd .btn', 'Start')); await shot('next-year-ask', 'What goes over into the next year.'); await ok();
  await until("S.y.year_end===2027"); await shot('next-year', 'The next year is open with last year\'s figures and heads.');
  await tab('Last year'); await shot('last-year', 'Last year\'s figures, from the year before.');

  // The sample company: a trial balance in the office's own pattern, with an adjustment.
  await js("(async()=>{const y=(await api('do/sample',{})).year;await api('do/tb_accept',{year:y});await openYear(y,'M1');await act('confirm_agreed');for(const l of S.y.ledgers.filter(l=>!l.code)){await api('do/confirm',{year:S.y.id,ids:[l.id],code:l.proposal.code||'IA_PL041'})}const at=n=>{const l=S.y.ledgers.find(l=>l.name===n);return{name:n,code:l.code||l.proposal.code}};await act('entry_save',{narration:'Bonus not provided for in the books',kind:'books',lines:[{...at('Salaries wages and bonus'),cy:25000000},{...at('Salaries and bonus payable'),cy:-25000000}]});await refresh()})()");
  await until("S.y.mapped!==false&&S.y.entries.length===1&&S.y.ledgers.every(l=>l.code)");
  await goTo('W1'); await is('S.y.wtb_lacks.join()', 'false,false', 'openings and transactions'); await is("[document.querySelectorAll('.fitnote .ok').length,document.querySelectorAll('.fitnote .bad').length].join()", '6,0', 'every control agrees');
  await shot('working-tb', 'The working trial balance: opening, debit, credit, closing in the books, adjustments and final closing.');
  await js("document.querySelector('[data-full-btn]').click()"); await shot('working-tb-full', 'Full view adds the columns that the mapping fills.'); await p.key('Escape');

  // A client with books at two places. One transfer is still on its way.
  await goTo('H1'); await click('.btn.pri', 'New client'); await type('[name=name]', 'Two Places Private Limited'); await type('[name=folder]', join(out, 'client-2'));
  await click('.btn.pri', 'Add client'); await until("S.screen==='C2'&&S.y.client.name.startsWith('Two')"); await goTo('C3');
  const place = async (name, state, rows) => {
    const f = join(out, 'files', name + '.csv'); writeFileSync(f, 'Ledger,Closing\n' + rows);
    await click('.cmd .btn', 'Add a branch'); await type('.dlg [name=branch]', name); await type('.dlg [name=state]', state); await p.file(f, ok);
  };
  await place('Pune', 'Maharashtra', 'Cash,100\nHead office account,-90\n').catch(() => {});
  await until("document.querySelector('.toast')||document.querySelector('.match')", 'a branch that does not tally is refused'); await is('S.y.branches.list.length', 0, 'nothing is kept');
  await js("S.file=null;document.querySelector('.scrim')&&shut();draw()");
  await place('Chennai', 'Tamil Nadu', 'Cash in hand,500000\nPune branch account,300000\nEquity share capital,-700000\nSales,-400000\nStock transfer out to Pune,-100000\nOffice rent,400000\n');
  await until('S.y.branches.list.length===1');
  await place('Pune', 'Maharashtra', 'Cash in hand,130000\nHead office account,-280000\nSales,-250000\nStock transfer in from Chennai,100000\nOffice rent,300000\n');
  await until('S.y.branches.list.length===2');
  await click('.bar label', 'Both'); await until("S.y.branches.mode==='both'"); await shot('branch-list', 'Each branch has its own trial balance, and each must tally.');
  await tab('Between'); await click('.cmd .btn', 'Pair all'); await said('Paired'); await shot('branch-pairs', 'Accounts between branches are paired. What does not agree is listed, never written off.');
  await click('.work .btn', 'Explain'); await type('.dlg [name=reason]', 'Cash sent on 31 March, received on 2 April'); await ok();
  await click('.cmd .btn.pri', 'Add them together'); await until("S.screen==='C2'"); await click('.cmd .btn.pri', 'Accept'); await until('!S.y.pending');
  await js(`(async()=>{const c={'Cash in hand':'IA_AS046','Equity share capital':'IA_EL001','Sales':'IA_PL001','Office rent':'IA_PL028'};for(const l of S.y.ledgers)await api('do/confirm',{year:S.y.id,ids:[l.id],code:c[l.name]||l.proposal.code||'IA_AS057'});await refresh()})()`);
  await goTo('C3'); await tab('Side by side'); await shot('branch-sides', 'A column for each branch, what is taken out, and the total.');
  await as(CHECKER); await goTo('S1'); await tab('Tolerance'); await shot('tolerance', 'The reviewer sets how far a trial balance may be out.');
  await tab('Office'); await shot('saving', 'Whether each file asks where to be saved.');
  writeFileSync(join(out, 'stages.json'), JSON.stringify(stages, null, 1));
  const bad = p.problems.filter(x => !/status of (400|401|403)/.test(x));
  if (bad.length) throw new Error('The page reported: ' + bad.join('\n'));
  console.log(`${stages.length} stages, no error on the page`);
} catch (e) { await p.shot(join(out, 'stopped.png')); console.error(stages.length, e.message, p.problems.slice(0, 5)); process.exitCode = 1; } finally { await p.close(); }
