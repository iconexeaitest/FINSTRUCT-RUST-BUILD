'use strict';
const yearCols = () => { const e = S.y.year_end; return [`${e - 1}-${String(e % 100).padStart(2, '0')}`, `${e - 2}-${String((e - 1) % 100).padStart(2, '0')}`]; };
SCREENS.F2 = {
  get title() { return S.y && ['aop', 'npo'].includes(S.y.kind) ? 'Income and expenditure' : 'Profit and loss'; },
  get sub() { return S.y.kind === 'div2' ? 'Schedule III Division II and Ind AS 118, both from the same trial balance' : `${S.y.format_name}. Built from the trial balance and read only`; },
  draw() {
    const y = S.y, c = closed();
    if (c) return { body: c };
    if (y.kind !== 'div2') return { cmd: exportCmd() + why('To change a figure, post an entry on M2'), body: statement([y.pack.pl], SCREENS.F2.title, `${y.result_title}, year ended 31 March ${y.year_end}`, { parts: true, dates: yearCols(), under: y.kind === 'div1' ? epsRows(y.pack.eps) : '' }) };
    const asks = y.ledgers.filter(l => l.category_ask), pl = y.ledgers.filter(l => l.category);
    const applies = y.new_format_applies, asked = y.format === 'IA118';
    const name118 = applies ? 'Ind AS 118' : asked ? 'Ind AS 118 comparatives' : 'Ind AS 118 preview', mark = applies ? 'DRAFT, NOT FOR ISSUE' : asked ? 'FOR FY 2027-28 COMPARATIVES' : 'PREVIEW, NOT FOR ISSUE';
    const both = [{ id: 'now', t: applies ? 'Division II, for comparison' : 'Current format' }, { id: 'new', t: name118 }];
    const tabs = [...(asked ? both.reverse() : both), { id: 'recon', t: 'Reconciliation' }, { id: 'moves', t: 'Category by ledger', n: pl.length, hot: asks.length > 0 }], tab = tabOf(tabs), dates = yearCols();
    if (tab !== 'now' && y.client.lending) return { tabs, tab, body: empty('Ind AS 118 is not prepared for this client', 'The main business is lending or investing. Ind AS 118 gives such companies different categories, which this version does not prepare.') };
    if (tab === 'new') {
      const warn = `${asks.length ? `<div class="msg warn">${asks.length} ${asks.length === 1 ? 'ledger needs' : 'ledgers need'} a fact before this format is complete: ${asks.map(l => esc(l.name)).join(', ')}. Shown under operating until then.</div>` : ''}`;
      const moved = y.pack.moved.length ? `<h3 class="eh">Lines that move</h3><table class="legs">${y.pack.moved.map(m => `<tr><td>${esc(m.ledger)}<br><small class="nay">${esc(m.why)}</small></td><td>${esc(m.from)} to ${CAT[m.to].toLowerCase()}</td><td class="num">${fig(m.amount)}</td></tr>`).join('')}</table>` : '';
      return { tabs, tab, cmd: exportCmd() + why(applies ? 'Ind AS 118 applies to this year. This is a draft and cannot be signed yet' : 'Ind AS 118 applies from 1 April 2027. The year is signed under Division II'), body: statement([y.pack.pl118], name118, `Statement of profit or loss, year ended 31 March ${y.year_end}`, { parts: true, dates, mark, after: warn + moved }) };
    }
    if (tab === 'recon') return { tabs, tab, cmd: exportCmd() + why('Each heading of Division II, split by where Ind AS 118 puts it, for both years'), body: statement([y.pack.recon], 'Reconciliation', `Division II reconciled with Ind AS 118, years ended 31 March ${y.year_end} and ${y.year_end - 1}`, { dates, mark }) };
    if (tab === 'moves') {
      const off = noEdit(), sel = l => off ? CAT[l.category] : `<select data-change="category" data-arg="${l.id}" aria-label="Category">${l.category_ask ? '<option selected disabled>Choose</option>' : ''}${Object.entries(CAT).map(([k, t]) => `<option value="${k}"${!l.category_ask && k === l.category ? ' selected' : ''}>${t}</option>`).join('')}</select>`;
      return { tabs, tab, cmd: why('A person can change a category. The current format does not change'), body: gridWrap('Category by ledger', table([['Ledger', 300], ['Amount ₹', 160, 'num'], ['Category', 150], ['Why']], [...asks, ...pl.filter(l => !l.category_ask)].map(l => `<tr><td>${esc(l.name)}</td><td class="num">${side(l.cy)}</td><td>${sel(l)}</td><td>${l.category_ask ? `<span class="susp">${esc(l.category_ask)}</span>` : l.category_chosen ? 'Chosen by a person' : esc(l.category_why)}</td></tr>`)), '', 'wrap') };
    }
    return { tabs, tab, cmd: exportCmd() + why('To change a figure, post an entry on M2'), body: statement([y.pack.pl, { head: 'Other comprehensive income', lines: y.pack.oci.lines }], 'Profit and loss', `Statement of profit and loss, year ended 31 March ${y.year_end}`, { parts: true, dates, under: epsRows(y.pack.eps) }) };
  },
  on: { category: (id, el) => act('category', { id: +id, category: el.value }, 'Category saved') },
};
/* In the same table, so that each figure stands under its year. */
function epsRows(e) {
  const r = v => v === null ? '<td class="ask">Asked for</td>' : `<td class="num">${v < 0 ? '(' + paise(v) + ')' : paise(v)}</td>`;
  return `<tr class="gh"><td colspan="4">Earnings per equity share (₹)</td></tr><tr><td>Basic</td><td class="num nn"></td>${r(e.basic[0])}${r(e.basic[1])}</tr><tr><td>Diluted</td><td class="num nn"></td>${r(e.diluted[0])}${r(e.diluted[1])}</tr>`;
}
