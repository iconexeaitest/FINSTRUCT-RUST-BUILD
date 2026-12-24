// Takes the pictures of the Help screen, with invented clients, and tries the help card, the assistant and the preparation run.
//   node tests/e2e/help.mjs <address> [<folder for the pictures of the help>, or ui/help]
//   LOOK=<folder> also keeps what the help itself looks like at 900 and 1,440 px.
// The program must be new (an empty data folder). Build it again afterwards, because the pictures stand inside it.
import { open, wait } from './chrome.mjs';
import { mkdirSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = p => fileURLToPath(new URL(p, import.meta.url));
const [address, folder = here('../../ui/help')] = process.argv.slice(2), out = resolve(folder), look = process.env.LOOK;
mkdirSync(out, { recursive: true }); if (look) mkdirSync(look, { recursive: true });
const p = await open(address, { width: 1280, height: 800 }), made = new Set();
const { js, click, type, key, until } = p;
const width = (w, height = 800) => p.send('Emulation.setDeviceMetricsOverride', { width: w, height, deviceScaleFactor: 1, mobile: false });
const calm = () => js("document.querySelectorAll('.toast').forEach(x=>x.remove());hintOff();document.activeElement?.blur()");
// Nothing but the screen: no message, no help card and no pointer over the menu.
const picture = async name => {
  await p.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 700, y: 60 }); await calm(); await wait(250);
  const { data } = await p.send('Page.captureScreenshot', { format: 'webp', quality: 78 });
  writeFileSync(join(out, name), Buffer.from(data, 'base64')); made.add(name);
};
const seen = async name => { if (look) await p.shot(join(look, name + '.png')); };
const must = async (code, what) => { if (!await js(code)) throw new Error('Not so: ' + what); };
const tab = t => click('.strip button', t);
const goTo = async r => { await js(`go('${r}')`); await until(`S.screen==='${r}'`); if (/^R/.test(r)) await until('S.rep?.of===S.y && !busy'); };
const confirmAll = () => js("(async()=>{for(const l of S.y.ledgers.filter(l=>!l.code))await api('do/confirm',{year:S.y.id,ids:[l.id],code:(l.proposal.votes.find(v=>v.agent==='F')||{}).code||l.proposal.code});await refresh()})()");
const CLIENTS = {
  'company-as': ['div1', 'Kaveri Fabricators Private Limited'], section8: ['div1', 'Udaya Skills Foundation'], llp: ['llp', 'Nilgiri Advisory LLP'],
  partnership: ['part', 'Gupta Traders'], trust: ['npo', 'Vidya Education Trust'], npo: ['npo', 'Sahyadri Arts Society'], aop: ['aop', 'Lakeview Residents Association'], proprietor: ['prop', 'Anand Medicals'],
};

