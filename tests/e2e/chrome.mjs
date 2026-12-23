// Drives a real Chrome over its debugging port, or, with ATTACH=<port>, the program's own window. No packages needed.
import { spawn } from 'node:child_process';
import { mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

export const wait = ms => new Promise(r => setTimeout(r, ms));
export async function open(url, { width = 1440, height = 900, port = +process.env.CHROME_PORT || 9333, downloads } = {}) {
  const own = process.env.ATTACH;
  if (own) port = own;
  const dir = mkdtempSync(join(tmpdir(), 'fs-chrome-'));
  const chrome = !own && spawn(process.env.CHROME || 'google-chrome', ['--headless=new', '--no-sandbox', '--no-first-run', '--no-proxy-server', `--remote-debugging-port=${port}`, `--user-data-dir=${dir}`, `--window-size=${width},${height}`, 'about:blank'], { stdio: 'ignore' });
  // The port answers a moment before the page is there.
  let page;
  for (let i = 0; i < 200 && !page; i++) { await wait(300); page = await fetch(`http://127.0.0.1:${port}/json`).then(r => r.json()).then(l => l.find(t => t.type === 'page')).catch(() => null); }
  if (!page) throw new Error(`No page answers on port ${port}`);
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise(r => { ws.onopen = r; });
  let id = 0, chooser = null;
  const waiting = new Map(), problems = [];
  ws.onmessage = m => {
    const v = JSON.parse(m.data);
    if (v.id) { const [ok, no] = waiting.get(v.id); waiting.delete(v.id); v.error ? no(new Error(v.error.message)) : ok(v.result); }
    else if (v.method === 'Page.fileChooserOpened') chooser?.(v.params.backendNodeId);
    else if (v.method === 'Runtime.exceptionThrown') problems.push('exception: ' + (v.params.exceptionDetails.exception?.description || v.params.exceptionDetails.text));
    else if (v.method === 'Runtime.consoleAPICalled' && ['error', 'warning'].includes(v.params.type)) problems.push('console: ' + v.params.args.map(a => a.value).join(' '));
    else if (v.method === 'Log.entryAdded' && v.params.entry.level === 'error') problems.push('log: ' + v.params.entry.text + ' ' + (v.params.entry.url || ''));
  };
  const send = (method, params = {}) => new Promise((ok, no) => { waiting.set(++id, [ok, no]); ws.send(JSON.stringify({ id, method, params })); });
  await Promise.all(['Page', 'Runtime', 'Log', 'DOM'].map(d => send(d + '.enable')));
  await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: +process.env.SCALE || 1, mobile: false });
  if (downloads) await send('Browser.setDownloadBehavior', { behavior: 'allow', downloadPath: downloads });
  if (!own) await send('Page.navigate', { url });
  const js = async code => {
    const r = await send('Runtime.evaluate', { expression: code, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
    return r.result.value;
  };
  const until = async (code, what = code, ms = 20000) => {
    for (const t = Date.now(); Date.now() - t < ms;) { if (await js(`(()=>{try{return !!(${code})}catch{return false}})()`)) return; await wait(60); }
    throw new Error(`Did not happen: ${what}\nOn screen: ${(await js('document.body.innerText')).slice(0, 900)}`);
  };
  const idle = () => until('!busy', 'the app is idle', 60000);
  // A real mouse click in the middle of the first visible match.
  const click = async (sel, text = '') => {
    const find = `(()=>{const e=[...document.querySelectorAll(${JSON.stringify(sel)})].find(e=>e.checkVisibility({contentVisibilityAuto:true,visibilityProperty:true})&&!e.disabled&&e.textContent.trim().startsWith(${JSON.stringify(text)}));if(!e)return null;e.scrollIntoView({block:'nearest'});const r=e.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()`;
    await until(find, `click ${sel} ${text}`);
    const [x, y] = await js(find);
    for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await send('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' ? 'none' : 'left', clickCount: 1 });
    await wait(60); await idle();
  };
  const type = async (sel, value) => {
    await until(`document.querySelector(${JSON.stringify(sel)})`, 'field ' + sel);
    const list = await js(`(()=>{const e=document.querySelector(${JSON.stringify(sel)});e.scrollIntoView({block:'nearest'});e.focus();if(e.tagName!=='SELECT'){e.select();return false}e.value=${JSON.stringify(value)};e.dispatchEvent(new Event('change',{bubbles:true}));return true})()`);
    if (!list) await send('Input.insertText', { text: value });
  };
  const VK = { Enter: 13, Escape: 27, ArrowUp: 38, ArrowDown: 40, F1: 112, F2: 113, ' ': 32 };
  const key = async (k, { ctrl, alt, shift } = {}) => {
    const p = { key: k, code: k === ' ' ? 'Space' : k.length === 1 ? 'Key' + k.toUpperCase() : k, windowsVirtualKeyCode: VK[k] || k.toUpperCase().charCodeAt(0), modifiers: (alt ? 1 : 0) + (ctrl ? 2 : 0) + (shift ? 8 : 0) };
    if (k === 'Enter' && !ctrl && !alt) p.text = '\r';
    await send('Input.dispatchKeyEvent', { type: p.text ? 'keyDown' : 'rawKeyDown', ...p });
    await send('Input.dispatchKeyEvent', { type: 'keyUp', ...p });
    await wait(60); await idle();
  };
  const shot = async file => { await wait(120); const { data } = await send('Page.captureScreenshot', { format: 'png' }); writeFileSync(file, Buffer.from(data, 'base64')); };
  // Presses the page's own file button and gives it a file.
  const file = async (path, press) => {
    await send('Page.setInterceptFileChooserDialog', { enabled: true });
    const chosen = new Promise(r => { chooser = r; });
    await press();
    await send('DOM.setFileInputFiles', { files: [path], backendNodeId: await chosen });
    await wait(300); await idle();
  };
  const close = async () => { ws.close(); if (chrome) chrome.kill(); await wait(400); rmSync(dir, { recursive: true, force: true, maxRetries: 5 }); };
  return { js, until, idle, click, type, key, shot, file, send, problems, close };
}
