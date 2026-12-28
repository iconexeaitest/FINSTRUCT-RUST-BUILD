// What version 4.1 added for a new office: first steps on H1, the way on from M1, the full set on O1, About on H2.
//   node tests/e2e/release.mjs <address> <folder for pictures>
// The program must be new (an empty data folder). It works in the practice office.
import { open, wait } from './chrome.mjs';
import { existsSync, mkdirSync, readFileSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';

const [address, folder] = process.argv.slice(2), out = resolve(folder);
mkdirSync(join(out, 'files'), { recursive: true });
const p = await open(address, { downloads: join(out, 'files') });
const { js, click, until } = p;
let n = 0;
const shot = async name => {
  n++;
  for (const w of [900, 1100, 1280, 1440]) {
    await p.send('Emulation.setDeviceMetricsOverride', { width: w, height: 900, deviceScaleFactor: 1, mobile: false });
    await p.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: w - 5, y: 5 });
    await wait(60);
    if (await js('document.documentElement.scrollWidth>innerWidth+1')) throw new Error(`${name}: wider than ${w}`);
    if (w === 900 || w === 1440) await p.shot(join(out, `${n}-${name}-${w}.png`));
  }
};
const text = t => `document.body.innerText.includes(${JSON.stringify(t)})`;
try {
  await click('[data-practice]');
  await until("S.state?.practice && document.querySelector('.gate-in')", 'the practice office');
  await click('.gate-in button', 'Sign in');
  await until("document.querySelector('.steps1')", 'the first steps');
  await shot('first-steps');
  await click('.steps1 .btn', 'Open the sample company');
  await until("S.screen==='C2'", 'the trial balance of the sample');
  await click('.rail [data-go=H1]');
  await until("document.querySelector('.steps1 li.done')", 'the first step is ticked');
  await shot('first-steps-going-on');
  await click('.steps1 .btn', 'Go on');
  await until("S.screen==='C2'", 'the next step of the sample');
  await click('.cmd .btn.pri');
  await until("S.screen==='M1'", 'the mapping');
  await click('.cmd .more summary');
  await click('.cmd .more .btn', 'Confirm');
  await click('.dlg .btn.pri');
  await js("(async()=>{for(const l of S.y.ledgers.filter(l=>!l.code))await act('confirm',{ids:[l.id],code:l.proposal.code})})()");
  await until(text('Every ledger has its head'), 'the way on');
  await shot('all-confirmed');
  await click('.cmd .btn.pri', 'See the balance sheet');
  await until("S.screen==='F1'", 'the balance sheet');
  await click('.rail [data-go=O1]');
  await click('.cmd .btn.pri', 'Save the full set');
  await shot('full-set');
  await click('.dlg .btn.pri');
  await until(text('files saved'), 'the files', 60000);
  await shot('full-set-saved');
  const [to, ...names] = await js("[$('.dlg .src').textContent, ...$$('.dlg .errs')[0].querySelectorAll('li')].map(e => e.textContent || e)");
  for (const f of names) if (!existsSync(join(to, f))) throw new Error('Not there: ' + f);
  console.log(`${names.length} files in the client's folder`);
  await click('.dlg .ft .btn');
  await js("say('Zenith Traders is out by 45,000. Read a new file',true)");
  await click('.rail [data-go=H2]');
  await click('.strip button', 'About');
  await until(text('Not filled in by the maker yet'), 'the About page');
  await shot('about');
  await click('.pagebody .btn', 'Make a support file');
  await until("document.querySelector('.support')", 'the support file');
  const t = await js("document.querySelector('.support').value");
  if (!t.includes('Read a new file') || /Zenith|45,000/.test(t)) throw new Error('The support file: ' + t);
  await shot('support-file');
  await click('.dlg .btn.pri');
  await wait(800);
  await click('.pagebody .btn', 'Save the list');
  await wait(1200);
  const files = readdirSync(join(out, 'files')), list = files.find(f => f.includes('licences'));
  if (!files.some(f => f.startsWith('FinStruct support')) || !list) throw new Error('Saved: ' + files);
  if (readFileSync(join(out, 'files', list)).length < 1e5) throw new Error('The licences are short');
  if (p.problems.length) throw new Error(p.problems.join('\n'));
  console.log(`${n} stages, no problem`);
} catch (e) {
  console.log(e.message, p.problems);
  await p.shot(join(out, 'error.png'));
  process.exitCode = 1;
}
await p.close();
