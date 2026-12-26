#!/usr/bin/env python3
"""measure.py REF.png MINE.png [--bg 11,13,16]
Mean/max abs difference of two PNGs, and - the guard - the bounding box of the non-background
pixels in each, printed side by side. If the boxes disagree by more than a pixel or two the plate
is wrong and the diff must not be read; a scale or argument-order mistake looks like this, not like
an engine defect. Pure stdlib: PNG decode via zlib."""
import sys, zlib, struct

def read_png(path):
    d = open(path, 'rb').read()
    assert d[:8] == b'\x89PNG\r\n\x1a\n', path
    pos, w, h, bitd, ctype, idat = 8, 0, 0, 0, 0, b''
    while pos < len(d):
        ln, typ = struct.unpack('>I4s', d[pos:pos+8]); body = d[pos+8:pos+8+ln]; pos += 12 + ln
        if typ == b'IHDR': w, h, bitd, ctype = struct.unpack('>IIBB', body[:10])
        elif typ == b'IDAT': idat += body
        elif typ == b'IEND': break
    raw = zlib.decompress(idat)
    ch = {0: 1, 2: 3, 4: 2, 6: 4}[ctype]
    stride = w * ch
    out = bytearray(w * h * 3); prev = bytearray(stride); p = 0
    for y in range(h):
        f = raw[p]; p += 1
        line = bytearray(raw[p:p+stride]); p += stride
        if f == 1:
            for i in range(ch, stride): line[i] = (line[i] + line[i-ch]) & 255
        elif f == 2:
            for i in range(stride): line[i] = (line[i] + prev[i]) & 255
        elif f == 3:
            for i in range(stride): line[i] = (line[i] + ((line[i-ch] if i >= ch else 0) + prev[i]) // 2) & 255
        elif f == 4:
            for i in range(stride):
                a = line[i-ch] if i >= ch else 0; b = prev[i]; c = prev[i-ch] if i >= ch else 0
                pa, pb, pc = abs(b-c), abs(a-c), abs(a+b-2*c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                line[i] = (line[i] + pr) & 255
        for x in range(w):
            s = x * ch; dst = (y * w + x) * 3
            if ch >= 3: out[dst:dst+3] = line[s:s+3]
            else: out[dst] = out[dst+1] = out[dst+2] = line[s]
        prev = line
    return w, h, bytes(out)

def bbox(w, h, px, bg, tol=6):
    x0, y0, x1, y1 = w, h, -1, -1
    for y in range(h):
        row = y * w * 3
        for x in range(w):
            i = row + x * 3
            if abs(px[i]-bg[0]) > tol or abs(px[i+1]-bg[1]) > tol or abs(px[i+2]-bg[2]) > tol:
                if x < x0: x0 = x
                if x > x1: x1 = x
                if y < y0: y0 = y
                if y > y1: y1 = y
    return (x0, y0, x1, y1)

ref, mine = sys.argv[1], sys.argv[2]
bg = (11, 13, 16)
if '--bg' in sys.argv:
    bg = tuple(int(v) for v in sys.argv[sys.argv.index('--bg')+1].split(','))
w1, h1, a = read_png(ref); w2, h2, b = read_png(mine)
assert (w1, h1) == (w2, h2), f'size differs: {w1}x{h1} vs {w2}x{h2}'
tot = mx = over2 = 0
for i in range(len(a)):
    d = abs(a[i] - b[i]); tot += d
    if d > mx: mx = d
    if d > 2: over2 += 1
n = len(a)
print(f'MEAN {tot/n:.3f}  MAX {mx}  pixels>2 {over2} of {n} ({100.0*over2/n:.3f}%)')

def block_mean(w, h, px, b):
    out = []
    for by in range(0, h - b + 1, b):
        for bx in range(0, w - b + 1, b):
            acc = [0, 0, 0]
            for y in range(by, by + b):
                row = y * w * 3
                for x in range(bx, bx + b):
                    i = row + x * 3
                    acc[0] += px[i]; acc[1] += px[i+1]; acc[2] += px[i+2]
            out.append([v / (b * b) for v in acc])
    return out

# BLOCK MEANS. Each image is averaged on its own FIRST, then differenced. Averaging the DIFF over
# blocks is an identity: mean-of-block-means == the global mean, so b4 == b8 == full to 3 decimals,
# which reads like "no grain" and is arithmetic. If b8 equals the full mean, this is that bug.
for bs in (4, 8):  # bs, not b: `b` is the second image and shadowing it was a real bug here
    A = block_mean(w1, h1, a, bs); B = block_mean(w1, h1, b, bs)
    tot_b = sum(abs(x - y) for pa, pb in zip(A, B) for x, y in zip(pa, pb))
    print(f'MEAN b{bs} {tot_b / (len(A) * 3):.3f}')
print(f'bbox ref  {bbox(w1, h1, a, bg)}')
print(f'bbox mine {bbox(w1, h1, b, bg)}')
