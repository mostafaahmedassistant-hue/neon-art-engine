#!/usr/bin/env python3
"""Cut solo-generated characters (one per image, plain white empty background)
into layered neon models. No sheet cutting: each source image holds exactly
one character on an empty background, so alpha comes from flood-filling the
white background from the image edges (interior whites are preserved).
Pivots are estimated from each character's own silhouette bbox, not copied
from another model, so arm/leg bones land on the actual limbs.
Arm layers are capsule cuts around the arm bones (not rectangles), and the
trunk keeps a shoulder cap + nearest-colour fill, so no fragments float.
"""
from PIL import Image, ImageFilter
import numpy as np, os, json, shutil
from scipy import ndimage

root = os.path.expanduser('~/workspace/engine-new28dec-original')
models = os.path.join(root, 'assets2d/models')
raw = os.path.expanduser('~/workspace/neon-solo/raw')
order = """blue-duelist red-duelist sheet04-01-thin-tall sheet04-02-fat sheet04-03-muscular-tall sheet04-04-child sheet04-05-slim-woman sheet04-06-curvy-woman sheet04-07-elder-hunched sheet04-08-stocky-muscular sheet05-01-pregnant sheet05-02-wheelchair sheet05-03-tall-dress sheet05-04-short-fat sheet05-05-runner
sheet05-06-average-man sheet05-07-backpack-girl sheet05-08-muscular sheet05-09-hunched-belly sheet05-10-toddler sheet06-01-sumo sheet06-02-ballerina sheet06-03-basketball-tall sheet06-04-grandmother sheet06-05-bodybuilder-woman sheet06-06-slouch-teen sheet06-07-crutches sheet06-08-robe-woman sheet06-09-dwarf sheet06-10-big-round-head
sheet07-01-boxer sheet07-02-thin-old-cane sheet07-03-fat-tall sheet07-04-small-girl sheet07-05-swimmer-woman sheet07-06-prosthetic-man sheet07-07-short-fat-round sheet07-08-broad-hips-woman sheet07-09-lanky-man sheet07-10-baby-crawling sheet08-01-chef sheet08-02-doctor sheet08-03-farmer sheet08-04-bride sheet08-05-soldier
sheet08-06-monk sheet08-07-clown sheet08-08-astronaut sheet08-09-witch sheet08-10-king sheet09-01-pirate sheet09-02-dancer sheet09-03-ball-man sheet09-04-twins sheet09-05-giant sheet09-06-tiny-woman sheet09-07-suit-man sheet09-08-suit-woman sheet09-09-walker-elder sheet09-10-skateboard-youth""".split()
assert len(order) == 60
missing = [n for n in order if not os.path.exists(os.path.join(raw, n + '.png'))]
assert not missing, f'missing solo images: {missing}'

templates = {n: json.load(open(os.path.join(models, n, 'model.json'))) for n in order}
W, H = 700, 1020

# body-type pivot profiles: fractions of silhouette bbox height
# neck, shoulder_y, shoulder_halfwidth(frac of bbox width), elbow_y, wrist_y, hips_y, knee_y, ankle_y
PROFILES = {
    'default':  (0.16, 0.20, 0.30, 0.38, 0.54, 0.52, 0.74, 0.96),
    'child':    (0.24, 0.28, 0.28, 0.44, 0.58, 0.55, 0.76, 0.96),
    'seated':   (0.18, 0.22, 0.26, 0.40, 0.55, 0.55, 0.72, 0.92),
    'crawl':    (0.30, 0.35, 0.30, 0.55, 0.75, 0.45, 0.70, 0.90),
    'dress':    (0.15, 0.19, 0.26, 0.37, 0.53, 0.50, 0.78, 0.97),
}
def profile(name):
    if any(k in name for k in ('child', 'toddler', 'small-girl', 'dwarf', 'tiny', 'twins')): return PROFILES['child']
    if 'wheelchair' in name: return PROFILES['seated']
    if 'baby' in name: return PROFILES['crawl']
    if any(k in name for k in ('dress', 'bride', 'robe', 'ballerina', 'dancer')): return PROFILES['dress']
    return PROFILES['default']

