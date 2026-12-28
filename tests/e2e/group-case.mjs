// What the invented group of group.mjs answers: the facts, the note tables, the reports. Amounts are in lakh of rupees.
// A question that has no answer here is told and fails the walk, so that nothing is printed that nobody wrote.
const L = v => String(Math.round(v * 1e5 * 100) / 100);
const rows = l => l.map(r => r.map(v => typeof v === 'number' ? L(v) : v).join('|')).join('\n');
const count = l => l.map(r => r.join('|')).join('\n');
const nil = 'None in either year.';

export function facts(two, n) {
  return {
    'note.corporate': `${n.parent} (the Company, or the parent) is a public company limited by shares, set up in India under the Companies Act. Its registered office is at 14 Industrial Suburb, Yeshwanthpur, Bengaluru 560022. Its shares are not listed.\nThese consolidated statements are those of the Company and its two subsidiaries (together, the group), and of the interest of the group in one associate. The group deals in industrial goods, makes and sells engineering components, and trades in them outside India. The entities, their business and the share of the group in each are given in the note on the entities in the group.`,
    'note.shares': 'The Company has one class of equity shares of ₹ 10 each. Each holder has one vote for each share. A dividend that the Board proposes needs the approval of the members at the annual general meeting, except an interim dividend. If the Company is wound up, the holders receive what is left after all other debts are paid, in proportion to the shares they hold.',
    'note.contingent': 'Contingent liabilities: guarantees given by banks for the group to customers, for the performance of contracts, ₹ 18.00 lakh (31 March 2025: ₹ 15.00 lakh). No claim against the group stands that it has not recognised as a debt.\nCommitments: contracts on capital account that remain to be executed, net of advances, ₹ 42.00 lakh (31 March 2025: nil), all of the subsidiary in India.\nThe group has no contingent liability that it incurred together with the associate.',
    'sign.first': 'Raghav Menon, Managing Director, DIN 00000001', 'sign.second': 'Leela Kamat, Whole-time Director, DIN 00000002', 'sign.cfo': 'Nikhil Shenoy', 'sign.cs': 'Farida Mistry, A00001',
    'why.stock-flow': 'The two companies that joined on 31 March 2025 brought inventories of ₹ 150.00 lakh. They are in the closing balance of last year and not in its cash flow, which shows what was paid for the two companies in one line.',
    'why.buyers-flow': 'The two companies that joined on 31 March 2025 brought all the trade receivables of last year. They are in its closing balance and not in its cash flow, which shows what was paid for the two companies in one line.',
    'why.rent-short': 'Every lease of the group is of an office or a store for twelve months or less, with no right to extend it, so all of the rent is that of short-term leases.',
    'eps.shares.cy': '1,00,00,000', 'eps.shares.py': '1,00,00,000', 'dividend.cy': '0', 'dividend.py': '0',
    // Last year: the parent alone, and the companies that joined on its last day.
    'py:cf.depreciation': '0', 'py:cf.oci': '0', 'py:cf.noncash': '0', 'py:cf.wc.receivables': '0', 'py:cf.wc.inventories': L(-10), 'py:cf.wc.payables': L(15),
    'py:cf.wc.other-financial-liabilities': L(3), 'py:cf.wc.provisions': L(4), 'py:cf.wc.other-liabilities': L(two ? 5 : 8), 'py:cf.tax': L(-40), 'py:cf.inv.ppe': '0', 'py:cf.inv.investments': L(-300),
    'py:cf.investing-income': '0', 'py:cf.inv.acquisitions': L(-710), 'py:cf.fin.equity': '0', 'py:cf.fin.dividends': '0', 'py:cf.fin.nci': '0', 'py:cf.fx': '0', 'py:cf.open': L(1598),
    'py:soce.IA_EL001.open': L(1000), 'py:soce.IA_EL006.open': L(454.06048), 'py:soce.IA_GE001.open': '0', 'py:soce.IA_EL012.open': '0',
  };
}

