// Invented answers for every note table of the sample company, worked out so that each table ties to the books.
// Runs in the page. Returns the cells and lists to send, keyed as the program keeps them.
(() => {
  const y = S.y, out = {}, rupees = v => (v / 100).toFixed(2);
  const tables = Object.fromEntries(y.pack.notes.flatMap(n => n.tables || []).map(t => [t.id, t]));
  const cy = k => { for (const t of Object.values(tables)) for (const r of t.rows) for (const c of r.cells) if (c.is === 'figure' && c.line.key === k) return c.line.cy; return undefined; };
  const asked = k => { for (const t of Object.values(tables)) for (const r of t.rows) for (const c of r.cells) if (c.fact === k) return true; return false; };
  const put = (k, v) => { if (asked(k)) out[k] = rupees(v); }, count = (k, v) => { if (asked(k)) out[k] = String(v); };
  const nilRest = id => tables[id]?.rows.forEach(r => r.cells.forEach(c => { if (c.fact && !(c.fact in out)) out[c.fact] = '0'; }));
  // Shares an amount over the asset classes by gross value. The last class takes what is left.
  const share = (id, row, amount, classes, weight) => { let left = amount; classes.forEach((c, i) => { const v = i === classes.length - 1 ? left : Math.round(amount * weight[i]); left -= v; put(`t.${id}.${row}.${c}`, v); }); };
  for (const id of ['ppe', 'rou', 'property', 'intangible']) {
    const t = tables[id];
    if (!t) continue;
    const classes = t.rows.flatMap(r => r.cells).filter(c => c.fact?.includes('.gross0.')).map(c => c.fact.split('.').pop());
    const g = n => classes.map(c => cy(`t.${id}.gross${n}.${c}`)), one = classes.length === 1;
    const g1 = g(1), g2 = g(2), sum = g1.reduce((a, v) => a + v, 0) || 1, weight = g1.map(v => v / sum);
    const books = y.ledgers.reduce((a, l) => { const at = { ppe: ['IA_AS008', 'IA_PL023'], rou: ['IA_AS010', 'IA_PL024'], property: ['IA_AS013', 'IA_PL025'], intangible: ['IA_AS018', 'IA_PL026'] }[id]; if (l.code === at[0]) { a.dep[0] -= l.cy; a.dep[1] -= l.py; } if (l.code === at[1]) { a.charge[0] += l.cy; a.charge[1] += l.py; } return a; }, { dep: [0, 0], charge: [0, 0] });
    classes.forEach((c, i) => { put(`t.${id}.gross0.${c}`, g1[i]); put(`t.${id}.add2.${c}`, Math.max(g2[i] - g1[i], 0)); put(`t.${id}.less2.${c}`, Math.max(g1[i] - g2[i], 0)); });
    share(id, 'charge1', books.charge[1], classes, weight); share(id, 'charge2', books.charge[0], classes, weight);
    share(id, 'dep0', books.dep[1] - books.charge[1], classes, weight); share(id, 'back2', books.dep[1] + books.charge[0] - books.dep[0], classes, weight);
    nilRest(id);
  }
  for (const id of ['cwip', 'development']) if (tables[id]) { for (const n of [0, 1]) put(`t.${id}.going${n}.0`, cy(`t.${id}.all${n}.total`)); nilRest(id); }
  const total = (codes, n, k) => y.ledgers.filter(l => codes.includes(l.code)).reduce((a, l) => a + k * (n ? l.py : l.cy), 0) + y.entries.filter(e => e.status === 'posted').flatMap(e => e.lines).filter(l => codes.includes(l.code)).reduce((a, l) => a + k * (n ? l.py : l.cy), 0);
  const parts = { receivables: { good: ['IA_AS074', 'IA_AS025', 'IA_AS041', 'IA_AS042', 'IA_AS057'], risk: ['IA_AS075', 'IA_AS043'], impaired: ['IA_AS076', 'IA_AS044'] }, payables: { mse: ['IA_EL023', 'IA_EL037'], others: ['IA_EL024', 'IA_EL038'] } };
  for (const n of [0, 1]) for (const [id, list] of Object.entries(parts)) for (const [p, codes] of Object.entries(list)) {
    const v = total(codes, n, id === 'payables' ? -1 : 1), late = Math.round(v / 10);
    put(`t.${id}${n}.${p}0.1`, v - late); put(`t.${id}${n}.${p}0.2`, late); if (tables[id + n]) nilRest(id + n);
  }
  nilRest('msmed');
  if (tables.materials) { const m = k => cy('t.materials.' + k); put('t.materials.open.1', -m('close.1')); put('t.materials.buy.0', m('total.0') - m('open.0') - m('close.0')); put('t.materials.buy.1', m('total.1')); }
  if (tables.inventories) {
    const opens = tables.inventories.rows.flatMap(r => r.cells).filter(c => c.fact?.includes('.open-')).map(c => c.fact), kinds = opens.map(k => k.split('.')[2].slice(5));
    let left = cy('t.inventories.total.1') - kinds.reduce((a, c) => a + cy(`t.inventories.close-${c}.1`), 0);
    kinds.forEach((c, i) => { const v = i === kinds.length - 1 ? left : -cy(`t.inventories.close-${c}.1`); left -= v; put(opens[i], v); });
  }
  for (const n of [0, 1]) {
    for (const [id, a, b] of [['repairs', 'plant', 'buildings'], ['auditor', 'audit', 'tax']]) if (tables[id]) { const v = cy(`t.${id}.total.${n}`), x = Math.round(v * 0.7); put(`t.${id}.${a}.${n}`, x); put(`t.${id}.${b}.${n}`, v - x); }
    if (tables.tax) { const rate = Math.round(cy(`t.tax.pbt.${n}`) * 0.25168); put(`t.tax.rate.${n}`, rate); put(`t.tax.disallowed.${n}`, cy(`t.tax.total.${n}`) - rate - cy(`t.tax.earlier.${n}`)); }
    if (tables.csr) for (const k of ['required', 'spent']) put(`t.csr.${k}.${n}`, cy(`t.csr.charged.${n}`));
  }
  ['inventories', 'repairs', 'auditor', 'tax', 'csr'].forEach(nilRest);
  if (tables.shares) {
    const par = 1000;
    for (const n of [0, 1]) { count(`t.shares.authorised.n${n}`, 15000000); put(`t.shares.authorised.a${n}`, 15000000 * par); }
    count('t.shares.open.n1', cy('t.shares.close.a1') / par); nilRest('shares');
    const shares = [cy('t.shares.close.a0') / par, cy('t.shares.close.a1') / par];
    out['list.holders'] = `Aarav Holdings Private Limited|${shares.map(v => Math.round(v * 0.55)).join('|')}\nMeridian Employees Trust|${shares.map(v => Math.round(v * 0.08)).join('|')}`;
    out['list.promoters'] = `Aarav Holdings Private Limited|${shares.map(v => Math.round(v * 0.55)).join('|')}`;
  }
  for (const [id, k, codes] of [['dtl', -1, ['IA_EL029']], ['dta', 1, ['IA_AS030', 'IA_AS081']]]) if (tables[id]) {
    const [now, was] = [total(codes, 0, k), total(codes, 1, k)], oci = 100000;
    out['list.' + id] = `Property, plant and equipment|${rupees(was + 2000000)}|${rupees(now - was - oci)}|0\nEmployee benefits|${rupees(-2000000)}|0|${rupees(oci)}`;
  }
  return out;
})()
