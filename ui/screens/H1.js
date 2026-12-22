'use strict';
const CATS = [['INDAS', 'Corporate, Ind AS'], ['AS', 'Corporate, non-Ind AS'], ['LLP', 'LLPs'], ['FIRM', 'Firms'], ['TRUST', 'Trusts'], ['AOP', 'AOPs'], ['IND', 'Individuals']];
const STAGE = { none: ['Not started', 'r'], tb: ['Trial balance', 'r'], mapping: ['Mapping', 'r'], notes: ['Notes', 'r'], review: ['Review', 'o'], locked: ['Locked', 'g'] };
SCREENS.H1 = {
  title: 'Home', sub: 'Where every client stands, and what is waiting for a person',
  draw() {
    const { clients, years } = S.state, tabs = [{ id: 'all', t: 'All', n: clients.length }, ...CATS.map(([id, t]) => ({ id, t, n: clients.filter(c => c.category === id).length }))], tab = tabOf(tabs);
    const latest = c => years.find(y => y.client === c.id);
    const ind = clients.filter(c => c.category === 'INDAS').map(c => latest(c)?.stage || 'none');
    const counts = [ind.filter(s => s === 'none').length, ind.filter(s => ['tb', 'mapping', 'notes'].includes(s)).length, ind.filter(s => s === 'review').length, ind.filter(s => s === 'locked').length];
    const n = v => `<td class="num">${v || '–'}</td>`, waiting = ind.length - counts[3];
    const cats = CATS.map(([id, t]) => {
      const k = clients.filter(c => c.category === id).length;
      return `<tr data-act="cat" data-arg="${id}" class="${id === tab ? 'sel' : ''}"><td>${t}</td><td class="num">${k || '–'}</td>${id === 'INDAS' ? counts.map(n).join('') + `<td class="num${waiting ? ' hotn' : ''}">${waiting || '–'}</td>` : '<td colspan="5" class="nay">Client details only for now</td>'}</tr>`;
    });
    const shown = clients.filter(c => tab === 'all' ? c.category === 'INDAS' && latest(c)?.stage !== 'locked' : c.category === tab).slice(0, tab === 'all' ? 8 : 500);
    const row = c => {
      const y = latest(c), st = c.category === 'INDAS' ? STAGE[y?.stage || 'none'] : null;
      return `<tr data-row="${c.id}"><td><b>${esc(c.name)}</b></td><td class="fo">${CATS.find(x => x[0] === c.category)[1]}</td><td>${y ? fy(y.year_end) : '–'}</td><td>${st ? dot(st[1]) + ' ' + st[0] : '<span class="nay">Client details only</span>'}</td><td>${st ? esc(y ? y.next : 'Open a year') : ''}</td><td class="fo">${y && y.with !== 'nobody' ? (y.with === 'preparer' ? 'Preparer' : 'Reviewer') : '–'}</td><td class="fo mono">${esc((y || c).changed.slice(0, 10))}</td></tr>`;
    };
    const cols = [['Client'], ['Category', 180, '', true], ['Year', 100], ['Stage', 160], ['What is next', 280], ['With', 100, '', true], ['Last work', 100, '', true]];
    const list = rows => table(cols, rows).replace('<table', '<table class="hm"');
    const body = clients.length ? `<div class="hw"><section class="fp" data-full="Clients by category">${fullBtn}<h3 class="eh">Clients by category</h3><table style="width:100%" class="hm"><colgroup><col>${'<col style="width:112px">'.repeat(6)}</colgroup><thead><tr><th>Category</th>${['Clients', 'Not started', 'In progress', 'In review', 'Locked', 'Waiting'].map(h => `<th class="num">${h}</th>`).join('')}</tr></thead><tbody>${cats.join('')}</tbody></table></section>
<section class="fp" data-full="${tab === 'all' ? 'All clients' : esc(tabs.find(t => t.id === tab).t)}">${fullBtn}<h3 class="eh">${tab === 'all' ? 'Waiting for a person' : esc(tabs.find(t => t.id === tab).t)}</h3><div class="nofull">${list(shown.map(row))}</div><div class="onlyfull">${list(clients.filter(c => tab === 'all' || c.category === tab).map(row))}</div></section></div>`
      : empty('No clients yet', 'Add a client, or open the sample company to see a full year with synthetic figures.', preparer() ? btn('Open the sample company', 'sample') : '');
    return { tabs, tab, body, cmd: preparer() ? btn('New client', 'new', { main: true }) + more(btn('Open the sample company', 'sample')) : why('The preparer adds clients. Open a client to review it') };
  },
  open(id) {
    const c = S.state.clients.find(x => x.id === +id), y = S.state.years.find(x => x.client === c.id);
    if (y) return openYear(y.id, y.screen);
    S.client = c.id; S.y = null; go('C1');
  },
  on: {
    cat(id) { S.tab.H1 = id; draw(); },
    async sample() { const v = await api('do/sample', {}); S.state = await api('state'); await openYear(v.year, 'C2'); },
    new() { S.client = null; S.y = null; go('C1'); },
  },
};
