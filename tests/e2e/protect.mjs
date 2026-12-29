// Walks what protects the data in a real browser: S1, tab Data protection, the idle lock, the key and the erasure.
//   node tests/e2e/protect.mjs <address> <folder for pictures>
// The program must be new (an empty data folder).
import { open } from './chrome.mjs';
import { mkdirSync } from 'node:fs';
import { join, resolve } from 'node:path';

const [address, folder] = process.argv.slice(2);
const out = resolve(folder);
mkdirSync(out, { recursive: true });
const p = await open(address);
const { js, click, type, until } = p;
let n = 0;
const shot = async name => { await js("document.querySelectorAll('.toast').forEach(x=>x.remove())"); await p.shot(join(out, `${String(++n).padStart(2, '0')}-${name}.png`)); };
const is = async (code, want, what) => { const got = await js(code); if (JSON.stringify(got) !== JSON.stringify(want)) throw new Error(`${what}: wanted ${JSON.stringify(want)}, got ${JSON.stringify(got)}`); };
const said = text => until(`[...document.querySelectorAll('.toast')].some(t => t.textContent.includes(${JSON.stringify(text)}))`, `message "${text}"`);
const told = text => until(`document.querySelector('.dlg .msg.err:not([hidden])')?.textContent.includes(${JSON.stringify(text)})`, `the dialog says "${text}"`);
const goTo = async r => { await click(`.rail [data-go=${r}]`); await until(`S.screen==='${r}'`); };
const tab = t => click('.strip button', t);
const signIn = async who => { await type('[name=p]', who[0]); await type('[name=pp]', who[1]); await click('.gate-in .btn.pri'); await until('S.state.user'); };
const signOut = async () => { await click('.top [data-act=who]'); await click('.dlg .btn.pri'); await until("document.querySelector('.gate-in')"); };
const size = (width, height) => p.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
const choose = (name, value) => js(`document.querySelector('[name=${name}][value=${value}]').click()`);
const MAKER = ['Asha Rao', 'prepare-2026'], CHECKER = ['Vikram Shah', 'review-2026x'];

