'use strict';
/* Invented records for the sample company only, so that a full year can be tried without a client's papers. */
function sampleFacts() {
  const facts = {
    'note.corporate': 'Meridian Home Appliances Limited is a public company incorporated in India. It makes and sells home appliances. This is a synthetic company.',
    'note.policies': 'The statements are prepared on the historical cost basis under Ind AS. Revenue is recognised when control of goods passes to the customer.',
    'note.contingent': 'Nil',
    'note.shares': 'The company has one class of equity shares of ₹ 10 each. Each holder has one vote for each share.', 'sign.first': 'C. Sample, Managing Director, 00000000', 'sign.second': 'F. Sample, Director, 00000001', 'sign.cfo': 'E. Sample, Chief Financial Officer', 'sign.cs': 'D. Sample, Company Secretary, A00000',
    'eps.shares.cy': '1,00,00,000', 'eps.shares.py': '1,00,00,000',
  };
  const last = { 'cf.depreciation': 253, 'cf.credit-loss': 3, 'cf.finance-costs': 207, 'cf.investing-income': -13, 'cf.oci': -9, 'cf.wc.receivables': -80, 'cf.wc.loans': -2, 'cf.wc.other-financial-assets': -0.5, 'cf.wc.other-assets': -15, 'cf.wc.inventories': -70, 'cf.wc.payables': 45, 'cf.wc.other-financial-liabilities': 20, 'cf.wc.provisions': 10, 'cf.wc.other-liabilities': 8, 'cf.tax': -110, 'cf.inv.ppe': -440, 'cf.inv.investments': 0, 'cf.inv.deposits': -5, 'cf.inv.interest': 13, 'cf.fin.equity': 0, 'cf.fin.long': -100, 'cf.fin.short': 40, 'cf.fin.lease': -50, 'cf.fin.costs': -205, 'cf.fin.dividends': 0, 'cf.open': 100.5, 'soce.IA_EL001.open': 1000, 'soce.IA_EL002.open': 500, 'soce.IA_EL003.open': 200, 'soce.IA_EL006.open': 216 };
  for (const [k, v] of Object.entries(last)) facts['py:' + k] = (v * 100000).toFixed(2);
  return facts;
}
/* Answers for every note table, worked out so that each table ties to the books. Keyed as the program keeps them. */
function sampleRecords() {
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
    const land = c => id === 'ppe' && c === 'IA_AS001' && !one;
    // Land that is owned is not depreciated.
    const g1 = g(1), g2 = g(2), sum = g1.reduce((a, v, i) => a + (land(classes[i]) ? 0 : v), 0) || 1, weight = g1.map((v, i) => land(classes[i]) ? 0 : v / sum);
    const books = y.ledgers.reduce((a, l) => { const at = { ppe: ['IA_AS008', 'IA_PL023'], rou: ['IA_AS010', 'IA_PL024'], property: ['IA_AS013', 'IA_PL025'], intangible: ['IA_AS018', 'IA_PL026'] }[id]; if (l.code === at[0]) { a.dep[0] -= l.cy; a.dep[1] -= l.py; } if (l.code === at[1]) { a.charge[0] += l.cy; a.charge[1] += l.py; } return a; }, { dep: [0, 0], charge: [0, 0] });
    // What last year's cash flow paid for assets was added last year.
    const bought = id === 'ppe' ? Math.max(-(y.pack.cfs.lines.find(l => l.key === 'cf.inv.ppe')?.py || 0), 0) : 0; let rest = bought; const until = weight.findLastIndex(w => w > 0);
    classes.forEach((c, i) => { const v = i === until ? rest : Math.round(bought * weight[i]); rest -= v; put(`t.${id}.add1.${c}`, v); put(`t.${id}.gross0.${c}`, g1[i] - v); put(`t.${id}.add2.${c}`, Math.max(g2[i] - g1[i], 0)); put(`t.${id}.less2.${c}`, Math.max(g1[i] - g2[i], 0)); });
    // Each class wears at its own rate, buildings slower than the rest.
    const pace = g1.map((v, i) => weight[i] * (classes[i] === 'IA_AS002' ? 0.4 : 1 + i * 0.1)), base = pace.reduce((a, v) => a + v, 0) || 1, worn = pace.map(v => v / base);
    share(id, 'charge1', books.charge[1], classes, worn); share(id, 'charge2', books.charge[0], classes, worn);
    share(id, 'dep0', books.dep[1] - books.charge[1], classes, worn); share(id, 'back2', books.dep[1] + books.charge[0] - books.dep[0], classes, worn);
    nilRest(id);
  }
  for (const id of ['cwip', 'development']) if (tables[id]) { // What was there a year ago and is not finished is older than a year.
    const all = [0, 1].map(n => cy(`t.${id}.all${n}.total`)), old = Math.min(...all); put(`t.${id}.going0.1`, old); put(`t.${id}.going0.0`, all[0] - old); put(`t.${id}.going1.0`, all[1]); nilRest(id); }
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
    if (tables.tax) { const rate = Math.round(cy(`t.tax.pbt.${n}`) * 0.25168); put(`t.tax.rate.${n}`, rate); const rest = cy(`t.tax.total.${n}`) - rate - cy(`t.tax.earlier.${n}`); put(`t.tax.${rest < 0 ? 'exempt' : 'disallowed'}.${n}`, rest); }
    if (tables.csr) { put(`t.csr.required.${n}`, cy(`t.csr.charged.${n}`) / 2); put(`t.csr.spent.${n}`, cy(`t.csr.charged.${n}`)); }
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
    // The charge is the one in profit and loss. The rest of the movement went through other comprehensive income.
    const [now, was] = [total(codes, 0, k), total(codes, 1, k)], taxed = [0, 1].map(n => total(['IA_PL043', 'IA_PL058'], n, -k)), oci = now - was - taxed[0], other = total(['IA_OC005', 'IA_OC009'], 1, -k);
    // The loss allowance and the warranty are allowed for tax later, so each has its own item; the rest stands on fixed assets.
    const later = [['Allowance for credit losses', l => /^IA_AS0(45|77)$/.test(l.code)], ['Provision for warranty', l => /_EL/.test(l.code) && /warrant/i.test(l.name)]].map(([what, w]) => [what, ...['cy', 'py'].map(f => Math.round(-k * y.ledgers.filter(w).reduce((a, l) => a - l[f], 0) * -0.25168))]).filter(v => v[1] || v[2]);
    const less = later.reduce((a, v) => a + v[2], 0), grew = later.reduce((a, v) => a + v[1] - v[2], 0), items = f => later.map(f).join('');
    out['list.' + id] = `Property, plant and equipment|${rupees(was + 2000000 - less)}|${rupees(taxed[0] - grew)}|0\nEmployee benefits|${rupees(-2000000)}|0|${rupees(oci)}` + items(v => `\n${v[0]}|${rupees(v[2])}|${rupees(v[1] - v[2])}|0`);
    out[`list.${id}1`] = `Property, plant and equipment|${rupees(was + 2000000 - taxed[1] - less)}|${rupees(taxed[1])}|0\nEmployee benefits|${rupees(-2000000 - other)}|0|${rupees(other)}` + items(v => `\n${v[0]}|${rupees(v[2])}|0|0`);
  }
  const words = (k, v) => { if (asked(k)) out[k] = v; }, both = (id, row, v) => [0, 1].forEach(n => put(`t.${id}.${row}.${n}`, v(n)));
  if (tables.leasemove) {
    const m = (r, n) => cy(`t.leasemove.${r}.${n}`), open = m('close', 1) - m('interest', 1), move = m('close', 1) + m('interest', 0) - m('close', 0);
    put('t.leasemove.open.1', open); put('t.leasemove.paid.0', Math.max(move, 0)); put('t.leasemove.new.0', Math.max(-move, 0)); nilRest('leasemove');
    const left = Math.round(m('close', 0) * 1.2), next = Math.round(m('close', 0) * 0.4); both('leasedue', 'one', n => n ? Math.max(move, 0) : next); both('leasedue', 'five', n => n ? left : left - next); nilRest('leasedue');
  }
  if (tables.gratuity) {
    // A sixth of the provision is taken as leave. What the cost of the year did not add was paid.
    const g = (r, n) => cy(`t.gratuity.${r}.${n}`), held = n => total(['IA_EL027', 'IA_EL048'], n, -1), leave = n => Math.round(held(n) / 6), owed = held(0) - leave(0);
    both('gratuity', 'interest', n => Math.round(g('booked', n) * 0.3)); both('gratuity', 'service', n => g('booked', n) - Math.round(g('booked', n) * 0.3));
    both('gratuity', 'events', n => g('oci-booked', n)); both('gratuity', 'others', leave);
    put('t.gratuity.open.1', held(1) - leave(1) - g('booked', 1) - g('oci-booked', 1)); put('t.gratuity.paid.0', held(1) - leave(1) + g('booked', 0) + g('oci-booked', 0) - owed); nilRest('gratuity');
    for (const [k, v] of [['discount', '7.1%'], ['growth', '6%'], ['leave', '5% to 10%'], ['mortality', 'IALM 2012-14']]) for (const n of [0, 1]) words(`t.assumptions.${k}.${n}`, v);
    for (const [k, v] of [['discount-up', 0.93], ['discount-down', 1.08], ['growth-up', 1.08], ['growth-down', 0.93]]) both('sensitivity', k, () => Math.round(owed * v));
    // The books of the sample hold the whole provision as non-current: nobody leaves within the year.
    for (const [k, v] of [['one', 0], ['five', 0.6], ['ten', 0.6], ['later', 0.8]]) both('payouts', k, () => Math.round(owed * v));
  }
  for (const n of [0, 1]) {
    for (const r of ['fvtpl:l1', 'fvoci:l3']) { const [from, to] = r.split(':'); put(`t.fair${n}.a0.${to}`, cy(`t.fair${n}.a0.${from}`) || 0); }
    if (tables['fair' + n]) nilRest('fair' + n);
    if (tables['liquidity' + n]) { for (const r of ['0', '1', '2', '3']) { const v = cy(`t.liquidity${n}.${r}.carried`) || 0; put(`t.liquidity${n}.${r}.one`, Math.round(v * 0.6)); put(`t.liquidity${n}.${r}.five`, Math.round(v * 0.5)); } const lease = tables['liquidity' + n].rows.find(r => r.label === 'Lease liabilities')?.cells[0].fact?.split('.')[2]; if (lease) for (const c of ['one', 'five', 'later']) out[`t.liquidity${n}.${lease}.${c}`] = out[`t.leasedue.${c}.${n}`] ?? '0'; nilRest('liquidity' + n); }
  }
  if (tables.losses) {
    // The charge is the one in profit and loss. What the allowance did not keep of it was written off.
    const l = n => cy(`t.losses.close.${n}`), cost = S.y.pack.cfs.lines.find(x => x.key === 'cf.credit-loss') || {}, now = cost.cy || 0, was = cost.py || 0;
    put('t.losses.charge.0', now); put('t.losses.used.0', now - l(0) + l(1)); put('t.losses.charge.1', was); put('t.losses.open.1', l(1) - was); nilRest('losses');
  }
  for (const n of [0, 1]) if (tables['exposure' + n]) { const held = cy(`t.losses.close.${n}`) || 0, some = Math.round(held * 0.6); put(`t.exposure${n}.2.loss`, some); put(`t.exposure${n}.1.loss`, held - some); nilRest('exposure' + n); }
  for (const [k, v] of [['credit', 'Credit risk arises on trade receivables and bank balances. Customers have credit limits and terms of 30 to 60 days. Expected losses come from a matrix of past defaults. The banks have high ratings.'], ['liquid', 'Cash is forecast every month for the next twelve months, and a working capital limit from the bank covers what falls due.'], ['market', 'Borrowings follow the rate of the bank and are not hedged; the table on interest rates shows what a change of one point would do. Balances in foreign currency are paid within three months.']]) words(`t.group-risk.${k}.0`, v);
  if (tables.rates) both('rates', 'floating', n => cy(`t.rates.all.${n}`));
  const debt = y.ledgers.filter(l => tables.terms && /^IA_EL0(17|18|19|20|21|32|33|34|35|55|56|57|58|59|60)$/.test(l.code));
  if (tables.terms) out['list.terms'] = debt.map(l => `${l.name}|Loan|9.10% a year|As agreed with the lender|Stock and receivables|${rupees(-l.cy)}|${rupees(-l.py)}`).join('\n');
  if (tables.currency) out['list.currency'] = 'US dollar, payables|USD|1500000|900000';
  if (tables.parties) {
    out['list.parties'] = 'Aarav Holdings Private Limited|Holding company\nC. Sample|Managing Director\nF. Sample|Independent director\nG. Sample|Independent director';
    out['list.dealings'] = 'Aarav Holdings Private Limited|Interest on loan|2700000|2700000\nC. Sample|Remuneration|3000000|2400000';
    out['list.owed'] = 'Aarav Holdings Private Limited|Loan taken|30000000|30000000';
  }
  if (tables.ratios) {
    for (const [r, line, k] of [['stock', 'inventories', 1], ['buyers', 'receivables', 1], ['sellers', 'payables', -1]]) put(`t.ratios.${r}-open.1`, cy(`t.ratios.${r}.1`) + k * (y.pack.cfs.lines.find(l => l.key === 'cf.wc.' + line)?.py || 0));
    both('ratios', 'bought', n => cy(`t.ratios.sales.${n}`) / 2); both('ratios', 'gains', () => 1000000); both('ratios', 'invested', () => 15000000);
    put('t.ratios.equity-open.1', cy('t.ratios.equity.1'));
    for (let i = 0; i < 11; i++) words(`t.ratios.why${i}.0`, 'Higher sales and a lower loan balance');
  }
  // What came in and went out of the balances: what the end of the year holds is taken as new, and the rest as used.
  for (const n of [0, 1]) {
    const less = Math.round((cy(`t.price.revenue.${n}`) || 0) / 200); put(`t.price.less.${n}`, less); put(`t.price.contract.${n}`, (cy(`t.price.revenue.${n}`) || 0) + less);
    put(`t.pay.short.${n}`, n ? 220000000 : 280000000); put(`t.pay.after.${n}`, 20000000);
  }
  if (tables.contracts) both('contracts', 'earned', n => n ? Math.round(cy('t.contracts.advance.1') * 0.9) : cy('t.contracts.advance.1'));
  if (tables.provmove) { const end = n => cy(`t.provmove.close.${n}`), used = Math.round(end(1) / 4); put('t.provmove.open.1', end(1)); both('provmove', 'used', () => used); put('t.provmove.added.1', used); put('t.provmove.added.0', end(0) - end(1) + used); nilRest('provmove'); }
  for (const n of [0, 1]) for (const r of ['long', 'short', 'lease', 'interest']) {
    const m = c => cy(`t.finmove${n}.${r}.${c}`) || 0, rest = m('close') - m('cash') - m('cost'); if (!tables['finmove' + n]) continue;
    put(`t.finmove${n}.${r}.open`, rest); put(`t.finmove${n}.${r}.other`, n ? 0 : rest - m('open'));
  }
  if (tables.sundry) out['list.sundry'] = `Small items of the factory and the office|${rupees(cy('t.sundry.total.0'))}|${rupees(cy('t.sundry.total.1'))}`;
  nilRest('places');
  const said = {
    'control.parent': 'Aarav Holdings Private Limited, the holding company, incorporated in India. It is also the ultimate holding company', 'promise.when': 'Goods: at a point in time, when they are handed to the customer or the carrier. Services: when the work is done', 'promise.pay': 'Payment is due within 30 to 60 days of the invoice. Defective goods are repaired or replaced under the usual warranty', 'promise.rest': 'Every order is for delivery within a year, so the amount of orders in hand is not given', 'fairnear.near': 'The carrying amounts are close to the fair values, because the items fall due within a short time or carry the rate of the market',
    'provwhy.nature': 'The provision is the expected cost of repairs under warranty, from the claims of earlier years. It is expected to be used within two years. No refund is expected',
    'segments.operating': 'The Managing Director looks at the results of the business as a whole, so there is one operating segment', 'segments.customers': 'No customer gives a tenth of the revenue', 'approval.date': `16-05-${y.year_end}`, 'approval.by': 'The Board of Directors',
    'regulatory.returns': 'The quarterly returns given to the bank agree with the books', 'regulatory.deeds': 'The title deeds are held in the name of the Company',
  };
  for (const [k, v] of Object.entries(said)) words(`t.${k}.0`, v);
  for (const t of Object.values(tables)) for (const r of t.rows) for (const c of r.cells) if (t.id === 'regulatory' && c.fact && !(c.fact in out)) out[c.fact] = 'None in either year';
  return out;
}
/* Invented answers behind the reports of the sample company. */
function sampleAnswers(questions) {
  const y = S.y.year_end, day = (m, d) => `${y}-${String(m).padStart(2, '0')}-${String(d).padStart(2, '0')}`;
  const yes = ['is_public', 'directors_not_disqualified', 'independent_directors_declaration', 'secretarial_standards', 'maternity_benefit', 'evoting_offered', 'csr_applicable'];
  const amounts = { paid_up_capital: '10,00,00,000', reserves_surplus: '20,00,00,000', turnover_prev_year: '55,45,00,000', turnover_latest_audited: '55,45,00,000', total_revenue: '60,34,00,000', max_borrowings_bank_fi: '20,00,00,000', max_borrowings_any: '20,00,00,000', csr_obligation: '10,00,000', csr_spent: '20,00,000', csr_average_profit: '5,00,00,000', forex_outgo: '90,00,000', forex_outgo_py: '70,00,000', partners_contribution: '50,00,000' };
  const dates = { board_approval_date: day(5, 16), report_date: day(5, 16), board_report_date: day(8, 1), notice_date: day(8, 1), agm_date: day(9, 9), previous_agm_date: `${y - 1}-09-12`, evoting_from: day(9, 5), evoting_to: day(9, 8), cutoff_date: day(9, 2), book_closure_from: day(9, 3), book_closure_to: day(9, 9), formation_date: `${y - 1}-04-01` };
  const counts = { board_meetings: '4', agm_number: '17' };
  const choices = { pending_litigation: 'none', dividend: 'none', audit_trail: 'operated', iepf_delay: 'none_due', agm_mode: 'physical', board_signing: 'chair', other_information: 'not_yet_received', caro_x_a: 'negative', caro_xvi_a: 'negative', caro_xx_a: 'negative', caro_xx_b: 'negative', caro_iii_a: 'affirmative', caro_ix_e: 'negative', caro_ix_f: 'negative', our_role: 'audit', caro_xii: 'not_applicable', caro_xxi: 'not_applicable' };
  const said = { caro_iii_a: 'Particulars | Given in the year, ₹ lakh | Balance at the year end, ₹ lakh\nLoans to employees | 5.00 | 12.00\nThe Company gave no loan to a subsidiary, joint venture or associate, and stood no guarantee.' };
  const words = {
    key_audit_matters: 'None', board_place: 'Chennai', place: 'Chennai', firm_name: 'Sample & Associates', firm_frn: '000000S', partner_name: 'A. Partner', membership_no: '000000', cin: 'U00000TN2009PLC000000',
    registered_office: '1 Sample Street, Chennai 600001', agm_time: '11:00 a.m.', agm_venue: 'the registered office, 1 Sample Street, Chennai 600001', annual_return_url: 'www.sample.example/annual-return',
    state_of_affairs: 'The Company makes and sells home appliances. Sales grew in the year and the Board expects steady demand in the next one.', frauds_reported: 'The auditors reported no fraud under section 143(12) of the Act.',
    dividend_recommended: 'The Board does not recommend a dividend for the year, to keep funds for the new plant.', transfer_to_reserves: 'No amount is proposed to be carried to the general reserve.',
    material_changes: 'There were no material changes or commitments between the end of the year and the date of this report that affect the financial position.', director_changes: 'No director was appointed or resigned during the year.',
    significant_orders: 'No regulator, court or tribunal passed an order that affects the going concern status or the future operations of the Company.', auditor_remarks_reply: 'The remarks of the auditors explain themselves and need no further comment.',
    related_party_aoc2: 'All contracts with related parties were at arm\'s length and in the ordinary course of business. No particulars are needed in Form AOC-2.',
    ordinary_business_extra: 'To appoint a director in place of Mr. B. Sample, who retires by rotation and offers himself for re-appointment',
    special_business: 'Borrowing powers of the Board\nSpecial resolution\nRESOLVED THAT under section 180(1)(c) of the Companies Act, 2013 the Board of Directors may borrow money for the business of the Company up to ₹ 40 crore outstanding at any time, even if that is more than the paid-up share capital, free reserves and securities premium taken together.',
    explanatory_statement: 'The Company plans a new plant and may need more loans than its paid-up capital, free reserves and securities premium allow without the consent of the members. The Board asks for a limit of ₹ 40 crore. No director, key managerial person or relative of theirs is concerned or interested in this resolution.',
    chairman_name: 'C. Sample', chairman_designation: 'Chairperson', chairman_din: '00000000', share_capital_note: 'There was no change in the share capital during the year.', loans_guarantees_186: 'The loans and investments are within the limits of section 186 and are given in the notes to the financial statements.',
    subsidiaries_jv: 'The Company has no subsidiary, joint venture or associate company.', energy_conservation: 'Efficient motors were fitted on two lines, which lowered the power used for each unit made.', energy_sources: 'Solar panels on the factory roof are under study.', energy_investment: '₹ 6.00 lakh.',
    technology_absorption: 'The design team tested two new heating elements.', technology_benefits: 'A lower cost of materials in one product.', technology_imported: 'None.', rnd_spending: '₹ 4.00 lakh, charged to the statement of profit and loss.',
    risk_management: 'The Board reviews the main business risks twice a year. No risk is seen that threatens the existence of the Company.', csr_details: 'The CSR committee has three members: C. Sample, F. Sample and G. Sample. The policy covers schooling and health near the factory and is at www.sample.example/csr. The Company does not carry the excess forward.', kmp_details: 'There was no change in the key managerial personnel.',
    board_meeting_dates: `16 May ${y - 1}, 9 August ${y - 1}, 8 November ${y - 1} and 7 February ${y}`, board_evaluation: 'The Board evaluated itself, its committees and each director through a questionnaire.', remuneration_policy: 'The policy sets the skills looked for in a director, and pay that is fair for the work and the results. It is at www.sample.example/pay-policy.',
    statutory_auditor_appointment: 'Sample & Associates, Chartered Accountants (registration number 000000S), hold office for five years, from the AGM of 2024 to the AGM of 2029.', secretarial_auditor: 'S. Sample & Associates, Company Secretaries, carried out the secretarial audit. Their report in Form MR-3 has no remark and forms part of this report.', internal_auditor: 'I. Sample & Co are the internal auditors.', cost_records: 'The Company maintains the cost records prescribed under section 148(1).', ifc_board_statement: 'The internal financial controls with reference to the financial statements are adequate and operated effectively.',
    audit_committee: 'The members are F. Sample (independent, chairperson), G. Sample (independent) and C. Sample. The Board accepted all its advice.', vigil_mechanism: 'Employees can report concerns to the chairperson of the audit committee.', notice_signatory: 'D. Sample', notice_signatory_designation: 'Company Secretary', notice_signatory_membership: 'A00000',
    evoting_start_time: '9:00 a.m.', evoting_agency: 'Sample e-Voting Services', evoting_process: 'Open www.vote.example and enter the user ID and password sent with this Notice.\nChoose the event number of the Company.\nVote for or against each resolution and confirm.',
    venue_route: 'From Chennai Central station take Sample Road for 2 km. The office is opposite the Sample Clock Tower.',
    director_reappointment_details: 'Name: Mr. B. Sample\nAge: 52 years\nQualification and experience: Engineer, 28 years in manufacturing\nTerms and pay: Liable to retire by rotation, sitting fees only\nFirst appointed: 12 September 2018\nShares held: Nil\nRelationship with other directors and key managerial personnel: None\nBoard meetings attended in the year: 4 of 4\nOther directorships and committees: None',
    csr_policy: 'The Company supports schooling and health near its factory, through projects that it runs itself.', csr_committee: 'C. Sample | Chairperson, director | 2 | 2\nF. Sample | Member, independent director | 2 | 2\nG. Sample | Member, independent director | 2 | 2', csr_chair: 'C. Sample', csr_web: 'www.sample.example/csr',
    csr_impact: 'Not needed: the average obligation of the three preceding years is below ₹ 10 crore.', csr_transfers: 'There is no unspent amount.', csr_past_unspent: 'There was no unspent amount in the three preceding years.', csr_assets: 'None.',
    mr3_report: `The secretarial audit report of S. Sample & Associates, Company Secretaries, for the financial year ${y - 1}-${y % 100} is dated 20 July ${y} and has no qualification. It goes behind this page.`, director_loans: 'Nothing was accepted in the year. The director declared in writing that the money was not given out of borrowed funds.',
    evsn: '000000', scrutinizer: 'E. Sample, Practising Company Secretary', company_email: 'investors@sample.example', company_website: 'www.sample.example',
  };
  const out = {};
  for (const q of questions) {
    if (q.kind === 'yes') out[q.key] = yes.includes(q.key) ? 'yes' : 'no';
    else if (q.kind === 'amount') out[q.key] = amounts[q.key] || '0';
    else if (q.kind === 'count') out[q.key] = counts[q.key];
    else if (q.kind === 'date') { if (dates[q.key]) out[q.key] = dates[q.key]; }
    else if (q.kind === 'text') { if (words[q.key]) out[q.key] = words[q.key]; }
    else {
      const c = choices[q.key] || q.choices.map(x => x[0]).find(k => !q.words_for.includes(k));
      out[q.key] = q.kind === 'status' ? { status: c, words: said[q.key] || '' } : c;
    }
  }
  return out;
}
