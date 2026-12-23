// Walks the reference library in a real browser: search, quote beside a note, recall for another year, the reviewer's list.
//   node tests/e2e/library.mjs <address> <folder for pictures>
// The program must be new (an empty data folder).
import { open, wait } from './chrome.mjs';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

const [address, folder] = process.argv.slice(2);
const out = resolve(folder);
mkdirSync(join(out, 'files'), { recursive: true });
const p = await open(address, { downloads: join(out, 'files') });
const stages = [];
const { js, click, type, key, until } = p;
const shot = async (name, text) => { await js("document.querySelectorAll('.toast').forEach(x=>x.remove())"); const file = `${String(stages.length + 1).padStart(2, '0')}-${name}.png`; await p.shot(join(out, file)); stages.push({ file, text }); };
const is = async (code, want, what) => { const got = await js(code); if (JSON.stringify(got) !== JSON.stringify(want)) throw new Error(`${what}: wanted ${JSON.stringify(want)}, got ${JSON.stringify(got)}`); };
const said = text => until(`[...document.querySelectorAll('.toast')].some(t => t.textContent.includes(${JSON.stringify(text)}))`, `message "${text}"`);
const fresh = () => until('LIB.all && !busy');
const goTo = async r => { await click(`.rail [data-go=${r}]`); await until(`S.screen==='${r}'`); await fresh(); };
const tab = t => click('.strip button', t);
const signIn = async who => { await type('[name=p]', who[0]); await type('[name=pp]', who[1]); await click('.gate-in .btn.pri'); await until('S.state.user'); };
const signOut = async () => { await click('.top [data-act=who]'); await click('.dlg .btn.pri'); await until("document.querySelector('.gate-in')"); };
const MAKER = ['Asha Rao', 'prepare-2026'], CHECKER = ['Vikram Shah', 'review-2026x'];

