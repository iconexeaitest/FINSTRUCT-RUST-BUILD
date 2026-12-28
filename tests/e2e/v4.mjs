// Walks what version 4 added and takes a picture of each stage. Each part is one function; parts share the office.
//   node tests/e2e/v4.mjs <address> <folder for pictures> [parts, such as: format]
// The program must be new (an empty data folder).
import { open, wait } from './chrome.mjs';
import { mkdirSync, readdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { crc32 } from 'node:zlib';

const [address, folder, ...only] = process.argv.slice(2);
const out = resolve(folder);
mkdirSync(join(out, 'files'), { recursive: true });
const p = await open(address, { downloads: join(out, 'files') });
const { js, click, type, until } = p;
const stages = [];
// A name in a table is never cut.
const CUT = "[...document.querySelectorAll('td:not(.num)')].filter(e=>e.offsetParent&&e.scrollWidth>e.clientWidth+1&&!e.querySelector('input,select,button')).map(e=>e.textContent.trim()).filter(Boolean).slice(0,5)";
const width = w => p.send('Emulation.setDeviceMetricsOverride', { width: w, height: 900, deviceScaleFactor: +process.env.SCALE || 1, mobile: false });
const shot = async (name, text) => {
  const file = `${String(stages.length + 1).padStart(2, '0')}-${name}.png`, bad = [];
  await js("document.querySelectorAll('.toast').forEach(t=>t.remove())"); await p.shot(join(out, file));
  for (const w of [900, 1100, 1280, 1440]) {
    await width(w); await wait(40);
    if (await js('document.documentElement.scrollWidth>innerWidth+1')) bad.push(`wider than ${w}`);
    for (const t of await js(CUT)) bad.push(`${w} cut: ${t}`);
    if (w === 900 && process.env.NARROW) await p.shot(join(out, file.replace('.png', '-900.png')));
  }
  if (bad.length) throw new Error(`${name}: ${bad.join(' | ')}`);
  stages.push({ file, text });
};
const is = async (code, want, what) => { const got = await js(code); if (JSON.stringify(got) !== JSON.stringify(want)) throw new Error(`${what}: wanted ${JSON.stringify(want)}, got ${JSON.stringify(got)}`); };
const said = text => until(`[...document.querySelectorAll('.toast')].some(t => t.textContent.includes(${JSON.stringify(text)}))`, `message "${text}"`);
const goTo = async r => { await click(`.rail [data-go=${r}]`); await until(`S.screen==='${r}'`); };
const tab = t => click('.strip button', t);
const more = async t => { await click('.cmd .more summary'); await click('.cmd .more .btn', t); };
const ok = () => click('.dlg .btn.pri');
const MAKER = ['Asha Rao', 'prepare-2026'], CHECKER = ['Vikram Shah', 'review-2026x'];
const signIn = async who => { await type('[name=p]', who[0]); await type('[name=pp]', who[1]); await click('.gate-in .btn.pri'); await until('S.state.user'); };
/* Another person signs in and the same year is opened on a screen. */
const as = async (who, screen) => { const at = await js('S.y?.id'); await click('.top [data-act=who]'); await ok(); await until("document.querySelector('.gate-in')"); await signIn(who); await js(`openYear(${at}, '${screen}')`); await until(`S.screen==='${screen}'`); await p.idle(); };
/* A Word file with these lines, stored without compression. */
const word = lines => {
  const xml = t => t.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  const name = Buffer.from('word/document.xml'), data = Buffer.from(`<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>${lines.map(l => `<w:p>${l.head ? '<w:pPr><w:pStyle w:val="Heading1"/></w:pPr>' : ''}<w:r><w:t xml:space="preserve">${xml(l.text)}</w:t></w:r></w:p>`).join('')}</w:body></w:document>`);
  const part = (mark, more) => { const b = Buffer.alloc(more); b.writeUInt32LE(mark); const o = mark === 0x04034b50 ? 4 : 6; if (o === 6) b.writeUInt16LE(20, 4); b.writeUInt16LE(20, o); b.writeUInt16LE(33, o + 8); b.writeUInt32LE(crc32(data), o + 10); b.writeUInt32LE(data.length, o + 14); b.writeUInt32LE(data.length, o + 18); b.writeUInt16LE(name.length, o + 22); return b; };
  const head = Buffer.concat([part(0x04034b50, 30), name, data]), list = Buffer.concat([part(0x02014b50, 46), name]), end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50); end.writeUInt16LE(1, 8); end.writeUInt16LE(1, 10); end.writeUInt32LE(list.length, 12); end.writeUInt32LE(head.length, 16);
  return Buffer.concat([head, list, end]);
};

