#!/usr/bin/env python3
"""Clean neon model parts (all 60).

Parts were cut as overlapping horizontal strips, so arm/hand pixels exist in
upper_arm+forearm+hand and baked into torso/cloth/hips -> ghost hands when
moving. Partition every arm pixel to its nearest bone segment inside a
capsule (duplication -> 0), clip legs to y-bands, erase baked arm/hand from
underlayers with nearest-opaque fill, drop disconnected background wedges.

Usage: clean_model_parts.py MODEL_DIR... [--dry-run]
       clean_model_parts.py --all ROOT [--dry-run]
One JSON audit line per model. In-place unless --dry-run.
"""
import json, os, sys
import numpy as np
from PIL import Image
from scipy import ndimage

ARM = [('upper_arm', 0, 1), ('forearm', 1, 2), ('hand', 2, 3)]


def seg_dist2(xx, yy, a, b):
    ab = b - a
    t = np.clip(((xx - a[0]) * ab[0] + (yy - a[1]) * ab[1]) / (float(ab @ ab) or 1.0), 0, 1)
    return (xx - (a[0] + t * ab[0])) ** 2 + (yy - (a[1] + t * ab[1])) ** 2


def overlap(imgs):
    names = [f'{k}_{s}' for s in ('left', 'right') for k, _, _ in ARM]
    masks = [(imgs[n][:, :, 3] > 20) for n in names if n in imgs]
    return sum(int((masks[i] & masks[j]).sum())
               for i in range(len(masks)) for j in range(i + 1, len(masks)))


def drop_wedges(im):
    """Remove alpha islands far from the main component (baked bg wedges);
    keep components >=2% of main or within 24px of it."""
    a = im[:, :, 3] > 20
    if not a.any():
        return im, 0
    lab, n = ndimage.label(a)
    if n <= 1:
        return im, 0
    sizes = ndimage.sum(a, lab, range(1, n + 1))
    main = int(np.argmax(sizes)) + 1
    near = ndimage.binary_dilation(lab == main, iterations=24)
    keep = lab == main
    for i, sz in enumerate(sizes, 1):
        if i != main and sz >= 0.005 * sizes[main - 1] and (sz >= 0.02 * sizes[main - 1] or (near & (lab == i)).any()):
            keep |= lab == i
    removed = int((a & ~keep).sum())
    if removed:
        im = im.copy(); im[a & ~keep] = 0
    return im, removed


def radius(k, length, s):
    return max(0.48 * length, 60 * s) if k == 'hand' else max(0.30 * length, 65 * s)


