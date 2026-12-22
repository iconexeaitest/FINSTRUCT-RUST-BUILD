'use strict';
const ENT = [['COMPANY', 'Company'], ['SECTION8', 'Section 8 company'], ['LLP', 'LLP'], ['PARTNERSHIP', 'Partnership'], ['TRUST', 'Trust'], ['NPO', 'Non-profit'], ['AOP_BOI', 'AOP or BOI'], ['PROPRIETORSHIP', 'Individual or proprietorship']];
const UNITS = [['rupee', 'Rupees'], ['hundred', '₹ hundred'], ['thousand', '₹ thousand'], ['lakh', '₹ lakh'], ['million', '₹ million'], ['crore', '₹ crore']];
const yearList = () => { const now = new Date(), e = now.getFullYear() + (now.getMonth() > 2 ? 1 : 0); return [e + 1, e, e - 1, e - 2, e - 3].map(x => [x, `${fy(x)}, year ended 31-03-${x}`]); };
/* The formats open for a year. The server checks the same list. */
const FORMATS = (division, end) => division === 'I' ? [['DIV1', 'Schedule III Division I (not in this version)']]
  : +end >= 2028 ? [['IA118', 'Ind AS 118, revised format']]
  : +end === 2027 ? [['DIV2', 'Schedule III Division II'], ['IA118', 'Division II, with Ind AS 118 comparatives']] : [['DIV2', 'Schedule III Division II']];
const FORMAT_WHY = (division, end) => division === 'I' ? 'This version cannot prepare Division I statements yet. The client is saved without a year.'
  : +end >= 2028 ? 'An Ind AS company uses this format from FY 2027-28. FY 2026-27 is shown beside it in the same format, with a reconciliation to Division II. It is a draft and cannot be signed yet.'
  : +end === 2027 ? 'FY 2026-27 is signed under Division II. Choose the comparatives to prepare it in the new format as well, ready for FY 2027-28.' : 'Division II applies to this year. A preview of Ind AS 118 is on F2.';
