// The practice office as a new user finds it: every sample client opens with its trial balance, for both people, and
// reaches a balance sheet that agrees.
//   node tests/e2e/samples.mjs <address> <folder for pictures>
import { open, wait } from './chrome.mjs';
import { mkdirSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const [address, folder] = process.argv.slice(2), out = resolve(folder);
// The heads of the answer key, for a ledger on which the agents leave the choice to a person.
const KEY = Object.fromEntries(Object.values(JSON.parse(readFileSync(join(dirname(fileURLToPath(import.meta.url)), '../files/v4/key.json')))).flatMap(c => c.ledgers.map(l => [c.name + '|' + l.name, l.code])));
mkdirSync(out, { recursive: true });
const p = await open(address, { downloads: out }), { js, click, until } = p;
let n = 0;
const shot = async name => { await js("document.querySelectorAll('.toast').forEach(x=>x.remove())"); await wait(60); await p.shot(join(out, `${++n}-${name}.png`)); };
const need = async (code, what) => { if (!await js(code)) throw new Error(what); };
try {
  await click('[data-practice="1"]'); await until("S.state?.practice && document.querySelector('.gate-in')", 'the practice office'); await shot('practice-office');
  await click('[data-enter=Reviewer]'); await until('S.state.user');
  await need("S.state.clients.length===7 && S.state.years.every(y=>y.stage==='mapping')", 'the reviewer sees seven clients with figures'); await shot('home-reviewer');
  await click('.top [data-act=who]'); await click('.dlg .btn.pri'); await until("document.querySelector('.gate-in')");
  await click('[data-enter=Preparer]'); await until('S.state.user'); await shot('home-preparer');
  for (const { id, client } of await js('S.state.years.map(y=>({id:y.id,client:y.client}))')) {
    await js("go('H1')"); await until("S.screen==='H1' && !busy");
    const name = await js(`S.state.clients.find(c=>c.id===${client}).name`), kind = await js(`S.state.clients.find(c=>c.id===${client}).category`);
    await js(`SCREENS.H1.open(${client})`); await until("S.screen==='M1' && !busy", name);
    await js("go('C2')"); await until("S.screen==='C2' && !busy");
    const rows = await js("document.querySelectorAll('.work tbody tr').length"), held = await js('S.y.ledgers.length');
    if (held < 30 || rows < held) throw new Error(`${name}: ${rows} rows shown of ${held}`);
    await shot(`${kind}-trial-balance`);
    const key = Object.fromEntries(Object.entries(KEY).filter(([k]) => k.startsWith(name.replace(' (sample)', '|'))).map(([k, v]) => [k.split('|')[1], v]));
    await js(`(async()=>{const key=${JSON.stringify(key)};await api('do/confirm_agreed',{year:${id}});const v=await api('year/${id}');for(const l of v.ledgers.filter(l=>!l.code))await api('do/confirm',{year:${id},ids:[l.id],code:key[l.name]||l.proposal.code||l.proposal.votes[0].code});await openYear(${id},'F1')})()`);
    await until("S.screen==='F1' && !busy && S.y.ledgers.every(l=>l.code)", 'the balance sheet of ' + name);
    await shot(`${kind}-balance-sheet`);
    // The two sides of the balance sheet, and last year's, as the server worked them out.
    const checks = await js("S.y.gates.map(g=>({t:g.label||g.t||g.text||g.name,ok:g.ok,r:g.result}))"), broken = checks.filter(c => !c.ok && /balance sheet|trial balance/i.test(c.t));
    if (broken.length) throw new Error(`${name}: ${JSON.stringify(broken)}`);
    console.log(`${name}: ${held} ledgers. ${checks.filter(c => c.ok).map(c => c.t).join(', ')}`);
  }
  if (p.problems.length) throw new Error(p.problems.join('\n'));
  console.log(`Passed. ${n} pictures in ${out}`);
} catch (e) { console.log(e.message); await p.shot(join(out, 'failed.png')); process.exitCode = 1; }
await p.close?.();
process.exit();
