'use strict';
const CAT = { operating: 'Operating', investing: 'Investing', financing: 'Financing', income_taxes: 'Income taxes', discontinued: 'Discontinued' };
const VOTER = { R: 'Memory: firm rule', P: 'Memory: confirmed before', F: 'Code in the file', G: 'Knowledge: group in the books', L: 'Knowledge: Schedule III library', S: 'Similar names', A: 'Outside AI, a suggestion only' };
const MARK = { held: ['Needs you', 'r'], check: ['To check', 'o'], agreed: ['Agreed', 'o'], confirmed: ['Confirmed', 'g'] };
SCREENS.M1 = {
  title: 'Mapping', sub: 'Give each ledger its head in the statements. Agents propose and a person confirms',
  draw() {
    const y = S.y, all = y.ledgers, by = s => all.filter(l => s.includes(l.status)), off = noEdit();
    if (!all.length) return { body: closed() };
    const tabs = [{ id: 'open', t: 'Open', n: by(['held', 'check', 'agreed']).length }, { id: 'held', t: 'Needs you', n: by(['held']).length, hot: true }, { id: 'check', t: 'To check', n: by(['check']).length }, { id: 'agreed', t: 'Agreed', n: by(['agreed']).length }, { id: 'confirmed', t: 'Confirmed', n: by(['confirmed']).length }, { id: 'all', t: 'All', n: all.length }];
    if (!S.tab.M1 && !tabs[0].n) S.tab.M1 = 'all';
    const tab = tabOf(tabs), order = { held: 0, check: 1, agreed: 2, confirmed: 3 };
    const list = tab === 'open' ? by(['held', 'check', 'agreed']).sort((a, b) => order[a.status] - order[b.status]) : tab === 'all' ? all : by([tab]);
    if (!list.some(l => String(l.id) === S.sel.M1)) S.sel.M1 = list[0] && String(list[0].id);
    const votes = p => `<span class="vt">${Object.keys(VOTER).filter(k => k !== 'A' || S.state.office.settings.ai.mode !== 'off').map(k => { const v = p?.votes.find(x => x.agent === k); return `<i class="${!v ? 'n' : v.code === p.code ? 'y' : 'x'}" title="${VOTER[k]}">${k}</i>`; }).join('')}</span>`;
    const rows = list.map(l => `<tr data-row="${l.id}" class="${String(l.id) === S.sel.M1 ? 'sel' : ''}${S.tick.has(String(l.id)) ? ' tick' : ''}"><td class="rn">${all.indexOf(l) + 1}</td><td>${esc(l.name)}</td><td class="fo">${esc(l.group || '–')}</td><td class="num">${side(l.cy || l.py)}${l.cy ? '' : ' last year'}</td><td>${l.status === 'held' ? `<span class="susp">${esc((l.proposal?.hold || 'No proposal').split(':')[0])}</span>` : esc(l.head)}</td><td class="fo">${l.category ? (l.category_ask && l.status !== 'held' ? `<span class="susp">Fact needed</span>` : CAT[l.category]) : '–'}</td><td class="fo">${votes(l.proposal)}</td><td class="num fo">${l.proposal?.code ? l.proposal.score : '–'}</td><td>${dot(MARK[l.status][1])} ${MARK[l.status][0]}</td></tr>`);
    const agreed = by(['agreed']).length, held = by(['held']).length, cur = all.find(l => String(l.id) === S.sel.M1), n = S.tick.size;
    const one = cur && (n < 2) && !cur.code && cur.proposal?.code && cur.status !== 'held';
    const done = !off && !n && y.pack && tabs[0].n === 0;
    const cmd = done ? btn('See the balance sheet', 'go', { arg: 'F1', main: true }) + btn('Choose head', 'head') + more(btn('Run the agents again', 'rerun'), cur?.code && btn('Reopen this ledger', 'undo')) + why('Every ledger has its head') : btn(n > 1 ? `Confirm ${n} ticked` : 'Confirm this ledger', 'confirm', { main: true, off: off || (n > 1 || one ? '' : cur?.code ? 'Already confirmed' : 'Choose its head first') }) + (off ? '' : btn('Choose head', 'head') + more(agreed && btn(`Confirm ${agreed} agreed`, 'agreed'), btn('Run the agents again', 'rerun'), y.client.ai && S.state.office.settings.ai.mode !== 'off' && btn('Ask the AI adviser', 'ask'), cur?.code && btn('Reopen this ledger', 'undo'))) + (held > 1 && !off ? why(`The ${held} that need you are never confirmed together`) : '');
    return { tabs, tab, cmd, body: gridWrap('Mapping', table([['#', 40, 'num'], ['Ledger'], ['Group in the books', 230, '', true], ['Balance ₹', 165, 'num'], ['Schedule III head', 340], ['Ind AS 118', 110, '', true], ['Votes', 152, '', true], ['Score', 60, 'num', true], ['Status', 112]], rows), 'Ind AS 118, votes and scores are in full view', 'wrap'), side: cur ? detail(cur, off) : '' };
  },
  open: id => SCREENS.M1.edit(id),
  edit(id) { if (canEdit()) chooseHead([+id]); },
  on: {
    head: () => chooseHead(S.tick.size ? [...S.tick].map(Number) : [+S.sel.M1]),
    async use(code) { await confirmHeads([+S.sel.M1], code); },
    confirm() {
      const ids = S.tick.size ? [...S.tick].map(Number) : [+S.sel.M1];
      if (ids.length < 2) return confirmHeads(ids);
      dialog(`Confirm ${ids.length} ledgers`, '<p>Each gets the head the agents proposed for it. A ledger that needs you stops this, so confirm those on their own.</p>', 'Confirm', () => confirmHeads(ids));
    },
    agreed() {
      const list = S.y.ledgers.filter(l => l.status === 'agreed');
      dialog(`Confirm ${list.length} ledgers on which the agents agree`, `<p>You are confirming these heads as a person. Read down the list first.</p><div class="wrap">${table([['Ledger'], ['Balance ₹', 160, 'num'], ['Schedule III head', 330]], list.map(l => `<tr><td title="${esc(l.name)}">${esc(l.name)}</td><td class="num">${side(l.cy || l.py)}</td><td title="${esc(l.head)}">${esc(l.head)}</td></tr>`))}</div>`, 'Confirm all', () => act('confirm_agreed', {}, v => `${v.confirmed} ledgers confirmed`), true);
    },
    rerun: () => act('run', {}, 'The agents ran again. Confirmed heads were not touched'),
    ask: () => dialog('Ask the AI adviser', '<p>It is asked about the open ledgers on which the built-in agents are not sure. Names and numbers are replaced before they leave this computer, and amounts are never sent. Its answer is shown as one more vote. It cannot confirm a ledger or change a score.</p>', 'Ask', () => act('ai_suggest', {}, v => `${v.answered} of ${v.asked} answered${v.left ? `, ${v.left} not asked` : ''}${v.problem ? '. ' + v.problem : ''}`)),
    undo: () => act('unconfirm', { id: +S.sel.M1 }, 'Reopened'),
    category: (id, el) => act('category', { id: +id, category: el.value }, 'Category saved'),
  },
};
function detail(l, off) {
  const p = l.proposal, codes = [...new Set((p?.votes || []).map(v => v.code))];
  return part('Selected ledger', `<div class="src">${esc(l.name)}\nThis year ${side(l.cy)}\nLast year ${side(l.py)}${l.group ? '\nGroup: ' + esc(l.group) : ''}</div>${l.code ? `<div class="msg">${esc(l.head)}<br>Confirmed by ${esc(l.by)}</div>` : p?.hold ? `<div class="msg err">${esc(p.hold)}</div>` : ''}${p?.note && !l.code ? `<div class="msg warn">${esc(p.note)}</div>` : ''}${!l.code && !off ? `<div class="acts" style="flex-direction:column;align-items:stretch">${codes.slice(0, 3).map(c => btn(headName(c), 'use', { arg: c })).join('')}${btn('Choose another head', 'head')}</div>` : ''}`)
    + part('Votes', (p?.votes || []).map(v => `<div class="vote"><b>${VOTER[v.agent]}${v.agent === 'A' ? '' : ' · ' + v.score}</b><span>${esc(v.why)}</span><span>${esc(headName(v.code))}</span></div>`).join('') || '<p class="nt">No agent voted.</p>')
    + (l.category ? part('Ind AS 118 category', `<p class="nt">${esc(l.category_ask || l.category_why || '')}</p>${l.code && !off ? `<select data-change="category" data-arg="${l.id}" aria-label="Ind AS 118 category">${l.category_ask ? '<option selected disabled>Choose</option>' : ''}${Object.entries(CAT).map(([k, t]) => `<option value="${k}"${!l.category_ask && k === l.category ? ' selected' : ''}>${t}</option>`).join('')}</select>` : ''}`, !!l.category_ask) : '');
}
function chooseHead(ids) {
  const one = ids.length === 1 && S.y.ledgers.find(l => l.id === ids[0]);
  dialog(one ? 'Choose a head' : `Choose one head for ${ids.length} ledgers`, `<p>${one ? `${esc(one.name)}, ${side(one.cy || one.py)}` : 'All of them get the same head.'}</p>${headPicker('code', one ? one.code || '' : '')}`, 'Confirm head', async f => {
    if (!val(f, 'code')) throw new Error('Choose a head from the list');
    await confirmHeads(ids, val(f, 'code'));
  });
}
async function confirmHeads(ids, code) {
  // The next open ledger comes up by itself.
  const open = $$('.work tr[data-row]').map(r => +r.dataset.row), at = open.indexOf(ids[0]);
  const next = open.slice(at + 1).concat(open.slice(0, Math.max(0, at))).find(i => !ids.includes(i) && !S.y.ledgers.find(l => l.id === i)?.code);
  const v = await api('do/confirm', { year: S.y.id, ids, code: code || null });
  S.tick.clear();
  if (next) S.sel.M1 = String(next);
  await refresh();
  if (v.rule) dialog('Remember this for the firm?', `<p>The agents were not sure of this ledger. The memory agent can keep a rule:</p><div class="src">A ${v.rule.debit ? 'debit' : 'credit'} ledger with the words "${esc(v.rule.words)}"\nbelongs to ${esc(v.rule.head)}</div><p class="nt">It is used for every client from the next run. You can switch it off on the Agent run screen.</p>`, 'Keep the rule', async () => { await api('do/rule', { id: v.rule.id, accept: true }); await refresh(); say('Rule kept'); });
  else say(ids.length > 1 ? `${ids.length} ledgers confirmed` : 'Confirmed');
}
