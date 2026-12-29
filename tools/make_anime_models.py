#!/usr/bin/env python3
"""Restore the ORIGINAL detailed anime/neon models (dark filled silhouette,
glowing rim, inner clothing detail) into engine-new28dec-original, cleaned:
blue background panels removed, dots/small crumbs removed, enclosed holes
filled, faceless, layered trunk + free arms cut from the original pixels
(same bone-capsule logic the engine itself uses), parts re-cut from the
cleaned picture. Source: engine-standing originals. Re-runnable."""
import json, math, os, shutil, sys
import numpy as np
from PIL import Image
from scipy import ndimage

SRC = os.path.expanduser("~/workspace/engine-standing/assets2d/models")
DST = os.path.expanduser("~/workspace/engine-new28dec-original/assets2d/models")
NAMES = """blue-duelist red-duelist duel-king duel-pirate sample-figure
sheet04-01-thin-tall sheet04-02-fat sheet04-03-muscular-tall sheet04-04-child
sheet04-05-slim-woman sheet04-06-curvy-woman sheet04-07-elder-hunched sheet04-08-stocky-muscular
sheet05-01-pregnant sheet05-02-wheelchair sheet05-03-tall-dress sheet05-04-short-fat
sheet05-05-runner sheet05-06-average-man sheet05-07-backpack-girl sheet05-08-muscular
sheet05-09-hunched-belly sheet05-10-toddler sheet06-01-sumo sheet06-02-ballerina
sheet06-03-basketball-tall sheet06-04-grandmother sheet06-05-bodybuilder-woman
sheet06-06-slouch-teen sheet06-07-crutches sheet06-08-robe-woman sheet06-09-dwarf
sheet06-10-big-round-head sheet07-01-boxer sheet07-02-thin-old-cane sheet07-03-fat-tall
sheet07-04-small-girl sheet07-05-swimmer-woman sheet07-06-prosthetic-man
sheet07-07-short-fat-round sheet07-08-broad-hips-woman sheet07-09-lanky-man
sheet07-10-baby-crawling sheet08-01-chef sheet08-02-doctor sheet08-03-farmer
sheet08-04-bride sheet08-05-soldier sheet08-06-monk sheet08-07-clown
sheet08-08-astronaut sheet08-09-witch sheet08-10-king sheet09-01-pirate
sheet09-02-dancer sheet09-03-ball-man sheet09-04-twins sheet09-05-giant
sheet09-06-tiny-woman sheet09-07-suit-man sheet09-08-suit-woman
sheet09-09-walker-elder sheet09-10-skateboard-youth""".split()

def load_body(name, model):
    p = f"{SRC}/{name}/body.png"
    if os.path.exists(p):
        return np.array(Image.open(p).convert("RGBA"))
    # duelists: composite parts in z order
    W, H = model["canvas"]["width"], model["canvas"]["height"]
    canvas = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    for part in sorted(model["parts"], key=lambda q: q["z"]):
        fp = f"{SRC}/{name}/{part['file']}"
        if os.path.exists(fp):
            im = Image.open(fp).convert("RGBA")
            if im.size != (W, H): im = im.resize((W, H))
            canvas.alpha_composite(im)
    return np.array(canvas)

