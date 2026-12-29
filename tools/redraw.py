#!/usr/bin/env python3
"""Redraw the trunk and arms of a neon model so the arms hang clear of the body.
Head and legs are kept from the model's own picture. usage: redraw.py <models dir> <specs.json>"""
import json, math, sys
import numpy as np, cv2
from PIL import Image, ImageDraw

SS, PAD, T = 3, 90, 8          # supersampling, extra canvas on each side, rim width

def mask(size, polys=(), lines=()):
    m = Image.new('L', (size[0] * SS, size[1] * SS), 0); d = ImageDraw.Draw(m)
    for p in polys:
        d.polygon([(x * SS, y * SS) for x, y in p], fill=255)
    for pts, w in lines:
        d.line([(x * SS, y * SS) for x, y in pts], fill=255, width=int(w * SS), joint='curve')
    return np.array(m)

def paint(canvas, m, fill, rim, open_rows=None):
    """a dark shape with a glowing rim just inside its edge"""
    k = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (2 * T * SS + 1, 2 * T * SS + 1))
    whole = m
    if open_rows:               # no rim where the shape runs on into the head or the legs
        top, bottom = open_rows[0] * SS, open_rows[1] * SS
        whole = m.copy(); d = 3 * T * SS
        whole[max(top - d, 0):top] |= m[top:top + 1]
        whole[bottom:bottom + d] |= m[bottom - 1:bottom]
    inner = cv2.erode(whole, k, borderValue=0)
    col = np.where((inner > 127)[..., None], np.array(fill), np.array(rim)).astype(np.uint8)
    a = m[..., None] / 255.0
    canvas[..., :3] = (col * a + canvas[..., :3] * (1 - a)).astype(np.uint8)
    canvas[..., 3] = np.maximum(canvas[..., 3], m)

def capsule(a, b, ra, rb):
    ang = math.atan2(b[1] - a[1], b[0] - a[0])
    pts = []
    for c, r, start in ((a, ra, ang + math.pi / 2), (b, rb, ang - math.pi / 2)):
        pts += [(c[0] + r * math.cos(start + math.pi * i / 16), c[1] + r * math.sin(start + math.pi * i / 16)) for i in range(17)]
    return pts

def arm(s, side, spec):
    """shoulder, elbow, wrist and hand tip of an arm hanging a little away from the body"""
    l1, l2 = spec.get('upper', 175), spec.get('fore', 160)
    a, b = math.radians(spec.get('out', 17)), math.radians(spec.get('out', 17) - 5)
    e = (s[0] + side * l1 * math.sin(a), s[1] + l1 * math.cos(a))
    w = (e[0] + side * l2 * math.sin(b), e[1] + l2 * math.cos(b))
    h = (w[0] + side * 62 * math.sin(b), w[1] + 62 * math.cos(b))
    return s, e, w, h

def stitch(out, line, band, fill, rim):
    """morph the outline across a join, so the drawn trunk runs into the kept head or legs without a step"""
    top, bot = (line - band) * SS, (line + band) * SS
    if top < 1 or bot >= out.shape[0] - 1:
        return
    def signed(row):
        r = (row > 127).astype(np.uint8)[None, :].repeat(3, 0)
        return (cv2.distanceTransform(r, cv2.DIST_L2, 3)[1] - cv2.distanceTransform(1 - r, cv2.DIST_L2, 3)[1])
    a, b = out[top, :, 3], out[bot, :, 3]
    if not (a > 127).any() or not (b > 127).any():
        return
    sa, sb = signed(a), signed(b)
    for y in range(top, bot):
        t = (y - top) / (bot - top)
        sd = (1 - t) * sa + t * sb
        inside, edge = sd > 0, (sd > 0) & (sd <= T * SS)
        old = out[y].copy()
        out[y] = 0
        keep = inside & (old[:, 3] > 127)
        out[y][keep] = old[keep]                     # the original shading stays
        new = inside & ~keep
        out[y][new, :3] = fill.astype(np.uint8)
        out[y][inside, 3] = 255
        out[y][edge, :3] = rim.astype(np.uint8)

