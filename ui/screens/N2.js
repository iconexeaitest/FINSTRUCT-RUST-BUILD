'use strict';
/* Accounting policies by subject. Only subjects that the books speak about are offered. */
const PST = { new: ['', 'Not worded yet'], draft: ['o', 'With the reviewer'], accepted: ['g', 'Accepted'], returned: ['r', 'Sent back'] };
SCREENS.N2 = {
  title: 'Accounting policies', sub: 'One text for each subject with a balance. The preparer words it, the reviewer accepts it, and note 2 prints it',
  draw() {
    const y = S.y, c = closed();
    if (c) return { body: c };
    const all = y.policies, off = noOver();
    if (!all.some(p => p.subject === S.sel.N2)) S.sel.N2 = (all.find(p => p.status === (preparer() ? 'returned' : 'draft')) || all[0])?.subject;
    const p = all.find(x => x.subject === S.sel.N2), ready = x => x.status === 'new' && x.live && !/\[.+\]/.test(x.text), left = all.filter(ready), sent = all.filter(x => x.status === 'draft');
    const rows = all.map(x => `<tr data-row="${esc(x.subject)}" class="${x === p ? 'sel' : ''}"><td title="${esc(x.title)}">${esc(x.title)}${x.live ? '' : ' <span class="nay">no balance now</span>'}</td><td>${x.status === 'new' && x.live && !ready(x) ? dot('o') + ' Choose the method' : dot(PST[x.status][0]) + ' ' + PST[x.status][1]}</td></tr>`);
    const page = p ? `<h3 class="eh">${esc(p.title)}</h3>${p.source ? `<p class="nt">Based on ${esc(p.source)}. The words are the office's own. Change them to what this client does.${/\[.+\]/.test(p.text) ? ' Put the method of this client in place of the words in square brackets.' : ''}</p>` : ''}${p.reason ? `<div class="msg err">Sent back by ${esc(p.checker)}: ${esc(p.reason)}</div>` : ''}<form id="policy" class="form"><input type="hidden" name="title" value="${esc(p.title)}">${field('Policy', `<textarea name="text" maxlength="4000" style="min-height:240px"${off ? ' readonly' : ''}>${esc(p.text)}</textarea>`, true)}</form><p class="nt">${p.maker ? `Worded by ${esc(p.maker)}. ` : ''}${p.status === 'accepted' ? `Accepted by ${esc(p.checker)}.` : ''}</p>` : '';
    const cmd = overriding() ? btn('Save my change', 'save', { main: true, off: p ? '' : ' ' }) + more(btn('Add a subject', 'add'), p && p.status !== 'new' && btn('Take this one out', 'drop')) : preparer()
      ? btn(p?.status === 'accepted' ? 'Save the change' : 'Send to the reviewer', 'save', { main: true, off: off || (p ? '' : ' ') }) + (left.length && !off ? btn(`Send all ${left.length} as offered`, 'all') : '') + (off ? '' : more(btn('Add a subject', 'add'), p && p.status !== 'new' && btn('Take this one out', 'drop')))
      : btn('Accept', 'accept', { main: true, off: y.locked ? 'The year is locked' : p?.status === 'draft' ? '' : 'This one is not waiting for you' }) + (p?.status === 'draft' ? btn('Send back', 'back') : '') + (sent.length > 1 ? btn(`Accept all ${sent.length}`, 'acceptall') : '');
    return { cmd, body: `<div class="n2 two"><div class="grid" style="border-right:1px solid var(--line)">${table([['Subject'], ['Status', 150]], rows)}</div><div id="note" class="pagebody">${page}</div></div>` };
  },
  on: {
    save: () => { const f = $('#policy'); return act('policy_save', { subject: S.sel.N2, title: val(f, 'title'), text: val(f, 'text') }, overriding() ? 'Saved. Note 2 prints it' : 'Sent to the reviewer'); },
    all: () => dialog('Send the offered texts', '<p>Each text goes to the reviewer as it stands. Read them first: a policy has to say what this client does.</p>', 'Send', () => act('policy_save', { subjects: S.y.policies.filter(x => x.status === 'new' && x.live && !/\[.+\]/.test(x.text)).map(x => x.subject) }, 'Sent to the reviewer')),
    add: () => dialog('Add a subject', `<div class="form">${field('Title', input('title', '', 'maxlength="120" autofocus'), true)}${field('Policy', '<textarea name="text" maxlength="4000"></textarea>', true)}</div>`, overriding() ? 'Save' : 'Send to the reviewer', f => act('policy_save', { title: val(f, 'title'), text: val(f, 'text') }, overriding() ? 'Saved' : 'Sent to the reviewer')),
    drop: () => dialog('Take the policy out', '<p>It is no longer printed in note 2. It can be worded again.</p>', 'Take it out', () => act('policy_drop', { subject: S.sel.N2 }, 'Taken out')),
    accept: () => act('policy_accept', { subject: S.sel.N2, accept: true }, 'Accepted. Note 2 prints it'),
    acceptall: () => act('policy_accept', { subjects: S.y.policies.filter(x => x.status === 'draft').map(x => x.subject), accept: true }, 'Accepted. Note 2 prints them'),
    back: () => askReason('Send the policy back', 'The preparer sees your reason.', 'Send back', reason => act('policy_accept', { subject: S.sel.N2, accept: false, reason }, 'Sent back')),
  },
};
