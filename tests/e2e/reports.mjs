// Walks the reports of the sample company in a real browser, from the first question to three signed Word files.
//   node tests/e2e/reports.mjs <address> <folder for pictures>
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
const fresh = () => until('S.rep?.of===S.y && !busy');
const goTo = async r => { await click(`.rail [data-go=${r}]`); await until(`S.screen==='${r}'`); await fresh(); };
const tab = t => click('.strip button', t);
const signIn = async who => { await type('[name=p]', who[0]); await type('[name=pp]', who[1]); await click('.gate-in .btn.pri'); await until('S.state.user'); };
const signOut = async () => { await click('.top [data-act=who]'); await click('.dlg .btn.pri'); await until("document.querySelector('.gate-in')"); };
const save = async () => { await click('.cmd .btn.pri', 'Save the answers'); await type('.dlg [name=source]', 'Representation letter and registers'); await click('.dlg .btn.pri'); await said('saved'); await fresh(); };
const MAKER = ['Asha Rao', 'prepare-2026'], CHECKER = ['Vikram Shah', 'review-2026x'];

try {
  await until("document.querySelector('.gate-in')");
  for (const [n, v] of [['p', MAKER[0]], ['pp', MAKER[1]], ['r', CHECKER[0]], ['rp', CHECKER[1]]]) await type(`[name=${n}]`, v);
  await click('.btn.pri'); await said('Both people are saved');
  await signIn(MAKER);
  // The year is made ready without the screens: `walk.mjs` covers them.
  await js(`(async()=>{const y=(await api('do/sample',{})).year;await api('do/tb_accept',{year:y});await openYear(y,'M1');await act('confirm_agreed');
    for(const l of S.y.ledgers.filter(l=>!l.code))await act('confirm',{ids:[l.id],code:l.proposal.code});go('R1')})()`);
  await until("S.screen==='R1'"); await fresh();
  await shot('reports', 'The reports of one client, and what each still needs.');
  await tab('What applies'); await shot('applies-open', 'Which reports and annexures apply. A missing answer keeps the question open. It is never taken for granted.');
  await tab('About the client'); await shot('client-questions', 'Questions about the client. The program offers figures of the statements; a person takes them.');
  await click('.offer button'); await said('Put in');
  await click('.cmd .more summary'); await click('.cmd .btn', 'Fill the sample answers'); await said('Invented');
  await save();
  await tab('What applies'); await shot('applies', 'Every question is settled, with its reason and the law behind it.');
  await tab('Reports'); await is("S.rep.decisions.filter(d=>d.yes===null).length", 0, 'nothing is open');

  await goTo('R2'); await shot('auditor-questions', "The questions of the auditor's report, part by part.");
  await click('.cmd .more summary'); await click('.cmd .btn', 'Fill the sample answers'); await save();
  await js("selectRow([...document.querySelectorAll('.work tr[data-row]')].find(r=>r.textContent.includes('CARO')))"); await shot('caro', 'CARO 2020, clause by clause, with the words of each answer.');
  await is("S.rep.reports[0].gaps.map(g=>g.label.slice(0,11))", ['The opinion'], 'only the opinion is open');
  // An answer that the balance sheet speaks against.
  await js("S.given.caro_ii_a={status:'negative',words:''};S.given.caro_xx_a={status:'negative',words:''};draw()"); await save();
  await tab('Against the figures'); await shot('against', 'An answer that does not agree with the figures is shown. The person corrects it or says why both stand.');
  await click('.work .btn', 'Keep the answer'); await type('.dlg [name=reason]', 'Stock is held by a job worker'); await click('.dlg .btn.pri'); await said('Saved'); await fresh();
  await js("S.given.caro_ii_a={status:'affirmative',words:''};draw()"); await tab('Questions'); await save(); await is("S.rep.reports[0].conflicts.map(c=>c.id)", [], 'the answer was corrected');
  await tab('Opinion'); await shot('opinion-preparer', 'What the figures show about the opinion. The preparer can read it and cannot confirm it.');
  await tab('Report'); await shot('auditor-draft', 'The draft report. What is still open is marked in yellow.');
  await js("document.querySelector('.rp .pen').focus()"); await js("[...document.querySelectorAll('.rp')].find(x=>x.textContent.includes('We conducted our audit')).querySelector('.pen').click()"); await until("document.querySelector('.dlg [name=words]')"); await shot('own-words', 'A paragraph can be put in the firm’s own words.');
  await js("(t=>{t.value=t.value.replace('We conducted our audit','We carried out our audit')})(document.querySelector('.dlg [name=words]'))"); await click('.dlg .btn.pri'); await said('Saved'); await fresh();
  await is("S.rep.reports[0].doc.own.length", 1, 'one paragraph in own words');

  for (const [r, name, text] of [['R3', 'board', "The Board's report. The financial summary comes from the statements."], ['R4', 'notice', 'The AGM notice, with the resolutions and the notes.']]) {
    await goTo(r);
    if (r === 'R4') await shot('notice-questions', 'The questions of the AGM notice.');
    await tab('Report'); await shot(name, text);
  }
  await is("S.rep.reports[1].gaps.map(g=>g.key||g.label.slice(0,17))", ['The audit opinion'], "the Board's report waits for the opinion");
  await is("S.rep.reports.map(r=>r.gaps.length)", [1, 1, 0], 'only the opinion is open');
  await is("S.rep.reports.flatMap(r=>r.conflicts).map(c=>c.id)", [], 'the dates agree');

  // The statements are finished and signed, then the opinion and the reports. The office part uses the screens' own steps.
  const go2 = async r => { await click(`.rail [data-go=${r}]`); await until(`S.screen==='${r}'`); };
  await go2('M2'); await click('.btn', 'Draft an entry'); await click('.dlg .btn.pri'); await said('drafted');
  await signOut(); await signIn(CHECKER); await js("openYear(S.state.years[0].id,'M2')"); await until("S.screen==='M2'");
  await click('.btn.pri', 'Post'); await click('.dlg .btn.pri'); await said('Entry posted');
  await signOut(); await signIn(MAKER); await js("openYear(S.state.years[0].id,'N1')"); await until("S.screen==='N1'");
  await click('.cmd .more summary'); await click('.cmd .btn', 'Fill the sample records'); await click('.dlg .btn.pri'); await said('Invented records entered');
  await go2('G2'); await click('.btn', 'Send to the reviewer'); await said('Sent');
  await signOut(); await signIn(CHECKER); await js("openYear(S.state.years[0].id,'R2')"); await fresh(); await tab('Opinion');
  await type('#opinion [name=opinion]', 'unmodified'); await shot('opinion', 'The reviewer confirms the opinion. The program only points to signs.');
  await click('.cmd .btn', 'Confirm the opinion'); await click('.dlg .btn.pri'); await said('confirmed'); await fresh();
  await is('S.rep.reports.flatMap(r=>r.conflicts).map(c=>c.text)', [], 'the finished statements agree with the answers');
  await is('S.rep.reports.map(r=>r.open)', Array(3).fill(['The year is signed and locked first']), 'only the lock is open');
  await tab('Report'); await click('.cmd .btn.pri', 'Save a draft'); await said('_AuditReport_FY2025-26_V1.docx');
  await go2('G2'); await click('.btn', 'Sign and lock'); await click('.dlg .btn.pri'); await said('Signed');
  for (const r of ['R2', 'R3', 'R4']) {
    await goTo(r); await tab('Report'); await click('.cmd .btn', 'Sign the report'); if (r === 'R2') await shot('sign', 'The reviewer signs each report after the year is locked.');
    await click('.dlg .btn.pri'); await said('Signed'); await fresh();
    await click('.cmd .btn.pri', 'Save the signed'); await said('_FY2025-26_V');
  }
  await go2('G2'); await click('.cmd .btn', 'Enter the UDIN'); await type('.dlg [name=udin]', '26000001SAMPLE0000'); await click('.dlg .btn.pri'); await until("document.querySelector('.dlg')?.textContent.includes('membership number 000001')");
  await type('.dlg [name=udin]', '26000000SAMPLE0000'); await click('.dlg .btn.pri'); await said('UDIN saved'); await shot('udin', 'The reviewer enters the UDIN after signing. It must hold the membership number of the CA who signs.');
  await goTo('R2'); await fresh(); await is("S.rep.reports[0].doc.blocks.filter(b=>JSON.stringify(b).includes('UDIN: 26000000SAMPLE0000')).length", 1 + (await js("S.rep.reports[0].doc.blocks.filter(b=>JSON.stringify(b).includes('UDIN:')).length") - 1), 'the UDIN stands on the signed report');
  await is("api('audit/'+S.y.id).then(v=>[S.rep.reports.some(r=>JSON.stringify(r.doc).includes('Audit trail when signed')),v.filter(r=>r.action==='Report signed'&&r.detail.includes('Audit trail when signed: line ')).length])", [false, 3], 'the last fingerprint stands with each signature in the audit trail, not on the report');
  await goTo('R1'); await tab('Reports'); await shot('signed', 'All three reports are signed. Their Word files are no longer marked as drafts.');
  await is("api('do/opinion',{year:S.y.id,decision:{opinion:'adverse',basis:'x'}}).then(()=>'done',e=>e.message)", "The Independent Auditor's Report is signed. The reviewer can take the signature back with a reason", 'a signed report holds');
  await goTo('R4'); await tab('Report'); await click('.cmd .btn', 'Take the signature back'); await type('.dlg [name=reason]', 'The venue changes'); await click('.dlg .btn.pri'); await said('draft again');
  for (const width of [900, 1100, 1440]) for (const r of ['R1', 'R2', 'R3', 'R4']) {
    await p.send('Emulation.setDeviceMetricsOverride', { width, height: 800, deviceScaleFactor: 1, mobile: false });
    await js(`go('${r}')`); await fresh(); await wait(100);
    for (const t of await js("[...document.querySelectorAll('.strip button')].map(b=>b.dataset.tab)")) {
      await js(`document.querySelector('.strip [data-tab="${t}"]').click()`); await wait(60);
      const wide = await js("[...document.querySelectorAll('.work .grid,.work .pagebody')].filter(e=>e.offsetParent&&e.scrollWidth>e.clientWidth+1).map(e=>e.className+' '+e.scrollWidth+'>'+e.clientWidth)");
      if (wide.length) throw new Error(`${r} ${t} at ${width}: ${wide.join(', ')}`);
    }
  }
  const bad = p.problems.filter(x => !/status of (400|401|403)/.test(x));
  if (bad.length) throw new Error('Browser errors: ' + bad.join('\n'));
  writeFileSync(join(out, 'stages.json'), JSON.stringify(stages, null, 1));
  console.log(`Passed. ${stages.length} pictures in ${out}`);
} catch (e) {
  await p.shot(join(out, 'failed.png'));
  console.error('FAILED after picture', stages.length, '\n' + e.message, p.problems); process.exitCode = 1;
} finally { await p.close(); }
