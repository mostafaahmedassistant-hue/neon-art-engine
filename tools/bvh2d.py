#!/usr/bin/env python3
"""Turn motion-capture files (BVH) into the engine's 2D joint-angle clips.
  python3 tools/bvh2d.py <folder with .bvh> <out folder>
Data used: CMU Graphics Lab Motion Capture Database (mocap.cs.cmu.edu), free for any use."""
import json, os, sys
import numpy as np

def parse(path):
    tok = open(path).read().split()
    names, parent, offset, chans = [], [], [], []
    stack, i, cur = [], 0, -1
    while tok[i] != "MOTION":
        t = tok[i]
        if t in ("ROOT", "JOINT", "End"):
            names.append(tok[i + 1] if t != "End" else "end"); parent.append(stack[-1] if stack else -1)
            offset.append(None); chans.append([]); cur = len(names) - 1; i += 2
        elif t == "{": stack.append(cur); i += 1
        elif t == "}": stack.pop(); i += 1
        elif t == "OFFSET": offset[cur] = np.array(tok[i + 1:i + 4], float); i += 4
        elif t == "CHANNELS":
            n = int(tok[i + 1]); chans[cur] = tok[i + 2:i + 2 + n]; i += 2 + n
        else: i += 1
    n = int(tok[i + 2]); dt = float(tok[i + 5])
    data = np.array(tok[i + 6:], float).reshape(n, -1)
    return names, parent, offset, chans, data, dt

def positions(names, parent, offset, chans, data):
    out = np.zeros((len(data), len(names), 3))
    for f, row in enumerate(data):
        k, R, P = 0, [None] * len(names), out[f]
        for j in range(len(names)):
            M, t = np.eye(3), offset[j].copy()
            for c in chans[j]:
                v = row[k]; k += 1
                if c.endswith("position"): t["XYZ".index(c[0])] = v
                else:
                    a = np.radians(v); s, co = np.sin(a), np.cos(a)
                    M = M @ np.array({"X": [[1, 0, 0], [0, co, -s], [0, s, co]],
                                      "Y": [[co, 0, s], [0, 1, 0], [-s, 0, co]],
                                      "Z": [[co, -s, 0], [s, co, 0], [0, 0, 1]]}[c[0]])
            p = parent[j]
            if p < 0: P[j], R[j] = t, M
            else: P[j], R[j] = P[p] + R[p] @ t, R[p] @ M
    return out

def wrap(a): return (a + 180) % 360 - 180

def angles(P, ix, view):
    """view: 'front' is a three-quarter view (mostly facing us, stepping to screen right); 'side' is a profile."""
    J = lambda n: P[:, ix[n]]
    lat = J("LeftUpLeg") - J("RightUpLeg"); lat[:, 1] = 0
    lat = lat.mean(0) if True else lat
    lat /= np.linalg.norm(lat)
    up = np.array([0.0, 1, 0]); fwd = np.cross(lat, up)          # the actor's left x up = forward
    az = np.radians(35 if view == "front" else 90)
    # screen right: the actor's left side when facing us, turning into "forward" in profile
    right = lat * np.cos(az) + fwd * np.sin(az)
    right /= np.linalg.norm(right)
    xy = lambda a, b: ((J(b) - J(a)) @ right, (J(b) - J(a)) @ up)
    def down(a, b):
        x, y = xy(a, b); return np.degrees(np.arctan2(x, -y))
    def upr(a, b):
        x, y = xy(a, b); return np.degrees(np.arctan2(x, y))
    screen_right, screen_left = ("Left", "Right")
    j = np.zeros((len(P), 11))
    lean = upr("Hips", "Neck1")
    j[:, 0] = lean
    j[:, 1] = wrap(upr("Neck1", "Head") - lean); j[:, 1] -= np.median(j[:, 1])
    for side, a, b, c, rest in [(screen_left, 2, 3, "back", -8), (screen_right, 4, 5, "front", 8)]:
        u = down(side + "Arm", side + "ForeArm"); f = down(side + "ForeArm", side + "Hand")
        j[:, a] = wrap(u - rest - lean); j[:, b] = wrap(f - u)
    for side, a, b, rest in [(screen_left, 6, 7, -3), (screen_right, 8, 9, 3)]:
        t = down(side + "UpLeg", side + "Leg"); s = down(side + "Leg", side + "Foot")
        j[:, a] = wrap(t - rest); j[:, b] = -wrap(s - t)
    return j

def cycle(j, lo, hi):
    """the best repeating stretch of between lo and hi frames"""
    best = None
    for p in range(lo, hi + 1):
        for s in range(0, len(j) - p - 1):
            d = np.abs(wrap(j[s] - j[s + p])).mean() + np.abs(wrap((j[s + 1] - j[s]) - (j[s + p + 1] - j[s + p]))).mean()
            if best is None or d < best[0]: best = (d, s, p)
    return best[1], best[2]

CLIPS = {  # name: (file, from second, to second, cycle length range in frames at 24 fps or None)
    "walk": ("02_01", 0, 99, (20, 34)), "run": ("09_01", 0, 99, (14, 22)),
    "jump": ("16_01", 0.4, 3.6, None), "wave": ("143_25", 1.0, 5.0, None),
    "attack": ("02_05", 1.0, 5.0, None), "dance": ("05_02", 4.5, 10.5, None)}

def main(src, out):
    os.makedirs(out, exist_ok=True)
    for name, (f, a, b, loop) in CLIPS.items():
        names, parent, offset, chans, data, dt = parse(f"{src}/{f}.bvh")
        data = data[1:]                                      # the first frame is a T pose
        step = int(round(1 / 24 / dt))
        data = data[int(a / dt):int(min(b / dt, len(data))):step]
        P = positions(names, parent, offset, chans, data)
        ix = {n: i for i, n in enumerate(names)}
        tall = np.median(P[:, ix["Head"], 1] - np.minimum(P[:, ix["LeftFoot"], 1], P[:, ix["RightFoot"], 1]))
        hips = P[:, ix["Hips"], 1]
        lift = (hips - np.median(hips)) / tall
        clip = {}
        for view in ("front", "side"):
            j = angles(P, ix, view)
            k = np.array([0.25, 0.5, 0.25])
            j = np.stack([np.convolve(np.pad(np.unwrap(c, period=360), 1, "edge"), k, "valid") for c in j.T], 1)
            # limbs that point at the camera have no true angle in 2D: keep them in a drawable range
            j = (j + 180) % 360 - 180
            j = np.clip(j, -np.array([25, 25, 150, 110, 150, 110, 45, 90, 45, 90, 0]), np.array([25, 25, 150, 110, 150, 110, 45, 90, 45, 90, 0]))
            j = np.stack([np.convolve(np.pad(c, 1, "edge"), k, "valid") for c in j.T], 1)
            rows = np.concatenate([j, lift[:, None]], 1)
            if view == "front":
                if loop: s, n = cycle(j, *loop)
                else: s, n = 0, len(rows)
            r = rows[s:s + n].copy()
            # blend the end into the start so it repeats without a jump
            m = 3 if loop else 8
            for i in range(m):
                w = (i + 1) / (m + 1)
                r[n - m + i] = r[n - m + i] * (1 - w) + r[0] * w
            clip[view] = np.round(r, 2).tolist()
        json.dump(clip, open(f"{out}/{name}.json", "w"), separators=(",", ":"))
        a_ = np.array(clip["front"])
        print(name, "frames", len(a_), "max |angle|", np.abs(a_[:, :11]).max(0).astype(int).tolist(), "lift", round(float(a_[:, 11].max()), 3))

if __name__ == "__main__":
    main(*sys.argv[1:3])
