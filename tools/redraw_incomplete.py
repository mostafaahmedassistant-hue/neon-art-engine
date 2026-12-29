#!/usr/bin/env python3
"""Replace incomplete original models with their redrawn (layered) versions and
fix the defects that remained in the redraw. Incomplete = background panel
(alpha fill >=0.63 of bbox), >=300px of detached specks, >=10 components,
or visually missing chunks (curvy-woman, ball-man). duel-king excluded:
fill is its cape, picture is clean. Kept-original models are untouched."""
import os, shutil
import numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage

ROOT = os.path.expanduser("~/workspace/engine-new28dec-original/assets2d/models")
SRC = os.path.expanduser("~/workspace/engine-new28dec/assets2d/models")
REDRAWN = """sheet04-01-thin-tall sheet04-02-fat sheet04-03-muscular-tall sheet04-04-child
sheet04-05-slim-woman sheet04-06-curvy-woman sheet04-07-elder-hunched sheet04-08-stocky-muscular
sheet05-01-pregnant sheet05-02-wheelchair sheet05-03-tall-dress sheet05-04-short-fat
sheet05-05-runner sheet05-06-average-man sheet05-07-backpack-girl sheet05-08-muscular
sheet05-09-hunched-belly sheet05-10-toddler sheet06-01-sumo sheet06-02-ballerina
sheet06-03-basketball-tall sheet06-04-grandmother sheet06-07-crutches sheet06-08-robe-woman
sheet06-09-dwarf sheet07-01-boxer sheet07-05-swimmer-woman sheet07-07-short-fat-round
sheet07-09-lanky-man sheet07-10-baby-crawling sheet08-02-doctor sheet08-04-bride
sheet08-06-monk sheet08-07-clown sheet08-08-astronaut sheet08-09-witch sheet08-10-king
sheet09-01-pirate sheet09-02-dancer sheet09-03-ball-man sheet09-04-twins sheet09-06-tiny-woman
sheet09-07-suit-man sheet09-09-walker-elder sheet09-10-skateboard-youth
sheet06-05-bodybuilder-woman sheet06-06-slouch-teen sheet06-10-big-round-head
sheet07-02-thin-old-cane sheet07-03-fat-tall sheet07-04-small-girl sheet07-06-prosthetic-man
sheet07-08-broad-hips-woman sheet08-01-chef sheet08-03-farmer sheet08-05-soldier
sheet09-05-giant sheet09-08-suit-woman""".split()  # +13: minor wedges/ragged legs visible in contact

def rim_fill(im):
    a = np.array(im); op = a[a[..., 3] > 220][:, :3].astype(int); v = op.max(1)
    return (tuple(np.median(op[v <= np.percentile(v, 50)], axis=0).astype(int)),
            tuple(np.median(op[v > np.percentile(v, 93)], axis=0).astype(int)))

def edit(name, fn, layers=("body.png", "trunk.png")):
    for layer in layers:
        p = os.path.join(ROOT, name, layer)
        if not os.path.exists(p): continue
        im = Image.open(p).convert("RGBA"); fn(im, ImageDraw.Draw(im)); im.save(p)

def despeck(name):
    def fn(im, d):
        a = np.array(im); m = a[..., 3] > 40
        lab, n = ndimage.label(m, np.ones((3, 3)))
        areas = np.bincount(lab.ravel()); total = m.sum()
        for i in range(1, n + 1):
            if areas[i] < 0.005 * total and areas[i] != areas[1:].max():
                a[lab == i] = 0
        im.paste(Image.fromarray(a), (0, 0))
    edit(name, fn)

