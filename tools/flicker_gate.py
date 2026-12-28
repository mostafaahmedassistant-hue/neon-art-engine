#!/usr/bin/env python3
"""Flicker gate: color/edge flicker must never ship again (Bounceville v1).

Root cause it encodes: second half rendered with degraded capture settings
(pixelRatio 0.62 + JPEG 82 + shadow 256 + lanczos upscale) over continuous
micro camera jitter (sin in angle/height, oscillating dutch) -> edges crawled
and colors shimmered between frames.

Two layers, both fail-stop (exit 1):
 1. Source/config scan (--source FILE... and CAPTURE_* env): rejects
    camera jitter/handheld sin terms, pixelRatio < 1, JPEG quality < 90,
    shadow map < 1024, antialias off.
 2. Frame-diff oscillation (--frames DIR|IMG...): pixels whose brightness
    flips sign repeatedly frame-to-frame (shimmer), as opposed to monotonic
    motion. Fails when oscillating-pixel fraction exceeds threshold.

Usage: flicker_gate.py [--source scene.js capture.mjs] [--frames frames/]
Prints one line: FLICKER GATE PASS|FAIL + reasons. Fix = remove camera
jitter, pixelRatio>=1, JPEG>=90, shadow>=1024, antialias on, re-render.
"""
import argparse, os, re, sys
from pathlib import Path

MIN_PIXEL_RATIO, MIN_JPEG, MIN_SHADOW = 1.0, 90, 1024
MAX_OSCILLATING_FRAC = 0.002  # 0.2% of pixels flipping >=3 times

CAM_JITTER = [
    re.compile(r"(?i)(camera|cam)\b[^;\n]{0,80}(jitter|handheld|micro[-_ ]?shake)"),
    re.compile(r"(?i)(jitter|handheld|micro[-_ ]?shake)[^;\n]{0,80}(camera|cam)\b"),
    re.compile(r"(?i)camera\.(position|rotation)[^;\n]{0,60}\b(sin|cos)\s*\(\s*(t|time)\b"),
    re.compile(r"(?i)\bdutch\b[^;\n]{0,60}\b(sin|cos)\s*\(\s*(t|time)\b"),
]
NUM = r"([0-9]*\.?[0-9]+)"
SOURCE_RULES = [
    (re.compile(r"(?i)(?:setPixelRatio|pixelRatio)\s*[=:(]\s*" + NUM),
     lambda v: v < MIN_PIXEL_RATIO, f"pixelRatio < {MIN_PIXEL_RATIO}"),
    (re.compile(r"(?i)(?:jpeg[_ ]?quality|quality)\s*[=:]\s*" + NUM),
     lambda v: 1 < v < MIN_JPEG, f"JPEG quality < {MIN_JPEG}"),
    (re.compile(r"(?i)(?:shadowSize|shadow\.mapSize(?:\.set)?)\s*[=:(,]\s*" + NUM),
     lambda v: v < MIN_SHADOW, f"shadow map < {MIN_SHADOW}"),
    (re.compile(r"(?i)antialias\s*[=:]\s*false"),
     lambda v: True, "antialias off"),
]
ENV_RULES = [("CAPTURE_PIXEL_RATIO", float, lambda v: v < MIN_PIXEL_RATIO),
             ("CAPTURE_JPEG_QUALITY", float, lambda v: v < MIN_JPEG),
             ("CAPTURE_SHADOW", float, lambda v: v < MIN_SHADOW),
             ("CAPTURE_ANTIALIAS", str, lambda v: v == "0")]

def scan_source(text, name):
    bad = []
    for rx in CAM_JITTER:
        if rx.search(text):
            bad.append(f"{name}: camera jitter/handheld term (remove it; eased moves only)")
            break
    for rx, is_bad, label in SOURCE_RULES:
        for m in rx.finditer(text):
            try: v = float(m.group(1)) if m.groups() else 0
            except ValueError: continue
            if is_bad(v):
                bad.append(f"{name}: {label} (found {m.group(0).strip()[:60]})")
    return bad

def scan_env(env):
    bad = []
    for key, conv, is_bad in ENV_RULES:
        if key in env:
            try:
                if is_bad(conv(env[key])):
                    bad.append(f"env {key}={env[key]} below flicker floor")
            except ValueError:
                bad.append(f"env {key}={env[key]} unparseable")
    return bad

def oscillating_fraction(paths, step=1):
    """Fraction of pixels flipping brightness direction >=3 times."""
    import numpy as np
    from PIL import Image
    frames = []
    for p in paths[::step][:120]:
        frames.append(np.asarray(Image.open(p).convert("L").resize((270, 480)), float))
    if len(frames) < 6:
        return None
    diffs = np.diff(np.stack(frames), axis=0)
    strong = np.abs(diffs) > 12
    signs = np.sign(diffs) * strong
    flips = ((signs[1:] * signs[:-1]) < 0).sum(axis=0)
    return float((flips >= 3).mean())

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--source", nargs="*", default=[])
    ap.add_argument("--frames", nargs="*", default=[])
    a = ap.parse_args()
    bad = scan_env(os.environ)
    for s in a.source:
        bad += scan_source(Path(s).read_text(errors="ignore"), s)
    paths = []
    for f in a.frames:
        p = Path(f)
        paths += sorted(str(x) for x in p.iterdir()
                        if x.suffix.lower() in (".png", ".jpg", ".jpeg")) if p.is_dir() else [f]
    if paths:
        frac = oscillating_fraction(paths)
        if frac is None:
            bad.append("frames: need >=6 frames for flicker measurement")
        elif frac > MAX_OSCILLATING_FRAC:
            bad.append(f"frames: {frac:.4%} pixels oscillate (max {MAX_OSCILLATING_FRAC:.2%}) "
                       "- shimmer; remove camera jitter / raise capture quality, re-render")
    if not a.source and not paths and not bad:
        bad.append("nothing checked: pass --source and/or --frames")
    print("FLICKER GATE", "FAIL: " + "; ".join(bad) if bad else "PASS")
    return 1 if bad else 0

if __name__ == "__main__":
    sys.exit(main())