def alpha_from_white(im):
    a = np.asarray(im).astype(np.int16)
    # near-white, low saturation = background candidate
    mx, mn = a.max(axis=2), a.min(axis=2)
    cand = (mn > 205) & ((mx - mn) < 38)
    # flood from edges through candidates only
    lab, n = ndimage.label(cand)
    edge = set(np.unique(np.concatenate([lab[0], lab[-1], lab[:, 0], lab[:, -1]]))) - {0}
    bg = np.isin(lab, list(edge)) if edge else np.zeros_like(cand)
    fg = ~bg
    # drop specks: keep components >= 0.15% of largest
    lab2, n2 = ndimage.label(fg)
    if n2:
        sizes = ndimage.sum(np.ones_like(lab2), lab2, range(1, n2 + 1))
        keep = np.isin(lab2, [i + 1 for i, s in enumerate(sizes) if s >= max(300, sizes.max() * 0.0015)])
        fg = keep
    # soft alpha: distance-to-white ramp at the boundary, erode 1px to kill fringe
    dist = ndimage.distance_transform_edt(fg)
    alpha = np.clip((dist - 0.5) * 255, 0, 255)
    # interior stays opaque even where clothing is white (flood only ate edges)
    alpha = np.where(dist > 2.5, 255, alpha)
    return fg, alpha.astype(np.uint8)

def seg_dist(yy, xx, a, b):
    ax, ay = a; bx, by = b
    dx, dy = bx - ax, by - ay
    u = np.clip(((xx - ax) * dx + (yy - ay) * dy) / max(dx * dx + dy * dy, 1.0), 0, 1)
    return np.hypot(xx - (ax + dx * u), yy - (ay + dy * u))

