// What the ten invented clients of entities.mjs say in words. A figure never stands here on its own: it comes from
// tests/files/v4/key.json, or it is one that no trial balance holds, such as a commitment.
const NO_LIABILITY = 'There are no contingent liabilities and no capital commitments at the end of either year.';
const share = 'There is one class of equity shares of ₹ 10 each. Each holder has one vote for each share, and a dividend in proportion to the shares held. In a winding up the holders receive what is left after all debts, in proportion to their shares.';
const LOANS = {
  // name of the ledger: nature, rate, repayment, security
  'Term loan - Krishna Valley Bank (cold storage)': ['Term loan', '9.40% a year, linked to the bank\'s rate', 'Quarterly instalments of ₹ 35.00 lakh until December 2030', 'First charge on the cold storage building and its plant'],
  'Current maturities of term loan - Krishna Valley Bank': ['Term loan, due within a year', '9.40% a year, linked to the bank\'s rate', 'Four quarterly instalments of ₹ 35.00 lakh', 'First charge on the cold storage building and its plant'],
  'Term loan - Agri Infra Finance Ltd': ['Term loan', '10.25% a year, fixed', 'Yearly instalments of ₹ 30.00 lakh until March 2029', 'Charge on the refrigerated vans'],
  'Current maturities of term loan - Agri Infra Finance Ltd': ['Term loan, due within a year', '10.25% a year, fixed', 'One instalment of ₹ 30.00 lakh in March', 'Charge on the refrigerated vans'],
  'Unsecured loan from director - Mr Basavaraj Patil': ['Loan from a director', 'Free of interest', 'Repayable after 31 March 2028', 'None'],
  'Cash credit - Krishna Valley Bank': ['Working capital', '9.75% a year, linked to the bank\'s rate', 'On demand, renewed each year', 'Charge on stock and trade receivables'],
  'Term loan - Deccan Mercantile Bank': ['Term loan', '8.90% a year, linked to the bank\'s rate', 'Quarterly instalments of ₹ 110.00 lakh until June 2033', 'First charge on the plant at Chakan'],
  'Current maturities of term loan': ['Term loan, due within a year', '8.90% a year, linked to the bank\'s rate', 'Four quarterly instalments of ₹ 110.00 lakh', 'First charge on the plant at Chakan'],
  'Working capital loan - Deccan Mercantile Bank': ['Working capital', '8.60% a year, linked to the bank\'s rate', 'On demand, renewed each year', 'Charge on stock and trade receivables'],
  'Term loan - Vaigai Bank (looms)': ['Term loan', '10.10% a year, linked to the bank\'s rate', 'Monthly instalments of ₹ 83,333 until October 2030', 'Charge on the power looms'],
  'Current maturities of term loan - looms': ['Term loan, due within a year', '10.10% a year, linked to the bank\'s rate', 'Twelve monthly instalments of ₹ 83,333', 'Charge on the power looms'],
  'Unsecured loan from director - Mrs Selvi Murugan': ['Loan from a director', 'Free of interest', 'Repayable after 31 March 2028', 'None'],
  'Cash credit - Vaigai Bank': ['Working capital', '10.60% a year, linked to the bank\'s rate', 'On demand, renewed each year', 'Charge on stock and trade receivables'],
  'Unsecured loan from director - Ms Leela Kurup': ['Loan from a director', 'Free of interest', 'Repayable after 31 March 2028', 'None'],
  'Vehicle loan - Cauvery Bank': ['Vehicle loan', '9.10% a year, fixed', 'Monthly instalments of ₹ 41,667 until January 2029', 'Charge on the car'],
  'Current maturities of vehicle loan': ['Vehicle loan, due within a year', '9.10% a year, fixed', 'Twelve monthly instalments of ₹ 41,667', 'Charge on the car'],
  'Term loan - Yamuna Co-operative Bank (godown)': ['Term loan', '9.80% a year, linked to the bank\'s rate', 'Monthly instalments of ₹ 1.00 lakh until May 2030', 'Charge on the godown'],
  'Term loan - instalments due within a year': ['Term loan, due within a year', '9.80% a year, linked to the bank\'s rate', 'Twelve monthly instalments of ₹ 1.00 lakh', 'Charge on the godown'],
  'Unsecured loan - Mr Harish Malhotra (relative)': ['Loan from a relative of the partners', 'Free of interest', 'Repayable after 31 March 2028', 'None'],
  'Cash credit - Yamuna Co-operative Bank': ['Working capital', '10.20% a year, linked to the bank\'s rate', 'On demand, renewed each year', 'Charge on stock and trade receivables'],
  'Boat loan - Zuari Bank': ['Term loan', '9.90% a year, linked to the bank\'s rate', 'Monthly instalments of ₹ 50,000 until November 2029', 'Charge on the service boat'],
  'Boat loan - instalments due within a year': ['Term loan, due within a year', '9.90% a year, linked to the bank\'s rate', 'Twelve monthly instalments of ₹ 50,000', 'Charge on the service boat'],
  'Loan from Mrs Maria Fernandes (relative)': ['Loan from a relative of the proprietor', 'Free of interest', 'Repayable after 31 March 2028', 'None'],
  'Overdraft - Zuari Bank': ['Working capital', '10.40% a year, linked to the bank\'s rate', 'On demand, renewed each year', 'Charge on stock and trade receivables'],
  'Secured loan - Nilgiri Gramin Bank (diagnostic block)': ['Term loan', '9.20% a year, linked to the bank\'s rate', 'Yearly instalments of ₹ 25.00 lakh until March 2031', 'Charge on the diagnostic block'],
  'Current maturities of secured loan - Nilgiri Gramin Bank': ['Term loan, due within a year', '9.20% a year, linked to the bank\'s rate', 'One instalment of ₹ 25.00 lakh in March', 'Charge on the diagnostic block'],
  'Loan from managing trustee - Dr Meenakshi Raman': ['Loan from a trustee', 'Free of interest', 'Repayable after 31 March 2028', 'None'],
};
const REGULATORY = {
  returns: 'The quarterly returns and statements of stock and receivables given to the bank agree with the books.', purpose: 'Every loan from a bank or a financial institution was used for the purpose for which it was taken.', charges: 'No charge and no satisfaction of a charge is waiting to be registered after the time allowed.',
  defaulter: 'No bank or other lender has declared the Company a wilful defaulter.', deeds: 'The title deeds of all immovable property are held in the name of the Company.', revalued: 'No property, plant and equipment was revalued in the year or in the year before.',
  lent: 'There are no such loans.', benami: 'No proceeding has been started or is pending against the Company for holding benami property.', struck: 'There was no dealing with a company whose name is struck off the register.', layers: 'The Company has no subsidiary, so the limit on layers does not arise.',
  schemes: 'No scheme of arrangement was approved in the year.', passed: 'No funds were advanced, lent or received for passing on to others through intermediaries.', undisclosed: 'No income was disclosed or surrendered in a tax assessment that is not in the books.', crypto: 'The Company did not deal in crypto currency or virtual currency.',
};
const SMC = 'Yes. The Company is a small and medium-sized company (SMC) as defined in the Companies (Accounting Standards) Rules, 2021, and follows the Accounting Standards as they apply to an SMC. It used the exemptions from AS 17 and from parts of AS 15, AS 19, AS 20, AS 28 and AS 29.';
// The cash flow statement and the note on related parties are given by some: then those exemptions were not used.
const MSME = (who, given = {}) => `Yes. The ${who} is a micro, small or medium-sized entity by the criteria of ICAI for entities that are not companies, and follows the Accounting Standards as they apply to it. It used the exemptions from ${given.used || 'AS 3, AS 17, AS 18, AS 20 and AS 24'}, and from parts of AS 10, AS 15, AS 19, AS 22, AS 26, AS 28 and AS 29.`;
const DIRECTOR = 'C. Sample, Director, 00000000', DATED = { company_as: '31-07-2026', company_indas: '28-05-2026', section8: '10-08-2026', company_small: '14-08-2026', llp: '14-08-2026', partnership: '28-08-2026', proprietorship: '31-08-2026', trust: '21-08-2026', npo: '07-08-2026', aop: '29-05-2026' };
const company = (first, second, more) => ({ sign: { first, second, cfo: 'None', cs: 'None' }, by: 'The Board of Directors', shares: share, size: SMC, contingent: NO_LIABILITY, ...more });
const other = (name, first, second, by, size, more) => ({ sign: { first, ...(second ? { second } : {}) }, by, size: MSME(size, more), contingent: NO_LIABILITY, ...more });

