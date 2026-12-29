'use strict';
const CATS = [['INDAS', 'Corporate, Ind AS'], ['AS', 'Corporate, non-Ind AS'], ['LLP', 'LLPs'], ['FIRM', 'Firms'], ['TRUST', 'Trusts'], ['AOP', 'AOPs'], ['IND', 'Individuals']];
const STAGE = { none: ['Not started', 'r'], tb: ['Trial balance', 'r'], mapping: ['Mapping', 'r'], notes: ['Notes', 'r'], review: ['Review', 'o'], locked: ['Locked', 'g'] };
/* The way in for an office that has no client of its own yet. Each step shows whether it is done, and has one button. */
function firstSteps(latest) {
  const { clients, office } = S.state, many = clients.length > 1, sample = clients.find(c => c.category === 'INDAS') || clients[0], y = sample && latest(sample), signer = office.settings.look.signer;
  const steps = [
    [!!sample, many ? 'Try it with the sample clients' : 'Try it with the sample company', many ? `${clients.length} sample clients are in the list below, one of each kind. Their trial balances are in place, with invented figures. Confirm the heads and see the statements.` : 'Synthetic figures, no typing. Its trial balance is in place. You confirm the heads of its ledgers, and see the statements.', sample ? (y ? btn(many ? 'Go on with the first company' : 'Go on: ' + y.next, 'open_year', { arg: y.id }) : '') : preparer() ? btn('Open the sample company', 'sample') : why('The preparer opens it')],
    [!!signer, 'Say who signs', 'The name, membership number and firm that are printed below the statements.', btn(signer ? 'Look at it' : 'Enter it on S1', 'signer')],
    [false, 'Add your first client', 'A name, the kind of client and the year. Then choose its trial balance: Excel, CSV, Tally or Zoho Books.', preparer() ? btn('New client', 'new') : why('The preparer adds clients')],
  ];
  return `<section class="steps1"><h3 class="eh">First steps</h3><ol>${steps.map(([done, t, about, b]) => `<li class="${done ? 'done' : ''}"><span class="t">${done ? '✓' : ''}</span><div><b>${t}</b><p>${about}</p></div><div>${b}</div></li>`).join('')}</ol><p class="nt">After that this page shows every client with its next step. A click on a client opens the screen where that step is done.</p></section>`;
}
SCREENS.H1 = {
  title: 'Home', sub: 'Where every client stands, and what is waiting for a person',
  draw() {
    const { clients, years } = S.state, tabs = [{ id: 'all', t: 'All', n: clients.length }, ...CATS.map(([id, t]) => ({ id, t, n: clients.filter(c => c.category === id).length }))], tab = tabOf(tabs);
    const latest = c => years.find(y => y.client === c.id);
    const n = v => `<td class="num">${v || '–'}</td>`;
    const cats = CATS.map(([id, t]) => {
      const at = clients.filter(c => c.category === id).map(c => latest(c)?.stage || 'none'), k = at.length;
      const counts = [['none'], ['tb', 'mapping', 'notes'], ['review'], ['locked']].map(l => at.filter(s => l.includes(s)).length), waiting = k - counts[3];
      return `<tr data-act="cat" data-arg="${id}" class="${id === tab ? 'sel' : ''}"><td>${t}</td><td class="num">${k || '–'}</td>${counts.map(n).join('')}<td class="num${waiting ? ' hotn' : ''}">${waiting || '–'}</td></tr>`;
    });
    const shown = clients.filter(c => tab === 'all' ? latest(c)?.stage !== 'locked' : c.category === tab).slice(0, tab === 'all' ? 8 : 500);
    const row = c => {
      const y = latest(c), st = STAGE[y?.stage || 'none'];
      return `<tr data-row="${c.id}"><td><b>${esc(c.name)}</b></td><td class="fo">${CATS.find(x => x[0] === c.category)[1]}</td><td>${y ? fy(y.year_end) : '–'}</td><td>${dot(st[1])} ${st[0]}</td><td>${esc(y ? y.next : 'Open a year')}</td><td class="fo">${y && y.with !== 'nobody' ? (y.with === 'preparer' ? 'Preparer' : 'Reviewer') : '–'}</td><td class="fo mono">${esc((y || c).changed.slice(0, 10))}</td></tr>`;
    };
    const cols = [['Client'], ['Category', 180, '', true], ['Year', 100], ['Stage', 160], ['What is next', 280], ['With', 100, '', true], ['Last work', 100, '', true]];
    const list = rows => table(cols, rows).replace('<table', '<table class="hm"');
    const by = `<section class="fp" data-full="Clients by category">${fullBtn}<h3 class="eh">Clients by category</h3><table style="width:100%" class="hm"><colgroup><col>${'<col style="width:112px">'.repeat(6)}</colgroup><thead><tr><th>Category</th>${['Clients', 'Not started', 'In progress', 'In review', 'Locked', 'Waiting'].map(h => `<th class="num">${h}</th>`).join('')}</tr></thead><tbody>${cats.join('')}</tbody></table></section>`;
    const waiting = `<section class="fp" data-full="${tab === 'all' ? 'All clients' : esc(tabs.find(t => t.id === tab).t)}">${fullBtn}<h3 class="eh">${tab === 'all' ? 'Waiting for a person' : esc(tabs.find(t => t.id === tab).t)}</h3><div class="nofull">${list(shown.map(row))}</div><div class="onlyfull">${list(clients.filter(c => tab === 'all' || c.category === tab).map(row))}</div></section>`;
    const first = clients.every(c => c.sample);
    // Beside the first steps the clients come first, so that a sample can be opened without scrolling far.
    const body = clients.length ? `<div class="hw">${first ? waiting + by : by + '\n' + waiting}</div>` : '';
    const start = first ? firstSteps(latest) : '';
    const near = S.state.office.backup_beside ? must('Backups are on the same drive as the data. Choose another drive on S1, Office and security') : '';
    return { tabs, tab, body: start ? `<div class="home">${start}${body}</div>` : body, cmd: (preparer() ? btn('New client', 'new', { main: true }) + more(btn(S.state.practice ? 'Bring back the sample clients' : 'Open the sample company', 'sample')) : why('The preparer adds clients. Open a client to review it')) + near };
  },
  open(id) {
    const c = S.state.clients.find(x => x.id === +id), y = S.state.years.find(x => x.client === c.id);
    if (y) return openYear(y.id, y.screen);
    S.client = c.id; S.y = null; go('C1');
  },
  on: {
    cat(id) { S.tab.H1 = id; draw(); },
    async sample() { const v = await api('do/sample', {}); S.state = await api('state'); const y = S.state.years.find(y => y.id === v.year); await openYear(y.id, y.screen); say(`The trial balance is in place, ${S.y.ledgers.length} ledgers`); },
    open_year: id => { const y = S.state.years.find(y => y.id === +id); return openYear(y.id, y.screen); },
    signer() { S.tab.S1 = 'office'; go('S1'); $('[name=signer]')?.focus(); },
    new() { S.client = null; S.y = null; go('C1'); },
  },
};
