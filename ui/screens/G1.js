'use strict';
/* What the run prepared. Each line does nothing until a person takes it, and the server checks that person as always. */
function prepared(p) {
  const off = noEdit(), g = p.gate;
  let kind = '';
  const rows = p.proposals.map((x, i) => `${x.kind === kind ? '' : `<tr class="hd sd"><td colspan="3">${esc(kind = x.kind)}</td></tr>`}<tr><td><b>${esc(x.title)}</b><br><span class="nay">${esc(x.why)}</span></td><td>${esc(x.agent)}</td><td class="num">${off ? '' : btn('Take it', 'take', { arg: i })} ${btn(`Open ${x.screen}`, 'go', { arg: x.screen })}</td></tr>`);
  const said = `<div style="padding:2px 20px 10px">${p.stale ? '<div class="msg warn">The figures changed after this was prepared. Choose Prepare again.</div>' : ''}<div class="msg">The next step for a person: ${esc(g.text)}${g.with === 'nobody' ? '' : `. It waits for the ${esc(g.with)}`}</div></div>`;
  const did = part('What the run did', `<ul class="lib">${p.steps.map(s => `<li><b>${esc(s.agent)}</b>: ${esc(s.job)}. ${esc(s.result)}</li>`).join('')}</ul>`);
  return { cmd: btn('Prepare again', 'prepare', { main: true, off }) + why('Proposals only. The program never confirms, posts, answers, signs or locks'), side: did,
    body: `<div class="stack">${said}${gridWrap('Prepared for you', table([['Proposal'], ['Agent', 150], ['', 190, 'num']], rows), `${p.taken ? `${p.taken} done since. ` : ''}Prepared ${esc(p.at)}, after a step of ${esc(p.by)}`, 'wrap')}</div>` };
}
function take(p) {
  // A list or an entry is read before it is saved, on the page that it has already.
  if (p.action === 'confirm_agreed') return SCREENS.M1.on.agreed();
  if (p.action === 'entry_save') return entryDialog(p.body.lines, p.body.narration);
  if (p.action === 'policy_save') {
    const x = S.y.policies.find(q => q.subject === p.body.subjects[0]);
    if (!x) throw new Error('The books no longer need this policy. Choose Prepare again');
    return dialog(x.title, `<p>${esc(x.text)}</p><p class="nay">Based on ${esc(x.source)}. To change the words, open N2.</p>`, 'Send to the reviewer', () => act(p.action, p.body, 'Sent to the reviewer'), true);
  }
  return act(p.action, p.body, { work_open: 'Opened on W2. Fill it in there', quote: 'Quoted', answers: 'Answer saved' }[p.action]);
}
SCREENS.G1 = {
  title: 'Agent run', sub: 'What each built-in agent read, what it found, and where the run stopped for a person',
  draw() {
    const rules = S.state.rules;
    // What the run held is settled once a person has answered it.
    const settled = s => s.state === 'waiting' && (s.agent === 'Guardrail agent' ? S.y.pack : s.agent === 'Knowledge agent' && S.y.pack && !S.y.ledgers.some(l => l.category_ask));
    const y = { ...S.y, steps: S.y.steps.map(s => settled(s) ? { ...s, state: 'done', result: s.result + '. Answered since' } : s) };
    if (!y.run) return { body: closed() || empty('No run yet', 'The agents start when a trial balance is accepted.') };
    const tabs = [{ id: 'run', t: 'This run', n: y.steps.length }, ...(y.prepared ? [{ id: 'prep', t: 'Prepared for you', n: y.prepared.proposals.length, hot: preparer() }] : []), { id: 'rules', t: 'Firm rules', n: rules.length, hot: rules.some(r => r.status === 'offered') }], tab = tabOf(tabs);
    if (tab === 'rules') return { tabs, tab, cmd: why('A rule votes for every client once a person accepts it. It never confirms a ledger'), body: gridWrap('Firm rules', table([['Words in the name'], ['Side', 80], ['Head', 380], ['Status', 110], ['By', 120], ['', 170]], rules.map(r => `<tr><td>${esc(r.words)}</td><td>${r.debit ? 'Debit' : 'Credit'}</td><td>${esc(r.head)}</td><td>${dot({ offered: 'o', accepted: 'g', rejected: 'r' }[r.status])} ${{ offered: 'Offered', accepted: 'In use', rejected: 'Off' }[r.status]}</td><td>${esc(r.by || '–')}</td><td>${preparer() ? (r.status === 'accepted' ? btn('Switch off', 'off', { arg: r.id }) : btn('Use it', 'on', { arg: r.id })) : ''}</td></tr>`)), '', 'wrap') };
    if (tab === 'prep') return { tabs, tab, ...prepared(y.prepared) };
    const st = { done: ['Done', 'g'], waiting: ['Needs you', 'r'], problem: ['Problem', 'r'] };
    const of = a => y.steps.filter(s => s.agent === a), worst = l => l.some(s => s.state !== 'done') ? 'r' : 'g';
    const node = (a, text, cls = '') => { const l = of(a); return `<div class="nd ${l.length ? cls : 'off'}"><b>${l.length ? dot(worst(l)) : ''} ${a.replace(' agent', '')}</b><span>${text}</span></div>`; };
    const lane = (t, ...n) => `<div class="lane"><small>${t}</small>${n.join('')}</div>`;
    const flow = `<div class="flow">${lane('1 · Intake', node('Intake agent', 'Reads and proves the balance'), node('Security agent', 'Screens the text'))}<em>→</em><div class="lane sw4"><small>2 · Swarm, working in parallel</small><div class="g4">${node('Memory agent', 'Rules and past years')}${node('Knowledge agent', 'Schedule III, Ind AS 118')}${node('File reader', 'Codes in the file')}${node('Name matcher', 'Close names')}<div class="nd off"><b>AI model</b><span>Off. Not needed</span></div></div></div><em>→</em>${lane('3 · Control', node('Evaluator', 'Holds disagreement'), node('Guardrail agent', 'Stops anything unsafe'))}<em>→</em>${lane('4 · Gate', node('Person', y.pack ? 'All confirmed' : 'Confirms every ledger', 'you'))}<em>→</em>${lane('5 · After the gate', node('Disclosure agent', 'Asks for facts'), node('Verifier agent', 'Checks everything twice'))}</div>`;
    const rows = y.steps.map((s, i) => `<tr><td class="rn">${i + 1}</td><td><b>${esc(s.agent)}</b></td><td>${esc(s.job)}</td><td>${esc(s.result)}</td><td>${dot(st[s.state][1])} ${st[s.state][0]}</td></tr>`);
    const n = y.stage;
    return { tabs, tab, cmd: (y.locked ? '' : btn(n.next, 'go', { arg: n.screen, main: true })) + (canEdit() ? btn('Run again', 'rerun') : '') + more(btn('Save the run record', 'record')) + why('The orchestrator sets the order. No agent can write to the books'), body: `<div class="gridwrap fp" data-full="Agent run" style="grid-template-rows:auto 1fr auto">${flow}<div class="grid wrap" style="border-top:1px solid var(--line)">${table([['#', 40, 'num'], ['Agent', 160], ['Job', 300], ['Result'], ['Status', 110]], rows)}</div><div class="fitnote"><span>Run ${y.run.no}, ${esc(y.run.at)}, started by ${esc(y.run.by)}</span></div>${fullBtn}</div>` };
  },
  on: {
    rerun: () => act('run', {}, 'The agents ran again'),
    record: () => download('run/' + S.y.id),
    prepare: () => act('prepare', {}, 'Prepared again. Nothing was confirmed or posted'),
    take: i => take(S.y.prepared.proposals[+i]),
    on: id => act('rule', { id: +id, accept: true }, 'The rule is in use from the next run'),
    off: id => act('rule', { id: +id, accept: false }, 'The rule is switched off'),
  },
};