shutil.rmtree(models); os.makedirs(models)
for name in order:
    im = Image.open(os.path.join(raw, name + '.png')).convert('RGB')
    fg, alpha = alpha_from_white(im)
    rgba = np.dstack([np.asarray(im), alpha])
    ys, xs = np.where(fg)
    y0, y1, x0, x1 = ys.min(), ys.max(), xs.min(), xs.max()
    pad = 12
    crop = Image.fromarray(rgba[max(0, y0-pad):y1+pad+1, max(0, x0-pad):x1+pad+1], 'RGBA')
    # fit height 940, width <= 640, bottom anchored
    scale = min(940 / crop.height, 640 / crop.width)
    nw, nh = max(1, int(crop.width * scale)), max(1, int(crop.height * scale))
    crop = crop.resize((nw, nh), Image.LANCZOS)
    canvas = Image.new('RGBA', (W, H), (0, 0, 0, 0))
    ox, oy = (W - nw) // 2, H - nh - 30
    canvas.alpha_composite(crop, (ox, oy))
    arr = np.asarray(canvas).copy()
    solid = arr[:, :, 3] > 40
    ys, xs = np.where(solid)
    by0, by1, bx0, bx1 = ys.min(), ys.max(), xs.min(), xs.max()
    bh, bw = by1 - by0, bx1 - bx0
    # centre of mass of upper body for cx (props/swords skew full bbox)
    upper = solid[by0:by0 + int(bh * 0.55)]
    cx = float(np.where(upper)[1].mean())
    neck_f, sh_f, shw_f, el_f, wr_f, hip_f, knee_f, ank_f = profile(name)
    # shoulder half-width from silhouette width at shoulder row, capped
    srow = solid[by0 + int(bh * sh_f)]
    sx = np.where(srow)[0]
    shw = min(bw * shw_f, (sx.max() - sx.min()) / 2 * 0.92) if len(sx) else bw * shw_f
    shw = max(shw, bw * 0.16)
    def P(x, yf): return (x, by0 + bh * yf)
    piv = {
        'head': P(cx, neck_f), 'torso': P(cx, neck_f), 'hips': P(cx, hip_f), 'cloth': P(cx, hip_f),
        'upper_arm_left': P(cx - shw, sh_f), 'upper_arm_right': P(cx + shw, sh_f),
        'forearm_left': P(cx - shw * 1.18, el_f), 'forearm_right': P(cx + shw * 1.18, el_f),
        'hand_left': P(cx - shw * 1.28, wr_f), 'hand_right': P(cx + shw * 1.28, wr_f),
        'thigh_left': P(cx - shw * 0.42, hip_f), 'thigh_right': P(cx + shw * 0.42, hip_f),
        'shin_left': P(cx - shw * 0.48, knee_f), 'shin_right': P(cx + shw * 0.48, knee_f),
        'foot_left': P(cx - shw * 0.52, ank_f), 'foot_right': P(cx + shw * 0.52, ank_f),
        'weapon': P(cx + shw * 1.28, wr_f),
    }
    yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)
    radius = max(26.0, bh * 0.045)
    arm_masks = {}
    for side in ('left', 'right'):
        d = np.minimum(seg_dist(yy, xx, piv[f'upper_arm_{side}'], piv[f'forearm_{side}']),
                       seg_dist(yy, xx, piv[f'forearm_{side}'], piv[f'hand_{side}']))
        # only outer side of shoulder line, below neck: never grab head/torso core
        outer = (xx < cx - shw * 0.55) if side == 'left' else (xx > cx + shw * 0.55)
        arm_masks[side] = solid & (d < radius) & outer & (yy > by0 + bh * (neck_f + 0.01))
    trunk = arr.copy()
    erased = np.zeros((H, W), bool)
    for side in ('left', 'right'):
        cap = np.hypot(xx - piv[f'upper_arm_{side}'][0], yy - piv[f'upper_arm_{side}'][1]) < bh * 0.05
        cut = arm_masks[side] & ~cap
        erased |= cut
        trunk[cut] = 0
    # fill erased trunk wedge with nearest surviving colour (BFS-ish via distance transform indices)
    if erased.any() and (trunk[:, :, 3] > 40).any():
        _, inds = ndimage.distance_transform_edt(erased, return_indices=True)
        near = trunk[inds[0], inds[1]]
        fill_zone = erased & (np.abs(xx - cx) < shw * 0.72) & (yy > by0 + bh * sh_f) & (yy < by0 + bh * (hip_f + 0.06))
        trunk[fill_zone] = near[fill_zone]
    d = os.path.join(models, name); os.makedirs(os.path.join(d, 'parts'))
    canvas.save(os.path.join(d, 'body.png'))
    Image.fromarray(trunk, 'RGBA').save(os.path.join(d, 'trunk.png'))
    for side in ('left', 'right'):
        arm = np.zeros_like(arr); arm[arm_masks[side]] = arr[arm_masks[side]]
        Image.fromarray(arm, 'RGBA').save(os.path.join(d, f'arm_{side}.png'))
    tpl = templates[name]
    for p in tpl['parts']:
        px, py = piv.get(p['name'], (cx, by0 + bh * 0.5))
        p['pivot'] = [round(px / W, 4), round(py / H, 4)]
        r = bh * 0.16
        bx = [max(0, (px - r) / W), max(0, (py - r) / H), min(1, (px + r) / W), min(1, (py + r) / H)]
        p['bbox'] = [round(v, 4) for v in bx]
        reg = (xx >= bx[0]*W) & (xx <= bx[2]*W) & (yy >= bx[1]*H) & (yy <= bx[3]*H)
        part = np.zeros_like(arr); m = reg & solid; part[m] = arr[m]
        Image.fromarray(part, 'RGBA').save(os.path.join(d, p['file']))
        p['empty'] = bool(m.sum() < 20)
    tpl['notes'] = 'Generated 2026-12-29 solo: one character per image on plain white empty background, flood-cut clean alpha, pivots from own silhouette, capsule arm layers.'
    tpl['faceless'] = True; tpl['layered'] = True; tpl['arms'] = 'free'
    json.dump(tpl, open(os.path.join(d, 'model.json'), 'w'), indent=1)
    print(name, 'solid', int(solid.sum()), 'armL', int(arm_masks['left'].sum()), 'armR', int(arm_masks['right'].sum()))
print('done', len(os.listdir(models)))
