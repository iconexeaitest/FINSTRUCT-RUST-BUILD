'use strict';
const ENT = [['COMPANY', 'Company'], ['SECTION8', 'Section 8 company'], ['LLP', 'LLP'], ['PARTNERSHIP', 'Partnership'], ['TRUST', 'Trust'], ['NPO', 'Non-profit'], ['AOP_BOI', 'AOP or BOI'], ['PROPRIETORSHIP', 'Individual or proprietorship']];
const UNITS = [['rupee', 'Rupees'], ['hundred', '₹ hundred'], ['thousand', '₹ thousand'], ['lakh', '₹ lakh'], ['million', '₹ million'], ['crore', '₹ crore']];
const yearList = () => { const now = new Date(), e = now.getFullYear() + (now.getMonth() > 2 ? 1 : 0); return [e + 1, e, e - 1, e - 2, e - 3].map(x => [x, `${fy(x)}, year ended 31-03-${x}`]); };
/* The category of a client, as the server sees it. */
const catOf = (entity, division) => ({ LLP: 'LLP', PARTNERSHIP: 'FIRM', TRUST: 'TRUST', NPO: 'TRUST', AOP_BOI: 'AOP', PROPRIETORSHIP: 'IND' }[entity] || (division === 'I' ? 'AS' : 'INDAS'));
/* The formats open for a year. The server checks the same list. */
const OWN = {
  AS: ['DIV1', 'Schedule III Division I', 'Accounting Standards, for companies outside Ind AS. The year may leave out the cash flow statement where the law allows it.'],
  LLP: ['LLP', 'LLP format', 'Partners\' funds first, with contribution, current accounts and reserves, and a note for each partner.'],
  FIRM: ['PART', 'Non-corporate format, partnership firm', 'Partners\' capital and current accounts first, with a note for each partner.'],
  IND: ['PROP', 'Non-corporate format, proprietor', 'The owner\'s capital account first, with drawings and the profit of the year.'],
  AOP: ['AOP', 'Non-corporate format, association of persons', 'An income and expenditure account. The cash book can add receipts and payments.'],
  TRUST: ['NPO', 'Not-for-profit format', 'Funds first, an income and expenditure account, and receipts and payments from the cash book.'],
};
const FORMATS = (cat, end) => OWN[cat] ? [OWN[cat]]
  : +end >= 2028 ? [['IA118', 'Ind AS 118, revised format']]
  : +end === 2027 ? [['DIV2', 'Schedule III Division II'], ['IA118', 'Division II, with Ind AS 118 comparatives']] : [['DIV2', 'Schedule III Division II']];
const FORMAT_WHY = (cat, end) => OWN[cat] ? OWN[cat][2]
  : +end >= 2028 ? 'An Ind AS company uses this format from FY 2027-28. FY 2026-27 is shown beside it in the same format, with a reconciliation to Division II. It is a draft and cannot be signed yet.'
  : +end === 2027 ? 'FY 2026-27 is signed under Division II. Choose the comparatives to prepare it in the new format as well, ready for FY 2027-28.' : 'Division II applies to this year. A preview of Ind AS 118 is on F2.';