/* The sample company with every ledger confirmed. `walk.mjs` covers those screens. */
async function start() {
  await until("document.querySelector('.gate-in')");
  for (const [n, v] of [['p', MAKER[0]], ['pp', MAKER[1]], ['r', CHECKER[0]], ['rp', CHECKER[1]]]) await type(`[name=${n}]`, v);
  await click('.btn.pri'); await said('Both people are saved');
  await signIn(MAKER);
  await js(`(async()=>{const y=(await api('do/sample',{})).year;await api('do/tb_accept',{year:y});await openYear(y,'M1');await act('confirm_agreed');
    for(const l of S.y.ledgers.filter(l=>!l.code))await act('confirm',{ids:[l.id],code:l.proposal.code});go('R1')})()`);
  await until("S.screen==='R1'");
}

/* A report format of the office's own: read, decided, approved, used, signed, kept next year. */
async function format() {
  const fresh = () => until('S.rep?.of===S.y && !busy');
  const text = "S.rep.reports[0].doc.blocks.map(b=>b.text||'').join('\\n')";
  await js(`(async()=>{for(let i=0;i<2;i++){for(let n=0;n<200&&S.rep?.of!==S.y;n++){repData();await new Promise(f=>setTimeout(f,50))}
    Object.assign(S.given,sampleAnswers(S.rep.questions.filter(q=>!q.answer)));const send=Object.fromEntries(Object.keys(S.given).map(k=>{const q=S.rep.questions.find(x=>x.key===k),v=S.given[k];return [k,q.kind==='yes'?v==='yes':v]}));
    await api('do/answers',{year:S.y.id,answers:send,source:'Sample'});S.given={};await refresh()}})()`);
  await goTo('R2'); await fresh(); await tab('Format');
  await shot('format-start', "The words of a report come from the program, from your own Word file or from last year's report.");

  // The office's file: last year, another client, some paragraphs in its own words, one that only it has.
  const lines = (await js('S.rep.reports[0].doc.blocks.filter(b=>b.text).map(b=>({head:b.is==="heading"||b.is==="title",text:b.text}))')).flatMap(l => {
    const t = l.text.replaceAll('Meridian Home Appliances Limited (sample)', 'Old Mill Traders Limited').replaceAll('31 March 2026', '31 March 2025').replaceAll('31 March 2025', '31 March 2025')
      .replace('We conducted our audit', 'We carried out our audit').replace('We believe that the audit evidence we have obtained', 'In our view the audit evidence that we gathered');
    return t === l.text || !t.includes('We carried out') ? [{ ...l, text: t }] : [{ ...l, text: t }, { text: 'Our team visited the plant and the main warehouse during the audit.' }, { text: 'We verified stock of ₹ 14,25,000 held by Mr. Rao at Pune.' }];
  });
  const file = join(out, 'files', 'Our audit report.docx');
  writeFileSync(file, word(lines));
  await click('.cmd .btn.pri', 'Read a Word file'); await shot('format-read', 'A Word file is read on this computer. Names, dates and amounts in it are not taken over.');
  await p.file(file, ok); await until("document.querySelector('.dlg h3')?.textContent==='The words were read'");
  await shot('format-found', 'What was read, what can be used as it is, and what needs a decision.');
  await click('.dlg .btn'); await is(`${text}.includes('carried out our audit')`, false, 'a draft changes no report');
  await is("document.querySelector('.work').textContent.includes('Old Mill')", false, 'the other client is not named');
  const row = t => js(`selectRow([...document.querySelectorAll('.work tr[data-row]')].find(r=>r.textContent.includes(${JSON.stringify(t)})))`);
  await row('We verified stock'); await shot('format-stop', 'A name or a figure in the words of a file stops them. The person changes the words or leaves them out.');
  await is("document.querySelector('#note [data-act=decide]').disabled", true, 'words with a name in them');
  await row('Our team visited'); await click('#note .btn.pri', 'Use my words'); await said('Saved'); await fresh();
  await type('[data-fshow]', 'mine'); await row('We carried out'); await shot('format-compare', "Your words beside the program's, paragraph by paragraph.");
  await click('.cmd .btn.pri', 'Send to the reviewer'); await type('.dlg [name=title]', 'Audit report of our office'); await shot('format-send', 'A format is for this client or for every client of the office.'); await ok(); await said('Sent'); await fresh();
  await is("api('do/format_use',{year:S.y.id,kind:'auditor',id:S.rep.formats[0].id}).then(()=>'done',()=>'refused')", 'refused', 'not approved yet');

  await as(CHECKER, 'R2'); await fresh(); await is("document.querySelector('.rail [data-go=R2] .n').textContent", '1', 'the reviewer sees that one waits');
  await tab('Format'); await click('.work [data-act=openformat]'); await shot('format-approve', 'The reviewer reads the words and approves them, or sends them back with a reason.');
  await click('.cmd .btn.pri', 'Approve'); await ok(); await said('Approved'); await fresh();

  await as(MAKER, 'R2'); await fresh(); await tab('Format'); await click('.work .btn', 'Use'); await said('uses this format'); await fresh();
  await js("document.querySelector('.work [data-act=openformat]')?.click()"); await shot('format-yearly', 'A paragraph that only your format has is printed after the preparer says that it is true this year.');
  await is("S.rep.reports[0].gaps.some(g=>g.label.includes('true this year'))", true, 'the extra paragraph is asked about');
  await click('#note .btn', 'True this year'); await said('Saved'); await fresh();
  await tab('Report'); await js("[...document.querySelectorAll('.rp .chip')].find(c=>c.textContent==='Your format').scrollIntoView({block:'center'})"); await shot('format-used', 'The report with your words. Figures, names and dates are those of this client and year.');
  await is(`(t=>[t.includes('carried out our audit'),t.includes('Our team visited'),t.includes('14,25,000'),t.includes('Old Mill')])(${text})`, [true, true, false, false], 'only words came in');

  // Next year, before this one is signed: the same format, and the extra paragraph is asked about again.
  const [year, next] = await js("(async()=>{const y=S.y.id,n=(await api('do/year_next',{from:y})).year;await openYear(n,'R2');return [y,n]})()"); await fresh();
  await is("[S.y.year_end,S.rep.formats.find(f=>f.chosen)?.title,S.rep.reports[0].gaps.some(g=>g.label.includes('true this year'))]", [2027, 'Audit report of our office', true], 'the next year keeps the format');
  await tab('Format'); await shot('format-next', 'The next year keeps the format of this one.');
  await is(`${next}!==${year}`, true, 'another year');
}

