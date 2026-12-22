/* ARW grid: virtual rows, sticky header + filter row, keyboard navigation, range selection, sort, inline edit. */
(function () {
  const esc = s => String(s == null ? "" : s).replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
  const fmtN = v => (v == null || v === "" ? "" : (typeof v === "number" ? (Math.abs(v) < 0.005 ? "-" : v.toLocaleString("en-IN", { minimumFractionDigits: 2, maximumFractionDigits: 2 })) : v));

  function matchFilter(val, f, num) {
    if (!f) return true;
    f = f.trim();
    if (num) {
      const v = Number(val) || 0;
      const m = f.match(/^(<>|>=|<=|>|<|=)?\s*(-?[\d.,]+)$/);
      if (m) {
        const x = Number(m[2].replace(/,/g, ""));
        switch (m[1]) { case ">": return v > x; case "<": return v < x; case ">=": return v >= x; case "<=": return v <= x;
          case "<>": return Math.abs(v - x) > 0.004; default: return Math.abs(v - x) < 0.005; }
      }
    }
    return String(val == null ? "" : val).toLowerCase().includes(f.toLowerCase());
  }

  class Grid {
    constructor(el, opts) {
      this.el = el; this.o = Object.assign({ rowNo: true, rowH: 25 }, opts);
      this.all = []; this.view = []; this.filters = {}; this.sort = null; this.sel = new Set(); this.cur = -1; this.anchor = -1;
      el.classList.add("grid"); el.tabIndex = 0;
      el.addEventListener("scroll", () => this._raf());
      el.addEventListener("keydown", e => this._key(e));
      el.addEventListener("focus", () => { if (this.cur < 0 && this.view.length) this._move(0, false); });
      this._build();
    }
    _build() {
      const c = this.o.columns;
      const cols = (this.o.rowNo ? '<col style="width:48px">' : "") + c.map(x => `<col style="width:${x.w || 110}px">`).join("");
      const head = (this.o.rowNo ? '<th class="rn"></th>' : "") + c.map((x, i) => `<th data-i="${i}" class="${x.num ? "n" : ""}" title="${esc(x.label)}">${esc(x.label)}</th>`).join("");
      const filt = (this.o.rowNo ? '<td class="rn"></td>' : "") + c.map((x, i) => `<td>${x.nofilter ? "" : `<input data-i="${i}" placeholder="${x.num ? "e.g. <>0" : "filter"}">`}</td>`).join("");
      this.el.innerHTML = `<table><colgroup>${cols}</colgroup><thead><tr>${head}</tr><tr class="f">${filt}</tr></thead><tbody></tbody></table>`;
      this.tbody = this.el.querySelector("tbody");
      this.el.querySelectorAll("th[data-i]").forEach(th => th.addEventListener("click", () => this._sortBy(+th.dataset.i)));
      let t;
      this.el.querySelectorAll("tr.f input").forEach(inp => {
        inp.addEventListener("input", () => { clearTimeout(t); t = setTimeout(() => { this.filters[+inp.dataset.i] = inp.value; this._apply(); }, 150); });
        inp.addEventListener("keydown", e => { if (e.key === "ArrowDown" || e.key === "Enter") { e.preventDefault(); this.el.focus(); if (this.cur < 0) this._move(0, false); } e.stopPropagation(); });
      });
      this.tbody.addEventListener("mousedown", e => this._click(e));
      this.tbody.addEventListener("dblclick", e => this._dbl(e));
    }
    setRows(rows, keepSel) {
      const prev = keepSel ? new Set([...this.sel].map(i => this.view[i] && this.view[i].id)) : null;
      this.all = rows || [];
      this._apply(prev);
    }
    _apply(prevIds) {
      const c = this.o.columns;
      let v = this.all.filter(r => c.every((x, i) => matchFilter(x.val ? x.val(r) : r[x.key], this.filters[i], x.num)));
      if (this.sort) {
        const { i, dir } = this.sort, x = c[i];
        const g = r => (x.val ? x.val(r) : r[x.key]);
        v = v.slice().sort((a, b) => { const A = g(a), B = g(b); if (A == B) return 0; if (A == null) return 1; if (B == null) return -1; return (A > B ? 1 : -1) * dir; });
      }
      this.view = v;
      this.sel = new Set();
      if (prevIds) v.forEach((r, i) => { if (prevIds.has(r.id)) this.sel.add(i); });
      if (this.cur >= v.length) this.cur = v.length - 1;
      this.render(); this._status();
    }
    _sortBy(i) {
      this.sort = this.sort && this.sort.i === i ? (this.sort.dir === 1 ? { i, dir: -1 } : null) : { i, dir: 1 };
      this.el.querySelectorAll("th[data-i]").forEach(th => { const k = +th.dataset.i; th.textContent = this.o.columns[k].label + (this.sort && this.sort.i === k ? (this.sort.dir === 1 ? " ▲" : " ▼") : ""); });
      this._apply();
    }
    _raf() { if (this._p) return; this._p = requestAnimationFrame(() => { this._p = null; this.render(); }); }
    render() {
      const h = this.o.rowH, n = this.view.length;
      const top = Math.max(0, this.el.scrollTop - 60), H = this.el.clientHeight || 600;
      const s = Math.max(0, Math.floor(top / h) - 10), e = Math.min(n, Math.ceil((top + H) / h) + 20);
      const c = this.o.columns, span = c.length + (this.o.rowNo ? 1 : 0);
      let html = `<tr class="sp-row"><td colspan="${span}" style="height:${s * h}px"></td></tr>`;
      for (let i = s; i < e; i++) {
        const r = this.view[i];
        const cls = [this.sel.has(i) ? "sel" : "", i === this.cur ? "cur" : "", this.o.rowClass ? this.o.rowClass(r) : ""].join(" ");
        html += `<tr data-r="${i}" class="${cls}">` + (this.o.rowNo ? `<td class="rn">${i + 1}</td>` : "") +
          c.map((x, j) => { const raw = x.val ? x.val(r) : r[x.key]; const out = x.render ? x.render(raw, r) : esc(x.num ? fmtN(raw) : raw);
            const ed = x.editable && x.editable(r) ? " ed" : ""; const cc = x.cls ? " " + x.cls(r) : "";
            return `<td data-c="${j}" class="${x.num ? "n" : ""}${ed}${cc}" title="${esc(typeof raw === "number" ? "" : raw)}">${out}</td>`; }).join("") + "</tr>";
      }
      html += `<tr class="sp-row"><td colspan="${span}" style="height:${Math.max(0, (n - e) * h)}px"></td></tr>`;
      if (!n) html = `<tr><td colspan="${span}" style="padding:14px;color:#888">${esc(this.o.empty || "No rows")}</td></tr>`;
      this.tbody.innerHTML = html;
    }
    _paint() {
      // Selection change only: update row classes in place. Rebuilding the rows on mousedown replaced the cell under the mouse,
      // so the browser never fired dblclick (the two clicks landed on different elements) and cells could not be edited.
      this.tbody.querySelectorAll("tr[data-r]").forEach(tr => { const i = +tr.dataset.r; tr.classList.toggle("sel", this.sel.has(i)); tr.classList.toggle("cur", i === this.cur); });
    }
    _click(e) {
      if (e.target.tagName === "INPUT") return;
      const tr = e.target.closest("tr[data-r]"); if (!tr) return;
      const i = +tr.dataset.r; const tdc = e.target.closest("td[data-c]"); if (tdc) this.curCol = +tdc.dataset.c;
      if (e.shiftKey && this.anchor >= 0) { this.sel = new Set(); const [a, b] = [Math.min(this.anchor, i), Math.max(this.anchor, i)]; for (let k = a; k <= b; k++) this.sel.add(k); }
      else if (e.ctrlKey || e.metaKey) { this.sel.has(i) ? this.sel.delete(i) : this.sel.add(i); this.anchor = i; }
      else { this.sel = new Set([i]); this.anchor = i; }
      this.cur = i; this._paint(); this._status(); this.el.focus({ preventScroll: true });
      if (e.shiftKey || e.ctrlKey || e.detail > 1) e.preventDefault();
    }
    _dbl(e) {
      const td = e.target.closest("td[data-c]"), tr = e.target.closest("tr[data-r]"); if (!td || !tr) return;
      const x = this.o.columns[+td.dataset.c], r = this.view[+tr.dataset.r];
      if (!x || !r || td.querySelector("input")) return;
      if (x.editable && x.editable(r) && this.o.onEdit) this._edit(td, x, r);
      else if (this.o.onActivate) this.o.onActivate(r);
    }
    _edit(td, x, r) {
      const old = x.val ? x.val(r) : r[x.key];
      td.innerHTML = `<input style="width:100%;border:0;padding:0;background:#fff;text-align:${x.num ? "right" : "left"}" value="${esc(old == null ? "" : old)}">`;
      const inp = td.querySelector("input"); inp.focus(); inp.select();
      const done = ok => { if (done.d) return; done.d = 1; if (ok && inp.value !== String(old == null ? "" : old)) this.o.onEdit(r, x.key, inp.value); else this.render(); this.el.focus(); };
      inp.addEventListener("keydown", ev => { ev.stopPropagation(); if (ev.key === "Enter") done(true); if (ev.key === "Escape") done(false); });
      inp.addEventListener("blur", () => done(true));
    }
    editCurrent() {
      if (this.cur < 0) return;
      const r = this.view[this.cur]; const cs = this.o.columns;
      const j = this.curCol >= 0 && cs[this.curCol] && cs[this.curCol].editable && cs[this.curCol].editable(r) ? this.curCol : cs.findIndex(x => x.editable && x.editable(r)); if (j < 0) return;
      const td = this.tbody.querySelector(`tr[data-r="${this.cur}"] td[data-c="${j}"]`); if (td) this._edit(td, this.o.columns[j], r);
    }
    _move(i, extend) {
      const n = this.view.length; if (!n) return;
      i = Math.max(0, Math.min(n - 1, i));
      if (extend) { if (this.anchor < 0) this.anchor = this.cur < 0 ? i : this.cur; this.sel = new Set(); const [a, b] = [Math.min(this.anchor, i), Math.max(this.anchor, i)]; for (let k = a; k <= b; k++) this.sel.add(k); }
      else { this.sel = new Set([i]); this.anchor = i; }
      this.cur = i;
      const h = this.o.rowH, y = i * h, head = 52;
      if (y < this.el.scrollTop) this.el.scrollTop = y; else if (y + h + head > this.el.scrollTop + this.el.clientHeight) this.el.scrollTop = y + h + head - this.el.clientHeight;
      this.render(); this._status();
    }
    _key(e) {
      const page = Math.max(1, Math.floor(this.el.clientHeight / this.o.rowH) - 3);
      const k = e.key;
      if (k === "ArrowDown") { e.preventDefault(); this._move(e.ctrlKey ? this.view.length - 1 : this.cur + 1, e.shiftKey); }
      else if (k === "ArrowUp") { e.preventDefault(); this._move(e.ctrlKey ? 0 : this.cur - 1, e.shiftKey); }
      else if (k === "PageDown") { e.preventDefault(); this._move(this.cur + page, e.shiftKey); }
      else if (k === "PageUp") { e.preventDefault(); this._move(this.cur - page, e.shiftKey); }
      else if (k === "Home" && e.ctrlKey) { e.preventDefault(); this._move(0, e.shiftKey); }
      else if (k === "End" && e.ctrlKey) { e.preventDefault(); this._move(this.view.length - 1, e.shiftKey); }
      else if ((k === "a" || k === "A") && e.ctrlKey && !e.altKey) { e.preventDefault(); this.sel = new Set(this.view.map((_, i) => i)); this.render(); this._status(); }
      else if (k === "Enter" || k === "F2") { e.preventDefault(); if (k === "F2") this.editCurrent(); else if (this.o.onActivate && this.cur >= 0) this.o.onActivate(this.view[this.cur]); }
      else if (k === " " && this.o.onSpace) { e.preventDefault(); this.o.onSpace(); }
      else if (k === "f" && e.altKey) { e.preventDefault(); const f = this.el.querySelector("tr.f input"); if (f) f.focus(); }
    }
    selected() { return [...this.sel].sort((a, b) => a - b).map(i => this.view[i]); }
    current() { return this.cur >= 0 ? this.view[this.cur] : null; }
    _status() {
      if (!this.o.onStatus) return;
      const s = this.selected(); let sum = null;
      if (this.o.sumKey) sum = s.reduce((a, r) => a + (Number(typeof this.o.sumKey === "function" ? this.o.sumKey(r) : r[this.o.sumKey]) || 0), 0);
      this.o.onStatus({ shown: this.view.length, total: this.all.length, selected: s.length, sum, current: this.current() });
      if (this.o.onSelect) this.o.onSelect(s);
    }
  }
  window.Grid = Grid; window.fmtN = fmtN; window.esc = esc;
})();
