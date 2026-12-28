// Walks the office's own due dates, the agent that looks for changed ones, and what the program has learnt.
//   FINSTRUCT_PAGES_STANDIN=http://127.0.0.1:7852 cargo run -p finstruct        (an empty data folder)
//   PAGES_PORT=7852 node tests/e2e/learn.mjs <address> <folder for pictures>
// No site is read: this script answers in their place with made-up pages.
import { open } from './chrome.mjs';
import { mkdirSync, readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { join, resolve } from 'node:path';

const [address, folder] = process.argv.slice(2);
const out = resolve(folder);
mkdirSync(out, { recursive: true });
const asked = [];
const made = readFileSync(new URL('../../crates/connect/tests/pages/registrar.html', import.meta.url));
const site = createServer((q, r) => {
  asked.push(q.url);
  if (q.url.startsWith('/www.mca')) { r.writeHead(403); return r.end(); }
  r.writeHead(200, { 'content-type': 'text/html' });
  r.end(q.url.startsWith('/www.gst') ? made : '<p>Welcome</p>');
}).listen(+process.env.PAGES_PORT || 7852, '127.0.0.1');
const p = await open(address);
const { js, click, type, until } = p;
let n = 0;
const size = (width, height) => p.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
const inside = () => js("[...document.querySelectorAll('.work *,.dlg *')].filter(e=>e.scrollWidth>e.clientWidth+2&&getComputedStyle(e).overflowX==='visible'&&e.clientWidth>0&&getComputedStyle(e).display!=='inline'&&e.offsetParent).map(e=>(e.className||e.tagName)+': '+e.textContent.slice(0,40)).slice(0,5)");
const shot = async name => {
  await js("document.querySelectorAll('.toast').forEach(x=>x.remove())");
  n++;
  for (const [w, h] of [[1440, 900], [900, 800]]) {
    await size(w, h); await p.shot(join(out, `${String(n).padStart(2, '0')}-${name}-${w}.png`));
    const off = await inside(); if (off.length) throw new Error(`${name} at ${w} px runs out of its place: ${off.join(' | ')}`);
  }
  await size(1440, 900);
};
const is = async (code, want, what) => { const got = await js(code); if (JSON.stringify(got) !== JSON.stringify(want)) throw new Error(`${what}: wanted ${JSON.stringify(want)}, got ${JSON.stringify(got)}`); };
const said = text => until(`[...document.querySelectorAll('.toast')].some(t => t.textContent.includes(${JSON.stringify(text)}))`, `message "${text}"`);
const told = text => until(`document.querySelector('.dlg')?.innerText.includes(${JSON.stringify(text)})`, `the dialog says "${text}"`);
const goTo = async r => { await click(`.rail [data-go=${r}]`); await until(`S.screen==='${r}'`); };
const tab = t => click('.strip button', t);
const signIn = async who => { await type('[name=p]', who[0]); await type('[name=pp]', who[1]); await click('.gate-in .btn.pri'); await until('S.state.user'); };
const signOut = async () => { await click('.top [data-act=who]'); await click('.dlg .btn.pri'); await until("document.querySelector('.gate-in')"); };
const pick = (name, value) => js(`(()=>{const e=document.querySelector('.dlg [name=${name}][value=${value}]')||document.querySelector('.dlg [name=${name}]');if(e.type==='radio')e.click();else{e.value='${value}';e.dispatchEvent(new Event('change',{bubbles:true}))}})()`);
const back = id => js(`(async()=>{await openYear(${id},'R1')})()`);
const MAKER = ['Asha Rao', 'prepare-2026'], CHECKER = ['Vikram Shah', 'review-2026x'];
const dates = async y => { await back(y); await until('S.rep&&S.rep.of===S.y'); await tab('Dates'); await until("document.querySelector('[data-full=\"Dates under the law\"]')||document.body.innerText.includes('Annual general meeting')"); };

try {
  await until("document.querySelector('.gate-in')");
  for (const [k, v] of [['p', MAKER[0]], ['pp', MAKER[1]], ['r', CHECKER[0]], ['rp', CHECKER[1]]]) await type(`[name=${k}]`, v);
  await click('.btn.pri'); await said('Both people are saved');
  await signIn(MAKER);
  await js("(async()=>{const y=(await api('do/sample',{})).year;await api('do/tb_accept',{year:y});await openYear(y,'M1')})()"); await until("S.screen==='M1'");
  const y = await js('S.y.id');

  // A head that the agents did not propose is offered as a lesson, and the preparer cannot approve it.
  await js("(async()=>{const l=S.y.ledgers.find(l=>!l.code&&l.proposal?.hold);S.sel.M1=String(l.id);const c=l.proposal.votes[0]?.code||l.proposal.code;await confirmHeads([l.id],c)})()");
  await js("(async()=>{await api('do/confirm_agreed',{year:S.y.id});for(let i=0;i<9;i++){const v=await api('year/'+S.y.id);const l=v.ledgers.find(l=>!l.code);if(!l)break;await api('do/confirm',{year:S.y.id,ids:[l.id],code:l.proposal.code||l.proposal.votes[0].code})}await refresh()})()");
  await is('S.state.lessons.some(l=>l.kind==="map"&&l.status==="offered")', true, 'a lesson is offered');
  await goTo('G1'); await tab('What it has learnt'); await until("document.body.innerText.includes('Waits for the reviewer')");
  await is("document.querySelectorAll('[data-act=lesson_yes]').length", 0, 'the preparer approves nothing'); await shot('learnt-preparer');

  // The office's own dates.
  await dates(y); await shot('dates');
  await click('[data-act=date_change][data-arg=aoc4]'); await shot('change');
  await click('.dlg .btn.pri'); await told('is needed');
  const next = await js('S.y.year_end+1');
  await type('.dlg [name=date]', `28-02-${next}`); await type('.dlg [name=source]', 'Invented circular 12'); await click('.dlg .btn.pri'); await said('counts when the reviewer approves');
  await until('S.rep.of===S.y'); await click('[data-act=date_add]'); await pick('how', 'yearly'); await pick('scope', 'office'); await until("!document.querySelector('[data-kinds]').hidden"); await shot('own-date');
  for (const [k, v] of [['what', 'Stock statement for the bank'], ['law', 'Sanction letter'], ['day', '31-12'], ['source', 'The bank']]) await type(`.dlg [name=${k}]`, v);
  await click('.dlg .btn.pri'); await said('counts when the reviewer approves'); await until("S.rep.of===S.y&&document.body.innerText.includes('Stock statement for the bank')"); await shot('dates-waiting');
  // The agent is off, and a pasted text is read all the same.
  await click('[data-act=date_look]'); await told('Reading a site is off'); await shot('look-off'); await click('.dlg [data-shut]');
  await signOut();

  await signIn(CHECKER); await goTo('S1'); await tab('Tally and Zoho'); await js("document.querySelector('[name=look_dates][value=true]').click()"); await js("document.querySelector('.pagebody').scrollTop=99999"); await shot('settings'); await click('[data-act=save]'); await said('Settings saved');
  await dates(y); await js("document.querySelector('[data-act=date_yes]').scrollIntoView({block:'center'})"); await shot('dates-reviewer');
  await click('[data-act=date_yes]'); await said('Approved'); await until("S.rep.of===S.y&&S.rep.dates.find(d=>d.id==='aoc4').changes[0]?.status==='approved'");
  await is("S.rep.dates.find(d=>d.id==='aoc4').due!==null", true, 'the day of the program stays');
  await signOut();

  await signIn(MAKER); await dates(y); await click('[data-act=date_look]'); await shot('look');
  await pick('page', 'mca'); await click('.dlg .btn.pri'); await told('lets no program read it'); await shot('look-refused');
  await pick('page', 'gst'); await click('.dlg .btn.pri'); await told('What the page says'); await shot('found');
  await is(`(${JSON.stringify(asked)}).every(u=>!/meridian|sample/i.test(u))`, true, 'no client leaves');
  await click('.dlg [data-act=found_take]'); await told('New last day'); await is("val(document.querySelector('.dlg'),'source')", 'General Circular 99/2026', 'the number is read'); await shot('take-over');
  await click('.dlg .btn.pri'); await said('counts when the reviewer approves');

  // What the assistant does not know goes to the office.
  await goTo('H2'); await until('HELP.all'); await type('[data-ask]', 'Which courier brings the vouchers of the Hosur godown?'); await click('[data-act=ask]'); await until("document.body.innerText.includes('Ask the office to answer it')"); await shot('unknown');
  await click('[data-act=askoffice]'); await said('Kept.');
  await goTo('G1'); await tab('What it has learnt'); await click('[data-act=lesson_answer]'); await pick('scope', 'office'); await shot('answer'); await pick('scope', 'one');
  await type('.dlg [name=answer]', 'The Monday courier.'); await click('.dlg .btn.pri'); await said('when the reviewer approves it');
  await signOut();

  await signIn(CHECKER); await js(`(async()=>openYear(${y},'G1'))()`); await until("S.screen==='G1'"); await tab('What it has learnt'); await shot('learnt-reviewer');
  while (await js("!!document.querySelector('[data-act=lesson_yes]')")) { const k = await js("document.querySelectorAll('[data-act=lesson_yes]').length"); await click('[data-act=lesson_yes]'); await until(`document.querySelectorAll('[data-act=lesson_yes]').length<${k}`); }
  await shot('learnt-in-use');
  await is("S.state.lessons.every(l=>l.status==='approved')", true, 'all are in use');
  await click('[data-act=lesson_pause]'); await said('Paused'); await click('[data-act=lesson_forget]'); await told('keeps only its number'); await click('.dlg .btn.pri'); await said('Forgotten');
  await is("S.y.ledgers.every(l=>l.by)&&S.y.entries.length===0", true, 'no lesson confirmed or posted anything');
  console.log(`done, ${n} screens in two widths`);
} catch (e) { await p.shot(join(out, 'failed.png')); console.error(e.message); process.exitCode = 1; } finally { await p.close?.(); site.close(); }