def clean(img, name, model=None):
    img = img.copy()
    img[img[..., 3] < 128] = 0
    img[img[..., 3] >= 128, 3] = 255
    im = img.astype(int)
    a = im[..., 3] > 10
    # 1. blue background panel: strongly blue-dominant, connected to transparency
    panel = a & (im[..., 2] > 65) & (im[..., 2] > im[..., 0] + 45) & \
            (im[..., 2] > im[..., 1] + 35) & (im[..., 0] < 55) & (im[..., 1] < 60)
    # magenta/red floor panel in lower part
    H0 = a.shape[0]
    floor = a & (im[..., 0] > 65) & (im[..., 2] > 45) & (im[..., 1] < 55) & \
            (im[..., 0] > im[..., 1] + 40)
    panel = panel | floor
    if name == 'sheet06-07-crutches': panel[int(H0*0.72):] = False
    # erode first so panel colour leaking through a narrow gap in the rim
    # does not eat the interior; then grow the removed region back in-panel
    core = ndimage.binary_erosion(panel, iterations=3)
    lab, n = ndimage.label(core)
    if n:
        near_transp = ndimage.binary_dilation(~a, iterations=4) & core
        bad = set(np.unique(lab[near_transp])) - {0}
        sizes = ndimage.sum(core, lab, range(1, n + 1))
        seeds = np.isin(lab, [i for i in bad if sizes[i - 1] > 1200])
        remove = ndimage.binary_dilation(seeds, iterations=3) & panel
        a = a & ~remove
    # 2. dots / crumbs: small components far from the main mass
    lab, n = ndimage.label(a)
    if n > 1:
        sizes = ndimage.sum(a, lab, range(1, n + 1))
        keep = sizes >= 2600
        keep[np.argmax(sizes)] = True
        a = keep[lab - 1] & a if False else np.isin(lab, np.where(keep)[0] + 1)
    # sever thin background strips, keep only substantial masses
    opened = ndimage.binary_opening(a, iterations=2)
    lab, n = ndimage.label(opened)
    if n > 1:
        sizes = ndimage.sum(opened, lab, range(1, n + 1))
        keep = sizes >= 1200; keep[np.argmax(sizes)] = True
        grown = ndimage.binary_dilation(np.isin(lab, np.where(keep)[0] + 1), iterations=2)
        a = a & grown
    # 3. fill enclosed holes with flat dark fill (nearest colour streaks)
    filled = ndimage.binary_fill_holes(a)
    holes = filled & ~a
    out = img.copy()
    out[~filled] = 0
    if holes.any():
        darkpx = out[a & (out[..., :3].astype(int).max(2) < 70)]
        fill = np.median(darkpx[:, :3], axis=0) if len(darkpx) else np.array([12, 12, 24])
        out[holes, :3] = fill.astype(np.uint8)
        out[holes, 3] = 255
    # 4. faceless: blank face features inside the head, keep rim/hair edge
    if name in ("sheet08-07-clown", "sample-figure") and model:
        H, W = a.shape
        head = next((p for p in model["parts"] if p["name"] == "head"), None)
        if head and "bbox" in head:
            x0, y0, x1, y1 = head["bbox"]
            yy, xx = np.mgrid[0:H, 0:W]
            box = (xx > (x0 + 0.18 * (x1 - x0)) * W) & (xx < (x1 - 0.18 * (x1 - x0)) * W) & \
                  (yy > (y0 + 0.25 * (y1 - y0)) * H) & (yy < (y1 - 0.05 * (y1 - y0)) * H)
            dist = ndimage.distance_transform_edt(filled)
            darkpx = out[filled & (out[..., :3].astype(int).max(2) < 60)]
            dark = np.median(darkpx[:, :3], axis=0) if len(darkpx) else np.array([10, 10, 20])
            bright = box & filled & (dist > 10) & (out[..., :3].astype(int).max(2) > 42)
            out[bright, :3] = dark.astype(np.uint8)
    if name == "sample-figure":
        H, W = a.shape
        yy, xx = np.mgrid[0:H, 0:W]
        dist = ndimage.distance_transform_edt(filled)
        eyes = filled & (dist > 8) & ((xx - W/2)**2 + (yy - H*0.125)**2 < (W*0.09)**2) & \
               (out[..., :3].astype(int).max(2) > 42)
        out[eyes, :3] = np.array([16, 32, 80], np.uint8)
    return out

def seg_dist(px, py, a, b):
    vx, vy = b[0] - a[0], b[1] - a[1]
    t = np.clip(((px - a[0]) * vx + (py - a[1]) * vy) / max(vx * vx + vy * vy, 1), 0, 1)
    return np.hypot(px - (a[0] + t * vx), py - (a[1] + t * vy))

