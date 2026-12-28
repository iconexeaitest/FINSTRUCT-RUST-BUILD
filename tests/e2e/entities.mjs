// Ten kinds of client, each from its trial balance to signed statements, reports and files, through the screens.
//   node tests/e2e/entities.mjs <address> <folder for pictures> [case]
// The program must be new (an empty data folder) or hold only other cases of this walk. The trial balances, the answer
// key and the assumed dates come from tests/files/v4. SCALE=2 gives sharp pictures. Every comparison goes to
// results.json in the folder of its case: a wrong figure is written down and the walk goes on.
import { open, wait } from './chrome.mjs';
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
const BLANKS = { company_indas: ['sensitivity', 'payouts'] };
const FIRM = { firm: 'Sample & Associates', firm_no: '000000S', place: 'Bengaluru', signer: 'A. Partner', member_no: '000000' };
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
      await js("(t=>{t.value=t.value.replace(/\\[straight line.*?\\]/,'straight line').replace(/\\[first in.*?\\]/,'weighted average').replace(/\\[say which.*?\\]/,'none').replace(/\\[the useful.*?\\]/,'the useful lives that the management expects').replace(/\\[an actuarial.*?\\]/,'an actuarial valuation').replace(/\\[fair value.*?\\]/,'fair value').replace(/\\[treated.*?\\]/,'treated as deferred income')})(document.querySelector('#policy textarea'))");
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
    await to('N1'); await shot('facts-open'); await facts();
    await is('Receipts and payments offered', cashBook, "S.y.pack.notes.some(n=>(n.tables||[]).some(t=>t.id==='receipts'))");
    await tables();
    // Remuneration and interest credited to partners are not cash. A person moves them out of the capital brought in.
    const credited = !NO_CASH_FLOW[name] ? (c.partners || []).reduce((a, x) => a + x.amounts[2] + x.amounts[3], 0) : 0;
    if (credited) { await js(`act('reclass_add',{from:'cf.fin.funds',to:'cf.noncash',amount:'${rupees(credited)}',description:'Remuneration and interest credited to partners',reason:'Credited to the current accounts, not paid'},'Moved')`); await until('S.y.pack.cfs.lines.some(l=>l.key==="cf.noncash"&&l.cy) && !busy'); await js("act('fact',{key:'py:cf.noncash',value:'0'},'Saved')"); await until("S.y.asks.some(a=>a.key==='py:cf.noncash'&&a.value!==null) && !busy"); }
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

  /* The boxes under Facts to enter. Last year's cash flow is assumed, and made to end at the opening cash. */
  async function facts() {
    const y1 = await js("({asks:S.y.asks.map(a=>({key:a.key,kind:a.kind,why:a.why,optional:a.optional,value:a.value})),tax:(l=>(l.find(x=>x.key==='pl.pat').py-(l.find(x=>x.key==='pl.pbt')?.py??l.find(x=>x.key==='pl.pat').py)))(S.y.pack.pl.lines),capital:S.y.ledgers.filter(l=>/share capital/i.test(l.name)).reduce((a,l)=>[a[0]-l.cy,a[1]-l.py],[0,0]),open:S.y.pack.cfs.lines.find(l=>l.key==='cf.open')?.cy||0})");
    const kind = { TRUST: 'a public charitable trust', NPO: 'a society registered for charitable objects', AOP_BOI: 'an association of persons', LLP: 'a limited liability partnership', PARTNERSHIP: 'a partnership firm', PROPRIETORSHIP: 'a proprietary concern' }[c.entity] || (c.public ? 'a public company incorporated in India' : 'a private company incorporated in India');
    const given = {
      'note.corporate': `${c.name} is ${kind}. It ${c.nature}. This is an invented client.`, 'note.policies': 'The statements are prepared on the historical cost basis, on accrual.', 'note.contingent': 'Nil',
      'note.shares': 'There is one class of equity shares of ₹ 10 each. Each holder has one vote for each share.', 'eps.shares.cy': String(y1.capital[0] / 1000), 'eps.shares.py': String(y1.capital[1] / 1000), 'dividend.cy': '0', 'dividend.py': '0',
      ...Object.fromEntries(Object.entries(c.opening_equity).map(([k, v]) => [`py:soce.${k}.open`, rupees(v)])), 'py:cf.tax': rupees(y1.tax), 'py:cf.open': rupees(Math.round(y1.open * 0.9)),
    };
    for (const a of y1.asks.filter(a => a.value === null && !a.optional && !(a.key in given))) { const m = / gives (\(?)([\d,.]+)/.exec(a.why); given[a.key] = m ? (m[1] ? '-' : '') + m[2].replace(/\.$/, '') : a.kind === 'text' ? 'Nil' : '0'; }
    if (given['py:cf.finance-costs'] && +given['py:cf.finance-costs'].replace(/,/g, '')) given['py:cf.fin.costs'] = '-' + given['py:cf.finance-costs'];
    const enter = async map => { await js(`(m=>{for(const b of document.querySelectorAll('#facts .factbox')){const v=m[b.dataset.key];if(v!==undefined)b.querySelector('[data-v]').value=v}})(${JSON.stringify(map)})`); await quiet(); await click('.cmd .btn.pri', 'Save all on this page'); await said('saved'); await until('!busy'); };
    await tab('Facts to enter'); await enter(given);
    const gap = await js("(l=>l.length?l.find(x=>x.key==='cf.open').cy-(l.find(x=>x.key==='cf.close').py??0):0)(S.y.pack.cfs.lines)");
    // What last year's column cannot give is assumed: assets bought, debts and stock that grew, and loans repaid.
    if (gap) {
      const has = y1.asks.map(a => a.key).filter(k => /^py:cf\.(wc|inv|fin)\./.test(k)), pick = r => has.find(k => r.test(k));
      const parts = (gap < 0 ? [[/inv\.ppe|inv\.purchase|inv\.fixed/, 45], [/fin\.(long|borrow|repay|short|loan)/, 20], [/wc\.receivables/, 15], [/wc\.inventories/, 12], [/wc\.other-assets/, 8]] : [[/fin\.(funds|long|borrow|short|loan)/, 60], [/wc\.other-liabilities/, 15], [/wc\.payables/, 25]]).map(([r, w]) => [pick(r), w]).filter(([k]) => k);
      if (!parts.length) parts.push([pick(/wc\.payables/) || has[0], 1]);
      let left = gap; const all = parts.reduce((a, [, w]) => a + w, 0), map = {};
      parts.forEach(([k, w], n) => { const v = n === parts.length - 1 ? left : Math.round(gap * w / all / 1e5) * 1e5; left -= v; map[k] = rupees(v); });
      await tab('Facts entered'); await enter(map);
    }
    await is('Last year\'s cash flow ends at the opening cash', !NO_CASH_FLOW[name] || null, NO_CASH_FLOW[name] ? 'null' : "(l=>l.find(x=>x.key==='cf.open').cy===l.find(x=>x.key==='cf.close').py)(S.y.pack.cfs.lines)");
  }

  /* Each placeholder through its own dialog. The cells are worked out so that the table agrees with the books. */
  async function tables() {
    const cells = await js(`(${records})(${JSON.stringify({ partners: c.partners || [], cash_book: c.cash_book || {}, small: c.small, director: c.name })})`);
    const list = () => js("S.y.pack.notes.flatMap(n=>n.tables||[]).filter(t=>!t.left_out&&(t.needed>0||t.problem)).map(t=>({id:t.id,list:t.list?.key||null,cols:t.list?.cols||null}))");
    let first = true;
    // The second round is for the reasons that a ratio asks for once it is worked out.
    for (let round = 0; round < 2; round++) for (const t of await list()) {
      if ((BLANKS[name] || []).includes(t.id)) continue;
      await js(`SCREENS.N1.on.open('${t.id}')`); await until(`document.querySelector('#place [data-t="${t.id}"]')`);
      if (t.list && !(t.list in cells)) { await click(`#place [data-t="${t.id}"] [data-act=skip]`); await type('.dlg textarea', 'There is none this year'); await ok(); await until("!document.querySelector('.dlg') && !busy"); continue; }
      await click(`#place [data-t="${t.id}"] [data-act=fill]`); await until("document.querySelector('.dlg')");
      if (t.list) await js(`(rows=>{const f=document.querySelector('.dlg');while(f.querySelectorAll('.fillt tbody:last-of-type tr').length<rows.length)f.querySelector('[data-more]').click();const trs=[...f.querySelectorAll('.fillt tbody:last-of-type tr')];rows.forEach((r,i)=>{trs[i].querySelector('[data-n]').value=r[0];[...trs[i].querySelectorAll('[data-c]')].forEach((x,k)=>x.value=r[k+1]??'')})})(${JSON.stringify(cells[t.list])})`);
      else { await js(`(m=>{for(const x of document.querySelectorAll('.dlg [data-k]'))if(x.dataset.k in m)x.value=m[x.dataset.k];else if('t' in x.dataset&&!x.value&&x.dataset.k.includes('.why'))x.value='Change in volumes and in the loan balance'})(${JSON.stringify(cells)})`); await click('.dlg [data-nil]'); }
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

/* Runs in the page. Works out the cells of each note table from the figures that the program shows beside them. */
function records(given) {
  const y = S.y, out = {}, money = v => (v < 0 ? '-' : '') + Math.floor(Math.abs(v) / 100) + '.' + String(Math.abs(v) % 100).padStart(2, '0');
  const T = Object.fromEntries(y.pack.notes.flatMap(n => n.tables || []).map(t => [t.id, t])), cell = {}, asks = new Set();
  for (const t of Object.values(T)) for (const r of t.rows) for (const c of r.cells) { if (c.fact) asks.add(c.fact); if (c.is === 'figure' && c.line.key) cell[c.line.key] = c.line.cy; }
  const at = k => cell['t.' + k] || 0, put = (k, v) => { if (asks.has('t.' + k)) out['t.' + k] = money(v); }, count = (k, v) => { if (asks.has('t.' + k)) out['t.' + k] = String(v); }, words = (k, v) => { if (asks.has('t.' + k)) out['t.' + k] = v; };
  const lines = [...y.ledgers, ...y.entries.filter(e => e.status === 'posted').flatMap(e => e.lines)], sum = (test, n, k = 1) => lines.filter(test).reduce((a, l) => a + k * (n ? l.py : l.cy), 0);
  const both = f => [0, 1].forEach(f);
  // Fixed assets: what was bought and sold is taken from the gross amounts, and depreciation is shared by gross amount.
  const kind = { ppe: l => !/right-of-use|mortisation/i.test(l.name), rou: l => /right-of-use/i.test(l.name), intangible: l => /mortisation/i.test(l.name) };
  for (const id of Object.keys(kind)) if (T[id]) {
    const classes = [...new Set([...asks].filter(k => k.startsWith(`t.${id}.gross0.`)).map(k => k.split('.').pop()))], g = n => classes.map(c => at(`${id}.gross${n}.${c}`)), g1 = g(1), g2 = g(2), all = g1.reduce((a, v) => a + v, 0);
    const wore = n => sum(l => kind[id](l) && /^(Depreciation|Amortisation)/.test(l.name), n), dep = n => sum(l => kind[id](l) && /^Accumulated/.test(l.name), n, -1);
    const land = classes.map(c => /freehold|^Land$/i.test(headName(c)) || /_AS001$/.test(c) && id === 'ppe');
    // What last year's cash flow paid for assets was added last year.
    const flow = y.pack.cfs.lines.find(l => l.key === 'cf.inv.ppe')?.py, bought = id === 'ppe' ? Math.max(-(flow || 0), 0) : 0, ends = classes.findLastIndex((c, i) => !land[i]), base1 = g1.reduce((a, v, i) => a + (land[i] ? 0 : v), 0); let rest = bought;
    classes.forEach((c, i) => { const v = land[i] ? 0 : i === ends ? rest : Math.round(bought * g1[i] / base1); rest -= v; put(`${id}.add1.${c}`, v); put(`${id}.gross0.${c}`, g1[i] - v); put(`${id}.add2.${c}`, Math.max(g2[i] - g1[i], 0)); put(`${id}.less2.${c}`, Math.max(g1[i] - g2[i], 0)); });
    const shareOf = (row, amount) => { const base = g1.reduce((a, v, i) => a + (land[i] ? 0 : v), 0), last = classes.findLastIndex((c, i) => !land[i]); let left = amount; classes.forEach((c, i) => { const v = land[i] ? 0 : i === last ? left : Math.round(amount * g1[i] / base); left -= v; put(`${id}.${row}.${c}`, v); }); };
    shareOf('charge1', wore(1)); shareOf('charge2', wore(0)); shareOf('dep0', dep(1) - wore(1)); shareOf('back2', dep(1) + wore(0) - dep(0));
  }
  both(n => { put(`cwip.going${n}.0`, at(`cwip.all${n}.total`)); const mse = at(`msmed.payables.${n}`), rest = at(`payables${n}.all.total`) - mse; put(`payables${n}.mse0.1`, mse); put(`payables${n}.others0.1`, rest - Math.round(rest / 10)); put(`payables${n}.others0.2`, Math.round(rest / 10)); });
  both(n => { const bad = sum(l => /impaired|doubtful/i.test(l.name) && !/provision|allowance|charge/i.test(l.name), n), good = at(`receivables${n}.all.total`) - bad; const old = sum(l => /debtors - more than six months/i.test(l.name), n) || Math.round(good / 10); put(`receivables${n}.good0.1`, good - old); put(`receivables${n}.good0.2`, old); put(`receivables${n}.impaired0.4`, bad); });
  if (given.small) both(n => { const owed = sum(l => /^Interest payable to MSME/.test(l.name), n, -1); put(`msmed.interest.${n}`, owed); put(`msmed.accrued.${n}`, owed); });
  if (T.shares) {
    const s = [at('shares.close.a0') / 1000, at('shares.close.a1') / 1000];
    both(n => { count(`shares.authorised.n${n}`, Math.max(...s) * 2); put(`shares.authorised.a${n}`, Math.max(...s) * 2000); });
    count('shares.open.n1', s[1]); put('shares.open.a1', at('shares.close.a1')); count('shares.issue.n0', s[0] - s[1]); put('shares.issue.a0', at('shares.close.a0') - at('shares.close.a1'));
    const held = f => s.map(v => String(Math.round(v * f)));
    out['list.holders'] = [['First Promoter', ...held(0.6)], ['Second Promoter', ...held(0.4)]]; out['list.promoters'] = out['list.holders'];
  }
  const line = (l, ...more) => [l.name, ...more, money(-l.cy), money(-l.py)], codes = new Set(y.pack.notes.filter(n => /borrowings$/i.test(n.title)).flatMap(n => n.lines.map(l => l.key.split('.').pop())));
  if (T.terms) out['list.terms'] = y.ledgers.filter(l => codes.has(l.code) && (l.cy || l.py)).map(l => line(l, /overdraft|cash credit/i.test(l.name) ? 'Working capital' : 'Loan', '9.50% a year', 'As agreed with the lender', /unsecured|director/i.test(l.name) ? 'None' : 'Charge on assets'));
  if (T.partners) out['list.partners'] = given.partners.map(x => [x.name, ...x.amounts.map(money)]);
  if (T.parties) {
    const owed = y.ledgers.filter(l => /from director/i.test(l.name)), pay = y.ledgers.filter(l => /directors remuneration|working partners/i.test(l.name));
    out['list.parties'] = owed.length || pay.length ? [[owed[0]?.name.split(' - ')[1] || 'Partners', owed.length ? 'Director' : 'Key managers']] : [['Managing director', 'Key manager']];
    if (pay.length) out['list.dealings'] = pay.map(l => [out['list.parties'][0][0], 'Remuneration', money(l.cy), money(l.py)]);
    if (owed.length) out['list.owed'] = owed.map(l => [l.name.split(' - ')[1], 'Loan taken', money(-l.cy), money(-l.py)]);
  }
  for (const [k, v] of Object.entries(given.cash_book)) put(`receipts.${k}.0`, v);
  if (T.receipts) {
    // Last year is assumed: every line at nine tenths of this year, and the main receipt makes it end at the cash in the books.
    const aop = 'AO_RP002' in given.cash_book, rp = aop ? 'AO_RP' : 'TR_RP', main = `${rp}${aop ? '002' : '005'}`, paid = k => +k.slice(5) >= (aop ? 6 : 9);
    const closed = at(`receipts.${rp}${aop ? '012' : '015'}.1`), open = Math.round(closed * 0.9); let need = closed - open;
    for (const [k, v] of Object.entries(given.cash_book)) if (k !== main) { const paidFor = k === (aop ? 'AO_RP009' : 'TR_RP012') && y.pack.cfs.lines.find(l => l.key === 'cf.inv.ppe')?.py; const was = paidFor ? -paidFor : Math.round(v * 0.9 / 1e5) * 1e5; need += paid(k) ? was : -was; put(`receipts.${k}.1`, was); }
    put(`receipts.${rp}001.1`, open); put(`receipts.${main}.1`, need);
  }
  if (T.dtl) { const [was, now] = [at('dtl.total.0'), at('dtl.total.3')]; out['list.dtl'] = [['Property, plant and equipment', money(was), money(now - was - at('dtl.total.2')), money(at('dtl.total.2'))]]; }
  if (T.materials) { put('materials.open.1', -at('materials.close.1')); put('materials.buy.0', at('materials.total.0') - at('materials.open.0') - at('materials.close.0')); put('materials.buy.1', at('materials.total.1')); }
  if (T.inventories) {
    const kinds = [...asks].filter(k => k.startsWith('t.inventories.open-')).map(k => k.split('.')[2].slice(5));
    let left = at('inventories.total.1') - kinds.reduce((a, c) => a + at(`inventories.close-${c}.1`), 0);
    kinds.forEach((c, i) => { const v = i === kinds.length - 1 ? left : -at(`inventories.close-${c}.1`); left -= v; put(`inventories.open-${c}.1`, v); });
  }
  both(n => {
    for (const [id, a, b] of [['repairs', 'plant', 'buildings'], ['auditor', 'audit', 'tax']]) { const v = at(`${id}.total.${n}`), x = Math.round(v * 0.7); put(`${id}.${a}.${n}`, x); put(`${id}.${b}.${n}`, v - x); }
    const rate = Math.round(at(`tax.pbt.${n}`) * 0.25168); put(`tax.rate.${n}`, rate); put(`tax.disallowed.${n}`, at(`tax.total.${n}`) - rate - at(`tax.earlier.${n}`));
    put(`csr.required.${n}`, at(`csr.charged.${n}`)); put(`csr.spent.${n}`, at(`csr.charged.${n}`));
    const booked = at(`gratuity.booked.${n}`), interest = Math.round(booked * 0.3); put(`gratuity.interest.${n}`, interest); put(`gratuity.service.${n}`, booked - interest); put(`gratuity.events.${n}`, at(`gratuity.oci-booked.${n}`));
    for (const [k, v] of [['discount', '7.1%'], ['growth', '6%'], ['leave', '5%'], ['mortality', 'IALM 2012-14']]) words(`assumptions.${k}.${n}`, v);
    const lease = at(`leasemove.close.${n}`); put(`leasedue.one.${n}`, Math.round(lease * 0.4)); put(`leasedue.five.${n}`, Math.round(lease * 0.8));
    put(`fair${n}.a0.l1`, at(`fair${n}.a0.fvtpl`)); for (const r of [0, 1]) { const v = at(`liquidity${n}.${r}.carried`); put(`liquidity${n}.${r}.one`, Math.round(v * 0.6)); put(`liquidity${n}.${r}.five`, Math.round(v * 0.5)); }
    const leased = T[`liquidity${n}`]?.rows.find(r => r.label === 'Lease liabilities')?.cells[0].fact?.split('.')[2]; if (leased) for (const c of ['one', 'five', 'later']) out[`t.liquidity${n}.${leased}.${c}`] = out[`t.leasedue.${c}.${n}`] ?? '0';
    put(`rates.floating.${n}`, at(`rates.all.${n}`)); put(`ratios.bought.${n}`, sum(l => /^Purchase/i.test(l.name) || /consumed$/i.test(l.name), n)); put(`ratios.gains.${n}`, sum(l => /^(Interest|Dividend).*(deposit|bank|mutual|invest)/i.test(l.name) && l.cy < 0, n, -1)); put(`ratios.invested.${n}`, sum(l => /deposit|mutual fund|investment/i.test(l.name) && l.cy > 0 && !/security/i.test(l.name), n) || 100);
  });
  put('gratuity.open.1', sum(l => /provision for gratuity/i.test(l.name), 1, -1));
  if (T.leasemove) { const m = (r, n) => at(`leasemove.${r}.${n}`), move = m('close', 1) + m('interest', 0) - m('close', 0); put('leasemove.open.1', m('close', 1) - m('interest', 1)); put('leasemove.paid.0', Math.max(move, 0)); put('leasemove.new.0', Math.max(-move, 0)); }
  if (T.losses) {
    const cost = y.pack.cfs.lines.find(l => l.key === 'cf.credit-loss') || {}, now = cost.cy || 0, was = cost.py || 0;
    put('losses.charge.0', now); put('losses.used.0', now - at('losses.close.0') + at('losses.close.1')); put('losses.charge.1', was); put('losses.open.1', at('losses.close.1') - was);
  }
  if (T.ratios) { for (const r of ['stock', 'buyers', 'sellers', 'equity']) put(`ratios.${r}-open.1`, at(`ratios.${r}.1`)); }
  return out;
}
