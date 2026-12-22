'use strict';
SCREENS.G1 = {
  title: 'Agent run', sub: 'What each built-in agent read, what it found, and where the run stopped for a person',
  draw() {
    const rules = S.state.rules;
    // What the run held is settled once a person has answered it.
    const settled = s => s.state === 'waiting' && (s.agent === 'Guardrail agent' ? S.y.pack : s.agent === 'Knowledge agent' && S.y.pack && !S.y.ledgers.some(l => l.category_ask));
    const y = { ...S.y, steps: S.y.steps.map(s => settled(s) ? { ...s, state: 'done', result: s.result + '. Answered since' } : s) };
    if (!y.run) return { body: closed() || empty('No run yet', 'The agents start when a trial balance is accepted.') };
    const tabs = [{ id: 'run', t: 'This run', n: y.steps.length }, { id: 'rules', t: 'Firm rules', n: rules.length, hot: rules.some(r => r.status === 'offered') }], tab = tabOf(tabs);
    if (tab === 'rules') return { tabs, tab, cmd: why('A rule votes for every client once a person accepts it. It never confirms a ledger'), body: gridWrap('Firm rules', table([['Words in the name'], ['Side', 80], ['Head', 380], ['Status', 110], ['By', 120], ['', 170]], rules.map(r => `<tr><td>${esc(r.words)}</td><td>${r.debit ? 'Debit' : 'Credit'}</td><td>${esc(r.head)}</td><td>${dot({ offered: 'o', accepted: 'g', rejected: 'r' }[r.status])} ${{ offered: 'Offered', accepted: 'In use', rejected: 'Off' }[r.status]}</td><td>${esc(r.by || '–')}</td><td>${preparer() ? (r.status === 'accepted' ? btn('Switch off', 'off', { arg: r.id }) : btn('Use it', 'on', { arg: r.id })) : ''}</td></tr>`)), '', 'wrap') };
    const st = { done: ['Done', 'g'], waiting: ['Needs you', 'r'], problem: ['Problem', 'r'] };
    const of = a => y.steps.filter(s => s.agent === a), worst = l => l.some(s => s.state !== 'done') ? 'r' : 'g';
    const node = (a, text, cls = '') => { const l = of(a); return `<div class="nd ${l.length ? cls : 'off'}"><b>${l.length ? dot(worst(l)) : ''} ${a.replace(' agent', '')}</b><span>${text}</span></div>`; };
    const lane = (t, ...n) => `<div class="lane"><small>${t}</small>${n.join('')}</div>`;
    const flow = `<div class="flow">${lane('1 · Intake', node('Intake agent', 'Reads and proves the balance'), node('Security agent', 'Screens the text'))}<em>→</em><div class="lane sw4"><small>2 · Swarm, working in parallel</small><div class="g4">${node('Memory agent', 'Rules and past years')}${node('Knowledge agent', 'Schedule III, Ind AS 118')}${node('File reader', 'Codes in the file')}${node('Name matcher', 'Close names')}<div class="nd off"><b>AI model</b><span>Off. Not needed</span></div></div></div><em>→</em>${lane('3 · Control', node('Evaluator', 'Holds disagreement'), node('Guardrail agent', 'Stops anything unsafe'))}<em>→</em>${lane('4 · Gate', node('Person', y.pack ? 'All confirmed' : 'Confirms every ledger', 'you'))}<em>→</em>${lane('5 · After the gate', node('Disclosure agent', 'Asks for facts'), node('Verifier agent', 'Checks everything twice'))}</div>`;
    const rows = y.steps.map((s, i) => `<tr><td class="rn">${i + 1}</td><td><b>${esc(s.agent)}</b></td><td>${esc(s.job)}</td><td>${esc(s.result)}</td><td>${dot(st[s.state][1])} ${st[s.state][0]}</td></tr>`);
    const n = y.stage;
    return { tabs, tab, cmd: (y.locked ? '' : btn(n.next, 'go', { arg: n.screen, main: true })) + (canEdit() ? btn('Run again', 'rerun') : '') + more(btn('Export the run record', 'record')) + why('The orchestrator sets the order. No agent can write to the books'), body: `<div class="gridwrap fp" data-full="Agent run" style="grid-template-rows:auto 1fr auto">${flow}<div class="grid wrap" style="border-top:1px solid var(--line)">${table([['#', 40, 'num'], ['Agent', 160], ['Job', 300], ['Result'], ['Status', 110]], rows)}</div><div class="fitnote"><span>Run ${y.run.no}, ${esc(y.run.at)}, started by ${esc(y.run.by)}</span></div>${fullBtn}</div>` };
  },
  on: {
    rerun: () => act('run', {}, 'The agents ran again'),
    record: () => download('run/' + S.y.id),
    on: id => act('rule', { id: +id, accept: true }, 'The rule is in use from the next run'),
    off: id => act('rule', { id: +id, accept: false }, 'The rule is switched off'),
  },
};