export function tables(two, n) {
  const best = 'the Managing Director and the Board, who together decide on resources';
  const seg = [n.goods, 'Components', 'Trade outside India'];
  return {
    lists: {
dta: rows([['Provision for gratuity', 10.0672, 1.2584, ...(two ? [0] : [])], ...(two ? [['Profit in inventories bought from another entity of the group', 0, 5, 0]] : [])]), dta1: rows([['Provision for gratuity', 9.06048, 1.00672, ...(two ? [0] : [])], ...(two ? [['Profit in inventories bought from another entity of the group', 0, 0, 0]] : [])]),
      holders: count([['Raghav Menon', 42e5, 42e5], ['Leela Kamat', 20e5, 20e5], ['Nandi Growth Fund', 9e5, 9e5]]),
      promoters: count([['Raghav Menon', 42e5, 42e5], ['Leela Kamat', 20e5, 20e5]]),
      parties: count([['Arcadia Fabrics Limited', 'Associate'], ['Raghav Menon', 'Key manager: Managing Director'], ['Leela Kamat', 'Key manager: Whole-time Director'], ['Nikhil Shenoy', 'Key manager: Chief Financial Officer'], ['Farida Mistry', 'Key manager: Company Secretary']]),
      dealings: rows([['Arcadia Fabrics Limited', 'Purchase of goods', 48, 0], ['Raghav Menon', 'Remuneration', 18, 16], ['Leela Kamat', 'Remuneration', 10, 9], ['Nikhil Shenoy', 'Remuneration', 6, 5.5], ['Farida Mistry', 'Remuneration', 4, 3.5]]),
      owed: rows([['Arcadia Fabrics Limited', 'Trade payable, unsecured, to be paid by bank within 45 days', 6, 0], ['Raghav Menon', 'Salary payable', 1.5, 1.3], ['Leela Kamat', 'Salary payable', 0.8, 0.7]]),
      // Outside revenue, between segments, result, assets, liabilities, depreciation, assets bought.
      'group-seg': rows([[seg[0], 1000, 500, 410, 380, 250, 0, 0], [seg[1], 1200, 0, 270, 1315, 0, 50, 0], [seg[2], 656, 0, 82, 504, 0, 0, 0]]),
      'group-seg1': rows([[seg[0], 1200, 0, 145, 200, 250, 0, 0], [seg[1], 0, 0, 0, 1000, 0, 0, 0], [seg[2], 0, 0, 0, 400, 0, 0, 0]]),
    },
    // By table, row and column; a value for both years stands as a pair. What is not named is nil.
    cells: {
      ppe: { with1: 500, charge2: 50 },
      receivables0: { good0: [250, 160] }, receivables1: { good0: [110, 50] },
      payables0: { mse0: [0, 30], others0: [10, 90, 40] }, payables1: { mse0: [0, 25], others0: [8, 82, 35] },
      msmed: {}, 'split-receivables': {},
      shares: { authorised: { n0: '1,50,00,000', a0: L(1500), n1: '1,50,00,000', a1: L(1500) }, open: { n1: '1,00,00,000', a1: L(1000) } },
      inventories: { 'open-IA_AS038': { 1: L(70) }, acquired: { 1: L(150) } },
      auditor: { audit: [6.5, 3.3], tax: [1, 0.7], other: [0.5, 0] },
      tax: { rate: [194.29696, 36.4936], disallowed: [7.6328, 2.49968], exempt: [-28.18816, 0] },
      gratuity: { open: { 1: L(36) }, service: [2.3, 2.6], interest: [2.7, 2.4], paid: [0, 1] },
      'gratuity-five': { obligation: { 2: L(36), 3: L(33), 4: L(30) }, experience: [0.2, -0.3, 0.1, 0.4, -0.2] }, 'stock-joined': { joined: { 1: L(150) } },
      sensitivity: { 'discount-up': [41.2, 36.6], 'discount-down': [49.3, 43.9], 'growth-up': [49.1, 43.7], 'growth-down': [41.3, 36.7] },
      payouts: { one: [4, 3.5], five: [14, 12.5], ten: [19, 17], later: [41, 37] },
      price: { contract: [2884, 1212], less: [28, 12] },
      pay: { short: [36, 32], after: [2, 2] },
      reserve1: { CO_EL007: { open: L(454.06048) } }, exposure0: {}, exposure1: {},
      ratios: { 'equity-open': { 1: L(1454.06048) }, 'stock-open': { 1: L(70) }, 'sellers-open': { 1: L(135) }, bought: [1467.2, 790] },
      'group-equity3': { ca: [620, 540], nca: [480, 450], cl: [150, 140], ncl: [50, 50], income: [1250, 0] },
      'nci-move': { joined: { 1: L(200) } }, 'goodwill-move': {},
      'group-places': { 'sales-in': [2200, 1200], 'sales-out': [656, 0], 'assets-in': two ? [880, 900] : [2121.3256, 1610.0672], 'assets-out': two ? [0, 0] : [504, 400] },
    },
    words: {
      'assumptions.discount.0': '6.90% a year', 'assumptions.discount.1': '7.00% a year', 'assumptions.growth.0': '7.00% a year', 'assumptions.growth.1': '7.00% a year', 'assumptions.leave.0': '5.00% a year', 'assumptions.leave.1': '5.00% a year', 'assumptions.mortality.0': 'Indian Assured Lives Mortality (2012-14) Ultimate', 'assumptions.mortality.1': 'Indian Assured Lives Mortality (2012-14) Ultimate',
      'segments.operating.0': two ? `The chief operating decision maker is ${best}. They look at the business by what each entity sells: ${seg[0].toLowerCase()} (the parent), components (the subsidiary in India) and trade outside India (the subsidiary abroad). Each is judged by its result before tax. Prices between segments are those charged to other customers for like quantities. Assets and liabilities of a segment are those its operations use.` : `Business segments are the primary format, because risks and returns depend on what is sold: ${seg[0].toLowerCase()} (the parent), components (the subsidiary in India) and trade outside India (the subsidiary abroad). Costs that belong to no segment, goodwill, the investment in the associate and the profits taken out on consolidation are shown as not allocated.`,
      'segments.customers.0': two ? 'No customer gave ten per cent or more of the revenue of the group, in either year.' : 'The secondary format is by place of the customer: India, and outside India. Prices between segments are those charged to other customers for like quantities; the basis is that of last year.',
      'promise.when.0': 'At a point in time: when the goods are handed to the customer or to the carrier, as the order says. Until then the group bears the risk of loss.', 'promise.pay.0': 'Payment is due within 30 to 60 days of the invoice, so no price holds a part for finance. Goods that do not meet the order are replaced or credited. No warranty is sold apart.', 'promise.rest.0': 'Every order is for delivery within a year, so the amount of the orders in hand is not given (Ind AS 115, paragraph 121).',
      'fairnear.near.0': 'The carrying amounts of trade receivables, bank balances, other financial assets, trade payables and other financial liabilities are close to their fair values, because they fall due within a short time.',
      'control.parent.0': 'The Company has no holding company. The promoters, Raghav Menon and Leela Kamat, hold 62% of its shares and control it.',
      'goodwill-test.unit.0': `All goodwill, ₹ 100.00 lakh in both years, was allotted to the components business of ${n.sub}, the smallest unit at which it is watched.`,
      'goodwill-test.basis.0': two ? 'Value in use, from a forecast of five years that the Board approved. Its main assumptions are growth in sales of 8% a year and a steady gross margin, both drawn from the last three years. The recoverable amount exceeds the carrying amount, so no loss was recognised in either year.' : 'Goodwill is not amortised. It was tested for impairment at 31 March 2026 and at 31 March 2025 against the value in use of the components business. No loss had to be recognised in either year.',
      'goodwill-test.rates.0': 'Growth of 4% a year after the fifth year (31 March 2025: 4%). Discount rate before tax of 15.2% (31 March 2025: 15.0%).', 'goodwill-test.change.0': 'No. A rise of one point in the discount rate, or a fall of one point in the growth rate, would leave the recoverable amount above the carrying amount.',
      'group-say.control.0': `The Company holds 80% of the votes in ${n.sub} and 100% in ${n.abroad}, and appoints the majority of each board; no agreement limits these rights. It holds 30% of the votes in Arcadia Fabrics Limited and appoints one of its five directors. That gives it a part in the decisions on policy without control, so Arcadia Fabrics Limited is an associate.`,
      'group-say.joined.0': `On 31 March 2025 the Company bought ${n.sub} (80%) for ₹ 900.00 lakh and ${n.abroad} (100%) for ₹ 400.00 lakh, both in cash. They brought plant of ₹ 500.00 lakh, inventories of ₹ 150.00 lakh, trade receivables of ₹ 160.00 lakh and bank balances of ₹ 590.00 lakh, and no liabilities. The amounts in their books were close to fair value. As they joined on the last day, they added nothing to the revenue and profit of that year.`,
      'group-risk.credit.0': 'It arises on trade receivables and bank balances. Customers are given credit limits and terms of 30 to 60 days. Expected losses come from a matrix of past defaults. No debt was lost in the last three years and none is more than six months overdue, so the allowance is nil. The banks are scheduled banks of high rating.', 'group-risk.liquid.0': 'Each entity forecasts its cash for the next twelve months every month. The group has no borrowings, and its bank balances are more than four times all that falls due within a year.', 'group-risk.market.0': `No entity owes or is owed an amount outside its own currency, except the balances between the entities. A change of 5% in the rate of the US dollar would change the net assets of ${n.abroad} in rupees, and equity, by ₹ 25.20 lakh (31 March 2025: ₹ 20.00 lakh), and not the profit on its balances. There are no borrowings and no deposits at floating rates.`,
      'group-say.limits.0': `The profits of ${n.abroad} reach the parent as dividends, which its own law allows only out of audited profits. The other holders of ${n.sub} have the rights that company law gives a minority. No other law, contract or loan restricts the use of assets or the payment of debts within the group.`,
      'group-say.undistributed.0': `Subsidiaries: ₹ 264.00 lakh (31 March 2025: nil), which is ₹ 160.00 lakh of ${n.sub} and ₹ 104.00 lakh of ${n.abroad}, exchange differences included. The Company decides on their dividends and does not intend that they pay any in the foreseeable future. Associate: ₹ 30.00 lakh (31 March 2025: nil). By the agreement among its shareholders, Arcadia Fabrics Limited pays a dividend only with the consent of the Company, which does not intend to give it in the foreseeable future.`,
      'group-say.owing.0': 'None. The group has no commitment towards the associate and no contingent liability that relates to its interest in it.', 'group-say.support.0': 'None was given in either year, and none is intended.',
      'size.status.0': 'Not a small and medium-sized company: the parent is the holding company of a company whose group does not meet every test of the Companies (Accounting Standards) Rules, 2021. No exemption is used, and AS 17 is followed in full.',
      'regulatory.revalued.0': 'No property, plant and equipment was revalued in either year.', 'regulatory.lent.0': nil, 'regulatory.benami.0': 'No proceeding has begun or is pending against any entity of the group for holding benami property.', 'regulatory.struck.0': 'No entity of the group dealt with a company struck off the register in either year.', 'regulatory.layers.0': 'The group keeps to the limit under section 2(87) of the Act, read with the Companies (Restriction on number of Layers) Rules, 2017. It has one layer of subsidiaries.', 'regulatory.schemes.0': 'No scheme of arrangement was approved in either year.', 'regulatory.passed.0': 'No entity of the group has advanced, lent or invested funds through an intermediary for the benefit of others, or received funds with the understanding that it would do so.', 'regulatory.undisclosed.0': 'No income was surrendered or disclosed in a tax assessment that the books did not hold.', 'regulatory.crypto.0': 'No entity of the group dealt in or held crypto currency or virtual currency in either year.',
      'approval.date.0': '20 August 2026', 'approval.by.0': 'The Board of Directors of the Company',
      'ratios.why0': 'Cash from the profit of the year was kept in the bank, and dues for taxes fell.', 'ratios.why': 'Two subsidiaries joined on 31 March 2025, so only this year carries their revenue and result.', 'ratios.why6': 'Purchases of the subsidiaries that joined on 31 March 2025 are in this year only.', 'ratios.why10': 'Not applicable: the group holds no investment beyond the associate, and no deposit.',
    },
  };
}