export const WORDS = {
  company_as: company(DIRECTOR, 'Basavaraj Patil, Director, 00000001', {
    corporate: 'Tungabhadra Agro Foods Private Limited is a private company incorporated in India under the Companies Act. It buys fruit from growers, and makes and sells frozen fruit and pulp in India and abroad. Its registered office is in Bengaluru. This is an invented client.',
    contingent: 'Contingent liabilities: guarantees given by the bank for the Company ₹ 50.00 lakh (last year ₹ 45.00 lakh), against the margin deposits in the note on cash and bank balances.\nCommitments: contracts for the second cold room still to be carried out, less advances, ₹ 38.00 lakh (last year ₹ 21.00 lakh).',
    owners: [['Basavaraj Patil', 0.6], ['C. Sample', 0.4]], control: 'Basavaraj Patil, who holds 60% of the equity shares. There is no holding company.',
    parties: [['Basavaraj Patil', 'Director, holds more than half of the shares'], ['C. Sample', 'Director and shareholder']], pay: { 'Basavaraj Patil': 0.6, 'C. Sample': 0.4 }, lender: 'Basavaraj Patil', csr: ['Books and a laboratory for a school at Tungabhadra', 'There is no shortfall'],
  }),
  company_indas: company('C. Sample, Managing Director, 00000000', 'Asha Example, Director, 00000001', {
    sign: { first: 'C. Sample, Managing Director, 00000000', second: 'Asha Example, Director, 00000001', cfo: 'E. Sample, Chief Financial Officer', cs: 'D. Sample, Company Secretary, A00000' },
    corporate: 'Sahyadri Rail Components Limited is a public company incorporated in India under the Companies Act. Its shares are not listed. It makes couplers, draft gear and wheel sets for railway wagons at Chakan, near Pune. Its registered office is in Bengaluru. This is an invented client.',
    contingent: 'Contingent liabilities: performance guarantees given by the bank for the Company ₹ 245.00 lakh (last year ₹ 220.00 lakh), against the margin money in the note on other bank balances.\nCommitments: contracts for the heat treatment line still to be carried out, less advances, ₹ 164.00 lakh (last year ₹ 212.00 lakh).',
    owners: [['Sahyadri Holdings Private Limited', 0.6], ['Deccan Wagon Investments Private Limited', 0.4]], control: 'Sahyadri Holdings Private Limited, the holding company, incorporated in India, which holds 60% of the equity shares. It is also the ultimate holding company.',
    parties: [['Sahyadri Holdings Private Limited', 'Holding company'], ['Deccan Wagon Investments Private Limited', 'Shareholder with significant influence'], ['C. Sample', 'Managing Director'], ['E. Sample', 'Chief Financial Officer'], ['D. Sample', 'Company Secretary'], ['Asha Example', 'Non-executive director'], ['F. Sample', 'Independent director'], ['G. Sample', 'Independent director']],
    // The managing director's pay is a ledger. The other two are within salaries. In rupees, both years.
    staff: [['E. Sample', 4860000, 4420000], ['D. Sample', 2140000, 1980000]], pay: { 'C. Sample': 1 }, fees: [['Asha Example', 160000, 140000], ['F. Sample', 200000, 180000], ['G. Sample', 200000, 160000]], csr: ['Digital classrooms in four schools near Chakan', 'There is no shortfall'],
    risks: {
      credit: 'Credit risk arises on trade receivables, on deposits and balances with banks, and on units of liquid mutual funds. Most customers are makers of wagons with terms of 30 to 60 days. Each has a credit limit that the Managing Director approves, and orders stop when a debt is more than six months late. The loss allowance is the expected loss over the whole life of the debts, from a matrix of the defaults of the last five years, adjusted for the orders that the railways are expected to place. A debt is taken as credit impaired when it is more than two years late or the customer is insolvent, and is written off when there is no prospect of recovery. The banks and funds have high ratings, and the expected loss on them is not material.',
      liquid: 'The Company forecasts its cash for the next twelve months every month. It keeps a working capital limit from its bank, liquid mutual funds and deposits, so that what falls due can be paid from its own operations and from the limit. The tables below give the payments by date, with interest.',
      market: 'Interest rate risk arises on borrowings, all of which follow the rate of the bank. The table on interest rates shows what a change of one point would do. The Company watches the rates and does not hedge them. Currency risk: sales, purchases and loans are in rupees, and no balance is in another currency. Price risk: a change of 1% in the value of the liquid mutual funds would change the profit before tax by ₹ 11.20 lakh (last year ₹ 8.50 lakh).',
    },
    warranty: 'Wheel sets and couplers are sold with a warranty of 24 months. The provision is the expected cost of repairs and replacements, from the claims of the last three years. It is expected to be used within the next two years. The number and the cost of claims are uncertain. No refund from a supplier is expected.',
    segments: ['The Managing Director looks at the results of the business as a whole when resources are given. It makes and sells components for railway wagons, so there is one operating segment.', { cy: ['Customer A', 0.31, 'Customer B', 0.14], py: ['Customer A', 0.29, 'Customer B', 0.15] }],
  }),
  company_small: company(DIRECTOR, 'Selvi Murugan, Director, 00000001', {
    corporate: 'Brightloom Textiles Private Limited is a private company incorporated in India under the Companies Act. It weaves grey fabric from cotton yarn, sells it, and weaves for others. Its registered office is in Bengaluru. This is an invented client.',
    owners: [['Selvi Murugan', 0.6], ['C. Sample', 0.4]], control: 'Selvi Murugan, who holds 60% of the equity shares. There is no holding company.',
    parties: [['Selvi Murugan', 'Director, holds more than half of the shares'], ['C. Sample', 'Director and shareholder']], pay: { 'Selvi Murugan': 0.6, 'C. Sample': 0.4 }, lender: 'Selvi Murugan',
    reasons: {
      'Debt-equity': 'The loss of the year reduced the equity, and the director lent more to the Company', 'Debt service': 'The year closed with a loss, while the instalments and the interest stayed much the same', 'Return on equity': 'The year closed with a loss, after a profit in the year before',
      'Trade payables': 'Purchases were lower, and suppliers were paid later than in the year before', 'Net profit': 'Sales fell, while wages, power and interest did not', 'Return on capital': 'The year closed with a loss, before interest as well',
    },
  }),
  section8: company(DIRECTOR, 'Leela Kurup, Director, 00000001', {
    corporate: 'Jeevanpath Skill Foundation is a private company limited by shares, licensed under section 8 of the Companies Act, 2013. It trains young people in trades such as welding and electrical work. It applies its surplus and its other income to that object and pays no dividend. Its registered office is in Bengaluru. This is an invented client.',
    shares: 'There is one class of equity shares of ₹ 10 each. Each holder has one vote for each share. The licence under section 8 does not allow a dividend. In a winding up, what is left goes to a company with similar objects or to the fund that the law names, and not to the holders.',
    owners: [['Leela Kurup', 0.6], ['C. Sample', 0.4]], control: 'Leela Kurup, who holds 60% of the equity shares. There is no holding company.',
    parties: [['Leela Kurup', 'Director, holds more than half of the shares'], ['C. Sample', 'Director and shareholder']], lender: 'Leela Kurup',
  }),
  llp: other('llp', 'Ananya Hegde, Designated Partner, 00000002', 'Farhan Qureshi, Designated Partner, 00000003', 'The partners', 'LLP', { used: 'AS 17, AS 20 and AS 24', corporate: 'Indiranagar Design Studio LLP is a limited liability partnership registered under the Limited Liability Partnership Act, 2008. It designs interiors, graphics and signage from its studio in Bengaluru. This is an invented client.',
    control: 'None. The partners decide together and no partner controls the LLP.',
    sharing: { ratio: 'Ananya Hegde 45%, Farhan Qureshi 35% and Tara D\'Souza 20%, by the LLP agreement. Losses are shared in the same way.', kept: 'All of the profit of both years after remuneration and interest. By clause 9 of the LLP agreement, profit stays in reserves to pay for the growth of the studio until the partners resolve to share it. Whatever is shared goes to the partners in the ratio above.' }, parties: [['Ananya Hegde', 'Designated partner'], ['Farhan Qureshi', 'Designated partner'], ["Tara D'Souza", 'Partner']], pay: { 'Ananya Hegde': 3600 / 8100, 'Farhan Qureshi': 2900 / 8100, "Tara D'Souza": 1600 / 8100 },
  }),
  partnership: other('partnership', 'Rohit Malhotra, Partner', 'Kavita Malhotra, Partner', 'The partners', 'firm', { corporate: 'Malhotra Hardware Stores is a partnership firm registered under the Indian Partnership Act, 1932. It sells hardware, tools, paints and sanitaryware. This is an invented client.', sharing: { ratio: 'Rohit Malhotra 60% and Kavita Malhotra 40%, by the partnership deed. Losses are shared in the same way.' } }),
  proprietorship: other('proprietorship', 'Anthony Fernandes, Proprietor', '', 'The proprietor', 'concern', { corporate: 'Fernandes Marine Supplies is the business of Anthony Fernandes, its sole proprietor. It sells and repairs marine engines, ropes and nets. These statements cover the business and not the other affairs of the proprietor. This is an invented client.' }),
  trust: other('trust', 'Dr Meenakshi Raman, Managing Trustee', 'K. Example, Trustee', 'The trustees', 'Trust', { used: 'AS 17, AS 18, AS 20 and AS 24', corporate: 'Shantivan Hospital Trust is a public charitable trust, registered under section 12AB of the Income-tax Act, 1961 and under the Foreign Contribution (Regulation) Act, 2010. It runs a charitable hospital. This is an invented client.' }),
  npo: other('npo', 'P. Example, President', 'S. Example, Secretary', 'The governing body', 'Society', { corporate: 'Himalaya Folk Arts Society is a society registered under the Societies Registration Act, 1860 and under section 12AB of the Income-tax Act, 1961. It keeps the folk arts of the hills alive through festivals, classes and a small museum. This is an invented client.' }),
  aop: other('aop', 'V. Example, President', 'T. Example, Treasurer', 'The managing committee', 'Association', { corporate: 'Palmgrove Apartment Owners Association is an association of the owners of an apartment block. It looks after the common areas for its members and collects maintenance charges from them. This is an invented client.' }),
};
for (const [k, w] of Object.entries(WORDS)) Object.assign(w, { date: DATED[k], loans: LOANS, regulatory: REGULATORY });

