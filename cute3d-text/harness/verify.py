#!/usr/bin/env python3
"""End-to-end parity check: JS DOM overlay vs the Rust module, same frame.

Renders the real proof-scene beat (hook 'FOURTH KNOCK' / 'SHE LIVED', caption
'Tools proof: post + Kenney + KayKit', tag 'EverydayStory') through the engine's
own beatDriver + index.html CSS in headless Chrome, and through cute3d-text, then
reports per-block ink metrics and writes the comparison images.

Usage: verify.py [--t 2.244]
"""
import json, subprocess, sys, hashlib, os
from PIL import Image
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
BIN = "/workspace/cute3d/cute3d-text/target/release/cute3d-text"
CAPTION = "Tools proof: post + Kenney + KayKit"
HOOK = "FOURTH KNOCK|SHE LIVED"
TAG = "EverydayStory"

def run(cmd, **kw):
    return subprocess.run(cmd, check=True, capture_output=True, text=True, **kw)

FACE = "engine"   # "engine" = the CSS stack as the browser resolves it here


def dom_shot(t, out):
    q = "" if FACE == "engine" else "font=poppins&"
    url = f"file://{HERE}/overlay.html?{q}t={t}"
    run(["node", f"{HERE}/shot.mjs", "--url", url, "--out", out])

def rust_render(t, out):
    args = [BIN, "--hook", HOOK, "--caption", CAPTION, "--tag", TAG, "--out", out, "--json"]
    if t != "none":
        args += ["--t", str(t)]
    if FACE == "poppins":
        args += ["--font", "poppins"]
    r = run(args)
    return json.loads(r.stdout)

def metrics(dom_png, rust_png, regions):
    dom = np.array(Image.open(dom_png).convert("RGBA")).astype(float)
    rust = np.array(Image.open(rust_png).convert("RGBA")).astype(float)
    out = {}
    for name, (y0, y1, x0, x1) in regions.items():
        d, r = dom[y0:y1, x0:x1], rust[y0:y1, x0:x1]
        ad, ar = d[:, :, 3], r[:, :, 3]
        md, mr = ad > 8, ar > 8
        union = (md | mr).sum()
        iou = (md & mr).sum() / union if union else 1.0
        over32 = ((np.abs(ad - ar) > 32) & (md | mr)).sum() / union if union else 0.0
        ys, xs = np.mgrid[0:d.shape[0], 0:d.shape[1]]
        cd = ((ys * ad).sum() / ad.sum(), (xs * ad).sum() / ad.sum())
        cr = ((ys * ar).sum() / ar.sum(), (xs * ar).sum() / ar.sum())
        # colour error where both have ink
        both = md & mr
        cerr = float(np.abs(d[:, :, :3] - r[:, :, :3])[both].mean()) if both.any() else 0.0
        out[name] = {
            "ink_dom_px": int(md.sum()), "ink_rust_px": int(mr.sum()),
            "mask_iou": round(float(iou), 4),
            "pct_ink_differing_over_32": round(100 * float(over32), 2),
            "centroid_offset_px": {"dy": round(float(cr[0] - cd[0]), 2), "dx": round(float(cr[1] - cd[1]), 2)},
            "mean_rgb_error_where_both_inked": round(cerr, 2),
        }
    return out

def line2_colours(dom_png, rust_png):
    """The .line2 case: yellow fill under a blue stroke. Counts the colour
    classes on both sides and the pixel the stroke lands on inside a glyph."""
    out = {}
    for name, f in (("js", dom_png), ("rust", rust_png)):
        a = np.array(Image.open(f).convert("RGBA")).astype(int)[115:200, 0:720]
        al = a[:, :, 3]
        blue = ((a[:, :, 2] > 150) & (a[:, :, 0] < 90) & (al > 200)).sum()
        yellow = ((a[:, :, 0] > 200) & (a[:, :, 1] > 180) & (a[:, :, 2] < 140) & (al > 200)).sum()
        blend = ((a[:, :, 0] > 90) & (a[:, :, 0] < 200) & (a[:, :, 1] > 100)
                 & (a[:, :, 2] < 160) & (al > 200)).sum()
        out[name] = {"stroke_blue_px": int(blue), "fill_yellow_px": int(yellow),
                     "blended_edge_px": int(blend)}
    out["fill_px_delta_pct"] = round(
        100.0 * (out["rust"]["fill_yellow_px"] - out["js"]["fill_yellow_px"])
        / max(1, out["js"]["fill_yellow_px"]), 1)
    out["stroke_px_delta_pct"] = round(
        100.0 * (out["rust"]["stroke_blue_px"] - out["js"]["stroke_blue_px"])
        / max(1, out["js"]["stroke_blue_px"]), 1)
    return out


REGIONS = {
    "frame": (0, 1280, 0, 720),
    "hook": (20, 200, 0, 720),
    "hook.line1": (20, 115, 0, 720),
    "hook.line2": (115, 200, 0, 720),
    "caption": (1140, 1240, 0, 720),
    "caption.text_only": (1170, 1215, 80, 640),
    "tag": (1235, 1280, 500, 720),
}

def main():
    global FACE
    t = "2.244"
    if "--face" in sys.argv:
        FACE = sys.argv[sys.argv.index("--face") + 1]
    if "--t" in sys.argv:
        t = sys.argv[sys.argv.index("--t") + 1]
    dom = f"{HERE}/dom_{t.replace('.', 'p')}.png"
    rust = f"{HERE}/rust_{t.replace('.', 'p')}.png"
    dom_shot(t, dom)
    # baseline: a second Chrome render of the same frame, to show how much the
    # reference itself moves between runs
    dom2 = f"{HERE}/dom_{t.replace('.', 'p')}_b.png"
    dom_shot(t, dom2)
    info = rust_render(t, rust)
    # determinism: a second render must be byte identical
    again = f"{HERE}/rust_{t.replace('.', 'p')}_again.png"
    rust_render(t, again)
    h1 = hashlib.sha256(open(rust, "rb").read()).hexdigest()
    h2 = hashlib.sha256(open(again, "rb").read()).hexdigest()
    os.remove(again)

    report = {
        "scene": "proof-tools/scene.js beat 0 (real scene from the uploaded zip)",
        "hook": HOOK.split("|"), "caption": CAPTION, "tag": TAG,
        "t": float(t),
        "js": "headless Chrome 159, index.html CSS verbatim",
        "face": info["font"],
        "frame": [720, 1280],
        "deterministic": h1 == h2,
        "sha256": h1,
        "blocks": metrics(dom, rust, REGIONS),
        "js_vs_js_baseline": metrics(dom, dom2, REGIONS),
        "line2_yellow_under_blue_stroke": line2_colours(dom, rust),
        "rust_items": info["items"],
        "gate": {"pass": info["gate_pass"], "rules": info["rules"]},
        "atlas": info["atlas"],
    }
    report_name = "parity_report.json" if FACE == "engine" else f"parity_report_{FACE}.json"
    with open(f"{HERE}/{report_name}", "w") as f:
        json.dump(report, f, indent=1)
    print(json.dumps({"face": report["face"], "deterministic": report["deterministic"], "blocks": report["blocks"]}, indent=1))

    # comparison images
    run([sys.executable, f"{HERE}/compare.py", dom, rust, f"{HERE}/cmp_{FACE}_{t.replace('.', 'p')}",
         "hook:0,20,720,200", "caption:0,1140,720,1240", "tag:500,1235,720,1280"])

if __name__ == "__main__":
    main()
