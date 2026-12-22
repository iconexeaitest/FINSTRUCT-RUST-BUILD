/* Display preferences (per viewer, this browser): theme light (default) / dark / system, window zoom, text size.
   Loaded before the page paints so there is no flash of the wrong theme. */
(function () {
  const KEY = "finstruct_display";
  const D = { theme: "light", zoom: 1, text: 1, v: 1 };
  let p = D;
  try { p = Object.assign({}, D, JSON.parse(localStorage.getItem(KEY) || "{}")); } catch (e) { /* storage blocked: defaults */ }
  const mq = window.matchMedia ? window.matchMedia("(prefers-color-scheme: dark)") : null;
  function apply() {
    const dark = p.theme === "dark" || (p.theme === "system" && mq && mq.matches);
    document.documentElement.setAttribute("data-theme", dark ? "dark" : "light");
    document.documentElement.style.setProperty("--zoom", p.zoom);
    document.documentElement.style.setProperty("--text", p.text);
  }
  function save() { try { localStorage.setItem(KEY, JSON.stringify(p)); } catch (e) { /* ignore */ } apply(); window.dispatchEvent(new Event("finstructdisplay")); }
  if (mq && mq.addEventListener) mq.addEventListener("change", apply);
  const clamp = (v, a, b) => Math.round(Math.min(b, Math.max(a, v)) * 100) / 100;
  window.FinStructDisplay = {
    get: () => Object.assign({}, p),
    theme: t => { p.theme = t; save(); },
    zoom: d => { p.zoom = d === 0 ? 1 : clamp(p.zoom + d, 0.6, 2); save(); },
    text: d => { p.text = d === 0 ? 1 : clamp(p.text + d, 0.8, 1.6); save(); },
  };
  apply();
  document.addEventListener("keydown", e => {
    if (!e.ctrlKey || e.altKey) return;
    const k = e.key;
    if (k === "=" || k === "+") { e.preventDefault(); e.shiftKey ? FinStructDisplay.text(0.1) : FinStructDisplay.zoom(0.1); }
    else if (k === "-" || k === "_") { e.preventDefault(); e.shiftKey ? FinStructDisplay.text(-0.1) : FinStructDisplay.zoom(-0.1); }
    else if (k === "0" || k === ")") { e.preventDefault(); e.shiftKey ? FinStructDisplay.text(0) : FinStructDisplay.zoom(0); }
  }, true);
})();
