'use strict';
const KIND = { bs: 'Balance sheet', pl: 'Profit and loss', bs_sch3: 'Balance sheet, Schedule III', pl_sch3: 'Profit and loss, Schedule III' };
SCREENS.C2 = {
  title: 'Trial balance import', sub: 'From a file, from Tally or from Zoho Books. It is accepted only if both years sum to zero, or are within the limit set in Settings',
  draw() {
    const y = S.y, p = y.pending, off = noEdit();
    const tabs = [{ id: 'tb', t: 'Trial balance', n: p ? p.tb.rows.length : y.ledgers.length }, { id: 'compare', t: 'Compare with the books', n: y.reports.length }], tab = tabOf(tabs);
    if (tab === 'compare') return { tabs, tab, body: compareBody(y), cmd: btn('Read from Zoho Books', 'zoho_reports', { main: true, off }) + btn('Open an exported report', 'report_file', { off: off ? ' ' : '' }) + why('Only compares. It never changes a figure') };
    const sources = btn('From Tally', 'tally', {});
    const rows = p ? p.tb.rows : y.ledgers, notes = p ? p.tb : y.tb_notes, twice = {};
    rows.forEach(r => { twice[r.name] = (twice[r.name] || 0) + 1; });
    const line = (r, i) => `<tr><td class="rn">${i + 1}</td><td title="${esc(r.name)}">${esc(r.name)}</td><td class="fo">${esc(r.group || '')}</td><td class="num fo">${r.cy > 0 ? paise(r.cy) : ''}</td><td class="num fo">${r.cy < 0 ? paise(r.cy) : ''}</td><td class="num">${r.cy ? side(r.cy) : '–'}</td><td class="num">${r.py ? side(r.py) : '–'}</td><td class="tk d"${twice[r.name] > 1 ? ' title="The same name appears twice">2' : '>'}</td></tr>`;
    const sum = (k, s) => rows.reduce((a, r) => a + (Math.sign(r[k]) === s ? Math.abs(r[k]) : 0), 0);
    const out = ['cy', 'py'].map(k => rows.reduce((a, r) => a + r[k], 0));
    const list = v => (v || []).map(x => `<li>${esc(x)}</li>`).join('');
    let body;
    if (S.tbErrors) body = `<div class="grid"><div class="empty"><h3>This trial balance was not accepted</h3><p>${esc(S.tbErrors.source)}</p><ul class="errs">${list(S.tbErrors.errors)}</ul><p>Nothing was imported. Correct it at the source and read it again.</p></div></div>`;
    else if (!rows.length) body = `<div class="grid"><div class="empty"><h3>No trial balance yet</h3><p>One row per ledger, with a closing balance for this year and last year. A credit is negative, or in its own column.</p><div class="drop"><b>Drop an Excel or CSV file here</b><br>or use the buttons above</div></div></div>`;
    else body = `<div class="${out[0] || out[1] ? 'stack' : 'only'}">${out[0] || out[1] ? `<div class="msg warn tbdiff"><b>Out by ₹ ${side(out[0])} this year and ₹ ${side(out[1])} last year.</b> This is within the office's limit of ₹ ${paise(y.tolerance)}, so it can be used. The difference stays visible on F1 and G2. No ledger is changed.</div>` : ''}` + gridWrap('Trial balance', table([['#', 44, 'num'], ['Ledger'], ['Group', 260, '', true], ['Debit ₹', 150, 'num', true], ['Credit ₹', 150, 'num', true], ['This year ₹', 160, 'num'], ['Last year ₹', 160, 'num'], ['', 34]], rows.map(line), `<tfoot><tr class="tot fo"><td></td><td>Total</td><td class="fo"></td><td class="num fo">${paise(sum('cy', 1))}</td><td class="num fo">${paise(sum('cy', -1))}</td><td class="num">${out[0] ? 'Out by ' + side(out[0]) : '0'}</td><td class="num">${out[1] ? 'Out by ' + side(out[1]) : '0'}</td><td></td></tr></tfoot>`), `Debit <b>${rs(sum('cy', 1))}</b> · Credit <b>${rs(sum('cy', -1))}</b>${out[0] || out[1] ? '' : ' · both years sum to zero'}${Object.values(twice).some(n => n > 1) ? ' · 2 marks a name that appears twice' : ''}`) + '</div>';
    const sideBar = rows.length && !S.tbErrors ? part('Source', `<div class="kv"><span>From</span><span>${esc(p ? p.source : y.source)}</span><span>Ledgers</span><span>${rows.length}</span></div>`) + part('To know', `<ul class="errs">${list(notes?.notes)}${list((notes?.left_out || []).map(x => 'Left out: ' + x)) || ''}</ul>${notes?.notes?.length || notes?.left_out?.length ? '' : '<p class="nt">Nothing unusual was found.</p>'}`) + part('Columns read', `<div class="kv">${(notes?.columns || []).map(c => `<span>${esc(c[0])}</span><span>${esc(c[1])}</span>`).join('')}</div>`, false) : '';
    const cmd = p ? btn('Accept trial balance', 'accept', { main: true, off }) + btn('Do not use it', 'drop') + why('The agents start when you accept. Accepting does not confirm any head')
      : btn(y.ledgers.length ? 'Read a new file' : 'Choose a file', 'file', { main: true, off }) + (off ? '' : sources) + more(!off && btn('From Zoho Books', 'zoho'), btn('Download a template', 'template'));
    return { tabs, tab, body, cmd, side: sideBar };
  },
  dropped: async f => { if (!canEdit()) throw new Error(noEdit()); await readTb('tb_file', f); },
  on: {
    file: () => pickFile('.xlsx,.xls,.xlsm,.xlsb,.csv', f => readTb('tb_file', f)),
    template: () => download('template'),
    async drop() { await act('tb_drop'); },
    async accept() { const had = S.y.ledgers.length; await act('tb_accept', {}, v => had ? `Accepted. ${v.kept} ledgers keep the head you confirmed` : 'Accepted. The agents have proposed a head for each ledger'); go('M1'); },
    tally() {
      let { tally_host: host, tally_port: port } = S.state.office.settings;
      dialog('Read from Tally', `<p>Open the company in TallyPrime on this computer or the office network. In Tally: F1, Settings, Connectivity, and let it act as Both or Server. FinStruct only reads.</p><div class="form">${field('Computer', input('host', host))}${field('Port', input('port', port, 'inputmode="numeric"'))}</div>`, 'Find companies', async f => {
        host = val(f, 'host'); port = +val(f, 'port');
        const list = await api('do/tally_companies', { host, port });
        if (!list.length) throw new Error('No company is open in Tally');
        dialog('Read from Tally', `<div class="form">${field('Company', select('company', list.map(c => [c.name, c.name])), true)}</div><p class="nt">Reads every ledger with its group for ${fy(S.y.year_end)} and ${fy(S.y.year_end - 1)}. A large company can take a minute.</p>`, 'Read trial balance', g => readTb('tally_tb', { host, port, company: val(g, 'company') }));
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
async function readTb(action, body) {
  S.tbErrors = null; S.tab.C2 = 'tb';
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
