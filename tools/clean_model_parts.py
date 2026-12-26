#!/usr/bin/env python3
"""Fix ghost hands: model parts are overlapping horizontal strips, so the hand
pixels exist in upper_arm+forearm+hand. Clip each limb part to a capsule
around its own bone segment (shoulder-elbow, elbow-wrist, wrist-tip) so each
pixel belongs to one segment. Torso/cloth/hips stay complete underneath.
Then render rigid-segment poses (BoneDry-style single-bone bind) as proof,
and emit separate SVG polygons per part for BoneDry."""
import json, math, os
import numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage

BASE = os.path.expanduser('~/workspace/your_files/neon-models/sheet09-01-pirate')
OUT = os.path.expanduser('~/workspace/bonedry-fix')
m = json.load(open(BASE + '/model.json'))
W, H = m['canvas']['width'], m['canvas']['height']
parts = {p['name']: p for p in m['parts']}
imgs = {n: np.array(Image.open(BASE + '/' + p['file'])).copy() for n, p in parts.items()}

def pivot(n):
    x, y = parts[n]['pivot']; return np.array([x * W, y * H])

# joints: shoulder/elbow/wrist from pivots, tip extrapolated past wrist
J = {}
for s in ('left', 'right'):
    J[s] = [pivot(f'upper_arm_{s}'), pivot(f'forearm_{s}'), pivot(f'hand_{s}')]
    J[s].append(J[s][2] + (J[s][2] - J[s][1]) * 0.55)

yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)
def capsule(a, b, r):
    ab = b - a; t = np.clip(((xx - a[0]) * ab[0] + (yy - a[1]) * ab[1]) / (ab @ ab), 0, 1)
    dx = xx - (a[0] + t * ab[0]); dy = yy - (a[1] + t * ab[1])
    return dx * dx + dy * dy <= r * r

clean = {}
seg = [('upper_arm', 0, 1, 115), ('forearm', 1, 2, 100), ('hand', 2, 3, 90),
       ('thigh', None, None, 0), ('shin', None, None, 0), ('foot', None, None, 0)]
def segdist(a, b):
    ab = b - a; t = np.clip(((xx - a[0]) * ab[0] + (yy - a[1]) * ab[1]) / (ab @ ab), 0, 1)
    return (xx - (a[0] + t * ab[0])) ** 2 + (yy - (a[1] + t * ab[1])) ** 2

for s in ('left', 'right'):
    dists = [segdist(J[s][i], J[s][j]) for _, i, j, _ in seg[:3]]
    owner = np.argmin(np.stack(dists), 0)
    for k, (name, i, j, r) in enumerate(seg[:3]):
        n = f'{name}_{s}'; im = imgs[n].copy()
        side = (xx < 330) if s == 'left' else (xx > 560)
        keep = capsule(J[s][i], J[s][j], r) & (owner == k) & side
        im[~keep] = 0; clean[n] = im
# legs: clip by y bands between pivots to stop strip duplication
for s in ('left', 'right'):
    hip = pivot('hips')[1] + 160; knee = pivot(f'shin_{s}')[1]; ankle = pivot(f'foot_{s}')[1]
    for n, y0, y1 in [(f'thigh_{s}', hip - 260, knee + 90), (f'shin_{s}', knee - 60, ankle + 40),
                      (f'foot_{s}', ankle - 60, H)]:
        im = imgs[n].copy(); im[:int(y0)] = 0; im[int(y1):] = 0; clean[n] = im
for n in ('cloth', 'hips', 'torso', 'head', 'weapon'):
    clean[n] = imgs[n].copy()
# erase baked arm/hand pixels from underlayers, nearest-fill from surroundings
arm_mask = np.zeros((H, W), bool)
for s in ('left', 'right'):
    for i, j, r in [(0, 1, 150), (1, 2, 132), (2, 3, 112)]:
        arm_mask |= capsule(J[s][i], J[s][j], r)
for n in ('cloth', 'hips', 'torso'):
    im = clean[n]; hole = arm_mask & (im[:, :, 3] > 20)
    _, inds = ndimage.distance_transform_edt(hole, return_indices=True)
    im[hole] = im[tuple(inds[:, hole])] if False else im[inds[0][hole], inds[1][hole]]
    clean[n] = im

# strip baked background panel (mid blue ~55,88,127) from body parts, keep neon rim
for n, im in clean.items():
    if n == 'weapon': continue
    r, g, b = im[:, :, 0].astype(int), im[:, :, 1].astype(int), im[:, :, 2].astype(int)
    panel = ((b > 85) & (g > 55) & (g < 140) & (b - r > 45) & (r > 38)) | ((b > 68) & (b < 155) & (g < 72) & (r < 42))
    im[panel] = 0
os.makedirs(OUT + '/parts-clean', exist_ok=True)
for n, im in clean.items():
    Image.fromarray(im).save(f'{OUT}/parts-clean/{n}.png')

# overlap audit: hand pixels duplicated across arm parts, before vs after
def overlap(d, s):
    a = [d[f'{k}_{s}'][:, :, 3] > 20 for k in ('upper_arm', 'forearm', 'hand')]
    return int((a[0] & a[1]).sum() + (a[1] & a[2]).sum() + (a[0] & a[2]).sum())
audit = {s: {'before': overlap(imgs, s), 'after': overlap(clean, s)} for s in ('left', 'right')}
print('overlap audit', audit)

