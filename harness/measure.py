#!/usr/bin/env python3
"""Measure a kit plate against its engine reference.

    python3 harness/measure.py harness/<kit>/engine-reference.png <mine.png>

Prints the mean absolute difference per channel over 0..255 (the number the port is judged by),
the max, and how much of the frame is more than 2/255 off. No dependencies beyond PIL.
"""
import sys
from PIL import Image, ImageChops


def block_mean(a, b, k):
    """mean abs diff after each image is block-averaged on its own.

    The order matters: averaging the DIFFERENCE over blocks returns the global mean exactly, which
    looks like "no grain" and is an arithmetic identity. Averaging each image first is what lets
    decorrelated grain cancel.
    """
    from PIL import ImageStat
    w, h = a.size
    w2, h2 = (w // k) * k, (h // k) * k
    aa = a.crop((0, 0, w2, h2)).resize((w2 // k, h2 // k), 1)
    bb = b.crop((0, 0, w2, h2)).resize((w2 // k, h2 // k), 1)
    d = ImageChops.difference(aa, bb)
    m = ImageStat.Stat(d).mean
    return sum(m) / 3, max(max(p) for p in d.getdata())


def coverage(im):
    """the fraction of pixels that are not the frame's most common colour: how much the plate inks"""
    px = im.load()
    w, h = im.size
    from collections import Counter
    counts = Counter(px[x, y] for y in range(0, h, 4) for x in range(0, w, 4))
    bg = counts.most_common(1)[0][0]
    n = sum(1 for y in range(0, h, 2) for x in range(0, w, 2) if px[x, y] != bg)
    return n / (len(range(0, h, 2)) * len(range(0, w, 2)))


def bbox(im):
    """min/max x and y of every pixel that differs from the image's most common colour"""
    px = im.load()
    w, h = im.size
    from collections import Counter
    counts = Counter(px[x, y] for y in range(0, h, 4) for x in range(0, w, 4))
    bg = counts.most_common(1)[0][0]
    xs, ys = [], []
    for y in range(h):
        for x in range(w):
            if px[x, y] != bg:
                xs.append(x)
                ys.append(y)
    if not xs:
        return None
    return (min(xs), min(ys), max(xs), max(ys))


def record(ref_path, plate_path, ref, plate, lines):
    """Write last-compare.txt next to the reference: the number and the tree it came from.

    A number that is not in a file is not a number. Record the comparison as it was taken, with the
    engine version and the tree, before anything changes, so a later tree cannot orphan it.
    """
    import os, datetime
    d = os.path.dirname(os.path.abspath(ref_path))
    with open(os.path.join(d, "last-compare.txt"), "w") as f:
        f.write(f"kit reference: {os.path.basename(ref_path)}  {ref.size[0]}x{ref.size[1]}\n")
        f.write(f"plate        : {plate_path}  {plate.size[0]}x{plate.size[1]}\n")
        f.write(f"taken        : {datetime.datetime.now().isoformat(timespec='seconds')}\n")
        f.write("reference    : rendered from the engine's own 0.18.0 TypeScript "
                "(art-engine-anidoodle-0.18.0-sfx-bed-source-2026-12-21.zip), plate.ts in this folder\n")
        f.write(f"tree         : {os.path.basename(os.path.dirname(os.path.dirname(d)))} "
                f"at {os.path.dirname(os.path.dirname(os.path.dirname(d)))}\n")
        f.write("\n")
        for ln in lines:
            f.write(ln + "\n")


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__.strip().splitlines()[2].strip())
        return 2
    a = Image.open(sys.argv[1]).convert("RGB")
    b = Image.open(sys.argv[2]).convert("RGB")
    if a.size != b.size:
        print(f"size mismatch: {a.size} vs {b.size}")
        return 1
    d = ImageChops.difference(a, b)
    px = list(d.getdata())
    n = len(px) * 3
    total = sum(p[0] + p[1] + p[2] for p in px)
    mx = max(max(p) for p in px)
    over2 = sum(1 for p in px if max(p) > 2) / len(px)
    b4 = block_mean(a, b, 4)
    b8 = block_mean(a, b, 8)
    ca, cb = coverage(a), coverage(b)
    ba, bb = bbox(a), bbox(b)
    lines = []
    lines.append(f"mean {total / n:.3f}  max {mx}  >2/255 {over2 * 100:.2f}%  ({a.size[0]}x{a.size[1]})")
    lines.append(f"block mean  b4 {b4[0]:.3f} (max {b4[1]})   b8 {b8[0]:.3f} (max {b8[1]})   - images averaged first, then differenced")
    lines.append(f"ink coverage  reference {ca * 100:.1f}%  plate {cb * 100:.1f}%   (a mean is only worth reading on a full frame)")
    lines.append(f"content box  reference {ba}  plate {bb}")
    if ba and bb and max(abs(ba[i] - bb[i]) for i in range(4)) > 2:
        lines.append("BOX MISMATCH: the plate is not drawn where the reference is - fix the plate before reading the diff")
    for ln in lines:
        print(ln)
    record(sys.argv[1], sys.argv[2], a, b, lines)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