/* The template agent: reference files of the office, the kind of report it suggests, and the look on paper.
   REFERENCE=<folder> takes the Word files of that folder in place of the two made here. */
async function templates() {
  const fresh = () => until('S.rep?.of===S.y && !busy');
  if (await js("S.user?.role||S.state.user.role") !== 'preparer') await as(MAKER, 'R2');
  await js('S.fmt={}'); await goTo('R2'); await fresh(); await tab('Format');
  let files = process.env.REFERENCE ? readdirSync(process.env.REFERENCE).filter(f => /\.docx$/.test(f)).map(f => join(resolve(process.env.REFERENCE), f)) : [];
  if (!files.length) {
    const lines = await js('S.rep.reports[0].doc.blocks.filter(b=>b.text).map(b=>({head:b.is==="heading"||b.is==="title",text:b.text}))');
    const cut = lines.findIndex(l => /^Annexure/i.test(l.text)), named = (n, l) => { const f = join(out, 'files', n); writeFileSync(f, word(l)); return f; };
    files = [named('Model report, all annexures.docx', lines), named('Model report, main part.docx', lines.slice(0, cut < 0 ? 40 : cut))];
  }
  for (const f of files) {
    await more('Add a reference file'); await p.file(f, ok); await until("document.querySelector('.toast')||document.querySelector('.dlg .msg.err:not([hidden])')");
    const t = await js("(document.querySelector('.toast')||document.querySelector('.dlg .msg')).textContent"); if (process.env.REFERENCE) console.log(f.split('/').at(-1), '|', t);
    await js("document.querySelectorAll('.toast').forEach(t=>t.remove());shut()"); await fresh();
  }
  await js("document.querySelector('[data-ref]').scrollIntoView({block:'center'})");
  if (process.env.REFERENCE) console.log(JSON.stringify(await js("({t:S.rep.templates.auditor.template.title,set:S.rep.templates.auditor.set,files:S.rep.templates.auditor.files.map(f=>[f.id,f.name,f.fits,f.against])})"), null, 1));
  await js("document.querySelector('.work .pagebody').scrollTop=0"); await shot('template-suggested', 'The template agent names the kind of report that suits the client, with the figures it looked at.');
  await js("document.querySelector('[data-ref]').scrollIntoView({block:'center'})"); await shot('template-files', 'Your reference files, the closest one first, with what fits this client and what does not.');
  await click('[data-ref] .btn', 'Read'); await shot('template-read', 'A reference file can be read on the screen.'); await js('shut()');
  await more('Change the look'); await type('.dlg [name=font]', 'Cambria'); await type('.dlg [name=head]', 'Sample & Associates\nChartered Accountants, Bengaluru');
  await shot('look', 'The letters, a letterhead and, for the Board\'s report, the order of the sections.'); await ok(); await said('Saved'); await fresh();
  await tab('Report'); await is("document.querySelector('.rhead').textContent.includes('Sample & Associates')", true, 'letterhead'); await shot('look-report', 'The letterhead stands on the first page.');
  await goTo('R3'); await fresh(); await tab('Format'); await more('Change the look');
  const top = await js("(t=>{const l=t.value.split('\\n');l.unshift(l.splice(3,1)[0]);t.value=l.join('\\n');return l[0]})(document.querySelector('.dlg [name=order]'))");
  await ok(); await said('Saved'); await fresh();
  await is("S.rep.reports[1].doc.blocks.find(b=>b.is==='heading').text", '1. ' + top, 'the moved section comes first');
}

