'use strict';
/* Every file that can be given out, in one place. The program's window asks where to put each one. */
SCREENS.O1 = {
  title: 'Files', sub: 'Everything that can be saved, as Excel, Word or PDF. You choose the folder each time',
  draw() {
    const y = S.y, map = y.pack ? '' : 'Confirm the mapping first', set = S.set || 'both', need = (ok, t) => map || (ok ? '' : t);
    const list = [
      ['statements', 'Financial statements', 'Balance sheet, profit and loss, cash flow and notes. The Excel file is linked to the trial balance by formulas', 'xdp', map],
      ['tb', 'Working trial balance', 'The sixteen columns, with formulas and lists in Excel. It can be read back on C2', 'xdp', map],
      ['workings', 'Workings', 'Each working behind an entry, with its result', 'xdp', need(y.work?.list.length, 'No working is open on W2')],
      ['entries', 'Entries to pass in the client\'s books', 'The posted entries for the client\'s accountant, and the differences left unadjusted', 'xdp', need(y.entries.some(e => (e.status === 'posted' && ['books', 'reverse'].includes(e.kind)) || e.status === 'waived'), 'No entry for the client\'s books')],
      ...(y.branches?.list.length ? [['branches', 'Branch statements', 'Each branch in its own column, what is taken out, and the total', 'xdp', map]] : []),
      ...(y.group?.is ? [['group', 'Consolidation worksheet', 'Entities, rates, what is taken out and the entries, added up by formulas', 'x', map], ['aoc1', 'Form AOC-1', 'Salient features of subsidiaries, associates and joint ventures', 'xdp', map]] : []),
      ['policies', 'Accounting policies', 'With who worded and who accepted each one', 'dp', need(y.policies?.some(p => p.status !== 'new'), 'No policy is worded yet')],
      ['ratios', 'Ratios', 'Schedule III, and the ones the office defined', 'xdp', map],
      ['provisions', 'Provisions quoted', 'Working paper of the library entries quoted beside the notes', 'dp', need(y.study?.quotes?.length, 'Nothing is quoted yet')],
      ['auditor', 'Auditor\'s report', 'With the CARO and controls annexures where they apply', 'dp', map],
      ...(isCompany() && !y.group?.is ? [['board', 'Board\'s report', '', 'dp', map], ['notice', 'AGM notice', '', 'dp', map]] : []),
    ];
    const one = (id, f, t, off) => `<button class="btn" data-act="file" data-arg="${id}/${f}"${off ? ' disabled' : ''}>${t}</button>`;
    const rows = list.map(([id, t, about, forms, off]) => `<tr><td><b>${t}</b>${about || off ? `<br><span class="nay">${off || about}</span>` : ''}</td><td class="num files">${forms.includes('x') ? one(id, 'xlsx', 'Excel', off) : ''} ${forms.includes('d') ? `${one(id, 'docx', 'Word', off)} ${one(id, 'pdf', 'PDF', off)}` : ''}</td></tr>`);
    return {
      cmd: btn('Save the full set', 'all', { main: true, off: map }) + `<span class="why">Figures in Word and PDF</span>${seg('set', [['both', 'Rounded and full rupees'], ['rounded', 'Rounded'], ['rupees', 'Full rupees']], set).replaceAll('type="radio"', 'type="radio" data-change="set"')}`,
      body: gridWrap('Files', table([['File'], ['Save as', 260, 'num']], rows), `${y.folder ? `Offered folder: <b>${esc(y.folder)}</b>` : 'Files go to your downloads'}. Named like <b>${esc(y.client.name)}_FS_FY${y.year_end - 1}-${String(y.year_end).slice(2)}_V1</b>, and you can change it. The version goes up when the content changes. Saved files are not encrypted. ${y.locked ? '' : 'Until the year is signed, each one is marked DRAFT'}`, 'wrap'),
    };
  },
  on: {
    all: () => {
      const y = S.y, last = S.forms || ['xlsx', 'pdf'];
      dialog('Save the full set', `<p>Every file on this page that applies goes into the client's folder, in one go. Nothing already there is overwritten.</p><div class="src">${esc(y.folder)}</div><p>${[['xlsx', 'Excel'], ['docx', 'Word'], ['pdf', 'PDF']].map(([k, t]) => `<label class="tickline"><input type="checkbox" name="${k}"${last.includes(k) ? ' checked' : ''}> ${t}</label>`).join('')}</p><p class="nt">Reports, policies and provisions come as Word and PDF only. ${y.locked ? '' : 'The year is not signed, so each page is marked DRAFT.'}</p>`, 'Save them', async f => {
        const forms = S.forms = ['xlsx', 'docx', 'pdf'].filter(k => val(f, k));
        const v = await api('full_set/' + y.id, { forms, set: S.set || 'both' });
        shut();
        dialog(`${v.saved.length} files saved`, `<div class="src">${esc(v.folder)}</div><ul class="errs">${v.saved.map(t => `<li>${esc(t)}</li>`).join('')}</ul>${v.left.length ? `<h3 class="eh">Left out</h3><ul class="errs">${v.left.map(([t, w]) => `<li><b>${esc(t)}</b>: ${esc(w)}</li>`).join('')}</ul>` : ''}${v.not_encrypted ? `<div class="msg warn">Windows could not encrypt ${v.not_encrypted} of them. Keep the folder on an encrypted drive.</div>` : ''}`);
      });
    },
    set: (_, el) => { S.set = el.value; }, file: arg => { const [what, form] = arg.split('/'); return save(what, form); },
  },
};
