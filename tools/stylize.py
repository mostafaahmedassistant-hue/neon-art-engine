#!/usr/bin/env python3
"""Redraw any picture in the neon style.

  python3 tools/stylize.py in.png out.png --colour blue [--cutout]

--cutout removes the background first (needs: pip install "rembg[cpu]"). Needs Pillow and numpy.
"""
import argparse
import numpy as np
from PIL import Image, ImageFilter

COLOURS = {"blue": (31, 128, 255), "red": (255, 30, 56), "gold": (255, 170, 25), "green": (40, 230, 95),
           "purple": (150, 50, 255), "pink": (255, 40, 160), "teal": (20, 215, 200), "white": (195, 210, 255)}

def colour_of(name):
    if name in COLOURS: return np.array(COLOURS[name], np.float32)
    if name.startswith("#") and len(name) == 7: return np.array([int(name[i:i + 2], 16) for i in (1, 3, 5)], np.float32)
    raise SystemExit(f"colour: one of {', '.join(COLOURS)} or #rrggbb")

def blur(a, r):
    return np.array(Image.fromarray(np.clip(a * 255, 0, 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(r)), np.float32) / 255

def cutout(im):
    if np.array(im)[..., 3].min() <= 250: return im
    try:
        from rembg import remove, new_session
    except ImportError:
        raise SystemExit('give a transparent PNG, or pip install "rembg[cpu]"')
    return remove(im, session=new_session("isnet-general-use")).convert("RGBA")

def stylize(im, colour):
    """RGBA in, RGBA out: dark tinted fill, thin coloured inner lines, bright neon edge."""
    col = colour_of(colour)
    px = np.array(im.convert("RGBA"), np.float32) / 255
    alpha = px[..., 3]
    unit = max(1, round(max(im.size) / 300))
    lum = blur(px[..., :3] @ np.array([.299, .587, .114], np.float32), unit * .5)
    gy, gx = np.gradient(lum)
    edge = np.hypot(gx, gy)
    inside = alpha > .5
    hi = np.percentile(edge[inside], 97) if inside.any() else 1.0
    lines = np.clip((edge - hi * .45) / max(hi * .55, 1e-3), 0, 1)
    solid = Image.fromarray((inside * 255).astype(np.uint8))
    rim = alpha - np.array(solid.filter(ImageFilter.MinFilter(unit * 2 + 1)), np.float32) / 255 * alpha
    near = blur(1 - inside.astype(np.float32), unit * 4) * alpha          # light bleeding in from the edge
    shade = 0.05 + 0.10 * lum + 0.22 * near
    scene = alpha.min() > .98                       # a whole picture has no outline, so light it more
    if scene: shade = 0.07 + 0.45 * lum
    out = col[None, None] * shade[..., None]
    out += (col * (1.0 if scene else .55) - out) * (lines * (1 - rim))[..., None]
    out += (np.minimum(col * 1.1 + 25, 255) - out) * np.clip(rim, 0, 1)[..., None]
    return Image.fromarray(np.dstack([np.clip(out, 0, 255), alpha * 255]).astype(np.uint8), "RGBA")

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("source"); ap.add_argument("out")
    ap.add_argument("--colour", default="blue"); ap.add_argument("--cutout", action="store_true")
    a = ap.parse_args()
    im = Image.open(a.source).convert("RGBA")
    if a.cutout: im = cutout(im)
    stylize(im, a.colour).save(a.out)
    print("wrote", a.out)

if __name__ == "__main__":
    main()