def clean_model(base, dry=False):
    m = json.load(open(os.path.join(base, 'model.json')))
    W, H = m['canvas']['width'], m['canvas']['height']
    s = H / 2040.0
    parts = {p['name']: p for p in m['parts']}
    imgs = {n: np.array(Image.open(os.path.join(base, p['file'])).convert('RGBA')).copy()
            for n, p in parts.items()}
    before = overlap(imgs)
    yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)

    def pivot(n):
        x, y = parts[n]['pivot']
        return np.array([x * W, y * H], dtype=np.float64)

    J = {}
    for side in ('left', 'right'):
        sh, el = pivot(f'upper_arm_{side}'), pivot(f'forearm_{side}')
        wr = el + (el - sh) * 0.85 if parts[f'hand_{side}'].get('empty') else pivot(f'hand_{side}')
        J[side] = [sh, el, wr, wr + (wr - el) * 0.55]

    segs, dists = [], []
    for side in ('left', 'right'):
        for k, i, j in ARM:
            a, b = J[side][i], J[side][j]
            segs.append((f'{k}_{side}', radius(k, float(np.linalg.norm(b - a)), s)))
            dists.append(seg_dist2(xx, yy, a, b))
    owner = np.argmin(np.stack(dists), 0)
    clean = {}
    for idx, (name, r) in enumerate(segs):
        im = imgs[name].copy()
        im[~((owner == idx) & (dists[idx] <= r * r))] = 0
        clean[name] = im
    for side in ('left', 'right'):
        hip = pivot('hips')[1] + 160 * s
        knee, ankle = pivot(f'shin_{side}')[1], pivot(f'foot_{side}')[1]
        for name, y0, y1 in [(f'thigh_{side}', hip - 260 * s, knee + 90 * s),
                             (f'shin_{side}', knee - 60 * s, ankle + 40 * s),
                             (f'foot_{side}', ankle - 60 * s, H)]:
            im = imgs[name].copy()
            im[:max(int(y0), 0)] = 0; im[int(y1):] = 0
            clean[name] = im
    for n in imgs:
        clean.setdefault(n, imgs[n].copy())

    # baked = underlayer pixel duplicated (near-identical colour) in an arm part
    arm_mask = np.zeros((H, W), bool)
    arm_rgb = np.zeros((H, W, 3), np.int16)
    for side in ('left', 'right'):
        for k, i, j in ARM:
            a = imgs[f'{k}_{side}']
            sel = a[:, :, 3] > 20
            arm_mask |= sel
            arm_rgb[sel] = a[sel, :3]
    baked = 0
    for n in ('cloth', 'hips', 'torso'):
        if n not in clean:
            continue
        im = clean[n]
        close = np.abs(im[:, :, :3].astype(np.int16) - arm_rgb).max(2) <= 24
        hole = arm_mask & close & (im[:, :, 3] > 20)
        src = (im[:, :, 3] > 20) & ~hole
        if hole.any() and src.any():
            _, inds = ndimage.distance_transform_edt(~src, return_indices=True)
            im[hole] = im[inds[0][hole], inds[1][hole]]
            baked += int(hole.sum())
        clean[n] = im
    comp = np.zeros((H, W, 4), np.uint8)
    for p in sorted(m['parts'], key=lambda p: p['z']):
        im = clean[p['name']].astype(np.float32)
        al = im[:, :, 3:4] / 255.0
        comp = (im * al + comp * (1 - al)).astype(np.uint8)
    rgb = comp[:, :, :3].astype(int); mx, mn = rgb.max(2), rgb.min(2)
    rim = (comp[:, :, 3] > 20) & (mx > 100) & ((mx - mn) > 40)
    barrier = ndimage.binary_dilation(rim, iterations=max(int(24 * s), 6))
    lab, _ = ndimage.label(~barrier)
    border = set(np.unique(np.concatenate([lab[0], lab[-1], lab[:, 0], lab[:, -1]]))) - {0}
    outside = np.isin(lab, list(border))
    # guard: if flood leaked into the body (crawl/odd poses), skip bg removal
    opaque = comp[:, :, 3] > 20
    if opaque.any() and (outside & opaque).sum() > 0.68 * opaque.sum():
        outside = np.zeros_like(outside)
    wedges = 0
    for n in list(clean):
        if n != 'weapon':
            gone = outside & (clean[n][:, :, 3] > 20)
            wedges += int(gone.sum()); clean[n][gone] = 0
        if n != 'weapon':
            clean[n], removed = drop_wedges(clean[n]); wedges += removed

    after = overlap(clean)
    retained = {n: round(float((clean[n][:, :, 3] > 20).sum()) /
                          max(float((imgs[n][:, :, 3] > 20).sum()), 1), 3) for n in clean}
    audit = {'model': m['name'], 'overlap_before': before, 'overlap_after': after,
             'baked_erased_px': baked, 'wedge_removed_px': wedges,
             'min_part_retained': min(retained.values()),
             'worst_parts': sorted(retained.items(), key=lambda kv: kv[1])[:3]}
    if not dry:
        for n, im in clean.items():
            Image.fromarray(im).save(os.path.join(base, parts[n]['file']))
        m['cleaned'] = {'overlap_after': after, 'baked_erased_px': baked,
                        'wedge_removed_px': wedges}
        json.dump(m, open(os.path.join(base, 'model.json'), 'w'), indent=1)
    return audit


if __name__ == '__main__':
    dry = '--dry-run' in sys.argv
    args = [a for a in sys.argv[1:] if a != '--dry-run']
    if args and args[0] == '--all':
        root = os.path.expanduser(args[1])
        dirs = sorted(os.path.join(root, d) for d in os.listdir(root)
                      if os.path.exists(os.path.join(root, d, 'model.json')))
    else:
        dirs = [os.path.expanduser(a) for a in args]
    for d in dirs:
        print(json.dumps(clean_model(d, dry)), flush=True)
