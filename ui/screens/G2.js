'use strict';
SCREENS.G2 = {
  title: 'Review and lock', sub: 'The reviewer checks the year, signs with their own sign-in and locks it',
  draw() {
    const y = S.y, open = y.gates.filter(g => !g.ok), me = S.state.user;
    const tabs = [{ id: 'checks', t: 'Checks', n: y.gates.length }, { id: 'open', t: 'Open', n: open.length, hot: true }, { id: 'comments', t: 'Review comments', n: y.comments.length }, { id: 'quotes', t: 'Provisions quoted', n: y.study?.quotes.length || 0 }, { id: 'trail', t: 'Audit trail' }], tab = tabOf(tabs);
    const left = open.length ? `${open.length} ${open.length === 1 ? 'check is' : 'checks are'} open` : '';
    const u = y.udin, udinState = u.value ? `Entered by ${esc(u.by?.[0] || '')}, ${esc((u.by?.[1] || '').slice(0, 10))}` : !u.last_day ? 'Entered after signing, or left blank to write in by hand' : u.late ? `Not entered. The 60 days of ICAI ended on ${u.last_day}` : `Not entered. ICAI makes it until ${u.last_day}`;
    // Signing has no shortcut, so its button is not a main button.
    const cmd = y.locked ? (me.role === 'reviewer' ? btn(y.udin.value ? 'Change the UDIN' : 'Enter the UDIN', 'udin') + btn('Unlock year', 'unlock') : why('Locked. The reviewer can unlock it with a reason')) + btn('Save final Excel', 'excel') + why(u.value ? 'UDIN ' + u.value : 'UDIN: ' + udinState)
      : preparer() ? (y.submitted ? btn('Take back from review', 'withdraw') : btn('Send to the reviewer', 'submit', { off: left })) + btn('Save draft Excel', 'excel')
        : btn('Sign and lock year', 'lock', { off: y.submitted ? left : 'The preparer has not sent this year' }) + btn('Return to preparer', 'back') + more(btn(y.udin.value ? 'Change the UDIN' : 'Enter the UDIN', 'udin'), btn('Save draft Excel', 'excel'));
    const boxes = `<div class="so"><div><small>Prepared by</small><b>${esc(y.submitted?.[0] || 'Not sent yet')}</b><span>${y.submitted ? 'Sent ' + esc(y.submitted[1]) : 'The preparer sends the year when every check passes'}</span></div><div><small>Signed by</small><b>${esc(y.locked?.[0] || 'Not signed')}</b><span>${y.locked ? esc(y.locked[1]) : 'Only the reviewer can sign'}</span></div><div><small>UDIN</small><b class="mono">${esc(u.value || 'Blank')}</b><span>${udinState}</span></div><div><small>Year</small><b>${y.locked ? 'Locked' : 'Open'}</b><span>${fy(y.year_end)}</span></div></div>`;
    let body;
    const papers = tab === 'quotes' && y.study?.quotes.length ? btn('Save as a Word working paper', 'provisions') : '';
    if (tab === 'trail') {
      if (S.trailOf !== y.id + y.changed) { S.trailOf = y.id + y.changed; S.trail = null; api('audit/' + y.id).then(v => { S.trail = v; if (S.screen === 'G2') draw(); }).catch(e => say(e.message, true)); }
      body = gridWrap('Audit trail', table([['No.', 56, 'num'], ['When', 150], ['Who', 130], ['What', 200], ['Detail'], ['Fingerprint', 130, '', true]], (S.trail || []).map(r => `<tr><td class="rn">${r.no}</td><td class="mono">${esc(r.at)}</td><td>${esc(r.who)}</td><td><b>${esc(r.action)}</b></td><td>${esc(r.detail)}</td><td class="mono fo">${esc(r.print.slice(0, 14))}</td></tr>`)), 'Each row carries the fingerprint of the row before it, so a change to an old row shows', 'wrap');
    } else if (tab === 'quotes') body = gridWrap('Provisions quoted', table([['Note', 200], ['Provision'], ['Remark', 220], ['Quoted by', 130], ['', 70]], (y.study?.quotes || []).map(q => `<tr><td>${esc(q.note)}</td><td><b>${esc(q.entry.title)}</b><br><small>${esc(q.entry.provision)}</small></td><td>${esc(q.remark)}</td><td>${esc(q.by)}</td><td><button class="tb" data-act="readquote" data-arg="${q.id}">Read</button></td></tr>`)), 'Evidence for the reviewer, quoted by the preparer beside the notes on N1', 'wrap');
    else if (tab === 'comments') body = gridWrap('Review comments', table([['When', 160], ['Who', 150], ['Comment']], y.comments.map(c => `<tr><td class="mono">${esc(c[0])}</td><td>${esc(c[1])}</td><td>${esc(c[2])}</td></tr>`)), '', 'wrap');
    else body = `<div class="gridwrap fp" data-full="Checks"><div class="grid wrap">${checksTable(tab === 'open' ? open : y.gates)}<div style="padding:18px 20px"><h3 class="eh" style="margin-top:0">Sign-off</h3>${boxes}</div></div><div class="fitnote"><span>Click an open check to go to it</span></div>${fullBtn}</div>`;
    return { tabs, tab, cmd: papers || cmd, body };
  },
  on: {
    submit: () => act('submit', {}, 'Sent to the reviewer'),
    withdraw: () => act('withdraw', {}, 'Taken back'),
    back: () => dialog('Return to the preparer', `<div class="form">${field('What needs another look', '<textarea name="comment" maxlength="2000" autofocus></textarea>', true)}</div>`, 'Return', f => act('return', { comment: val(f, 'comment') }, 'Returned')),
    lock: () => dialog('Sign and lock the year', `<p>You are signing the statements of <b>${esc(S.y.client.name)}</b> for ${fy(S.y.year_end)} as ${esc(S.state.user.name)}. Nothing can be changed after this unless you unlock the year with a reason.</p>${S.y.gates.some(g => g.warn) ? field('Some placeholders are blank. Reason for signing', '<textarea name="reason" maxlength="500" autofocus></textarea>', true) : ''}`, 'Sign and lock', f => act('lock', { reason: val(f, 'reason') }, v => 'Signed and locked' + (v.backup_problem ? '. ' + v.backup_problem : v.backup ? '. A backup was saved' : ''))),
    udin: () => dialog('UDIN of this audit', `<div class="form">${field('UDIN', `<input name="udin" value="${esc(S.y.udin.value)}" maxlength="40" autocomplete="off" spellcheck="false" autofocus>`, true, `18 characters, made on udin.icai.org within 60 days of signing. ${S.y.udin.member_no ? `It must hold membership number ${esc(S.y.udin.member_no)}.` : 'The membership number is set on S1.'} Leave it empty to print a blank line.`)}</div>`, 'Save', f => act('udin', { udin: val(f, 'udin') }, v => v.udin ? 'UDIN saved. It is now on every statement and on the auditor\'s report' : 'The UDIN is blank')),
    unlock: () => askReason('Unlock the year', 'The signature is removed and the preparer can change the year again. The reason stays in the audit trail.', 'Unlock', reason => act('unlock', { reason }, 'Unlocked')),
  },
};