def layer_arms(img, model, name):
    """trunk + arm_left/right from original pixels, engine bone logic."""
    H, W = img.shape[:2]
    piv = {p["name"]: (p["pivot"][0] * W, p["pivot"][1] * H) for p in model["parts"]}
    trunk = img.copy(); arms = {}
    special = any(k in name for k in ("twins", "wheelchair", "crawling"))
    neck = piv.get("head", (W / 2, H * 0.18))
    shoulders = abs(piv["upper_arm_right"][0] - piv["upper_arm_left"][0]) \
        if "upper_arm_left" in piv and "upper_arm_right" in piv else W * 0.4
    yy, xx = np.mgrid[0:H, 0:W].astype(float)
    erased = np.zeros((H, W), bool)
    for side in ("left", "right"):
        arm = np.zeros_like(img)
        if not special and all(f"{k}_{side}" in piv for k in ("upper_arm", "forearm", "hand")):
            s, e, w = piv[f"upper_arm_{side}"], piv[f"forearm_{side}"], piv[f"hand_{side}"]
            wrist = (e[0] + (w[0] - e[0]) * 1.5, e[1] + (w[1] - e[1]) * 1.5)
            radius = H * 0.030
            near = (seg_dist(xx, yy, s, e) < radius) | (seg_dist(xx, yy, e, wrist) < radius)
            out_sign = 1 if s[0] > neck[0] else -1
            outer = (seg_dist(xx, yy, s, e) < radius * 2.4) & \
                    ((xx - (s[0] + e[0]) / 2) * out_sign > 0) & (yy > s[1] + H * 0.03)
            hand = np.hypot(xx - w[0], yy - w[1]) < H * 0.042
            sel = (near | outer | hand) & (yy > s[1] - H * 0.012) & (img[..., 3] > 10)
            cap = np.hypot(xx - s[0], yy - s[1]) < H * 0.048
            arm[sel] = img[sel]
            cut = sel & ~cap
            erased |= cut & (trunk[..., 3] > 10)
            trunk[cut] = 0
        arms[side] = arm
    # fill trunk hole near core with nearest colour (arm lift opens no wedge)
    core = erased & (np.abs(xx - neck[0]) < shoulders * 0.42)
    if core.any():
        solid = trunk[..., 3] > 10
        _, idx = ndimage.distance_transform_edt(~solid, return_indices=True)
        trunk[core] = trunk[tuple(idx[:, core])]
    return trunk, arms["left"], arms["right"]

def recut_parts(img, model):
    """parts/*.png re-cut from cleaned body by original part alpha, holes filled."""
    parts = {}
    for p in model["parts"]:
        fp = f"{SRC}/{model['name']}/{p['file']}"
        if not os.path.exists(fp): continue
        pm = np.array(Image.open(fp).convert("RGBA"))
        if pm.shape[:2] != img.shape[:2]:
            pm = np.array(Image.fromarray(pm).resize((img.shape[1], img.shape[0])))
        mask = (pm[..., 3] > 10) & (img[..., 3] > 10)
        if mask.sum() < 200:  # part region was panel-removed; keep original part
            part = pm.copy(); part[part[..., 3] < 128] = 0; part[part[..., 3] >= 128, 3] = 255
            parts[p["name"]] = part; continue
        part = np.zeros_like(img); part[mask] = img[mask]
        filled = ndimage.binary_fill_holes(mask)
        holes = filled & ~mask
        if holes.any() and mask.any():
            _, idx = ndimage.distance_transform_edt(~mask, return_indices=True)
            part[holes] = img[tuple(idx[:, holes])]; part[holes, 3] = 255
        parts[p["name"]] = part
    return parts

def build(name):
    model = json.load(open(f"{SRC}/{name}/model.json"))
    body = clean(load_body(name, model), name, model)
    trunk, al, ar = layer_arms(body, model, name)
    parts = recut_parts(body, model)
    dst = f"{DST}/{name}"
    if os.path.isdir(dst): shutil.rmtree(dst)
    os.makedirs(f"{dst}/parts")
    for fn, im in [("body.png", body), ("trunk.png", trunk),
                   ("arm_left.png", al), ("arm_right.png", ar)]:
        Image.fromarray(im).save(f"{dst}/{fn}")
    for pname, im in parts.items():
        Image.fromarray(im).save(f"{dst}/parts/{pname}.png")
    H, W = body.shape[:2]
    model["canvas"] = {"width": W, "height": H}
    model["layered"] = True; model["arms"] = "free"; model["faceless"] = True
    model["face_anchor"] = None
    for p in model["parts"]:
        im = parts.get(p["name"])
        if im is not None:
            ys, xs = np.where(im[..., 3] > 10)
            p["empty"] = len(xs) == 0
            if len(xs):
                p["bbox"] = [round(float(xs.min() / W), 4), round(float(ys.min() / H), 4),
                             round(float(xs.max() / W), 4), round(float(ys.max() / H), 4)]
        p.pop("holes_filled_px", None)
    model.pop("cleaned", None)
    model["notes"] = ("Original detailed anime/neon model restored 2026-12-28: dark filled "
                      "silhouette, glowing rim, inner detail; blue background panel and dots "
                      "removed, holes filled, faceless, layered trunk + free arms cut from "
                      "the original pixels.")
    json.dump(model, open(f"{dst}/model.json", "w"), indent=1)
    return body

if __name__ == "__main__":
    names = sys.argv[1:] or NAMES
    for n in names:
        b = build(n)
        print(n, b.shape[1], "x", b.shape[0], "opaque", int((b[..., 3] > 10).sum()))
    print("done", len(names))