def main():
    for name in REDRAWN:
        dst = os.path.join(ROOT, name)
        shutil.rmtree(dst); shutil.copytree(os.path.join(SRC, name), dst)
        despeck(name)
    # elder-hunched: cane was lost in the redraw; draw it back at the hand
    def cane(im, d):
        _, rim = rim_fill(im)
        d.line([(238, 470), (238, 965)], fill=rim + (255,), width=9)
        d.arc([238, 430, 300, 492], start=180, end=360, fill=rim + (255,), width=9)
    edit("sheet04-07-elder-hunched", cane)
    # ball-man: hexagon becomes a round ball with seams, held at the hip
    def ball(im, d):
        fill, rim = rim_fill(im); cx, cy, r = 300, 560, 105
        d.ellipse([cx - r, cy - r, cx + r, cy + r], fill=fill + (255,), outline=rim + (255,), width=7)
        d.arc([cx - r, cy - r // 2, cx + r, cy + r // 2], 0, 360, fill=rim + (255,), width=4)
        d.arc([cx - r // 2, cy - r, cx + r // 2, cy + r], 0, 360, fill=rim + (255,), width=4)
    edit("sheet09-03-ball-man", ball)
    # slim-woman: smooth the ragged dress hem into one curved hem line
    def hem(im, d):
        fill, rim = rim_fill(im)
        d.polygon([(150, 640), (385, 640), (375, 730), (300, 752), (215, 752), (158, 728)], fill=fill + (255,))
        d.line([(158, 728), (215, 752), (300, 752), (375, 730)], fill=rim + (255,), width=6, joint="curve")
    edit("sheet04-05-slim-woman", hem)
    # thin-tall: erase the torn shorts strips hanging beside the legs
    def strips(im, d):
        a = np.array(im)
        for x0, x1 in [(120, 185), (310, 375)]:
            sub = a[680:820, x0:x1]
            # keep only the leg column (densest vertical band), erase the rest
            col = (sub[..., 3] > 40).sum(0); keep = col > 100
            sub[:, ~keep] = 0; a[680:820, x0:x1] = sub
        im.paste(Image.fromarray(a), (0, 0))
    edit("sheet04-01-thin-tall", strips)
    fix2()
    print("redrawn", len(REDRAWN))


# --- second pass fixes (appended; run via fix2()) ---
def fix2():
    def ball2(im, d):
        fill, rim = rim_fill(im)
        d.rectangle([182,385,392,472], fill=fill+(255,)); d.rectangle([182,472,232,625], fill=fill+(255,))
        d.line([(205,625),(400,625)], fill=rim+(255,), width=5)
        cx,cy,r=300,560,105
        d.ellipse([cx-r,cy-r,cx+r,cy+r], fill=fill+(255,), outline=rim+(255,), width=7)
        d.arc([cx-r,cy-r//2,cx+r,cy+r//2],0,360,fill=rim+(255,),width=4)
        d.arc([cx-r//2,cy-r,cx+r//2,cy+r],0,360,fill=rim+(255,),width=4)
    edit("sheet09-03-ball-man", ball2)
    def slim2(im, d):
        a=np.array(im); a[735:795, 342:] = 0; im.paste(Image.fromarray(a),(0,0))
    edit("sheet04-05-slim-woman", slim2)
    def elder2(im, d):
        fill, rim = rim_fill(im); a=np.array(im)
        keep=np.zeros(a.shape[:2],bool); keep[:,228:252]=True; keep[895:,255:375]=True
        a[(np.arange(a.shape[0])[:,None]>905) & ~keep]=0
        im.paste(Image.fromarray(a),(0,0)); d=ImageDraw.Draw(im)
        d.polygon([(245,780),(565,780),(552,898),(470,918),(310,918),(252,895)], fill=fill+(255,))
        d.line([(252,895),(310,918),(470,918),(552,898)], fill=rim+(255,), width=6, joint="curve")
        d.line([(238,470),(238,965)], fill=rim+(255,), width=9)
    edit("sheet04-07-elder-hunched", elder2)
    def thin2(im, d):
        a=np.array(im); a[675:772,178:200]=0; a[675:772,260:287]=0
        im.paste(Image.fromarray(a),(0,0))
    edit("sheet04-01-thin-tall", thin2)
    print("fix2 done")

if __name__ == "__main__":
    main()
