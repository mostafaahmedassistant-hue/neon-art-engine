#!/usr/bin/env python3
"""Textures-scene parity: mean abs diff /255 between the engine frame and the port frame.

Usage: python3 measure.py REF.png MINE.png
Regions are boxes in the 720x1280 frame, chosen from the geometry both frames share:
  sky    y    0..133   above the sign's cream field
  sign   y  134..375   the 2.4x0.8 sign plane, cream field plus ink
  stone  y  376..985   the 2.6x2.6 stone wall
  floor  y  986..1280  the wood floor, minus the caption pill and the tag text
  pill   the white caption pill (empty caption: the engine's 28 px pill)
  tag    "EverydayStory" bottom right
"""
import sys
import numpy as np
from PIL import Image

ref = np.asarray(Image.open(sys.argv[1]).convert('RGB')).astype(np.int16)
mine = np.asarray(Image.open(sys.argv[2]).convert('RGB')).astype(np.int16)
assert ref.shape == mine.shape, (ref.shape, mine.shape)
d = np.abs(ref - mine)

def box(y0, y1, x0=0, x1=720):
    return (slice(y0, y1), slice(x0, x1))

def stat(name, sl):
    m = d[sl].mean()
    n = d[sl].size // 3
    print(f"{name:<6} {m:6.3f}  ({n} px)")

# pill: brightest wide band in the bottom third
lum = ref.mean(axis=2)
bright = lum > 200
rows = [y for y in range(1100, 1280) if bright[y].mean() > 0.5]
py0, py1 = min(rows), max(rows)
cols = [x for x in range(720) if bright[py0:py1 + 1, x].mean() > 0.5]
px0, px1 = min(cols), max(cols)
# tag: the "EverydayStory" text, bottom right, under the pill
ty0, ty1, tx0, tx1 = py1 + 1, 1280, 520, 720

print(f"frames {sys.argv[1]} vs {sys.argv[2]}  {ref.shape[1]}x{ref.shape[0]}")
print(f"pill box y{py0}..{py1} x{px0}..{px1}")
print(f"FULL   {d.mean():6.3f}")
stat('sky', box(0, 134))
stat('sign', box(134, 376))
stat('stone', box(376, 986))
floor = np.zeros(ref.shape[:2], bool)
floor[986:1280, :] = True
floor[py0:py1 + 1, px0:px1 + 1] = False
floor[ty0:ty1, tx0:tx1] = False
print(f"floor  {d[floor].mean():6.3f}  ({floor.sum()} px)")
stat('pill', box(py0, py1 + 1, px0, px1 + 1))
stat('tag', box(ty0, ty1, tx0, tx1))
