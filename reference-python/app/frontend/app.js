/* FinStruct front end: plain frame, side panel, spreadsheet grid. All business calls go to /api/tool/<name>.
   S0 (Foundation) ships the shell: sign-in, top bar, side navigation, status bar, display controls, and one
   screen that really works (Clients). Every other side-nav entry is a placeholder naming the stage that builds it. */
(function () {
  const $ = s => document.querySelector(s);
  const S = { token: null, user: null, role: null, eng: null, view: null, keys: {} };

  // ---------------------------------------------------------------- plumbing
  async function api(name, body) {
    const r = await fetch(`/api/tool/${name}`, { method: "POST", headers: { "Content-Type": "application/json", "X-FinStruct-Token": S.token }, body: JSON.stringify(body || {}) });
    if (r.status === 401) { signOut(); throw new Error("Session expired"); }
    const j = await r.json().catch(() => ({}));
    if (!r.ok) throw new Error(j.detail || r.statusText);
    return j;
  }
  async function get(path) {
    const r = await fetch(path, { headers: { "X-FinStruct-Token": S.token } });
    if (r.status === 401) { signOut(); throw new Error("Session expired"); }
    const j = await r.json().catch(() => ({}));
    if (!r.ok) throw new Error(j.detail || r.statusText);
    return j;
  }
  let toastT;
  function toast(msg, ms) {
    let t = $(".toast"); if (!t) { t = document.createElement("div"); t.className = "toast"; document.body.appendChild(t); }
    t.textContent = msg; t.style.display = "block"; clearTimeout(toastT); toastT = setTimeout(() => (t.style.display = "none"), ms || 3500);
  }
  function guard(fn) { return async (...a) => { try { await fn(...a); } catch (e) { toast(e.message, 6000); } }; }
  function saved() { $("#savedTxt").textContent = "Saved " + new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }); }
  function setStatus(html) { $("#status").innerHTML = html; }
  function kbd(label, key, pri, id, dis) { return `<button class="btn${pri ? " pri" : ""}" ${id ? `id="${id}"` : ""} ${dis ? "disabled" : ""}>${label}${key ? `<kbd>${key}</kbd>` : ""}</button>`; }

  function dialog(title, bodyHtml, onOk, okLabel) {
    const ov = document.createElement("div"); ov.className = "overlay";
    ov.innerHTML = `<div class="dlg"><h3>${title}</h3><div class="db">${bodyHtml}</div><div class="err"></div><div class="acts"><button class="btn" data-x>Cancel <kbd>Esc</kbd></button>${onOk ? `<button class="btn pri" data-ok>${okLabel || "OK"} <kbd>Enter</kbd></button>` : ""}</div></div>`;
    document.body.appendChild(ov);
    const close = () => ov.remove();
    ov.querySelector("[data-x]").onclick = close;
    const ok = async () => { try { const r = await onOk(ov); if (r !== false) close(); } catch (e) { ov.querySelector(".err").textContent = e.message; } };
    if (onOk) ov.querySelector("[data-ok]").onclick = ok;
    ov.addEventListener("keydown", e => { if (e.key === "Escape") { e.stopPropagation(); close(); } if (e.key === "Enter" && onOk && e.target.tagName !== "TEXTAREA") { e.preventDefault(); e.stopPropagation(); ok(); } });
    setTimeout(() => { const f = ov.querySelector("input,select,textarea,button[data-ok]"); if (f) f.focus(); }, 0);
    return ov;
  }

  function menu(anchor, items) {
    document.querySelectorAll(".menu").forEach(m => m.remove());
    const m = document.createElement("div"); m.className = "menu"; m.tabIndex = 0;
    m.innerHTML = items.map((it, i) => `<div data-i="${i}" class="${it.dis ? "dis" : ""}">${it.label}<kbd>${it.key || ""}</kbd></div>`).join("");
    const r = anchor.getBoundingClientRect(); m.style.left = r.left + "px"; m.style.top = r.bottom + 2 + "px"; m.style.position = "fixed";
    document.body.appendChild(m);
    const mr = m.getBoundingClientRect();
    if (mr.right > innerWidth - 4) m.style.left = Math.max(4, innerWidth - mr.width - 4) + "px";
    if (mr.bottom > innerHeight - 4) m.style.top = Math.max(4, r.top - mr.height - 2) + "px";
    const pick = i => { const it = items[i]; if (!it || it.dis) return; m.remove(); it.fn(); };
    m.addEventListener("click", e => { const d = e.target.closest("div[data-i]"); if (d) pick(+d.dataset.i); });
    setTimeout(() => { m.focus(); document.addEventListener("mousedown", function h(e) { if (!m.contains(e.target)) { m.remove(); document.removeEventListener("mousedown", h); } }); }, 0);
  }

  // ---------------------------------------------------------------- display controls (theme / zoom / text size)
  function dispBar() {
    const p = FinStructDisplay.get();
    $("#disp").innerHTML = `<button class="dbtn" id="dAMinus" title="Smaller text (Ctrl+Shift+-)">Aa-</button><button class="dbtn" id="dAPlus" title="Larger text (Ctrl+Shift+=)">Aa+</button><span class="dsep"></span>` +
      `<button class="dbtn" id="dZMinus" title="Zoom out (Ctrl+-)">-</button><button class="dbtn" id="dZReset" title="Reset zoom (Ctrl+0)">${Math.round(p.zoom * 100)}%</button><button class="dbtn" id="dZPlus" title="Zoom in (Ctrl+=)">+</button><span class="dsep"></span>` +
      `<button class="dbtn" id="dTheme" title="Toggle theme">${p.theme === "dark" ? "Dark" : p.theme === "system" ? "System" : "Light"}</button>`;
    $("#dAMinus").onclick = () => FinStructDisplay.text(-0.1); $("#dAPlus").onclick = () => FinStructDisplay.text(0.1);
    $("#dZMinus").onclick = () => FinStructDisplay.zoom(-0.1); $("#dZPlus").onclick = () => FinStructDisplay.zoom(0.1); $("#dZReset").onclick = () => FinStructDisplay.zoom(0);
    $("#dTheme").onclick = () => FinStructDisplay.theme(p.theme === "light" ? "dark" : p.theme === "dark" ? "system" : "light");
  }

  // ---------------------------------------------------------------- auth
  function signOut() { if (S.token) fetch("/api/logout", { method: "POST", headers: { "X-FinStruct-Token": S.token } }).catch(() => {}); S.token = null; try { sessionStorage.removeItem("finstruct"); } catch (e) { /* ignore */ } $("#app").classList.add("hidden"); $("#login").classList.remove("hidden"); }
  async function boot() {
    const st = await fetch("/api/status").then(r => r.json());
    let saved_ = null; try { saved_ = JSON.parse(sessionStorage.getItem("finstruct") || "null"); } catch (e) { /* ignore */ }
    if (saved_ && saved_.token) { Object.assign(S, saved_); try { await start(); return; } catch (e) { /* fall through */ } }
    $("#login").classList.remove("hidden");
    if (st.users_exist && st.default_admin_pending) $("#loginHint").textContent = "First sign-in: the administrator is admin; the initial password is in the README. You will be asked to change it straight away.";
    if (!st.users_exist) {
      S.setup = true; $("#loginHint").textContent = "First run: create the administrator and one normal user (passwords: 10+ characters with letters and digits)";
      $("#lp").closest(".field").insertAdjacentHTML("afterend", `<div class="field"><label for="su">Normal user name</label><input class="inp" id="su" value="user1"></div><div class="field"><label for="sp">Normal user password</label><input class="inp" id="sp" type="password"></div>`);
      $("#lu").value = "admin";
    }
    $("#lu").focus();
  }
  $("#loginForm").addEventListener("submit", guard(async e => {
    e.preventDefault();
    const body = JSON.stringify(S.setup ? { admin_user: $("#lu").value.trim(), admin_password: $("#lp").value, user: ($("#su") || {}).value, user_password: ($("#sp") || {}).value }
      : { username: $("#lu").value.trim(), password: $("#lp").value });
    const r = await fetch(S.setup ? "/api/setup" : "/api/login", { method: "POST", headers: { "Content-Type": "application/json" }, body });
    const j = await r.json();
    if (!r.ok) { $("#loginErr").textContent = j.detail || "Sign-in failed"; return; }
    Object.assign(S, { token: j.token, user: j.user, role: j.role, must_change: !!j.must_change });
    try { sessionStorage.setItem("finstruct", JSON.stringify({ token: j.token, user: j.user, role: j.role, must_change: !!j.must_change })); } catch (e2) { /* ignore */ }
    S.setup = false; $("#lp").value = "";
    for (const id of ["#sp", "#su"]) { const el = $(id); if (el) { el.value = ""; el.closest(".field").remove(); } }
    await start();
  }));
  function changePassword(forced, done) {
    const ov0 = dialog(forced ? "Choose your own password" : "Change password", `${forced ? `<p class="muted">A temporary or initial password is in use. Set your own now; nothing else opens until you do.</p>` : ""}<div class="field"><label>Current password</label><input class="inp" type="password" id="cO"></div>
      <div class="field"><label>New password (10+ characters, letters and digits)</label><input class="inp" type="password" id="cN"></div>`, async ov => {
      const r = await fetch("/api/password", { method: "POST", headers: { "Content-Type": "application/json", "X-FinStruct-Token": S.token }, body: JSON.stringify({ old: ov.querySelector("#cO").value, new: ov.querySelector("#cN").value }) });
      const j = await r.json(); if (!r.ok) throw new Error(j.detail); toast("Password changed");
      S.must_change = false; try { const sv = JSON.parse(sessionStorage.getItem("finstruct") || "{}"); sv.must_change = false; sessionStorage.setItem("finstruct", JSON.stringify(sv)); } catch (e3) { /* ignore */ }
      if (done) done(); }, "Change");
    if (forced) { ov0.querySelector("[data-x]").remove(); ov0.addEventListener("keydown", e => { if (e.key === "Escape") { e.stopImmediatePropagation(); e.preventDefault(); } }, true); }
  }
  async function start() {
    $("#login").classList.add("hidden"); $("#app").classList.remove("hidden");
    $("#userAv").textContent = (S.user || "?").slice(0, 2).toUpperCase(); $("#userAv").title = `${S.user} (${S.role}) · click to sign out`;
    dispBar(); window.addEventListener("finstructdisplay", dispBar);
    $("#userAv").onclick = () => menu($("#userAv"), [{ label: "Change password", fn: () => changePassword(false) }, { label: "Sign out", fn: signOut }]);
    $("#engBtn").onclick = () => go("clients");
    if (S.must_change) { $("#side").innerHTML = ""; changePassword(true, () => go("clients")); return; }
    go("clients");
  }

  // ---------------------------------------------------------------- navigation
  const NAV = [["clients", "Clients", 0], ["intake", "Intake", 2], ["mapping", "Mapping", 2], ["adjustments", "Adjustments", 4],
    ["fixed", "Fixed assets", 4], ["statements", "Statements", 3], ["notes", "Notes", 5], ["reports", "Reports", 7],
    ["workflow", "Reporting workflow", 0], ["tax", "Tax", 0], ["eps", "EPS", 0], ["rp", "Receipts and Payments", 0], ["consol", "Consolidation", 0],
    ["review", "Review", 8], ["assistant", "Assistant", 9], ["ai", "AI corner", 0], ["finish", "Finish", 10], ["law", "Law library", 1], ["settings", "Settings", 0]];
  function navShown(k) {
    if (!["tax", "eps", "rp", "consol"].includes(k)) return true;
    if (!S.eng) return false;
    const company = (S.eng.entity_type === "COMPANY" || S.eng.entity_type === "SECTION8") && ["DIV1", "DIV2"].includes(S.eng.division || "DIV1");
    return k === "rp" ? ["TRUST", "NPO", "AOP_BOI", "PROPRIETORSHIP", "PARTNERSHIP"].includes(S.eng.entity_type) : company;
  }
  function refreshSide() {
    $("#side").innerHTML = NAV.filter(([k]) => navShown(k)).map(([k, l]) => `<div class="it${k === S.view ? " on" : ""}" data-v="${k}"><span>${esc(l)}</span></div>`).join("") +
      `<div style="padding:14px 14px 0;font-size:11px;color:#999">Ctrl+Shift+= text · Ctrl+= zoom</div>`;
    $("#side").querySelectorAll(".it").forEach(el => el.onclick = () => go(el.dataset.v));
  }
  async function go(view) {
    S.view = view; S.keys = {};
    $("#stepTxt").textContent = S.eng ? `${S.eng.client_name} · FY ${S.eng.fy}` : "";
    setStatus("");
    refreshSide();
    const V = { clients: vClients, intake: vIntake, mapping: vMapping,
      adjustments: vAdjustments, fixed: vFixed,
      statements: vStatements, notes: vNotes,
      reports: vReports, workflow: vWorkflow, ai: vAiCorner, review: vReview, tax: vTax, eps: vEps, rp: vRp, consol: vConsol,
      finish: vFinish, assistant: vAssistant, law: vLaw, settings: vSettings };
    try { await (V[view] || vClients)(); } catch (e) { toast(e.message, 6000); }
  }
  function frame(title, buttons, contentCls) {
    $("#main").innerHTML = `<div class="cmd"><b class="t">${title}</b>${buttons || ""}</div><div class="content ${contentCls || ""}" id="ct"></div>`;
    return $("#ct");
  }

  // ---------------------------------------------------------------- Statements (company, Division I and II)
  function stmtTable(st) {
    const hasPy = st.rows.some(r => r.py_amount !== undefined);
    const money = v => (v == null ? "" : (Math.abs(v) < 0.005 ? "-" : (v < 0 ? "(" + Math.abs(v).toLocaleString("en-IN", { minimumFractionDigits: 2, maximumFractionDigits: 2 }) + ")" : v.toLocaleString("en-IN", { minimumFractionDigits: 2, maximumFractionDigits: 2 }))));
    return `<table class="plain stm"><thead><tr><th>Particulars</th><th class="n">Note</th><th class="n">Current year</th>${hasPy ? `<th class="n">Previous year</th>` : ""}</tr></thead><tbody>` +
      st.rows.map(r => `<tr class="${r.kind === "total" || r.kind === "sub" ? "tot" : r.kind === "sec" || r.kind === "group" ? "sec" : ""}"><td style="${r.kind === "line" ? "padding-left:26px" : r.kind === "group" ? "padding-left:12px" : ""}">${esc(r.label)}</td><td class="n">${r.note == null ? "" : esc(r.note)}</td><td class="n">${money(r.amount)}</td>${hasPy ? `<td class="n">${money(r.py_amount)}</td>` : ""}</tr>`).join("") + `</tbody></table>`;
  }
  async function vStatements() {
    const ct = frame("Statements", `<select class="inp" id="sUnits" title="Units"><option value="rupees">Rupees</option><option value="thousands">Thousands</option><option value="lakhs">Lakhs</option><option value="crores">Crores</option></select><select class="inp" id="sNotes" title="Notes"><option value="full">Notes: full</option><option value="none">Notes: face only</option></select><select class="inp" id="sLay" title="Layout"><option value="">Standard layout</option></select>` + kbd("Generate", "", true, "bGen"), "pad");
    if (!needEng(ct)) return;
    const eng_id = S.eng.id;
    ct.innerHTML = `<div id="sGate"></div><div id="sAdv"></div><div id="sOut"></div>`;
    let tab = "BS", RES = null;
    async function refreshGate() {
      const g = await api("statements.gate", { eng_id });
      $("#sGate").innerHTML = g.ok ? `<p class="ok">Ready: the trial balance balances, every ledger is confirmed and every adverse balance is tied.</p>`
        : `<p class="bad">Statements are blocked:</p><ul>${g.reasons.map(r => `<li>${esc(r)}</li>`).join("")}</ul>`;
      const a = await api("statements.adverse_list", { eng_id });
      $("#sAdv").innerHTML = a.rows.length ? `<h4>Adverse balances — each must be tied by you</h4>
        <p class="muted">Figures on the statements are absolute values, so a balance the wrong way for its line would silently flip. Reclassify the ledger to a line of the right nature (this changes its mapping), or confirm that it stays netted within its line, with a reason.</p>
        <table class="plain"><thead><tr><th>Ledger</th><th>Mapped line</th><th class="n">Balance</th><th>Status</th><th></th></tr></thead><tbody>` +
        a.rows.map((r, i) => `<tr><td>${esc(r.ledger_name)}</td><td>${esc(r.label)} <span class="muted">(expects ${esc(r.expected_side)})</span></td><td class="n">${fmtN(Math.abs(r.amount))} ${esc(r.balance_side)}</td><td>${r.decision ? `<span class="ok">Netted</span> <span class="muted">${esc(r.reason)}</span>` : `<span class="bad">Open</span>`}</td><td><button class="btn" data-i="${i}">Tie…</button></td></tr>`).join("") + `</tbody></table>` : "";
      $("#sAdv").querySelectorAll("button[data-i]").forEach(b => b.onclick = () => tie(a.rows[+b.dataset.i]));
      return g;
    }
    function tie(r) {
      const opts = r.candidates.map(c => `<option value="${esc(c.code)}">${esc(c.code)} — ${esc(c.label)}</option>`).join("");
      dialog(`Tie "${esc(r.ledger_name)}"`, `<p>Balance ${fmtN(Math.abs(r.amount))} ${esc(r.balance_side)} on <b>${esc(r.label)}</b>, which normally carries ${esc(r.expected_side)}.</p>
        <div class="field"><label><input type="radio" name="act" value="reclass" checked> Reclassify to a line of the right nature</label><select class="inp" id="tCode">${opts}</select></div>
        <div class="field"><label><input type="radio" name="act" value="net"> Keep on this line, netted (confirm)</label></div>
        <div class="field"><label>Reason (recorded)</label><input class="inp" id="tReason" style="width:100%"></div>`, async ov => {
        const act = ov.querySelector("input[name=act]:checked").value;
        await api("statements.adverse_resolve", { eng_id, tb_line_id: r.tb_line_id, action: act, code: act === "reclass" ? ov.querySelector("#tCode").value : null, reason: ov.querySelector("#tReason").value });
        toast("Tied"); RES = null; await refreshGate(); renderOut();
      }, "Confirm");
    }
    function renderOut() {
      if (!RES || RES.blocked) { $("#sOut").innerHTML = ""; return; }
      const tabs = Object.keys(RES.statements).concat(["Notes", "Tie-outs"]);
      let body = "";
      if (tab === "Notes") body = RES.notes.map(n => `<h4>Note ${esc(n.no)} — ${esc(n.title)}</h4><table class="plain"><tbody>` + n.rows.map(r => `<tr><td>${esc(r.label)}${r.ledgers.length ? `<div class="muted" style="font-size:11px">${r.ledgers.map(l => esc(l.name) + " " + fmtN(l.amount)).join(" · ")}</div>` : ""}</td><td class="n">${r.amount == null ? "" : fmtN(r.amount)}</td><td class="n">${r.py_amount == null ? "" : fmtN(r.py_amount)}</td></tr>`).join("") + `<tr class="tot"><td>Total</td><td class="n">${fmtN(n.total)}</td><td class="n">${n.py_total === undefined ? "" : fmtN(n.py_total)}</td></tr></tbody></table>`).join("");
      else if (tab === "Tie-outs") body = `<table class="plain"><thead><tr><th>Check</th><th class="n">Left</th><th class="n">Right</th><th class="n">Difference</th><th></th></tr></thead><tbody>` + RES.tie_outs.map(t => `<tr><td>${esc(t.what)}</td><td class="n">${fmtN(t.left)}</td><td class="n">${fmtN(t.right)}</td><td class="n">${fmtN(t.diff)}</td><td class="${t.ok ? "ok" : "bad"}">${t.ok ? "Pass" : "FAIL"}</td></tr>`).join("") + `</tbody></table>`;
      else body = stmtTable(RES.statements[tab]) + (tab === "CF" ? `<div id="cfAdj"></div>` : "");
      $("#sOut").innerHTML = `<div class="tabs">${tabs.map(t => `<button class="btn${t === tab ? " pri" : ""}" data-t="${esc(t)}">${esc(t === "BS" ? "Balance Sheet" : t === "PL" ? ((RES.statements.PL.title || "").startsWith("Income") ? "Income and Expenditure" : "Profit and Loss") : t === "SOCE" ? "Changes in equity" : t === "CF" ? "Cash flow" : t)}</button>`).join(" ")}</div>
        <p class="${RES.ties_ok ? "ok" : "bad"}">${RES.ties_ok ? "All tie-outs pass." : "A tie-out failed — see Tie-outs. Export is blocked."} <span class="muted">${esc(RES.units)} · ${esc(RES.format)}</span></p>${body}` +
        RES.warnings.map(w => `<p class="muted">• ${esc(w)}</p>`).join("");
      $("#sOut").querySelectorAll("button[data-t]").forEach(b => b.onclick = () => { tab = b.dataset.t; renderOut(); });
      if (tab === "CF") cfAdjustments().catch(e => toast(e.message, 5000));
    }
    async function cfAdjustments() {
      const a = await api("cfs.adjustments_list", { eng_id });
      const acts = a.activities.map(x => `<option>${esc(x)}</option>`).join("");
      $("#cfAdj").innerHTML = `<h4>Cash flow adjustments</h4><p class="muted">Non-cash items the trial balance cannot show (right-of-use assets acquired under leases, lease terminations, interest accrued and reclassified...). Each moves an amount, in rupees, from one activity to another; net cash is unchanged and the item is disclosed below the cash flow.</p>
        <table class="plain"><thead><tr><th>Year</th><th>Description</th><th>From</th><th>To</th><th class="n">Amount</th><th>Reason</th><th></th></tr></thead><tbody>${a.rows.map(r => `<tr><td>${esc(r.year)}</td><td>${esc(r.description)}${r.from_line ? ` <span class="muted">(${esc(r.from_line)})</span>` : ""}</td><td>${esc(r.from_activity)}</td><td>${esc(r.to_activity)}</td><td class="n">${fmtN(r.amount)}</td><td class="muted">${esc(r.reason)}</td><td><button class="btn" data-cfx="${r.id}" title="Remove">×</button></td></tr>`).join("") || `<tr><td colspan="7" class="muted">None yet.</td></tr>`}</tbody></table>
        <button class="btn" id="cfAdd">Add adjustment…</button>`;
      $("#cfAdj").querySelectorAll("button[data-cfx]").forEach(b => b.onclick = guard(async () => { await api("cfs.adjustments_delete", { eng_id, id: +b.dataset.cfx }); $("#bGen").click(); }));
      $("#cfAdd").onclick = () => dialog("Cash flow adjustment", `<div class="field"><label>Description</label><input class="inp" id="caD" style="width:100%"></div>
        <div class="field"><label>Year</label><select class="inp" id="caY"><option>CY</option><option>PY</option></select></div>
        <div class="field"><label>From activity</label><select class="inp" id="caF">${acts}</select> <input class="inp" id="caL" placeholder="line (optional)"></div>
        <div class="field"><label>To activity</label><select class="inp" id="caT">${acts}</select></div>
        <div class="field"><label>Amount (rupees)</label><input class="inp" id="caA" type="number" step="0.01"></div>
        <div class="field"><label>Reason (recorded)</label><input class="inp" id="caR" style="width:100%"></div>`, async ov => {
        const v = id => ov.querySelector(id).value;
        await api("cfs.adjustments_save", { eng_id, description: v("#caD"), year: v("#caY"), from_activity: v("#caF"), from_line: v("#caL") || null, to_activity: v("#caT"), amount: parseFloat(v("#caA")), reason: v("#caR") });
        toast("Saved"); $("#bGen").click();
      }, "Save");
    }
    $("#bGen").onclick = guard(async () => {
      RES = await api("statements.generate", { eng_id, units: $("#sUnits").value, notes_mode: $("#sNotes").value, layout: $("#sLay").value || null });
      await refreshGate();
      if (RES.blocked) toast("Blocked: see the reasons above", 5000); else { if (!RES.statements[tab]) tab = "BS"; renderOut(); saved(); }
    });
    try { const ll = await api("layout.list", { eng_id }); ll.layouts.forEach(x => $("#sLay").insertAdjacentHTML("beforeend", `<option>${esc(x.name)}</option>`)); } catch (e) { /* no layouts */ }
    await refreshGate();
  }

  // ---------------------------------------------------------------- Adjustments (entries against the TB)
  async function vAdjustments() {
    const ct = frame("Adjustments", kbd("New entry", "", true, "bNew"), "pad");
    if (!needEng(ct)) return;
    const eng_id = S.eng.id;
    async function refresh() {
      const r = await api("adjust.list", { eng_id });
      ct.innerHTML = `<p class="muted">The trial balance is the single point of change. An entry moves the adjustment columns and the final closing balance of the ledgers it touches; the statements are then re-generated from the TB.</p>` +
        (r.entries.length ? r.entries.map(e => `<h4>Entry ${e.entry_no} — ${esc(e.narration)} <span class="muted">${esc(e.created_by || "")}</span>${e.orphaned ? ` <span class="bad">orphaned (TB was re-imported)</span>` : ""}</h4>
          <table class="plain"><thead><tr><th>Ledger</th><th class="n">Debit</th><th class="n">Credit</th></tr></thead><tbody>${e.lines.map(l => `<tr><td>${esc(l.ledger_name || "(removed)")}</td><td class="n">${l.debit ? fmtN(l.debit) : ""}</td><td class="n">${l.credit ? fmtN(l.credit) : ""}</td></tr>`).join("")}</tbody></table>
          <button class="btn" data-del="${e.entry_no}">Remove entry…</button>`).join("") : `<p>No adjustment entries yet.</p>`);
      ct.querySelectorAll("button[data-del]").forEach(b => b.onclick = () => dialog("Remove entry " + b.dataset.del, `<div class="field"><label>Reason</label><input class="inp" id="dReason" style="width:100%"></div>`, async ov => {
        await api("adjust.delete", { eng_id, entry_no: +b.dataset.del, reason: ov.querySelector("#dReason").value }); toast("Entry reversed"); await refresh(); }, "Remove"));
    }
    $("#bNew").onclick = guard(async () => {
      const m = await api("mapping.list", { eng_id });
      const opts = `<option value="">(choose or type a new ledger)</option>` + m.rows.map(r => `<option value="${r.tb_line_id}">${esc(r.ledger_name)}</option>`).join("");
      const rowsHtml = [0, 1, 2, 3].map(() => `<tr><td><select class="inp aL">${opts}</select><input class="inp aN" placeholder="or new ledger name"></td><td><input class="inp aD" style="width:110px"></td><td><input class="inp aC" style="width:110px"></td></tr>`).join("");
      dialog("New adjustment entry", `<div class="field"><label>Narration</label><input class="inp" id="aNar" style="width:100%"></div>
        <table class="plain"><thead><tr><th>Ledger</th><th>Debit</th><th>Credit</th></tr></thead><tbody>${rowsHtml}</tbody></table>
        <p class="muted">Debits must equal credits. A new ledger is added to the TB at nil and must be mapped on the Mapping screen.</p>`, async ov => {
        const lines = [...ov.querySelectorAll("tbody tr")].map(tr => ({ tb_line_id: +tr.querySelector(".aL").value || null, ledger_name: tr.querySelector(".aN").value,
          debit: tr.querySelector(".aD").value.replace(/,/g, ""), credit: tr.querySelector(".aC").value.replace(/,/g, "") }))
          .filter(l => l.tb_line_id || l.ledger_name.trim() || l.debit || l.credit);
        const out = await api("adjust.post", { eng_id, narration: ov.querySelector("#aNar").value, lines });
        toast(`Entry ${out.entry_no} posted` + (out.new_ledgers ? " — map the new ledger" : "")); await refresh();
      }, "Post");
    });
    await refresh();
  }


  // ---------------------------------------------------------------- Fixed assets (S4)
  async function vFixed() {
    const ct = frame("Fixed assets", kbd("Add asset", "", true, "bAdd") + kbd("Tax block", "", false, "bBlk") + kbd("Post depreciation", "", false, "bPost"), "pad");
    if (!needEng(ct)) return;
    const eng_id = S.eng.id;
    const cat = await api("fa.catalog", {});
    const num = v => (v === "" || v == null ? 0 : v);
    async function refresh() {
      const [l, c, tie] = await Promise.all([api("fa.list", { eng_id }), api("fa.compute", { eng_id }), api("fa.tb_tie", { eng_id })]);
      const by = {}; c.assets.forEach(a => (by[a.id] = a));
      const checker = S.role === "admin" || S.role === "checker";
      const depTie = tie.ties.find(x => x.name === "fa_tb_dep");
      ct.innerHTML = `<h4>Trial balance against the schedule</h4><p class="muted">${esc(tie.policy)}</p>
        <table class="plain"><thead><tr><th>Item</th><th class="n">Per trial balance</th><th class="n">Per schedule</th><th class="n">Difference</th><th></th></tr></thead><tbody>` +
        tie.ties.map(t => `<tr><td>${esc(t.what)}<div class="muted" style="font-size:11px">${t.tb_ledgers.length ? esc(t.tb_ledgers.join(" · ")) : "no ledger routed"}</div></td><td class="n">${fmtN(t.tb)}</td><td class="n">${fmtN(t.schedule)}</td><td class="n">${fmtN(t.diff)}</td><td class="${t.ok ? "ok" : "bad"}">${t.ok ? "Agrees" : "DIFFERENCE"}</td></tr>`).join("") + `</tbody></table>` +
        tie.notes.map(n => `<p class="muted">• ${esc(n)}</p>`).join("") +
        (depTie && !depTie.ok && depTie.diff > 0 ? `<p>${kbd("Propose entry for the depreciation difference…", "", false, "bProp")}</p>` : "") +
        (tie.open_proposals.length ? `<h4>Waiting for approval</h4><table class="plain"><tbody>` + tie.open_proposals.map(p => `<tr><td>Proposal ${p.id} by ${esc(p.created_by)}: ${esc(p.reason)}</td><td class="n">${fmtN(p.amount)}</td><td>${checker ? `<button class="btn" data-ap="${p.id}">Approve and post</button> <button class="btn" data-rj="${p.id}">Reject</button>` : `<span class="muted">a checker approves</span>`}</td></tr>`).join("") + `</tbody></table>` : "") +
        `<p class="muted">Companies Act depreciation uses Schedule II lives (from rules.json); tax uses the block method with the 180-day rule. Day count: addition day included, disposal day excluded.</p>
        <table class="plain"><thead><tr><th>Asset</th><th>Kind</th><th>Method</th><th class="n">Opening cost</th><th class="n">Additions</th><th class="n">Disposals</th><th class="n">Depreciation</th><th class="n">Closing net block</th><th></th></tr></thead><tbody>` +
        (l.assets.length ? l.assets.map(a => { const r = by[a.id] || {}; return `<tr><td>${esc(a.description)}</td><td>${esc(a.kind)}</td><td>${esc(a.method)}</td><td class="n">${fmtN(a.cost_open)}</td><td class="n">${fmtN(a.add_cost)}</td><td class="n">${fmtN(a.del_cost)}</td><td class="n">${fmtN(r.dep)}</td><td class="n">${fmtN(r.net_close)}</td><td><button class="btn" data-e="${a.id}">Edit</button> <button class="btn" data-d="${a.id}">Delete</button></td></tr>`; }).join("") : `<tr><td colspan="9">No assets yet.</td></tr>`) +
        `</tbody></table><h4>Totals</h4><table class="plain"><tbody>` + Object.entries(c.totals).map(([k, t]) => `<tr><td>${esc(k)}</td><td class="n">Depreciation ${fmtN(t.dep)}</td><td class="n">Net block ${fmtN(t.net_close)}</td></tr>`).join("") + `</tbody></table>` +
        `<h4>Income-tax blocks (${esc(c.tax_citation)})</h4><table class="plain"><thead><tr><th>Block</th><th class="n">Rate %</th><th class="n">Opening WDV</th><th class="n">Additions ≥180 days</th><th class="n">Additions &lt;180 days</th><th class="n">Sales</th><th class="n">Depreciation</th><th class="n">Closing WDV</th></tr></thead><tbody>` +
        (c.blocks.length ? c.blocks.map(b => `<tr><td>${esc(b.label)}${b.flag ? `<div class="bad">${esc(b.flag)}</div>` : ""}</td><td class="n">${b.rate}</td><td class="n">${fmtN(b.wdv_open)}</td><td class="n">${fmtN(b.additions_full)}</td><td class="n">${fmtN(b.additions_half)}</td><td class="n">${fmtN(b.proceeds)}</td><td class="n">${fmtN(b.dep)}</td><td class="n">${fmtN(b.wdv_close)}</td></tr>`).join("") : `<tr><td colspan="8">No tax blocks set.</td></tr>`) + `</tbody></table>` +
        (c.timing_difference == null ? "" : `<p>Book net block less tax WDV (timing difference, for deferred tax): <b>${fmtN(c.timing_difference)}</b></p>`) + c.warnings.map(w => `<p class="muted">• ${esc(w)}</p>`).join("");
      const bp = $("#bProp"); if (bp) bp.onclick = () => dialog("Propose the depreciation entry", `<p class="muted">Debit the depreciation ledger and credit the accumulated depreciation ledger by the difference (${fmtN(depTie.diff)}). A different person approves it before it reaches the trial balance.</p><div class="field"><label>Reason (recorded)</label><input class="inp" id="prR" style="width:100%"></div>`, async ov => {
        await api("fa.propose_tb_entry", { eng_id, reason: ov.querySelector("#prR").value }); toast("Proposed: waiting for approval"); await refresh(); }, "Propose");
      ct.querySelectorAll("button[data-ap]").forEach(b => b.onclick = guard(async () => { const r = await api("fa.approve_tb_entry", { eng_id, proposal_id: +b.dataset.ap }); toast(`Posted ${fmtN(r.amount)} as entry ${r.entry_no}` + (r.new_ledgers ? " - map the new ledger" : "")); await refresh(); }));
      ct.querySelectorAll("button[data-rj]").forEach(b => b.onclick = () => dialog("Reject proposal", `<div class="field"><label>Reason</label><input class="inp" id="rjR" style="width:100%"></div>`, async ov => { await api("fa.reject_tb_entry", { eng_id, proposal_id: +b.dataset.rj, reason: ov.querySelector("#rjR").value }); await refresh(); }, "Reject"));
      ct.querySelectorAll("button[data-e]").forEach(b => b.onclick = () => edit(l.assets.find(a => a.id === +b.dataset.e)));
      ct.querySelectorAll("button[data-d]").forEach(b => b.onclick = guard(async () => { await api("fa.delete_asset", { eng_id, asset_id: +b.dataset.d }); await refresh(); }));
    }
    function edit(a) {
      a = a || { kind: "PPE", method: "SLM", residual_pct: 5 };
      const lives = `<option value="">(none / own life)</option>` + cat.useful_life.map(u => `<option value="${u.key}" ${a.life_key === u.key ? "selected" : ""}>${esc(u.label)} — ${u.years} yrs</option>`).join("");
      const blocks = `<option value="">(no tax block)</option>` + cat.tax_rates.map(u => `<option value="${u.key}" ${a.it_rate_key === u.key ? "selected" : ""}>${esc(u.label)} — ${u.rate}%</option>`).join("");
      const f = (id, label, v, w) => `<div class="field" style="display:inline-block;margin-right:10px"><label>${label}</label><input class="inp" id="${id}" style="width:${w || 120}px" value="${v == null ? "" : esc(v)}"></div>`;
      dialog(a.id ? "Edit asset" : "Add asset", `<div class="field"><label>Description</label><input class="inp" id="fDesc" style="width:100%" value="${esc(a.description || "")}"></div>
        <div class="field" style="display:inline-block;margin-right:10px"><label>Kind</label><select class="inp" id="fKind"><option ${a.kind === "PPE" ? "selected" : ""}>PPE</option><option ${a.kind === "INTANGIBLE" ? "selected" : ""}>INTANGIBLE</option></select></div>
        <div class="field" style="display:inline-block;margin-right:10px"><label>Method</label><select class="inp" id="fMeth"><option value="SLM" ${a.method === "SLM" ? "selected" : ""}>Straight line</option><option value="WDV" ${a.method === "WDV" ? "selected" : ""}>Written down value</option><option value="NONE" ${a.method === "NONE" ? "selected" : ""}>Not depreciated (land, CWIP)</option></select></div><br>
        ${f("fCo", "Opening cost", a.cost_open)}${f("fAo", "Opening accumulated depreciation", a.accdep_open, 160)}<br>
        ${f("fAc", "Addition cost", a.add_cost)}${f("fAd", "Addition date (YYYY-MM-DD)", a.add_date)}<br>
        ${f("fDc", "Disposal cost", a.del_cost)}${f("fDa", "Accum. dep. on disposal", a.del_accdep)}${f("fDd", "Disposal date", a.del_date)}${f("fDp", "Sale proceeds", a.proceeds)}<br>
        <div class="field"><label>Useful-life class (Schedule II)</label><select class="inp" id="fLk">${lives}</select></div>
        ${f("fLy", "Useful life (years)", a.life_years, 90)}${f("fRes", "Residual % (max " + cat.residual_max_pct + ")", a.residual_pct, 90)}${f("fLr", "Reason if life differs from the class", a.life_reason, 240)}
        <div class="field"><label>Income-tax block</label><select class="inp" id="fBk">${blocks}</select></div>`, async ov => {
        const g = id => ov.querySelector("#" + id).value.trim();
        await api("fa.save_asset", { eng_id, asset_id: a.id || null, asset: { kind: g("fKind"), method: g("fMeth"), description: g("fDesc"), cost_open: num(g("fCo")), accdep_open: num(g("fAo")),
          add_cost: num(g("fAc")), add_date: g("fAd") || null, del_cost: num(g("fDc")), del_accdep: num(g("fDa")), del_date: g("fDd") || null, proceeds: num(g("fDp")),
          life_key: g("fLk") || null, life_years: num(g("fLy")), life_reason: g("fLr"), residual_pct: g("fRes") === "" ? 5 : +g("fRes"), it_rate_key: g("fBk") || null } });
        await refresh();
      }, "Save");
    }
    $("#bAdd").onclick = () => edit(null);
    $("#bBlk").onclick = () => dialog("Tax block", `<div class="field"><label>Block</label><select class="inp" id="kB">${cat.tax_rates.map(u => `<option value="${u.key}">${esc(u.label)} — ${u.rate}%</option>`).join("")}</select></div>
      <div class="field"><label>Opening WDV</label><input class="inp" id="kW"></div><div class="field"><label>Sale proceeds in the year</label><input class="inp" id="kP" value="0"></div>`, async ov => {
      await api("fa.save_block", { eng_id, rate_key: ov.querySelector("#kB").value, wdv_open: num(ov.querySelector("#kW").value), proceeds: num(ov.querySelector("#kP").value) }); await refresh(); }, "Save");
    $("#bPost").onclick = guard(async () => {
      const m = await api("mapping.list", { eng_id });
      dialog("Post depreciation to the trial balance", `<p class="muted">Posts one balanced entry through Adjustments: debit the depreciation ledger, credit the accumulated depreciation ledger. The amount is the register's charge for the kind.</p>
        <div class="field"><label>Kind</label><select class="inp" id="pK"><option>PPE</option><option>INTANGIBLE</option></select></div>
        <div class="field"><label>Depreciation expense ledger (existing name, or a new name)</label><input class="inp" id="pD" value="Depreciation"></div>
        <div class="field"><label>Accumulated depreciation ledger</label><select class="inp" id="pA">${m.rows.map(r => `<option value="${r.tb_line_id}">${esc(r.ledger_name)}</option>`).join("")}</select></div>`, async ov => {
        const out = await api("fa.post_depreciation", { eng_id, kind: ov.querySelector("#pK").value, dep_ledger: ov.querySelector("#pD").value, accdep_ledger_id: +ov.querySelector("#pA").value });
        toast(`Posted ${fmtN(out.amount)} as entry ${out.entry_no}` + (out.new_ledgers ? " — map the new ledger" : "")); await refresh(); }, "Post");
    });
    await refresh();
  }

  // ---------------------------------------------------------------- Notes and own layouts (S5)
  async function vNotes() {
    const ct = frame("Notes and layouts", "", "pad");
    if (!needEng(ct)) return;
    const eng_id = S.eng.id;
    async function refresh() {
      const [l, dc] = await Promise.all([api("layout.list", { eng_id }), api("disclosure.checklist", { eng_id })]);
      const chip = { "present": "ok", "blank – unmapped": "bad", "not applicable": "muted", "needs input": "pend" };
      const kindName = { note: "Note", statement: "Statement", schedule_iii: "Schedule III" };
      ct.innerHTML = `<h4>Disclosure checklist</h4><p class="muted">${Object.entries(dc.counts).map(([k, v]) => `${esc(k)}: <b>${v}</b>`).join(" &nbsp; ")}</p>
        <table class="plain"><thead><tr><th>#</th><th>Kind</th><th>Ref</th><th>Disclosure</th><th>Status</th><th>Detail</th></tr></thead><tbody>${dc.rows.map(r => `<tr><td>${r.order}</td><td>${kindName[r.kind] || esc(r.kind)}</td><td>${esc(r.kind === "schedule_iii" ? "" : r.ref)}</td><td>${esc(r.title)}</td><td><span class="tag ${chip[r.status] || ""}">${esc(r.status)}</span></td><td class="muted">${esc(r.detail)}</td></tr>`).join("")}</tbody></table>
        ${dc.left_out.length ? `<p class="muted">Not checked (not listed in the verified rules): ${dc.left_out.map(x => esc(x.item)).join("; ")}.</p>` : ""}
        <p>Notes follow the order of the items disclosed under each heading, and an item with no mapped ledger is shown blank. Choose <b>Notes: face only</b> on the Statements screen if the company does not tie every line to a note.</p>
        <h4>Your own layout pattern</h4><p class="muted">A layout puts the master lines onto your own face lines in your own order, with your labels and your choice of which lines carry a note. Start from the standard layout, change it step by step, and generate with it from the Statements screen. A layout can never drop a balance: every line with an amount must sit on one of your lines.</p>
        <p>Saved: ${l.layouts.length ? l.layouts.map(x => `<button class="btn" data-n="${esc(x.name)}">${esc(x.name)}</button> <button class="btn" data-x="${esc(x.name)}" title="Delete">×</button>`).join(" ") : "none yet"}</p>
        <div class="field"><label>Layout name</label><input class="inp" id="lName" value="Office"></div>
        <div class="field"><label>Layout (JSON)</label><textarea class="inp" id="lSpec" rows="14" style="width:100%;font-family:monospace"></textarea></div>
        ${kbd("Load standard", "", false, "bStd")}${kbd("Save layout", "", true, "bSave")}
        <h4>Or paste the pattern you use today</h4><p class="muted">One line per row: <code>statement, type, label, master codes (separated by +), note (Y/N), op</code> — statement BS, PL or OCI; type line, subtotal, total or section; op + or -.</p>
        <textarea class="inp" id="lCsv" rows="6" style="width:100%;font-family:monospace" placeholder="BS,line,Capital account,CO_EL001+CO_EL002,Y,+"></textarea>${kbd("Build layout from rows", "", false, "bCsv")}`;
      ct.querySelectorAll("button[data-n]").forEach(b => b.onclick = guard(async () => { const r = await api("layout.get", { eng_id, name: b.dataset.n }); $("#lName").value = b.dataset.n; $("#lSpec").value = JSON.stringify(r.spec, null, 1); }));
      ct.querySelectorAll("button[data-x]").forEach(b => b.onclick = guard(async () => { await api("layout.delete", { eng_id, name: b.dataset.x }); await refresh(); }));
      $("#bStd").onclick = guard(async () => { const r = await api("layout.starter", { eng_id }); $("#lSpec").value = JSON.stringify(r.spec, null, 1); });
      $("#bSave").onclick = guard(async () => { await api("layout.save", { eng_id, name: $("#lName").value, spec: JSON.parse($("#lSpec").value) }); toast("Layout saved"); await refresh(); });
      $("#bCsv").onclick = guard(async () => {
        const rows = $("#lCsv").value.split("\n").map(x => x.trim()).filter(Boolean).map(x => { const p = x.split(","); return { statement: p[0], type: p[1], label: p[2], codes: (p[3] || "").replace(/\+/g, ","), note: p[4], op: p[5] || "+" }; });
        await api("layout.import_rows", { eng_id, name: $("#lName").value, rows }); toast("Layout saved"); await refresh(); });
    }
    await refresh();
  }

  // ---------------------------------------------------------------- Reports (S7)
  async function vReports() {
    const ct = frame("Reports", "", "pad");
    if (!needEng(ct)) return;
    const eng_id = S.eng.id;
    async function refresh() {
      const [a, f] = await Promise.all([api("applicability.run", { eng_id }), api("applicability.facts", { eng_id })]);
      const val = x => (x.value === undefined || x.value === null ? "" : String(x.value));
      const groups = [...new Set(f.facts.map(x => x.group || ""))];
      const facts = groups.flatMap(g => f.facts.filter(x => (x.group || "") === g));
      const stInp = x => `<select class="inp fv-st"><option value="">not yet answered</option>${x.choices.map(c => `<option ${x.value && x.value.status === c ? "selected" : ""}>${esc(c)}</option>`).join("")}</select><br><textarea class="inp fv-rm" rows="2" style="width:260px" placeholder="${x.remark_required && x.remark_required.length ? "Remark (printed as the text for: " + esc(x.remark_required.join(", ")) + ")" : "Remark (optional)"}">${esc((x.value && x.value.remark) || "")}</textarea>`;
      ct.innerHTML = `<h4>What applies</h4><table class="plain"><thead><tr><th>Decision</th><th>Result</th><th>Why</th><th>Rule</th></tr></thead><tbody>` +
        a.decisions.map(d => `<tr><td>${esc(d.name)}</td><td class="${d.result === null ? "bad" : "ok"}">${d.result === null ? "undetermined" : esc(String(d.result))}</td><td>${esc(d.why)}${d.missing.length ? `<div class="bad">Missing: ${esc(d.missing.join(", "))}</div>` : ""}</td><td class="muted">${esc(d.rule)}</td></tr>`).join("") + `</tbody></table>` +
        (a.unverified_rules.length ? `<p class="bad">Unverified rules in use: ${esc(a.unverified_rules.join(", "))}</p>` : "") +
        `<h4>Drafts</h4><p>${kbd("Auditor's report", "", false, "bAud")} ${kbd("Board's report", "", false, "bBoard")} ${kbd("AGM notice", "", false, "bAgm")} ${kbd("Check dates", "", false, "bDates")} ${kbd("Suggest facts from TB", "", false, "bSug")} ${kbd("Word files", "", true, "bWord")} ${kbd("Word drafts (gaps marked)", "", false, "bWordD")}</p><div id="rOut"></div>
        <h4>Facts and evidence</h4><p class="muted">Each answer needs where it comes from. The opinion, UDIN and dates are the signing auditor's.</p><table class="plain"><thead><tr><th>Fact</th><th>Answer</th><th>Evidence</th><th></th></tr></thead><tbody>` +
        facts.map((x, i) => { const head = !i || facts[i - 1].group !== x.group ? `<tr><th colspan="4" style="text-align:left;padding-top:12px">${esc(x.group || "")}</th></tr>` : ""; const inp = x.type === "status" ? stInp(x) : x.type === "choice" ? `<select class="inp fv"><option value=""></option>${x.choices.map(c => `<option ${val(x) === c ? "selected" : ""}>${esc(c)}</option>`).join("")}</select>` : x.type === "bool" ? `<select class="inp fv"><option value=""></option><option ${val(x) === "true" ? "selected" : ""} value="true">Yes</option><option ${val(x) === "false" ? "selected" : ""} value="false">No</option></select>` : x.type === "text" ? `<textarea class="inp fv" rows="2" style="width:260px">${esc(val(x))}</textarea>` : `<input class="inp fv" style="width:150px" value="${esc(val(x))}" placeholder="${x.type === "date" ? "YYYY-MM-DD" : ""}">`;
          return head + `<tr data-k="${x.key}"><td>${esc(x.label)}</td><td>${inp}</td><td><input class="inp fe" style="width:200px" value="${esc(x.evidence || "")}"></td><td><button class="btn fs">Save</button></td></tr>`; }).join("") + `</tbody></table>`;
      ct.querySelectorAll("button.fs").forEach(b => b.onclick = guard(async () => { const tr = b.closest("tr"); await api("applicability.set_fact", { eng_id, key: tr.dataset.k, value: tr.querySelector(".fv") ? tr.querySelector(".fv").value : JSON.stringify({ status: tr.querySelector(".fv-st").value, remark: tr.querySelector(".fv-rm").value }), evidence: tr.querySelector(".fe").value }); toast("Saved"); await refresh(); }));
      const show = (r, extra) => { $("#rOut").innerHTML = `${r.banner ? `<p class="bad">${esc(r.banner)}</p>` : ""}${r.missing && r.missing.length ? `<p class="bad">Still needed: ${esc(r.missing.join("; "))}</p>` : ""}${extra || ""}<pre style="white-space:pre-wrap;border:1px solid var(--line);padding:10px">${esc(r.text || "")}</pre>`; };
      $("#bAud").onclick = guard(async () => show(await api("reports.auditor_draft", { eng_id })));
      $("#bBoard").onclick = guard(async () => show(await api("reports.board_draft", { eng_id })));
      $("#bAgm").onclick = guard(async () => { const r = await api("reports.agm_draft", { eng_id }); show(r, r.date_findings.map(x => `<p class="${x.severity === "error" ? "bad" : "muted"}">${esc(x.severity)}: ${esc(x.message)}</p>`).join("")); });
      $("#bDates").onclick = guard(async () => { const r = await api("reports.check_dates", { eng_id }); $("#rOut").innerHTML = r.findings.length ? r.findings.map(x => `<p class="${x.severity === "error" ? "bad" : "muted"}">${esc(x.severity)}: ${esc(x.message)}</p>`).join("") : `<p class="ok">Date chain and clear days are in order.</p>`; });
      const word = async allow_draft => { const r = await api("reports.word_export", { eng_id, allow_draft }); $("#rOut").innerHTML = Object.entries(r.documents).map(([k, d]) => `<div style="margin-bottom:10px"><b>${esc(k)}</b>: ${d.written ? `<span class="${d.draft ? "bad" : "ok"}">${d.draft ? "draft written" : "written"}</span> <span class="muted">${esc(d.path)}</span>` : `<span class="bad">not written: answer these first</span>`}${d.missing.length ? listHtml(d.missing, "bad") : ""}${(d.date_checks || []).map(x => `<p class="bad">${esc(x)}</p>`).join("")}</div>`).join(""); };
      $("#bWord").onclick = guard(() => word(false));
      $("#bWordD").onclick = guard(() => word(true));
      $("#bSug").onclick = guard(async () => { const r = await api("applicability.suggest", { eng_id }); $("#rOut").innerHTML = (r.suggestions.length ? `<table class="plain"><tbody>${r.suggestions.map(s => `<tr><td>${esc(s.key)}</td><td class="n">${fmtN(s.value)}</td><td class="muted">${esc(s.basis)}</td></tr>`).join("")}</tbody></table>` : "") + `<p class="muted">${esc(r.note || "")}</p>`; });
    }
    await refresh();
  }


  // ---------------------------------------------------------------- Tax, EPS, Receipts and Payments, Consolidation
  function dataTable(cols, rows) {
    return `<table class="plain"><thead><tr>${cols.map(c => `<th${c[2] ? ` class="n"` : ""}>${esc(c[1])}</th>`).join("")}</tr></thead><tbody>` +
      rows.map(r => `<tr>${cols.map(c => { const v = r[c[0]]; return `<td${c[2] ? ` class="n"` : ""}>${v == null ? "" : (c[2] && typeof v === "number" ? fmtN(v) : esc(String(v)))}</td>`; }).join("")}</tr>`).join("") + `</tbody></table>`;
  }
  const numOrNull = el => { const v = el.value.trim(); return v === "" ? null : Number(v); };
  const listHtml = (items, cls) => (items && items.length ? `<ul class="${cls || "muted"}">${items.map(x => `<li>${esc(x)}</li>`).join("")}</ul>` : "");
  const tieHtml = t => (t && t.length ? `<h4>Tie-outs</h4>` + `<table class="plain"><thead><tr><th>Check</th><th class="n">Left</th><th class="n">Right</th><th class="n">Difference</th><th></th></tr></thead><tbody>` +
    t.map(x => `<tr><td>${esc(x.what)}</td><td class="n">${fmtN(x.left)}</td><td class="n">${fmtN(x.right)}</td><td class="n">${fmtN(x.diff)}</td><td class="${x.ok ? "ok" : "bad"}">${x.ok ? "Pass" : "FAIL"}</td></tr>`).join("") + `</tbody></table>` : "");
  const diffLine = (label, tb, diff, flag) => `<p>${esc(label)}: trial balance <b>${tb == null ? "n/a" : fmtN(tb)}</b> · difference <b class="${flag ? "bad" : "ok"}">${diff == null ? "n/a" : fmtN(diff)}</b></p>`;

  async function vTax() {
    const ct = frame("Tax computation", "", "pad");
    if (!needEng(ct)) return;
    if (!navShown("tax")) { ct.innerHTML = `<p class="muted">The tax computation is for companies (Division I or II) only.</p>`; return; }
    const eng_id = S.eng.id;
    async function refresh() {
      const inp = await api("tax.inputs", { eng_id });
      const st = inp.settings || {}, v = x => (x == null ? "" : esc(String(x)));
      const tl = st.turnover_within_limit;
      ct.innerHTML = `<h4>Regime and settings</h4><div class="row">
        <div class="field"><label>Regime</label><select class="inp" id="tReg">${inp.regimes.map(r => `<option ${st.regime === r ? "selected" : ""}>${esc(r)}</option>`).join("")}</select></div>
        <div class="field"><label>Turnover within limit</label><select class="inp" id="tTl"><option value="">(not stated)</option><option value="true" ${tl === 1 || tl === true ? "selected" : ""}>Yes</option><option value="false" ${tl === 0 || tl === false ? "selected" : ""}>No</option></select></div>
        <div class="field"><label>Tax depreciation</label><input class="inp" id="tTd" value="${v(st.tax_depreciation)}"></div>
        <div class="field"><label>Book depreciation</label><input class="inp" id="tBd" value="${v(st.book_depreciation)}"></div></div>
        <div class="row"><div class="field"><label>MAT book profit</label><input class="inp" id="tMb" value="${v(st.mat_book_profit)}"></div>
        <div class="field"><label>Deferred tax rate %</label><input class="inp" id="tDr" value="${v(st.dt_rate)}"></div>
        <div class="field"><label>Opening deferred tax on PPE</label><input class="inp" id="tPo" value="${v(st.ppe_opening_dt)}"></div>
        <div class="field" style="flex:1"><label>Evidence for the regime (Form 10-IC, last return...)</label><input class="inp" id="tEv" style="width:100%" value="${v(st.evidence)}"></div></div>
        <p>${kbd("Save settings", "", true, "bTSave")}</p>
        <h4>Items</h4>${inp.items.length ? `<table class="plain"><thead><tr><th>Kind</th><th>Section</th><th>Description</th><th class="n">Amount</th><th>Reason</th><th></th></tr></thead><tbody>` +
          inp.items.map(i => `<tr><td>${esc(i.kind)}${i.direction ? ` <span class="muted">(${esc(i.direction)})</span>` : ""}</td><td>${esc(i.section || "")}</td><td>${esc(i.description)}</td><td class="n">${fmtN(i.amount)}</td><td class="muted">${esc(i.reason)}</td><td><button class="btn" data-e="${i.id}">Edit</button> <button class="btn" data-d="${i.id}">Remove</button></td></tr>`).join("") + `</tbody></table>` : `<p class="muted">No items yet.</p>`}
        <p>${kbd("Add item", "", false, "bTAdd")}</p>
        <h4>Computation</h4><p>${kbd("Current tax", "", true, "bTCur")} ${kbd("Deferred tax", "", false, "bTDef")} ${kbd("Reconciliation", "", false, "bTRec")}</p><div id="tOut"></div>`;
      $("#bTSave").onclick = guard(async () => {
        await api("tax.save_settings", { eng_id, regime: $("#tReg").value, evidence: $("#tEv").value, turnover_within_limit: $("#tTl").value === "" ? null : $("#tTl").value === "true",
          tax_depreciation: numOrNull($("#tTd")), book_depreciation: numOrNull($("#tBd")), mat_book_profit: numOrNull($("#tMb")), dt_rate: numOrNull($("#tDr")), ppe_opening_dt: numOrNull($("#tPo")) });
        toast("Settings saved"); saved(); await refresh();
      });
      const itemDlg = it => {
        it = it || {};
        dialog(it.id ? "Edit tax item" : "Add tax item", `<div class="row"><div class="field"><label>Kind</label><select class="inp" id="xK">${inp.kinds.map(k => `<option ${it.kind === k ? "selected" : ""}>${esc(k)}</option>`).join("")}</select></div>
          <div class="field"><label>Section</label><input class="inp" id="xS" value="${esc(it.section || "")}" placeholder="37(1), 40(a)(ia), 43B"></div>
          <div class="field"><label>Amount</label><input class="inp" id="xA" value="${it.amount == null ? "" : esc(String(it.amount))}"></div></div>
          <div class="field"><label>Description</label><input class="inp" id="xD" style="width:100%" value="${esc(it.description || "")}"></div>
          <div class="field"><label>Reason</label><input class="inp" id="xR" style="width:100%" value="${esc(it.reason || "")}"></div>
          <div class="row"><div class="field"><label>Temporary: direction</label><select class="inp" id="xDir"><option value=""></option><option ${it.direction === "deductible" ? "selected" : ""}>deductible</option><option ${it.direction === "taxable" ? "selected" : ""}>taxable</option></select></div>
          <div class="field"><label>Recognise deferred tax asset</label><select class="inp" id="xRec"><option value="true">Yes</option><option value="false" ${it.recognise === 0 ? "selected" : ""}>No</option></select></div>
          <div class="field"><label>Opening deferred tax</label><input class="inp" id="xO" value="${it.opening_dt ? esc(String(it.opening_dt)) : ""}"></div>
          <div class="field"><label>Through OCI</label><input class="inp" id="xOci" value="${it.oci_dt ? esc(String(it.oci_dt)) : ""}"></div></div>`, async ov => {
          const q = id => ov.querySelector(id);
          const item = { kind: q("#xK").value, section: q("#xS").value, description: q("#xD").value, reason: q("#xR").value, amount: numOrNull(q("#xA")) };
          if (item.kind === "temporary") Object.assign(item, { direction: q("#xDir").value, recognise: q("#xRec").value === "true", opening_dt: numOrNull(q("#xO")), oci_dt: numOrNull(q("#xOci")) });
          await api("tax.save_item", it.id ? { eng_id, item, item_id: it.id } : { eng_id, item });
          toast("Item saved"); saved(); await refresh();
        }, "Save");
      };
      $("#bTAdd").onclick = () => itemDlg();
      ct.querySelectorAll("button[data-e]").forEach(b => b.onclick = () => itemDlg(inp.items.find(i => i.id === +b.dataset.e)));
      ct.querySelectorAll("button[data-d]").forEach(b => b.onclick = guard(async () => { await api("tax.delete_item", { eng_id, item_id: +b.dataset.d }); toast("Item removed"); await refresh(); }));
      const out = h => { $("#tOut").innerHTML = h; };
      $("#bTCur").onclick = guard(async () => {
        const r = await api("tax.current", { eng_id });
        out(`<h4>Current tax (${esc(r.regime)})</h4>` + dataTable([["ref", "Ref"], ["label", "Particulars"], ["amount", "Amount", 1], ["source", "Source"]], r.rows) +
          `<p>Total income <b>${r.total_income == null ? "n/a" : fmtN(r.total_income)}</b> · proposed current tax <b>${r.proposed_current_tax == null ? "n/a" : fmtN(r.proposed_current_tax)}</b></p>` +
          diffLine("Current tax", r.tb_current_tax, r.difference, r.difference_flag) + listHtml(r.gaps, "bad") + listHtml(r.warnings));
      });
      $("#bTDef").onclick = guard(async () => {
        const r = await api("tax.deferred", { eng_id });
        out(`<h4>Deferred tax (${esc(r.standard)})</h4><p class="muted">Rate ${r.rate == null ? "n/a" : esc(String(r.rate))}% · ${esc(r.rate_source || "")}</p>` +
          dataTable([["label", "Item"], ["difference", "Difference", 1], ["direction", "Direction"], ["recognised_dt", "Recognised DT", 1], ["unrecognised_dt", "Unrecognised", 1], ["opening_dt", "Opening", 1]], r.rows) +
          (r.closing_net == null ? "" : `<p>Closing net DT <b>${fmtN(r.closing_net)}</b> (asset +) · P&amp;L charge <b>${fmtN(r.pl_charge)}</b></p>`) +
          diffLine("P&L deferred tax", r.tb_pl_deferred, r.pl_difference, r.pl_difference_flag) + diffLine("Net deferred tax balance", r.tb_net_dt, r.bs_difference, r.bs_difference_flag) +
          listHtml(r.gaps, "bad") + listHtml(r.warnings));
      });
      $("#bTRec").onclick = guard(async () => {
        const r = await api("tax.reconciliation", { eng_id });
        out(`<h4>Tax expense reconciliation (${esc(r.standard)})</h4>` + dataTable([["label", "Particulars"], ["amount", "Amount", 1], ["source", "Source"]], r.rows) +
          `<p>Tax expense <b>${fmtN(r.tax_expense)}</b> · expected at the applicable rate <b>${fmtN(r.expected_tax)}</b> · effective rate <b>${r.effective_tax_rate == null ? "n/a" : esc(String(r.effective_tax_rate)) + "%"}</b></p>` +
          `<p class="${r.unexplained_flag ? "bad" : "ok"}">Unexplained difference: ${fmtN(r.unexplained)}</p>` + listHtml(r.warnings));
      });
    }
    await refresh();
  }

  async function vEps() {
    const ct = frame("Earnings per share", kbd("Compute", "", true, "bEps") + kbd("Enter share facts", "", false, "bEpsF"), "pad");
    if (!needEng(ct)) return;
    if (!navShown("eps")) { ct.innerHTML = `<p class="muted">EPS applies to companies (Division I or II) only.</p>`; return; }
    ct.innerHTML = `<p class="muted">EPS is worked out from the share facts (the eps_* facts on the Reports screen, each with its evidence) and the profit for the year.</p><div id="eOut"></div>`;
    $("#bEpsF").onclick = () => go("reports");
    $("#bEps").onclick = guard(async () => {
      const r = await api("eps.compute", { eng_id: S.eng.id });
      $("#eOut").innerHTML = `<h4>${esc(r.title)}</h4>` + dataTable([["label", "Particulars"], ["amount", "Current year", 1], ["py_amount", "Previous year", 1]], r.rows) +
        (r.gaps && r.gaps.length ? `<p class="bad">Gaps: enter these on the Reports screen</p>${listHtml(r.gaps, "bad")}` : `<p class="ok">No gaps.</p>`) + listHtml(r.remarks);
    });
  }

  async function vRp() {
    const ct = frame("Receipts and Payments", "", "pad");
    if (!needEng(ct)) return;
    if (!navShown("rp")) { ct.innerHTML = `<p class="muted">The Receipts and Payments Account is for non-company entities only (trusts, NPOs, societies, AOPs / BOIs, and as a cash cross-check for proprietors and firms). Companies and LLPs prepare a cash flow statement; its mode is set in the client master.</p>`; return; }
    const scope = await api("rp.applies", { eng_id: S.eng.id });
    const eng_id = S.eng.id;
    function show(r) {
      let h = "";
      if (r.imports && r.imports.length) h += `<h4>Cash-books loaded</h4>` + dataTable([["year", "Year"], ["file_name", "File"], ["rows", "Rows"], ["opening", "Opening", 1], ["imported_at", "At"]], r.imports);
      if (r.blocked) {
        h += `<p class="bad">Blocked:</p>${listHtml(r.reasons, "bad")}`;
        if (r.gaps && r.gaps.length) h += `<h4>Gaps</h4>` + dataTable([["year", "Year"], ["what", "Check"], ["opening", "Opening", 1], ["receipts", "Receipts", 1], ["payments", "Payments", 1], ["computed_closing", "Computed closing", 1], ["tb_closing", "TB closing", 1], ["difference", "Difference", 1]], r.gaps);
        h += tieHtml(r.tie_outs);
      } else if (r.generated === false) h += `<p class="muted">Not generated yet.</p>`;
      else {
        h += `<p class="${r.current ? "ok" : "bad"}">${r.current ? "Current." : esc(r.reason || "Out of date; generate again.")} <span class="muted">${esc(r.units || "")}</span></p>` + stmtTable(r.statement) + tieHtml(r.tie_outs) + listHtml(r.warnings);
      }
      $("#rpOut").innerHTML = h;
    }
    ct.innerHTML = `${scope.kind === "cross_check" ? `<p class="bad">${esc(scope.reason)}.</p>` : ""}<p class="muted">The trial balance carries balances, not cash movements: load a cash-book summary (Date, Head, Type, Amount, Capital/Revenue). The TB supplies the opening and closing cash and bank.</p>
      <div class="row"><div class="field"><label>Cash-book file</label><input type="file" id="rpFile" accept=".xlsx,.xls,.csv"></div>
      <div class="field"><label>Year</label><select class="inp" id="rpYear"><option value="CY">This year</option><option value="PY">Prior year</option></select></div>
      <div class="field"><label>Opening cash and bank (prior year only)</label><input class="inp" id="rpOpen"></div>
      <div class="field"><label>&nbsp;</label>${kbd("Import cash-book", "", false, "bRpImp")}</div></div>
      <p><select class="inp" id="rpUnits"><option value="rupees">Rupees</option><option value="thousands">Thousands</option><option value="lakhs">Lakhs</option><option value="crores">Crores</option></select> ${kbd("Generate", "", true, "bRpGen")}</p><div id="rpOut"></div>`;
    $("#bRpImp").onclick = guard(async () => {
      const f = $("#rpFile").files[0];
      if (!f) { toast("Choose the cash-book file first"); return; }
      const year = $("#rpYear").value;
      const r = await api("rp.import_cashbook", { eng_id, filename: f.name, content_b64: arrayBufferToB64(await f.arrayBuffer()), year, opening: year === "PY" ? numOrNull($("#rpOpen")) : null });
      toast(`Loaded ${r.rows} rows: receipts ${fmtN(r.receipts)}, payments ${fmtN(r.payments)}`, 6000);
      if (r.heads_not_in_master.length) toast("Heads not in the master: " + r.heads_not_in_master.join(", "), 8000);
      show(await api("rp.get", { eng_id })); saved();
    });
    $("#bRpGen").onclick = guard(async () => { const r = await api("rp.generate", { eng_id, units: $("#rpUnits").value }); show(r.blocked ? { ...r, imports: (await api("rp.get", { eng_id })).imports } : await api("rp.get", { eng_id })); saved(); });
    show(await api("rp.get", { eng_id }));
  }

  async function vConsol() {
    const ct = frame("Consolidation", "", "pad");
    if (!needEng(ct)) return;
    if (!navShown("consol")) { ct.innerHTML = `<p class="muted">Consolidation is for companies (Division I or II) only.</p>`; return; }
    const eng_id = S.eng.id, fmt = S.eng.division || "DIV1";
    const cl = await api("client.list");
    const others = [];
    cl.clients.forEach(c => c.engagements.forEach(e => { if (e.id !== eng_id && e.fy === S.eng.fy && (e.division || "DIV1") === fmt && e.entity_type === "COMPANY") others.push({ id: e.id, label: `${c.name} (engagement ${e.id})` }); }));
    const g0 = await api("consol.get", { eng_id });
    const members = [{ id: eng_id, label: `${S.eng.client_name} (parent, ${eng_id})` }, ...((g0.group && g0.group.subsidiaries) || []).map(m => { const o = others.find(x => x.id === m.eng_id); return { id: m.eng_id, label: o ? o.label : `engagement ${m.eng_id}` }; })];
    const opt = (list, sel) => `<option value=""></option>` + list.map(o => `<option value="${o.id}" ${String(sel) === String(o.id) ? "selected" : ""}>${esc(o.label)}</option>`).join("");
    const subRow = m => { m = m || {}; return `<tr class="sub"><td><select class="inp sE">${opt(others, m.eng_id)}</select></td><td><input class="inp sP" style="width:70px" value="${esc(m.ownership_pct || "")}"></td><td><input class="inp sD" style="width:110px" placeholder="YYYY-MM-DD" value="${esc(m.acquisition_date || "")}"></td><td><input class="inp sI" style="width:90px" value="${esc(m.investment_code || "")}"></td><td><input class="inp sC" style="width:100px" value="${esc(m.cost || "")}"></td><td><input class="inp sS" style="width:100px" value="${esc(m.share_capital_at_acq || "")}"></td><td><input class="inp sR" style="width:100px" value="${esc(m.reserves_at_acq || "")}"></td></tr>`; };
    const pairRow = p => { p = p || {}; return `<tr class="pair"><td><select class="inp pA">${opt(members, p.eng_a)}</select></td><td><input class="inp pCa" style="width:80px" value="${esc(p.code_a || "")}"></td><td><select class="inp pB">${opt(members, p.eng_b)}</select></td><td><input class="inp pCb" style="width:80px" value="${esc(p.code_b || "")}"></td><td><input class="inp pAm" style="width:100px" value="${esc(p.amount || "")}"></td><td><input class="inp pAb" style="width:100px" value="${esc(p.amount_b || "")}"></td><td><input class="inp pN" style="width:160px" value="${esc(p.narration || "")}"></td></tr>`; };
    ct.innerHTML = `<p class="muted">Members must be companies in the same format (${esc(fmt)}) and year, each with current statements.</p>
      <h4>Subsidiaries</h4><table class="plain"><thead><tr><th>Subsidiary</th><th>Ownership %</th><th>Acquired on</th><th>Investment line code</th><th>Cost</th><th>Share capital at acquisition</th><th>Reserves at acquisition</th></tr></thead><tbody id="cSub">${((g0.group && g0.group.subsidiaries) || []).map(subRow).join("") || subRow()}</tbody></table>
      <p>${kbd("Add row", "", false, "bCSubAdd")} ${kbd("Save group", "", true, "bCGrp")}</p>
      <h4>Intercompany pairs to eliminate</h4><table class="plain"><thead><tr><th>Member A</th><th>Code A</th><th>Member B</th><th>Code B</th><th>Amount</th><th>Amount in B (if different)</th><th>Narration</th></tr></thead><tbody id="cPair">${(g0.pairs || []).map(pairRow).join("")}</tbody></table>
      <p>${kbd("Add pair", "", false, "bCPairAdd")} ${kbd("Save pairs", "", false, "bCPairs")}</p>
      <p><select class="inp" id="cUnits"><option value="rupees">Rupees</option><option value="thousands">Thousands</option><option value="lakhs">Lakhs</option><option value="crores">Crores</option></select> ${kbd("Generate", "", true, "bCGen")}</p><div id="cOut"></div>`;
    const val = (tr, c) => tr.querySelector(c).value.trim();
    const intOrNull = x => (x === "" ? null : Number(x));
    $("#bCSubAdd").onclick = () => $("#cSub").insertAdjacentHTML("beforeend", subRow());
    $("#bCPairAdd").onclick = () => $("#cPair").insertAdjacentHTML("beforeend", pairRow());
    $("#bCGrp").onclick = guard(async () => {
      const subsidiaries = [...document.querySelectorAll("#cSub tr.sub")].filter(tr => val(tr, ".sE")).map(tr => ({ eng_id: +val(tr, ".sE"), ownership_pct: val(tr, ".sP"), acquisition_date: val(tr, ".sD"), investment_code: val(tr, ".sI"), cost: val(tr, ".sC"), share_capital_at_acq: val(tr, ".sS"), reserves_at_acq: val(tr, ".sR") }));
      const r = await api("consol.group_create", { eng_id, subsidiaries });
      toast("Group saved"); saved(); (r.warnings || []).forEach(w => toast(w, 6000)); await vConsol();
    });
    $("#bCPairs").onclick = guard(async () => {
      const pairs = [...document.querySelectorAll("#cPair tr.pair")].filter(tr => val(tr, ".pA")).map(tr => ({ eng_a: +val(tr, ".pA"), code_a: val(tr, ".pCa"), eng_b: +val(tr, ".pB"), code_b: val(tr, ".pCb"), amount: val(tr, ".pAm"), amount_b: intOrNull(val(tr, ".pAb")) == null ? null : val(tr, ".pAb"), narration: val(tr, ".pN") }));
      await api("consol.eliminations", { eng_id, pairs });
      toast("Pairs saved"); saved();
    });
    function show(r) {
      let h = "";
      if (r.blocked) {
        h = `<p class="bad">Blocked:</p>${listHtml(r.reasons, "bad")}` + (r.gaps && r.gaps.length ? dataTable([["kind", "Gap"], ["what", "What"], ["difference", "Difference", 1]], r.gaps) : "") + tieHtml(r.tie_outs);
      } else if (r.generated === false) h = `<p class="muted">Not generated yet.</p>`;
      else {
        const sts = r.statements || {};
        h = `<p class="${r.current === false ? "bad" : "ok"}">${r.current === false ? esc(r.reason) : "Current."} <span class="muted">${esc(r.units || "")} · ${esc(r.format || "")}</span></p>` +
          Object.values(sts).map(st => `<h4>${esc(st.title)}</h4>${stmtTable(st)}`).join("") + tieHtml(r.tie_outs) +
          (r.working ? `<p>Goodwill <b>${fmtN(r.working.goodwill)}</b> · capital reserve <b>${fmtN(r.working.capital_reserve)}</b> · NCI <b>${fmtN(r.working.nci)}</b></p>` : "") + listHtml(r.warnings);
      }
      $("#cOut").innerHTML = h;
    }
    $("#bCGen").onclick = guard(async () => { const r = await api("consol.generate", { eng_id, units: $("#cUnits").value }); show(r.blocked ? r : await api("consol.get", { eng_id })); saved(); });
    show(g0.group ? g0 : { generated: false });
  }


  // ---------------------------------------------------------------- Review and Autopilot (S8)
  async function vReview() {
    const ct = frame("Review and autopilot", kbd("Run autopilot", "", true, "bAuto") + kbd("Resume", "", false, "bResume"), "pad");
    if (!needEng(ct)) return;
    const eng_id = S.eng.id;
    let last = null;
    async function refresh() {
      const [runs, fl, pr] = await Promise.all([api("agent.runs", { eng_id }), api("finding.list", { eng_id }), api("closing.proposals", { eng_id })]);
      const q = last && last.questions ? last.questions : [];
      ct.innerHTML = `<div class="row"><div><h4>Agents</h4><table class="plain"><tbody>` + runs.runs.map(r => `<tr><td>${r.number}. ${esc(r.agent)}</td><td class="${r.status === "done" ? "ok" : "pend"}">${esc(r.status || "not run")}</td></tr>`).join("") + `</tbody></table></div></div>` +
        (last ? (last.complete ? `<p class="ok">A complete draft pack exists and no finding is open.</p>` : `<p class="bad">Stopped at ${esc(last.stopped_at)}: ${esc((last.gate || {}).message || "")}</p>`) : `<p class="muted">Press Run autopilot to take the files through every agent. It stops at each point where a person must act.</p>`) +
        (q.length ? `<h4>Questions</h4><table class="plain"><thead><tr><th>Question</th><th>Answer</th><th>Evidence</th><th></th></tr></thead><tbody>` + q.map(x => `<tr data-k="${esc(x.key)}"><td>${esc(x.text)}${x.help ? `<div class="muted">${esc(x.help)}</div>` : ""}</td><td>${x.options ? `<select class="inp aq"><option value=""></option>${x.options.map(o => `<option>${esc(o)}</option>`).join("")}</select>` : x.kind === "bool" ? `<select class="inp aq"><option value=""></option><option value="true">Yes</option><option value="false">No</option></select>` : `<input class="inp aq" value="${esc(x.suggestion == null ? "" : x.suggestion)}" placeholder="${x.kind === "date" ? "YYYY-MM-DD" : ""}">`}</td><td><input class="inp ae" style="width:180px"></td><td><button class="btn as">Answer</button></td></tr>`).join("") + `</tbody></table>` : "") +
        (last && last.gate && last.gate.kind === "post_or_reject" ? `<h4>Proposed entries</h4>` + pr.proposals.filter(p => p.status === "proposed").map(p => `<p>${esc(p.narration)} — ${fmtN(p.amount)} <button class="btn" data-post="${p.id}">Post</button></p>`).join("") : "") +
        (last && last.gate && last.gate.kind === "freeze" ? `<p>${kbd("Freeze the trial balance", "", true, "bFreeze")}</p>` : "") +
        (last && last.gate && last.gate.kind === "approve_statements" ? `<p>${kbd("Approve statements", "", true, "bApprove")}</p>` : "") +
        (last && last.gate && last.gate.kind === "confirm_mappings" ? `<p>Go to <a href="#" id="toMap">Mapping</a> and confirm every ledger.</p>` : "") +
        `<h4>Findings (${fl.open} open)</h4><table class="plain"><thead><tr><th>Source</th><th>Severity</th><th>Finding</th><th>Status</th><th></th></tr></thead><tbody>` +
        (fl.findings.length ? fl.findings.map(f => `<tr><td>${esc(f.source)}</td><td class="${f.severity === "error" ? "bad" : ""}">${esc(f.severity)}</td><td>${esc(f.title)}<div class="muted">${esc(f.detail || "")}</div>${f.proposal && f.proposal.precedents ? `<div class="muted">Settled before: ${f.proposal.precedents.map(p => esc(p.status + " — " + p.remark + " (" + p.uses + "x)")).join("; ")}</div>` : ""}</td><td>${esc(f.status)}${f.remark ? `<div class="muted">${esc(f.remark)}</div>` : ""}</td><td>${f.status === "open" ? `<button class="btn" data-f="${f.id}">Resolve…</button>` : ""}</td></tr>`).join("") : `<tr><td colspan="5">No findings.</td></tr>`) + `</tbody></table>`;
      ct.querySelectorAll("button.as").forEach(b => b.onclick = guard(async () => { const tr = b.closest("tr"); await api("agent.answer", { eng_id, key: tr.dataset.k, value: tr.querySelector(".aq").value, evidence: tr.querySelector(".ae").value }); toast("Saved"); last = await api("agent.autopilot", { eng_id }); await refresh(); }));
      ct.querySelectorAll("button[data-post]").forEach(b => b.onclick = guard(async () => { await api("closing.post", { eng_id, proposal_id: +b.dataset.post }); last = await api("agent.autopilot", { eng_id }); await refresh(); }));
      const fr = $("#bFreeze"); if (fr) fr.onclick = guard(async () => { await api("closing.freeze", { eng_id }); last = await api("agent.autopilot", { eng_id }); await refresh(); });
      const ap = $("#bApprove"); if (ap) ap.onclick = guard(async () => { await api("statements.approve", { eng_id }); last = await api("agent.autopilot", { eng_id }); await refresh(); });
      const tm = $("#toMap"); if (tm) tm.onclick = e => { e.preventDefault(); go("mapping"); };
      ct.querySelectorAll("button[data-f]").forEach(b => b.onclick = () => dialog("Resolve finding", `<div class="field"><label>Outcome</label><select class="inp" id="rS"><option value="accepted">Accept</option><option value="resolved">Resolved</option><option value="rejected">Reject</option></select></div><div class="field"><label>Remark (remembered for the next time)</label><input class="inp" id="rR" style="width:100%"></div>`, async ov => {
        await api("finding.resolve", { eng_id, finding_id: +b.dataset.f, status: ov.querySelector("#rS").value, remark: ov.querySelector("#rR").value }); await refresh(); }, "Save"));
    }
    $("#bAuto").onclick = guard(async () => {
      dialog("Run autopilot", `<div class="field"><label>Folder with the trial balance and other files (leave empty to use files already loaded)</label><input class="inp" id="aF" style="width:100%"></div>`, async ov => {
        last = await api("agent.autopilot", { eng_id, folder: ov.querySelector("#aF").value.trim() || null }); await refresh(); }, "Run");
    });
    $("#bResume").onclick = guard(async () => { last = await api("agent.autopilot", { eng_id }); await refresh(); });
    await refresh();
  }


  // ---------------------------------------------------------------- Finish (S10)
  async function download(url, name) {
    if (window.FinStructDesktop) { const r = await window.FinStructDesktop.save(url, S.token); toast(r.ok ? "Saved " + r.file : r.message, 5000); return; }
    const r = await fetch(url, { headers: { "X-FinStruct-Token": S.token } });
    if (!r.ok) throw new Error((await r.json().catch(() => ({}))).detail || r.statusText);
    const a = document.createElement("a"); a.href = URL.createObjectURL(await r.blob()); a.download = name; document.body.appendChild(a); a.click(); a.remove();
  }
  async function vFinish() {
    const ct = frame("Finish", "", "pad");
    if (!needEng(ct)) return;
    const eng_id = S.eng.id;
    async function refresh() {
      const [st, ex, lg] = await Promise.all([api("finish.status", { eng_id }), api("finish.exports", { eng_id }), api("finish.edit_log", { eng_id })]);
      ct.innerHTML = `<h4>Sign-off</h4>` + (st.locked ? `<p class="ok">Signed off by ${esc((st.signoff || {}).by)} on ${esc((st.signoff || {}).at)} — the engagement is locked. ${esc((st.signoff || {}).note || "")}</p>
          <p>${kbd("Open next year", "", true, "bRoll")} ${S.role === "admin" ? kbd("Unlock…", "", false, "bUnlock") : `<span class="muted">Only an administrator can unlock.</span>`}</p>`
        : (st.blockers.length ? `<p class="bad">Not ready to sign off:</p><ul>${st.blockers.map(b => `<li>${esc(b)}</li>`).join("")}</ul>` : `<p class="ok">Ready: frozen, approved, no open findings.</p>`) +
          `<p>${kbd("Sign off and lock", "", true, "bSign")} <span class="muted">(checker or administrator; runs the review first)</span></p>`) +
        `<h4>Export</h4><p>${kbd("Excel", "", false, "bX")} ${kbd("Word", "", false, "bW")} ${kbd("PDF", "", false, "bP")} <span class="muted">Figures come from the saved statements, so they equal the screen. Files made before sign-off are marked DRAFT.</span></p>` +
        (ex.files.length ? `<table class="plain"><tbody>${ex.files.map(f => `<tr><td>${esc(f.name)}</td><td class="n">${fmtN(f.bytes)} bytes</td><td><button class="btn" data-dl="${esc(f.download)}" data-n="${esc(f.name)}">Download</button></td></tr>`).join("")}</tbody></table>` : "") +
        `<h4>Edit a draft report</h4><p>${["AUDITOR_REPORT", "BOARD_REPORT", "AGM_NOTICE"].map(t => `<button class="btn" data-ed="${t}">${t === "AUDITOR_REPORT" ? "Auditor's report" : t === "BOARD_REPORT" ? "Board's report" : "AGM notice"}</button>`).join(" ")}</p>
        <h4>Client file</h4><p>${kbd("Export this client's file", "", false, "bCx")} ${S.role === "admin" ? `<input class="inp" id="cfPath" style="width:360px" placeholder="Path of a client file to import"> ${kbd("Import", "", false, "bCi")}` : ""}</p>
        <h4>Edit log</h4><table class="plain"><thead><tr><th>When</th><th>Who</th><th>What</th><th>Reason</th></tr></thead><tbody>` +
        (lg.rows.length ? lg.rows.slice(0, 60).map(r => `<tr><td>${esc(r.at)}</td><td>${esc(r.actor || "")}</td><td>${esc(r.tbl)} ${esc(r.field || "")}</td><td>${esc(r.reason || "")}</td></tr>`).join("") : `<tr><td colspan="4">Nothing logged yet.</td></tr>`) + `</tbody></table>`;
      ct.querySelectorAll("button[data-dl]").forEach(b => b.onclick = guard(() => download(b.dataset.dl, b.dataset.n)));
      const doExport = (id, fmt) => { const el = $(id); if (el) el.onclick = guard(async () => { const r = await api("finish.export", { eng_id, fmt }); await download(r.download, r.name); await refresh(); }); };
      doExport("#bX", "xlsx"); doExport("#bW", "docx"); doExport("#bP", "pdf");
      const sg = $("#bSign"); if (sg) sg.onclick = () => dialog("Sign off and lock", `<p>This runs the review, then locks the engagement. Only an administrator can unlock it.</p><div class="field"><label>Note (optional)</label><input class="inp" id="sN" style="width:100%"></div>`, async ov => { await api("finish.signoff", { eng_id, note: ov.querySelector("#sN").value }); toast("Signed off"); await refresh(); }, "Sign off");
      const ul = $("#bUnlock"); if (ul) ul.onclick = () => dialog("Unlock", `<div class="field"><label>Reason (logged)</label><input class="inp" id="uR" style="width:100%"></div>`, async ov => { await api("finish.unlock", { eng_id, reason: ov.querySelector("#uR").value }); await refresh(); }, "Unlock");
      const rl = $("#bRoll"); if (rl) rl.onclick = guard(async () => { const r = await api("finish.rollover", { eng_id }); toast(`Opened FY ${r.fy}`, 6000); ct.insertAdjacentHTML("afterbegin", `<p class="ok">FY ${esc(r.fy)} opened with ${r.ledgers} ledgers. ${esc(r.note)} Switch to it from Clients.</p>`); });
      ct.querySelectorAll("button[data-ed]").forEach(b => b.onclick = guard(async () => {
        const got = await api("finish.get_document", { eng_id, doc_type: b.dataset.ed });
        const text = got.text;
        dialog("Edit draft", `<div class="field"><label>Text</label><textarea class="inp" id="eT" rows="18" style="width:100%;font-family:monospace">${esc(text)}</textarea></div><div class="field"><label>Reason (logged)</label><input class="inp" id="eR" style="width:100%"></div>`,
          async ov => { await api("finish.edit_document", { eng_id, doc_type: b.dataset.ed, text: ov.querySelector("#eT").value, reason: ov.querySelector("#eR").value }); toast("Saved, previous text kept"); await refresh(); }, "Save");
      }));
      const cx = $("#bCx"); if (cx) cx.onclick = guard(async () => { const r = await api("finish.client_export", { client_id: S.eng.client_id }); toast("Written: " + r.path, 8000); });
      const ci = $("#bCi"); if (ci) ci.onclick = guard(async () => { const r = await api("finish.client_import", { path: $("#cfPath").value.trim() }); toast(`Imported ${r.name} (${r.engagements} year(s))`, 6000); });
    }
    await refresh();
  }


  // ---------------------------------------------------------------- Assistant (S9): language model, own templates, category
  async function vAssistant() {
    const ct = frame("Assistant", "", "pad");
    if (!needEng(ct)) return;
    const eng_id = S.eng.id, admin = S.role === "admin";
    const CATS = ["Private company", "Unlisted Public Company", "Listed Company", "One-Person company", "Section-8 Company", "Nidhi Company", "Government Company", "Dormant Company"];
    async function refresh() {
      const [st, sg, tl, lg] = await Promise.all([api("model.status", { eng_id }), api("model.suggestions", { eng_id }), api("template.list", { eng_id }), api("model.log", { eng_id, limit: 15 })]);
      const off = st.provider === "off";
      ct.innerHTML = `<p class="muted">The language model is optional and Off by default. It only proposes: mapping lines and wording. A person accepts every proposal, and every number is computed by the app. Nothing is sent unless the provider is on <b>and</b> it is switched on for this engagement.</p>
        <h4>Language model</h4>
        <div class="row">
          <div class="field"><label>Provider</label><select class="inp" id="mProv" ${admin ? "" : "disabled"}><option value="off">Off</option><option value="claude">Claude API (masked)</option><option value="local">Local (Ollama-compatible)</option></select></div>
          <div class="field"><label>Mapping model</label><input class="inp" id="mMap" value="${esc(st.mapping_model)}" ${admin ? "" : "disabled"}></div>
          <div class="field"><label>Drafting and chat model</label><input class="inp" id="mDraft" value="${esc(st.draft_model)}" ${admin ? "" : "disabled"}></div>
          <div class="field"><label>Local endpoint</label><input class="inp" id="mUrl" value="${esc(st.local_url)}" ${admin ? "" : "disabled"}></div>
          <div class="field"><label>Local model name</label><input class="inp" id="mLoc" value="${esc(st.local_name)}" ${admin ? "" : "disabled"}></div>
        </div>
        <div class="field"><label>Extra words to mask before anything is sent (one per line: party names, brands...)</label><textarea class="inp" id="mTerms" rows="3" style="width:420px" ${admin ? "" : "disabled"}>${esc((st.mask_terms || []).join("\n"))}</textarea></div>
        <div class="field"><label><input type="checkbox" id="mSuf" ${st.mask_party_suffix ? "checked" : ""} ${admin ? "" : "disabled"}> Mask the part of a ledger name after " - " (usually a party)</label></div>
        ${admin ? `<p>${kbd("Save settings", "", true, "bCfg")} <input class="inp" id="mKey" type="password" placeholder="Claude API key ${st.has_key ? "(saved; type to replace)" : ""}" style="width:300px"> ${kbd("Save key", "", false, "bKey")} ${kbd("Test", "", false, "bTest")}</p>` : `<p class="muted">Only an administrator changes these settings.</p>`}
        <p><label><input type="checkbox" id="mOn" ${st.engagement_enabled ? "checked" : ""}> Use the language model on this engagement</label> ${off ? `<span class="muted">(the provider is Off)</span>` : ""}</p>
        <h4>Ask</h4><textarea class="inp" id="cMsg" rows="2" style="width:100%" placeholder="Ask about this engagement (what applies, what is open, what the statements show)"></textarea><p>${kbd("Ask", "", false, "bAsk")}</p><div id="cOut"></div>
        <h4>Tasks</h4><p>${kbd("Propose mappings for unmapped ledgers", "", false, "bMap")} ${kbd("Measure the model on confirmed mappings", "", false, "bEval")}</p><div id="tOut"></div>
        <h4>Draft wording</h4><div class="row"><div class="field"><label>For</label><select class="inp" id="dSlot"><option value="state_of_affairs">Board's report: state of affairs</option><option value="emphasis_of_matter">Auditor's report: emphasis of matter</option><option value="key_audit_matters">Auditor's report: key audit matters</option></select></div>
        <div class="field"><label>Rough points (for the auditor's paragraphs)</label><textarea class="inp" id="dRough" rows="3" style="width:420px"></textarea></div></div><p>${kbd("Draft", "", false, "bDraft")}</p>
        <table class="plain"><thead><tr><th>Draft</th><th>From</th><th>Status</th><th></th></tr></thead><tbody>` +
        (sg.suggestions.length ? sg.suggestions.map(x => `<tr><td><b>${esc(x.slot)}</b><div>${esc(x.text)}</div>${x.details ? `<div class="muted">${esc(JSON.stringify(x.details))}</div>` : ""}</td><td>${esc(x.source)}</td><td>${esc(x.status)}</td><td>${x.status === "open" ? `<button class="btn" data-a="${x.id}">Accept…</button> <button class="btn" data-r="${x.id}">Reject</button>` : ""}</td></tr>`).join("") : `<tr><td colspan="4">No drafts yet.</td></tr>`) + `</tbody></table>
        <h4>Your own templates for the auditor's report</h4><p class="muted">Use your own Word file, or last year's signed report (its year-end dates are rolled forward; other figures are listed for you to check). Tags: {{company}} {{fy_end}} {{place}} {{firm_name}} {{udin}} {{report_date}} {{legal}} {{signature}} {{caro_annexure}} {{icofr_annexure}}.</p>
        <table class="plain"><tbody>` + tl.parts.map(p => `<tr><td>${esc(p.part)}</td><td>${esc(p.source)}${p.filename ? " — " + esc(p.filename) : ""}</td><td><input class="inp tp" data-p="${p.part}" style="width:300px" placeholder="Path of a .docx file"> <button class="btn" data-ti="${p.part}|custom">Use as own</button> <button class="btn" data-ti="${p.part}|previous">Use as last year's</button> ${p.source !== "builtin" ? `<button class="btn" data-tc="${p.part}">Back to built-in</button>` : ""}</td></tr>`).join("") + `</tbody></table>
        <h4>Company category</h4><p><select class="inp" id="kCat">${CATS.map(c => `<option>${esc(c)}</option>`).join("")}</select> <input class="inp" id="kEv" placeholder="Where from (certificate, MCA master data)" style="width:300px"> ${kbd("Set", "", false, "bCat")}</p>
        <h4>Model calls (what was sent)</h4><table class="plain"><thead><tr><th>When</th><th>Task</th><th>Provider</th><th>Masked</th><th>Result</th></tr></thead><tbody>` +
        (lg.calls.length ? lg.calls.map(c => `<tr><td>${esc(c.ts)}</td><td>${esc(c.task)}</td><td>${esc(c.provider)} ${esc(c.model)}</td><td>${c.masked ? "yes" : "local"}</td><td>${esc(c.outcome)}${c.note ? " " + esc(c.note) : ""}</td></tr>`).join("") : `<tr><td colspan="5">No calls.</td></tr>`) + `</tbody></table>`;
      $("#mProv").value = st.provider;
      const run = (id, fn) => { const el = $(id); if (el) el.onclick = guard(fn); };
      run("#bCfg", async () => { await api("model.configure", { provider: $("#mProv").value, mapping_model: $("#mMap").value, draft_model: $("#mDraft").value, local_url: $("#mUrl").value, local_name: $("#mLoc").value, mask_party_suffix: $("#mSuf").checked, mask_terms: $("#mTerms").value.split("\n").map(x => x.trim()).filter(Boolean) }); toast("Saved"); await refresh(); });
      run("#bKey", async () => { await api("model.set_key", { api_key: $("#mKey").value }); toast("Key saved"); await refresh(); });
      run("#bTest", async () => { const r = await api("model.test", {}); toast((r.ok ? "Working: " : "Not working: ") + r.message, 6000); await refresh(); });
      $("#mOn").onchange = guard(async () => { await api("model.enable", { eng_id, enabled: $("#mOn").checked }); toast("Saved"); await refresh(); });
      run("#bAsk", async () => { const r = await api("model.chat", { eng_id, message: $("#cMsg").value }); $("#cOut").innerHTML = r.enabled ? `<p>${esc(r.answer)}</p>${r.grounded ? "" : `<p class="bad">Figures or references not found in the data given to the model: ${esc(r.ungrounded.join(", "))}. Do not rely on them.</p>`}` : `<p class="muted">${esc(r.reason)}</p><p class="muted">${esc((r.digest || []).join(" "))}</p>`; await refresh(); });
      run("#bMap", async () => { const r = await api("model.map_ledgers", { eng_id }); $("#tOut").innerHTML = `<p>${r.reason ? esc(r.reason) : `Asked about ${r.asked} ledger(s): ${r.proposed} proposed, ${r.discarded} discarded because the line or balance side did not fit. Confirm them on the Mapping screen.`}</p>`; });
      run("#bEval", async () => { const r = await api("model.eval_mapping", { eng_id }); $("#tOut").innerHTML = r.ok ? `<p>${r.ledgers} confirmed ledgers, ${r.hard_cases} the rules were unsure about. Rules alone: ${r.baseline_correct} right. With the model on those: ${r.assisted_correct} right. <b class="${r.not_worse ? "ok" : "bad"}">${r.not_worse ? "Not worse" : "WORSE: leave the model off for mapping"}</b></p>` : `<p class="muted">${esc(r.reason)}</p>`; });
      run("#bDraft", async () => { await api("model.draft", { eng_id, slot: $("#dSlot").value, rough: $("#dRough").value }); await refresh(); });
      ct.querySelectorAll("button[data-r]").forEach(b => b.onclick = guard(async () => { await api("model.reject", { eng_id, suggestion_id: +b.dataset.r }); await refresh(); }));
      ct.querySelectorAll("button[data-a]").forEach(b => b.onclick = () => { const x = sg.suggestions.find(s => s.id === +b.dataset.a); dialog("Accept draft", `<p class="muted">Edit if needed. It becomes the engagement's answer for ${esc(x.slot)}, with a note that you accepted it.</p><textarea class="inp" id="aT" rows="8" style="width:100%">${esc(x.text)}</textarea>`, async ov => { await api("model.accept", { eng_id, suggestion_id: x.id, text: ov.querySelector("#aT").value }); toast("Accepted"); await refresh(); }, "Accept"); });
      ct.querySelectorAll("button[data-ti]").forEach(b => b.onclick = guard(async () => { const [part, source] = b.dataset.ti.split("|"); const path = ct.querySelector(`input.tp[data-p="${part}"]`).value.trim(); const r = await api("template.import", { eng_id, part, source, path }); toast(`Loaded (${r.chars} characters)`); await refresh(); }));
      ct.querySelectorAll("button[data-tc]").forEach(b => b.onclick = guard(async () => { await api("template.clear", { eng_id, part: b.dataset.tc }); await refresh(); }));
      run("#bCat", async () => { const r = await api("applicability.set_category", { eng_id, category: $("#kCat").value, evidence: $("#kEv").value }); toast("Answered: " + Object.keys(r.set).join(", ")); });
    }
    await refresh();
  }


  // ---------------------------------------------------------------- Client master (cash flow mode, Excel output style)
  async function clientMaster() {
    const m = await api("client.master_get", { client_id: S.eng.client_id });
    const st = m.output_style, opt = (list, cur, blank) => (blank ? `<option value="">${blank}</option>` : "") + list.map(x => `<option ${x === cur ? "selected" : ""}>${esc(x)}</option>`).join("");
    const ov = dialog(`Client master: ${esc(m.name)}`, `<h4>Cash flow statement</h4>
      <div class="field"><label>Mode</label><select class="inp" id="cmCfs">${m.cfs_modes.map(x => `<option value="${x}" ${x === m.cfs_mode ? "selected" : ""}>${x}</option>`).join("")}</select></div>
      <p class="muted" id="cmCfsHelp"></p>
      <h4>Excel output style</h4>
      <div class="row"><div class="field"><label>Preset</label><select class="inp" id="cmPre">${Object.keys(m.presets).map(x => `<option ${x === st.preset ? "selected" : ""}>${esc(x)}</option>`).join("")}</select></div>
      <div class="field"><label>Font</label><select class="inp" id="cmFont">${opt(m.fonts, st.font, "(preset)")}</select></div>
      <div class="field"><label>Size</label><input class="inp" id="cmSize" style="width:60px" value="${st.font_size == null ? "" : esc(st.font_size)}" placeholder="preset"></div></div>
      <div class="row"><div class="field"><label>Gridlines</label><select class="inp" id="cmGrid"><option value="">(preset)</option><option value="true" ${st.gridlines === true ? "selected" : ""}>Show</option><option value="false" ${st.gridlines === false ? "selected" : ""}>Hide</option></select></div>
      <div class="field"><label>Borders</label><select class="inp" id="cmBord">${opt(m.borders, st.borders, "(preset)")}</select></div></div>
      <p class="muted" id="cmPrev"></p>`, async o => {
      const v = id => o.querySelector(id).value;
      await api("client.master_save", { client_id: S.eng.client_id, cfs_mode: v("#cmCfs"), output_style: { preset: v("#cmPre"), font: v("#cmFont") || null, font_size: v("#cmSize") || null, gridlines: v("#cmGrid") === "" ? null : v("#cmGrid") === "true", borders: v("#cmBord") || null } });
      toast("Client master saved"); saved();
    }, "Save");
    const note = () => {
      const v = id => ov.querySelector(id).value;
      ov.querySelector("#cmCfsHelp").textContent = m.cfs_help[v("#cmCfs")];
      const bits = [v("#cmFont") ? `${v("#cmFont")}${v("#cmSize") ? " " + v("#cmSize") : ""}` : (v("#cmSize") ? `preset font, size ${v("#cmSize")}` : "preset font"),
        v("#cmGrid") === "" ? "preset gridlines" : (v("#cmGrid") === "true" ? "gridlines on" : "gridlines off"), v("#cmBord") ? `${v("#cmBord")} borders` : "preset borders"];
      ov.querySelector("#cmPrev").textContent = `Preview of the next linked Excel export: preset ${v("#cmPre")} (${m.presets[v("#cmPre")]}) with ${bits.join(", ")}. Takes effect when the exporter supports it; an older exporter ignores the style.`;
    };
    ov.querySelectorAll("select,input").forEach(el => { el.addEventListener("change", note); el.addEventListener("input", note); });
    note();
  }

  // ---------------------------------------------------------------- Reporting workflow: statements -> auditor's report -> Board's report
  const kvTable = o => `<table class="plain"><tbody>${Object.entries(o || {}).map(([k, v]) => `<tr><td>${esc(k)}</td><td class="n">${typeof v === "number" ? fmtN(v) : esc(v !== null && typeof v === "object" ? JSON.stringify(v) : (v == null ? "" : String(v)))}</td></tr>`).join("")}</tbody></table>`;
  async function vWorkflow() {
    const ct = frame("Reporting workflow", "", "pad");
    if (!needEng(ct)) return;
    const eng_id = S.eng.id;
    async function refresh() {
      const [w, o] = await Promise.all([api("reporting.workflow", { eng_id }), api("reporting.opinion", { eng_id })]);
      const mark = s => (s.applicable === false ? `<span class="muted">not applicable</span>` : s.done ? `<span class="ok">done</span>` : s.blocked_by.length ? `<span class="bad">blocked</span>` : `<span class="pend">ready</span>`);
      let h = `<p class="muted">Order: financial statements, then the auditor's report, then the Board's report. The opinion is only proposed from the statements and the rules below; a person confirms it, and the Board's report must answer any modification (s.134(3)(f)).</p>
        <table class="plain"><thead><tr><th>Step</th><th>Status</th><th>What stands in the way</th></tr></thead><tbody>` +
        w.steps.map((s, i) => `<tr><td><b>${i + 1}. ${esc(s.label)}</b></td><td>${mark(s)}</td><td>${s.blocked_by.length ? listHtml(s.blocked_by, "bad") : esc(s.next || "")}</td></tr>`).join("") + `</tbody></table>
        <p>${kbd("Statements", "", false, "wFs")} ${kbd("Draft reports", "", false, "wRep")}</p>`;
      if (!o.audit_role) h += `<p class="muted">Our role on this engagement is compilation: there is no auditor's opinion to propose.</p>`;
      else if (!o.available) h += `<p class="bad">${esc(o.reason)}</p>`;
      else {
        const p = o.proposal, d = o.confirmed || o.decision || {}, paras = x => (Array.isArray(x) ? x.join("\n\n") : (x || ""));
        h += (o.warnings || []).map(x => `<p class="bad">${esc(x)}</p>`).join("") +
          `<h4>Metrics</h4>${kvTable(o.metrics)}<h4>Triggers</h4>` + (o.triggers.length ? `<table class="plain"><thead><tr><th>Rule</th><th>Consequence</th><th>Evidence</th><th>Text</th></tr></thead><tbody>${o.triggers.map(t => `<tr><td>${esc(t.name)}</td><td>${esc(t.consequence)}</td><td class="muted">${esc(t.evidence)}</td><td>${esc(t.text)}</td></tr>`).join("")}</tbody></table>` : `<p class="muted">No rule fired.</p>`) +
          `<h4>Proposed (a proposal only)</h4><p>Opinion: <b>${esc(p.opinion)}</b></p>${p.eom.length ? `<p>Emphasis of matter: ${esc(p.eom.join(" / "))}</p>` : ""}${p.om.length ? `<p>Other matter: ${esc(p.om.join(" / "))}</p>` : ""}${p.gc_para ? `<p>Going concern: ${esc(p.gc_para)}</p>` : ""}${p.mild ? `<p>Suggested comment: ${esc(p.mild)}</p>` : ""}${listHtml(p.cautions, "bad")}
          <p class="muted">Rules in force: ${esc(o.rules_applied.join("; "))} ${o.rules_are_custom ? "(your own rules)" : "(default rules)"}</p>
          ${o.confirmation_stale ? `<p class="bad">The statements changed after the last confirmation; confirm again.</p>` : ""}
          ${o.confirmed ? `<p class="ok">Confirmed by ${esc(o.confirmed.confirmed_by)} on ${esc(o.confirmed.confirmed_at)}: ${esc(o.confirmed.opinion)}${o.confirmed.mild_comment ? `; comment: ${esc(o.confirmed.mild_comment)}` : ""}</p>` : `<p class="bad">Not yet confirmed by a person.</p>`}
          <h4>Your own rules</h4><p class="muted">A JSON list of rules (id, name, metric, operator, threshold, consequence, text, enabled). Save an empty box to go back to the defaults.</p>
          <textarea class="inp" id="wRules" rows="8" style="width:100%;font-family:monospace">${esc(o.rules_are_custom ? JSON.stringify(o.rules, null, 1) : "")}</textarea>
          <p>${kbd("Save rules", "", false, "wSaveRules")} ${kbd("Show the default rules", "", false, "wDefRules")}</p>
          <h4>Decision</h4>
          <div class="field"><label>Opinion</label><select class="inp" id="wOp">${o.opinions.map(x => `<option ${x === (d.opinion || p.opinion) ? "selected" : ""}>${esc(x)}</option>`).join("")}</select></div>
          <div class="field"><label>Emphasis of matter (paragraphs separated by a blank line)</label><textarea class="inp" id="wEom" rows="3" style="width:100%">${esc(paras(d.eom || p.eom))}</textarea></div>
          <div class="field"><label>Other matter</label><textarea class="inp" id="wOm" rows="2" style="width:100%">${esc(paras(d.om || p.om))}</textarea></div>
          <div class="field"><label>Going concern paragraph</label><textarea class="inp" id="wGc" rows="3" style="width:100%">${esc(d.gc_para || p.gc_para || "")}</textarea></div>
          <div class="field"><label>Mild comment (free text for the opinion paragraph; unmodified or qualified opinions only)</label><textarea class="inp" id="wMild" rows="2" style="width:100%">${esc(d.mild_comment || "")}</textarea></div>
          <div class="field"><label>Basis for a modified opinion (SA 705)</label><textarea class="inp" id="wBasis" rows="2" style="width:100%">${esc(d.basis || "")}</textarea></div>
          <div class="field"><label>Board's explanation (s.134(3)(f))</label><textarea class="inp" id="wBoard" rows="2" style="width:100%">${esc(d.board_explanation || "")}</textarea></div>
          <div class="field"><label>Note (needed when you change the proposal)</label><input class="inp" id="wNote" style="width:100%" value="${esc(d.note || "")}"></div>
          <p>${kbd("Confirm opinion", "", true, "wConfirm")} <span class="muted">A person confirms; the agent cannot.</span></p>`;
      }
      ct.innerHTML = h;
      const on = (id, fn) => { const el = $(id); if (el) el.onclick = guard(fn); };
      on("#wFs", async () => go("statements")); on("#wRep", async () => go("reports"));
      on("#wSaveRules", async () => { const t = $("#wRules").value.trim(); await api("reporting.rules_save", { eng_id, rules: t ? JSON.parse(t) : [] }); toast("Rules saved"); await refresh(); });
      on("#wDefRules", async () => { $("#wRules").value = JSON.stringify(o.default_rules, null, 1); });
      on("#wConfirm", async () => { const v = id => $(id).value; await api("reporting.confirm_opinion", { eng_id, opinion: v("#wOp"), eom: v("#wEom"), om: v("#wOm"), gc_para: v("#wGc"), mild_comment: v("#wMild"), basis: v("#wBasis"), board_explanation: v("#wBoard"), note: v("#wNote") }); toast("Opinion confirmed"); saved(); await refresh(); });
    }
    await refresh();
  }

  // ---------------------------------------------------------------- AI corner
  async function vAiCorner() {
    const ct = frame("AI corner", "", "pad");
    const admin = S.role === "admin", eng_id = S.eng ? S.eng.id : null;
    const hist = [];
    async function refresh() {
      const [st, lg] = await Promise.all([api("ai.status", { eng_id }), api("ai.log", { limit: 15 })]);
      const dis = admin ? "" : "disabled";
      ct.innerHTML = `<p class="muted">Explains and drafts only. It is read-only: it cannot post, change or approve anything in the books, and every number in the statements is computed by the app. Off by default; a remote provider gets masked text, and every call is logged below with exactly what was sent.</p>
        <h4>Provider</h4><div class="row">
        <div class="field"><label>Provider</label><select class="inp" id="aProv" ${dis}><option value="off">Off</option><option value="anthropic">Anthropic</option><option value="openai">OpenAI-compatible</option><option value="local">Local endpoint (Ollama)</option></select></div>
        <div class="field"><label>Model</label><input class="inp" id="aMod" value="${esc(st.model)}" ${dis}></div>
        <div class="field"><label>Base URL (OpenAI-compatible or local)</label><input class="inp" id="aUrl" value="${esc(st.base_url)}" ${dis} style="width:280px" placeholder="https://api.example.com/v1"></div></div>
        ${admin ? `<p>${kbd("Save", "", true, "aSave")} <input class="inp" id="aKey" type="password" placeholder="API key (Anthropic or OpenAI-compatible)" style="width:280px"> ${kbd("Save key", "", false, "aKeyB")} ${kbd("Test", "", false, "aTest")}
          <span class="muted">Key stored: Anthropic ${st.has_key.anthropic ? "yes" : "no"}, OpenAI-compatible ${st.has_key.openai ? "yes" : "no"}</span></p>` : `<p class="muted">The administrator sets the provider.</p>`}
        <h4>Ask</h4>${eng_id ? `<p><label><input type="checkbox" id="aEng" ${st.engagement_enabled ? "" : "disabled"}> Include this engagement's data (${st.engagement_enabled ? "switched on" : "switch the language model on for this engagement on the Assistant screen"})</label></p>` : `<p class="muted">No engagement selected: general questions only.</p>`}
        <textarea class="inp" id="aMsg" rows="3" style="width:100%" placeholder="Ask, or ask for a draft"></textarea><p>${kbd("Ask", "", true, "aAsk")}</p><div id="aOut"></div>
        <h4>What was sent</h4><table class="plain"><thead><tr><th>When</th><th>Provider</th><th>Masked</th><th>Result</th><th>Text sent</th></tr></thead><tbody>` +
        (lg.calls.length ? lg.calls.map(c => `<tr><td>${esc(c.ts)}</td><td>${esc(c.provider)} ${esc(c.model)}</td><td>${c.masked ? "yes" : "local"}</td><td>${esc(c.outcome)}${c.note ? " " + esc(c.note) : ""}</td><td><details><summary>${c.in_chars} characters</summary><pre style="white-space:pre-wrap;max-width:520px">${esc(c.sent)}</pre></details></td></tr>`).join("") : `<tr><td colspan="5">No calls.</td></tr>`) + `</tbody></table>`;
      $("#aProv").value = st.provider;
      const on = (id, fn) => { const el = $(id); if (el) el.onclick = guard(fn); };
      on("#aSave", async () => { await api("ai.configure", { provider: $("#aProv").value, model_name: $("#aMod").value, base_url: $("#aUrl").value }); toast("Saved"); await refresh(); });
      on("#aKeyB", async () => { const p = $("#aProv").value; await api("ai.set_key", { provider: p === "anthropic" ? "anthropic" : "openai", api_key: $("#aKey").value }); toast("Key saved"); await refresh(); });
      on("#aTest", async () => { const r = await api("ai.test", {}); toast((r.ok ? "Working: " : "Not working: ") + r.message, 6000); await refresh(); });
      on("#aAsk", async () => {
        const msg = $("#aMsg").value, useEng = eng_id && $("#aEng") && $("#aEng").checked;
        const r = await api("ai.chat", { message: msg, eng_id: useEng ? eng_id : null, history: hist.slice(-6) });
        if (!r.enabled) { $("#aOut").innerHTML = `<p class="bad">${esc(r.reason)}</p>`; return; }
        hist.push({ role: "user", content: msg }, { role: "assistant", content: r.answer });
        $("#aOut").innerHTML = `<pre style="white-space:pre-wrap">${esc(r.answer)}</pre>${r.grounded === false ? `<p class="bad">Figures or references not found in the engagement data given to it: ${esc(r.ungrounded.join(", "))}. Do not rely on them.</p>` : ""}<p class="muted">Draft text for you to read and edit; nothing was changed in the books.</p>`;
        await refresh();
      });
    }
    await refresh();
  }

  // ---------------------------------------------------------------- Law library
  async function vLaw() {
    const ct = frame("Law library", "", "pad");
    const r = await api("law.list", {});
    ct.innerHTML = `<p class="muted">Every statutory figure and rule the app uses is read from here, with its source and the date it was checked. A rule marked unverified is used with a warning.</p>
      <div class="field"><input class="inp" id="lawQ" placeholder="Filter by key, text or authority" style="width:360px"></div><div id="lawT"></div>`;
    const draw = () => { const q = $("#lawQ").value.toLowerCase(); $("#lawT").innerHTML = `<table class="plain"><thead><tr><th>Rule</th><th>Status</th><th>Checked</th><th>Text and authority</th></tr></thead><tbody>` +
      r.rules.filter(x => !q || (x.key + " " + x.text + " " + x.authority).toLowerCase().includes(q)).map(x => `<tr><td>${esc(x.key)}</td><td class="${x.status === "verified" ? "ok" : "bad"}">${esc(x.status)}</td><td>${esc(x.checked_on || "")}</td><td style="white-space:normal;max-width:720px">${esc((x.text || "").slice(0, 700))}<div class="muted">${esc(x.authority || "")}${x.source_url ? " · " + esc(x.source_url) : ""}</div></td></tr>`).join("") + `</tbody></table>`; };
    $("#lawQ").oninput = draw; draw();
  }

  function vPlaceholder(key, stage, label) {
    return async () => {
      const ct = frame(label, "", "pad");
      ct.innerHTML = `<p class="muted">${esc(label)} — built in a later stage (S${stage}) of the FinStruct build plan.</p>` +
        (S.eng ? `<p class="muted">Current engagement: <b>${esc(S.eng.client_name)}</b> · FY ${esc(S.eng.fy)} · ${esc(S.eng.entity_type)}${S.eng.division ? " " + esc(S.eng.division) : ""} · ${esc(S.eng.our_role)}</p>`
               : `<p class="muted">No engagement selected yet — open one from Clients.</p>`);
    };
  }

  // ---------------------------------------------------------------- shared: file -> base64 (uploads)
  function arrayBufferToB64(buf) {
    const bytes = new Uint8Array(buf); let s = "";
    for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
    return btoa(s);
  }
  function needEng(ct) {
    if (S.eng) return true;
    ct.innerHTML = `<p class="muted">No engagement selected yet — open one from Clients.</p>`;
    return false;
  }

  // ---------------------------------------------------------------- Intake (S2)
  const COL_ROLES = ["ledger", "group", "opening", "debit_move", "credit_move", "closing", "adj_debit",
    "adj_credit", "final_closing", "debit_bal", "credit_bal", "py_net"];
  const COL_ROLE_LABEL = { ledger: "Ledger name", group: "Group", opening: "Opening balance",
    debit_move: "Debit transactions", credit_move: "Credit transactions", closing: "Closing balance",
    adj_debit: "Adj debit", adj_credit: "Adj credit", final_closing: "Final closing", debit_bal: "Debit (balance)",
    credit_bal: "Credit (balance)", py_net: "Previous year" };

  function columnWizard(result, onResolved) {
    const idxOf = role => Object.entries(result.auto_col_map || {}).find(([r]) => r === role)?.[1];
    const selHtml = result.headers.map((h, i) => {
      const cur = Object.entries(result.auto_col_map || {}).find(([, v]) => v === i)?.[0] || "";
      return `<tr><td>${esc(h)}</td><td><select class="inp" data-i="${i}">
        <option value="">(ignore)</option>
        ${COL_ROLES.map(r => `<option value="${r}" ${r === cur ? "selected" : ""}>${esc(COL_ROLE_LABEL[r])}</option>`).join("")}
      </select></td></tr>`;
    }).join("");
    const sampleHtml = (result.sample_rows || []).slice(0, 5).map(r => `<tr>${r.map(c => `<td>${esc(c)}</td>`).join("")}</tr>`).join("");
    const ov = dialog(`Column mapping for "${esc(result.file)}"`,
      `<p class="muted">FinStruct could not tell which column is which. Assign each column once; it is remembered for this client.</p>
       <table class="plain"><thead><tr><th>Column</th><th>Means</th></tr></thead><tbody>${selHtml}</tbody></table>
       <h4>Sample rows</h4>
       <div style="overflow:auto"><table class="plain mono"><tbody>${sampleHtml}</tbody></table></div>`,
      async dlgOv => {
        const map = {};
        dlgOv.querySelectorAll("select[data-i]").forEach(s => { if (s.value) map[s.value] = +s.dataset.i; });
        if (map.ledger === undefined) throw new Error("Assign a column to Ledger name");
        await onResolved(map);
      }, "Use this mapping");
    ov.querySelector(".dlg").style.width = "560px";
  }

  function engFormat() {
    const t = S.eng.entity_type;
    return t === "COMPANY" || t === "SECTION8" ? (S.eng.division || "DIV1") : ({ LLP: "LLP", PARTNERSHIP: "PART", PROPRIETORSHIP: "PROP", AOP_BOI: "AOP", TRUST: "NPO", NPO: "NPO" })[t] || "DIV1";
  }
  async function vIntake() {
    const ct = frame("Intake", "", "pad");
    if (!needEng(ct)) return;
    const eng_id = S.eng.id;
    ct.innerHTML = `
      <div class="row">
        <div class="field" style="flex:1"><label>Folder on this computer</label>
          <input class="inp" id="iFolder" placeholder="e.g. C:\\Clients\\${esc(S.eng.client_name)}\\FY ${esc(S.eng.fy)}"></div>
        <button class="btn" id="bScan">Preview folder</button>
        <button class="btn pri" id="bRun">Run Intake</button>
      </div>
      <div id="iScanResult"></div>
      <div class="drop" id="iDrop">Drag files here, or <label style="text-decoration:underline;cursor:pointer">choose files<input type="file" id="iPick" multiple style="display:none"></label></div>
      <div class="note-box hidden" id="iResultBox"></div>
      <h3>Download TB template</h3>
      <div class="row"><div class="field"><label>Format</label><select class="inp" id="tFmt">${["DIV1", "DIV2", "LLP", "PART", "PROP", "AOP", "NPO"].map(f => `<option value="${f}"${f === engFormat() ? " selected" : ""}>${f}</option>`).join("")}</select></div>
        <button class="btn" id="bTplX">Mapped TB template (Excel)</button><button class="btn" id="bTplC">Master codes (CSV)</button></div>
      <h3>Files stored for this engagement</h3>
      <div class="grid" id="iFilesGrid" style="height:180px"></div>
      <h3>Trial balance</h3>
      <div id="iSummary" class="muted">No trial balance loaded yet.</div>`;
    $("#bTplX").onclick = guard(() => { const f = $("#tFmt").value; return download(`/api/template/Mapped-TB-template-${f}.xlsx`, `Mapped-TB-template-${f}.xlsx`); });
    $("#bTplC").onclick = guard(() => { const f = $("#tFmt").value; return download(`/api/template/Master-codes-${f}.csv`, `Master-codes-${f}.csv`); });
    const fg = new Grid($("#iFilesGrid"), { columns: [
      { key: "name", label: "File", w: 260 }, { key: "kind", label: "Class", w: 150 },
      { key: "size", label: "Size", w: 90, num: true, render: v => v == null ? "" : (v / 1024).toFixed(1) + " KB" },
      { key: "rows", label: "Rows", w: 70, num: true }, { key: "sha256", label: "Hash", w: 200, render: v => esc((v || "").slice(0, 16)) },
      { key: "created", label: "Stored", w: 150 }], empty: "No files stored yet.", nofilter: true });
    async function refresh() {
      const f = await api("intake.files", { eng_id });
      fg.setRows(f.files);
      const s = await api("intake.tb_summary", { eng_id });
      $("#iSummary").innerHTML = s.lines ? `<table class="plain mx"><tbody>
          <tr><td>Ledgers</td><td class="n">${s.lines}</td></tr>
          <tr><td>Debit total</td><td class="n">${fmtN(s.debit_total)}</td></tr>
          <tr><td>Credit total</td><td class="n">${fmtN(s.credit_total)}</td></tr>
          <tr class="tot"><td>${s.diff_status === "exact" ? "Balanced (no difference)" : s.diff_status === "within_tolerance" ? "Difference, within tolerance of " + fmtN(s.tolerance) : "Difference"}</td><td class="n ${s.balanced ? "ok" : "bad"}">${fmtN(s.diff)}</td></tr>
        </tbody></table>` : `<p class="muted">No trial balance loaded yet.</p>`;
    }
    function showResult(out, rerun) {
      const box = $("#iResultBox"); box.classList.remove("hidden");
      const parts = [];
      if (out.status === "done") {
        parts.push(`<p class="ok">Loaded. Every ledger now carries a mapping proposal — open Mapping to confirm.</p>`);
      } else if (out.status === "blocked") {
        parts.push(`<p class="bad">Blocked: ${esc(out.blocked_reason || "see findings")}</p>`);
        if (out.parse_errors && out.parse_errors.length) {
          parts.push(`<table class="plain"><thead><tr><th>Row</th><th>Column</th><th>Value</th><th>Why</th></tr></thead><tbody>` +
            out.parse_errors.map(x => `<tr><td>${x.row}</td><td>${esc(x.column)}</td><td>${esc(x.value)}</td><td>${esc(x.reason)}</td></tr>`).join("") + `</tbody></table>`);
        }
        if ((out.tb_files || []).length > 1 && (out.findings || []).some(f => f.code === "TB_MULTIPLE")) {
          parts.push(`<p>Choose the trial balance to load:</p>` + out.tb_files.map((n, i) => `<button class="btn" data-pick="${i}">${esc(n)}</button> `).join(""));
        }
        if ((out.findings || []).some(f => f.code === "TB_TALLY_NO_CLOSING")) parts.push(`<button class="btn" data-nil>Load them as nil</button>`);
      }
      if (out.remap) parts.push(`<p class="muted">Re-import: ${out.remap.carried} confirmed mapping(s) carried, ${out.remap.dropped} dropped, ${out.remap.new} new ledger(s).</p>`);
      const warns = (out.findings || []).filter(f => f.severity === "warning");
      if (warns.length) parts.push(`<ul>` + warns.map(f => `<li class="pend">${esc(f.title)}: ${esc(f.detail)}</li>`).join("") + `</ul>`);
      if (out.excluded_rows && out.excluded_rows.length) {
        parts.push(`<p>${out.excluded_rows.length} row(s) left out as totals — confirm none is a real ledger:</p>` +
          out.excluded_rows.map((x, i) => `<label style="display:block"><input type="checkbox" data-inc="${i}"> ${esc(x.name)} (row ${x.row}) — keep as a ledger</label>`).join("") +
          `<button class="btn" data-reinc>Run again with the ticked rows kept</button>`);
      }
      if (out.sheets && out.sheets.length > 1) {
        parts.push(`<p class="muted">Sheets in this workbook: ${out.sheets.map(esc).join(", ")}. Read: <b>${esc(out.sheet)}</b>.</p>`);
      }
      if (out.proposal && out.proposal.fy) {
        parts.push(`<p class="muted">Proposed from the file: FY ${esc(out.proposal.fy)} (${esc((out.proposal.candidates[0] || {}).basis || "")}); entity type ${esc(out.proposal.entity_type)} from the engagement. Please confirm.</p>`);
      }
      box.innerHTML = parts.join("");
      box.querySelectorAll("[data-pick]").forEach(btn => btn.onclick = guard(async () => rerun({ tb_file: out.tb_files[+btn.dataset.pick] })));
      const nil = box.querySelector("[data-nil]"); if (nil) nil.onclick = guard(async () => rerun({ accept_missing_closing: true }));
      const re = box.querySelector("[data-reinc]");
      if (re) re.onclick = guard(async () => {
        const keep = Array.from(box.querySelectorAll("[data-inc]")).filter(c => c.checked).map(c => out.excluded_rows[+c.dataset.inc].name);
        if (!keep.length) { toast("Tick the rows to keep first"); return; }
        await rerun({ include_excluded: keep });
      });
    }
    function tallyDialog(out, rerun) {
      const rows = out.preview.groups.map(g => `<tr><td>${esc(g.group)}</td><td class="n">${fmtN(g.total)}</td></tr>`).join("");
      const msg = out.preview.sanity === "ok" ? `<p class="ok">Assets come out as debit and liabilities as credit under this reading.</p>`
        : out.preview.sanity === "inverted" ? `<p class="bad">Assets come out as credit and liabilities as debit under this reading — the sign may be the wrong way round.</p>`
        : `<p class="muted">Not enough recognised groups to check assets against liabilities.</p>`;
      const ov = dialog(esc(out.question),
        `<p class="muted">${esc(out.file)}. Asked once per client; your answer is remembered. An inverted sign still balances, so check the totals.</p>${msg}
         <table class="plain"><thead><tr><th>Group</th><th>Total (debit +)</th></tr></thead><tbody>${rows}</tbody></table>
         <p>Assets ${fmtN(out.preview.assets_total)} / Liabilities ${fmtN(out.preview.liabilities_total)}</p>
         <label><input type="radio" name="tsign" value="1" checked> Yes, negative is debit (Tally's documented export)</label><br>
         <label><input type="radio" name="tsign" value="0"> No, positive is debit</label>`,
        async dlgOv => { await rerun({ tally_debit_negative: dlgOv.querySelector("input[name=tsign]:checked").value === "1" }); }, "Use this");
      ov.querySelector(".dlg").style.width = "560px";
    }
    async function runIntake(extra, useFolder) {
      const folder = useFolder ? $("#iFolder").value.trim() : "";
      const base = Object.assign({ eng_id }, folder ? { folder } : {}, extra || {});
      const go = async more => {
        const out = await api("intake.run", Object.assign({}, base, more || {}));
        if (out.status === "needs_wizard") {
          columnWizard(out, async colMap => {
            const out2 = await api("intake.run", Object.assign({}, base, more || {}, { column_map: { [out.file]: colMap } }));
            showResult(out2, r => go(Object.assign({}, more || {}, r))); await refresh();
          });
          return;
        }
        if (out.status === "needs_tally_sign") { tallyDialog(out, r => go(Object.assign({}, more || {}, r))); return; }
        showResult(out, r => go(Object.assign({}, more || {}, r))); await refresh();
      };
      await go();
    }
    $("#bRun").onclick = guard(async () => {
      if (!$("#iFolder").value.trim()) { toast("Enter a folder path, or drop / choose files below"); return; }
      await runIntake(null, true);
    });
    $("#bScan").onclick = guard(async () => {
      const folder = $("#iFolder").value.trim();
      if (!folder) { toast("Enter a folder path first"); return; }
      const out = await api("intake.scan_folder", { eng_id, folder });
      $("#iScanResult").innerHTML = out.files.length ? `<table class="plain"><thead><tr><th>File</th><th>Class</th><th>Already stored</th></tr></thead><tbody>` +
        out.files.map(f => `<tr><td>${esc(f.name)}</td><td>${esc(f.kind)}</td><td>${f.already_imported ? "Yes" : ""}</td></tr>`).join("") + `</tbody></table>`
        : `<p class="muted">No files found in that folder.</p>`;
    });
    async function uploadAndRun(files) {
      for (const file of files) {
        const b64 = arrayBufferToB64(await file.arrayBuffer());
        await api("intake.upload", { eng_id, filename: file.name, content_b64: b64 });
      }
      await runIntake({ filenames: Array.from(files).map(f => f.name) }, false);
    }
    $("#iPick").onchange = guard(async e => { if (e.target.files.length) await uploadAndRun(e.target.files); e.target.value = ""; });
    const drop = $("#iDrop");
    drop.addEventListener("dragover", e => { e.preventDefault(); drop.classList.add("over"); });
    drop.addEventListener("dragleave", () => drop.classList.remove("over"));
    drop.addEventListener("drop", guard(async e => {
      e.preventDefault(); drop.classList.remove("over");
      if (e.dataTransfer.files.length) await uploadAndRun(e.dataTransfer.files);
    }));
    await refresh();
  }

  // ---------------------------------------------------------------- Mapping (S2)
  const SRC_LABEL = { client_last_year: "Last year", client_last_year_crosswalk: "Last year (crosswalk)",
    office_learned: "Office-learned", exact: "Exact match", fuzzy: "Similar text", manual_review: "Needs manual review",
    user: "Chosen by you", none: "No match found", heading_only: "Heading only", ambiguous: "Several lines match" };
  async function vMapping() {
    const ct = frame("Mapping", kbd("Refresh proposals", "", false, "bRefresh"), "pad");
    if (!needEng(ct)) return;
    const eng_id = S.eng.id;
    ct.innerHTML = `
      <div id="mBanner"></div>
      <div class="row">
        <div class="field"><label>Show</label><select class="inp" id="mFilter">
          <option value="all">All ledgers</option><option value="unconfirmed">Unconfirmed only</option>
          <option value="low">Low confidence (&lt; 85%)</option></select></div>
        <div class="field"><label>Confirm all proposals at or above</label>
          <div style="display:flex;gap:6px"><input class="inp" id="mFloor" style="width:80px" value="90"><span style="align-self:center">%</span>
          <button class="btn" id="bConfirmAbove">Confirm all above</button></div></div>
      </div>
      <div class="grid" id="mGrid" style="height:380px"></div>
      <div id="mStats" class="muted" style="margin-top:8px"></div>`;
    let DATA = { rows: [], lines: [] };
    const g = new Grid($("#mGrid"), { columns: [
      { key: "ledger_name", label: "Ledger", w: 220 }, { key: "group_name", label: "Group", w: 160 },
      { key: "amount", label: "Amount", w: 120, num: true },
      { key: "label", label: "Proposed line", w: 300, render: (v, r) => v ? esc(v) : (r.status === "confirmed" ? "" : `<span class="bad">${esc(r.note || "No proposal \u2014 pick one")}</span>`) },
      { key: "warning", label: "Warning", w: 260, render: v => v ? `<span class="bad">${esc(v)}</span>` : "" },
      { key: "source", label: "Source", w: 150, render: v => esc(SRC_LABEL[v] || v) },
      { key: "confidence", label: "Confidence", w: 100, num: true,
        render: v => `<span class="${v >= 0.9 ? "ok" : v > 0 ? "" : "bad"}">${Math.round((v || 0) * 100)}%</span>` },
      { key: "status", label: "Status", w: 100, render: v => `<span class="${v === "confirmed" ? "ok" : "pend"}">${esc(v)}</span>` }],
      empty: "No ledgers \u2014 load a trial balance in Intake first.",
      onActivate: r => pickLine(r),
      onStatus: s => setStatus(`<span>${s.shown} ledger(s)</span><span class="sp"></span><span>Enter picks the master line \u2014 Alt+F filters</span>`) });

    function filteredRows() {
      const f = $("#mFilter").value;
      if (f === "unconfirmed") return DATA.rows.filter(r => r.status !== "confirmed");
      if (f === "low") return DATA.rows.filter(r => r.status !== "confirmed" && (r.confidence || 0) < 0.85);
      return DATA.rows;
    }
    async function refresh() {
      DATA = await api("mapping.list", { eng_id });
      g.setRows(filteredRows());
      const s = await api("mapping.summary", { eng_id });
      $("#mStats").innerHTML = `<table class="plain mx"><tbody><tr>
          <td>Total ${s.total}</td><td>Confirmed ${s.confirmed}</td><td>Unconfirmed ${s.unconfirmed}</td>
          <td>Mapped ${fmtN(s.mapped_amount)}</td><td>Unmapped ${fmtN(s.unmapped_amount)}</td></tr></tbody></table>`;
      $("#mBanner").innerHTML = s.blocks_next
        ? `<p class="bad"><b>This blocks moving to the next step:</b> ${s.block_reasons.map(esc).join(" ")}</p>`
        : (s.total ? `<p class="ok">Every ledger is confirmed.</p>` : "");
      if (s.warned) $("#mBanner").innerHTML += `<p class="pend">${s.warned} ledger(s) carry a warning (balance direction against the master line); they are never confirmed in bulk.</p>`;
    }
    function pickLine(row) {
      const options = DATA.lines.map(l => `<option value="${esc(l.code)}" ${l.code === row.code ? "selected" : ""}>${esc(l.code)} \u2014 ${esc(l.heading)} / ${esc(l.sub_heading)}</option>`).join("");
      dialog(`Map "${esc(row.ledger_name)}"`,
        `${row.warning ? `<p class="bad">${esc(row.warning)}</p>` : ""}${row.note ? `<p class="muted">${esc(row.note)}</p>` : ""}<div class="field"><label>Master line</label><select class="inp" id="pCode"><option value="">(choose one)</option>${options}</select></div>`,
        async dlgOv => {
          const code = dlgOv.querySelector("#pCode").value;
          if (!code) throw new Error("Choose a master line");
          await api("mapping.confirm", { eng_id, tb_line_id: row.tb_line_id, code });
          toast("Confirmed"); await refresh();
        }, "Confirm");
    }
    $("#mFilter").onchange = () => g.setRows(filteredRows());
    $("#bRefresh").onclick = guard(async () => { await api("mapping.propose_all", { eng_id }); await refresh(); toast("Proposals refreshed"); });
    $("#bConfirmAbove").onclick = guard(async () => {
      const pct = parseFloat($("#mFloor").value); if (!(pct >= 50 && pct <= 100)) throw new Error("Enter a percentage between 50 and 100");
      const out = await api("mapping.confirm_all_above", { eng_id, min_confidence: pct / 100 });
      toast(`Confirmed ${out.confirmed} ledger(s) at or above ${Math.round(out.min_confidence * 100)}%; skipped ${out.skipped_warned} with a warning`); await refresh();
    });
    await refresh();
  }

  // ---------------------------------------------------------------- settings (sign-in / account only in S0)
  async function vSettings() {
    const ct = frame("Settings", "", "pad");
    ct.innerHTML = `<table class="plain"><tbody>
      <tr><td>Signed in as</td><td><b>${esc(S.user)}</b></td></tr>
      <tr><td>Role</td><td>${esc(S.role)}</td></tr>
      </tbody></table>
      <p class="muted">The AI corner provider and key are set on the AI corner screen; the language-model layer for mapping and drafting is on the Assistant screen; per-client cash flow mode and Excel style are in the client master (Clients screen).</p>
      <button class="btn" id="bCp">Change password</button> <button class="btn" id="bSo">Sign out</button>`;
    $("#bCp").onclick = () => changePassword(false);
    $("#bSo").onclick = signOut;
  }

  // ---------------------------------------------------------------- clients (the one real S0 screen)
  const ENTITY_LABEL = { COMPANY: "Company", LLP: "LLP", PARTNERSHIP: "Partnership", PROPRIETORSHIP: "Proprietorship",
    AOP_BOI: "AOP / BOI", TRUST: "Trust", NPO: "NPO", SECTION8: "Section 8 company" };
  const ROLE_LABEL = { COMPILATION: "Compilation only", AUDIT: "Audit only", AUDIT_WITH_DRAFTING: "Audit with drafting support" };
  async function vClients() {
    const ct = frame("Clients and engagements", kbd("New client", "Alt+N", true, "bNew"));
    ct.innerHTML = `<div style="display:flex;flex-direction:column;height:100%">` +
      `<div class="grid" id="g" style="flex:1 1 auto;min-height:0;height:auto"></div>` +
      `<div id="sel" class="content pad hidden" style="flex:none;border-top:1px solid #cfcfcf"></div></div>`;
    const data = await api("client.list");
    const rows = [];
    data.clients.forEach(c => (c.engagements.length ? c.engagements : [{}]).forEach(e => rows.push({
      id: e.id, client_id: c.id, name: c.name, pan: c.pan || "", fy: e.fy || "", entity_type: e.entity_type ? ENTITY_LABEL[e.entity_type] || e.entity_type : "",
      division: e.division || "", our_role: e.our_role ? ROLE_LABEL[e.our_role] || e.our_role : "" })));
    const g = new Grid($("#g"), { columns: [{ key: "name", label: "Client", w: 220 }, { key: "pan", label: "PAN", w: 110 }, { key: "fy", label: "FY", w: 80 },
      { key: "entity_type", label: "Entity type", w: 160 }, { key: "division", label: "Division", w: 80 }, { key: "our_role", label: "Our role", w: 220 }],
      empty: "No clients yet. Press Alt+N to add one.",
      onActivate: r => r.id ? openEng(r.id) : newClient(r.name),
      onStatus: s => setStatus(`<span>${s.shown} engagements</span><span class="sp"></span><span>Enter switches to that engagement · Alt+N new client</span>`) });
    g.setRows(rows); $("#g").focus();
    const nc = guard(() => newClient());
    $("#bNew").onclick = nc; S.keys["alt+n"] = nc;
    if (S.eng) showSelected();
  }
  function showSelected() {
    const e = S.eng, box = $("#sel");
    if (!box) return;
    box.classList.remove("hidden");
    box.innerHTML = `<h3>Selected engagement</h3><table class="plain"><tbody>
      <tr><td>Client</td><td><b>${esc(e.client_name)}</b>${e.client_pan ? " · " + esc(e.client_pan) : ""}</td></tr>
      <tr><td>Financial year</td><td>${esc(e.fy)}</td></tr>
      <tr><td>Entity type</td><td>${esc(ENTITY_LABEL[e.entity_type] || e.entity_type)}${e.division ? " · " + esc(e.division) : ""}</td></tr>
      <tr><td>Our role</td><td>${esc(ROLE_LABEL[e.our_role] || e.our_role)}</td></tr>
      <tr><td>Status</td><td>${esc(e.status)}</td></tr>
      </tbody></table><p>${kbd("Client master…", "", false, "bMaster")}</p><p class="muted">Client master: cash flow statement mode and the Excel output style for this client.</p>`;
    const bm = $("#bMaster"); if (bm) bm.onclick = guard(clientMaster);
  }
  async function openEng(id) {
    S.eng = await api("engagement.get", { eng_id: id });
    $("#engBtn").textContent = `${S.eng.client_name} · FY ${S.eng.fy} ▾`;
    $("#stepTxt").textContent = `${S.eng.client_name} · FY ${S.eng.fy}`;
    showSelected();
    refreshSide();
    saved();
  }
  function entityFields(ov) {
    const sel = ov.querySelector("#nE");
    ov.querySelector("#nDivRow").style.display = sel.value === "COMPANY" ? "" : "none";
  }
  function newClient(name) {
    const ov = dialog("New client and engagement", `<div class="field"><label>Client name</label><input class="inp" id="nN" value="${name ? esc(name) : ""}"></div>
      <div class="field"><label>PAN (optional)</label><input class="inp" id="nP"></div>
      <div class="row"><div class="field"><label>Entity type</label><select class="inp" id="nE">${Object.entries(ENTITY_LABEL).map(([k, l]) => `<option value="${k}">${esc(l)}</option>`).join("")}</select></div>
      <div class="field" id="nDivRow"><label>Division</label><select class="inp" id="nD"><option value="DIV1">Division I (AS)</option><option value="DIV2">Division II (Ind AS)</option></select></div></div>
      <div class="row"><div class="field"><label>Financial year</label><select class="inp" id="nF"><option>2024-25</option><option selected>2025-26</option><option>2026-27</option></select></div>
      <div class="field" style="flex:1"><label>Our role</label><select class="inp" id="nR">${Object.entries(ROLE_LABEL).map(([k, l]) => `<option value="${k}">${esc(l)}</option>`).join("")}</select></div></div>`,
    async dlgOv => {
      const name_ = dlgOv.querySelector("#nN").value.trim();
      const c = await api("client.create", { name: name_, pan: dlgOv.querySelector("#nP").value });
      const entity_type = dlgOv.querySelector("#nE").value;
      const r = await api("engagement.create", { client_id: c.client_id, entity_type, division: entity_type === "COMPANY" ? dlgOv.querySelector("#nD").value : null,
        fy: dlgOv.querySelector("#nF").value, our_role: dlgOv.querySelector("#nR").value });
      toast("Client and engagement created"); await openEng(r.eng_id); go("clients");
    }, "Create");
    entityFields(ov);
    ov.querySelector("#nE").onchange = () => entityFields(ov);
  }

  document.addEventListener("keydown", e => {
    const k = (e.ctrlKey ? "ctrl+" : "") + (e.altKey ? "alt+" : "") + (e.shiftKey ? "shift+" : "") + e.key.toLowerCase();
    if (S.keys[k]) { e.preventDefault(); S.keys[k](); }
  });

  boot();
})();
