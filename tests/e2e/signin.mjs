// Walks every way into the program in a real browser: the practice office, the first start, a changed password and a
// forgotten one.
//   node tests/e2e/signin.mjs <address> <folder for pictures>
// The program must be new (an empty data folder).
import { open, wait } from './chrome.mjs';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

const [address, folder] = process.argv.slice(2);
const out = resolve(folder);
mkdirSync(out, { recursive: true });
const p = await open(address), stages = [];
const { js, click, type, key, until } = p;
const shot = async (name, text) => { await js("document.querySelectorAll('.toast').forEach(x=>x.remove())"); const file = `${String(stages.length + 1).padStart(2, '0')}-${name}.png`; await p.shot(join(out, file)); stages.push({ file, text }); };
const is = async (code, want, what) => { const got = await js(code); if (JSON.stringify(got) !== JSON.stringify(want)) throw new Error(`${what}: wanted ${JSON.stringify(want)}, got ${JSON.stringify(got)}`); };
const said = text => until(`[...document.querySelectorAll('.toast')].some(t => t.textContent.includes(${JSON.stringify(text)}))`, `message "${text}"`);
const told = (where, text) => until(`(document.querySelector('${where} .msg:not([hidden])')||{textContent:''}).textContent.includes(${JSON.stringify(text)})`, `the message "${text}"`);
const signIn = async (name, password) => { await type('.gate-in [name=p]', name); await type('.gate-in [name=pp]', password); await click('.gate-in .btn.pri', 'Sign in'); };
const signOut = async () => { await click('.top [data-act=who]'); await click('.dlg .btn.pri', 'Sign out'); await until("document.querySelector('.gate-in')&&!S.state.user"); };
const fill = async fields => { for (const [n, v] of Object.entries(fields)) await type(`.dlg [name=${n}]`, v); };
const fits = async what => {
  for (const [width, height] of [[900, 640], [1100, 700], [1440, 900]]) {
    await p.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
    await wait(40);
    const bad = await js("[...document.querySelectorAll('.gate-in form,.dlg,.top')].filter(e=>e.scrollWidth>e.clientWidth+1).map(e=>e.className||e.tagName)");
    if (bad.length) throw new Error(`${what} at ${width} px runs over: ${bad}`);
  }
};

try {
  await until("document.querySelector('.gate-in')");
  await fits('first start'); await shot('first-start', 'The first start. To try the program, open the practice office. To work, set up the two people.');

  // The practice office.
  await click('[data-practice="1"]'); await until('S.state.practice');
  await fits('practice sign-in'); await shot('practice', 'The practice office shows its two sign-ins and enters with one click.');
  await click('[data-enter=Preparer]'); await until('S.state.user');
  await is('[S.state.user.role,document.querySelector(".chip.practice").textContent]', ['preparer', 'Practice office'], 'signed in to the practice office');
  await js("(async()=>{const y=(await api('do/sample',{})).year;await api('do/tb_accept',{year:y});await openYear(y,'M1')})()"); await until("S.screen==='M1'");
  await fits('practice screens'); await shot('practice-work', 'Inside, every screen says that this is the practice office.');
  await click('.top [data-act=who]'); await is("!!document.querySelector('[data-change]')", false, 'no password to change here'); await key('Escape');
  await signOut(); await click('[data-enter=Reviewer]'); await until("S.state.user&&S.state.user.role==='reviewer'"); await signOut();
  await click('[data-practice=""]'); await until('!S.state.practice&&S.state.setup');

  // The own office.
  for (const [n, v] of [['p', 'Asha Rao'], ['pp', 'Prepare@2026'], ['r', 'Vikram Shah'], ['rp', 'review-2026x']]) await type(`[name=${n}]`, v);
  await click('.btn.pri', 'Save and start'); await told('.gate-in', 'belongs to the practice office');
  await type('[name=pp]', 'prepare-2026'); await click('.btn.pri', 'Save and start'); await until('!S.state.setup');
  await is("['Asha Rao','Vikram Shah'].every(n=>document.querySelector('.gate-in').textContent.includes(n))", true, 'the names are shown');
  await signIn('Preparer', 'Prepare@2026'); await told('.gate-in', 'sign-in of the practice office');
  await fits('sign-in'); await shot('sign-in', 'The sign-in screen names the two people. The practice sign-ins do not open your own office.');
  await signIn('Vikram Shah', 'review-2026x'); await until('S.state.user');
  await is('S.state.clients.length', 0, 'nothing came over from the practice office');

  // Change the password.
  await click('.top [data-act=who]'); await click('[data-change]');
  await fill({ old: 'review-2026x', a: 'review-2027x', b: 'review-2027y' }); await click('.dlg .btn.pri', 'Save'); await told('.dlg', 'not the same');
  await fill({ old: 'wrong-one-26', b: 'review-2027x' }); await click('.dlg .btn.pri', 'Save'); await told('.dlg', 'present password is wrong');
  await shot('change-password', 'Each person can change the own password. The present one is asked for.');
  await fill({ old: 'review-2026x' }); await click('.dlg .btn.pri', 'Save'); await said('Your password is changed');

  // The recovery key, then a forgotten password.
  await js("document.querySelectorAll('.toast').forEach(x=>x.remove())"); await click('.rail [data-go=S1]'); await until("S.screen==='S1'"); await click('.strip button', 'Office and security'); await click('[data-act=recovery]');
  await fill({ password: 'review-2027x' }); await click('.dlg .btn.pri', 'Show');
  await until("document.querySelector('.dlg .mono')"); const recovery = await js("document.querySelector('.dlg .mono').textContent.trim()"); await key('Escape');
  if (!/^[0-9a-f]{64}$/.test(recovery)) throw new Error('The recovery key is not shown');
  await signOut(); await signIn('Vikram Shah', 'review-2026x'); await told('.gate-in', 'name or the password is wrong');
  await click('[data-forgot]'); await fits('forgotten password'); await type('.dlg [name=name]', 'Asha Rao');
  await fill({ key: '0'.repeat(64), a: 'prepare-2027', b: 'prepare-2027' }); await click('.dlg .btn.pri', 'Save'); await told('.dlg', 'recovery key is wrong');
  await shot('forgotten', 'A forgotten password: the recovery key allows a new one for either person.');
  await fill({ key: recovery }); await click('.dlg .btn.pri', 'Save'); await said('The new password is saved');
  await signIn('Asha Rao', 'prepare-2027'); await until("S.state.user&&S.state.user.role==='preparer'"); await signOut();
  await signIn('Vikram Shah', 'review-2027x'); await until("S.state.user&&S.state.user.role==='reviewer'"); await is('S.state.audit_ok', true, 'the audit chain');

  const bad = p.problems.filter(x => !/status of (400|401|403)/.test(x));
  if (bad.length) throw new Error('Browser errors: ' + bad.join('\n'));
  writeFileSync(join(out, 'stages.json'), JSON.stringify(stages, null, 1));
  console.log(`Passed. ${stages.length} pictures in ${out}`);
} catch (e) {
  await p.shot(join(out, 'failed.png'));
  console.error('FAILED after picture', stages.length, '\n' + e.message, p.problems); process.exitCode = 1;
} finally { await p.close(); }
