#!/usr/bin/env python3
"""Add a character to the engine from one picture.

  python3 tools/add_model.py hero.png my-hero --body slim [--style red] [--joints joints.json] [--keep-background]

Needs: Pillow, numpy. A picture with a background also needs: pip install "rembg[cpu]"
Writes assets2d/models/<name>/ and <name>-joints.png (the joints drawn on the picture, to check them).
Wrong joints? Open tools/joints.html, click them, save joints.json and run again with --joints.
"""
import argparse, json, os, sys
import numpy as np
from PIL import Image, ImageDraw

BODIES = "slim heavy athletic child elder gentle robe dancer seated crawl twins support".split()
# screen left / right, as fractions of the character's box
TEMPLATE = {"head": (.50, .17), "torso": (.50, .34), "hips": (.50, .52),
            "upper_arm_left": (.28, .21), "forearm_left": (.20, .36), "hand_left": (.17, .49),
            "upper_arm_right": (.72, .21), "forearm_right": (.80, .36), "hand_right": (.83, .49),
            "thigh_left": (.40, .54), "shin_left": (.39, .73), "foot_left": (.38, .93),
            "thigh_right": (.60, .54), "shin_right": (.61, .73), "foot_right": (.62, .93)}

def row_edges(alpha, y):
    xs = np.nonzero(alpha[min(max(int(y), 0), alpha.shape[0] - 1)] > 128)[0]
    return (xs.min(), xs.max()) if len(xs) else None

def guess(alpha):
    h, w = alpha.shape
    cx = np.median(np.nonzero(alpha > 128)[1])
    out = {}
    for name, (fx, fy) in TEMPLATE.items():
        x, y = cx + (fx - .5) * w, fy * h
        e = row_edges(alpha, y)
        if e and ("arm" in name or "hand" in name):
            # arms follow the outline, a little inside it
            inset = h * .022
            want = e[0] + inset if name.endswith("left") else e[1] - inset
            x = want if not name.startswith("upper") else (x + want) / 2
        elif e and ("shin" in name or "foot" in name or "thigh" in name):
            x = min(max(x, e[0] + h * .02), e[1] - h * .02)
        out[name] = [float(x / w), float(y / h)]
    return out

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("picture"); ap.add_argument("name")
    ap.add_argument("--body", default="slim", choices=BODIES)
    ap.add_argument("--joints")
    ap.add_argument("--style", help="redraw in the neon style in this colour")
    ap.add_argument("--keep-background", action="store_true")
    ap.add_argument("--models", default=os.path.join(os.path.dirname(__file__), "..", "assets2d", "models"))
    a = ap.parse_args()
    if a.name != os.path.basename(a.name) or a.name in ("", ".", ".."):
        sys.exit("name must be a plain folder name")
    im = Image.open(a.picture).convert("RGBA")
    src_w, src_h = im.size
    if np.array(im)[..., 3].min() > 250 and not a.keep_background:
        try:
            from rembg import remove, new_session
        except ImportError:
            sys.exit('this picture has a background: give a transparent PNG, or pip install "rembg[cpu]"')
        im = remove(im, session=new_session("isnet-general-use")).convert("RGBA")
    box = im.getchannel("A").point(lambda v: 255 if v > 20 else 0).getbbox()
    if not box: sys.exit("nothing left in the picture")
    im = im.crop(box)
    s = 900 / im.height
    im = im.resize((max(1, round(im.width * s)), 900), Image.LANCZOS)
    al = np.array(im)[..., 3]
    if a.style:
        sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
        from stylize import stylize
        im = stylize(im, a.style)
    if a.joints:
        raw = json.load(open(a.joints))
        # joints.html gives fractions of the whole picture
        J = {k: [(v[0] * src_w - box[0]) / (box[2] - box[0]), (v[1] * src_h - box[1]) / (box[3] - box[1])] for k, v in raw.items()}
        missing = set(TEMPLATE) - set(J)
        if missing: sys.exit(f"joints file lacks: {sorted(missing)}")
    else:
        J = guess(al)
    # canvas: margins, hips in the middle
    pad = 40
    hx = J["hips"][0] * im.width
    half = int(max(hx, im.width - hx)) + pad
    W, H = half * 2, im.height + pad * 2
    ox, oy = int(half - hx), pad
    canvas = Image.new("RGBA", (W, H), (0, 0, 0, 0)); canvas.paste(im, (ox, oy))
    out = os.path.join(a.models, a.name)
    os.makedirs(out, exist_ok=True)
    canvas.save(os.path.join(out, "body.png"), optimize=True)
    parts = [{"name": k, "file": "", "z": 0, "empty": True,
              "pivot": [(v[0] * im.width + ox) / W, (v[1] * im.height + oy) / H]} for k, v in J.items()]
    motion = [0.3, 0.3, 0, 0] if a.body in ("seated", "crawl", "twins", "support") else [0.8, 0.8, 0.45, 0.5]
    json.dump({"name": a.name, "format": "neon-model/1", "canvas": {"width": W, "height": H},
               "body": a.body, "motion": motion, "parts": parts}, open(os.path.join(out, "model.json"), "w"), indent=1)
    show = Image.new("RGBA", canvas.size, (90, 90, 90, 255)); show.alpha_composite(canvas)
    d = ImageDraw.Draw(show)
    for p in parts:
        x, y = p["pivot"][0] * W, p["pivot"][1] * H
        d.ellipse([x - 6, y - 6, x + 6, y + 6], fill=(255, 230, 0, 255))
        d.text((x + 8, y - 6), p["name"], fill=(255, 255, 255, 255))
    show.save(f"{a.name}-joints.png")
    print(f"added {out}\ncheck the joints in {a.name}-joints.png\nuse it: issen do 0 48 {a.name} right 0.5 walk 0.2,0.85 0.8,0.85")

if __name__ == "__main__":
    main()