/* What the auditor of the group answers, and the Board of the parent in its own year. */
export function answers(two, n) {
  return {
    our_role: 'audit', is_public: true, is_listed: false, is_opc: false, is_dormant: false, is_startup: false, is_bank_or_insurance: false, special_act: false, holding_or_subsidiary: true, holding_or_subsidiary_of_public: false, has_group: true,
    paid_up_capital: L(1000), reserves_surplus: L(861.3256), turnover_prev_year: L(1200), turnover_latest_audited: L(1500), total_revenue: L(1500), max_borrowings_bank_fi: '0', max_borrowings_any: '0', report_on_standalone: true,
    board_approval_date: '2026-08-20', key_audit_matters: 'None', other_information: { status: 'nothing_to_report', words: '' }, s143_3_e_observations: 'None', directors_not_disqualified: true, s143_3_g_remark: 'None', managerial_remuneration: { status: 'compliant', words: '' },
    pending_litigation: 'none', foreseeable_losses: 'none', iepf_delay: 'none_due', funds_representation: 'ok', dividend: 'none', audit_trail: 'operated', ifc_opinion: 'unmodified', group_unaudited: 'no',
    partner_role: 'Partner', firm_name: 'Shah and Associates', firm_frn: '000000S', partner_name: 'Vikram Shah', membership_no: '000000', place: 'Bengaluru', report_date: '2026-08-21',
    agm_number: '36', highlights_note: 'None', state_of_affairs: `The Company deals in industrial goods. Revenue rose from ₹ 1,200.00 lakh to ₹ 1,500.00 lakh, of which ₹ 500.00 lakh came from sales to ${n.sub}. Profit after tax was ₹ 301.26 lakh, against ₹ 106.01 lakh last year.`, change_in_nature: { status: 'none', words: '' },
    dividend_recommended: 'The Board does not recommend a dividend, so that the profit stays in the business.', transfer_to_reserves: 'Nil', esop: { status: 'none', words: '' }, share_capital_note: 'The share capital did not change in the year.', material_changes: 'None', deposits_board: { status: 'none', words: '' },
    loans_guarantees_186: `The Company gave no loan, guarantee or security under section 186 in the year. Its investments in ${n.sub}, ${n.abroad} and Arcadia Fabrics Limited are given in the notes to the financial statements.`,
    related_party_aoc2: 'None', subsidiaries_jv: `${n.sub} and ${n.abroad} are subsidiaries, and Arcadia Fabrics Limited is an associate. No company became or ceased to be one of them in the year.`,
    energy_conservation: 'The offices and the warehouse were moved to LED lighting.', energy_sources: 'None in the year', energy_investment: 'Nil', technology_absorption: 'None', technology_benefits: 'None', technology_imported: 'None', rnd_spending: 'Nil', forex_earnings: '0', forex_outgo: '0', forex_earnings_py: '0', forex_outgo_py: '0',
    risk_management: 'The Board reviews the risks of supply, credit and currency every quarter and records what is done about each.', csr_applicable: false, director_changes: 'None', kmp_details: 'Raghav Menon, Managing Director; Nikhil Shenoy, Chief Financial Officer; Farida Mistry, Company Secretary. There was no change in the year.', board_meetings: '5',
    ifc_board_statement: 'The Company has internal financial controls that suit its size and its operations. No weakness of weight was found in the year.', audit_committee: 'The Company is not required to have an audit committee.', statutory_auditor_appointment: 'Shah and Associates, Chartered Accountants, FRN 000000S, 2022-23 to 2026-27', secretarial_auditor: 'Not applicable to the Company', internal_auditor: 'Not applicable to the Company', cost_records: 'The Company is not required to keep cost records.', frauds_reported: 'None', significant_orders: 'None', vigil_mechanism: 'Not applicable to the Company', posh: { status: 'none', words: '' }, maternity_benefit: true, annual_return_url: 'https://udaan.example/annual-return', secretarial_standards: true, ibc_proceedings: { status: 'none', words: '' }, one_time_settlement: { status: 'none', words: '' },
    chairman_name: 'Raghav Menon', chairman_designation: 'Managing Director', chairman_din: '00000001', board_signing: 'chair', board_place: 'Bengaluru', board_report_date: '2026-08-20',
  };
}

