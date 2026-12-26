// Minimal CDP driver: exact 720x1280 viewport, transparent background,
// optional pre-screenshot evaluation, PNG + optional metrics JSON out.
import { spawn } from 'node:child_process';
import fs from 'node:fs';

const argv = process.argv.slice(2);
const arg = (n, d) => { const i = argv.indexOf('--' + n); return i >= 0 ? argv[i + 1] : d; };
const url = arg('url');
const out = arg('out', '/tmp/shot.png');
const evalFile = arg('eval');
const metricsOut = arg('metrics');
const W = parseInt(arg('w', '720'), 10);
const H = parseInt(arg('h', '1280'), 10);
const bg = arg('bg', 'transparent');

const profile = '/tmp/cdp-' + process.pid + '-' + Date.now();
const chrome = spawn('google-chrome', [
  '--headless=new', '--no-sandbox', '--hide-scrollbars', '--allow-file-access-from-files',
  '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--disable-dev-shm-usage',
  '--no-first-run', '--no-default-browser-check',
  '--user-data-dir=' + profile, '--remote-debugging-port=0', 'about:blank',
], { stdio: ['ignore', 'ignore', 'pipe'] });

const wsUrl = await new Promise((resolve, reject) => {
  let buf = '';
  const t = setTimeout(() => reject(new Error('chrome did not report a devtools socket')), 20000);
  chrome.stderr.on('data', (d) => {
    buf += d.toString();
    const m = buf.match(/DevTools listening on (ws:\/\/\S+)/);
    if (m) { clearTimeout(t); resolve(m[1]); }
  });
});

const ws = new WebSocket(wsUrl);
await new Promise((r) => ws.addEventListener('open', r, { once: true }));
let seq = 0;
const pending = new Map();
const events = [];
ws.addEventListener('message', (ev) => {
  const msg = JSON.parse(ev.data);
  if (msg.id && pending.has(msg.id)) {
    const { res, rej } = pending.get(msg.id);
    pending.delete(msg.id);
    msg.error ? rej(new Error(JSON.stringify(msg.error))) : res(msg.result);
  } else if (msg.method) {
    events.push(msg);
  }
});
const send = (method, params = {}, sessionId) => new Promise((res, rej) => {
  const id = ++seq;
  pending.set(id, { res, rej });
  ws.send(JSON.stringify({ id, method, params, sessionId }));
});

const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
const S = sessionId;
await send('Page.enable', {}, S);
await send('Runtime.enable', {}, S);
await send('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: 1, mobile: false }, S);
if (bg === 'transparent') await send('Emulation.setDefaultBackgroundColorOverride', { color: { r: 0, g: 0, b: 0, a: 0 } }, S);
await send('Page.navigate', { url }, S);

// wait for load, then fonts
for (let i = 0; i < 200; i++) {
  const r = await send('Runtime.evaluate', { expression: 'document.readyState', returnByValue: true }, S);
  if (r.result.value === 'complete') break;
  await new Promise((r2) => setTimeout(r2, 50));
}
await send('Runtime.evaluate', {
  expression: 'document.fonts.ready.then(()=>true)', awaitPromise: true, returnByValue: true,
}, S);
await new Promise((r2) => setTimeout(r2, 150));

let metrics = null;
if (evalFile) {
  const expr = fs.readFileSync(evalFile, 'utf8');
  const r = await send('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true }, S);
  if (r.exceptionDetails) throw new Error('eval failed: ' + JSON.stringify(r.exceptionDetails));
  metrics = r.result.value;
}

const shot = await send('Page.captureScreenshot', {
  format: 'png', fromSurface: true, captureBeyondViewport: false,
}, S);
fs.writeFileSync(out, Buffer.from(shot.data, 'base64'));
if (metricsOut && metrics !== null) fs.writeFileSync(metricsOut, JSON.stringify(metrics, null, 1));
for (const e of events) { if (e.method === 'Runtime.exceptionThrown') console.error('EXC', JSON.stringify(e.params.exceptionDetails.exception || e.params.exceptionDetails)); if (e.method === 'Runtime.consoleAPICalled') console.error('LOG', JSON.stringify(e.params.args.map(a => a.value))); }
console.log(JSON.stringify({ out, metrics: metrics ? 'written' : 'none' }));
ws.close();
chrome.kill('SIGKILL');