try {
  await until("document.querySelector('.gate-in')");
  for (const [n, v] of [['p', 'Asha Rao'], ['pp', 'prepare-2026'], ['r', 'Vikram Shah'], ['rp', 'review-2026x']]) await type(`[name=${n}]`, v);
  await click('.btn.pri'); await until('!S.state.setup');
  await type('[name=p]', 'Asha Rao'); await type('[name=pp]', 'prepare-2026'); await click('.gate-in .btn.pri'); await until('S.state.user');
  const help = await js("api('help')");

  // One picture for each step of a walk that names one. The own step of a format is a note or a statement.
  const walk = async (w, on) => {
    for (const s of w.steps.filter(s => s.picture && s.screen !== 'M1')) {
      await goTo(s.screen);
      if (s.screen === 'R1') await tab('Dates');
      if (s.screen === 'N1') {
        // The account of each partner, or receipts and payments; a section 8 company has neither and shows its notes.
        if (await js(`S.y.pack.notes.some(n=>(n.tables||[]).some(t=>t.id==='${on}'))`)) await js(`SCREENS.N1.on.open('${on}')`); else await tab('Notes');
      }
      await picture(s.picture);
    }
  };

  // The sample company under Ind AS goes through every screen.
  await goTo('H1'); await click('.btn', 'Open the sample company'); await until("S.y && S.screen==='C2'");
  await until('S.y.ledgers.length || S.y.pending');
  if (await js('!!S.y.pending')) { await click('.btn.pri', 'Accept'); await until("S.screen==='M1'"); }
  await goTo('M1'); await wait(3600); await picture('screen-M1.webp'); await picture('walk-company-indas-M1.webp');
  await confirmAll(); await until('S.y.pack');
  await walk(help.walks.find(w => w.key === 'company-indas'));

  // The preparation run: proposals only, and a person takes them.
  await goTo('G1'); await tab('Prepared for you'); await picture('screen-G1.webp');
  for (const w of [900, 1440]) { await width(w, 900); await seen('prepared-' + w); } await width(1280);
  const before = await js("S.y.prepared.proposals.length");
  await must("S.y.entries.length===0 && !S.y.submitted", 'the run posted nothing');
  await js("[...document.querySelectorAll('.work tr')].find(r=>r.textContent.includes('Open the working')).querySelector('[data-act=take]').click()");
  await until(`S.y.prepared.proposals.length===${before - 1}`, 'a proposal taken is gone');
  await goTo('G1'); await js("[...document.querySelectorAll('.work tr')].find(r=>r.textContent.includes('wrong side')).querySelector('[data-act=take]').click()");
  await until("document.querySelector('.dlg')"); await seen('take-an-entry'); await click('.dlg .btn.pri'); await until("S.y.entries.some(e=>e.status==='draft')");
  await click('.cmd .btn.pri', 'Prepare again').catch(async () => { await goTo('G1'); await tab('Prepared for you'); await click('.cmd .btn.pri', 'Prepare again'); });
  await until("document.body.innerText.includes('Prepared again')");

  // The other clients, one of each kind in the walks.
  for (const w of help.walks.filter(w => CLIENTS[w.key])) {
    const [file, name] = CLIENTS[w.key];
    await goTo('H1'); await click('.btn.pri', 'New client');
    await type('[name=name]', name); await type('[name=entity]', w.entity); if (await js("!!document.querySelector('[name=division]')")) await type('[name=division]', 'I');
    await type('[name=year_end]', '2026'); await click('.btn.pri', 'Add client'); await until("S.screen==='C2'");
    await p.file(join(here('../data/formats/'), `${file}_two_years.csv`), () => click('.cmd .btn.pri')); await until('S.y.pending');
    await click('.btn.pri', 'Accept'); await until("S.screen==='M1'"); await wait(3600); await picture(`walk-${w.key}-M1.webp`);
    await confirmAll(); await until('S.y.pack'); await walk(w, ['partnership', 'llp'].includes(w.key) ? 'partners' : 'receipts');
  }

  // Every screen, with the sample company.
  await js("openYear(S.state.years.find(y=>/Sample|Kaveri Eng/i.test((S.state.clients.find(c=>c.id===y.client)||{}).name||y.name||'')).id,'F1')").catch(() => {});
  if (await js("S.y.kind!=='div2'")) { await goTo('H1'); await js("(async()=>{for(const y of S.state.years){await openYear(y.id,'F1');if(S.y.kind==='div2')return}})()"); }
  await must("S.y.kind==='div2'", 'the sample company is open');
  const all = await js("screens()");
  for (const r of all.filter(r => !['M1', 'G1', 'H2'].includes(r))) {
    await goTo(r); if (r === 'N1') await tab('Notes'); if (r === 'R2') await tab('Report'); await picture(`screen-${r}.webp`);
  }

  // The help card: by keyboard and by pointer, inside the window at every width, and gone with Esc.
  await goTo('F1');
  for (const w of [900, 1100, 1280, 1440]) {
    await width(w, 900); await wait(80);
    for (const r of ['H1', 'N1', 'G2', 'H2']) {
      await js(`hintOff()`); await key('Tab').catch(() => {});
      await js(`document.querySelector('.rail [data-go=${r}]').focus({focusVisible:true})`); await until("document.querySelector('#hint')", `the card of ${r} at ${w}`);
      await must("(()=>{const r=document.querySelector('#hint').getBoundingClientRect();return r.left>=0&&r.top>=0&&r.right<=innerWidth&&r.bottom<=innerHeight&&r.left>=document.querySelector('.rail').getBoundingClientRect().right})()", `the card of ${r} fits at ${w} px`);
      if (r === 'N1' || r === 'H2') await seen(`card-${r}-${w}`);
    }
    await must("document.querySelector('.ri[aria-describedby=hint]')?.dataset.go==='H2'", 'the menu line names its card');
    await key('Escape'); await must("!document.querySelector('#hint') && S.screen==='F1'", 'Esc closes the card and nothing else');
  }
  await js('document.activeElement.blur()');
  const at = await js("(()=>{const r=document.querySelector('.rail [data-go=M2]').getBoundingClientRect();return [r.x+20,r.y+r.height/2]})()");
  await p.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: at[0], y: at[1] }); await wait(200); await must("!document.querySelector('#hint')", 'no card at once');
  await until("document.querySelector('#hint')?.textContent.includes('Adjustments')", 'the card after a moment');
  await p.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 700, y: 400 }); await until("!document.querySelector('#hint')", 'the card goes with the pointer');

  // F1 on a screen, then its help.
  await width(1280); await key('F1'); await click('.dlg .btn', 'Help for this screen'); await until("S.screen==='H2' && document.querySelector('#note').textContent.includes('Balance sheet')", 'the help of the screen');
  await picture('screen-H2.webp');
  for (const w of [900, 1440]) { await width(w, 900); await seen('help-' + w); await tab('A full year'); await seen('walks-' + w); await tab('Screens'); }

  // The assistant names its source, and says when it does not know.
  for (const [q, want] of [['How do I post an entry?', 'Source: Help, M2'], ['How much are the trade receivables?', 'Figure in the statements'], ['Who won the cricket match?', 'I do not know']]) {
    await type('[data-ask]', q); await key('Enter'); await until(`document.querySelector('.pagebody')?.innerText.includes(${JSON.stringify(want)})`, q); await seen('ask-' + want.split(' ')[0].replace(':', ''));
  }
  for (const w of [900, 1100, 1280, 1440]) { await width(w, 900); await must("[...document.querySelectorAll('.pagebody,.cmd')].every(e=>e.scrollWidth<=e.clientWidth+1)", `the answer fits at ${w} px`); }
  await goTo('R1'); await tab('Dates');
  for (const w of [900, 1440]) { await width(w, 900); await seen('dates-' + w); }

  // Every picture that the help names, and no other.
  const named = new Set([...Object.values(help.screens).map(s => s.picture), ...help.walks.flatMap(w => w.steps.map(s => s.picture).filter(Boolean))]);
  const missing = [...named].filter(n => !made.has(n)); if (missing.length) throw new Error('No picture for ' + missing.join(', '));
  for (const f of readdirSync(out)) if (f.endsWith('.webp') && !named.has(f)) rmSync(join(out, f));
  if (p.problems.length) throw new Error('Browser errors: ' + p.problems.join('\n'));
  console.log(`Passed. ${made.size} pictures in ${out}`);
} catch (e) {
  if (look) await p.shot(join(look, 'failed.png')); console.error('FAILED after picture', made.size, '\n' + e.message, p.problems); process.exitCode = 1;
} finally { await p.close(); }
