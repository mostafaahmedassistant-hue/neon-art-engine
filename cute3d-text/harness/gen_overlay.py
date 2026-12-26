import pathlib, re

idx = pathlib.Path('/workspace/cute3d/src/cute3d-engine/index.html').read_text()
style = re.search(r'<style>(.*?)</style>', idx, re.S).group(1)

# the real beats of the only real scene in the zip (proof-tools/scene.js)
scene = pathlib.Path('/workspace/cute3d/src/cute3d-engine/proof-tools/scene.js').read_text()
beats = re.search(r'const beats = (\[.*?\]);', scene, re.S).group(1)

html = """<!doctype html><html lang="en"><head><meta charset="utf-8"><title>overlay</title>
<style>%(style)s</style>
<style>
@font-face { font-family: Poppins; src: url('../src/cute3d-engine/vendor/fonts/poppins-latin-800-normal.woff2') format('woff2'); font-weight: 100 900; font-style: normal; }
body { background: none !important; }
#M { display: none !important; }
</style>
<script type="importmap">{"imports":{"three":"../src/cute3d-engine/vendor/three.module.js","cute3d":"../src/cute3d-engine/cute3d.js"}}</script>
</head><body>
<div id="stage"></div><div id="hook"></div><div id="caption"></div><div id="tag">EverydayStory</div>
<pre id="M"></pre>
<script type="module">
import { beatDriver } from 'cute3d';
const P = new URLSearchParams(location.search);
if (P.get('font') === 'poppins') {
  for (const el of ['hook','caption','tag']) document.getElementById(el).style.fontFamily = 'Poppins, sans-serif';
}
await document.fonts.load('800 74px Poppins').catch(()=>{});
await document.fonts.load('800 31px Poppins').catch(()=>{});
await document.fonts.load('700 19px Poppins').catch(()=>{});
await document.fonts.ready;

const beats = %(beats)s;
if (P.get('caption')) beats[0].caption = P.get('caption');
if (P.get('hook')) beats[0].hook = P.get('hook').split('|');
if (P.get('tag')) document.getElementById('tag').textContent = P.get('tag');
const hookEl = document.getElementById('hook'), capEl = document.getElementById('caption'), tagEl = document.getElementById('tag');
const driver = beatDriver(beats, { hookEl, captionEl: capEl });
const t = P.get('t');
driver.update(t === 'none' || t === null ? 0 : parseFloat(t));
if (t === 'none' || t === null) hookEl.style.transform = 'none';

const r = el => { const b = el.getBoundingClientRect(); return [b.x,b.y,b.width,b.height]; };
const textRects = el => { const rg = document.createRange(); rg.selectNodeContents(el);
  return [...rg.getClientRects()].map(b => [b.x,b.y,b.width,b.height]); };
const out = {
  viewport: [innerWidth, innerHeight],
  fontFamily: getComputedStyle(hookEl).fontFamily,
  hook: r(hookEl), hookLines: [...hookEl.children].map(e => ({cls: e.className, rect: r(e), textRects: textRects(e)})),
  caption: r(capEl), captionText: textRects(capEl),
  tag: r(tagEl), tagText: textRects(tagEl),
  transform: getComputedStyle(hookEl).transform,
  captionStyle: {fs: getComputedStyle(capEl).fontSize, lh: getComputedStyle(capEl).lineHeight,
                 bg: getComputedStyle(capEl).backgroundColor, br: getComputedStyle(capEl).borderRadius},
};
document.getElementById('M').textContent = JSON.stringify(out);
</script></body></html>""" % {'style': style, 'beats': beats}

pathlib.Path('/workspace/cute3d/harness/overlay.html').write_text(html)
print('ok', len(html))
