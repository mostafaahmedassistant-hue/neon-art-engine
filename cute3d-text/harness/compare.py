#!/usr/bin/env python3
"""Pixel comparison between the JS DOM overlay screenshot and the Rust render.

Usage: compare.py dom.png rust.png out_prefix [--crop name:x0,y0,x1,y1 ...]

Reports, for the whole frame and for named regions: ink bbox, ink pixel count,
IoU of the ink masks, mean and max |alpha difference|, and the share of ink
pixels whose alpha differs by more than 32/255. Writes a side-by-side PNG and a
diff heatmap.
"""
import sys, json
from PIL import Image, ImageChops

def load(p):
    im = Image.open(p).convert("RGBA")
    return im

def ink_mask(im, thresh=8):
    a = im.getchannel("A")
    return a.point(lambda v: 255 if v > thresh else 0)

def bbox(im, thresh=8):
    return ink_mask(im, thresh).getbbox()

def stats(dom, rust, box=None):
    if box:
        dom = dom.crop(box); rust = rust.crop(box)
    a_d = dom.getchannel("A"); a_r = rust.getchannel("A")
    pd = list(a_d.getdata()); pr = list(a_r.getdata())
    n = len(pd)
    md = [1 if v > 8 else 0 for v in pd]
    mr = [1 if v > 8 else 0 for v in pr]
    ink_d = sum(md); ink_r = sum(mr)
    inter = sum(1 for i in range(n) if md[i] and mr[i])
    union = sum(1 for i in range(n) if md[i] or mr[i])
    diffs = [abs(pd[i] - pr[i]) for i in range(n)]
    over32 = sum(1 for d in diffs if d > 32)
    union_mask = union or 1
    # colour error where both are inked
    both = [i for i in range(n) if md[i] and mr[i]]
    cerr = 0.0
    if both:
        rgbd = dom.convert("RGB").tobytes(); rgbr = rust.convert("RGB").tobytes()
        tot = 0
        for i in both:
            tot += abs(rgbd[i*3]-rgbr[i*3]) + abs(rgbd[i*3+1]-rgbr[i*3+1]) + abs(rgbd[i*3+2]-rgbr[i*3+2])
        cerr = tot / (3 * len(both))
    return {
        "ink_dom": ink_d, "ink_rust": ink_r,
        "iou": round(inter / union_mask, 4),
        "mean_abs_alpha_diff": round(sum(diffs) / n, 2),
        "max_abs_alpha_diff": max(diffs),
        "pct_over32_of_ink_union": round(100.0 * over32 / union_mask, 2),
        "mean_rgb_err_where_both": round(cerr, 2),
    }

def main():
    dom_p, rust_p, prefix = sys.argv[1], sys.argv[2], sys.argv[3]
    regions = {}
    for a in sys.argv[4:]:
        name, rect = a.split(":")
        x0, y0, x1, y1 = [int(v) for v in rect.split(",")]
        regions[name] = (x0, y0, x1, y1)
    dom, rust = load(dom_p), load(rust_p)
    assert dom.size == rust.size, (dom.size, rust.size)
    out = {"size": list(dom.size),
           "bbox_dom": bbox(dom), "bbox_rust": bbox(rust),
           "whole": stats(dom, rust)}
    for name, box in regions.items():
        out[name] = {"box": list(box), "bbox_dom": bbox(dom.crop(box)), "bbox_rust": bbox(rust.crop(box))}
        out[name].update(stats(dom, rust, box))
    print(json.dumps(out, indent=1))

    W, H = dom.size
    bg = Image.new("RGBA", (W, H), (232, 238, 245, 255))
    a = Image.alpha_composite(bg, dom)
    b = Image.alpha_composite(bg, rust)
    side = Image.new("RGB", (W * 2 + 8, H), (255, 255, 255))
    side.paste(a.convert("RGB"), (0, 0)); side.paste(b.convert("RGB"), (W + 8, 0))
    side.save(prefix + "_side.png")

    # diff heatmap: alpha difference, amplified
    d = ImageChops.difference(dom.getchannel("A"), rust.getchannel("A"))
    heat = Image.new("RGB", (W, H), (0, 0, 0))
    px = d.load(); hp = heat.load()
    for y in range(H):
        for x in range(W):
            v = px[x, y]
            if v:
                hp[x, y] = (min(255, v * 3), 0, 0)
    heat.save(prefix + "_diff.png")

    # overlay view: dom in red, rust in green, both -> yellow
    ov = Image.new("RGB", (W, H), (255, 255, 255))
    md = ink_mask(dom).load(); mr = ink_mask(rust).load(); op = ov.load()
    for y in range(H):
        for x in range(W):
            dd = md[x, y] > 0; rr = mr[x, y] > 0
            if dd and rr: op[x, y] = (60, 60, 60)
            elif dd: op[x, y] = (220, 40, 40)
            elif rr: op[x, y] = (40, 150, 40)
    ov.save(prefix + "_overlay.png")

if __name__ == "__main__":
    main()
