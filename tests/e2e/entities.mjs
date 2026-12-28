// Ten kinds of client, each from its trial balance to signed statements, reports and files, through the screens.
//   node tests/e2e/entities.mjs <address> <folder for pictures> [case]
// The program must be new (an empty data folder) or hold only other cases of this walk. The trial balances, the answer
// key and the assumed dates come from tests/files/v4. SCALE=2 gives sharp pictures. Every comparison goes to
// results.json in the folder of its case: a wrong figure is written down and the walk goes on.
import { open, wait } from './chrome.mjs';
import { methods, REASONS, WORDS } from './entities_words.mjs';
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync, readdirSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const [address, folder, only] = process.argv.slice(2);
const here = dirname(fileURLToPath(import.meta.url)), data = join(here, '../files/v4');
const KEYS = JSON.parse(readFileSync(join(data, 'key.json'))), DATES = JSON.parse(readFileSync(join(data, 'dates.json')));
const MAKER = ['Asha Rao', 'prepare-2026'], CHECKER = ['Vikram Shah', 'review-2026x'];
// These clients leave the cash flow statement out, with the reason here. The others print it.
const NO_CASH_FLOW = { company_small: 'A small company need not give a cash flow statement, section 2(40)', partnership: 'AS 3 does not bind a firm of this size', proprietorship: 'AS 3 does not bind this proprietor', npo: 'The society gives a receipts and payments account', aop: 'The association gives a receipts and payments account' };
// Only here the reviewer allows blank placeholders. In every other case each one is filled.
const BLANKS = {};
const FIRM = { firm: 'Sample & Associates', firm_no: '000000S', place: 'Bengaluru', signer: 'A. Partner', member_no: '000000' };
// How fast each class of assets wears, against plant.
const PACE = "(h=>/building/i.test(h)?0.4:/vehicle/i.test(h)?1.3:/computer/i.test(h)?1.7:/furniture/i.test(h)?1.25:1)";
const rupees = v => `${v < 0 ? '-' : ''}${Math.floor(Math.abs(v) / 100)}.${String(Math.abs(v) % 100).padStart(2, '0')}`;

for (const name of only ? [only] : Object.keys(KEYS)) await one(name);

