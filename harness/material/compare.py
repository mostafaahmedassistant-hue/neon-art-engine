#!/usr/bin/env python3
"""Measure a kit plate against its engine reference and write last-compare.txt.

    python3 harness/material/compare.py <plate.png> [reference.png]

MEAN is the mean absolute difference over RGB, in 0-255 levels, exactly the number the
other kits report. Written by this script, never by hand.
"""
import os, struct, sys, zlib

def read_png(path):
    d = open(path, 'rb').read()
    assert d[:8] == b'\x89PNG\r\n\x1a\n', path
    i, idat, w, h, bd, ct = 8, b'', None, None, None, None
    while i < len(d):
        ln = struct.unpack('>I', d[i:i + 4])[0]
        typ, data = d[i + 4:i + 8], d[i + 8:i + 8 + ln]
        i += 12 + ln
        if typ == b'IHDR':
            w, h, bd, ct = struct.unpack('>IIBB', data[:10])
        elif typ == b'IDAT':
            idat += data
        elif typ == b'IEND':
            break
    raw = zlib.decompress(idat)
    ch = {0: 1, 2: 3, 4: 2, 6: 4}[ct]
    assert bd == 8, 'only 8-bit PNGs'
    stride = w * ch
    out = bytearray(h * stride)
    prev = bytearray(stride)
    pos = 0
    for y in range(h):
        f = raw[pos]; pos += 1
        line = bytearray(raw[pos:pos + stride]); pos += stride
        if f == 1:
            for x in range(ch, stride): line[x] = (line[x] + line[x - ch]) & 255
        elif f == 2:
            for x in range(stride): line[x] = (line[x] + prev[x]) & 255
        elif f == 3:
            for x in range(stride):
                a = line[x - ch] if x >= ch else 0
                line[x] = (line[x] + ((a + prev[x]) >> 1)) & 255
        elif f == 4:
            for x in range(stride):
                a = line[x - ch] if x >= ch else 0
                b = prev[x]
                c = prev[x - ch] if x >= ch else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                line[x] = (line[x] + pr) & 255
        out[y * stride:(y + 1) * stride] = line
        prev = line
    return w, h, ch, bytes(out)

def rgb(path):
    w, h, ch, px = read_png(path)
    if ch == 3: return w, h, px
    buf = bytearray(w * h * 3)
    for i in range(w * h):
        for c in range(3):
            v = px[i * ch + c]
            buf[i * 3 + c] = v if ch == 4 and px[i * 4 + 3] == 255 else v
    return w, h, bytes(buf)

# The bbox guard: one known element per entry, named, with the rect it lives in and a colour rule.
# Print min/max x/y of the matching pixels in BOTH images and refuse to report a number if a box
# disagrees by more than 2 px - that turns "mean 8.10, something is wrong" into "the box is at
# 300,412 in one and 387,532 in the other", which is a five-second diagnosis.
ELEMENTS = [
    ("sphere",      (60, 250, 560, 720),  lambda p: p[0] > p[1] + 40 and p[0] > 90),
    ("patina slab", (60, 715, 520, 1030), lambda p: p[1] > p[0] + 30 and p[1] > 90),
    ("xsec copper", (80, 1400, 1000, 1790), lambda p: p[0] > p[2] + 60 and p[0] > 120),
    ("micelle",     (640, 900, 1000, 1260), lambda p: p[0] > 180 and p[1] > 140 and p[2] < 140),
]

def bbox(I, w, rect, pred):
    x0, y0, x1, y1 = rect
    lo = [10 ** 9, 10 ** 9]; hi = [-1, -1]
    for y in range(y0, min(y1, len(I) // (w * 3))):
        for x in range(x0, min(x1, w)):
            i = y * w + x
            if pred((I[i * 3], I[i * 3 + 1], I[i * 3 + 2])):
                lo[0] = min(lo[0], x); lo[1] = min(lo[1], y)
                hi[0] = max(hi[0], x); hi[1] = max(hi[1], y)
    return (lo[0], lo[1], hi[0], hi[1]) if hi[0] >= 0 else None

def main():
    here = os.path.dirname(os.path.abspath(__file__))
    plate = sys.argv[1] if len(sys.argv) > 1 else 'out/material-0.5.png'
    ref = sys.argv[2] if len(sys.argv) > 2 else os.path.join(here, 'engine-reference.png')
    w1, h1, A = rgb(ref)
    w2, h2, B = rgb(plate)
    if (w1, h1) != (w2, h2):
        sys.exit(f'size mismatch: reference {w1}x{h1}, plate {w2}x{h2}')
    bad = []
    for name, rect, pred in ELEMENTS:
        ba, bb = bbox(A, w1, rect, pred), bbox(B, w1, rect, pred)
        delta = None if (ba is None or bb is None) else max(abs(ba[k] - bb[k]) for k in range(4))
        print(f"  box {name:12s} reference {ba}  plate {bb}  delta {delta} px")
        if delta is None or delta > 2:
            bad.append(name)
    n = w1 * h1
    total = mx = over4 = over12 = 0
    for i in range(n):
        d = max(abs(A[i * 3] - B[i * 3]), abs(A[i * 3 + 1] - B[i * 3 + 1]), abs(A[i * 3 + 2] - B[i * 3 + 2]))
        total += d
        mx = max(mx, d)
        over4 += d > 4
        over12 += d > 12
    if bad:
        sys.exit(f"BBOX MISMATCH on {', '.join(bad)}: fix the plate before reading the diff")
    line = (f"material: MEAN {total / n:.3f} of 255 (max {mx}, {100 * over4 / n:.2f}% over 4/255, "
            f"{100 * over12 / n:.2f}% over 12/255) against engine-reference.png "
            f"({w1}x{h1}, art-engine 0.18.0, t=0.5, probe=false), measured by harness/material/compare.py")
    print(line)
    with open(os.path.join(here, 'last-compare.txt'), 'w') as f:
        f.write(line + '\n')

main()