try {
  await until("document.querySelector('.gate-in')");
  // The practice office says that it is not for a real client.
  await click('[data-practice="1"]'); await until('S.state.practice'); await click('[data-enter=Preparer]'); await until('S.state.user');
  await click('.steps1 .btn', 'Go on'); await until("S.screen==='M1'"); await js("go('C2')"); await until("S.screen==='C2'");
  await until("document.body.innerText.includes('Do not use a real client here')"); await shot('practice');
  await size(900, 800); await is("document.querySelector('.cmd .must').getBoundingClientRect().width>100", true, 'the warning stays on a narrow screen'); await shot('practice-900'); await size(1440, 900);
  await signOut(); await click('[data-practice=""]'); await until('!S.state.practice');

  for (const [k, v] of [['p', MAKER[0]], ['pp', MAKER[1]], ['r', CHECKER[0]], ['rp', CHECKER[1]]]) await type(`[name=${k}]`, v);
  await click('.btn.pri'); await said('Both people are saved');
  await signIn(MAKER);
  await js("(async()=>{const y=(await api('do/sample',{})).year;await openYear(y,'C2')})()"); await until('S.y.ledgers.length===92');
  await shot('import');

  // Nobody at the desk: the screen closes by itself, with an open dialog and what was typed in it.
  await js("dialog('Something not saved','<input name=x value=Secret>','Save',async()=>{});used=Date.now()-29*60000;idleLock()");
  await until("S.state.user&&document.querySelector('.dlg')", 'one minute is left');
  await js('used=Date.now()-30*60000;idleLock()');
  await until("document.querySelector('.gate-in')&&!S.state.user"); await said('Signed out after 30 minutes');
  await is("[S.y,!!document.querySelector('.dlg,.scrim'),document.body.innerHTML.includes('Meridian'),document.body.innerHTML.includes('Secret')]", [null, false, false, false], 'nothing of the client is left');
  await is("fetch('/api/year/1').then(r=>r.status)", 401, 'the server is closed too'); await shot('idle-lock');

  // A preparer reads the page and changes nothing.
  await signIn(MAKER); await goTo('S1'); await tab('Data protection'); await until('S.guards&&!busy');
  await is("document.querySelectorAll('[name=bk],[data-act=bk_drop]').length+(document.querySelector('[name=keep_copy]').disabled?0:1)", 0, 'only the reviewer changes it');
  await signOut(); await signIn(CHECKER); await goTo('S1'); await tab('Data protection'); await until('S.guards&&!busy');
  await is("S.guards.list.find(r=>r.key==='storage').state.includes('AES-256')", true, 'the cipher in force');
  await shot('protection');
  await js("document.querySelector('.pagebody').scrollTop=520"); await shot('protection-options');
  await js("document.querySelector('.pagebody').scrollTop=99999"); await shot('protection-office');
  await size(900, 800); await js("document.querySelector('.pagebody').scrollTop=0"); await shot('protection-900');
  await js("document.querySelector('.pagebody').scrollTop=620"); await shot('protection-options-900');
  await is("[...document.querySelectorAll('.work *')].filter(e=>e.scrollWidth>e.clientWidth+2&&getComputedStyle(e).overflowX==='visible'&&e.clientWidth>0&&getComputedStyle(e).display!=='inline').map(e=>e.className||e.tagName).slice(0,5)", [], 'nothing runs out of its place at 900 px');
  await size(1440, 900);

  // Another computer for Tally: refused without a reason, then marked wherever it is used.
  await choose('tally_lan', 'true'); await click('.cmd .btn.pri'); await said('Give the reason');
  await type('[name=tally_why]', 'Tally runs on the server in the locked room'); await choose('keep_copy', 'false'); await type('[name=retention]', '8');
  await click('.cmd .btn.pri'); await said('Settings saved');
  await tab('Tally and Zoho'); await type('[name=tally_host]', '192.168.1.20'); await click('[data-act=tally]'); await said('Save the settings first');
  await click('.cmd .btn.pri'); await said('Settings saved');
  await tab('Data protection'); await until('S.guards&&!busy'); await is("S.guards.list.find(r=>r.key==='transit').ok", false, 'it is marked on the page'); await is('S.state.office.settings.retention', 8, 'the years');
  // The key of an AI service waits for the settings that say whose it is.
  await tab('AI corner'); await choose('mode', 'local'); await until("!document.querySelector('[data-ai]').hidden"); await type('[name=address]', 'http://192.168.1.30:11434/v1'); await type('[name=model]', 'small');
  await click('[data-act=ai_key]'); await said('Save the settings first'); await click('.cmd .btn.pri'); await said('starts with https');
  await js("S.draft=null;draw()");

  // Backups, and the key.
  await tab('Office and security'); await click('[data-act=backup]'); await said('Backed up'); await js("new Promise(r=>setTimeout(r,1100))"); await click('[data-act=backup]'); await said('Backed up');
  await js("document.querySelector('[data-act=recovery]').scrollIntoView({block:'center'})"); await click('[data-act=recovery]'); await type('.dlg [name=password]', 'not mine'); await click('.dlg .btn.pri'); await told('present password is wrong'); await shot('recovery-asks');
  await type('.dlg [name=password]', CHECKER[1]); await click('.dlg .btn.pri'); await until("document.querySelector('.dlg .mono')"); const old = await js("document.querySelector('.dlg .mono').textContent.trim()"); await click('.dlg .btn.pri');
  await click('[data-act=rekey]'); await shot('change-key'); await type('.dlg [name=password]', CHECKER[1]); await click('.dlg .btn.pri'); await until("document.querySelector('.dlg .mono')", 'the new key'); 
  await is(`/^[0-9a-f]{64}$/.test(document.querySelector('.dlg .mono').textContent.trim())&&document.querySelector('.dlg .mono').textContent.trim()!==${JSON.stringify(old)}`, true, 'another key'); await click('.dlg .btn.pri');
  await is('S.state.audit_ok&&S.state.clients.length', 1, 'the data is open under the new key');
  await tab('Data protection'); await until('S.guards&&!busy'); await is("S.guards.list.find(r=>r.key==='key').state.includes('Last changed')", true, 'the page knows of it');
  await js("document.querySelector('[data-act=bk_test]').scrollIntoView({block:'center'})"); await click('[data-act=bk_test]'); await said('This backup is whole. Clients 1,'); await shot('backups');
  const had = await js('S.guards.backups.length'); await click('[name=bk]'); await click('[data-act=bk_drop]'); await click('.dlg .btn.pri'); await said('Deleted'); await until('S.guards&&!busy'); await is('S.guards.backups.length', had - 1, 'one less');
  await tab('Change log'); await until("document.body.innerText.includes('Client opened')"); await is("document.body.innerText.includes('Encryption key changed')", true, 'the reviewer reads it'); await shot('who-came-in');

  // The erasure waits for the name, the reason and the years.
  await goTo('H1'); await shot('home'); await js("SCREENS.H1.open(S.state.clients[0].id)"); await until('S.y'); await js("go('C1')"); await until("S.screen==='C1'");
  await click('.cmd .more summary'); await click('.cmd [data-act=erase]'); await type('.dlg [name=name]', 'Meridian'); await type('.dlg [name=reason]', 'The engagement has ended'); await click('.dlg .btn.pri'); await told('exactly as it stands'); await shot('erase');
  await type('.dlg [name=name]', await js('S.y.client.name')); await click('.dlg .btn.pri'); await told('is kept until'); await js('shut()');
  // The answer of a real erasure, which needs a client whose last work is years ago, is tested in crates/app/tests/protect.rs.
  await js("window.realApi=api;api=async(p,b)=>p==='do/client_erase'?{folder:'D:\\\\Clients\\\\Meridian Home Appliances Limited (sample)',backups:['D:\\\\Backups\\\\FinStruct 2026-12-28 101500 daily.db'],problem:null}:realApi(p,b)");
  await click('.cmd .more summary'); await click('.cmd [data-act=erase]'); await type('.dlg [name=name]', 'x'); await type('.dlg [name=reason]', 'x'); await click('.dlg .btn.pri'); await until("document.querySelector('.dlg').innerText.includes('The client is erased')"); await shot('erased');
  await js('api=realApi;shut()');

  // Tally on another computer is said to be so where it is used.
  await signOut(); await signIn(MAKER); await js("(async()=>openYear(S.state.years[0].id,'C2'))()"); await until("S.screen==='C2'&&S.y");
  await js("S.y.pending=null;draw()"); await click('.cmd .btn', 'From Tally'); await until("document.querySelector('.dlg').innerText.includes('Not encrypted on the network')"); await shot('tally-plain'); await js('shut()');

  const bad = p.problems.filter(x => !/status of (400|401|403)/.test(x));
  if (bad.length) throw new Error('Browser errors: ' + bad.join('\n'));
  console.log(`Passed. ${n} pictures in ${out}`);
} catch (e) {
  await p.shot(join(out, 'failed.png'));
  console.error('FAILED after picture', n, '\n' + e.message, p.problems); process.exitCode = 1;
} finally { await p.close(); }