async function one(name) {
  const c = KEYS[name], dates = DATES[name], out = join(resolve(folder), name), files = join(out, 'files');
  const company = ['COMPANY', 'SECTION8'].includes(c.entity), indas = c.division === 'II', cashBook = ['TRUST', 'NPO', 'AOP_BOI'].includes(c.entity);
  mkdirSync(files, { recursive: true });
  const p = await open(address, { downloads: files }), { js, click, type, until } = p;
  const results = [], started = Date.now();
  let pictures = 0;
  const check = (stage, expected, found) => { const ok = JSON.stringify(expected) === JSON.stringify(found); results.push({ case: name, stage, expected, found, ok }); if (!ok) console.log(`  ${name}: ${stage}: expected ${JSON.stringify(expected)}, found ${JSON.stringify(found)}`); return ok; };
  const is = async (stage, expected, code) => check(stage, expected, await js(code));
  const shot = async what => { await js("document.querySelectorAll('.toast').forEach(x=>x.remove())"); await p.shot(join(out, `${String(++pictures).padStart(2, '0')}-${what}.png`)); };
  const said = text => until(`[...document.querySelectorAll('.toast')].some(t => t.textContent.includes(${JSON.stringify(text)}))`, `message "${text}"`);
  const quiet = () => js("document.querySelectorAll('.toast').forEach(x=>x.remove())");
  const to = async s => { await p.idle(); await wait(80); await click(`.rail [data-go=${s}]`); await until(`S.screen==='${s}' && !busy`); };
  const report = async s => { await to(s); await until('S.rep?.of===S.y && !busy'); };
  const tab = async t => { await click('.strip button', t); await until('!busy'); };
  const under = async t => { await click('.cmd .more summary'); await click('.cmd .btn', t); };
  const ok = () => click('.dlg .btn.pri');
  const signIn = async who => { await until("document.querySelector('.gate-in')"); await type('[name=p]', who[0]); await type('[name=pp]', who[1]); await click('.gate-in .btn.pri'); await until('S.state?.user'); };
  const change = async (who, screen) => { await click('.top [data-act=who]'); await ok(); await signIn(who); if (screen) { await js(`openYear(S.state.years.find(y=>y.id===${year}).id,'${screen}')`); await until(`S.screen==='${screen}' && !busy`); } };
  const refused = (action, body) => js(`api('do/${action}',${JSON.stringify(body)}).then(()=>'It was accepted',e=>e.message)`);
  let year;

  try {
    await until("document.querySelector('.gate-in')");
    if (await js("!!document.querySelector('[name=r]')")) { for (const [n, v] of [['p', MAKER[0]], ['pp', MAKER[1]], ['r', CHECKER[0]], ['rp', CHECKER[1]]]) await type(`[name=${n}]`, v); await click('.btn.pri'); await said('Both people are saved'); }
    // The reviewer sets who signs, and for one client that a blank placeholder may stand.
    await signIn(CHECKER);
    await js("go('S1')"); await until("S.screen==='S1'"); await tab('Office and security');
    for (const [k, v] of Object.entries(FIRM)) await type(`#settings [name=${k}]`, v);
    await click('.cmd .btn.pri', 'Save settings'); await until('!busy'); await wait(100); await shot('settings');

    // The client, and its trial balance.
    await change(MAKER);
    await js("go('C1')"); await until("S.screen==='C1'");
    if (await js("!document.querySelector('#client [data-first]')")) await js("S.y=null;S.client=null;go('C1')");
    await until("document.querySelector('#client [data-first]')");
    await type('#client [name=name]', c.name); await type('#client [name=entity]', c.entity);
    if (company) await type('#client [name=division]', c.division);
    await type('#client [name=year_end]', '2026'); await type('#client [name=unit]', c.unit); await type('#client [name=print_ratios]', company ? 'yes' : 'no');
    await shot('client'); await click('.cmd .btn.pri', 'Add client'); await until("S.screen==='C2' && S.y"); year = await js('S.y.id');
    await quiet();
    await p.file(join(data, 'untallied.xlsx'), () => click('.cmd .btn.pri')); await until('S.tbErrors||S.y.tb_problem||S.y.pending');
    await shot('untallied');
    await is('A file that does not tally is refused', [true, false, true], "[document.querySelector('.work').innerText.includes('12,345'), !!S.y.pending, !S.y.ledgers.length]");
    await js("openYear(S.y.id,'C2')"); await until("S.screen==='C2' && !busy");
    await p.file(join(data, `${name}.xlsx`), () => click('.cmd .btn.pri')); await until('S.y.pending', 'the file was read');
    await shot('import'); await click('.cmd .btn', 'Accept'); await until("S.y.ledgers.length && !busy");
    await is('Ledgers read', c.ledgers.length, 'S.y.ledgers.length');
    await is('Sum of both years', [0, 0], "['cy','py'].map(k=>S.y.ledgers.reduce((a,l)=>a+l[k],0))");

    // Mapping. Where a proposal is not the head of the key, a person chooses it; the rest of the agreed ones go together.
    await to('M1'); await shot('mapping');
    const want = Object.fromEntries(c.ledgers.map(l => [l.name, l.code]));
    const wrong = await js(`(w=>S.y.ledgers.filter(l=>l.proposal?.code!==w[l.name]).map(l=>({id:l.id,name:l.name,status:l.status,was:l.proposal?.code||null})))(${JSON.stringify(want)})`);
    writeFileSync(join(out, 'proposals.json'), JSON.stringify(wrong.map(w => ({ ...w, wanted: want[w.name] })), null, 1));
    results.push({ case: name, stage: 'Heads proposed as in the key', expected: c.ledgers.length, found: c.ledgers.length - wrong.length, ok: true });
    // Agreed ledgers are confirmed together, so one on the wrong side of the statements would slip through.
    const side = code => ({ AS: 'balance sheet', EL: 'balance sheet' })[code.split('_')[1].slice(0, 2)] || 'result of the year';
    check('No ledger marked Agreed is in the wrong statement', [], wrong.filter(w => w.status === 'agreed' && side(w.was) !== side(want[w.name])).map(w => `${w.name}: ${w.was}, not ${want[w.name]}`));
    await is('Statements wait for every ledger', true, '!S.y.pack');
    if (wrong.length) {
      const w = wrong[0];
      await js(`S.tab.M1='all';S.sel.M1='${w.id}';draw()`); await click('.cmd .btn', 'Choose head');
      const head = await js(`S.y.heads.find(h=>h.code==='${want[w.name]}').head`);
      await type('.dlg [data-headfind]', head); await click(`.dlg [data-head="${want[w.name]}"]`); await shot('choose-head'); await ok(); await until(`S.y.ledgers.find(l=>l.id===${w.id}).code==='${want[w.name]}' && !busy`); await js('shut()');
    }
    // One by one they would take a minute. The same call that the button makes is made for each.
    await js(`(async w=>{for(const l of S.y.ledgers.filter(l=>!l.code&&(l.status!=='agreed'||l.proposal?.code!==w[l.name])))await api('do/confirm',{year:S.y.id,ids:[l.id],code:w[l.name]});await refresh();S.tab.M1='open';draw()})(${JSON.stringify(want)})`);
    await until('!busy');
    if (await js("S.y.ledgers.some(l=>!l.code)")) { await under(`Confirm ${await js("S.y.ledgers.filter(l=>l.status==='agreed').length")} agreed`); await shot('confirm-agreed'); await ok(); }
    await until('S.y.pack', 'every ledger has its head');
    await is('Every ledger has the head of the key', [], `(w=>S.y.ledgers.filter(l=>l.code!==w[l.name]).map(l=>l.name))(${JSON.stringify(want)})`);
    await statements('before the entry', c.before);

    // What the run prepared. It is read, and nothing is posted or confirmed by it.
    await to('G1'); await tab('Prepared for you'); await shot('prepared');
    await is('The run posted, answered and signed nothing', [0, false, false], '[S.y.entries.length, !!S.y.submitted, !!S.y.locked]');

    // The entry: the preparer drafts it in the dialog, and only the reviewer can post it.
    await to('M2'); await click('.cmd .btn', 'New entry');
    await js(`(lines=>{[...document.querySelectorAll('.dlg .el')].forEach((r,i)=>{const l=lines[i],f=n=>r.querySelector('[name='+n+']');f('name').value=l.name;f('code').value=l.code;r.querySelector('[data-headfind]').value=headName(l.code);f('cys').value=l.cy<0?'-1':'1';f('cy').value=(Math.abs(l.cy)/100).toFixed(2)})})(${JSON.stringify(c.entry.lines)})`);
    await type('.dlg [name=narration]', c.entry.narration); await shot('entry'); await ok(); await said('drafted');
    await statements('with the entry in draft', c.before, true);
    check('The preparer cannot post', 'Only the reviewer can do this', await refused('entry_post', { year, id: await js('S.y.entries[0].id') }));
    await to('N2'); if (await js("S.y.policies.some(x=>x.status==='new'&&x.live)")) { await click('.cmd .btn', await js("S.y.policies.filter(x=>x.status==='new'&&x.live).length>0 ? 'Send all' : 'Send to the reviewer'")); await ok(); await until("!S.y.policies.some(x=>x.status==='new'&&x.live&&!x.text.includes('[')) && !busy"); }
    // A method that only the client can tell is asked for, never offered as a fact.
    for (const s of await js("S.y.policies.filter(x=>x.status==='new'&&x.live&&x.text.includes('[')).map(x=>x.subject)")) {
      await click(`.work [data-row="${s}"]`); await until(`S.sel.N2==='${s}'`);
      // The lives by class are those that the charge of the year gives; the table on fixed assets shares it in the same way.
      const lives = company ? '' : await js(`(()=>{const kind=c=>S.y.heads.find(h=>h.code===c)?.head||'',own=S.y.ledgers.filter(l=>l.code&&l.py>0&&/_AS/.test(l.code)&&/building|vehicle|computer|furniture|equipment|machinery|instrument|library|plant|fixed asset/i.test(kind(l.code))&&!/accumulated|progress|land$|software/i.test(l.name)),pace=${PACE},charge=S.y.ledgers.filter(l=>/^Depreciation/.test(l.name)).reduce((a,l)=>a+l.py,0),by={};for(const l of own){const h=kind(l.code);by[h]=(by[h]||0)+l.py}const base=Object.entries(by).reduce((a,[h,v])=>a+v*pace(h),0);return 'the useful life of each class: '+Object.keys(by).map(h=>h.split(/ \u2014 | - |: /).pop().toLowerCase()+' '+Math.round(base/(charge*pace(h)))+' years').join(', ')})()`);
      await js(`(t=>{t.value=${JSON.stringify(methods(company, lives).map(([r, w]) => [r.source, w]))}.reduce((v,[r,w])=>v.replace(new RegExp(r),w),t.value)})(document.querySelector('#policy textarea'))`);
      await click('.cmd .btn.pri'); await until(`S.y.policies.some(x=>x.subject==='${s}'&&x.status==='draft') && !busy`);
    }

    await change(CHECKER, 'M2');
    check('The reviewer cannot edit', 'Only the preparer can do this', await refused('entry_save', { year, narration: 'x', kind: 'books', lines: [] }));
    await tab('Entries'); await click('.cmd .btn', 'Post this entry'); await shot('post'); await ok(); await said('Entry posted');
    await to('N2'); if (await js("S.y.policies.filter(x=>x.status==='draft').length>1")) await click('.cmd .btn', 'Accept all'); else if (await js("S.y.policies.some(x=>x.status==='draft')")) await click('.cmd .btn', 'Accept'); await until("!S.y.policies.some(x=>x.status==='draft') && !busy"); await shot('policies');

    // Facts and note tables, on N1.
    await change(MAKER, 'F3');
    if (indas) { await is('An Ind AS company is not offered to leave the cash flow out', false, "[...document.querySelectorAll('.cmd .btn')].some(b=>b.textContent==='Leave it out')"); check('An Ind AS company cannot leave the cash flow out', false, 'It was accepted' === await refused('fact', { year, key: 'cf.omit', value: 'x' })); }
    if (NO_CASH_FLOW[name]) { await click('.cmd .btn', 'Leave it out'); await type('.dlg textarea', NO_CASH_FLOW[name]); await ok(); await said('Left out'); }
    // Remuneration credited to partners is not cash. A person moves it out of the capital brought in; interest on capital the program knows by its head.
    const credited = !NO_CASH_FLOW[name] ? (c.partners || []).reduce((a, x) => a + x.amounts[2], 0) : 0;
    if (credited) { await js(`act('reclass_add',{from:'cf.fin.funds',to:'cf.noncash',amount:'${rupees(credited)}',description:'Remuneration credited to partners',reason:'Credited to the current accounts, not paid'},'Moved')`); await until('S.y.pack.cfs.lines.some(l=>l.key==="cf.noncash"&&l.cy) && !busy'); }
    await to('N1'); await shot('facts-open'); await facts();
    await is('Receipts and payments offered', cashBook, "S.y.pack.notes.some(n=>(n.tables||[]).some(t=>t.id==='receipts'))");
    await tables();
    await is('No figure is told in two ways', [], "S.y.asks.filter(a=>a.key.startsWith('why.')&&a.value===null).map(a=>a.why)");
    await is('Facts and placeholders still open', BLANKS[name] || [], "[...S.y.asks.filter(a=>(a.value===null&&!a.optional)||a.problem).map(a=>a.key),...S.y.pack.notes.flatMap(n=>n.tables||[]).filter(t=>!t.left_out&&(t.needed>0||t.problem)).map(t=>t.id)]");
    await tab('Notes'); await shot('notes');
    await statements('after the entry', c.after); await is('Cash flow statement given', !NO_CASH_FLOW[name], '!S.y.cash_flow_left_out');
    for (const s of ['F1', 'F2', 'F3']) { await to(s); if (s !== 'F3') await tab(await js("document.querySelector('.strip button')?.textContent.trim().split('\\n')[0]||''")).catch(() => {}); await until("document.querySelector('.work')"); await shot({ F1: 'balance-sheet', F2: 'profit-and-loss', F3: 'cash-flow' }[s]); }
    if (company) { await to('F2'); await is('Earnings per share stand under their year', true, "(e=>{const edge=t=>[...t.querySelectorAll('td.num')].slice(-2).map(x=>Math.round(x.getBoundingClientRect().right)),rows=[...e.querySelectorAll('tr')].filter(r=>r.querySelectorAll('td.num').length>1);return JSON.stringify(edge(rows[0]))===JSON.stringify(edge(rows.at(-1)))||JSON.stringify([edge(rows[0]),edge(rows.at(-1))])})(document.querySelector('.work .sheet'))"); }
    await shown();

    // The reports: the client, then each report that applies.
    await answers();
    const due = await js('S.rep.dates.map(d=>({id:d.id,due:d.due,extended:d.extended?.date||null,late:d.late}))');
    for (const d of dates.filter(d => d.program)) { const row = due.find(r => r.id === d.program); check(`Last day on the Dates tab: ${d.what}`, d.limit, row?.due ?? null); }
    check('No assumed date is after its last day', [], [...dates.filter(d => d.date > d.limit).map(d => d.what), ...due.filter(d => d.late).map(d => d.id)]);
    await report('R1'); await tab('Dates'); await shot('dates');
    if (company) {
      const agm = dates.find(d => d.answer === 'agm_date').date;
      await js(`api('do/answers',{year:S.y.id,answers:{agm_date:'2026-10-12'},source:'A missed date, tried'}).then(refresh)`); await report('R1'); await tab('Dates'); await until("document.querySelector('.work').innerText.includes('12-10-2026')");
      await is('A missed meeting date is warned about', true, "document.querySelector('.work').innerText.includes('12 days late')"); await shot('date-missed');
      await js(`api('do/answers',{year:S.y.id,answers:{agm_date:'${agm}'},source:'Put back'}).then(refresh)`); await report('R1');
    } else await is('Only the auditor\'s report is needed', [false, true, true], "['auditor','board','notice'].map(k=>!!S.rep.reports.find(r=>r.kind===k).not_needed)");
    await tab('What applies'); await shot('applies');

    // Sent, then signed by the reviewer alone.
    check('The preparer cannot sign', 'Only the reviewer can do this', await refused('lock', { year, reason: 'x' }));
    check('The preparer cannot confirm the opinion', 'Only the reviewer can do this', await refused('opinion', { year, decision: { opinion: 'unmodified' } }));
    if (BLANKS[name]) { await change(CHECKER); await js("go('S1')"); await until("S.screen==='S1'"); await tab('Checks'); await js("document.querySelector('[name=blanks][value=warn]').click()"); await shot('blanks-allowed'); await click('.cmd .btn.pri', 'Save settings'); await until('!busy'); await change(MAKER, 'G2'); } else await to('G2');
    await is('Checks open before sending', [], 'S.y.gates.filter(g=>!g.ok&&!g.warn).map(g=>g.label+": "+g.result)');
    await shot('checks'); await click('.cmd .btn', 'Send to the reviewer'); await said('Sent');
    await change(CHECKER, 'R2'); await until('S.rep?.of===S.y && !busy'); await tab('Opinion');
    const signs = await js('S.rep.proposal.signs.map(s=>s.text)'); results.push({ case: name, stage: 'Signs shown for the opinion', expected: null, found: signs, ok: true });
    await type('#opinion [name=opinion]', 'unmodified'); await shot('opinion'); await click('.cmd .btn', 'Confirm the opinion'); await ok(); await said('confirmed');
    await to('G2'); await click('.cmd .btn', 'Sign and lock'); if (BLANKS[name]) await type('.dlg [name=reason]', 'The actuary sends the two gratuity tables with the final report'); await shot('sign'); await ok(); await said('Signed'); await shot('locked');
    for (const s of company ? ['R2', 'R3', 'R4'] : ['R2']) {
      await report(s); await is(`${s}: open before signing`, [], `S.rep.reports.find(r=>r.kind==='${{ R2: 'auditor', R3: 'board', R4: 'notice' }[s]}').open`);
      await tab('Report'); await quiet(); await click('.cmd .btn', 'Sign the report'); await ok(); await said('Signed'); await shot(`report-${s}`);
    }
    await to('G2'); await click('.cmd .btn', 'Enter the UDIN'); const udin = `26000000${name.toUpperCase().replace('_', '').padEnd(6, 'X').slice(-6)}0000`; await type('.dlg [name=udin]', udin); await ok(); await said('UDIN saved');

    // A locked year takes nothing from anyone.
    await change(MAKER, 'O1');
    for (const [action, body] of [['entry_save', { narration: 'x', kind: 'books', lines: c.entry.lines }], ['fact', { key: 'note.contingent', value: 'x' }], ['unconfirm', { id: await js('S.y.ledgers[0].id') }], ['tb_look', { name: 'x', data: '' }]]) { const e = await refused(action, { year, ...body }); check(`A locked year refuses ${action}`, true, /lock|signed/i.test(e) && e !== 'It was accepted' ? true : e); }
    await shot('files');
    const sets = [...['xlsx', 'docx', 'pdf'].map(f => ['statements', f]), ['tb', 'xlsx'], ['entries', 'pdf'], ['policies', 'docx'], ...(company ? ['auditor', 'board', 'notice'] : ['auditor']).flatMap(k => [[k, 'docx'], [k, 'pdf']]), ...(company ? [['ratios', 'xlsx']] : [])];
    const saved = () => readdirSync(files).filter(f => !f.endsWith('.crdownload') && !f.startsWith('.')).length;
    for (const [i, [what, form]] of sets.entries()) {
      // Chrome drops the eleventh download in a row from one page, so the page is opened afresh.
      if (i === 8) { await p.send('Page.reload'); await wait(500); await until('S.state?.user'); await js(`openYear(${year},'O1')`); await until("S.screen==='O1' && !busy"); }
      const before = saved(); await quiet();
      await click(`[data-act=file][data-arg="${what}/${form}"]`);
      for (let n = 0; n < 200 && saved() === before; n++) await wait(60);
      check(`Saved: ${what}, ${form}`, 1, saved() - before || await js("[...document.querySelectorAll('.toast')].map(t=>t.textContent).join(' ')||'no file and no message'"));
    }
    for (const width of [900, 1440]) for (const s of ['F1', 'N1', 'R1']) { await p.send('Emulation.setDeviceMetricsOverride', { width, height: 900, deviceScaleFactor: +process.env.SCALE || 1, mobile: false }); await js(`go('${s}')`); await until(`S.screen==='${s}' && !busy`); await wait(150); if (width === 900) await shot(`${s}-900`); await is(`${s} fits ${width} px`, true, 'document.documentElement.scrollWidth<=innerWidth'); }

    // The files are opened again outside the program.
    const about = { name: c.name, case: name, firm: FIRM.firm, signer: FIRM.signer, udin, unit: c.unit, cash_flow: !NO_CASH_FLOW[name], receipts: cashBook, no_tax: await js("!S.y.pack.pl.lines.some(l=>l.key==='pl.pbt')") };
    for (const r of JSON.parse(execFileSync('python3', ['-I', join(here, 'entities_files.py'), files, join(data, 'key.json'), JSON.stringify(about)], { maxBuffer: 1 << 26 }))) check(r.stage, r.expected, r.found);
    check('Errors in the browser', [], p.problems.filter(x => !/status of (400|401|403)/.test(x)));
  } catch (e) {
    await p.shot(join(out, 'failed.png')).catch(() => {});
    results.push({ case: name, stage: `Stopped after picture ${pictures}`, expected: 'the end', found: e.message, ok: false }); console.error(`${name} STOPPED after picture ${pictures}\n${e.message}`);
  } finally { await p.close(); }
  writeFileSync(join(out, 'results.json'), JSON.stringify(results, null, 1));
  const bad = results.filter(r => !r.ok).length;
  console.log(`${name}: ${results.length - bad} of ${results.length} checks passed, ${pictures} pictures, ${Math.round((Date.now() - started) / 1000)} s`);
  if (bad) process.exitCode = 1;

  /* The figures that stand behind the screens, both years, to the paisa. */
  async function statements(when, key, short) {
    const f = await js(`(()=>{const at=(s,k,c)=>S.y.pack[s].lines.find(l=>l.key===k)?.[c]??null,n=c=>Object.fromEntries(S.y.pack.notes.map(n=>[n.title,n.lines.filter(l=>l.key.endsWith('.total')).pop()?.[c]??null]));return Object.fromEntries(['cy','py'].map(c=>[c,{total_assets:at('bs','bs.assets',c),total_other_side:at('bs','bs.el',c),income:at('pl','pl.income',c),before_tax:at('pl','pl.pbt',c),after_tax:at('pl','pl.pat',c),closing_cash:at('cfs',c==='cy'?'cf.close':'cf.open','cy'),notes:n(c)}]))})()`);
    for (const y of short ? ['cy'] : ['cy', 'py']) for (const k of short ? ['total_assets', 'after_tax'] : ['total_assets', 'total_other_side', 'income', 'before_tax', 'after_tax', 'closing_cash']) {
      if (k === 'before_tax' && f[y][k] === null) continue; // no tax line, so no line before tax
      if (k === 'closing_cash' && f[y][k] === null && NO_CASH_FLOW[name]) continue; // the statement is left out
      check(`${k}, ${y === 'cy' ? 'this year' : 'last year'}, ${when}`, key[y][k], f[y][k]);
    }
    if (!short) for (const y of ['cy', 'py']) for (const [t, v] of Object.entries(key[y].notes)) check(`Note ${t}, ${y === 'cy' ? 'this year' : 'last year'}, ${when}`, v, f[y].notes[t] ?? null);
  }
  /* The totals as a reader sees them on F1, F2 and F3, in the unit of the client. */
  async function shown() {
    const k = c.after.cy, seen = async s => { await to(s); return js("document.querySelector('.work').innerText"); };
    const fig = v => js(`fig(${v})`);
    for (const [s, list] of [['F1', ['total_assets', 'total_other_side']], ['F2', ['income', 'after_tax']], ['F3', NO_CASH_FLOW[name] ? [] : ['closing_cash']]]) { const text = await seen(s); for (const x of list) check(`${s} shows ${x}`, true, text.includes(await fig(k[x])) || `${await fig(k[x])} is not on the screen`); }
  }

  /* The boxes under Facts to enter. Last year's cash flow is worked out from the balances of the year before last in the
     key, line by line in the way the program does it for this year, and has to end at last year's cash. */
  async function facts() {
    const w = WORDS[name], capital = await js("S.y.ledgers.filter(l=>/share capital/i.test(l.name)).reduce((a,l)=>[a[0]-l.cy,a[1]-l.py],[0,0])");
    const given = {
      'note.corporate': w.corporate, 'note.policies': 'The statements are prepared on the historical cost basis, on accrual.', 'note.contingent': w.contingent, 'note.shares': w.shares,
      'eps.shares.cy': String(capital[0] / 1000), 'eps.shares.py': String(capital[1] / 1000), 'dividend.cy': '0', 'dividend.py': '0', ...Object.fromEntries(Object.entries(w.sign).map(([k, v]) => [`sign.${k}`, v])),
      ...Object.fromEntries(Object.entries(c.opening_equity).map(([k, v]) => [`py:soce.${k}.open`, rupees(v)])), ...(c.sold ? { 'cf.sold.cy': rupees(c.sold.cy.money) } : {}),
      ...Object.fromEntries(Object.entries(await last()).map(([k, v]) => [`py:${k}`, rupees(v)])),
    };
    const enter = async map => { await js(`(m=>{for(const b of document.querySelectorAll('#facts .factbox')){const v=m[b.dataset.key];if(v!==undefined)b.querySelector('[data-v]').value=v}})(${JSON.stringify(map)})`); await quiet(); await click('.cmd .btn.pri', 'Save all on this page'); await said('saved'); await until('!busy'); };
    await tab('Facts to enter'); await enter(given);
    // A line that shows only once an answer is in, such as the money for assets sold.
    const more = await last(); if (await js(`S.y.asks.some(a=>a.value===null&&!a.optional&&a.key in ${JSON.stringify(Object.fromEntries(Object.keys(more).map(k => [`py:${k}`, 1])))})`)) await enter(Object.fromEntries(Object.entries(more).map(([k, v]) => [`py:${k}`, rupees(v)])));
    await is('Last year\'s cash flow ends at the opening cash', !NO_CASH_FLOW[name] || null, NO_CASH_FLOW[name] ? 'null' : "(l=>l.find(x=>x.key==='cf.open').cy===l.find(x=>x.key==='cf.close').py)(S.y.pack.cfs.lines)");
  }
  async function last() {
    const v = await js(`(${lastYear})(${JSON.stringify({ ppy: Object.fromEntries(c.ledgers.map(l => [l.name, l.ppy])), facts: { 'cf.sold.cy': c.sold?.py.money || 0, 't.grants.released.0': c.ledgers.filter(l => l.code === 'TR_EL020').reduce((a, l) => a + l.py - l.ppy, 0) } })})`);
    // Last year's remuneration was credited too, and is moved in the same way.
    const pay = !NO_CASH_FLOW[name] && c.partners ? c.ledgers.filter(l => /working partners/.test(l.name)).reduce((a, l) => a + l.py, 0) : 0;
    if (pay) { v['cf.noncash'] = pay; v['cf.fin.funds'] -= pay; }
    return v;
  }

  /* Each placeholder through its own dialog. The cells are worked out so that the table agrees with the books. */
  async function tables() {
    const work = () => js(`(${records})(${JSON.stringify({ partners: c.partners || [], partners_py: c.partners_py || [], cash_book: c.cash_book || {}, cash_book_py: c.cash_book_py || {}, sold: c.sold, ppy: Object.fromEntries(c.ledgers.map(l => [l.name, l.ppy])), code: Object.fromEntries(c.ledgers.map(l => [l.name, l.code])), words: WORDS[name], reasons: { ...REASONS, ...WORDS[name].reasons } })})`), cells = await work();
    const list = () => js("S.y.pack.notes.flatMap(n=>n.tables||[]).filter(t=>!t.left_out&&(t.needed>0||t.problem)).map(t=>({id:t.id,list:t.list?.key||null,cols:t.list?.cols||null}))");
    let first = true;
    // The second round is for the reasons that a ratio asks for once it is worked out.
    for (let round = 0; round < 2; round++, Object.assign(cells, Object.fromEntries(Object.entries(await work()).filter(([k]) => /\.why\d/.test(k))))) for (const t of await list()) {
      if ((BLANKS[name] || []).includes(t.id)) continue;
      await js(`SCREENS.N1.on.open('${t.id}')`); await until(`document.querySelector('#place [data-t="${t.id}"]')`);
      if (t.list && !(t.list in cells)) { await click(`#place [data-t="${t.id}"] [data-act=skip]`); await type('.dlg textarea', 'There is none this year'); await ok(); await until("!document.querySelector('.dlg') && !busy"); continue; }
      await click(`#place [data-t="${t.id}"] [data-act=fill]`); await until("document.querySelector('.dlg')");
      if (t.list) await js(`(rows=>{const f=document.querySelector('.dlg');while(f.querySelectorAll('.fillt tbody:last-of-type tr').length<rows.length)f.querySelector('[data-more]').click();const trs=[...f.querySelectorAll('.fillt tbody:last-of-type tr')];rows.forEach((r,i)=>{trs[i].querySelector('[data-n]').value=r[0];[...trs[i].querySelectorAll('[data-c]')].forEach((x,k)=>x.value=r[k+1]??'')})})(${JSON.stringify(cells[t.list])})`);
      else { await js(`(m=>{for(const x of document.querySelectorAll('.dlg [data-k]'))if(x.dataset.k in m)x.value=m[x.dataset.k];})(${JSON.stringify(cells)})`); await click('.dlg [data-nil]'); }
      if (first || ['receipts', 'partners', 'msmed'].includes(t.id)) { await shot(`fill-${t.id}`); first = false; }
      await ok(); await until("!document.querySelector('.dlg') || !document.querySelector('.dlg .msg.err')?.hidden"); await until('!busy');
      const e = await js("document.querySelector('.dlg .msg.err:not([hidden])')?.textContent||''"); if (e) { check(`Table ${t.id} is taken`, '', e); await js('shut()'); }
    }
    for (const t of await js("S.y.pack.notes.flatMap(n=>n.tables||[]).filter(t=>!t.left_out&&t.problem).map(t=>[t.id,t.problem])")) check(`Table ${t[0]} agrees`, null, t[1]);
    await tab('Placeholders'); await shot('placeholders');
  }

  /* Answers behind the reports. Offers are taken first, then the assumed dates, then invented words. */
  async function answers() {
    const agm = dates.find(d => d.answer === 'agm_date')?.date;
    const at = n => { const d = new Date(agm + 'T00:00:00Z'); d.setUTCDate(d.getUTCDate() + n); return d.toISOString().slice(0, 10); };
    const debt = await js("S.y.ledgers.filter(l=>/loan|overdraft|cash credit/i.test(l.name)&&l.cy<0).reduce((a,l)=>a-l.cy,0)");
    const last = await js("S.y.pack.notes.find(n=>/^Revenue from operations|activity income/.test(n.title))?.lines.filter(l=>l.key.endsWith('.total')).pop().py||0");
    const csr = c.ledgers.filter(l => /^CSR expenditure/.test(l.name)).reduce((a, l) => a + l.cy, 0), abroad = ['cy', 'py'].map(y => c.ledgers.filter(l => /export/i.test(l.name) && /sales/i.test(l.name)).reduce((a, l) => a - l[y], 0));
    const loss = c.after.cy.after_tax < 0, thing = 'Company';
    const own = {
      ...Object.fromEntries(dates.filter(d => d.answer).map(d => [d.answer, d.date])),
      is_public: c.public ? 'yes' : 'no', is_listed: 'no', evoting_offered: 'no', csr_applicable: csr ? 'yes' : 'no', max_borrowings_bank_fi: rupees(debt), max_borrowings_any: rupees(debt), csr_obligation: rupees(csr), csr_spent: rupees(csr), forex_earnings: rupees(abroad[0]), forex_earnings_py: rupees(abroad[1]), forex_outgo: '0', forex_outgo_py: '0',
      ...(c.public ? { ordinary_business_extra: 'Re-appointment of Ms Asha Example, who retires by rotation and offers herself for re-appointment\nOrdinary resolution\nRESOLVED THAT Ms Asha Example, who retires by rotation under section 152(6) of the Companies Act, 2013, be and is hereby re-appointed as a Director.' } : {}), turnover_prev_year: rupees(last), turnover_latest_audited: rupees(last), partners_contribution: '7500000.00',
      ...Object.fromEntries(['iii_a', 'iii_c', 'iii_d', 'iii_e', 'iii_f', 'ix_e', 'ix_f'].map(k => [`caro_${k}`, { status: 'negative', words: '' }])),
      // Only the Ind AS company has intangibles, investments, cost records and an internal audit.
      ...Object.fromEntries(['i_a_intangibles', 'iii_b', 'iv', 'vi', 'xiv_a', 'xiv_b'].map(k => [`caro_${k}`, { status: indas ? 'affirmative' : 'negative', words: '' }])),
      // The Board's report bears the date of the auditor's, so it was there to be read.
      other_information: { status: dates.find(d => d.answer === 'report_date')?.date === dates.find(d => d.answer === 'board_report_date')?.date ? 'nothing_to_report' : 'not_yet_received', words: '' },
      managerial_remuneration: { status: await js("S.y.pack.notes.flatMap(n=>n.tables||[]).some(t=>t.id==='dealings'&&/remuneration|salary/i.test(JSON.stringify(t.rows)))||S.y.ledgers.some(l=>/director.*remuneration|managerial/i.test(l.name))") ? 'compliant' : 'none', words: '' },
      loans_guarantees_186: indas ? 'The Company gave no loan and no guarantee and provided no security. It invested in units of liquid mutual funds; the amounts are in the notes on investments and are within the limit of section 186(2).' : 'The Company gave no loan and no guarantee, provided no security and made no investment under section 186 of the Act.',
      related_party_aoc2: 'All contracts with related parties were in the ordinary course of business and at arm\'s length. None was material, so there is nothing to state in Form AOC-2.',
      director_changes: c.public ? 'Ms Asha Example retires by rotation at the annual general meeting and offers herself for re-appointment. No director was appointed or resigned in the year.' : 'No director was appointed or resigned in the year. The articles do not provide for retirement by rotation.',
      kmp_details: c.public ? 'C. Sample is the Managing Director, E. Sample the Chief Financial Officer and D. Sample the Company Secretary. There was no change in the year.' : 'The Company is not required to appoint key managerial personnel under section 203 of the Act. There was no change in the year.',
      ...(await js("S.y.ledgers.some(l=>/director/i.test(l.name)&&/loan|deposit/i.test(l.name)&&l.cy<0)") ? { director_loans: `${{ company_small: '₹ 11.00 lakh was accepted in the year', company_as: 'Nothing was accepted in the year', section8: 'Nothing was accepted in the year' }[name]}. The director declared in writing that the money was not given out of borrowed funds. It is not a deposit under the Companies (Acceptance of Deposits) Rules, 2014.` } : {}),
      remuneration_policy: 'The policy sets the skills looked for in a director, and pay that is fair for the work and the results. It is at www.example.org/pay-policy.',
      secretarial_standards: 'yes', auditor_remarks_reply: 'The reports of the auditors have no qualification, reservation, adverse remark or disclaimer.',
      statutory_auditor_appointment: `Sample & Associates, Chartered Accountants (registration number 000000S), hold office for five years, from the annual general meeting of 2024 to that of 2029.`,
      ...(csr ? {
        csr_details: 'The Company works for education near its factory. There is no excess of an earlier year, and none is carried forward.', csr_policy: 'The Company supports schooling and digital learning for children who live near its factory, through projects that it runs itself.',
        csr_committee: csr > 50e7 ? 'Asha Example | Chairperson, director | 2 | 2\nC. Sample | Member, managing director | 2 | 2\nF. Sample | Member, independent director | 2 | 1' : 'The Company has no CSR committee, because it had to spend less than ₹ 50 lakh (section 135(9)). The Board does its work.', csr_chair: 'Asha Example', csr_web: 'www.example.org/csr',
        csr_impact: 'Not needed: the average obligation of the three preceding years is below ₹ 10 crore.', csr_average_profit: rupees(csr * 50), csr_surplus: '0', csr_set_off: '0', csr_admin: '0', csr_impact_spent: '0', csr_transfers: 'There is no unspent amount.', csr_past_unspent: 'There was no unspent amount in the three preceding years.', csr_assets: 'None.',
      } : {}),
      ...(indas ? {
        secretarial_auditor: 'S. Sample & Associates, Company Secretaries, carried out the secretarial audit. Their report in Form MR-3 has no remark.', mr3_report: 'The secretarial audit report of S. Sample & Associates, Company Secretaries, for the financial year 2025-26 is dated 28 May 2026 and has no qualification. It is the file Example_MR-3_FY2025-26.pdf, which goes behind this page.', internal_auditor: 'I. Sample & Co, Chartered Accountants, are the internal auditors.',
        director_reappointment_details: 'Name: Ms Asha Example\nAge: 52 years\nQualification and experience: Engineer, 28 years in manufacturing\nTerms and pay: Liable to retire by rotation, sitting fees only\nFirst appointed: 12 September 2018\nShares held: Nil\nRelationship with other directors and key managerial personnel: None\nBoard meetings attended in the year: 4 of 4\nOther directorships and committees: None',
        notice_signatory: 'D. Sample', notice_signatory_designation: 'Company Secretary', notice_signatory_membership: 'A00000',
      } : { internal_auditor: 'The Company is not required to appoint an internal auditor.', notice_signatory: 'C. Sample', notice_signatory_designation: 'Director', notice_signatory_membership: '00000000' }),
      chairman_name: 'C. Sample', chairman_designation: indas ? 'Chairperson and Managing Director' : 'Chairperson and Director', chairman_din: '00000000',
      cost_records: indas ? 'The Company maintains the cost records prescribed under section 148(1). Sample Cost & Co, Cost Accountants, are the cost auditors.' : 'The products of the Company are not covered by the rules on cost records.',
      ...(indas ? { special_business: 'Remuneration of the cost auditor\nOrdinary resolution\nRESOLVED THAT the remuneration of ₹ 1,50,000, with taxes and out-of-pocket expenses, payable to Sample Cost & Co, Cost Accountants, for the audit of the cost records of the financial year 2026-27, be and is hereby ratified under section 148(3) of the Companies Act, 2013.', explanatory_statement: 'The Board appointed Sample Cost & Co, Cost Accountants, as cost auditors for the financial year 2026-27 at a remuneration of ₹ 1,50,000. Section 148(3) and Rule 14 of the Companies (Audit and Auditors) Rules, 2014 ask the members to ratify the remuneration. No director or key manager has an interest in it.' } : {}),
      partner_role: 'Partner', board_place: 'Bengaluru', place: 'Bengaluru', cin: `U00000KA2015${c.entity === 'SECTION8' ? 'NPL' : c.public ? 'PLC' : 'PTC'}000000`, registered_office: '14 Example Road, Bengaluru 560001', agm_venue: 'the registered office, 14 Example Road, Bengaluru 560001', venue_route: 'From Bengaluru City station take Example Road for 3 km. The office is beside the Example Library.',
      state_of_affairs: `The ${thing} ${c.nature}. ${loss ? 'Yarn cost more in the year and fabric prices did not follow, so the year closed with a loss. The Board expects better prices in the next one.' : 'The year went as the Board expected, and no change of business is planned.'}`,
      dividend_recommended: c.entity === 'SECTION8' ? 'The Company is licensed under section 8 and pays no dividend.' : 'The Board does not recommend a dividend for the year.',
      board_meeting_dates: '12 June 2025, 10 September 2025, 11 December 2025 and 12 March 2026', agm_number: '9', annual_return_url: 'www.example.org/annual-return', company_website: 'www.example.org', company_email: 'office@example.org',
      energy_conservation: 'Lights and motors were changed to efficient ones where they wore out.', technology_absorption: 'No new technology was brought in.', technology_benefits: 'None.', rnd_spending: 'Nil.', energy_investment: 'Nil.',
      ...(agm ? { evoting_from: at(-4), evoting_to: at(-1), cutoff_date: at(-7), book_closure_from: at(-6), book_closure_to: agm } : {}),
    };
    for (const [screen, first] of company ? [['R1', 1], ['R2'], ['R3'], ['R4'], ['R2'], ['R3'], ['R4'], ['R3']] : [['R1', 1], ['R2'], ['R2']]) {
      await report(screen); await tab(first ? 'About the client' : 'Questions');
      if (await js("!!document.querySelector('.cmd .more')")) { await under('Put in every offered answer').catch(() => {}); await until('!busy'); }
      const n = await js(`((own,first)=>{const kind={R2:'auditor',R3:'board',R4:'notice'}['${screen}'],need=first?S.rep.profile:S.rep.reports.find(r=>r.kind===kind).asked.filter(a=>!a[1]||a[0] in own).map(a=>a[0]);
        const list=S.rep.questions.filter(q=>need.includes(q.key)&&!q.answer),said=sampleAnswers(list);
        for(const q of list){const offer=q.key in S.given;if(q.key in own)S.given[q.key]=own[q.key];else if(!offer&&said[q.key]!==undefined)S.given[q.key]=said[q.key]}
        for(const k of ['agm_date','notice_date','previous_agm_date'])if(own[k]&&!S.rep.questions.find(q=>q.key===k)?.answer&&S.rep.questions.some(q=>q.key===k))S.given[k]=own[k];
        draw();return Object.keys(S.given).length})(${JSON.stringify(own)},${!!first})`);
      if (n) { await quiet(); await click('.cmd .btn.pri', 'Save the answers'); await type('.dlg [name=source]', 'Assumed for the test'); await ok(); await said('saved'); await until('S.rep?.of===S.y && !busy'); if (!first) await shot(`answers-${screen}`); }
    }
    // The answers are right and complete, so none speaks against the figures, the dates or another paper.
    for (const s of company ? ['R2', 'R3', 'R4'] : ['R2']) {
      await report(s); const kind = { R2: 'auditor', R3: 'board', R4: 'notice' }[s];
      const against = await js(`S.rep.reports.find(r=>r.kind==='${kind}').conflicts.filter(x=>!x.why).map(x=>({id:x.id,text:x.text}))`);
      check(`${s}: answers against the figures, the dates or another paper`, [], against);
      if (name === 'section8' && s === 'R4') check('16 clear days are enough for a section 8 company, as on the Dates tab', false, against.some(x => x.id === 'notice_days'));
      if (against.length) { await tab('Against the figures'); await shot(`against-${s}`); }
      await is(`${s}: not answered`, s === 'R4' ? [] : ['The opinion'], `S.rep.reports.find(r=>r.kind==='${kind}').gaps.map(g=>/^The (audit )?opinion/.test(g.label)?'The opinion':g.label)`);
    }
  }
}