def redraw(folder, spec):
    body = np.array(Image.open(folder + '/body.png').convert('RGBA'))
    model = json.load(open(folder + '/model.json'))
    H, W = body.shape[:2]
    opaque = body[body[..., 3] > 220][:, :3].astype(int)
    value = opaque.max(1)
    fill = np.median(opaque[value <= np.percentile(value, 50)], axis=0)
    rim = np.median(opaque[value > np.percentile(value, 93)], axis=0)
    W2 = W + 2 * PAD
    move = lambda pts: [(x + PAD, y) for x, y in pts]
    out = np.zeros((H * SS, W2 * SS, 4), np.uint8)

    trunk = mask((W2, H), [move(spec['trunk'])])
    if spec.get('gap'):
        trunk[mask((W2, H), [move(spec['gap'])]) > 127] = 0
    rows = np.where(trunk.any(1))[0]
    paint(out, trunk, fill, rim, (rows[0] // SS + 1, rows[-1] // SS))
    deep = cv2.erode(trunk, np.ones((2 * T * SS + 1,) * 2, np.uint8))

    # head and legs stay as drawn
    old = np.zeros((H, W2, 4), np.uint8); old[:, PAD:PAD + W] = body
    if spec.get('erase'):      # parts of the old picture that the new arms replace
        old[..., 3][mask((W2, H), [move(p) for p in spec['erase']])[::SS, ::SS] > 127] = 0
    keep = mask((W2, H), [move([(-PAD, 0), (W2, 0), (W2, spec['head']), (-PAD, spec['head'])]),
                          move([(-PAD, spec['legs']), (W2, spec['legs']), (W2, H), (-PAD, H)])]
                + [move(p) for p in spec.get('keep', [])])
    big = cv2.resize(old, (W2 * SS, H * SS), interpolation=cv2.INTER_LANCZOS4)
    sel = keep > 127
    # the rim of the drawn trunk must not cross the neck or the tops of the legs
    cover = sel & (big[..., 3] > 127)
    out[cover] = big[cover]

    lines = [(move(p), 4) for p in spec.get('lines', [])]
    if lines:
        m = np.minimum(mask((W2, H), lines=lines), trunk)
        col = (np.array(rim) * 0.75 + np.array(fill) * 0.25).astype(np.uint8)
        a = m[..., None] / 255.0
        out[..., :3] = (col * a + out[..., :3] * (1 - a)).astype(np.uint8)

    stitch(out, spec['head'], spec.get('neck_band', 12), fill, rim)
    stitch(out, spec['legs'], spec.get('leg_band', 26), fill, rim)
    for pts, width in spec.get('props', []):     # parts of a held prop the old hand was covering
        q = move(pts)
        round_bar = [capsule(a, b, width / 2, width / 2) for a, b in zip(q, q[1:])] if width > 30 else []
        paint(out, mask((W2, H), round_bar, [] if round_bar else [(q, width)]), fill, rim)
    joints = {}
    arm_layers = {}
    Image.fromarray(out.copy()).resize((W2, H), Image.LANCZOS).save(folder + '/trunk.png')
    rs, re, rw = spec.get('widths', (27, 20, 14))
    for side, name, s in ((-1, 'left', spec['shoulders'][0]), (1, 'right', spec['shoulders'][1])):
        s, e, w, h = arm((s[0] + PAD, s[1]), side, spec)
        mid = lambda p, q, t: (p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t)
        u, f = mid(s, e, 0.45), mid(e, w, 0.3)
        palm = (w[0] + (h[0] - w[0]) * 0.5, w[1] + (h[1] - w[1]) * 0.5)
        shapes = [capsule(s, u, rs, rs * 0.92), capsule(u, e, rs * 0.92, re), capsule(e, f, re, re * 1.12),
                  capsule(f, w, re * 1.12, rw), capsule(w, palm, rw, rw * 1.35), capsule(palm, h, rw * 1.35, rw * 0.5),
                  capsule((w[0] - side * rw * 0.5, w[1] + 8), (w[0] - side * (rw + 9), w[1] + 36), rw * 0.55, rw * 0.35)]
        limb = mask((W2, H), shapes)
        limb = np.where(cv2.GaussianBlur(limb, (0, 0), 4 * SS) > 110, 255, 0).astype(np.uint8)
        limb = cv2.GaussianBlur(limb, (3, 3), 0)
        paint(out, limb, fill, rim)
        alone = np.zeros_like(out)              # the same arm by itself, for the engine
        paint(alone, limb, fill, rim)
        arm_layers[name] = alone
        root = np.zeros_like(limb)              # the arm grows out of the shoulder, no ring round it
        cv2.circle(root, (int(s[0] * SS), int(s[1] * SS)), int(rs * 1.6 * SS), 255, -1)
        joint = np.minimum(np.minimum(root, limb), deep) > 127
        out[..., :3][joint] = fill.astype(np.uint8)
        alone[..., :3][joint] = fill.astype(np.uint8)
        if spec.get('sleeve') == 'short':      # where the sleeve ends
            m = mask((W2, H), lines=[([(e[0] - re - 2, e[1] - 42), (e[0] + re + 2, e[1] - 42)], 5)])
            out[..., :3][(np.minimum(m, limb) > 127)] = rim.astype(np.uint8)
            alone[..., :3][(np.minimum(m, limb) > 127)] = rim.astype(np.uint8)
        joints.update({'upper_arm_' + name: s, 'forearm_' + name: e, 'hand_' + name: w})

    Image.fromarray(out).resize((W2, H), Image.LANCZOS).save(folder + '/body.png')
    for name, layer in arm_layers.items():
        Image.fromarray(layer).resize((W2, H), Image.LANCZOS).save(folder + '/arm_' + name + '.png')
    model['layered'] = True
    for part in model['parts']:     # a held prop is already drawn standing in the trunk
        if part['name'] == 'weapon':
            part['empty'] = True
    for part in model['parts']:
        if 'pivot' in part:
            x, y = part['pivot']
            part['pivot'] = [round((x * W + PAD) / W2, 4), y]
        if part['name'] in joints:
            x, y = joints[part['name']]
            part['pivot'] = [round(x / W2, 4), round(y / H, 4)]
    fa = model.get('face_anchor', {})
    for key in ('eye_center', 'mouth_center'):
        if key in fa:
            fa[key][0] = round((fa[key][0] * W + PAD) / W2, 4)
    if 'head_bbox' in fa:
        for i in (0, 2):
            fa['head_bbox'][i] = round((fa['head_bbox'][i] * W + PAD) / W2, 4)
    model['canvas']['width'] = W2
    model.update(arms='free', motion=spec.get('motion', [0.8, 0.8, 0.8, 0.35]), reach=spec.get('reach', [1, 1, 0.7, 0.4]))
    json.dump(model, open(folder + '/model.json', 'w'), indent=1)

if __name__ == '__main__':
    for name, spec in json.load(open(sys.argv[2])).items():
        redraw(sys.argv[1] + '/' + name, spec)
        print('redrawn', name)
