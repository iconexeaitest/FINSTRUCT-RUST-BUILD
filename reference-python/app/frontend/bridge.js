/* Desktop window only (loaded first; does nothing in a browser). The page has no server: every fetch("/api/...") goes
   to the FinStruct engine inside the same process through the pywebview bridge, so no network port exists. Uploads
   are sent as base64 parts, replies come back as base64 bodies; downloads are saved by the desktop side with a
   Save dialog. Display preferences and the last engagement are kept in the data folder (the window has no web
   origin for storage). */
(function () {
  const D = window.__FINSTRUCT_DESKTOP__;
  if (!D) return;
  const ready = new Promise(res => (window.pywebview && window.pywebview.api) ? res() : window.addEventListener("pywebviewready", () => res()));
  const b64 = buf => { let s = ""; const a = new Uint8Array(buf); for (let i = 0; i < a.length; i += 0x8000) s += String.fromCharCode.apply(null, a.subarray(i, i + 0x8000)); return btoa(s); };
  const unb64 = s => Uint8Array.from(atob(s), c => c.charCodeAt(0));

  async function body(init) {
    const bd = init.body;
    if (bd == null) return null;
    if (typeof bd === "string") { try { return { json: JSON.parse(bd) }; } catch (e) { return { b64: btoa(unescape(encodeURIComponent(bd))) }; } }
    if (bd instanceof FormData) {
      const form = [];
      for (const [name, v] of bd.entries()) form.push(v instanceof Blob ? { name, filename: v.name || "file", b64: b64(await v.arrayBuffer()) } : { name, value: String(v) });
      return { form };
    }
    throw new Error("Unsupported request body");
  }
  window.fetch = async function (url, init) {
    init = init || {};
    await ready;
    const r = await window.pywebview.api.request((init.method || "GET").toUpperCase(), String(url), init.headers || {}, await body(init));
    return new Response(r.body ? unb64(r.body) : null, { status: r.status, headers: r.headers });
  };
  window.FinStructDesktop = { save: async (path, token) => { await ready; return window.pywebview.api.save(path, token || ""); } };

  // storage: keep what the app writes; persist localStorage in the data folder
  function store(init, persist) {
    const m = new Map(Object.entries(init || {}));
    const sync = () => persist && ready.then(() => window.pywebview.api.prefs(Object.fromEntries(m)));
    return { getItem: k => (m.has(k) ? m.get(k) : null), setItem: (k, v) => { m.set(k, String(v)); sync(); }, removeItem: k => { m.delete(k); sync(); },
      clear: () => { m.clear(); sync(); }, key: i => [...m.keys()][i] ?? null, get length() { return m.size; } };
  }
  for (const [name, persist] of [["localStorage", true], ["sessionStorage", false]]) {
    let ok = false; try { window[name].length; ok = true; } catch (e) { /* no origin */ }
    if (!ok || persist) Object.defineProperty(window, name, { configurable: true, value: store(persist ? D.prefs : {}, persist) });
  }
})();
