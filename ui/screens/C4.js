'use strict';
/* A group: the parent and its entities, added up into a year of its own. Each entity keeps its own year; what stands here says how it belongs. */
const RELATION = { parent: 'Parent', subsidiary: 'Subsidiary', associate: 'Associate', joint: 'Joint venture' };
const RATE = ['close', 'close_last', 'average', 'average_last', 'date', 'prior', 'before', 'source', 'fctr_before'];
const PAIR = { balance: 'Balance', trade: 'Billing', dividend: 'Dividend' };
const tickBox = (name, text, on) => `<label style="display:flex;flex-direction:row;gap:8px;align-items:center;margin:4px 0"><input type="checkbox" name="${name}" style="width:auto"${on ? ' checked' : ''}> ${esc(text)}</label>`;
const entity = id => S.y.group.parts.find(p => p.id === +id);
/* Typed rupees as paise. Empty stays empty, and nothing is guessed. */
const inPaise = (t, what = 'The amount') => {
  t = String(t ?? '').replace(/[,\s₹]/g, '');
  if (!t) return null;
  const m = /^(-?)(\d{1,13})(?:\.(\d{1,2}))?$/.exec(t);
  if (!m) throw new Error(`${what} is not an amount. Write rupees, such as 12,50,000`);
  return (m[1] ? -1 : 1) * (+m[2] * 100 + +(m[3] || '').padEnd(2, '0'));
};
/* The amount in one field of a dialog. What is wrong is told with the field's own label. */
const money4 = (f, k) => inPaise(val(f, k), f.elements[k].closest('label')?.firstChild.textContent.replace(/ ₹$/, '') || 'The amount');
const asTyped = v => v === null || v === undefined ? '' : (v < 0 ? '-' : '') + rs(v);
const amount = (k, v, more = '') => input(k, asTyped(v), `inputmode="decimal" ${more}`);
const foreign = p => p.currency && p.currency !== 'INR';
const byEquity = p => ['associate', 'joint'].includes(p.relation);
const ledgersOf = (p, kinds) => p.names.filter(n => kinds.includes(n[2]) && (n[1] || n[3])).map(n => [n[0], `${n[0]}, ${side(n[1])}`]);
SCREENS.C4 = {
  title: 'Group', sub: 'Consolidated statements: the parent and its entities, line by line, with every step drafted as an entry',
  draw() {
    const y = S.y, g = y.group, off = noEdit();
    if (S.file?.open && S.file.use === 'day') return matchView();
    if (!g.is) return {
      cmd: g.of ? btn('Open the group', 'open', { main: true, arg: g.of[0] }) : btn('Start a group', 'start', { main: true, off: preparer() ? g.may ? '' : 'Only the parent itself starts a group' : 'Only the preparer can change this' }),
      body: empty(g.of ? g.of[1] : 'This year is one company', g.of ? 'The group has a year of its own beside this one.' : 'If it has subsidiaries, associates or joint ventures, start a group here. The group becomes a client of its own beside this one. The statements of this company stay as they are.'),
    };
    const pairs = g.pairs, open = pairs.filter(p => p.off && (p.off.left[0] || p.off.left[1]) && !p.reason).length, steps = g.steps.filter(s => s.state !== 'posted').length, bad = g.parts.filter(p => ['changed', 'open', 'none'].includes(p.state)).length;
    const tabs = [{ id: 'who', t: 'Entities', n: g.needs.length + bad || g.parts.length, hot: g.needs.length + bad > 0 }, { id: 'rates', t: 'Rates' }, { id: 'pairs', t: 'Between entities', n: g.offers.length + open || pairs.length, hot: g.offers.length + open > 0 }, { id: 'steps', t: 'Adjustments', n: steps, hot: steps > 0 }, { id: 'sheet', t: 'Worksheet' }], tab = tabOf(tabs);
    const add = btn(g.in_step && !bad ? 'Added up' : 'Add up the group', 'sum', { main: true, off: off || (g.parts.length < 2 ? 'Add the entities first' : g.parts.some(p => p.state === 'none') ? 'An entity has no trial balance for this year yet' : g.in_step && !g.parts.some(p => p.state === 'changed') ? 'The year already carries these figures' : '') });
    return { tabs, tab, ...TABS4[tab](g, off, add) };
  },
  on: {
    ...MATCH,
    open: id => openYear(+id, 'C4'),
    async start() { const v = await api('do/group_new', { parent_year: S.y.id }); S.state = await api('state'); await openYear(v.year, 'C4'); say('The group is open. Add its entities'); },
    async sum() { const v = await act('group_add_up'); say(v.needs ? `Added up. ${v.needs} facts are still missing for the entries` : `Added up, ${v.drafted} entries drafted`); },
    draft: () => act('group_draft', {}, v => `${v.drafted} entries drafted`),
    /* The reviewer reads the steps on this screen and posts them together; each is still an entry of its own. */
    async post() { const l = S.y.entries.filter(e => e.status === 'draft'); for (const e of l) await api('do/entry_post', { year: S.y.id, id: e.id }); await refresh(); say(`${l.length} entries posted`); },
    step: k => { const s = S.y.group.steps.find(x => x.key === k); dialog(s.title, `<p>${esc(s.narration || 'The facts changed, so this entry is taken back.')}</p>${s.lines ? table([['Ledger'], ['This year ₹', 170, 'num'], ['Last year ₹', 170, 'num']], s.lines.map(l => `<tr><td>${esc(l.name)}</td><td class="num">${l.cy ? side(l.cy) : '–'}</td><td class="num">${l.py ? side(l.py) : '–'}</td></tr>`)) : ''}${(s.working || []).length ? `<h3 class="eh">How it is worked out</h3><table class="legs">${s.working.map(w => `<tr>${w.flat().map((c, i) => `<td${i ? ' class="num"' : ''}>${esc(typeof c === 'number' ? rs(c) : c)}</td>`).join('')}</tr>`).join('')}</table>` : ''}`, '', null, true); },
    add() {
      const g = S.y.group, can = g.more.filter(m => !m.why_not), no = g.more.filter(m => m.why_not);
      dialog('Add an entity', `<div class="form">${group('What it is', seg('what', [['client', 'A company open here'], ['pack', 'A company abroad'], ['associate', 'Associate'], ['joint', 'Joint venture']], can.length ? 'client' : 'pack').replaceAll('type="radio"', 'type="radio" data-change="what"'))}
        <div class="f full" data-what="client">${can.length ? can.map(m => `${tickBox('y' + m.year, m.name + (m.pack ? ', ' + m.pack : ''), true)}`).join('') : '<p>No other company of this year and format is ready. Open it on C1, read its trial balance and confirm its heads.</p>'}${no.map(m => `<p class="nt">${esc(m.name)} ${esc(m.why_not)}</p>`).join('')}</div>
        <div class="f full" data-what="named" hidden>${field('Name', input('name', '', 'maxlength="160"'))}<div data-what="pack">${field('Currency of its books', input('currency', '', 'maxlength="3" placeholder="USD"'), false, 'It opens as a reporting pack. Read its trial balance there in this currency, confirm the heads, then add it here.')}</div></div></div>`, 'Add', async f => {
        const what = pick(f, 'what');
        if (what === 'client') {
          const l = can.filter(m => val(f, 'y' + m.year));
          if (!l.length) throw new Error('Choose a company');
          for (const m of l) await api('do/group_part_add', { year: S.y.id, part_year: m.year });
          await refresh(); return say(`${l.length} added`);
        }
        if (what === 'pack') { const v = await api('do/group_pack_new', { year: S.y.id, name: val(f, 'name'), currency: val(f, 'currency') }); S.state = await api('state'); await openYear(v.year, 'C2'); return say('Read its trial balance in its own currency'); }
        await act('group_part_add', { name: val(f, 'name'), relation: what }, 'Added. Now fill in its facts');
      }, true);
      if (!can.length) SCREENS.C4.on.what(0, { value: 'pack', closest: s => $('.dlg') });
    },
    what: (_, el) => { const f = el.closest('form') || $('.dlg'), v = el.value; $('[data-what="client"]', f).hidden = v !== 'client'; $('[data-what="named"]', f).hidden = v === 'client'; $('[data-what="pack"]', f).hidden = v !== 'pack'; },
    edit: id => editEntity(entity(id)),
    day: id => dayDialog(entity(id)),
    dayfile: id => { const p = entity(id); pickFile(TB_FILES, x => openFile(x, 'day', { id: p.id, branch: p.name })); },
    rate: id => rateDialog(entity(id)),
    drop: id => dialog('Take the entity out', `<p>${esc(entity(id).name)} leaves the group, with its pairs. Its own year stays as it is.</p>`, 'Take out', () => act('group_part_drop', { id: +id }, 'Taken out')),
    accept: id => askReason('Accept without a signature', `${entity(id).name} is not signed and locked. The figures of today are used, and the acceptance ends when they change.`, 'Accept', reason => act('group_unlocked_ok', { id: +id, reason }, 'Accepted')),
    part: id => openYear(+id),
    startone: id => startEntity(entity(id)),
    need(i) {
      const n = S.y.group.needs[i], p = entity(n.part) || S.y.group.parts[0];
      if (n.field === 'gain') return gainDialog(S.y.group.gains.find(x => n.says.includes(x.title)) || {});
      if (n.field === 'pair') { S.tab.C4 = 'pairs'; return draw(); }
      if (n.field === 'rows') return p.of_year ? openYear(p.of_year, 'C2') : p.last_year ? startEntity(p) : say(`${p.name} has no year before this one. Open its year on C1`, true);
      if (n.field === 'at') return p.at_open.length ? headsDialog(p) : SCREENS.C4.on.dayfile(p.id);
      if (n.field === 'equity') return dayDialog(p);
      if (RATE.includes(n.field) && foreign(p)) return rateDialog(p, n.field);
      editEntity(p, n.field);
    },
    take: i => { const { kind, a, a_ledger, b, b_ledger } = S.y.group.offers[i]; return act('group_item_save', { kind: 'pair', data: { kind, a, a_ledger, b, b_ledger } }, 'Paired'); },
    async takeall() { for (const { kind, a, a_ledger, b, b_ledger } of S.y.group.offers) await api('do/group_item_save', { year: S.y.id, kind: 'pair', data: { kind, a, a_ledger, b, b_ledger } }); await refresh(); say('Paired'); },
    undo: id => act('group_item_drop', { id: +id }, 'Taken off'),
    explain(id) { const { off: _, ...p } = S.y.group.pairs.find(x => x.id === +id); dialog('Explain the difference', `<p>${esc(p.a_ledger)} and ${esc(p.b_ledger)}.</p><div class="form">${field('Explanation', `<textarea name="reason" maxlength="500" autofocus>${esc(p.reason)}</textarea>`, true, 'For example: paid on 31 March and received on 2 April.')}</div>`, 'Save', f => act('group_item_save', { id: p.id, kind: 'pair', data: { ...p, reason: val(f, 'reason') } }, 'Saved')); },
    pair() {
      const l = S.y.group.parts.filter(p => p.names.length), one = (k, n) => field(n, select(k, l.map(x => [x.id, x.name]), l[k === 'a' ? 0 : 1].id).replace('<select', '<select data-change="ledgers"')) + `<div data-of="${k}">${field('Ledger', select(k + '_ledger', ledgersOf(l[k === 'a' ? 0 : 1], ['bs', 'pl', 'invest'])))}</div>`;
      dialog('Pair two ledgers', `<div class="form">${group('What they are', seg('kind', [['balance', 'Balances with each other'], ['trade', 'Goods or services billed'], ['dividend', 'Dividend']], 'balance'))}${one('a', 'One entity')}${one('b', 'Other entity')}${field('Only this much of the first ledger ₹', amount('a_part'), false, 'Leave empty when the whole ledger is with the other entity. A credit is negative.')}${field('Only this much of the second ledger ₹', amount('b_part'))}${field('Explanation, if they do not cancel', input('reason', '', 'maxlength="500"'), true)}</div>`, 'Pair them', f => {
        const some = k => { const v = money4(f, k); return v === null ? null : [v, 0]; };
        return act('group_item_save', { kind: 'pair', data: { kind: pick(f, 'kind'), a: +val(f, 'a'), a_ledger: val(f, 'a_ledger'), b: +val(f, 'b'), b_ledger: val(f, 'b_ledger'), a_part: some('a_part'), b_part: some('b_part'), reason: val(f, 'reason') } }, 'Paired');
      }, true);
    },
    ledgers: (_, el) => { $(`[data-of="${el.name}"]`, el.closest('form')).innerHTML = field('Ledger', select(el.name + '_ledger', ledgersOf(entity(el.value), ['bs', 'pl', 'invest']))); },
    holds: (_, el) => { $('[data-of="holds"]', el.closest('form')).innerHTML = field('Ledger that still holds it', select('ledger', ledgersOf(entity(el.value), ['bs']))); },
    gain: id => gainDialog(S.y.group.gains.find(x => x.id === +id) || {}),
    leave: () => dialog('An entity left out', `<div class="form">${field('Name', input('name', '', 'maxlength="160" autofocus'))}${field('Why it is not consolidated', '<textarea name="reason" maxlength="500"></textarea>', true, 'The reason is printed in the notes.')}</div>`, 'Save', f => act('group_item_save', { kind: 'out', data: { name: val(f, 'name'), reason: val(f, 'reason') } }, 'Saved')),
    aoc: () => { const a = S.y.group.answers, T = (k, l) => field(l, input(k, a[k] || '', 'maxlength="500"'), true); dialog('For Form AOC-1', `<p>Names, or None.</p><div class="form">${T('subs_idle', 'Subsidiaries that have not commenced operations')}${T('subs_sold', 'Subsidiaries liquidated or sold in the year')}${T('others_idle', 'Associates and joint ventures that have not commenced operations')}${T('others_sold', 'Associates and joint ventures liquidated or sold in the year')}</div>`, 'Save', f => act('group_item_save', { kind: 'answers', data: Object.fromEntries(['subs_idle', 'subs_sold', 'others_idle', 'others_sold'].map(k => [k, val(f, k)])) }, 'Saved')); },
    smc: (_, el) => act('group_item_save', { kind: 'answers', data: { smc: el.value } }, 'Saved'),
    last: (_, el) => { S.last4 = el.value === '1'; draw(); },
  },
};
const TABS4 = {
  who(g, off, add) {
    const state = p => `${dot({ signed: 'g', accepted: 'g', typed: 'g', open: 'o', none: 'o', changed: 'r' }[p.state])} ${esc(p.says || { signed: 'Signed and locked', accepted: 'Accepted by the reviewer', typed: 'Facts typed here' }[p.state] || '')}`;
    const about = p => [RELATION[p.relation], p.share && p.relation !== 'parent' ? `${p.share} %` : '', p.acquired ? `since ${p.acquired}` : '', foreign(p) ? `books in ${p.currency}` : ''].filter(Boolean).join(', ');
    const rows = g.parts.map(p => `<tr><td><b>${esc(p.name)}</b><br><span class="nay">${esc(about(p))}</span></td><td>${state(p)}</td><td class="num">${p.of_year ? btn('Open', 'part', { arg: p.of_year }) : p.last_year && preparer() && !S.y.locked ? btn(`Start ${fy(S.y.year_end)}`, 'startone', { arg: p.id }) : ''} ${off ? '' : `${btn('Facts', 'edit', { arg: p.id })} ${p.relation === 'parent' ? '' : btn('Remove', 'drop', { arg: p.id })}`}${p.state === 'open' && !preparer() && !S.y.locked ? btn('Accept', 'accept', { arg: p.id }) : ''}</td></tr>`);
    const out = g.left_out.map(x => `<tr><td><b>${esc(x.name)}</b></td><td>Left out: ${esc(x.reason)}</td><td class="num">${off ? '' : btn('Undo', 'undo', { arg: x.id })}</td></tr>`);
    // One line for each entity, with everything that is asked about it. The rates have a dialog of their own.
    const missing = Object.values(g.needs.reduce((m, n, i) => {
      const p = entity(n.part), rate = RATE.includes(n.field) && p && foreign(p), t = p && n.says.startsWith(p.name + ': ') ? n.says.slice(p.name.length + 2) : n.says;
      (m[`${n.part}/${rate ? 'rate' : ['gain', 'pair', 'equity', 'at', 'rows'].includes(n.field) ? n.field + i : ''}`] ??= [p ? p.name + (rate ? ', rates' : '') : 'The group', []])[1].push({ t, i });
      return m;
    }, {}));
    const said = (cls, l) => l.length ? `<div class="msg ${cls}">${l.join('')}</div>` : '';
    const smc = S.y.kind !== 'div1' ? '' : `<div class="bar"><span class="nt">Is the parent a small and medium-sized company under the Companies (Accounting Standards) Rules, 2021? If not, AS 17 asks for segments</span> ${seg('smc', [['yes', 'Yes'], ['no', 'No']], g.answers.smc || '', !!off).replaceAll('type="radio"', 'type="radio" data-change="smc"')}</div>`;
    return {
      cmd: add + btn('Add an entity', 'add', { off }) + more(off ? '' : btn('An entity left out', 'leave'), off ? '' : btn('For Form AOC-1', 'aoc')),
      body: `<div class="pagebody">${said('err', g.refused.map(x => `<div>${esc(x)}</div>`))}${said('warn', missing.length ? ['<b>Still missing</b>', ...missing.map(([who, l]) => `<div style="margin-top:6px"><b>${esc(who)}</b>: ${esc(l.map(x => x.t).join('; '))} ${off ? '' : `<button class="tb" data-act="need" data-arg="${l[0].i}">Give ${l.length > 1 ? 'them' : 'it'}</button>`}</div>`)] : [])}${smc}<h3 class="eh">Entities</h3>${table([['Entity'], ['Figures', 230], ['', 300, 'num']], [...rows, ...out])}<p class="nt">The figures of an entity come from its own year. When that year changes, the group says so and cannot be signed until it is added up again.</p></div>`,
    };
  },
  rates(g, off, add) {
    const l = g.parts.filter(foreign);
    if (!l.length) return { cmd: add, body: empty('No entity keeps its books in another currency', 'Rates are asked for here when a company abroad is added.') };
    const r = (p, k) => esc(p.rates[k] || '–');
    return { cmd: add, body: gridWrap('Rates', table([['Entity'], ['Closing', 90, 'num'], ['Average', 90, 'num'], ['Closing last year', 130, 'num'], ['Average last year', 130, 'num'], ['Day it joined', 110, 'num'], ['Source', 200], ['', 90, 'num']], l.map(p => `<tr><td><b>${esc(p.name)}</b><br><span class="nay">₹ for one ${esc(p.currency)}</span></td>${['close', 'average', 'close_last', 'average_last', 'date'].map(k => `<td class="num">${r(p, k)}</td>`).join('')}<td>${esc(p.rates.source)}</td><td class="num">${off ? '' : btn('Change', 'rate', { arg: p.id })}</td></tr>`)), 'Assets and liabilities at the closing rate, income and expenses at the average rate, equity at the rate of its day. What is left is the translation difference', 'wrap') };
  },
  pairs(g, off, add) {
    const one = (id, l, v) => `<b>${esc(l)}</b><br><span class="nay">${esc(entity(id)?.name || '')}${v === undefined ? '' : ', ' + side(v)}</span>`;
    const mine = g.pairs.map(p => { const o = p.off, left = o ? o.left[0] || o.left[1] : 0; return `<tr><td>${dot(!o ? 'r' : left ? p.reason ? 'o' : 'r' : 'g')} ${PAIR[p.kind]}</td><td>${one(p.a, p.a_ledger, o?.amounts[0]?.[0] ?? o?.amounts[0])}</td><td>${one(p.b, p.b_ledger, o?.amounts[1]?.[0] ?? o?.amounts[1])}</td><td class="num">${left ? side(left) : 'None'}</td><td>${p.reason ? esc(p.reason) : left ? '<span class="susp">Needs an explanation</span>' : ''}</td><td class="num">${off ? '' : `${left ? btn(p.reason ? 'Change' : 'Explain', 'explain', { arg: p.id }) : ''} ${btn('Undo', 'undo', { arg: p.id })}`}</td></tr>`; });
    const offered = g.offers.map((p, i) => `<tr><td><span class="nay">Offered</span><br>${PAIR[p.kind]}</td><td>${one(p.a, p.a_ledger, p.amounts[0])}</td><td>${one(p.b, p.b_ledger, p.amounts[1])}</td><td class="num">${p.left ? side(p.left) : 'None'}</td><td></td><td class="num">${off ? '' : btn('Pair them', 'take', { arg: i })}</td></tr>`);
    return { cmd: add + (g.offers.length > 1 && !off ? btn(`Pair all ${g.offers.length} offered`, 'takeall') : btn('Pair two ledgers', 'pair', { off })) + (g.offers.length > 1 && !off ? more(btn('Pair two ledgers', 'pair')) : ''), body: gridWrap('Between entities', table([['Kind', 100], ['One side'], ['Other side'], ['Difference ₹', 150, 'num'], ['Explanation'], ['', 170, 'num']], [...offered, ...mine]), 'A difference is never written off. It becomes a ledger of its own, and a person gives it its head on M1', 'wrap') };
  },
  steps(g, off, add) {
    const word = { open: ['r', 'Not drafted'], changed: ['r', 'Changed since'], draft: ['o', 'Waits for the reviewer'], posted: ['g', 'Posted'] };
    const rows = g.steps.map(s => `<tr><td><button class="tb" data-act="step" data-arg="${esc(s.key)}">${esc(s.title)}</button></td><td class="num">${s.lines ? rs(s.lines.reduce((a, l) => a + Math.max(0, l.cy), 0)) : ''}</td><td>${dot(word[s.state][0])} ${word[s.state][1]}</td></tr>`);
    const gains = g.gains.map(x => `<tr><td><b>${esc(x.title)}</b><br><span class="nay">${esc(entity(x.seller)?.name || '')} to ${esc(entity(x.buyer)?.name || '')}</span></td><td>${esc(x.ledger)}</td><td class="num">${x.open ? '<span class="susp">Missing</span>' : rs(x.amount[0])}</td><td class="num">${rs(x.amount[1])}</td><td class="num">${off ? '' : `${btn('Change', 'gain', { arg: x.id })} ${btn('Remove', 'undo', { arg: x.id })}`}</td></tr>`);
    const proofs = g.proofs.map(p => `<tr><td>${esc(p.label)}</td><td>${dot(p.ok ? 'g' : 'r')} ${esc(p.says)}</td></tr>`), some = g.steps.some(s => ['open', 'changed'].includes(s.state)), wait = S.y.entries.filter(e => e.status === 'draft').length;
    const main = preparer() ? some && g.in_step ? btn('Draft the entries', 'draft', { main: true, off: off || (g.needs.length ? `${g.needs.length} facts are still missing` : '') }) : add : btn(`Post all ${wait} drafts`, 'post', { main: true, off: S.y.locked ? 'The year is locked' : wait ? '' : 'No draft waits' });
    return { cmd: main + btn('Profit inside the group', 'gain', { off }), body: `<div class="pagebody"><h3 class="eh">Entries of the consolidation</h3>${table([['Step'], ['Amount ₹', 160, 'num'], ['State', 200]], rows)}<h3 class="eh">Profit still inside the group</h3>${table([['What was sold'], ['Held in', 180], ['This year ₹', 130, 'num'], ['Last year ₹', 130, 'num'], ['', 180, 'num']], gains)}<h3 class="eh">Proofs</h3>${table([['What must agree', 330], ['Result']], proofs)}</div>` };
  },
  sheet(g, off, add) {
    const rows = S.last4 ? g.sheet_last : g.sheet, cols = [...g.cols, 'Between entities', 'Entries', 'Group'];
    if (!rows.length) return { cmd: add, body: empty('Nothing to add up yet', 'Add the entities and their facts first.') };
    let was = null;
    const body = rows.map(r => { const h = r.head || 'No head yet, M1'; const top = h !== was ? `<tr class="gh"><td colspan="${cols.length + 1}"><b>${esc(h)}</b></td></tr>` : ''; was = h; return `${top}<tr><td>${esc(r.name)}</td>${r.cells.map(v => `<td class="num">${v ? side(v) : '–'}</td>`).join('')}</tr>`; });
    const sum = cols.map((_, i) => rows.reduce((a, r) => a + r.cells[i], 0));
    return { cmd: add, body: `<div class="stack"><div class="bar">${seg('last', [['0', 'This year'], ['1', 'Last year']], S.last4 ? '1' : '0').replaceAll('type="radio"', 'type="radio" data-change="last"')}</div><div class="grid"><div class="fp pagebody" data-full="Worksheet" style="overflow:visible">${fullBtn}<h3 class="eh">In rupees, with the posted entries. A draft is not in it yet</h3><div class="scrollx"><table class="legs eg rtab"><tr class="hd"><td style="min-width:220px">Ledger, ₹</td>${cols.map(c => `<td class="num" style="white-space:normal;min-width:120px">${esc(c)}</td>`).join('')}</tr>${body.join('')}<tr class="t"><td>Sum, which must be nil</td>${sum.map(v => `<td class="num">${v ? side(v) : 'Nil'}</td>`).join('')}</tr></table></div></div></div></div>` };
  },
};
/* ---------- facts of one entity ---------- */
const focusOn = (f, k) => { const e = k && f.elements[k]; if (e) { e.focus(); e.scrollIntoView({ block: 'center' }); } };
function editEntity(p, at) {
  if (p.relation === 'parent') return dialog(p.name, `<div class="form">${field('CIN', input('cin', p.cin, 'maxlength="30"'))}${field('Remarks of its auditor under CARO', `<textarea name="caro" maxlength="1000">${esc(p.caro)}</textarea>`, true, 'Clause and remark from the report on the parent alone, or none.')}</div>`, 'Save', f => act('group_part_save', { id: p.id, data: { cin: val(f, 'cin'), caro: val(f, 'caro') } }, 'Saved'));
  const eq = byEquity(p), parent = S.y.group.parts[0], own = ledgersOf(parent, ['invest']), T = (k, label, hint, more = 'maxlength="300"') => field(label, input(k, p[k], more), false, hint);
  const f = dialog(p.name, `<div class="form">${T('share', 'Share of the group, %', 'For example 80')}${T('share_last', 'Share last year, %', 'Empty when it was the same')}${T('acquired', 'Joined on', 'dd-mm-yyyy')}${T('country', 'Country')}
    ${T('control', eq ? 'Influence rests on' : 'Control rests on', eq ? 'For example: 30 % of the votes' : 'For example: 80 % of the votes')}${T('policy', 'Differences in accounting policy', 'Write none and why, or what an entry corrects')}
    ${group('Ledger of the parent that holds the investment', own.map(([n, t], i) => `${tickBox('inv' + i, t, p.invest.includes(n))}`).join('') || '<p>The parent has no ledger under investments.</p>')}
    ${eq ? `${field('Net assets on the day it joined ₹', amount('net', p.net), false, 'All of it, not the share')}${field('Profit after tax this year ₹', amount('profit', p.profit[0]), false, 'All of it. A loss is negative')}${field('Profit after tax last year ₹', amount('profit_last', p.profit[1]))}${field('Other comprehensive income this year ₹', amount('oci', p.oci[0]))}${field('Other comprehensive income last year ₹', amount('oci_last', p.oci[1]))}${field('Dividend the parent received this year ₹', amount('received', p.received[0]))}${field('Dividend received last year ₹', amount('received_last', p.received[1]))}${field('Ledger with the dividend', select('received_in', [['', 'None'], ...ledgersOf(parent, ['pl'])], p.received_in))}${field('Share of results before last year ₹', amount('before', p.before), false, 'Since it joined, up to the start of last year')}` : `${field('Preference dividend to others this year ₹', amount('pref', p.pref[0]))}${field('Same, last year ₹', amount('pref_last', p.pref[1]))}`}
    ${T('year_end', 'Year end, if another', 'dd-mm-yyyy. Empty when it is that of the group')}${T('events', 'What happened between the two year ends')}
    ${field('Audited by', select('audited', [['', 'Choose'], ['ours', 'The auditor of the parent'], ['other', 'Another auditor'], ['unaudited', 'Not audited']], p.audited))}${T('auditor', 'Name of the other auditor')}${T('audit_date', 'Date of the other audit report', 'dd-mm-yyyy')}
    ${T('cin', 'CIN')}${T('activity', 'Business')}${field('Proposed dividend ₹', amount('proposed', p.proposed), false, 'For Form AOC-1')}${T('shares_held', 'Number of shares held', 'For Form AOC-1')}
    ${field('Remarks of its auditor under CARO', `<textarea name="caro" maxlength="1000">${esc(p.caro)}</textarea>`, true, 'Clause and remark, or none. Only for an Indian company to which the order applies.')}</div>${eq ? '' : `<p>${(btn('Equity and fair values on the day it joined', 'day', { arg: p.id }) + ' ' + btn('Trial balance of that day', 'dayfile', { arg: p.id })).replaceAll('<button', '<button type="button"')}${p.at_count ? ` <span class="nt">${p.at_count} ledgers read</span>` : ''}</p>`}`, 'Save', f => {
    const data = {};
    for (const k of ['share', 'share_last', 'acquired', 'country', 'control', 'policy', 'year_end', 'events', 'audited', 'auditor', 'audit_date', 'cin', 'activity', 'shares_held', 'caro']) data[k] = val(f, k);
    data.invest = own.filter((_, i) => val(f, 'inv' + i)).map(x => x[0]);
    const m = k => money4(f, k), z = k => m(k) ?? 0;
    data.proposed = m('proposed');
    if (eq) Object.assign(data, { net: m('net'), profit: [m('profit'), m('profit_last')], oci: [z('oci'), z('oci_last')], received: [z('received'), z('received_last')], received_in: val(f, 'received_in'), before: z('before') });
    else data.pref = [z('pref'), z('pref_last')];
    return act('group_part_save', { id: p.id, data }, 'Saved');
  }, true);
  focusOn(f, at);
}
function rateDialog(p, at) {
  const T = (k, label, hint) => field(label, input(k, p.rates[k], 'inputmode="decimal" maxlength="20"'), false, hint);
  const f = dialog(`Rates for ${p.name}`, `<p>₹ for one ${esc(p.currency)}, such as 84.25.</p><div class="form">${T('close', 'Closing rate, this year')}${T('average', 'Average rate, this year')}${T('close_last', 'Closing rate, last year')}${T('average_last', 'Average rate, last year', 'Only when it was in the group last year')}${T('date', 'Rate on the day it joined')}${T('prior', 'Rate for reserves earned before last year', 'After it joined. Only when it joined earlier')}${T('before', 'Closing rate at the start of last year', 'Only when it was in the group then')}${field('Exchange difference in equity at the start of last year ₹', amount('fctr_before', p.fctr_before), false, 'A credit is positive')}${field('Source', input('source', p.rates.source, 'maxlength="200"'), true, 'Where the rates come from, with their dates')}</div>`, 'Save', f => {
    const rates = {};
    for (const k of ['close', 'close_last', 'average', 'average_last', 'date', 'prior', 'before', 'source']) rates[k] = val(f, k);
    return act('group_part_save', { id: p.id, data: { rates, fctr_before: money4(f, 'fctr_before') } }, 'Saved');
  }, true);
  focusOn(f, at);
}
/* The entity's own new year, started from its last one. */
function startEntity(p) {
  dialog(`Start ${fy(S.y.year_end)} of ${p.name}`, `<p>Its ledgers go over with their heads, and its closing figures become last year's. Then read its new trial balance on C2, confirm what is new on M1, and add up the group here.</p>`, 'Start its year', async () => { const y = await api('do/year_next', { from: p.last_year }); S.state = await api('state'); await openYear(y.year, 'C2'); say(`Read the trial balance of ${p.name}`); });
}
/* Ledgers that only the trial balance of the day has. Each gets its head from a person. */
function headsDialog(p) {
  const heads = S.y.heads.map(h => [h.code, h.head]);
  dialog(`${p.name}: heads of the day it joined`, `<p>These ledgers are in the trial balance of ${esc(p.acquired || 'that day')} and not in that of this year. Give each its head.</p><div class="form">${p.at_open.map((l, i) => field(`${l[0]}, ${side(l[1])}`, select('h' + i, [['', 'Choose a head'], ...heads], ''), true)).join('')}</div>`, 'Save', f => {
    const at_codes = {};
    p.at_open.forEach((l, i) => { if (val(f, 'h' + i)) at_codes[l[0]] = val(f, 'h' + i); });
    if (!Object.keys(at_codes).length) throw new Error('Choose at least one head');
    return act('group_part_save', { id: p.id, data: {}, at_codes }, 'Saved');
  }, true);
}
/* Equity on the day, ledger by ledger, and what fair value adds to an asset. */
function dayDialog(p) {
  const funds = p.names.filter(n => n[2] === 'fund'), was = n => p.equity.find(e => e[0] === n)?.[1], cur = foreign(p) ? p.currency : '₹', ind = S.y.kind === 'div2', fair = ind ? [...p.fair, ['', '', null]].slice(0, 6) : [], assets = S.y.heads.filter(h => /_AS/.test(h.code)).map(h => [h.code, h.head]);
  dialog(`${p.name} on the day it joined`, `<p>Equity on ${esc(p.acquired || 'that day')}. Leave it empty when the company joined within these two years; its trial balances give it then.</p><div class="form">${funds.map((n, i) => field(`${n[0]}, ${cur}`, amount('e' + i, was(n[0])), false, i ? '' : 'A credit is positive')).join('')}</div>
    ${ind ? `<h3 class="eh">What fair value adds to an asset ₹</h3><div class="form">${fair.map((x, i) => `${field('Asset', input('fn' + i, x[0], 'maxlength="160"'))}${field('Head', select('fh' + i, [['', 'Choose'], ...assets], x[1]))}${field('Added ₹', amount('fa' + i, x[2]))}`).join('')}${field('Interest of others at fair value ₹', amount('nci_fair', p.nci_fair), true, 'Only when the group chose fair value under Ind AS 103. Empty means their share of net assets.')}</div><p class="nt">A fair value on an asset that wears out also needs more depreciation and deferred tax after that day. Draft them as entries on M2.</p>` : '<p class="nt">AS 21, paragraph 13, sets the cost against the equity in the books of that day, so fair values are not asked for.</p>'}`, 'Save', f => {
    const equity = funds.map((n, i) => [n[0], money4(f, 'e' + i)]).filter(x => x[1] !== null), values = fair.map((_, i) => [val(f, 'fn' + i), val(f, 'fh' + i), money4(f, 'fa' + i)]).filter(x => x[0] || x[1] || x[2] !== null);
    if (values.some(x => !x[0] || !x[1] || x[2] === null)) throw new Error('Give the name, the head and the amount of each asset');
    return act('group_part_save', { id: p.id, data: { equity, fair: values, nci_fair: ind ? money4(f, 'nci_fair') : null } }, 'Saved');
  }, true);
}
function gainDialog(x) {
  const l = S.y.group.parts.filter(p => p.names.length), a = x.amount || [];
  if (l.length < 2) return say('Add the entities first', true);
  const buyer = entity(x.buyer) || l[1];
  dialog('Profit still inside the group', `<p>Goods or an asset that one entity sold to another at a profit, and that the buyer still holds.</p><div class="form">${field('What was sold', input('title', x.title || '', 'maxlength="160" autofocus'))}${field('Seller', select('seller', l.map(p => [p.id, p.name]), x.seller || l[0].id))}${field('Buyer', select('buyer', l.map(p => [p.id, p.name]), buyer.id).replace('<select', '<select data-change="holds"'))}<div data-of="holds">${field('Ledger that still holds it', select('ledger', ledgersOf(buyer, ['bs']), x.ledger))}</div>${field('Profit still inside, this year end ₹', amount('now', x.open ? null : a[0]))}${field('Profit inside, last year end ₹', amount('then', a[1]))}${field('Profit inside, start of last year ₹', amount('before', x.before))}${field('Tax rate of the seller, %', input('tax', x.tax || '', 'inputmode="decimal" maxlength="10"'), false, S.y.kind === 'div2' ? 'Ind AS 12 asks for deferred tax' : 'Not needed under AS 22')}</div>`, 'Save', f => {
    const now = money4(f, 'now');
    if (now === null) throw new Error('Enter how much profit is still inside at the end of this year, or 0');
    return act('group_item_save', { id: x.id || 0, kind: 'gain', data: { title: val(f, 'title'), seller: +val(f, 'seller'), buyer: +val(f, 'buyer'), ledger: val(f, 'ledger'), amount: [now, money4(f, 'then') ?? 0], before: money4(f, 'before') ?? 0, tax: val(f, 'tax') } }, 'Saved');
  }, true);
}
