'use strict';
const ENT = [['COMPANY', 'Company'], ['SECTION8', 'Section 8 company'], ['LLP', 'LLP'], ['PARTNERSHIP', 'Partnership'], ['TRUST', 'Trust'], ['NPO', 'Non-profit'], ['AOP_BOI', 'AOP or BOI'], ['PROPRIETORSHIP', 'Individual or proprietorship']];
const UNITS = [['rupee', 'Rupees'], ['thousand', '₹ thousand'], ['lakh', '₹ lakh'], ['crore', '₹ crore']];
const yearList = () => { const now = new Date(), e = now.getFullYear() + (now.getMonth() > 2 ? 1 : 0); return [e + 1, e, e - 1, e - 2, e - 3].map(x => [x, `${fy(x)}, year ended 31-03-${x}`]); };
SCREENS.C1 = {
  title: 'Client master', sub: 'Facts about the client that decide which statements and formats apply',
  draw() {
    const c = S.y?.client || S.state.clients.find(x => x.id === S.client) || { name: '', cin: '', entity: 'COMPANY', division: 'II', lending: false }, isNew = !c.id;
    const off = !preparer() ? 'Only the preparer can change this' : S.y?.locked ? 'The year is locked' : '';
    const company = ['COMPANY', 'SECTION8'].includes(c.entity), years = S.state.years.filter(y => y.client === c.id);
    const seg = (n, list, v) => `<select name="${n}" ${off ? 'disabled' : ''} data-change="shape">${list.map(([k, t]) => `<option value="${k}"${k === String(v) ? ' selected' : ''}>${t}</option>`).join('')}</select>`;
    const ro = off ? 'readonly' : '', last = S.state.years.length ? null : yearList()[2][0];
    const body = `<form class="pagebody" id="client"><section class="sec"><div><h2>Client</h2><p class="lead">The name is printed on every statement.</p></div><div class="form">${field('Name', input('name', c.name, ro + ' maxlength="200"'), true)}${field('CIN or registration number', input('cin', c.cin, ro + ' maxlength="21"'))}</div></section>
<section class="sec"><div><h2>Which statements apply</h2><p class="lead">A person sets these. No agent can change them.</p></div><div class="form">${field('Entity type', seg('entity', ENT, c.entity))}
<div data-company${company ? '' : ' hidden'}>${field('Framework', seg('division', [['II', 'Ind AS · Schedule III Division II'], ['I', 'Accounting Standards · Division I']], c.division || 'II'))}</div>
<div data-company${company ? '' : ' hidden'}>${field('Main business is lending or investing', seg('lending', [['false', 'No'], ['true', 'Yes']], c.lending), false, 'If yes, the Ind AS 118 preview is not offered: its categories work differently.')}</div>
<p class="never" data-note>${company && (c.division || 'II') === 'II' ? 'A company gets a cash flow statement. Receipts and Payments is not offered.' : 'You can keep this client\'s details here. Statements for this type come in the beta release.'}</p></div></section>
${isNew ? `<section class="sec" data-first${company ? '' : ' hidden'}><div><h2>First year</h2><p class="lead">Opened for an Ind AS company.</p></div><div class="form">${field('Financial year', select('year_end', yearList(), last ?? yearList()[2][0]))}${field('Show figures in', select('unit', UNITS, 'lakh'))}</div></section>` : ''}
${S.y ? `<section class="sec"><div><h2>This year</h2><p class="lead">${fy(S.y.year_end)}, ended 31-03-${S.y.year_end}.</p></div><div class="form">${field('Show figures in', off ? input('u', UNITS.find(u => u[0] === S.y.unit)[1], 'readonly') : select('unit', UNITS, S.y.unit), false, 'Schedule III allows crore only from a total income of ₹100 crore.')}</div></section>` : ''}
${years.length ? `<section class="sec"><div><h2>Years</h2><p class="lead">Open one to work on it.</p></div><div>${table([['Year', 160], ['Stage', 160], ['What is next']], years.map(y => `<tr data-row="${y.id}" class="${y.id === S.y?.id ? 'sel' : ''}"><td>${fy(y.year_end)}</td><td>${dot(STAGE[y.stage][1])} ${STAGE[y.stage][0]}</td><td>${esc(y.next)}</td></tr>`))}</div></section>` : ''}</form>`;
    return { body, tabs: [], cmd: btn(isNew ? 'Add client' : 'Save changes', 'save', { main: true, off }) + (!isNew && c.category === 'INDAS' && preparer() ? btn('Open another year', 'year') : '') + (off ? '' : why('Every change is logged with the person and the time')) };
  },
  open: id => openYear(+id),
  on: {
    shape() {
      const f = $('#client'), co = ['COMPANY', 'SECTION8'].includes(val(f, 'entity')), ind = co && val(f, 'division') === 'II';
      $$('[data-company]', f).forEach(x => { x.hidden = !co; });
      const first = $('[data-first]', f); if (first) first.hidden = !ind;
      $('[data-note]', f).textContent = ind ? 'A company gets a cash flow statement. Receipts and Payments is not offered.' : 'You can keep this client\'s details here. Statements for this type come in the beta release.';
    },
    async save() {
      const f = $('#client'), co = ['COMPANY', 'SECTION8'].includes(val(f, 'entity')), id = S.y?.client.id || S.client || null, unit = val(f, 'unit');
      const v = await api('do/client_save', { id, name: val(f, 'name'), cin: val(f, 'cin'), entity: val(f, 'entity'), division: co ? val(f, 'division') : '', lending: co && val(f, 'lending') === 'true' });
      S.client = v.client;
      if (!id && co && val(f, 'division') === 'II') {
        const y = await api('do/year_new', { client: v.client, year_end: +val(f, 'year_end'), unit });
        S.state = await api('state');
        await openYear(y.year, 'C2');
        return say('Client added. Now bring in the trial balance');
      }
      if (S.y && unit && unit !== S.y.unit) await api('do/unit', { year: S.y.id, unit });
      await refresh();
      say(id ? 'Saved' : 'Client added');
    },
    year() {
      const client = S.y?.client.id || S.client;
      dialog('Open another year', `<div class="form">${field('Financial year', select('year_end', yearList(), yearList()[1][0]))}${field('Show figures in', select('unit', UNITS, S.y?.unit || 'lakh'))}</div><p class="nt">Heads that a person confirmed in another year are proposed again by the memory agent.</p>`, 'Open year', async f => { const y = await api('do/year_new', { client, year_end: +val(f, 'year_end'), unit: val(f, 'unit') }); S.state = await api('state'); await openYear(y.year, 'C2'); });
    },
  },
};