const formatField = (division, end, now, off) => `<div data-format>${field('Format of the statements', select('format', FORMATS(division, end), now, off || FORMATS(division, end).length === 1), false, FORMAT_WHY(division, end))}</div>`;
SCREENS.C1 = {
  title: 'Client master', sub: 'Facts about the client that decide which statements and formats apply',
  draw() {
    const c = S.y?.client || S.state.clients.find(x => x.id === S.client) || { name: '', cin: '', entity: 'COMPANY', division: 'II', lending: false }, isNew = !c.id;
    const off = !preparer() ? 'Only the preparer can change this' : S.y?.locked ? 'The year is locked' : '';
    const company = ['COMPANY', 'SECTION8'].includes(c.entity), years = S.state.years.filter(y => y.client === c.id);
    const pickOne = (n, list, v) => `<select name="${n}" ${off ? 'disabled' : ''} data-change="shape">${list.map(([k, t]) => `<option value="${k}"${k === String(v) ? ' selected' : ''}>${t}</option>`).join('')}</select>`;
    const ro = off ? 'readonly' : '', last = S.state.years.length ? null : yearList()[2][0];
    const body = `<form class="pagebody" id="client"><section class="sec"><div><h2>Client</h2><p class="lead">The name is printed on every statement.</p></div><div class="form">${field('Name', input('name', c.name, ro + ' maxlength="200"'), true)}${field('CIN or registration number', input('cin', c.cin, ro + ' maxlength="21"'))}</div></section>
<section class="sec"><div><h2>Which statements apply</h2><p class="lead">A person sets these. No agent can change them.</p></div><div class="form">${field('Entity type', pickOne('entity', ENT, c.entity))}
<div data-company${company ? '' : ' hidden'}>${field('Framework', pickOne('division', [['II', 'Ind AS · Schedule III Division II'], ['I', 'Accounting Standards · Division I']], c.division || 'II'))}</div>
<div data-company${company ? '' : ' hidden'}>${field('Main business is lending or investing', pickOne('lending', [['false', 'No'], ['true', 'Yes']], c.lending), false, 'If yes, the Ind AS 118 format is not offered: its categories work differently.')}</div>
${S.state.office.settings.ai.mode === 'off' ? '' : field('Outside AI suggestions for this client', pickOne('ai', [['false', 'Off'], ['true', 'On, names masked']], !!c.ai), false, 'Only ledgers the built-in agents could not settle, without names or amounts.')}
<p class="never" data-note>${company && (c.division || 'II') === 'II' ? 'A company gets a cash flow statement. Receipts and Payments is not offered.' : 'You can keep this client\'s details here. Statements for this type come in the beta release.'}</p></div></section>
<section class="sec" data-company${company ? '' : ' hidden'}><div><h2>Checks for this client</h2><p class="lead">The client's choice comes before the office's.</p></div><div class="form">${field('Blank placeholders when signing', pickOne('blanks', [['', 'Use the office setting'], ['stop', 'Stop signing'], ['warn', 'Warn only']], c.blanks || ''), false, `In force: ${(c.blanks || S.state.office.settings.blanks) === 'warn' ? 'warn only. The reviewer signs with a reason' : 'signing stops until each is filled or marked not applicable'}.`)}</div></section>
${isNew ? `<section class="sec" data-first${company ? '' : ' hidden'}><div><h2>First year</h2><p class="lead">The year decides which formats you can choose.</p></div><div class="form">${field('Financial year', select('year_end', yearList(), last ?? yearList()[2][0]).replace('<select', '<select data-change="shape"'))}${formatField(c.division || 'II', last ?? yearList()[2][0], 'DIV2')}${field('Show figures in', select('unit', UNITS, S.state.office.settings.unit))}</div></section>` : ''}
${S.y ? `<section class="sec"><div><h2>This year</h2><p class="lead">${fy(S.y.year_end)}, ended 31-03-${S.y.year_end}.</p></div><div class="form">${field('Show figures in', off ? input('u', UNITS.find(u => u[0] === S.y.unit)[1], 'readonly') : select('unit', UNITS, S.y.unit), false, 'Schedule III allows crore from a total income of ₹100 crore, and hundreds or thousands only below it.')}${formatField('II', S.y.year_end, S.y.format, off)}</div></section>` : ''}
${years.length ? `<section class="sec"><div><h2>Years</h2><p class="lead">Open one to work on it.</p></div><div>${table([['Year', 160], ['Stage', 160], ['What is next']], years.map(y => `<tr data-row="${y.id}" class="${y.id === S.y?.id ? 'sel' : ''}"><td>${fy(y.year_end)}</td><td>${dot(STAGE[y.stage][1])} ${STAGE[y.stage][0]}</td><td>${esc(y.next)}</td></tr>`))}</div></section>` : ''}</form>`;
    return { body, tabs: [], cmd: btn(isNew ? 'Add client' : 'Save changes', 'save', { main: true, off }) + (!isNew && c.category === 'INDAS' && preparer() ? btn('Open another year', 'year') : '') + (off ? '' : why('Every change is logged with the person and the time')) };
  },
  open: id => openYear(+id),
  on: {
    shape() {
      const f = $('#client'), co = ['COMPANY', 'SECTION8'].includes(val(f, 'entity')), ind = co && val(f, 'division') === 'II';
      $$('[data-company]', f).forEach(x => { x.hidden = !co; });
      const first = $('[data-first]', f);
      if (first) {
        first.hidden = !co;
        $('[data-format]', first).outerHTML = formatField(val(f, 'division'), val(f, 'year_end'), val(f, 'format'));
      }
      $('[data-note]', f).textContent = ind ? 'A company gets a cash flow statement. Receipts and Payments is not offered.' : 'You can keep this client\'s details here. Statements for this type come in the beta release.';
    },
    yearShape(id, el) { const f = el.closest('form, .form'); $('[data-format]', f).outerHTML = formatField('II', el.value, val(f, 'format')); },
    async save() {
      const f = $('#client'), co = ['COMPANY', 'SECTION8'].includes(val(f, 'entity')), id = S.y?.client.id || S.client || null, unit = val(f, 'unit');
      const v = await api('do/client_save', { id, name: val(f, 'name'), cin: val(f, 'cin'), entity: val(f, 'entity'), division: co ? val(f, 'division') : '', blanks: val(f, 'blanks'), lending: co && val(f, 'lending') === 'true', ai: f.elements.ai ? val(f, 'ai') === 'true' : !!S.y?.client.ai });
      S.client = v.client;
      if (!id && co && val(f, 'division') === 'II') {
        const y = await api('do/year_new', { client: v.client, year_end: +val(f, 'year_end'), unit, format: val(f, 'format') });
        S.state = await api('state');
        await openYear(y.year, 'C2');
        return say('Client added. Now bring in the trial balance');
      }
      if (S.y && unit && unit !== S.y.unit) await api('do/unit', { year: S.y.id, unit });
      if (S.y && val(f, 'format') && val(f, 'format') !== S.y.format) await api('do/format', { year: S.y.id, format: val(f, 'format') });
      await refresh();
      say(id ? 'Saved' : 'Client added');
    },
    year() {
      const client = S.y?.client.id || S.client;
      dialog('Open another year', `<div class="form">${field('Financial year', select('year_end', yearList(), yearList()[1][0]).replace('<select', '<select data-change="yearShape"'))}${formatField('II', yearList()[1][0], 'DIV2')}${field('Show figures in', select('unit', UNITS, S.y?.unit || S.state.office.settings.unit))}</div><p class="nt">Heads that a person confirmed in another year are proposed again by the memory agent. Ind AS 118 categories a person chose are carried over with them.</p>`, 'Open year', async f => { const y = await api('do/year_new', { client, year_end: +val(f, 'year_end'), unit: val(f, 'unit'), format: val(f, 'format') }); S.state = await api('state'); await openYear(y.year, 'C2'); });
    },
  },
};
