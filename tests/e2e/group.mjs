// A group through the screens: four entities, from their files to signed consolidated statements, in both divisions.
//   node tests/e2e/group.mjs <address> <folder for pictures> [1|2]
// The program must be new (an empty data folder). The trial balances come from tests/files/v41/group.py.
import { open, wait } from './chrome.mjs';
import { mkdirSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { answer, answers, answerReports, facts as said, methods, tables } from './group-case.mjs';

const [address, folder, only] = process.argv.slice(2), data = join(dirname(fileURLToPath(import.meta.url)), '../files/v41');
const MAKER = ['Asha Rao', 'prepare-2026'], CHECKER = ['Vikram Shah', 'review-2026x'];
for (const d of only ? [+only] : [1, 2]) await one(d);

async function one(d) {
  const two = d === 2, out = join(resolve(folder), `division-${d}`), files = join(out, 'files');
  mkdirSync(files, { recursive: true });
  const p = await open(address, { downloads: files }), { js, click, type, until } = p, results = [];
  const tail = two ? ' Two' : '', names = { parent: `Udaan Industries${tail} Limited`, sub: `Sterling Components${tail} Private Limited`, abroad: `Falcon Trading${tail} FZE`, goods: 'Industrial goods' };
  let n = 0;
  const check = (stage, expected, found) => { const ok = JSON.stringify(expected) === JSON.stringify(found); results.push({ stage, expected, found, ok }); if (!ok) console.log(`  ${stage}: expected ${JSON.stringify(expected)}, found ${JSON.stringify(found)}`); };
  const quiet = () => js("document.querySelectorAll('.toast').forEach(x=>x.remove())");
  const size = async width => { await p.send('Emulation.setDeviceMetricsOverride', { width, height: 900, deviceScaleFactor: 1, mobile: false }); await wait(150); };
  const shot = async what => { await quiet(); await p.shot(join(out, `${String(++n).padStart(2, '0')}-${what}.png`)); };
  // One screen at the two widths that matter, and nothing beside the edge.
  const both = async what => { for (const w of [900, 1440]) { await size(w); await shot(`${what}-${w}`); check(`${what} fits ${w} px`, true, await js('document.documentElement.scrollWidth<=innerWidth')); } };
  const ok = async () => { await click('.dlg .btn.pri'); await wait(80); await until("!busy"); const e = await js("document.querySelector('.dlg .msg.err:not([hidden])')?.textContent||''"); if (e) throw new Error(e); };
  const to = async s => { await p.idle(); await js(`go('${s}')`); await until(`S.screen==='${s}' && !busy`); };
  const tab = async t => { await click('.strip button', t); await until('!busy'); };
  const signIn = async who => { await until("document.querySelector('.gate-in')"); await type('[name=p]', who[0]); await type('[name=pp]', who[1]); await click('.gate-in .btn.pri'); await until('S.state?.user'); };
  const change = async (who, year, screen) => { await click('.top [data-act=who]'); await ok(); await signIn(who); await js(`openYear(${year},'${screen}')`); await until(`S.screen==='${screen}' && !busy`); };
  const read = async file => { await p.file(join(data, `${file}_${d}.xlsx`), () => click('.cmd .btn.pri')); await until('S.y.pending', 'the file was read'); await click('.cmd .btn', 'Accept'); await until('S.y.ledgers.length && !busy'); await js("(async()=>{for(const l of S.y.ledgers.filter(l=>!l.code))await api('do/confirm',{year:S.y.id,ids:[l.id],code:l.proposal.code});await refresh()})()"); await until('S.y.ledgers.every(l=>l.code) && !busy', 'the heads'); };
  const company = async (name, file) => {
    await js("S.y=null;S.client=null;go('C1')"); await until("document.querySelector('#client [data-first]')");
    await type('#client [name=name]', name); await type('#client [name=entity]', 'COMPANY'); await type('#client [name=division]', two ? 'II' : 'I'); await type('#client [name=year_end]', '2026'); await type('#client [name=unit]', 'lakh');
    await click('.cmd .btn.pri', 'Add client'); await until("S.screen==='C2' && S.y"); await read(file); return js('S.y.id');
  };
  const facts = async (name, map, picks = {}) => {
    await js(`SCREENS.C4.on.edit(S.y.group.parts.find(p=>p.name.startsWith('${name}')).id)`);
    for (const [k, v] of Object.entries(map)) await type(`.dlg [name=${k}]`, v);
    for (const [k, v] of Object.entries(picks)) await type(`.dlg [name=${k}]`, v);
  };
  // The posted entries bring up new questions, so this runs before and after.
  const answerFacts = async () => {
    const open = await js(answer(said(two, names), tables(two, names))); await until('!busy'); writeFileSync(join(out, 'asked.json'), JSON.stringify(await js('window.__open'), null, 1)); return open;
  };
  const figure = (sheet, key) => js(`S.y.pack.${sheet}.lines.find(l=>l.key==='${key}').cy/1e7`);

  try {
    await until("document.querySelector('.gate-in')");
    if (await js("!!document.querySelector('[name=r]')")) { for (const [k, v] of [['p', MAKER[0]], ['pp', MAKER[1]], ['r', CHECKER[0]], ['rp', CHECKER[1]]]) await type(`[name=${k}]`, v); await click('.btn.pri'); await wait(300); }
    await signIn(MAKER);
    const parent = await company(names.parent, 'udaan'), sterling = await company(names.sub, 'sterling');

    // The group: started from the parent, its entities offered by the program.
    await js(`openYear(${parent},'C4')`); await until("S.screen==='C4' && !busy"); await both('start');
    await click('.cmd .btn.pri', 'Start a group'); await until('S.y.group.is && !busy'); const group = await js('S.y.id');
    await click('.cmd .btn', 'Add an entity'); await shot('add'); await ok(); await until('S.y.group.parts.length===2');
    await click('.cmd .btn', 'Add an entity'); await click('.dlg .seg label', 'A company abroad'); await type('.dlg [name=name]', names.abroad); await type('.dlg [name=currency]', 'USD'); await shot('abroad'); await ok(); await until("S.screen==='C2' && !busy");
    const falcon = await js('S.y.id'); await read('falcon');
    await js(`openYear(${group},'C4')`); await until("S.screen==='C4' && !busy"); await click('.cmd .btn', 'Add an entity'); await ok(); await until('S.y.group.parts.length===3');
    await click('.cmd .btn', 'Add an entity'); await click('.dlg .seg label', 'Associate'); await type('.dlg [name=name]', 'Arcadia Fabrics Limited'); await ok(); await until('S.y.group.parts.length===4');
    await both('missing');

    const same = { acquired: '31-03-2025', control: 'Voting rights', policy: 'none: the same policies' };
    await facts('Sterling', { ...same, activity: 'Making of components', shares_held: '48,00,000', proposed: '0', share: '80', cin: 'U00000KA2000PTC000001', caro: 'none' }, { audited: 'ours' }); await shot('facts-subsidiary'); await ok();
    await facts('Falcon', { ...same, activity: 'Trade in industrial goods', shares_held: '4,000', proposed: '0', audit_date: '10-08-2026', share: '100', country: 'United Arab Emirates', auditor: 'Gulf and Partners, Auditors' }, { audited: 'other' }); await ok();
    await facts('Arcadia', { ...same, control: '30% of the votes and one of five seats on its board', activity: 'Making of fabrics', shares_held: '15,00,000', auditor: 'Deshpande and Co', audit_date: '05-08-2026', cin: 'U00000GJ2004PLC000003', share: '30', net: '8,00,00,000', profit: '1,00,00,000', profit_last: '0', caro: 'none' }, { audited: 'other' }); await shot('facts-associate'); await ok();
    await facts('Udaan', { cin: 'U00000KA1990PLC000002', caro: 'none' }); await ok();
    await js("SCREENS.C4.on.aoc()"); for (const k of ['subs_idle', 'subs_sold', 'others_idle', 'others_sold']) await type(`.dlg [name=${k}]`, 'None'); await ok();
    if (!two) { await click('.seg [name=smc] + span, .seg label', 'No'); await until("S.y.group.answers.smc==='no'"); }
    await tab('Rates'); await click('[data-act=rate]'); for (const [k, v] of [['close', '84'], ['average', '82'], ['close_last', '80'], ['date', '80'], ['source', 'Reference rate of the central bank, 31-03-2026']]) await type(`.dlg [name=${k}]`, v); await shot('rates-dialog'); await ok(); await both('rates');

    await tab('Between entities'); await both('offered'); await click('.cmd .btn', 'Pair all'); await until('S.y.group.pairs.length===2 && !busy');
    await click('[data-act=explain]'); await type('.dlg [name=reason]', 'Paid on 31 March, received on 1 April'); await ok(); await both('pairs');
    await tab('Adjustments'); await click('.cmd .btn', 'Profit inside the group'); await type('.dlg [name=title]', 'Goods for resale'); await type('.dlg [name=ledger]', 'Stock-in-trade'); await type('.dlg [name=now]', '20,00,000'); await type('.dlg [name=tax]', '25'); await shot('gain'); await ok();
    check('Nothing is missing', [], await js('S.y.group.needs.map(n=>n.says)'));
    await click('.cmd .btn.pri', 'Add up the group'); await until('S.y.group.in_step && !busy', 'added up');
    await js(`(async()=>{for(const l of S.y.ledgers.filter(l=>!l.code))await api('do/confirm',{year:S.y.id,ids:[l.id],code:'${two ? 'IA_AS049' : 'CO_AS107'}'});await refresh()})()`); await until('S.y.pack && !busy', 'every head');
    await both('drafts'); await click('[data-act=step]'); await shot('step'); await js('shut()'); await tab('Worksheet'); await both('worksheet');

    // Facts and tables of the notes, as a person would answer them for an invented group.
    check('Every question has an answer', [], await answerFacts());
    for (const s of ['F1', 'F2', 'F3', 'N1']) { await to(s); await shot(s); }
    await js(`(async()=>{const M=${JSON.stringify(methods(two))};for(const x of S.y.policies.filter(x=>x.status==='new'&&x.live))await api('do/policy_save',{year:S.y.id,subject:x.subject,title:x.title,text:x.text.replace(/\\[[^\\]]*\\]/g,m=>(M[x.subject]||[]).shift()||m)}).catch(e=>console.log(x.subject+': '+e.message));await refresh()})()`); await until('!busy');
    check('No method left open in a policy', [], await js("S.y.policies.filter(x=>x.live&&(x.status==='new'||/\\[/.test(x.text))).map(x=>x.subject)"));

    await change(CHECKER, group, 'C4'); await tab('Adjustments'); await shot('reviewer'); await click('.cmd .btn.pri', 'Post all'); await until("S.y.entries.every(e=>e.status!=='draft') && !busy");
    await tab('Entities'); while (await js("!!document.querySelector('[data-act=accept]')")) { await click('[data-act=accept]'); await type('.dlg [name=reason]', 'Its audited accounts are signed and agree with this trial balance; its own year here is locked together with that of the parent'); await ok(); await wait(100); await until('!busy'); }
    await both('accepted');
    await js("(async()=>{for(const x of S.y.policies.filter(x=>x.status==='draft'))await api('do/policy_accept',{year:S.y.id,subject:x.subject,accept:true}).catch(e=>console.log(e.message));await refresh()})()"); await until('!busy');
    for (const [s, k, v] of [['bs', 'bs.assets', two ? 2630.3256 : 2625.3256], ['pl', 'pl.pbt', 772], ['pl', 'pl.pat', two ? 598.2584 : 593.2584], ['cfs', 'cf.a', 271], ['cfs', 'cf.fx', 13], ['cfs', 'cf.close', 994]]) check(`${k} as in the key, ₹ lakh`, v, await figure(s, k));
    check('Every proof holds', [], await js('S.y.group.proofs.filter(p=>!p.ok).map(p=>p.label)'));

    // What the auditor answers, then the opinion, the lock and the report.
    check('The policies of a group are among its policies', true, await js("['group-basis','group-goodwill','group-equity','group-abroad'].every(k=>S.y.policies.some(x=>x.subject===k&&x.live&&x.status!=='new'))"));
    await change(MAKER, group, 'C2'); check('A group reads no file of its own', false, await js("[...document.querySelectorAll('.cmd .btn')].some(b=>/file|Tally|Zoho/i.test(b.textContent))"));
    await to('N1'); check('Every question after posting has an answer', [], await answerFacts());
    check('Facts still open', [], await js("[...S.y.asks.filter(a=>(a.value===null&&!a.optional)||a.problem).map(a=>a.key+' '+(a.problem||'')),...S.y.pack.notes.flatMap(n=>n.tables||[]).filter(t=>!t.left_out&&(t.needed>0||t.problem)).map(t=>t.id)]"));
    check('No table left out', [], await js("S.y.pack.notes.flatMap(n=>n.tables||[]).filter(t=>t.left_out).map(t=>t.id)"));
    // The segments opened on N1 and saved untouched stay as they are.
    const lines = "JSON.stringify(S.y.pack.notes.flatMap(n=>n.tables||[]).filter(t=>t.id.startsWith('group-seg')).map(t=>t.rows.map(r=>[r.label,r.cells.map(c=>c.text??c.line.cy)])))", seen = await js(lines);
    await js("SCREENS.N1.on.fill('group-seg')"); await wait(150); await shot('segments'); await ok();
    check('Segments saved untouched are the same', seen, await js(lines));
    check('No word None stands for an answer', [], await js("S.y.asks.filter(a=>String(a.value).trim()==='None').map(a=>a.key)"));
    await to('R2'); await until('S.rep?.of===S.y && !busy');
    const unsaid = await js(answerReports(answers(two, names))); await until('!busy');
    check('No question to the auditor without an answer', [], unsaid);
    writeFileSync(join(out, 'unsaid.json'), JSON.stringify(unsaid, null, 1));
    await to('R2'); await until('S.rep?.of===S.y && !busy'); await both('report');
    writeFileSync(join(out, 'open.json'), JSON.stringify(await js("({gates:S.y.gates.filter(g=>!g.ok&&!g.warn).map(g=>g.label+': '+g.result),open:S.rep.reports.find(r=>r.kind==='auditor').open,board:S.rep.reports.find(r=>r.kind==='board').not_needed})"), null, 1));
    await to('G2'); await shot('checks'); await click('.cmd .btn', 'Send to the reviewer'); await until('S.y.submitted && !busy');
    await change(CHECKER, group, 'R2'); await until('S.rep?.of===S.y && !busy'); await tab('Opinion'); await type('#opinion [name=opinion]', 'unmodified'); await click('.cmd .btn', 'Confirm the opinion'); await ok(); await until('!busy');
    await to('G2'); await click('.cmd .btn', 'Sign and lock'); await ok(); await until('S.y.locked && !busy', 'locked'); await shot('locked');
    await to('R2'); await until('S.rep?.of===S.y && !busy'); await tab('Report'); await quiet(); await click('.cmd .btn', 'Sign the report'); await ok(); await until('!busy'); await shot('report-signed');
    check('The auditor\'s report is signed', true, await js("!!S.rep.reports.find(r=>r.kind==='auditor').signed"));

    await to('O1'); await both('files'); const saved = () => readdirSync(files).filter(f => !f.endsWith('.crdownload') && !f.startsWith('.')).length;
    for (const f of ['statements/xlsx', 'statements/docx', 'statements/pdf', 'group/xlsx', 'aoc1/xlsx', 'aoc1/docx', 'aoc1/pdf', 'auditor/docx', 'auditor/pdf']) {
      if (f === 'auditor/docx') { await p.send('Page.reload'); await wait(500); await until('S.state?.user'); await js(`openYear(${group},'O1')`); await until("S.screen==='O1' && !busy"); }
      const before = saved(); await quiet(); await click(`[data-act=file][data-arg="${f}"]`); for (let i = 0; i < 700 && saved() === before; i++) await wait(60);
      check(`Saved: ${f}`, 1, saved() - before || await js("[...document.querySelectorAll('.toast')].map(t=>t.textContent).join(' ')"));
    }
    // The Board reports on the group in the year of the parent. What it is still asked there is written to board.json.
    await change(MAKER, parent, 'R3'); await until('S.rep?.of===S.y && !busy');
    const left = await js(answerReports(answers(two, names))); await until('!busy');
    writeFileSync(join(out, 'board.json'), JSON.stringify([left, await js("S.rep.reports.find(r=>r.kind==='board')")], null, 1));
    await to('R3'); await both('board');
    check('A reporting pack cannot be signed', true, await js(`api('year/${falcon}').then(y=>y.gates.some(g=>!g.ok&&/eporting pack/.test(g.label)))`));
    check('An entity keeps its own year', true, await js(`api('year/${sterling}').then(y=>!y.group.is&&!y.locked)`));
    check('Errors in the browser', [], p.problems.filter(x => !/status of (400|401|403)/.test(x)));
  } catch (e) {
    await p.shot(join(out, 'failed.png')).catch(() => {});
    results.push({ stage: `Stopped after picture ${n}`, expected: 'the end', found: e.message, ok: false }); console.error(`Division ${d} STOPPED after picture ${n}\n${e.message}\n${p.problems.slice(-6).join('\n')}`);
  } finally { await p.close(); }
  writeFileSync(join(out, 'results.json'), JSON.stringify(results, null, 1));
  const bad = results.filter(r => !r.ok).length;
  console.log(`Division ${d}: ${results.length - bad} of ${results.length} checks passed, ${n} pictures`);
  if (bad) process.exitCode = 1;
}
