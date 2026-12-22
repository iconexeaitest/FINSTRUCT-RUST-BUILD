'use strict';
/* What to try in this version, and what the two people found. The user guide holds the same list. */
const RESULT = { passed: ['Passed', 'g'], failed: ['Failed', 'r'], '': ['Not tested', 'o'] };
SCREENS.T1 = {
  title: 'Test tracker', sub: 'What to try in this version, and what you found. The user guide has the same list with pictures', office: true,
  draw() {
    const all = S.state.trial, of = r => all.filter(t => t.result === r);
    const tabs = [{ id: 'all', t: 'All tests', n: all.length }, { id: 'todo', t: 'Not tested', n: of('').length }, { id: 'failed', t: 'Failed', n: of('failed').length, hot: true }, { id: 'passed', t: 'Passed', n: of('passed').length }], tab = tabOf(tabs);
    const shown = tab === 'all' ? all : of(tab === 'todo' ? '' : tab);
    const rows = shown.map((t, i) => (i && shown[i - 1].area === t.area ? '' : `<tr class="sd none"><td colspan="5"><b>${esc(t.area)}</b></td></tr>`)
      + `<tr data-row="${t.id}" class="${S.sel.T1 === t.id ? 'sel' : ''}"><td class="mono">${t.id}</td><td>${esc(t.title)}</td><td>${esc(t.who)}</td><td>${dot(RESULT[t.result][1])} ${RESULT[t.result][0]}</td><td>${esc(t.note)}</td></tr>`);
    const left = of('').length;
    return {
      tabs, tab,
      cmd: btn(S.sel.T1 ? `Open test ${S.sel.T1}` : 'Open the next test', 'next', { main: true, off: S.sel.T1 || left ? '' : 'Every test has a result' }) + btn('Save the results as a file', 'file') + why('Double-click a test to open it'),
      body: gridWrap('Test tracker', table([['Test', 60], ['What to test'], ['Who', 110], ['Result', 130], ['What you found', 300]], rows), `${all.length - left} of ${all.length} tested, ${of('failed').length} failed`, 'wrap'),
    };
  },
  open(id) {
    const t = S.state.trial.find(x => x.id === id), list = v => `<ol class="steps">${v.map(x => `<li>${esc(x)}</li>`).join('')}</ol>`;
    dialog(`${t.id}. ${t.title}`, `<div class="lb">Do this${t.who === 'Both' ? '' : `, as the ${t.who.toLowerCase()}`}</div>${list(t.do)}<div class="lb">You should see</div>${list(t.see)}<div class="form">`
      + group('Result', seg('result', [['passed', 'Passed'], ['failed', 'Failed'], ['', 'Not tested']], t.result))
      + field('What you found', `<textarea name="note" maxlength="1000">${esc(t.note)}</textarea>`, true, 'Needed when a test fails. Do not write a client name or an amount here if you will share the file') + `</div>${t.by ? `<p class="nt">Last recorded by ${esc(t.by)}, ${esc(t.at)}</p>` : ''}`,
    'Save the result', async f => { await api('do/trial', { test: id, result: pick(f, 'result'), note: val(f, 'note') }); await refresh(); say(`Test ${id} saved`); });
  },
  on: {
    next() { SCREENS.T1.open(S.sel.T1 || S.state.trial.find(t => !t.result).id); },
    file: () => download('trial'),
  },
};