# --- rigid pose render: rotate forearm+hand about elbow, upper about shoulder
def rot(im, center, deg):
    return Image.fromarray(im).rotate(deg, resample=Image.BICUBIC, center=tuple(center))

def pose(deg_upper, deg_fore):
    canvas = Image.new('RGBA', (W, H), (8, 16, 34, 255))
    order = ['cloth', 'thigh_left', 'shin_left', 'foot_left', 'thigh_right', 'shin_right',
             'foot_right', 'hips', 'torso', 'upper_arm_right', 'forearm_right', 'hand_right',
             'weapon', 'head']
    for n in order:
        canvas.alpha_composite(Image.fromarray(clean[n]))
    # left arm on top, rigid segments
    sh, el, wr = J['left'][:3]
    canvas.alpha_composite(rot(clean['upper_arm_left'], sh, deg_upper))
    # elbow position after upper rotation
    th = math.radians(-deg_upper)
    el2 = sh + np.array([math.cos(th) * (el[0]-sh[0]) - math.sin(th) * (el[1]-sh[1]),
                         math.sin(th) * (el[0]-sh[0]) + math.cos(th) * (el[1]-sh[1])])
    for n in ('forearm_left', 'hand_left'):
        im = rot(clean[n], el, deg_upper + deg_fore)
        # shift so elbow maps to el2
        shifted = Image.new('RGBA', (W, H), (0, 0, 0, 0))
        shifted.alpha_composite(im, (int(el2[0]-el[0]), int(el2[1]-el[1])))
        canvas.alpha_composite(shifted)
    return canvas

poses = [(0, 0), (6, 32), (12, 64), (-4, -22)]
strip = Image.new('RGBA', (W * 2, H // 2), (8, 16, 34, 255))
for i, (u, f) in enumerate(poses):
    p = pose(u, f).resize((W // 2, H // 2))
    strip.alpha_composite(p, (i * W // 2, 0))
strip.convert('RGB').save(os.path.expanduser('~/workspace/your_files/bonedry-fix/pirate-clean-arm-proof.jpg'), quality=88)

# --- SVG polygons per cleaned part (angular silhouette) for BoneDry
def silhouette(im, cx, cy, scale=0.5):
    a = im[:, :, 3] > 20
    a = ndimage.binary_closing(a, np.ones((9, 9)))
    lab, n = ndimage.label(a)
    if n == 0: return []
    a = lab == (np.argmax(ndimage.sum(a, lab, range(1, n + 1))) + 1)
    ys, xs = np.where(a)
    pts = []
    for k in range(72):
        ang = 2 * math.pi * k / 72; d = np.array([math.cos(ang), math.sin(ang)])
        rel = np.stack([xs - cx, ys - cy], 1).astype(np.float32)
        proj = rel @ d; perp = np.abs(rel @ np.array([-d[1], d[0]]))
        sel = perp < 14
        if sel.any():
            r = proj[sel].max(); pts.append((cx + d[0] * r, cy + d[1] * r))
    return [(x * scale, y * scale) for x, y in pts]

colors = {'torso': '#0a2a4a', 'cloth': '#082038', 'hips': '#0a2a4a', 'head': '#0d3358',
          'upper_arm_left': '#0d3a66', 'forearm_left': '#0d3a66', 'hand_left': '#12507f',
          'upper_arm_right': '#0d3a66', 'forearm_right': '#0d3a66', 'hand_right': '#12507f',
          'thigh_left': '#0a2a4a', 'thigh_right': '#0a2a4a', 'shin_left': '#082038',
          'shin_right': '#082038', 'foot_left': '#06182c', 'foot_right': '#06182c', 'weapon': '#7fb6d9'}
centers = {'torso': pivot('torso') + [0, 260], 'cloth': pivot('cloth') + [0, 200],
           'hips': pivot('hips') + [0, 60], 'head': pivot('head') + [0, -60], 'weapon': pivot('weapon') + [180, 160]}
for s in ('left', 'right'):
    centers[f'upper_arm_{s}'] = (J[s][0] + J[s][1]) / 2
    centers[f'forearm_{s}'] = (J[s][1] + J[s][2]) / 2
    centers[f'hand_{s}'] = (J[s][2] + J[s][3]) / 2
    centers[f'thigh_{s}'] = pivot(f'thigh_{s}') + [0, 200]
    centers[f'shin_{s}'] = pivot(f'shin_{s}') + [0, 120]
    centers[f'foot_{s}'] = pivot(f'foot_{s}') + [0, 30]

svg = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W//2} {H//2}">']
for n in ['cloth', 'thigh_left', 'shin_left', 'foot_left', 'thigh_right', 'shin_right', 'foot_right',
          'hips', 'torso', 'upper_arm_right', 'forearm_right', 'hand_right', 'upper_arm_left',
          'forearm_left', 'hand_left', 'head', 'weapon']:
    pts = silhouette(clean[n], centers[n][0], centers[n][1])
    if len(pts) > 8:
        svg.append(f'<polygon id="{n}" fill="{colors[n]}" stroke="#1e9be0" stroke-width="3" points="'
                   + ' '.join(f'{x:.0f},{y:.0f}' for x, y in pts) + '"/>')
svg.append('</svg>')
open(OUT + '/pirate-parts.svg', 'w').write('\n'.join(svg))
json.dump({'joints': {s: [j.tolist() for j in J[s]] for s in J}, 'audit': audit},
          open(OUT + '/audit.json', 'w'), indent=1)
print('done')
