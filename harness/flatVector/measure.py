#!/usr/bin/env python3
"""Measure a plate against its engine reference, with the bounding-box guard first.

    python3 harness/flatVector/measure.py plate.png engine-reference.png

The guard exists because a scale or offset mistake in a plate reads as a huge mean and sends you hunting
an engine bug that is not there. Before any diff, print the box the subject occupies in BOTH pictures
(everything further than 24 levels from the modal ground colour). If the two boxes disagree by more than
a pixel or two, stop: fix the plate, then measure.
"""
import sys
import numpy as np
from PIL import Image


def subject_box(a):
    coarse = a[::4, ::4].reshape(-1, 3)
    cols, counts = np.unique(coarse, axis=0, return_counts=True)
    ground = cols[np.argmax(counts)]
    far = np.abs(a.astype(int) - ground.astype(int)).sum(axis=2) > 24
    ys, xs = np.where(far)
    if len(ys) == 0:
        return (0, 0, 0, 0, tuple(int(v) for v in ground))
    return (int(xs.min()), int(ys.min()), int(xs.max()), int(ys.max()), tuple(int(v) for v in ground))


def ink(a):
    """The share of the frame that is not the ground. A mean is only as good as how much of the frame the
    plate inks: a nearly empty plate scores beautifully because two nearly empty pictures agree."""
    g = np.array(subject_box(a)[4])
    return float((np.abs(a.astype(int) - g).sum(axis=2) > 24).mean())


def main(plate_path, ref_path):
    a = np.asarray(Image.open(plate_path).convert("RGB"))
    b = np.asarray(Image.open(ref_path).convert("RGB"))
    if a.shape != b.shape:
        print(f"SIZE MISMATCH plate {a.shape} reference {b.shape}")
        return 1
    pa, pb = subject_box(a), subject_box(b)
    print(f"plate     subject box x {pa[0]}..{pa[2]}  y {pa[1]}..{pa[3]}  ground #{pa[4][0]:02x}{pa[4][1]:02x}{pa[4][2]:02x}")
    print(f"reference subject box x {pb[0]}..{pb[2]}  y {pb[1]}..{pb[3]}  ground #{pb[4][0]:02x}{pb[4][1]:02x}{pb[4][2]:02x}")
    if sum(abs(pa[i] - pb[i]) for i in range(4)) > 6:
        print("BOX MISMATCH - the two pictures are not the same drawing. Fix the plate before reading the diff.")
        return 2
    d = np.abs(a.astype(int) - b.astype(int))
    print(f"MEAN {d.mean():.4f} of 255   MAX {d.max()}   levels over 2: {(d > 2).mean() * 100:.3f}%"
          f"   ink {ink(a):.3f} vs reference {ink(b):.3f}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1], sys.argv[2]))