// The words in square brackets of a policy, in the order in which they are looked for.
export const methods = company => [
  [/\[straight line.*?\]/, 'straight line'], [/\[first in.*?\]/, 'weighted average'], [/\[the useful lives in Schedule II to.*?\]/, 'the useful lives in Schedule II to the Companies Act, 2013'], [/\[the useful.*?\]/, company ? 'the useful lives in Schedule II to the Companies Act, 2013' : 'the useful lives that the management expects'],
  [/\[an actuarial.*?\]/, 'an actuarial valuation'], [/\[fair value.*?\]/, 'fair value'], [/\[treated.*?\]/, 'treated as deferred income and taken to income over the life of the asset'], [/\[when they are received.*?\]/, 'when they are received'],
  [/\[charged to the fund.*?\]/, 'charged to the fund'], [/\[added to the fund.*?\]/, 'taken to the income and expenditure account'],
  [/\[say why: such as that the income.*?\]/, 'the income is exempt under sections 11 and 12 of the Income-tax Act, 1961 while the registration under section 12AB stands and the income is applied to the objects'],
  [/\[say why there is no tax.*?\]/, 'losses and depreciation brought forward from earlier years were more than the taxable income of last year, and this year closed with a loss'], [/\[say why there is no deferred tax.*?\]/, 'the unabsorbed losses and depreciation leave a deferred tax asset on the whole, and there is no virtual certainty of taxable income against which it can be set off'],
  [/\[say why: such as that the entity uses.*?\]/, 'the entity is a small entity by the criteria of ICAI and uses the exemption from that part of AS 22'],
  [/\[Say how gratuity.*?\]/, 'No employee has completed the years of service that entitle to gratuity, so nothing is provided for. Leave is taken within the year or paid for, and is an expense of that year.'],
];
// Why a ratio moved by more than a quarter, by the first words of the ratio.
export const REASONS = {
  'Current ratio': 'More cash and receivables are held at the year end, while dues to suppliers grew less', 'Debt-equity': 'Loans were repaid out of the profit of the year', 'Debt service': 'Profit grew while the instalments and the interest fell', 'Return on equity': 'The result of the year changed against an equity that grew by last year\'s result',
  'Inventory turnover': 'Sales changed more than the stock that is held for them', 'Trade receivables': 'Sales changed more than the dues of customers', 'Trade payables': 'Purchases changed more than the dues to suppliers', 'Net capital': 'Working capital grew more than sales, because the profit of the year was kept in the business',
  'Net surplus': 'Costs did not move in line with receipts in the year', 'Net profit': 'Costs did not move in line with sales in the year', 'Return on capital': 'The result of the year changed more than the capital employed', 'Return on investment': 'Deposits were made late in the year, so they earned for a few months only',
};