try {
  await until("document.querySelector('.gate-in')");
  for (const [n, v] of [['p', MAKER[0]], ['pp', MAKER[1]], ['r', CHECKER[0]], ['rp', CHECKER[1]]]) await type(`[name=${n}]`, v);
  await click('.btn.pri'); await said('Both people are saved');
  await signIn(MAKER);
  await js("(async()=>{await library();go('L1')})()"); await fresh();
  await is('LIB.all.length', 232, 'the whole library');
  await type('[data-lib]', 'ageing receivables'); await until("document.querySelectorAll('#liblist tr[data-row]').length<12"); await shot('library', 'The reference library. Search by any word; the official text is one click away.');
  await until("document.querySelector('.cmd .btn.pri').disabled", 'nothing can be quoted without a client year');
  await js(`(async()=>{const y=(await api('do/sample',{})).year;await api('do/tb_accept',{year:y});await openYear(y,'M1');await act('confirm_agreed');
    for(const l of S.y.ledgers.filter(l=>!l.code))await act('confirm',{ids:[l.id],code:l.proposal.code});S.tab.N1='notes';go('N1')})()`);
  await js("(S.sel.N1=String(S.y.pack.notes.find(n=>n.title==='Trade receivables').note),draw(),document.querySelector('.quotes').scrollIntoView({block:'center'}))");
  await shot('note', 'Beside each note the preparer can quote a provision. It is not printed with the note.');
  await click('.quotes .tb', 'Quote a provision'); await click('.dlg [data-e]', 'Trade receivables: ageing'); await type('.dlg [name=remark]', 'Ageing taken from the debtors ledger of 31 March'); await shot('quote', 'The library proposes provisions for this note. The preparer reads, chooses and may add a remark.');
  await click('.dlg .btn.pri'); await said('Quoted'); await is('S.y.study.quotes.length', 1, 'one quote');
  await js("document.querySelector('.quotes').scrollIntoView({block:'center'})"); await shot('quoted', 'The quote stands beside the note.');
  await click('.quotes .tb', 'Read'); await until("document.querySelector('.dlg .lib')"); await key('Escape');
  await goTo('L1'); await type('[data-lib]', 'inventories'); await click('.cmd .btn.pri', 'Quote beside'); await is("document.querySelector('.dlg [name=note]').value", 'Inventories', 'the note that fits is chosen'); await click('.dlg .btn.pri'); await said('Quoted');
  // The next year of the same client: the memory agent recalls.
  await js(`(async()=>{const c=S.y.client.id,heads=Object.fromEntries(S.y.ledgers.map(l=>[l.name,l.code]));const rows=S.y.ledgers.map(l=>[l.name,l.cy,l.py]);
    const y=(await api('do/year_new',{client:c,year_end:2025,unit:'lakh'})).year;const q=t=>'"'+t.replaceAll('"','""')+'"';
    const csv='Ledger,Closing,Last year\\n'+rows.map(r=>q(r[0])+','+(r[1]/100).toFixed(2)+','+(r[2]/100).toFixed(2)).join('\\n');
    await api('do/tb_file',{year:y,name:'tb.csv',data:btoa(unescape(encodeURIComponent(csv)))});await api('do/tb_accept',{year:y});await openYear(y,'M1');
    for(const l of S.y.ledgers.filter(l=>!l.code))await act('confirm',{ids:[l.id],code:heads[l.name]});S.tab.N1='notes';S.sel.N1=String(S.y.pack.notes.find(n=>n.title==='Trade receivables').note);go('N1')})()`);
  await until("document.querySelector('.recall')"); await js("document.querySelector('.quotes').scrollIntoView({block:'center'})"); await shot('recalled', 'The memory agent recalls what was quoted before for the same disclosure. A person decides.');
  await click('.recall .tb', 'Quote it'); await said('Quoted'); await is("!!document.querySelector('.recall')", false, 'a quoted entry is not recalled again');
  await js("(S.sel.N1=String(S.y.pack.notes.find(n=>n.title==='Inventories').note),draw())"); await click('.recall .tb', 'Not here'); await said('Put aside'); await is("!!document.querySelector('.recall')", false, 'an entry put aside does not come back');
  await goTo('G1'); await until("document.querySelector('.work').textContent.includes('Recall provisions')");
  await signOut(); await signIn(CHECKER); await js("openYear(S.state.years.find(y=>y.year_end===2026).id,'G2')"); await until("S.screen==='G2'"); await tab('Provisions quoted'); await shot('reviewer', 'The reviewer sees every quote with its note, remark and person, and can save them as a working paper.');
  await is("document.querySelectorAll('.work tbody tr').length", 2, 'both quotes'); await click('.work .tb', 'Read'); await key('Escape'); await click('.cmd .btn', 'Save as a Word'); await said('_Provisions_FY2025-26_V1');
  await goTo('N1'); await is("!!document.querySelector('[data-act=unquote],[data-act=quote]')", false, 'the reviewer cannot change a quote');
  for (const width of [900, 1100, 1440]) for (const r of ['L1', 'G2']) {
    await p.send('Emulation.setDeviceMetricsOverride', { width, height: 900, deviceScaleFactor: 1, mobile: false });
    await js(`go('${r}')`); await fresh(); const over = await js("[...document.querySelectorAll('.grid,.pagebody,.cmd')].filter(e=>e.offsetParent&&e.scrollWidth>e.clientWidth+1).map(e=>e.className+' '+(e.scrollWidth-e.clientWidth))");
    if (over.length) throw new Error(`${r} at ${width} px runs over: ${over}`);
  }
  const bad = p.problems.filter(x => !/status of (400|401|403)/.test(x));
  if (bad.length) throw new Error('Browser errors: ' + bad.join('\n'));
  writeFileSync(join(out, 'stages.json'), JSON.stringify(stages, null, 1));
  console.log(`Passed. ${stages.length} pictures in ${out}`);
} catch (e) {
  await p.shot(join(out, 'failed.png'));
  console.error('FAILED after picture', stages.length, '\n' + e.message, p.problems); process.exitCode = 1;
} finally { await p.close(); }
