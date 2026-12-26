#!/usr/bin/env python3
"""Lightweight anime-stack ideas adapted to code-drawn engine (no GPU/models).
1. consistency: character palette check across frames (ControlNet/sheet idea, code version)
2. interpolate: frame blend between PNGs (Practical-RIFE idea, cheap crossfade - not optical flow)
3. colorize: palette-reference line-art coloring (AniDoc idea, flood by nearest palette region seed)
Usage: anime_helpers.py consistency frame.png '#rrggbb'... | interpolate a.png b.png out_prefix steps | colorize line.png palette.json out.png
"""
import sys, json
from PIL import Image
import numpy as np

def hex2rgb(h): h=h.lstrip('#'); return tuple(int(h[i:i+2],16) for i in (0,2,4))
def consistency(path, palette, tol=60):
    im=np.array(Image.open(path).convert('RGB')).reshape(-1,3).astype(int)
    out={}
    for c in palette:
        d=np.abs(im-np.array(hex2rgb(c))).sum(axis=1)
        out[c]=round(float((d<tol).mean()),4)
    return out
def interpolate(a,b,prefix,steps):
    A=Image.open(a).convert('RGBA'); B=Image.open(b).convert('RGBA').resize(A.size)
    for i in range(1,steps+1):
        Image.blend(A,B,i/(steps+1)).save(f"{prefix}_{i:03d}.png")
    return steps
def colorize(line_path, palette, out):
    # palette: list of [x,y,'#rrggbb'] seeds; assign each non-line pixel to nearest seed color
    im=Image.open(line_path).convert('RGB'); a=np.array(im)
    line=(a.sum(axis=2)<180)
    ys,xs=np.mgrid[0:a.shape[0],0:a.shape[1]]
    best=np.full(a.shape[:2],1e18); col=np.zeros_like(a)
    for x,y,c in palette:
        d=(xs-x)**2+(ys-y)**2; m=d<best; best[m]=d[m]; col[m]=hex2rgb(c)
    col[line]=a[line]
    Image.fromarray(col).save(out); return out
if __name__=='__main__':
    cmd=sys.argv[1]
    if cmd=='consistency': print(json.dumps(consistency(sys.argv[2],sys.argv[3:])))
    elif cmd=='interpolate': print(interpolate(sys.argv[2],sys.argv[3],sys.argv[4],int(sys.argv[5])))
    elif cmd=='colorize': print(colorize(sys.argv[2],json.load(open(sys.argv[3])),sys.argv[4]))
