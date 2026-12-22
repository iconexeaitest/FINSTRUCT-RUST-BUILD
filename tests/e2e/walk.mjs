// Walks the whole program in a real browser as two people and takes a picture of each stage.
//   node tests/e2e/walk.mjs <address> <folder for pictures> [stand-ins]
// The program must be new (an empty data folder). With "stand-ins", Tally and Zoho Books are read
// from `cargo run -p finstruct-connect --example standin`.
import { open, wait } from './chrome.mjs';
import { mkdirSync, writeFileSync, readdirSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';

const [address, folder, standins] = process.argv.slice(2);
const out = resolve(folder);
mkdirSync(join(out, 'files'), { recursive: true });
const p = await open(address, { downloads: join(out, 'files') });
const stages = [];
const { js, click, type, key, until } = p;
const shot = async (name, text) => { const file = `${String(stages.length + 1).padStart(2, '0')}-${name}.png`; await p.shot(join(out, file)); stages.push({ file, text }); };
const is = async (code, want, what) => { const got = await js(code); if (JSON.stringify(got) !== JSON.stringify(want)) throw new Error(`${what}: wanted ${JSON.stringify(want)}, got ${JSON.stringify(got)}`); };
const said = text => until(`[...document.querySelectorAll('.toast')].some(t => t.textContent.includes(${JSON.stringify(text)}))`, `message "${text}"`);
const goTo = async r => { await click(`.rail [data-go=${r}]`); await until(`S.screen==='${r}'`); };
const tab = t => click('.strip button', t);
const signIn = async (name, pass) => { await type('[name=p]', name); await type('[name=pp]', pass); await click('.gate-in .btn.pri'); await until('S.state.user'); };
const signOut = async () => { await click('.top [data-act=who]'); await click('.dlg .btn.pri'); await until("document.querySelector('.gate-in')"); };
const head = async (ledger, text, name) => {
  await click('tr[data-row]', undefined); // focus the list
  await js(`selectRow([...document.querySelectorAll('.work tr[data-row]')].find(r=>r.textContent.includes(${JSON.stringify(ledger)})))`);
  await click('.cmd .btn', 'Choose head');
  await type('[data-headfind]', text);
  if (name) await shot(name, 'A person chooses the head for a ledger the agents held.');
  await click('.heads button');
  await click('.dlg .btn.pri');
  await until(`S.y.ledgers.find(l=>l.name===${JSON.stringify(ledger)}).code`);
  await js("document.querySelector('.scrim')&&shut()");
};
const MAKER = ['Asha Rao', 'prepare-2026'], CHECKER = ['Vikram Shah', 'review-2026x'];

try {
  await until("document.querySelector('.gate-in')");
  for (const [n, v] of [['p', MAKER[0]], ['pp', MAKER[1]], ['r', CHECKER[0]], ['rp', CHECKER[1]]]) await type(`[name=${n}]`, v);
  await shot('first-run', 'First run. Two people are set up: a preparer and a reviewer.');
  await click('.btn.pri'); await said('Both people are saved');
  await type('[name=p]', MAKER[0]); await type('[name=pp]', 'wrong-password'); await click('.btn.pri');
  await until("!document.querySelector('.gate-in .msg').hidden", 'a wrong password is refused');
  await signIn(...MAKER);

  // A new client, and a trial balance that does not balance.
  await click('.btn.pri', 'New client');
  await type('[name=name]', 'Kaveri Engineering Limited');
  await type('[name=year_end]', '2028'); await until("document.querySelector('[name=format]').value==='IA118'", 'Ind AS 118 for FY 2027-28');
  await shot('format-2028', 'The financial year decides the format. From FY 2027-28 an Ind AS company uses Ind AS 118.');
  await type('[name=year_end]', '2027'); await until("document.querySelectorAll('[name=format] option').length===2", 'two choices for FY 2026-27');
  await type('[name=year_end]', '2026');
  await shot('client', 'Client master. The entity type and framework decide which statements apply.');
  await click('.btn.pri', 'Add client'); await until("S.screen==='C2'");
  const bad = join(out, 'files', 'out-of-balance.csv');
  writeFileSync(bad, 'Ledger,Debit,Credit,Previous debit,Previous credit\nCash in hand,1000.00,,900.00,\nEquity share capital,,900.00,,900.00\n');
  await p.file(bad, () => click('.cmd .btn.pri'));
  await until("document.body.innerText.includes('was not accepted')"); await is('S.y.ledgers.length', 0, 'nothing is imported');
  await shot('refused', 'A trial balance that is out by ₹ 100 is refused. Nothing is imported.');
  const near = join(out, 'files', 'out-by-two-rupees.csv');
  writeFileSync(near, 'Ledger,Debit,Credit,Previous debit,Previous credit\nCash in hand,1002.00,,900.00,\nEquity share capital,,1000.00,,900.00\n');
  await p.file(near, () => click('.cmd .btn.pri')); await until('S.y.pending');
  await shot('within-tolerance', 'A difference of ₹ 2 is within the office limit. It is shown and recorded, never hidden.');
  await click('.btn', 'Do not use it');
  if (standins) {
    await click('.cmd .btn', 'From Tally'); await shot('tally', 'Reading straight from Tally.');
    await click('.dlg .btn.pri'); await until("document.querySelector('.dlg [name=company]')"); await click('.dlg .btn.pri');
    await until('S.y.pending'); await is('S.y.pending.tb.rows.length', 92, 'ledgers from Tally');
    await shot('tally-read', 'The trial balance read from Tally, with the group of each ledger, before a person accepts it.');
    await click('.btn', 'Do not use it');
    await click('.cmd .more summary'); await click('.cmd .btn', 'From Zoho'); await shot('zoho', 'Connecting Zoho Books once, with a read-only sign-in.');
    for (const [n, v] of [['client_id', '1000.TESTCLIENT'], ['client_secret', 'test-secret'], ['code', '1000.testcode']]) await type(`.dlg [name=${n}]`, v);
    await click('.dlg .btn.pri'); await until("document.querySelector('.dlg [name=org]')"); await click('.dlg .btn.pri');
    await until('S.y.pending'); await is('S.y.pending.tb.rows.length', 92, 'ledgers from Zoho Books');
    await click('.btn.pri', 'Accept'); await until("S.screen==='M1'"); await shot('zoho-mapped', 'The same company read from Zoho Books. The knowledge agent also uses the group in the books.');
    await goTo('C2'); await tab('Compare');
    await click('.btn.pri', 'Read from Zoho'); await until("document.querySelector('.dlg [name=org]')"); await click('.dlg .btn.pri');
    await until('S.y.reports.length===2');
  }
  await goTo('H1');
  await click('.btn.pri', 'New client'); await type('[name=name]', 'Nilgiri Traders LLP'); await type('[name=entity]', 'LLP');
  await click('.btn.pri', 'Add client'); await said('Client added');

  // The sample company from start to finish.
  await goTo('H1'); await click('.more summary'); await click('.btn', 'Open the sample'); await until('S.y.pending');
  await shot('import', 'The sample trial balance, read and proved: both years sum to zero.');
  await key('Enter', { ctrl: true }); await until("S.screen==='M1'");
  await wait(3700);
  await shot('mapping', 'The agents propose a head for each ledger. Three need a person.');
  await click('.fitnote+.fb'); await shot('mapping-full', 'Full view of the same list, with the votes and scores.'); await key('Escape');
  await goTo('F1'); await until("document.body.innerText.includes('statements are closed')"); await goTo('M1');
  await click('.cmd .more summary'); await click('.cmd .btn', 'Confirm 88'); await shot('confirm-agreed', 'A person reads the 88 agreed ledgers and confirms them.');
  await click('.dlg .btn.pri'); await until('S.y.ledgers.filter(l=>l.code).length===88');
  await head('Kalyani Packaging Co - creditor', 'trade payables: total outstanding dues of micro (current)', 'choose-head');
  await head('Security deposits received from dealers', 'security deposits received (non-current)');
  await head('Prepaid expenses', 'prepaid expenses (current)');
  await js("selectRow(document.querySelector('.work tr[data-row]'))"); await click('.cmd [data-hide]'); await shot('mapping-details', 'The details of a ledger slide over the table. Esc closes them.'); await click('.drawer .btn', 'Trade receivables');
  await until('S.y.pack', 'every ledger is confirmed');
  await goTo('M2'); await shot('wrong-side', 'A debtor with a credit balance is on the wrong side.');
  await click('.btn', 'Draft an entry'); await shot('entry', 'The entry is filled in. The preparer checks it and saves a draft.');
  await click('.dlg .btn.pri'); await said('drafted');
  await is("api('do/entry_post',{year:S.y.id,id:S.y.entries[0].id}).then(()=>'posted',e=>e.message)", 'Only the reviewer can do this', 'the preparer cannot post');

  await goTo('N1'); await shot('facts', 'Facts that a trial balance cannot give are asked for, never invented.');
  const facts = await js('sampleFacts()');
  for (const [k, v] of Object.entries(facts)) await type(`[data-key="${k}"] [data-v]`, v);
  await click('.btn.pri', 'Save all'); await until('!S.y.asks.some(a=>!a.optional&&(a.value===null||a.problem))', 'every fact is entered');
  // The notes, in the layout that listed companies publish.
  await tab('Notes'); await js("selectRow([...document.querySelectorAll('.work tr[data-row]')].find(r=>r.textContent.includes('Trade payables')))");
  await is("document.querySelector('#note .sh span').textContent.includes('Trade payables')", true, 'the note beside the list follows the row');
  await shot('note-needed', 'Trade payables from the trial balance. What needs a client record has a placeholder.');
  await click('#note [data-act=open]'); await until("document.querySelector('#place [data-act=fill]')"); await shot('placeholders', 'Placeholders: the tables that client records fill, by note.');
  await click('#place [data-act=fill]'); await type('.fillt [data-k]', '1000'); await click('.dlg [data-nil]');
  await shot('note-fill', 'Filling in the ageing. A block copied from Excel can be pasted.'); await click('.dlg .btn.pri'); await said('Saved');
  await until("document.querySelector('#place .err')", 'an ageing that does not come to the balance is refused');
  await shot('note-refused', 'An ageing that does not come to payables keeps the note open, with the difference.');
  await signOut();

  // The reviewer posts, returns, signs.
  await signIn(...CHECKER); await shot('home-reviewer', 'The home dashboard as the reviewer sees it.');
  await goTo('S1'); await shot('settings', 'Settings: units, rounding and how figures look. The reviewer changes them.');
  for (const [t, n, text] of [['Checks', 'settings-tolerance', 'How far a trial balance may be out before it is refused: nil to ₹ 3. Below it, what a blank placeholder does to signing.'], ['AI corner', 'settings-ai', 'The AI corner. Off until the reviewer turns it on, and it only suggests.'], ['Office', 'settings-office', 'Sign-out time, backups and the firm printed under the statements.']]) { await tab(t); await shot(n, text); }
  await goTo('H1');
  await js("selectRow([...document.querySelectorAll('.work tr[data-row]')].find(r=>r.textContent.includes('Meridian')))"); await key('Enter');
  await goTo('M2'); await shot('post', 'The reviewer checks the draft entry.');
  await click('.btn.pri', 'Post'); await click('.dlg .btn.pri'); await said('Entry posted');
  await goTo('G2'); await until("document.querySelector('.cmd .btn[disabled]')", 'signing waits for the preparer');
  await signOut(); await signIn(...MAKER);
  await js("selectRow([...document.querySelectorAll('.work tr[data-row]')].find(r=>r.textContent.includes('Meridian')))"); await key('Enter');
  await goTo('N1');
  await click('.cmd .more summary'); await click('.cmd .btn', 'Fill the sample records'); await click('.dlg .btn.pri'); await said('Invented records entered');
  const open = await js("[...S.y.asks.filter(a=>!a.optional&&(a.value===null||a.problem)).map(a=>a.label+': '+(a.problem||'open')),...S.y.pack.notes.flatMap(n=>(n.tables||[]).filter(tableOpen).map(t=>n.title+', '+t.title+': '+(t.problem||t.needed+' needed')))]");
  if (open.length) throw new Error('Facts still open: ' + open.join('; '));
  await tab('Notes');
  const note = async (t, name, text) => { await js(`selectRow([...document.querySelectorAll('.work tr[data-row]')].find(r=>r.textContent.includes(${JSON.stringify(t)})))`); await click('#note .fb'); await shot(name, text); await key('Escape'); };
  await shot('notes', 'Notes in the layout of published annual reports. A green dot is a complete note.');
  await note('Property, plant', 'note-ppe', 'Property, plant and equipment: gross amount, depreciation and net amount by class, for both years.');
  await note('Trade receivables', 'note-receivables', 'Trade receivables with the ageing for both years.');
  await note('Equity share capital', 'note-shares', 'Share capital: the reconciliation of shares, holders above 5% and promoters.');
  await note('Borrowings', 'note-borrowings', 'Borrowings as one note with a non-current and a current block.');
  await note('Gratuity and other', 'note-employees', 'Employee benefits: the gratuity obligation, its cost and the assumptions.');
  await note('Financial instruments', 'note-instruments', 'Financial instruments by category and fair value level, for both years.');
  await note('Financial risk', 'note-risk', 'Liquidity, credit, interest rate and currency risk, and capital management.');
  await note('Related party', 'note-related', 'Related parties: names, transactions and balances.');
  await note('Ratios', 'note-ratios', 'The Schedule III ratios, with the amounts behind them and the reason for a large change.');
  await note('Tax expense', 'note-tax', 'Tax expense reconciled with profit before tax.');
  await goTo('F1'); await wait(3700); await shot('balance-sheet', 'Balance sheet in the vertical format, this year beside last year.');
  await click('.pb2'); await shot('balance-sheet-part', 'One part of the balance sheet in full view, with the ledgers behind each line.'); await key('Escape');
  await key('Enter', { alt: true }); await until("document.querySelector('.fullv')"); await key('Escape'); await until("!document.querySelector('.fullv')");
  await tab('Tie-outs'); await shot('tie-outs', 'Every check, worked out again after each change.');
  await goTo('F2'); await shot('profit-and-loss', 'Profit and loss in the current Schedule III format.');
  await tab('Category'); await shot('categories', 'Ind AS 118 category of each income and expense ledger. One needs a fact.');
  await js("document.querySelector('.susp').closest('tr').querySelector('select').dataset.test='1'"); await type('[data-test]', 'operating'); await until("!S.y.ledgers.some(l=>l.category_ask)");
  await tab('Ind AS 118'); await shot('ind-as-118', 'The Ind AS 118 preview from the same trial balance. It is marked not for issue.');
  await tab('Reconciliation'); await shot('reconciliation', 'Each heading of Division II, split by where Ind AS 118 puts it, for both years.');
  await goTo('F3'); await shot('cash-flow', 'Cash flow statement, indirect method.');
  await click('[data-part="1"]'); await until("document.querySelector('.fullv.part tr.led')"); await shot('cash-flow-part', 'One part in full view, with the ledgers behind each line.');
  await is("(()=>{const bad=[];for(const l of S.y.pack.cfs.lines.filter(l=>l.kind==='line'))if((S.y.behind[l.key]||[]).reduce((a,b)=>a+b.cy,0)!==l.cy)bad.push(l.label);return bad})()", [], 'the ledgers add up to each line'); await key('Escape');
  await tab('Tie-outs'); await is("document.querySelectorAll('.work .dot.g').length", 5, 'every tie-out agrees'); await shot('cash-ties', 'Each figure of the cash flow beside the same figure in another statement.');
  await tab('Class by'); await shot('cash-flow-class', 'One class for each ledger: operating, investing or financing. The cash flow follows from it.');
  const net = await js("S.y.pack.cfs.lines.find(l=>l.key==='cf.close').cy"), inv = await js("S.y.pack.cfs.lines.find(l=>l.key==='cf.b').cy");
  const item = await js("(l=>[l.id,l.py-l.cy])(S.y.ledgers.find(l=>l.flow.line==='cf.wc.other-assets'&&l.cy!==l.py))");
  await type(`select[data-arg="${item[0]}"]`, 'cf.inv.deposits'); await said('Class saved');
  await is("S.y.pack.cfs.lines.find(l=>l.key==='cf.b').cy", inv + item[1], 'the amount moves to investing');
  await is("S.y.pack.cfs.lines.find(l=>l.key==='cf.close').cy", net, 'the cash flow still ends at cash');
  await type(`select[data-arg="${item[0]}"]`, 'cf.wc.other-assets'); await until("!S.y.ledgers.some(l=>l.flow.chosen)");
  await goTo('F4'); await shot('equity', 'Statement of changes in equity, with the reserves side by side as in Schedule III.'); await tab('Reserve by reserve'); await shot('equity-vertical', 'The same statement, one reserve below the other.');
  await click('.cmd .btn', 'Record a dividend'); await shot('dividend', 'A dividend paid in the year gets its own row.'); await key('Escape');
  await goTo('G1'); await shot('agents', 'The agent run: the orchestrator, the swarm, the guardrail and the gate for a person.');
  await key('F1'); await shot('shortcuts', 'The keyboard shortcuts.'); await key('Escape');
  await key('k', { ctrl: true }); await p.send('Input.insertText', { text: 'review' }); await key('Enter'); await until("S.screen==='G2'", 'Ctrl K goes to a screen');
  await click('.btn', 'Send to the reviewer'); await said('Sent'); await shot('sent', 'All checks pass. The preparer sends the year to the reviewer.');
  await signOut(); await signIn(...CHECKER);
  await js("selectRow([...document.querySelectorAll('.work tr[data-row]')].find(r=>r.textContent.includes('Meridian')))"); await key('Enter');
  await goTo('G2'); await click('.btn', 'Sign and lock'); await click('.dlg .btn.pri'); await said('Signed');
  await tab('Audit trail'); await until('S.trail'); await wait(200); await shot('audit-trail', 'The audit trail. Each row carries the fingerprint of the row before it.');
  await tab('Checks'); await shot('locked', 'The year is signed and locked.');
  await click('.btn', 'Export final'); await wait(1500);
  if (!readdirSync(join(out, 'files')).some(f => f.endsWith('.xlsx') && statSync(join(out, 'files', f)).size > 20000)) throw new Error('The workbook was not saved');
  await is("api('do/entry_post',{year:S.y.id,id:1}).then(()=>'done',e=>e.message)", 'This year is locked. The reviewer can unlock it with a reason', 'a locked year refuses changes');
  await click('.btn', 'Unlock'); await type('.dlg [name=reason]', 'Checking that a year can be opened again'); await click('.dlg .btn.pri'); await said('Unlocked');
  await goTo('H1'); await signOut(); await signIn(...MAKER); await shot('home', 'The home dashboard: clients by category, and what is waiting for a person.');
  if (standins) {
    await js("selectRow([...document.querySelectorAll('.work tr[data-row]')].find(r=>r.textContent.includes('Kaveri')))"); await key('Enter');
    await goTo('M1'); await js("(async()=>{await act('confirm_agreed');for(const l of S.y.ledgers.filter(l=>!l.code))await act('confirm',{ids:[l.id],code:l.name.startsWith('Kalyani')?'IA_EL037':l.name.startsWith('Security')?'IA_EL025':null})})()");
    await goTo('C2'); await tab('Compare'); await until("document.querySelector('.legs')||document.body.innerText.includes('Every line agrees')"); await wait(3700); await shot('compare', "Zoho Books' own balance sheet and profit and loss, line by line beside FinStruct.");
  }
  await goTo('T1'); await shot('tracker', 'The test tracker: what to try in this version, and what was found.');
  await is('S.state.trial.filter(t=>t.result).length', 0, 'nothing is marked before a person marks it');
  await click('.cmd .btn.pri', 'Open the next test'); await shot('tracker-test', 'One test: what to do, what to see, and the result.');
  await click('.dlg .seg label', 'Failed'); await click('.dlg .btn.pri'); await until("document.querySelector('.dlg .msg.err:not([hidden])')", 'a failed test needs a word on what went wrong');
  await type('.dlg [name=note]', 'Only a try'); await click('.dlg .btn.pri'); await said('Test A1 saved');
  await is('S.state.trial[0].result', 'failed', 'the result is kept'); await tab('Failed'); await is("document.querySelectorAll('.work tr[data-row]').length", 1, 'one failed test in its tab');
  await js("SCREENS.T1.open('A1')"); await click('.dlg .seg label', 'Not tested'); await click('.dlg .btn.pri'); await said('Test A1 saved'); await is("S.state.trial.filter(t=>t.result==='failed').length", 0, 'a result can be taken back'); await tab('All');
  await click('.cmd .btn', 'Save the results'); await said('saved to your downloads');
  await click('[data-theme-btn]'); await goTo('H1'); await shot('dark', 'The same screen in the dark theme.');
  // The browser logs a refused request itself. Those the walk causes on purpose are expected.
  const bad2 = p.problems.filter(x => !/status of (400|401|403)/.test(x));
  if (bad2.length) throw new Error('Browser errors: ' + bad2.join('\n'));
  writeFileSync(join(out, 'stages.json'), JSON.stringify(stages, null, 1));
  console.log(`Passed. ${stages.length} pictures in ${out}`);
} catch (e) {
  await p.shot(join(out, 'failed.png')); console.error('FAILED after picture', stages.length, '\n' + e.message, p.problems); process.exitCode = 1;
} finally { await p.close(); }