/* Runs in the page. Last year's column of the cash flow: the terms of each line, read one year back. */
function lastYear(given) {
  const y = S.y, sheets = [y.pack.bs, y.pack.pl, y.pack.oci, y.pack.soce, y.pack.cfs, ...y.pack.notes].filter(Boolean), at = {};
  for (const s of sheets) for (const l of s.lines) at[l.key] = l;
  const year = ['cy', 'py'], own = (l, n) => n === 2 ? given.ppy[l.name] || 0 : l[year[n]], ledger = Object.fromEntries(y.ledgers.map(l => [l.id, l]));
  const of = (terms, n) => terms.reduce((a, t) => a + (t.k ?? 1) * (t.t === 'code' ? y.ledgers.filter(l => l.code === t.code).reduce((b, l) => b + own(l, n + (t.prev ? 1 : 0)), 0) : t.t === 'item' || t.t === 'ledger' ? own(ledger[t.id] || {}, n + (t.prev ? 1 : 0)) || 0 : t.t === 'line' ? (at[t.key] ? of(at[t.key].terms, n + (t.prev ? 1 : 0)) : 0) : t.t === 'fact' ? given.facts[t.cy] || 0 : 0), 0);
  return Object.fromEntries(y.pack.cfs.lines.filter(l => l.py_fact || y.asks.some(a => a.key === `py:${l.key}`)).map(l => [l.key, of(l.terms, 1)]));
}