const formatField = (cat, end, now, off) => `<div data-format>${field('Format of the statements', select('format', FORMATS(cat, end), now, off || FORMATS(cat, end).length === 1), false, FORMAT_WHY(cat, end))}</div>`;
const clientCat = () => (S.y?.client || S.state.clients.find(x => x.id === S.client)).category;
const typeNote = cat => ['INDAS', 'AS'].includes(cat) ? 'A company gets a cash flow statement. Receipts and Payments is not offered.' : ['TRUST', 'AOP'].includes(cat) ? 'This entity gets an income and expenditure account. Receipts and Payments is offered with the notes.' : 'Set the entity type before the trial balance comes in. It cannot change afterwards.';
SCREENS.C1 = {
  title: 'Client master', sub: 'Facts about the client that decide which statements and formats apply',
  draw() {
    const c = S.y?.client || S.state.clients.find(x => x.id === S.client) || { name: '', cin: '', entity: 'COMPANY', division: 'II', lending: false, folder: '', print_ratios: 'yes' }, isNew = !c.id;
    const off = !preparer() ? 'Only the preparer can change this' : S.y?.locked ? 'The year is locked' : '';
    const company = ['COMPANY', 'SECTION8'].includes(c.entity), cat = catOf(c.entity, c.division || 'II'), years = S.state.years.filter(y => y.client === c.id);
    const pickOne = (n, list, v) => `<select name="${n}" ${off ? 'disabled' : ''} data-change="shape">${list.map(([k, t]) => `<option value="${k}"${k === String(v) ? ' selected' : ''}>${t}</option>`).join('')}</select>`;
    const ro = off ? 'readonly' : '', last = S.state.years.length ? null : yearList()[2][0];
    const body = `<form class="pagebody" id="client"><section class="sec"><div><h2>Client</h2><p class="lead">The name is printed on every statement.</p></div><div class="form">${field('Name', input('name', c.name, ro + ' maxlength="200"'), true)}${field('CIN or registration number', input('cin', c.cin, ro + ' maxlength="21"'))}</div></section>
<section class="sec"><div><h2>Which statements apply</h2><p class="lead">A person sets these. No agent can change them.</p></div><div class="form">${field('Entity type', pickOne('entity', ENT, c.entity))}
<div data-company${company ? '' : ' hidden'}>${field('Framework', pickOne('division', [['II', 'Ind AS · Schedule III Division II'], ['I', 'Accounting Standards · Division I']], c.division || 'II'))}</div>
<div data-ind${cat === 'INDAS' ? '' : ' hidden'}>${field('Main business is lending or investing', pickOne('lending', [['false', 'No'], ['true', 'Yes']], c.lending), false, 'If yes, the Ind AS 118 format is not offered: its categories work differently.')}</div>
${S.state.office.settings.ai.mode === 'off' ? '' : field('Outside AI suggestions for this client', pickOne('ai', [['false', 'Off'], ['true', 'On, names masked']], !!c.ai), false, 'Only ledgers the built-in agents could not settle, without names or amounts.')}
<p class="never" data-note>${typeNote(cat)}</p></div></section>
<section class="sec"><div><h2>Checks for this client</h2><p class="lead">The client's choice comes before the office's.</p></div><div class="form">${field('Blank placeholders when signing', pickOne('blanks', [['', 'Use the office setting'], ['stop', 'Stop signing'], ['warn', 'Warn only']], c.blanks || ''), false, `In force: ${(c.blanks || S.state.office.settings.blanks) === 'warn' ? 'warn only. The reviewer signs with a reason' : 'signing stops until each is filled or marked not applicable'}.`)}</div></section>
<section class="sec"><div><h2>Ratios</h2><p class="lead">They are always shown on F5.</p></div><div class="form">${field('Do you want to print ratios?', pickOne('print_ratios', [['yes', 'Yes'], ['no', 'No']], c.print_ratios || 'yes'), false, 'No leaves them out of the notes in Excel, Word and PDF.')}</div></section>
<section class="sec"><div><h2>Folder for this client</h2><p class="lead">It is made when you save, with a folder for each year.</p></div><div class="form">${folderField(c.folder, `Empty: ${S.y?.folder && !c.folder ? S.y.folder : 'the folder Clients beside the data'}. Inside each year: Trial balance, Working papers, Financial statements, Reports. Files there are not encrypted${S.state.office.settings.encrypt_files ? ' by FinStruct; Windows is asked to encrypt them' : ''}.`, off ? ' readonly' : '')}</div></section>
${isNew ? `<section class="sec" data-first><div><h2>First year</h2><p class="lead">The year decides which formats you can choose.</p></div><div class="form">${field('Financial year', select('year_end', yearList(), last ?? yearList()[2][0]).replace('<select', '<select data-change="shape"'))}${formatField(cat, last ?? yearList()[2][0], 'DIV2')}${field('Show figures in', select('unit', UNITS, S.state.office.settings.unit))}</div></section>` : ''}
${S.y ? `<section class="sec"><div><h2>This year</h2><p class="lead">${fy(S.y.year_end)}, ended 31-03-${S.y.year_end}.</p></div><div class="form">${field('Show figures in', off ? input('u', UNITS.find(u => u[0] === S.y.unit)[1], 'readonly') : select('unit', UNITS, S.y.unit), false, 'Schedule III allows crore from a total income of ₹100 crore, and hundreds or thousands only below it.')}${formatField(cat, S.y.year_end, S.y.format, off)}</div></section>` : ''}
${years.length ? `<section class="sec"><div><h2>Years</h2><p class="lead">Open one to work on it.</p></div><div>${table([['Year', 160], ['Stage', 160], ['What is next']], years.map(y => `<tr data-row="${y.id}" class="${y.id === S.y?.id ? 'sel' : ''}"><td>${fy(y.year_end)}</td><td>${dot(STAGE[y.stage][1])} ${STAGE[y.stage][0]}</td><td>${esc(y.next)}</td></tr>`))}</div></section>` : ''}</form>`;
    return { body, tabs: [], cmd: btn(isNew ? 'Add client' : 'Save changes', 'save', { main: true, off }) + (!isNew && preparer() ? (S.y?.pack && !S.y.awaiting && !years.some(y => y.year_end === S.y.year_end + 1) ? btn(`Start ${fy(S.y.year_end + 1)}`, 'next') : '') + btn('Open another year', 'year') : '') + (!isNew && reviewer() ? more(btn('Erase this client', 'erase', { arg: c.id })) : '') + (off ? '' : why('Every change is logged with the person and the time')) };
  },
  open: id => openYear(+id),
  on: {
    shape() {
      const f = $('#client'), co = ['COMPANY', 'SECTION8'].includes(val(f, 'entity')), cat = catOf(val(f, 'entity'), val(f, 'division'));
      $$('[data-company]', f).forEach(x => { x.hidden = !co; });
      $('[data-ind]', f).hidden = cat !== 'INDAS';
      const first = $('[data-first]', f);
      if (first) {
        $('[data-format]', first).outerHTML = formatField(cat, val(f, 'year_end'), val(f, 'format'));
      }
      $('[data-note]', f).textContent = typeNote(cat);
    },
    yearShape(id, el) { const f = el.closest('form, .form'); $('[data-format]', f).outerHTML = formatField(clientCat(), el.value, val(f, 'format')); },
    async save() {
      const f = $('#client'), co = ['COMPANY', 'SECTION8'].includes(val(f, 'entity')), id = S.y?.client.id || S.client || null, unit = val(f, 'unit');
      const v = await api('do/client_save', { id, name: val(f, 'name'), cin: val(f, 'cin'), entity: val(f, 'entity'), division: co ? val(f, 'division') : '', blanks: val(f, 'blanks'), folder: val(f, 'folder'), print_ratios: val(f, 'print_ratios'), lending: co && val(f, 'lending') === 'true', ai: f.elements.ai ? val(f, 'ai') === 'true' : !!S.y?.client.ai });
      S.client = v.client;
      if (!id) {
        const y = await api('do/year_new', { client: v.client, year_end: +val(f, 'year_end'), unit, format: val(f, 'format') });
        S.state = await api('state');
        await openYear(y.year, 'C2');
        return say(v.folder ? 'Client added. Its folder is ' + v.folder : 'Client added. Now bring in the trial balance');
      }
      if (S.y && unit && unit !== S.y.unit) await api('do/unit', { year: S.y.id, unit });
      if (S.y && val(f, 'format') && val(f, 'format') !== S.y.format) await api('do/format', { year: S.y.id, format: val(f, 'format') });
      await refresh();
      say(id ? 'Saved' : 'Client added');
    },
    erase(id) {
      const c = S.state.clients.find(x => x.id === +id), kept = S.state.office.settings.retention;
      dialog('Erase this client', `<p>Every year, ledger, entry, note, paper, signed report and answer of <b>${esc(c.name)}</b> is deleted. It cannot be brought back. The lines of the audit trail stay in place without their words.</p><p>A signed client is kept for ${kept} ${kept === 1 ? 'year' : 'years'} after the last work on it, any other for 1 year. Before that nothing is erased.</p><div class="form">${field('Type the client\'s name', input('name', '', 'required autocomplete="off" spellcheck="false"'), true)}${field('Reason', '<textarea name="reason" maxlength="500" required></textarea>', true, 'It stays in the audit trail, so write it without the client\'s name.')}</div>`, 'Erase for good', async f => {
        const v = await api('do/client_erase', { client: c.id, name: val(f, 'name'), reason: val(f, 'reason') });
        S.y = null; S.client = null; S.screen = 'H1';
        await refresh();
        const left = [v.folder, ...v.backups].filter(Boolean);
        shut();
        dialog('The client is erased', `${v.problem ? `<div class="msg warn">Traces can remain in free space of the database: ${esc(v.problem)}</div>` : ''}${left.length ? `<p>These still hold it, or may hold it. FinStruct does not delete them. Do it yourself, on S1 for the backups:</p><ul class="errs">${left.map(x => `<li style="overflow-wrap:anywhere">${esc(x)}</li>`).join('')}</ul>` : '<p>No backup in the present folder and no client folder holds it.</p>'}<p>Look also at files sent out or saved elsewhere, at backups in a folder used before, and at the firm rules on G1: a rule keeps words, and a word can be a name.</p>`, '', null, true);
      });
    },
    next: () => S.y.group?.is ? dialog(`Start ${fy(S.y.year_end + 1)} of the group`, `<ul class="errs"><li>The entities go over with their shares, their dates and the equity of the day they joined. This year's closing rates become last year's.</li><li>Then start the new year of each entity, here on C1 or from C4, read its trial balance and confirm its heads.</li><li>Give the new rates and results on C4 and add up the group. The group reads no trial balance of its own.</li></ul>${S.y.locked ? '' : '<div class="msg warn">This year is not signed yet. What changes here afterwards does not follow into the next year.</div>'}`, 'Start the year', async () => { const y = await api('do/year_next', { from: S.y.id }); S.state = await api('state'); await openYear(y.year, 'C4'); say('The next year of the group is open. Start the year of each entity, then add up the group'); }) : dialog(`Start ${fy(S.y.year_end + 1)}`, `<ul class="errs"><li>Every ledger goes over with its head and its cash flow class.</li><li>The final closing becomes last year's figure and the opening balance. Income and expense open at nil, and the result goes to the reserves.</li><li>Workings go over with their closing figures. Entries marked to be reversed wait as drafts.</li><li>Then import the new trial balance. A ledger it does not hold is listed.</li></ul>${S.y.locked ? '' : '<div class="msg warn">This year is not signed yet. What changes here afterwards does not follow into the next year.</div>'}`, 'Start the year', async () => { const y = await api('do/year_next', { from: S.y.id }); S.state = await api('state'); await openYear(y.year, 'C2'); say('The next year is open. Bring in its trial balance'); }),
    year() {
      const client = S.y?.client.id || S.client;
      dialog('Open another year', `<div class="form">${field('Financial year', select('year_end', yearList(), yearList()[1][0]).replace('<select', '<select data-change="yearShape"'))}${formatField(clientCat(), yearList()[1][0], 'DIV2')}${field('Show figures in', select('unit', UNITS, S.y?.unit || S.state.office.settings.unit))}</div><p class="nt">Heads that a person confirmed in another year are proposed again by the memory agent. Ind AS 118 categories a person chose are carried over with them.</p>`, 'Open year', async f => { const y = await api('do/year_new', { client, year_end: +val(f, 'year_end'), unit: val(f, 'unit'), format: val(f, 'format') }); S.state = await api('state'); await openYear(y.year, 'C2'); });
    },
  },
};