/* The reviewer changes the preparer's workings and notes with a reason; and the size of the screen. */
async function reviewer() {
  await as(CHECKER, 'W2');
  await is("document.querySelector('.cmd .btn.pri').disabled", true, 'the reviewer cannot change by accident');
  await click('.cmd .btn', 'Change as the reviewer'); await type('.dlg [name=why]', 'Lease terms checked with the agreement'); await shot('override-reason', 'The reviewer gives a reason before changing the work of the preparer.');
  await ok(); await until("document.querySelector('.overbar')");
  await click('.cmd .btn', 'Open a working'); await ok(); await until("S.y.work.list.length===1"); await shot('override-working', 'The reviewer works on the page. The bar shows the reason until the reviewer stops.');
  await goTo('N1'); await js("(()=>{const t=document.querySelector('.factbox textarea[data-v]');t.value='Reworded by the reviewer';})()"); await click('.cmd .btn.pri', 'Save all'); await said('1 saved');
  await goTo('N2'); await type('#policy textarea', 'Revenue is recognised when control passes to the buyer.'); await click('.cmd .btn.pri', 'Save my change'); await said('Saved');
  await is("S.y.policies.filter(p=>p.status==='accepted').length", 1, 'the policy the reviewer worded');
  await click('.overbar .btn', 'Stop'); await goTo('G2'); await tab('Audit trail');
  await until("document.querySelector('.work').textContent.includes('Changed by the reviewer')"); await shot('override-trail', 'The audit trail shows who changed it, why, and the old and the new value.');
}
async function size() {
  await goTo('H1'); const z = "document.documentElement.style.getPropertyValue('--z')||'1'";
  await click('.zoom [data-zoom="+"]'); await is(z, '1.1', 'larger'); await click('.zoom [data-zoom="-"]'); await is(z, '1', 'back');
  await click('.zoom [data-zoom=fit]');
  for (const s of await js('screens()')) {
    await js(`go('${s}')`); if (/^R/.test(s)) await until('S.rep?.of===S.y && !busy'); await wait(30);
    await is("(e=>Math.abs(e.getBoundingClientRect().bottom-(e.getBoundingClientRect().bottom>innerHeight*1.02?innerHeight/zoomed():innerHeight))<4)(document.querySelector('.status'))", true, `${s}: the bar at the bottom stays at the bottom`);
    await is(`(${CUT}).length`, 0, `${s} cut names in Fit`);
  }
  await goTo('H1'); await shot('size-fit', 'Fit shows a screen without scrolling, as long as it can be read.');
  await click('.zoom [data-zoom=fit]');
  for (const n of ['+', '-']) {
    await js(`for(let i=0;i<9;i++)setZoom('${n}')`);
    for (const w of [900, 1100, 1280, 1440]) for (const s of ['H1', 'W1', 'F1', 'N1']) { await width(w); await wait(200); await js(`go('${s}')`); await is("[...document.querySelectorAll('.zoom button')].every(b=>b.getBoundingClientRect().right<=document.querySelector('.status').getBoundingClientRect().right+1)&&document.documentElement.scrollWidth<=innerWidth+1", true, `${s} at ${w} px, size ${n}`); }
    await js("setZoom('0')");
  }
  await js("for(let i=0;i<9;i++)setZoom('+')"); await js("go('F1')"); await shot('size-large', 'Larger letters for easier reading.'); await js("setZoom('0')");
  for (const s of await js('screens()')) { await js(`go('${s}')`); await click('.zoom [data-whole]'); await is("[...document.querySelectorAll('.rail,.top,.head')].some(e=>e.offsetParent)", false, `${s} full view`); if (s === 'M1') await shot('whole', 'Full view is on every screen: the menu goes and the work gets the window.'); await click('.zoom [data-whole]'); }
}