/* Runs in the page. The cells of each note table, from the figures of the books and the balances of the year before last. */
function records(given) {
  const y = S.y, out = {}, money = v => (v < 0 ? '-' : '') + Math.floor(Math.abs(v) / 100) + '.' + String(Math.abs(v) % 100).padStart(2, '0'), w = given.words;
  const T = Object.fromEntries(y.pack.notes.flatMap(n => n.tables || []).map(t => [t.id, t])), cell = {}, asks = new Set();
  for (const t of Object.values(T)) for (const r of t.rows) for (const c of r.cells) { if (c.fact) asks.add(c.fact); if (c.is === 'figure' && c.line.key) cell[c.line.key] = c.line.cy; }
  const at = k => cell['t.' + k] || 0, put = (k, v) => { if (asks.has('t.' + k)) out['t.' + k] = money(v); }, count = (k, v) => { if (asks.has('t.' + k)) out['t.' + k] = String(v); }, words = (k, v) => { if (asks.has('t.' + k)) out['t.' + k] = v; };
  // A sum over the ledgers: 0 this year with the posted entries, 1 last year, 2 the year before last.
  const lines = [...y.ledgers, ...y.entries.filter(e => e.status === 'posted').flatMap(e => e.lines)], sum = (test, n, k = 1) => (n === 2 ? y.ledgers : lines).filter(test).reduce((a, l) => a + k * (n === 2 ? given.ppy[l.name] || 0 : n ? l.py : l.cy), 0), is = (...c) => l => c.includes(l.code), named = r => l => r.test(l.name);
  const both = f => [0, 1].forEach(f), debit = l => /_AS/.test(l.code);
  // Fixed assets: what was sold is known, and what was bought is the rest of the movement. Depreciation is shared by cost.
  const kind = { ppe: l => !/right-of-use|mortisation/i.test(l.name), rou: l => /right-of-use/i.test(l.name), intangible: l => /mortisation/i.test(l.name) };
  for (const id of Object.keys(kind)) if (T[id]) {
    const classes = [...new Set([...asks].filter(k => k.startsWith(`t.${id}.gross0.`)).map(k => k.split('.').pop()))], sold = (c, n, part) => given.sold?.code === c ? given.sold[n ? 'py' : 'cy'][part] : 0;
    const g = n => classes.map(c => sum(is(c), n)), G = [g(0), g(1), g(2)], land = classes.map(c => /freehold|\bLand$/i.test(headName(c)) || /_AS001$/.test(c) && id === 'ppe');
    const wore = n => sum(l => kind[id](l) && /^(Depreciation|Amortisation)/.test(l.name), n), dep = n => sum(l => kind[id](l) && /^Accumulated/.test(l.name), n, -1);
    classes.forEach((c, i) => {
      put(`${id}.gross0.${c}`, G[2][i]);
      both(n => { const less = sold(c, n, 'gross') || Math.max(G[n + 1][i] - G[n][i], 0); put(`${id}.less${2 - n}.${c}`, less); put(`${id}.add${2 - n}.${c}`, G[n][i] - G[n + 1][i] + less); put(`${id}.back${2 - n}.${c}`, sold(c, n, 'worn')); });
    });
    // Each class wears at its own rate: plant, furniture, vehicles and computers faster than buildings. An entry of the year stays with its class.
    const pace = c => { const h = headName(c).toLowerCase(); return /building/.test(h) ? 0.4 : /vehicle/.test(h) ? 1.3 : /computer/.test(h) ? 1.7 : /furniture/.test(h) ? 1.25 : 1; };
    const shareOf = (row, amount) => { const G1 = G[1].map((v, i) => v * pace(classes[i])), base = G1.reduce((a, v, i) => a + (land[i] ? 0 : v), 0), end = classes.findLastIndex((c, i) => !land[i]); let left = amount; classes.forEach((c, i) => { const v = land[i] ? 0 : i === end ? left : Math.round(amount * G1[i] / base); left -= v; put(`${id}.${row}.${c}`, v); }); };
    const posted = lines.filter(l => l !== undefined && !y.ledgers.includes(l) && kind[id](l) && /^(Depreciation|Amortisation)/.test(l.name)).reduce((a, l) => a + l.cy, 0), plant = classes.findIndex(c => /machinery/i.test(headName(c)));
    shareOf('charge1', wore(1));
    { // On a cost that did not change, the straight-line charge is that of last year. The other classes take the rest.
      const all = wore(0) - (plant < 0 ? 0 : posted), last = classes.map(c => Math.round(Number(out[`t.${id}.charge1.${c}`]) * 100)), same = classes.map((c, i) => !land[i] && G[0][i] === G[1][i] && G[1][i] === G[2][i]);
      const kept = last.reduce((a, v, i) => a + (same[i] ? v : 0), 0), rest = classes.map((c, i) => i).filter(i => !land[i] && !same[i]), base = rest.reduce((a, i) => a + G[0][i] * pace(classes[i]), 0);
      if (!kept || !rest.length || all <= kept) shareOf('charge2', all);
      else { let left = all - kept; classes.forEach((c, i) => { if (!rest.includes(i)) put(`${id}.charge2.${c}`, last[i]); }); rest.forEach((i, n) => { const v = n + 1 === rest.length ? left : Math.round((all - kept) * G[0][i] * pace(classes[i]) / base); left -= v; put(`${id}.charge2.${classes[i]}`, v); }); }
    }
    if (plant >= 0 && posted) put(`${id}.charge2.${classes[plant]}`, Math.round(Number(out[`t.${id}.charge2.${classes[plant]}`]) * 100) + posted); shareOf('dep0', dep(2));
  }
  both(n => { // What was there a year ago and was not finished is older by a year. What is finished first is what is oldest.
    const wip = m => sum(l => /^Capital work-in-progress/.test(l.name), m), all = at(`cwip.all${n}.total`), kept = Math.min(wip(n), wip(n + 1)), oldest = n ? 0 : Math.max(0, Math.min(wip(1), wip(2)) - (wip(1) - kept)); put(`cwip.going${n}.0`, all - kept); put(`cwip.going${n}.1`, kept - oldest); put(`cwip.going${n}.2`, oldest);
    // The allowance is held against debts of the same amount and more, which are doubtful.
    for (const id of ['split-receivables', 'split-long', 'split-short']) put(`${id}.doubtful.${n}`, Math.round(Math.abs(at(`${id}.allowance.${n}`)) * 1.5));
     const mse = at(`msmed.payables.${n}`), rest = at(`payables${n}.all.total`) - mse; const late = sum(named(/^Interest payable to MSME/), n) ? Math.round(mse * 0.4) : 0; put(`payables${n}.mse0.1`, mse - late); put(`payables${n}.mse0.2`, late); put(`payables${n}.others0.1`, rest - Math.round(rest / 10)); put(`payables${n}.others0.2`, Math.round(rest / 10)); });
  // Debts that were doubtful a year ago are a year older now; what came to them in the year is a year younger.
  const doubted = n => sum(l => /impaired|doubtful/i.test(l.name) && !/provision|allowance|charge/i.test(l.name), n), worse = n => n ? [0, doubted(1)] : [Math.min(doubted(0), doubted(1)), Math.max(0, doubted(0) - doubted(1))];
  // The ageing follows the ledgers. Where one ledger holds every debt, a tenth is taken as older.
  const parted = y.ledgers.some(l => /six months/i.test(headName(l.code)) && /debtor|receivable/i.test(l.name));
  both(n => { const bad = sum(l => /impaired|doubtful/i.test(l.name) && !/provision|allowance|charge/i.test(l.name), n), good = at(`receivables${n}.all.total`) - bad; const old = sum(named(/debtors - more than six months/i), n) || (parted ? 0 : Math.round(good / 10)); const fresh = Math.round((good - old) * 0.7); put(`receivables${n}.good0.0`, fresh); put(`receivables${n}.good0.1`, good - old - fresh); put(`receivables${n}.good0.2`, old); const [aged, late] = worse(n); put(`receivables${n}.impaired0.4`, aged); put(`receivables${n}.impaired0.3`, late); });
  // Interest to small suppliers: due, charged and paid, both years.
  both(n => { const owed = k => sum(named(/^Interest payable to MSME/), k, -1), cost = sum(named(/^Interest on delayed payment to MSME/), n), paid = owed(n + 1) + cost - owed(n); put(`msmed.interest.${n}`, owed(n)); put(`msmed.accrued.${n}`, owed(n)); put(`msmed.paid.${n}`, paid); put(`msmed.late.${n}`, cost ? Math.round(at(`msmed.payables.${n}`) * 0.4) : 0); });
  const holders = w.owners || [];
  if (T.shares) {
    const n = [at('shares.close.a0') / 1000, at('shares.close.a1') / 1000];
    both(k => { count(`shares.authorised.n${k}`, Math.max(...n) * 2); put(`shares.authorised.a${k}`, Math.max(...n) * 2000); });
    count('shares.open.n1', n[1]); put('shares.open.a1', at('shares.close.a1')); count('shares.issue.n0', n[0] - n[1]); put('shares.issue.a0', at('shares.close.a0') - at('shares.close.a1'));
    out['list.holders'] = holders.map(([who, part]) => [who, ...n.map(v => String(Math.round(v * part)))]); out['list.promoters'] = out['list.holders'];
  }
  const debt = y.ledgers.filter(l => l.name in w.loans && (l.cy || l.py));
  if (T.terms) out['list.terms'] = debt.map(l => [l.name, ...w.loans[l.name], money(-l.cy), money(-l.py)]);
  for (const [id, list] of [['partners', given.partners], ['partners1', given.partners_py]]) if (T[id]) out['list.' + id] = list.map(x => [x.name, ...x.amounts.map(money)]);
  if (T.parties) {
    out['list.parties'] = w.parties || []; words('control.parent.0', w.control);
    // Pay by person: the ledger of the directors, shared as agreed, and the managers whose pay is within salaries.
    const booked = [0, 1].map(n => sum(named(/^(directors|managerial) remuneration|working partners/i), n)), pay = [...Object.entries(w.pay || {}).map(([who, part], i, all) => [who, ...booked.map(v => i === all.length - 1 ? v - all.slice(0, -1).reduce((a, x) => a + Math.round(v * x[1]), 0) : Math.round(v * part))]), ...(w.staff || []).map(([who, a, b]) => [who, a * 100, b * 100])];
    out['list.dealings'] = [...pay.map(([who, a, b]) => [who, 'Remuneration', money(a), money(b)]), ...(w.fees || []).map(([who, a, b]) => [who, 'Sitting fees', money(a * 100), money(b * 100)]), ...y.ledgers.filter(l => /from director/i.test(l.name) && (l.cy !== l.py || l.py !== given.ppy[l.name])).map(l => [w.lender, 'Loan received, less repaid', money(l.py - l.cy), money(given.ppy[l.name] - l.py)]), ...(w.pay && given.partners.length ? given.partners.map(p => [p.name.replace(/^M\w+ /, ''), 'Interest on capital', money(p.amounts[3]), money(given.partners_py.find(q => q.name === p.name).amounts[3])]) : [])];
    both(n => { const fees = (w.fees || []).reduce((a, f) => a + f[n + 1] * 100, 0), all = pay.reduce((a, p) => a + p[n + 1], 0) + fees, after = Math.round((all - fees) * 0.08); put(`pay.short.${n}`, all - after); put(`pay.after.${n}`, after); });
    const lent = y.ledgers.filter(l => /from director/i.test(l.name)); out['list.owed'] = lent.map(l => [w.lender, 'Loan taken', money(-l.cy), money(-l.py)]);
    for (const id of ['parties', 'dealings', 'owed']) if (!out['list.' + id].length) delete out['list.' + id];
  }
  // Receipts and payments of both years, as the cash book of the key has them.
  for (const [n, book] of [given.cash_book, given.cash_book_py].entries()) for (const [k, v] of Object.entries(book)) put(`receipts.${k}.${n}`, v);
  if (T.receipts) put(`receipts.${'AO_RP002' in given.cash_book ? 'AO_RP' : 'TR_RP'}001.1`, y.ledgers.filter(l => /_(AS009|AS010|AS023|AS011|AS012)$/.test(l.code) && /cash|bank/i.test(l.name) && /cash|bank/i.test(headName(l.code))).reduce((a, l) => a + given.ppy[l.name], 0));
  // Deferred tax: what the provisions for employees will allow later, and the rest on fixed assets.
  for (const n of [0, 1]) for (const id of ['dtl', 'dta']) { const key = id + (n ? '1' : ''); if (!T[key]) continue;
    const k = id === 'dta' ? 1 : -1, held = named(/^Deferred tax (liabilit|asset)/i), staff = m => Math.round(sum(named(/^Provision for gratuity/i), m, -1) * 0.25168) * k, oci = T[key].list.cols.length > 2 ? sum(named(/^Tax on remeasurement/i), n, -k) : null;
    const all = [sum(held, n + 1, k), sum(held, n, k)], own = [staff(n + 1), staff(n)], other = [['Allowance for doubtful debts and credit losses', l => /_AS/.test(l.code) && /allowance|provision for doubtful/i.test(l.name)], ['Provision for warranty', l => /^Provision for warranty/.test(l.name)]].map(([what, w]) => [what, [n + 1, n].map(m => Math.round(sum(w, m, -1) * 0.25168) * k)]).filter(x => x[1].some(v => v)), less = i => other.reduce((a, x) => a + x[1][i], 0), col = (a, b, o) => [money(a), money(b - a - (o || 0)), ...(oci === null ? [] : [money(o || 0)])];
    out['list.' + key] = [['Depreciation of fixed assets', ...col(all[0] - own[0] - less(0), all[1] - own[1] - less(1))], ['Provisions for employees', ...col(own[0], own[1], oci)], ...other.map(([what, v]) => [what, ...col(v[0], v[1])])]; }
  if (T.materials) { const open = [1, 2].map(n => sum(l => /raw material/i.test(l.name) && debit(l), n)); put('materials.open.1', open[1]); both(n => put(`materials.buy.${n}`, at(`materials.total.${n}`) - open[n] - at(`materials.close.${n}`))); }
  if (T.inventories) for (const k of [...asks].filter(k => k.startsWith('t.inventories.open-'))) { const c = k.split('.')[2].slice(5); put(`inventories.open-${c}.1`, sum(is(c), 2)); }
  both(n => {
    for (const [id, a, b] of [['repairs', 'plant', 'buildings'], ['auditor', 'audit', 'tax']]) { const v = at(`${id}.total.${n}`), x = Math.round(v * 0.7); put(`${id}.${a}.${n}`, x); put(`${id}.${b}.${n}`, v - x); }
    const rate = Math.round(at(`tax.pbt.${n}`) * 0.25168); put(`tax.rate.${n}`, rate); put(`tax.disallowed.${n}`, at(`tax.total.${n}`) - rate - at(`tax.earlier.${n}`));
    put(`csr.required.${n}`, at(`csr.charged.${n}`)); put(`csr.spent.${n}`, at(`csr.charged.${n}`)); words(`csr.nature.${n}`, w.csr?.[0]); words(`csr.reason.${n}`, w.csr?.[1]);
    // Gratuity: the provision without leave, which is a sixth of it. What the cost did not add was paid.
    const held = m => sum(is('IA_EL027', 'IA_EL048'), m, -1), leave = m => Math.round(held(m) / 6), owed = m => held(m) - leave(m), booked = at(`gratuity.booked.${n}`), interest = Math.round(owed(n + 1) * 0.071), lost = at(`gratuity.oci-booked.${n}`);
    put(`gratuity.interest.${n}`, interest); put(`gratuity.service.${n}`, booked - interest); put(`gratuity.rates.${n}`, Math.round(lost * 0.4)); put(`gratuity.events.${n}`, lost - Math.round(lost * 0.4)); put(`gratuity.others.${n}`, leave(n)); put(`gratuity.paid.${n}`, owed(n + 1) + booked + lost - owed(n)); if (n) put('gratuity.open.1', owed(2));
    for (const [k, v] of [['discount', n ? '7.2%' : '7.1%'], ['growth', '6%'], ['leave', '5%'], ['mortality', 'IALM 2012-14']]) words(`assumptions.${k}.${n}`, v);
    // What was due a year ago is what was paid in the year and what is still due.
    if (T.leasemove) { const own = m => at(`leasemove.close.${m}`), paid = own(1) + at('leasemove.interest.0') - own(0), due = Math.round(own(0) * 1.2), next = Math.round(own(0) * 0.4); put(`leasedue.one.${n}`, n ? paid : next); put(`leasedue.five.${n}`, n ? due : due - next); }
    // The actuary's tables: the obligation after a change, and what is expected to be paid.
    for (const [k, v] of [['discount-up', 0.928], ['discount-down', 1.083], ['growth-up', 1.081], ['growth-down', 0.929]]) put(`sensitivity.${k}.${n}`, Math.round(owed(n) * (v + n * 0.001)));
    for (const [k, v] of [['one', 0.094], ['five', 0.39], ['ten', 0.52], ['later', 0.97]]) put(`payouts.${k}.${n}`, Math.round(owed(n) * (v + n * 0.002)));
    // The allowance by age: debts that are impaired in full, and the rest on debts that are late.
    if (T[`exposure${n}`]) { const held = at(`exposure${n}.held`) || Math.abs(sum(l => /allowance|provision for doubtful/i.test(l.name) && /_AS/.test(l.code), n)), bad = sum(l => /impaired|doubtful/i.test(l.name) && !/provision|allowance|charge/i.test(l.name), n), rest = held - Math.min(bad, held); { const aged = Math.min(worse(n)[0], held - rest); put(`exposure${n}.4.loss`, aged); put(`exposure${n}.3.loss`, held - rest - aged); } put(`exposure${n}.2.loss`, Math.round(rest * 0.6)); put(`exposure${n}.1.loss`, rest - Math.round(rest * 0.6)); }
    put(`fair${n}.a0.l1`, at(`fair${n}.a0.fvtpl`)); { // Borrowings by their terms: ₹ 110 lakh a quarter with interest on what is left; what is on demand counts within the year.
      const owed = sum(l => /^(Term loan|Current maturities of term loan)/.test(l.name), n, -1), demand = sum(l => /^Working capital loan/.test(l.name), n, -1), due = [demand, 0, 0]; let left = owed;
      for (let q = 0; left > 0; q++) { const part = Math.min(left, 110e7); due[q < 4 ? 0 : q < 20 ? 1 : 2] += part + Math.round(left * 0.089 / 4); left -= part; }
      ['one', 'five', 'later'].forEach((c, i) => put(`liquidity${n}.0.${c}`, due[i])); }
    const leased = T[`liquidity${n}`]?.rows.find(r => r.label === 'Lease liabilities')?.cells[0].fact?.split('.')[2]; if (leased) for (const c of ['one', 'five', 'later']) out[`t.liquidity${n}.${leased}.${c}`] = out[`t.leasedue.${c}.${n}`] ?? '0';
    put(`rates.floating.${n}`, at(`rates.all.${n}`)); put(`ratios.bought.${n}`, asks.has(`t.materials.buy.${n}`) ? at(`materials.total.${n}`) - sum(l => /raw material/i.test(l.name) && debit(l), n + 1) + sum(l => /raw material/i.test(l.name) && debit(l), n) : sum(named(/^Purchase|packing materials consumed|^Training material/i), n));
    const placed = m => sum(l => /deposit|mutual fund|investment/i.test(l.name) && debit(l) && !/security|electricity|rent|interest/i.test(l.name), m); put(`ratios.gains.${n}`, sum(l => /^(Interest|Dividend|Fair value gain).*(deposit|bank|mutual|invest)/i.test(l.name) && !debit(l), n, -1)); put(`ratios.invested.${n}`, Math.round((placed(n) + placed(n + 1)) / 2) || 100);
    // What is due, came in and went out: contracts, provisions, capital grants and funds.
    put(`contracts.earned.${n}`, sum(is('IA_EL031', 'IA_EL046'), n + 1, -1)); const less = Math.round(at(`price.revenue.${n}`) * 0.004); put(`price.less.${n}`, less); put(`price.contract.${n}`, at(`price.revenue.${n}`) + less);
    const claims = sum(named(/^Warranty claims/), n), set = m => sum(named(/^Provision for warranty/), m, -1); put(`provmove.added.${n}`, claims); put(`provmove.used.${n}`, set(n + 1) + claims - set(n)); if (n) put('provmove.open.1', set(2));
    const grant = m => sum(is('TR_EL020'), m, -1), grew = grant(n) - grant(n + 1); put(`grants.received.${n}`, Math.max(grew, 0)); put(`grants.released.${n}`, Math.max(-grew, 0)); if (n) put('grants.open.1', grant(2));
    for (const k of [...asks].filter(k => k.startsWith(`t.funds${n}.`) && k.endsWith('.out'))) { const c = k.split('.')[2], codes = c === 'TR_EL001' ? ['TR_EL001', 'TR_EL027'] : c === 'kept' ? ['TR_EL029'] : [c], had = m => sum(is(...codes), m, -1), moved = had(n) - had(n + 1); if (n) put(`funds1.${c}.open`, had(2)); put(`funds${n}.${c}.in`, Math.max(moved, 0)); put(`funds${n}.${c}.out`, Math.max(-moved, 0)); }
    for (const k of [...asks].filter(k => k.startsWith('t.reserve1.') && k.endsWith('.open'))) put(k.slice(2), sum(is(k.split('.')[2]), 2, -1));
    put(`foreign.exports.${n}`, sum(l => /^Sales - export/i.test(l.name), n, -1));
    if (T.finmove1 && n) for (const [r, codes] of [['long', ['IA_EL017', 'IA_EL033']], ['short', ['IA_EL032']], ['lease', ['IA_EL022', 'IA_EL036']], ['interest', ['IA_EL039']]]) put(`finmove1.${r}.open`, sum(is(...codes), 2, -1));
  });
  if (T.leasemove) { const m = (r, n) => at(`leasemove.${r}.${n}`), open = sum(is('IA_EL022', 'IA_EL036'), 2, -1); put('leasemove.open.1', open); put('leasemove.paid.0', m('close', 1) + m('interest', 0) - m('close', 0)); put('leasemove.paid.1', open + m('interest', 1) - m('close', 1)); }
  if (T.losses) {
    const cost = y.pack.cfs.lines.find(l => l.key === 'cf.credit-loss') || {}, now = cost.cy || 0, was = cost.py || 0;
    put('losses.charge.0', now); put('losses.used.0', now - at('losses.close.0') + at('losses.close.1')); put('losses.charge.1', was); put('losses.open.1', at('losses.close.1') - was);
  }
  if (T.size) { put('size.debt.0', Math.max(...[1, 2].map(n => sum(l => debt.some(d => d.name === l.name), n, -1)))); words('size.status.0', w.size); }
  for (const k of ['credit', 'liquid', 'market']) words(`group-risk.${k}.0`, w.risks?.[k]); for (const k of ['ratio', 'kept']) words(`sharing.${k}.0`, w.sharing?.[k]);
  for (const [k, v] of Object.entries(w.regulatory)) words(`regulatory.${k}.0`, v);
  words('approval.date.0', w.date); words('approval.by.0', w.by); words('provwhy.nature.0', w.warranty);
  words('promise.when.0', 'Couplers, draft gear and wheel sets: at a point in time, when they are handed to the carrier for the customer after inspection. Machining services: when the finished part is returned to the customer, within a few weeks of its receipt.'); words('promise.pay.0', 'Payment is due within 30 to 60 days of the invoice, so no price holds a part for finance. Defective parts are repaired or replaced under a warranty of 24 months, which gives no service of its own and is provided for. There is no right of return.'); words('promise.rest.0', 'Every order is for delivery within a year, so the amount of the orders in hand is not given (Ind AS 115, paragraph 121).');
  words('fairnear.near.0', 'The carrying amounts of items at amortised cost are close to their fair values: trade receivables, bank balances, trade payables and other current items fall due within a short time, and the loans carry rates that follow the rate of the bank.');
  if (w.segments) { const [how, big] = w.segments, sold = n => at(`places.sales-all.${n}`), crore = v => `₹ ${(v / 1e7).toLocaleString('en-IN', { minimumFractionDigits: 2, maximumFractionDigits: 2 })} lakh`; words('segments.operating.0', how); words('segments.customers.0', [0, 1].map(i => `${big.cy[i * 2]}: ${crore(sold(0) * big.cy[i * 2 + 1])} (last year ${crore(sold(1) * big.py[i * 2 + 1])})`).join('. ') + '.'); }
  if (T.ratios) {
    const of = (id, n) => ({ stock: sum(l => debit(l) && /inventor|stock|material|work-in-progress|goods|stores/i.test(headName(l.code)) && /^(raw material|work-in-progress|finished goods|stores|stock)/i.test(l.name), n), buyers: sum(l => debit(l) && /^(Sundry debtors|Trade receivables|Fees receivable)/.test(l.name), n), sellers: sum(l => /^(Sundry creditors|Trade payables|Selvam)/.test(l.name), n, -1), equity: sum(l => /^(Equity share capital|Securities premium|General reserve|Profit and loss account|Income and expenditure account|Retained earnings)/.test(l.name), n, -1) })[id];
    for (const r of ['stock', 'buyers', 'sellers', 'equity']) put(`ratios.${r}-open.1`, of(r, 2));
    for (const r of T.ratios.rows) { const k = r.cells.map(c => c.fact || '').find(f => /\.why\d+\.0$/.test(f)), moved = String(r.cells[4]?.text || '').replace(/[(,]/g, ''); if (k && moved && Math.abs(parseFloat(moved)) >= 25) out[k] = given.reasons[Object.keys(given.reasons).find(n => r.label.startsWith(n))]; }
  }
  return out;
}
