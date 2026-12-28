'use strict';
const TB_FILES = '.xlsx,.xls,.xlsm,.xlsb,.csv';
/* ---------- which column is which ---------- */
/* Looks at a file first. When the columns are clear it is read at once; otherwise a person points to them. */
async function openFile(file, use, extra = {}) {
  S.tbErrors = null;
  const look = await api('do/tb_look', { year: S.y.id, ...file });
  S.file = { ...file, use, extra, look, layout: look.layout, open: !look.sure };
  if (look.sure) await readFile(); else draw();
}
async function readFile() {
  const { name, data, use, extra, layout } = S.file;
  try {
    if (use === 'tb') await readTb('tb_file', { name, data, layout });
    else if (use === 'py') { await act('py_file', { name, data, layout }, v => `Last year is read: ${v.found} ledgers found${v.new ? `, ${v.new} only in last year` : ''}`); S.file = null; draw(); return; }
    else if (use === 'day') { await act('group_at', { name, data, layout, ...extra }, v => `${extra.branch}: ${v.ledgers} ledgers on the day it joined`); S.file = null; draw(); return; }
    else { await act('branch_add', { name, data, layout, ...extra }, v => v.copy_problem || `${extra.branch}: ${v.ledgers} ledgers`); S.file = null; draw(); return; }
    S.file.open = false;
  } catch (e) { S.file.open = true; draw(); throw e; }
  draw();
}
function matchView() {
  const f = S.file, { sheets, roles } = f.look, g = sheets.find(s => s.name === f.layout.sheet) || sheets[0], n = Math.max(...g.rows.map(r => r.length), 1), at = Object.fromEntries(Object.entries(f.layout.cols).map(([k, i]) => [i, k]));
  const pickRole = i => `<select data-change="match_col" data-arg="${i}" aria-label="Column ${i + 1}"><option value="">Leave out</option>${roles.map(([k, t]) => `<option value="${k}"${at[i] === k ? ' selected' : ''}>${esc(t)}</option>`).join('')}</select>`;
  const cols = [...Array(n).keys()], has = (...k) => k.some(x => x in f.layout.cols), ready = has('name') && has('cy', 'book', 'debit', 'credit', 'final_dr', 'final_cr');
  const rows = g.rows.map((r, i) => `<tr class="${i === f.layout.head ? 'sel' : i < f.layout.head ? 'before' : ''}"><td class="rn"><button class="tb" data-act="match_head" data-arg="${i}" title="The headings are in this row">${i + 1}</button></td>${cols.map(c => `<td title="${esc(r[c] || '')}">${esc(r[c] || '')}</td>`).join('')}</tr>`);
  const what = { tb: 'trial balance', py: 'trial balance of last year', branch: `trial balance of ${f.extra.branch}`, day: `trial balance of ${f.extra.branch} on the day it joined` }[f.use];
  return {
    cmd: btn('Read it this way', 'match_read', { main: true, off: ready ? '' : 'Point to the ledger name and a closing balance' }) + btn('Stop', 'match_stop') + (f.use !== 'py' && has('adj_dr', 'adj_cr', 'final_dr', 'final_cr') ? `<label class="why"><input type="checkbox" data-change="match_before"${f.layout.before_adjustments ? ' checked' : ''}> Leave out the adjustments in the file</label>` : ''),
    body: `<div class="stack"><div class="bar"><b>${esc(f.name)}</b><span class="nt">Which column holds what in this ${esc(what)}? Press the number of the row that holds the headings.</span>${sheets.length > 1 ? `<label class="nt">Sheet <select data-change="match_sheet">${sheets.map(s => `<option${s === g ? ' selected' : ''}>${esc(s.name)}</option>`).join('')}</select></label>` : ''}</div><div class="grid"><table class="match" style="width:${54 + 170 * n}px"><colgroup><col style="width:54px">${cols.map(() => '<col style="width:170px">').join('')}</colgroup><thead><tr><th>Row</th>${cols.map(c => `<th>${pickRole(c)}</th>`).join('')}</tr></thead><tbody>${rows.join('')}</tbody></table></div></div>`,
  };
}
const lookAgain = async (sheet, head) => { const f = S.file, look = await api('do/tb_look', { year: S.y.id, name: f.name, data: f.data, sheet, head }); f.look = look; f.layout = look.layout; draw(); };
const MATCH = {
  match() { S.file.open = true; S.tbErrors = null; draw(); },
  match_sheet: (_, el) => lookAgain(el.value, 0),
  match_head: i => lookAgain(S.file.layout.sheet, +i),
  match_col(i, el) { const c = S.file.layout.cols; for (const k in c) if (c[k] === +i || k === el.value) delete c[k]; if (el.value) c[el.value] = +i; draw(); },
  match_before(_, el) { S.file.layout.before_adjustments = el.checked; },
  match_read: () => readFile(),
  match_stop() { S.file = null; draw(); },
};
/* ---------- last year ---------- */
function lastYear(tabs, off) {
  const y = S.y, sum = y.ledgers.reduce((a, l) => a + l.py, 0), any = y.ledgers.some(l => l.py), type = S.typing && !off;
  if (!y.ledgers.length) return { tabs, tab: 'last', body: empty('Bring in this year first', 'Last year\'s figures are laid beside the ledgers of this year.') };
  const row = l => `<tr><td title="${esc(l.name)}">${esc(l.name)}</td><td class="num">${l.cy ? side(l.cy) : '–'}</td><td class="num${type ? ' ed' : ''}">${type ? `<input data-py="${l.id}" inputmode="decimal" value="${l.py ? (l.py < 0 ? '-' : '') + paise(l.py) : ''}" aria-label="Last year, ${esc(l.name)}">` : l.py ? side(l.py) : '–'}</td></tr>`;
  const cmd = type ? btn('Save last year', 'last_save', { main: true }) + btn('Stop', 'last_stop') + why('A credit is negative. Last year must also sum to zero')
    : btn('Read last year\'s trial balance', 'last_file', { main: true, off }) + btn('Type the figures', 'last_type', { off: off ? ' ' : '' }) + why(any ? '' : 'Not needed in the first year of a client');
  return { tabs, tab: 'last', cmd, body: gridWrap('Last year', table([['Ledger'], ['This year ₹', 180, 'num'], ['Last year ₹', 180, 'num']], y.ledgers.map(row)), any ? `Last year ${sum ? 'is out by ' + side(sum) : 'sums to zero'}. A year that is already in FinStruct is used by itself` : 'No figures for last year yet', type ? 'typing' : '') };
}
function openings(tabs, off) {
  const y = S.y, o = y.openings;
  const gaps = o.gaps.map(g => `<tr><td>${esc(g.name)}</td><td class="num">${side(g.closed)}</td><td class="num">${side(g.open)}</td><td class="num">${side(g.closed - g.open)}</td></tr>`);
  const list = o.entries.map(e => `<tr><td class="mono">E-${String(e.no).padStart(2, '0')}</td><td>${esc(e.narration)}</td><td>${e.exact ? 'Explains these ledgers exactly' : 'Touches these ledgers'}</td><td class="num">${off ? '' : btn('Bring it forward', 'bring', { arg: e.id })}</td></tr>`);
  return { tabs, tab: 'open', cmd: o.left ? btn(y.openings_why ? 'Change the reason' : 'Give a reason', 'why_open', { off }) : why('The opening balances agree with last year\'s closing'), body: `<div class="pagebody">${y.openings_why ? `<div class="msg">Explained: ${esc(y.openings_why)}</div>` : ''}${list.length ? `<h3 class="eh">Last year's entries that the client seems not to have passed</h3>${table([['No.', 64], ['Entry'], ['', 230], ['', 150, 'num']], list)}` : ''}<h3 class="eh">Openings against last year's closing</h3>${table([['Ledger'], ['Closed last year ₹', 170, 'num'], ['Opened this year ₹', 170, 'num'], ['Difference ₹', 170, 'num']], gaps)}</div>` };
}
const KIND = { bs: 'Balance sheet', pl: 'Profit and loss', bs_sch3: 'Balance sheet, Schedule III', pl_sch3: 'Profit and loss, Schedule III' };
SCREENS.C2 = {
  title: 'Trial balance import', sub: 'From a file, from Tally or from Zoho Books. It is accepted only if both years sum to zero, or are within the limit set in Settings',
  draw() {
    const y = S.y, p = y.pending, off = noEdit(), o = y.openings;
    if (y.group?.is) {
      const rows = y.ledgers.map((l, i) => `<tr><td class="rn">${i + 1}</td><td>${esc(l.name)}</td><td class="num">${l.cy ? side(l.cy) : '–'}</td><td class="num">${l.py ? side(l.py) : '–'}</td></tr>`);
      return { cmd: btn('Open the group', 'group', { main: true }) + why('Its figures come from the entities on C4'), body: rows.length ? gridWrap('Entities added up', table([['#', 40, 'num'], ['Ledger'], ['This year ₹', 180, 'num'], ['Last year ₹', 180, 'num']], rows), 'Each entity reads its trial balance in its own year. Nothing is read into the group itself', 'wrap') : empty('The figures of a group come from its entities', 'Read the trial balance of each entity in its own year, then add up the group on C4.') };
    }
    if (S.file?.open && !['branch', 'day'].includes(S.file.use)) return matchView();
    const tabs = [{ id: 'tb', t: 'Trial balance', n: p ? p.tb.rows.length : y.ledgers.length }, { id: 'last', t: 'Last year' }, ...(o ? [{ id: 'open', t: 'Opening balances', n: y.openings_why ? 0 : o.left, hot: true }] : []), { id: 'compare', t: 'Compare with the books', n: y.reports.length }], tab = tabOf(tabs);
    if (tab === 'last') return lastYear(tabs, off);
    if (tab === 'open') return openings(tabs, off);
    if (tab === 'compare') return { tabs, tab, body: compareBody(y), cmd: btn('Read from Zoho Books', 'zoho_reports', { main: true, off }) + btn('Open an exported report', 'report_file', { off: off ? ' ' : '' }) + why('Only compares. It never changes a figure') };
    const sources = btn('From Tally', 'tally', {});
    const rows = p ? p.tb.rows : y.ledgers, notes = p ? p.tb : y.tb_notes, twice = {};
    rows.forEach(r => { twice[r.name] = (twice[r.name] || 0) + 1; });
    const line = (r, i) => `<tr><td class="rn">${i + 1}</td><td title="${esc(r.name)}">${esc(r.name)}</td><td class="fo">${esc(r.group || '')}</td><td class="num fo">${r.cy > 0 ? paise(r.cy) : ''}</td><td class="num fo">${r.cy < 0 ? paise(r.cy) : ''}</td><td class="num">${r.cy ? side(r.cy) : '–'}</td><td class="num">${r.py ? side(r.py) : '–'}</td><td class="tk d"${twice[r.name] > 1 ? ' title="The same name appears twice">2' : '>'}</td></tr>`;
    const sum = (k, s) => rows.reduce((a, r) => a + (Math.sign(r[k]) === s ? Math.abs(r[k]) : 0), 0);
    const out = ['cy', 'py'].map(k => rows.reduce((a, r) => a + r[k], 0));
    const list = v => (v || []).map(x => `<li>${esc(x)}</li>`).join('');
    const wait = y.awaiting && !p ? '<div class="msg warn tbdiff"><b>These figures are last year\'s closing.</b> Read the trial balance of this year. Its heads are already in place.</div>' : '';
    let body;
    if (S.tbErrors) body = `<div class="grid"><div class="empty"><h3>This trial balance was not accepted</h3><p>${esc(S.tbErrors.source)}</p><ul class="errs">${list(S.tbErrors.errors)}</ul><p>Nothing was imported. Correct it at the source and read it again.</p>${S.file ? `<div class="acts">${btn('Match the columns yourself', 'match')}</div>` : ''}</div></div>`;
    else if (!rows.length) body = `<div class="grid"><div class="empty"><h3>No trial balance yet</h3><p>Any layout will do. FinStruct skips title lines and finds the columns. When it is not sure, you point to them once, and it remembers them for this client.</p><div class="drop"><b>Drop an Excel or CSV file here</b><br>or use the buttons above</div></div></div>`;
    else body = `<div class="${out[0] || out[1] || wait ? 'stack' : 'only'}">${wait ? `<div>${wait}</div>` : out[0] || out[1] ? `<div class="msg warn tbdiff"><b>Out by ₹ ${side(out[0])} this year and ₹ ${side(out[1])} last year.</b> This is within the office's limit of ₹ ${paise(y.tolerance)}, so it can be used. The difference stays visible on F1 and G2. No ledger is changed.</div>` : ''}` + gridWrap('Trial balance', table([['#', 44, 'num'], ['Ledger'], ['Group', 260, '', true], ['Debit ₹', 150, 'num', true], ['Credit ₹', 150, 'num', true], ['This year ₹', 160, 'num'], ['Last year ₹', 160, 'num'], ['', 34]], rows.map(line), `<tfoot><tr class="tot fo"><td></td><td>Total</td><td class="fo"></td><td class="num fo">${paise(sum('cy', 1))}</td><td class="num fo">${paise(sum('cy', -1))}</td><td class="num">${out[0] ? 'Out by ' + side(out[0]) : '0'}</td><td class="num">${out[1] ? 'Out by ' + side(out[1]) : '0'}</td><td></td></tr></tfoot>`), `Debit <b>${rs(sum('cy', 1))}</b> · Credit <b>${rs(sum('cy', -1))}</b>${out[0] || out[1] ? '' : ' · both years sum to zero'}${Object.values(twice).some(n => n > 1) ? ' · 2 marks a name that appears twice' : ''}`) + '</div>';
    const sideBar = rows.length && !S.tbErrors ? part('Source', `<div class="kv"><span>From</span><span>${esc(p ? p.source : y.source)}</span><span>Ledgers</span><span>${rows.length}</span></div>`) + part('To know', `<ul class="errs">${list(notes?.notes)}${list((notes?.left_out || []).map(x => 'Left out: ' + x)) || ''}</ul>${notes?.notes?.length || notes?.left_out?.length ? '' : '<p class="nt">Nothing unusual was found.</p>'}`) + part('Columns read', `<div class="kv">${(notes?.columns || []).map(c => `<span>${esc(c[0])}</span><span>${esc(c[1])}</span>`).join('')}</div>`, false) : '';
    const cmd = p ? btn('Accept trial balance', 'accept', { main: true, off }) + btn('Do not use it', 'drop') + (S.file && !off ? btn('Match the columns', 'match') : '') + (S.file && S.state.office.settings.keep_copy ? why('The agents start when you accept') + must('A copy goes to the client\'s folder, not encrypted') : why('The agents start when you accept. Accepting does not confirm any head')) + noReal()
      : btn(y.ledgers.length ? 'Read a new file' : 'Choose a file', 'file', { main: true, off }) + (off ? '' : sources) + more(!off && btn('From Zoho Books', 'zoho'), btn('Save the empty template', 'template'), y.ledgers.length && btn('Save the template with these ledgers', 'filled')) + noReal();
    return { tabs, tab, body, cmd, side: sideBar };
  },
  dropped: async f => { if (!canEdit()) throw new Error(noEdit()); await openFile(f, 'tb'); },
  on: {
    ...MATCH,
    group: () => go('C4'),
    file: () => pickFile(TB_FILES, f => openFile(f, 'tb')),
    template: () => download('template?format=' + S.y.format),
    filled: () => download('template?year=' + S.y.id),
    last_file: () => pickFile(TB_FILES, f => openFile(f, 'py')),
    last_type() { S.typing = true; draw(); },
    last_stop() { S.typing = false; draw(); },
    async last_save() { const cells = Object.fromEntries($$('[data-py]').map(i => [i.dataset.py, i.value.trim()])); await act('py_typed', { cells }, 'Last year is saved'); S.typing = false; draw(); },
    bring: id => act('bring_forward', { entry: +id }, v => `E-${String(v.no).padStart(2, '0')} drafted. The reviewer posts it on M2`),
    why_open: () => askReason('Explain the opening balances', 'Say why they differ from last year\'s closing. The reason goes to the reviewer.', 'Save', reason => act('openings_why', { reason }, 'Saved')),
    async drop() { S.file = null; await act('tb_drop'); },
    async accept() { const had = S.y.ledgers.length, v = await act('tb_accept'); S.file = null; const left = S.y.ledgers.some(l => !l.code); if (v.asked) S.tab.M2 = 'passed'; go(left ? 'M1' : v.asked ? 'M2' : 'W1'); say(v.copy_problem ? 'Accepted. ' + v.copy_problem : had ? `Accepted. ${v.kept} ledgers keep the head you confirmed` : 'Accepted. The agents have proposed a head for each ledger', !!v.copy_problem); },
    tally() {
      const { tally_host: host, tally_port: port } = S.state.office.settings;
      dialog('Read from Tally', `<p>Open the company in TallyPrime on this computer or the office network. In Tally: F1, Settings, Connectivity, and let it act as Both or Server. FinStruct only reads.</p><div class="kv"><span>Address</span><span>${esc(host)}, port ${esc(port)}. The reviewer sets it on S1</span></div>${isHere(host) ? '' : '<div class="msg warn"><b>Not encrypted on the network.</b> Ledger names and balances cross the office network as plain text.</div>'}`, 'Find companies', async () => {
        const list = await api('do/tally_companies', {});
        if (!list.length) throw new Error('No company is open in Tally');
        dialog('Read from Tally', `<div class="form">${field('Company', select('company', list.map(c => [c.name, c.name])), true)}</div><p class="nt">Reads every ledger with its group for ${fy(S.y.year_end)} and ${fy(S.y.year_end - 1)}. A large company can take a minute.</p>`, 'Read trial balance', g => readTb('tally_tb', { company: val(g, 'company') }));
      });
    },
    zoho: () => zohoOpen(org => readTb('zoho_tb', { org }), `Reads the accounts and the trial balance for ${fy(S.y.year_end)} and ${fy(S.y.year_end - 1)}.`, 'Read trial balance'),
    zoho_reports: () => zohoOpen(async (org, f) => {
      const v = await act('zoho_reports', { org, bs_sch3: val(f, 'b'), pl_sch3: val(f, 'p') });
      if (v.problems.length) dialog('Some reports were not read', `<ul class="errs">${v.problems.map(p => `<li>${KIND[p.kind]}: ${esc(p.error)}</li>`).join('')}</ul><p>Export the report from Zoho Books and use "Open an exported report" instead.</p>`);
      else say('Reports read from Zoho Books');
    }, 'Reads the balance sheet and the profit and loss.', 'Read reports', `<details class="ds"><summary>Schedule III reports</summary><p class="nt">Zoho Books does not publish an address for its Schedule III reports. If your administrator knows the report names, enter them here. Otherwise export the two reports and open the files.</p><div class="form">${field('Balance sheet report name', input('b'))}${field('Profit and loss report name', input('p'))}</div></details>`),
    report_file: () => dialog('Open an exported report', `<div class="form">${field('Which report', select('kind', Object.entries(KIND), 'bs_sch3'), true, 'An Excel or CSV export from Zoho Books or Tally.')}</div>`, 'Choose the file', async f => { const kind = val(f, 'kind'); pickFile('.xlsx,.xls,.csv', x => act('report_file', { ...x, kind }, 'Report opened')); }),
    async report_drop(kind) { await act('report_drop', { kind }); },
    zoho_forget: () => dialog('Disconnect Zoho Books', '<p>The stored sign-in is deleted from this computer. Trial balances already read stay as they are.</p>', 'Disconnect', () => act('zoho_forget', {}, 'Disconnected')),
  },
};
/* Everybody can read the passwords of the practice office. */
const noReal = () => S.state.practice ? must('Do not use a real client here') : '';
const isHere = host => /^(localhost|127(\.\d+){3})$/i.test(host);
async function readTb(action, body) {
  S.tbErrors = null; S.tab.C2 = 'tb';
  if (action !== 'tb_file') S.file = null;
  const v = await api('do/' + action, { year: S.y.id, ...body });
  if (v.errors) S.tbErrors = v;
  await refresh();
}
/* Connects once, then asks which organisation to read. */
function zohoOpen(use, text, okText, extra = '') {
  const choose = async () => {
    const orgs = await api('do/zoho_orgs', {});
    if (!orgs.length) throw new Error('This Zoho account has no organisation');
    dialog('Read from Zoho Books', `<p>${esc(text)}</p><div class="form">${field('Organisation', select('org', orgs.map(o => [o.id, o.name])), true)}</div>${extra}<p class="nt"><button type="button" class="tb" data-act="zoho_forget">Disconnect Zoho Books</button></p>`, okText, f => use(val(f, 'org'), f));
  };
  zohoSignIn(choose);
}
/* Runs `then` with a working sign-in, asking for one the first time. */
function zohoSignIn(then) {
  const z = S.state.zoho;
  if (z.connected) return then();
  dialog('Connect Zoho Books', `<p>Your Zoho administrator does this once. FinStruct gets a read-only sign-in.</p><ol class="errs"><li>Open the Zoho API console (api-console.zoho.in) and add a <b>Self Client</b>.</li><li>Under Generate Code, paste this scope: <span class="src" style="display:block;margin:4px 0">${esc(z.scopes)}</span></li><li>Copy the client ID, the client secret and the code. The code lasts a few minutes.</li></ol><div class="form">${field('Region', select('region', z.regions, z.region || 'in'))}${field('Client ID', input('client_id', '', 'autocomplete="off"'))}${field('Client secret', '<input name="client_secret" type="password" autocomplete="off">')}${field('Code', '<input name="code" type="password" autocomplete="off">')}</div><p class="nt">On Windows the sign-in is kept in Credential Manager. It is never written to the client file or the audit trail.</p>`, 'Connect', async f => {
    await api('do/zoho_connect', { region: val(f, 'region'), client_id: val(f, 'client_id'), client_secret: val(f, 'client_secret'), code: val(f, 'code') });
    S.state = await api('state');
    await then();
  }, true);
}
function compareBody(y) {
  if (!y.reports.length) return empty('Nothing to compare yet', 'Read the balance sheet and the profit and loss that Zoho Books or Tally prepared, in their regular or Schedule III layout, and see each line beside the figure here. The trial balance stays the only source of figures.');
  if (!y.pack) return empty('Confirm the mapping first', `${y.reports.map(r => KIND[r.kind]).join(', ')} read. The comparison opens when every ledger is confirmed.`, btn('Go to mapping', 'go', { arg: 'M1' }));
  return `<div class="pagebody">${y.reports.map(r => {
    const cut = r.rows.filter(x => x.state !== 'same');
    const row = x => `<tr class="${x.total ? 't' : ''}"><td style="padding-left:${8 + 14 * Math.min(x.depth, 5)}px">${esc(x.label)}</td><td class="num">${paise(x.theirs)}${x.theirs < 0 ? ' (−)' : ''}</td><td class="num">${x.ours === null ? '–' : paise(x.ours) + (x.ours < 0 ? ' (−)' : '')}</td><td>${dot({ same: 'g', differs: 'r', unmatched: 'o' }[x.state])} ${{ same: 'Same', differs: 'Differs', unmatched: 'Not matched' }[x.state]}</td></tr>`;
    const tbl = rows => `<table class="legs eg"><tr class="hd"><td>Line</td><td class="num" style="width:180px">In the books ₹</td><td class="num" style="width:180px">FinStruct ₹</td><td style="width:120px">Result</td></tr>${rows.map(row).join('')}</table>`;
    return `<section class="fp" data-full="${KIND[r.kind]}" style="padding:14px 0">${fullBtn}<h3 class="eh">${KIND[r.kind]}</h3><p class="nt">${esc(r.source)}, read ${esc(r.at)}. ${r.same} lines agree, ${r.differs} differ, ${r.unmatched} have no line of the same name here.${r.kind.endsWith('_sch3') ? ' FinStruct figures include posted entries.' : ' Compared ledger by ledger, before entries.'} ${canEdit() ? `<button class="tb" data-act="report_drop" data-arg="${r.kind}">Remove</button>` : ''}</p><div class="nofull">${cut.length ? tbl(cut) : '<div class="msg">Every line agrees.</div>'}</div><div class="onlyfull">${tbl(r.rows)}</div></section>`;
  }).join('')}</div>`;
}
