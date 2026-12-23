'use strict';
/* Office-wide settings. The reviewer saves them; everyone can read them. */
const seg = (name, list, value, off) => `<div class="seg" role="radiogroup">${list.map(([v, t]) => `<label><input type="radio" name="${name}" value="${esc(v)}"${String(v) === String(value) ? ' checked' : ''}${off ? ' disabled' : ''}><span>${esc(t)}</span></label>`).join('')}</div>`;
const pick = (f, n) => $(`input[name="${n}"]:checked`, f)?.value;
const group = (label, html, hint, full = true) => `<div class="f${full ? ' full' : ''}"><div class="lb">${esc(label)}</div>${html}${hint ? `<div class="hint">${esc(hint)}</div>` : ''}</div>`;
const section = (title, lead, html) => `<section class="sec"><div><h2>${title}</h2><p class="lead">${lead}</p></div><div class="form">${html}</div></section>`;
const reviewer = () => S.state.user.role === 'reviewer';
SCREENS.S1 = {
  title: 'Settings', sub: 'Office-wide choices. A signed year keeps the settings it was signed with', office: true,
  draw() {
    const o = S.state.office, s = S.draft || o.settings, off = reviewer() ? '' : 'Only the reviewer can change settings';
    const tabs = [{ id: 'round', t: 'Rounding' }, { id: 'tol', t: 'Tolerance' }, { id: 'tb', t: 'Checks' }, { id: 'ai', t: 'AI corner' }, { id: 'links', t: 'Tally and Zoho' }, { id: 'office', t: 'Office and security' }, { id: 'log', t: 'Change log', n: o.changes.length }], tab = tabOf(tabs);
    const ro = off ? 'readonly' : '', z = S.state.zoho;
    const page = {
      round: () => section('Unit', 'Offered for each new year. A year can have its own on C1.', group('Show figures in', seg('unit', UNITS, s.unit, off), 'Schedule III allows crore from a total income of ₹100 crore, and hundreds or thousands only below it. A check stops a unit that is not allowed.') + group('Decimals', seg('decimals', [[0, '0'], [1, '1'], [2, '2']], s.look.decimals, off)))
        + section('How figures look', 'The trial balance itself is never rounded.', group('Negative figures', seg('minus', [['false', '(1,234.00)'], ['true', '-1,234.00']], s.look.minus, off)) + group('Nil figures', seg('zero', [['false', '–'], ['true', '0.00']], s.look.zero, off)))
        + section('Rounding differences', 'Rounded lines can miss a rounded total by the last digit.', group('When this happens', seg('footnote', [['false', 'Leave it to the reader'], ['true', 'Say so below the statement']], s.look.footnote, off), 'FinStruct rounds the exact total. It never changes a line to make a column add up.')),
      tol: () => section('Difference allowed', 'For small rounding differences in the client\'s export. Only the reviewer sets it.', field('Accept a trial balance that is out by up to ₹', input('tolerance', paise(s.tolerance), ro + ' inputmode="decimal"'), false, 'Nil or more. It comes as ₹ 3. Above this limit the file is refused. The limit applies to this year and last year separately. A signed year keeps the limit it was signed with.'))
        + section('What happens within the limit', 'These steps cannot be switched off.', `<ul class="chk full">${['The difference stays visible on C2, below the balance sheet and in the checks on G2', 'The person who accepts it is recorded', 'No ledger is changed and no balancing entry is made', 'An entry on M2 must still balance exactly'].map(t => `<li><span class="t tk ok">✓</span><span>${t}</span></li>`).join('')}</ul>`),
      tb: () => section('Blank placeholders when signing', 'Tables in the notes that wait for client records, such as ageing and loan terms.', group('When one is still blank', seg('blanks', [['stop', 'The year cannot be signed'], ['warn', 'Warn only']], s.blanks, off), 'Under Warn only the reviewer signs with a reason, and the blanks go into the audit trail. A client can have its own choice on C1. A table that does not agree with the books, or an unanswered fact, always stops signing. A blank table is printed as To be filled.')),
      ai: () => {
        const a = s.ai, on = a.mode !== 'off', cloud = a.mode === 'cloud';
        return section('AI use', 'All statements, notes and checks work without this. The built-in agents run on this computer and need no key.', group('Outside AI', seg('mode', [['off', 'Off'], ['local', 'Local model'], ['cloud', 'Cloud, masked']], a.mode, off).replaceAll('type="radio"', 'type="radio" data-change="shape"'), 'It gives an opinion on ledgers the agents could not settle. It never confirms, posts or signs. Turn it on here, then for each client on C1.'))
          + `<div data-ai${on ? '' : ' hidden'}>` + section('Provider and key', o.windows ? 'The key is kept in Windows Credential Manager, never in a file or a client folder.' : 'On this system the key is kept until FinStruct closes. On Windows it is kept in Credential Manager.',
            `<div${cloud ? '' : ' hidden'}>${field('Provider', select('provider', [['anthropic', 'Anthropic (Claude)'], ['compatible', 'Compatible service (OpenAI format)']], a.provider, off).replace('<select', '<select data-change="shape"'))}</div>${field('Model', input('model', a.model, ro + ' maxlength="100"'))}
<div class="full"${cloud && a.provider === 'anthropic' ? ' hidden' : ''}>${field('Address', input('address', a.address, ro + ' placeholder="http://localhost:11434/v1"'), true, 'For a compatible cloud service or a local model such as Ollama.')}</div>
${group('API key', `<div class="acts" style="margin:0"><span class="chip ${o.ai_key ? 'ok' : ''}">${o.ai_key ? 'Saved' : 'Not saved'}</span>${off ? '' : btn(o.ai_key ? 'Replace key' : 'Save key', 'ai_key') + (o.ai_key ? btn('Remove key', 'ai_key_drop') : '') + btn('Test connection', 'ai_test')}</div>`, 'The default Claude model keeps what it is sent for 30 days under Anthropic\'s terms. The test sends one made-up ledger name.')}`)
          + section('Limits', 'A run stops asking when it reaches the limit. One call covers up to 25 ledgers.', field('Calls in one run', input('per_run', a.per_run, ro + ' inputmode="numeric"')) + field('Calls in one day', input('per_day', a.per_day, ro + ' inputmode="numeric"'))) + '</div>'
          + section('What leaves this computer', 'Only words from the accounting library pass. Names, places and numbers are replaced, and amounts are never sent.', `<div class="full">${field('Try a ledger name', input('try', S.tryText || 'Kalyani Packaging Co - creditor', 'maxlength="200"'), true)}<div class="acts">${btn('Preview masking', 'preview')}</div>${S.tried === undefined ? '' : `<div class="src" style="margin-top:9px">${esc(S.tried)}</div>`}</div>`)
          + (o.ai_log.length ? `<h3 class="eh">Sent so far</h3>${table([['When', 150], ['Who', 110], ['Model', 150], ['Exactly what was sent'], ['Result', 200]], o.ai_log.map(r => `<tr><td class="mono">${esc(r[0])}</td><td>${esc(r[1])}</td><td>${esc(r[2])}</td><td style="white-space:pre-wrap;font:400 11.5px/1.5 var(--f-num)">${esc(r[3])}</td><td style="white-space:normal">${esc(r[4])}</td></tr>`))}` : '');
      },
      links: () => section('TallyPrime', 'Reads the trial balance from Tally on this computer or the office network.', field('Computer', input('tally_host', s.tally_host, ro)) + field('Port', input('tally_port', s.tally_port, ro + ' inputmode="numeric"')) + `<div class="acts full" style="margin:0">${btn('Test Tally', 'tally')}</div>`)
        + section('Zoho Books', 'Reads the trial balance, balance sheet and profit and loss. FinStruct gets a read-only sign-in.', `<div class="full"><span class="chip ${z.connected ? 'ok' : ''}">${z.connected ? 'Connected' : 'Not connected'}</span><div class="acts">${z.connected ? btn('Test Zoho Books', 'zoho') + btn('Disconnect', 'zoho_forget') : btn('Connect Zoho Books', 'zoho')}</div></div>`),
      office: () => section('Colour', 'Kept on this computer for the person who uses it.', group('Accent', `<span class="sw">${[['slate', '#2F6F8F'], ['aubergine', '#77216F'], ['orange', '#E95420']].map(([a, c]) => `<button type="button" data-accent="${a}" aria-label="${a}" aria-pressed="${document.documentElement.dataset.accent === a}" style="background:${c}"></button>`).join('')}</span>`))
        + section('The CA who signs', 'Printed below every statement and the auditor\'s report. A client with another signing CA is given that name on R2. The UDIN belongs to one client year, so it is entered on G2.',
          group('Signs as', seg('signs_as', [['partner', 'Partner of a firm'], ['proprietor', 'Proprietor of a firm'], ['individual', 'Individual practitioner']], s.look.signs_as || 'partner', off), 'An individual practitioner signs in their own name. The firm\'s name and number are then not printed.')
          + field('Name of the CA', input('signer', s.look.signer || '', ro)) + field('ICAI membership number', input('member_no', s.look.member_no || '', ro + ' inputmode="numeric" maxlength="6"')) + field('Firm name', input('firm', s.look.firm, ro)) + field('Firm registration number', input('firm_no', s.look.firm_no, ro)) + field('Place of signing', input('place', s.look.place, ro)))
        + section('Sign-in', 'The preparer and the reviewer must be two people.', group('Sign out when idle for', seg('idle', [[15, '15 minutes'], [30, '30 minutes'], [60, '60 minutes']], s.idle, off)))
        + section('Saving files', 'Each file is offered in the client\'s own folder, under its year.', group('When a file is saved', seg('ask_save', [['true', 'Ask me where'], ['false', 'Straight to the client\'s folder']], s.ask_save, off), 'A client\'s folder is set on C1.'))
        + section('Data and backup', 'Client data stays in the folder you choose.', field('Data folder', `<span class="withbtn">${input('data', o.data, 'readonly')}${btn('Change', 'move', { off })}</span>`, true) + field('Backup folder', input('backup_folder', s.backup_folder, ro + ' placeholder="A folder named backups beside the data"'), true, 'A second drive is safer. A backup is encrypted with the same key as the data.') + group('Back up', seg('backup', [['off', 'Only by hand'], ['lock', 'When a year is signed'], ['daily', 'Every day'], ['both', 'Both']], s.backup, off)) + `<div class="acts full" style="margin:0">${btn('Back up now', 'backup', { off })}${why(o.last_backup ? 'Last: ' + o.last_backup.split('|')[1] : 'No backup yet')}</div>`)
        + section('Encryption', 'The database and its backups are encrypted (AES-256). The key is kept in Windows Credential Manager. Saved Excel, Word and PDF files are not encrypted.', group('Recovery key', `<div class="acts" style="margin:0">${btn('Show the recovery key', 'recovery', { off })}</div>`, 'Needed if this computer or its Windows user is lost. Without it, nobody can open the data or a backup.')),
      log: () => table([['When', 160], ['Who', 130], ['What', 170], ['Detail']], o.changes.map(r => `<tr><td class="mono">${esc(r[0])}</td><td>${esc(r[1])}</td><td><b>${esc(r[2])}</b></td><td style="white-space:normal;padding:7px 8px">${esc(r[3])}</td></tr>`)),
    }[tab]();
    return { tabs, tab, body: `<form class="pagebody" id="settings">${page}</form>`, cmd: tab === 'log' ? '' : btn('Save settings', 'save', { main: true, off }) + (off ? '' : btn('Restore defaults', 'defaults') + why('Every change is logged with the person and the time')) };
  },
  on: {
    shape() { S.draft = readSettings(); draw(); },
    async save() { const v = await api('do/settings_save', { settings: readSettings() }); S.draft = null; await refresh(); say(v.changed ? 'Settings saved' : 'Nothing was changed'); },
    defaults: () => dialog('Restore the defaults', '<p>Rounding, the trial balance limit, AI, Tally, sign-out and backup go back to how FinStruct came. The details of the firm and of the CA who signs stay, and so do saved keys.</p>', 'Restore', async () => {
      const d = structuredClone(S.state.office.defaults), l = S.state.office.settings.look;
      Object.assign(d.look, { firm: l.firm, firm_no: l.firm_no, place: l.place, signs_as: l.signs_as || '', signer: l.signer || '', member_no: l.member_no || '' });
      await api('do/settings_save', { settings: d }); S.draft = null; await refresh(); say('Defaults restored');
    }),
    ai_key: () => dialog('Save the API key', `<div class="form">${field('API key', '<input name="key" type="password" autocomplete="off" required>', true, 'It is never shown again, logged or written to the database.')}</div>`, 'Save key', async f => { S.draft = readSettings(); await api('do/ai_key', { key: val(f, 'key') }); await refresh(); say('Key saved'); }),
    ai_key_drop: () => dialog('Remove the API key', '<p>AI suggestions stop until a key is saved again.</p>', 'Remove', async () => { await api('do/ai_key_drop', {}); await refresh(); say('Key removed'); }),
    async ai_test() { const v = readSettings(); if (JSON.stringify(v.ai) !== JSON.stringify(S.state.office.settings.ai)) throw new Error('Save the settings first, then test'); await api('do/ai_test', {}); say('The service answered correctly'); },
    async preview() { const f = $('#settings'); S.draft = readSettings(); S.tryText = val(f, 'try'); S.tried = (await api('do/ai_preview', { text: S.tryText, client: S.y?.client.name || '' })).text; draw(); },
    async tally() { const f = $('#settings'), l = await api('do/tally_companies', { host: val(f, 'tally_host'), port: +val(f, 'tally_port') }); say(l.length ? `Tally answered. Open: ${l.map(c => c.name).join(', ')}` : 'Tally answered, but no company is open'); },
    zoho: () => zohoSignIn(async () => { const l = await api('do/zoho_orgs', {}); await refresh(); say(`Zoho Books answered. ${l.length} ${l.length === 1 ? 'organisation' : 'organisations'}`); }),
    zoho_forget: () => SCREENS.C2.on.zoho_forget(),
    async recovery() { const v = await api('do/recovery_key', {}); dialog('Recovery key', `<p>Write it down and keep it away from this computer, like a safe key. To open the data elsewhere, save it as recovery-key.txt beside the database and start FinStruct.</p><p class="mono" style="word-break:break-all;user-select:all">${esc(v.key)}</p>`, 'Done', async () => {}); },
    move: () => dialog('Change the data folder', `<p>The data is copied to the new folder and checked before FinStruct changes over. The old file stays where it is, under the name finstruct moved, until you delete it.</p><div class="form">${folderField('')}</div>`, 'Move the data', async f => { const v = await api('move_data', { folder: val(f, 'folder') }); await refresh(); say('The data is now in ' + v.folder); }),
    async backup() { const v = await api('do/backup_now', {}); await refresh(); say(v.file ? 'Backed up to ' + v.file : 'There is nothing to back up'); },
  },
};
/* The settings with what is on this tab laid over them; the other tabs keep what they had. */
function readSettings() {
  const f = $('#settings'), s = structuredClone(S.draft || S.state.office.settings);
  const put = (o, k, v, as = String) => { if (v !== undefined && v !== null) o[k] = as(v); };
  const text = n => f.elements[n] ? val(f, n) : undefined, yes = v => v === 'true';
  put(s, 'unit', pick(f, 'unit')); const yn = pick(f, 'ask_save');
  if (yn) s.ask_save = yn === 'true';
  if (f.elements.tolerance) { const t = val(f, 'tolerance').replace(/[,₹\s]/g, ''); if (!/^\d+(\.\d{1,2})?$/.test(t)) throw new Error('Enter the tolerance in rupees, such as 3 or 2.50'); s.tolerance = Math.round(+t * 100); }
  put(s, 'idle', pick(f, 'idle'), Number); put(s, 'backup', pick(f, 'backup')); put(s, 'blanks', pick(f, 'blanks'));
  put(s.look, 'decimals', pick(f, 'decimals'), Number);
  for (const k of ['minus', 'zero', 'footnote']) put(s.look, k, pick(f, k), yes);
  for (const k of ['firm', 'firm_no', 'place', 'signer', 'member_no']) put(s.look, k, text(k));
  put(s.look, 'signs_as', pick(f, 'signs_as'));
  put(s, 'backup_folder', text('backup_folder')); put(s, 'tally_host', text('tally_host')); put(s, 'tally_port', text('tally_port'), Number);
  put(s.ai, 'mode', pick(f, 'mode'));
  for (const k of ['provider', 'model', 'address']) put(s.ai, k, text(k));
  for (const k of ['per_run', 'per_day']) put(s.ai, k, text(k), Number);
  return s;
}
