'use strict';
SCREENS.F4 = {
  title: 'Changes in equity', sub: 'Equity share capital and each reserve, from opening to closing',
  draw() {
    const c = closed();
    if (c) return { body: c };
    const parts = equityParts(), wide = parts.filter(p => !p.share).length > 5;
    const tabs = [...(wide ? [] : [{ id: 'grid', t: 'As in Schedule III' }]), { id: 'down', t: 'Reserve by reserve' }], tab = tabOf(tabs), sub = `Statement of changes in equity, year ended 31 March ${S.y.year_end}`;
    return { tabs, tab, cmd: exportCmd() + (noEdit() ? '' : btn('Record a dividend', 'dividend')) + why('Rows that are nil are in full view, and always in the print and Excel'), body: tab === 'grid' ? equityGrid(parts, sub) : statement([S.y.pack.soce], 'Changes in equity', sub, { dates: yearCols(), nil: true }) };
  },
  on: {
    dividend() {
      const now = k => S.y.asks.find(a => a.key === k)?.value, box = k => input(k, now(k) ? paise(now(k)) : '', `inputmode="decimal"${k === 'dividend.cy' ? ' autofocus' : ''}`), [cy, py] = yearCols();
      dialog('Record a dividend', `<p>For a dividend paid in the year out of retained earnings. It gets its own row in this statement. The trial balance does not change, and reserves close as before.</p><div class="form">${field(`Paid in ${cy}, ₹ in full`, box('dividend.cy'))}${field(`Paid in ${py}, ₹ in full`, box('dividend.py'))}</div>`, 'Save', f => act('fact', { cells: { 'dividend.cy': val(f, 'dividend.cy') || null, 'dividend.py': val(f, 'dividend.py') || null } }, 'Saved'));
    },
  },
};
/* The equity statement's lines, one part for each kind of capital and reserve. */
function equityParts() {
  const out = [];
  for (const l of S.y.pack.soce.lines) {
    if (l.kind === 'group') out.push({ label: l.label, rows: {} });
    else out[out.length - 1].rows[l.key.split('.').pop()] = l;
  }
  return out.filter(p => p.rows.close.key !== 'soce.total.close').map(p => ({ ...p, share: p.label === 'Equity share capital' }));
}
function equityGrid(parts, sub) {
  const [cy, py] = yearCols(), share = parts.filter(p => p.share), rest = parts.filter(p => !p.share);
  const cell = (l, y) => l[y] === null && l.py_fact ? '<td class="ask">Asked for</td>' : `<td class="num">${fig(l[y])}</td>`;
  const total = (k, y) => rest.some(p => p.rows[k][y] === null) ? null : rest.reduce((s, p) => s + p.rows[k][y], 0);
  const row = (k, list, cells, nil) => `<tr class="${k === 'close' ? 't' : ''}${nil && k !== 'open' && k !== 'close' ? ' fo' : ''}"><td>${esc(list[0].rows[k].label)}</td>${cells}</tr>`;
  const keys = ['open', 'profit', 'oci', 'dividend', 'other', 'close'], unit = `Particulars, ${esc(S.y.unit_label)}`;
  const a = share.map(p => `<table class="legs eg fs"><tr class="hd"><td>${unit}</td><td class="num">${cy}</td><td class="num">${py}</td></tr>${keys.map(k => row(k, [p], cell(p.rows[k], 'cy') + cell(p.rows[k], 'py'), p.rows[k].cy === 0 && p.rows[k].py === 0)).join('')}</table>`).join('');
  const b = (y, name) => rest.length ? `<h3 class="eqh">B. Other equity, ${name}</h3><table class="legs eg fs eqg"><tr class="hd"><td>${unit}</td>${rest.map(p => `<td class="num">${esc(p.label)}</td>`).join('')}<td class="num">Total</td></tr>${keys.map(k => row(k, rest, rest.map(p => cell(p.rows[k], y)).join('') + `<td class="num"><b>${fig(total(k, y))}</b></td>`, rest.every(p => p.rows[k][y] === 0))).join('')}</table>` : '';
  return `<div class="grid"><div class="fp sheet" data-full="Changes in equity">${fullBtn}<div class="sh"><b>${esc(S.y.client.name)}</b><span>${esc(sub)}${S.y.locked ? '' : ' <span class="watermark">DRAFT</span>'}</span></div>
${share.length ? `<h3 class="eqh">A. Equity share capital</h3>${a}` : ''}${b('cy', cy)}${b('py', py)}${S.y.footnotes.map(t => `<p class="nt foot">${esc(t)}</p>`).join('')}</div></div>`;
}
