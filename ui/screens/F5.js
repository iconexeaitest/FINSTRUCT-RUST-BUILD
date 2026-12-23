'use strict';
/* Ratios are always shown here. Printing them is the client's choice, set on C1. */
SCREENS.F5 = {
  title: 'Ratios', sub: 'Worked out from the statements for both years. The client decides whether they are printed',
  draw() {
    const y = S.y, c = closed();
    if (c) return { body: c };
    const all = y.ratios, own = all.filter(r => r.set === 'own'), caro = all.filter(r => r.caro), co = isCompany();
    const tabs = [{ id: 'all', t: co ? 'Schedule III' : 'Usual ratios', n: all.length - own.length }, ...(co ? [{ id: 'caro', t: 'For CARO, clause 3(xix)', n: caro.length }] : []), { id: 'own', t: 'Our own', n: own.length }], tab = tabOf(tabs);
    const list = tab === 'own' ? own : tab === 'caro' ? caro : all.filter(r => r.set !== 'own');
    const rows = list.map(r => `<tr><td><b>${esc(r.name)}</b></td><td>${esc(r.over)}</td><td>${esc(r.under)}</td><td class="num">${esc(r.cy)}</td><td class="num">${esc(r.py)}</td><td class="num">${esc(r.change)}</td><td class="fo">${esc(r.why)}</td>${tab === 'own' ? `<td>${preparer() || y.locked ? '' : btn('Remove', 'drop', { arg: r.id })}</td>` : ''}</tr>`);
    const no = y.client.print_ratios === 'no';
    const said = no ? 'Not printed, as the client chose' : 'Printed in the notes', law = no && co && !preparer() ? '<div class="msg warn">Schedule III asks a company for these ratios in its notes. The client has chosen not to print them.</div>' : '';
    const cmd = btn('Save as Excel', 'file', { arg: 'xlsx', main: true }) + (tab === 'own' && !preparer() && !y.locked ? btn('Define a ratio', 'define') : '') + more(btn('Save as Word', 'file', { arg: 'docx' }), btn('Save as PDF', 'file', { arg: 'pdf' })) + why(said) + (preparer() ? btn('Change on C1', 'go', { arg: 'C1' }) : '');
    const text = tab === 'own' && !own.length ? empty('No ratio of your own yet', 'The reviewer builds one from the lines of the balance sheet and the profit and loss. It is worked out for both years.') : gridWrap('Ratios', table([['Ratio', 210], ['Numerator'], ['Denominator'], ['This year', 100, 'num'], ['Last year', 100, 'num'], ['Change', 96, 'num'], ['Reason for the change', 300, '', true], ...(tab === 'own' ? [['', 96]] : [])], rows), tab === 'caro' ? 'The auditor looks at these before reporting on clause 3(xix). They follow the report when the client wants ratios printed and CARO applies' : 'n/a: the denominator is nil', 'wrap');
    return { tabs, tab, cmd, body: law ? `<div class="stack">${law}${text}</div>` : text };
  },
  on: {
    file: form => save('ratios', form),
    drop: id => act('ratio_drop', { id: +id }, 'Removed'),
    define() {
      const pickLine = n => `<div data-parts="${n}">${partLine()}</div><button type="button" class="tb" data-act="part" data-arg="${n}">Add a line</button>`;
      dialog('Define a ratio', `<div class="form">${field('Name', input('name', '', 'maxlength="120" autofocus'), true)}${group('Numerator', pickLine('over'))}${group('Denominator', pickLine('under'))}${group('Show as', seg('percent', [['', 'Times'], ['1', 'Per cent']], ''))}</div>`, 'Save the ratio', f => {
        const parts = n => $$(`[data-parts="${n}"] .pl`, f).filter(r => $('.lk', r).value).map(r => [$('.lk', r).value, +$('.sg', r).value]);
        S.tab.F5 = 'own';
        return act('ratio_save', { name: val(f, 'name'), over: parts('over'), under: parts('under'), percent: pick(f, 'percent') === '1' }, 'Ratio saved');
      }, true);
    },
    part: (n, el) => el.previousElementSibling.insertAdjacentHTML('beforeend', partLine()),
  },
};
const partLine = () => `<div class="pl"><select class="sg" aria-label="Sign"><option value="1">Plus</option><option value="-1">Less</option></select><select class="lk" aria-label="Line"><option value="">Choose a line</option>${S.y.ratio_lines.map(([k, t]) => `<option value="${esc(k)}">${esc(t)}</option>`).join('')}</select></div>`;