/* What stands in the square brackets of a policy, by its subject. */
export const methods = two => ({
  'group-goodwill': two ? ['their share of the net assets'] : ['tested for impairment at each balance sheet date and not amortised'],
  ppe: ['straight-line', 'a useful life of 10 years for plant and machinery. Schedule II to the Companies Act, 2013 gives 15 years; the management\'s technical estimate is shorter, because the plant runs in two shifts and was in use before the group bought it'],
  tax: [],
  inventory: ['weighted average'], employee: ['an actuarial valuation on the projected unit credit method'], grant: ['treated as deferred income and taken to income over the life of the asset'],
});

/* Runs in the page. Answers what is asked, table by table, and returns what has no answer. */
export const answer = (given, t) => `(async()=>{
  const y=S.y.id,given=${JSON.stringify(given)},T=${JSON.stringify(t)},open=new Set(),L=v=>String(Math.round(v*1e7)/100);
  const put=b=>api('do/fact',{year:y,...b}).catch(e=>open.add((b.key||Object.keys(b.cells)[0])+': '+e.message));
  for(let i=0;i<4;i++){
    await refresh();
    for(const a of S.y.asks.filter(a=>a.value===null||a.problem)){if(a.key==='note.policies'||(a.optional&&!(a.key in given)))continue;if(a.key in given)await put({key:a.key,value:given[a.key]});else open.add(a.key)}
    const all=S.y.pack.notes.flatMap(n=>n.tables||[]);
    for(const t of all.filter(t=>t.list&&!t.list.rows&&!t.id.startsWith('custom'))){if(T.lists[t.id])await put({key:t.list.key,value:T.lists[t.id]});else open.add('list '+t.id)}
    for(const t of all.filter(t=>!t.list&&!t.left_out)){
      const cells={};
      for(const c of t.rows.flatMap(r=>r.cells).filter(c=>c.fact&&(c.is==='words'?!c.text:c.line.cy===null||c.line.cy===0))){
        const k=c.fact.slice(2+t.id.length+1),dot=k.lastIndexOf('.'),row=k.slice(0,dot),col=k.slice(dot+1),of=T.cells[t.id];
        if(c.is==='words'){const w=T.words[t.id+'.'+k]??T.words[t.id+'.'+row]??(row.startsWith('why')?T.words[t.id+'.why']:undefined);if(w!==undefined)cells[c.fact]=w;else if(c.need)open.add('words '+c.fact);continue}
        if(!of){if(c.line.cy===null)open.add('table '+t.id);continue}
        const v=of[row],x=v===undefined?0:Array.isArray(v)?v[+col]??0:typeof v==='number'?v:v[col]??0;
        if(c.line.cy===null||x!==0)cells[c.fact]=typeof x==='string'?x:L(x);
      }
      if(Object.keys(cells).length)await put({cells});
    }
  }
  await refresh();const o=S.y.asks.filter(a=>(a.value===null&&!a.optional)||a.problem).map(a=>a.key+': '+a.label+' / '+a.why+' '+(a.problem||'')),t=S.y.pack.notes.flatMap(n=>n.tables||[]).filter(t=>!t.left_out&&(t.needed>0||t.problem)).map(t=>t.id+': '+t.problem+' '+t.rows.flatMap(r=>r.cells).filter(c=>c.need&&c.fact&&(c.is==='words'?!c.text:c.line.cy===null)).map(c=>c.fact));window.__open=[o,t];
  // A question that a later answer settled is no longer open.
  return [...open].filter(k=>!k.startsWith('why.')||S.y.asks.some(a=>a.key===k&&(a.value===null||a.problem)))})()`;

/* Runs in the page. One answer can bring up another question, so it asks again. */
export const answerReports = given => `(async()=>{
  const y=S.y.id,given=${JSON.stringify(given)},open=new Set();
  for(let i=0;i<4;i++)for(const q of (await api('reports/'+y)).questions.filter(q=>!q.answer)){
    if(q.key in given)await api('do/answers',{year:y,answers:{[q.key]:given[q.key]},source:'Files of the invented group'}).then(()=>open.delete(q.key)).catch(e=>open.add(q.key+': '+e.message));
    else open.add(q.key)}
  await refresh();return [...open]})()`;