/* Help: the card beside the menu, the help screen, a question, and the dates of the year. */
async function helpMenu() {
  await goTo('F1'); await js("document.querySelector('.rail [data-go=N1]').focus({focusVisible:true})"); await until("document.querySelector('#hint')");
  await p.shot(join(out, `${String(stages.length + 1).padStart(2, '0')}-help-card.png`)); stages.push({ file: `${String(stages.length + 1).padStart(2, '0')}-help-card.png`, text: 'The card says what a screen is for and what is open there for this client.' });
  await js('hintOff();document.activeElement.blur()');
  await goTo('H2'); await tab('A full year'); await wait(300); await shot('help-walk', 'A full year for each type of client, with pictures and simple words.');
  await tab('Screens'); await type('[data-ask]', 'How do I post an entry?'); await p.key('Enter'); await until("document.querySelector('.pagebody')?.innerText.includes('Source: Help')"); await shot('help-ask', 'An answer names its source. It comes from the help, the library and the figures of the open year.');
  await goTo('R1'); await tab('Dates'); await shot('dates', 'The due dates of the client, each with its section.');
}

const PARTS = { format, templates, helpMenu, reviewer, size };
try {
  await start();
  for (const [name, f] of Object.entries(PARTS)) if (!only.length || only.includes(name)) await f();
  const bad = p.problems.filter(x => !/status of (400|401|403)/.test(x));
  if (bad.length) throw new Error('The page reported: ' + bad.join('\n'));
  writeFileSync(join(out, 'stages.json'), JSON.stringify(stages, null, 1));
  console.log(`${stages.length} stages, no error on the page`);
} catch (e) { await p.shot(join(out, 'stopped.png')); console.error(stages.length, e.message, p.problems.slice(0, 5)); process.exitCode = 1; } finally { await p.close(); }
