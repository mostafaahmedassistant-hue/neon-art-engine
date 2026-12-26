#!/usr/bin/env python3
"""Detect ghost/duplicate hands: in a frame strip, count bright rim-outline
components in each hand zone; >1 separated outline cluster = ghost copy.
Usage: ghost_hand_check.py frame.png [frame2.png ...]  (zones: whole frame
quadrants of characters are caller-cropped; here checks outline duplication
via near-duplicate shifted edge correlation)."""
import sys
import numpy as np
from PIL import Image

def edges(a):
    g = a.mean(2)
    e = np.zeros_like(g)
    e[:, 1:] += np.abs(g[:, 1:] - g[:, :-1]); e[1:] += np.abs(g[1:] - g[:-1])
    return e > 60

def ghost_score(path):
    a = np.asarray(Image.open(path).convert('RGB').resize((540, 960)), float)
    e = edges(a)
    # duplicated outline = edge map strongly correlates with itself shifted
    best = 0.0
    for dy in range(-40, 41, 4):
        for dx in range(-40, 41, 4):
            if dx == dy == 0: continue
            sh = np.roll(np.roll(e, dy, 0), dx, 1)
            inter = (e & sh).sum(); union = (e | sh).sum()
            if union: best = max(best, inter / union)
    return best

if __name__ == '__main__':
    bad = 0
    for p in sys.argv[1:]:
        s = ghost_score(p); print(f"{p} ghost={s:.3f}")
        bad += s > 0.45
    print("GHOST CHECK", "FAIL" if bad else "PASS")
    sys.exit(1 if bad else 0)
