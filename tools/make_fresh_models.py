#!/usr/bin/env python3
"""Fresh faceless neon models, drawn procedurally from scratch (2026-12-28).
No old model pixels are read. Same names as before so existing films keep working.
Each model: body.png + trunk.png + arm_left.png + arm_right.png (layered, free arms)
+ parts/*.png, model.json with exact joint pivots. Transparent, no background/dots."""
import colorsys, json, math, os, shutil
from PIL import Image, ImageDraw

ROOT = os.path.expanduser("~/workspace/engine-new28dec-original/assets2d/models")
W, H, SS = 600, 1020, 2
NAMES = """blue-duelist red-duelist duel-king duel-pirate sample-figure
sheet04-01-thin-tall sheet04-02-fat sheet04-03-muscular-tall sheet04-04-child
sheet04-05-slim-woman sheet04-06-curvy-woman sheet04-07-elder-hunched sheet04-08-stocky-muscular
sheet05-01-pregnant sheet05-02-wheelchair sheet05-03-tall-dress sheet05-04-short-fat
sheet05-05-runner sheet05-06-average-man sheet05-07-backpack-girl sheet05-08-muscular
sheet05-09-hunched-belly sheet05-10-toddler sheet06-01-sumo sheet06-02-ballerina
sheet06-03-basketball-tall sheet06-04-grandmother sheet06-05-bodybuilder-woman
sheet06-06-slouch-teen sheet06-07-crutches sheet06-08-robe-woman sheet06-09-dwarf
sheet06-10-big-round-head sheet07-01-boxer sheet07-02-thin-old-cane sheet07-03-fat-tall
sheet07-04-small-girl sheet07-05-swimmer-woman sheet07-06-prosthetic-man
sheet07-07-short-fat-round sheet07-08-broad-hips-woman sheet07-09-lanky-man
sheet07-10-baby-crawling sheet08-01-chef sheet08-02-doctor sheet08-03-farmer
sheet08-04-bride sheet08-05-soldier sheet08-06-monk sheet08-07-clown
sheet08-08-astronaut sheet08-09-witch sheet08-10-king sheet09-01-pirate
sheet09-02-dancer sheet09-03-ball-man sheet09-04-twins sheet09-05-giant
sheet09-06-tiny-woman sheet09-07-suit-man sheet09-08-suit-woman
sheet09-09-walker-elder sheet09-10-skateboard-youth""".split()

def col(h, s, v): r, g, b = colorsys.hsv_to_rgb(h % 1, s, v); return (int(r*255), int(g*255), int(b*255), 255)

class Spec:
    def __init__(self, name, i):
        n = name; self.name = n
        hue = {"blue-duelist": .58, "red-duelist": .98}.get(n, (i * .61803) % 1)
        self.rim = col(hue, .85, 1.0); self.fill = col(hue, .55, .16)
        self.cloth = col(hue + .08, .62, .42); self.cloth2 = col(hue + .5, .58, .36)
        self.skin = col(.07, .48, .62); self.hair = col(hue + .12, .75, .30)
        self.hgt = 1.0; self.wid = 1.0; self.head = 1.0; self.hunch = 0.0; self.belly = 0.0
        self.dress = any(k in n for k in ("dress", "bride", "ballerina", "dancer", "robe", "monk", "witch", "grandmother"))
        self.fem = any(k in n for k in ("woman", "girl", "bride", "ballerina", "grandmother", "pregnant", "dancer", "witch"))
        for k, v in [("thin", (.62, 1.04)), ("lanky", (.6, 1.05)), ("fat", (1.45, .94)), ("round", (1.5, .9)),
                     ("muscular", (1.3, 1.0)), ("bodybuilder", (1.42, .98)), ("stocky", (1.35, .88)),
                     ("sumo", (1.65, .92)), ("giant", (1.35, 1.06)), ("basketball", (.8, 1.07)),
                     ("tall", (.85, 1.05)), ("short", (1.1, .84)), ("dwarf", (1.05, .72)),
                     ("tiny", (.8, .68)), ("child", (.8, .72)), ("toddler", (.95, .55)),
                     ("small-girl", (.75, .7)), ("slim", (.68, 1.0)), ("curvy", (1.2, .97)),
                     ("broad-hips", (1.25, .96)), ("big-round-head", (1.0, .95)), ("elder", (.95, .9)),
                     ("old", (.8, .9)), ("grandmother", (1.05, .86)), ("slouch", (.85, .95)),
                     ("runner", (.82, 1.0)), ("swimmer", (.85, 1.0)), ("boxer", (1.25, .98))]:
            if k in n: self.wid, self.hgt = v
        if "big-round-head" in n: self.head = 1.55
        if "child" in n or "toddler" in n or "small-girl" in n: self.head = 1.3
        if any(k in n for k in ("hunched", "slouch", "elder", "old", "grandmother", "walker")): self.hunch = 34
        if any(k in n for k in ("pregnant", "belly", "sumo", "fat", "round")): self.belly = 30
        self.body_kind = ("twins" if "twins" in n else "seated" if "wheelchair" in n else
                          "crawl" if "crawling" in n else "robe" if self.dress else "slim")

def capsule(d, a, b, w, fill, rim):
    d.line([a, b], fill=rim, width=int(w + 12))
    for p in (a, b): d.ellipse([p[0]-(w+12)/2, p[1]-(w+12)/2, p[0]+(w+12)/2, p[1]+(w+12)/2], fill=rim)
    d.line([a, b], fill=fill, width=int(w))
    for p in (a, b): d.ellipse([p[0]-w/2, p[1]-w/2, p[0]+w/2, p[1]+w/2], fill=fill)

def poly(d, pts, fill, rim, w=7):
    d.polygon(pts, fill=fill); d.line(pts + [pts[0]], fill=rim, width=w, joint="curve")

def ell(d, box, fill, rim, w=7):
    d.ellipse(box, fill=fill, outline=rim, width=w)

def joints(s, cx=300, feet=972, scale=1.0):
    h = 900 * s.hgt * scale; top = feet - h
    hr = 68 * s.head * scale * (0.85 + 0.15 * s.hgt)
    neck = (cx + s.hunch * scale, top + hr * 2 + 14 * scale)
    hip_y = feet - h * 0.46; sh_y = neck[1] + 26 * scale
    sw = 92 * s.wid * scale; hw = 62 * s.wid * scale
    if "wheelchair" in s.name: hip_y = feet - 300 * scale
    J = dict(head_c=(cx + s.hunch * scale, top + hr), hr=hr, neck=neck,
             sh_l=(cx - sw + s.hunch * .6 * scale, sh_y), sh_r=(cx + sw + s.hunch * .6 * scale, sh_y),
             hip_l=(cx - hw * .55, hip_y), hip_r=(cx + hw * .55, hip_y), hips=(cx, hip_y), sw=sw, hw=hw, feet=feet, scale=scale)
    arm_l = 300 * scale * (0.8 + 0.2 * s.hgt)
    J["el_l"] = (J["sh_l"][0] - 42 * scale, sh_y + arm_l * .52); J["wr_l"] = (J["el_l"][0] - 16 * scale, sh_y + arm_l)
    J["el_r"] = (J["sh_r"][0] + 42 * scale, sh_y + arm_l * .52); J["wr_r"] = (J["el_r"][0] + 16 * scale, sh_y + arm_l)
    if "wheelchair" in s.name:
        J["kn_l"] = (cx - 70 * scale, hip_y + 8); J["kn_r"] = (cx + 70 * scale, hip_y + 8)
        J["an_l"] = (cx - 72 * scale, feet - 46 * scale); J["an_r"] = (cx + 72 * scale, feet - 46 * scale)
    elif "crawling" in s.name:
        J.update(head_c=(cx + 150, feet - 190), hr=58, neck=(cx + 90, feet - 170),
                 sh_l=(cx + 70, feet - 150), sh_r=(cx + 110, feet - 145),
                 el_l=(cx + 60, feet - 70), el_r=(cx + 130, feet - 70),
                 wr_l=(cx + 55, feet - 8), wr_r=(cx + 150, feet - 8),
                 hip_l=(cx - 110, feet - 150), hip_r=(cx - 80, feet - 140), hips=(cx - 95, feet - 145),
                 kn_l=(cx - 160, feet - 60), kn_r=(cx - 120, feet - 55),
                 an_l=(cx - 205, feet - 12), an_r=(cx - 165, feet - 10), sw=70, hw=60)
    else:
        J["kn_l"] = (cx - hw * .6, (hip_y + feet) / 2); J["kn_r"] = (cx + hw * .6, (hip_y + feet) / 2)
        J["an_l"] = (cx - hw * .68, feet - 26 * scale); J["an_r"] = (cx + hw * .68, feet - 26 * scale)
    return J

def draw(s, layer, cx=300, feet=972, scale=1.0):
    """layer: trunk | arm_left | arm_right | <part name>"""
    im = Image.new("RGBA", (W, H), (0, 0, 0, 0)); d = ImageDraw.Draw(im)
    J = joints(s, cx, feet, scale); n = s.name; rim, sc = s.rim, scale
    def want(*names): return layer == "trunk" and "trunk" in names or layer in names
    # ---- trunk elements ----
    if want("trunk", "cloth", "torso", "hips", "head") or layer.startswith(("thigh", "shin", "foot")):
        if "crawling" in n:
            if want("trunk", "torso", "hips", "cloth"):
                capsule(d, (cx - 120, feet - 150), (cx + 80, feet - 165), 105, s.cloth, rim)
            if want("trunk", "head"):
                ell(d, [J["head_c"][0]-58, J["head_c"][1]-58, J["head_c"][0]+58, J["head_c"][1]+58], s.skin, rim)
                d.arc([J["head_c"][0]-58, J["head_c"][1]-64, J["head_c"][0]+58, J["head_c"][1]+30], 180, 350, fill=s.hair, width=20)
            for side in ("l", "r"):
                if want("trunk", f"thigh_{'left' if side=='l' else 'right'}"):
                    capsule(d, J[f"hip_{side}"], J[f"kn_{side}"], 42, s.cloth2, rim)
                if want("trunk", f"shin_{'left' if side=='l' else 'right'}"):
                    capsule(d, J[f"kn_{side}"], J[f"an_{side}"], 34, s.skin, rim)
                if want("trunk", f"foot_{'left' if side=='l' else 'right'}"):
                    a=J[f"an_{side}"]; ell(d,[a[0]-26,a[1]-14,a[0]+26,a[1]+16],s.skin,rim,5)
        else:
            # legs
            for side, nm in (("l", "left"), ("r", "right")):
                prosthetic = "prosthetic" in n and side == "r"
                if want("trunk", f"thigh_{nm}"):
                    capsule(d, J[f"hip_{side}"], J[f"kn_{side}"], 70 * s.wid * sc, s.cloth2, rim)
                if want("trunk", f"shin_{nm}"):
                    capsule(d, J[f"kn_{side}"], J[f"an_{side}"], (30 if prosthetic else 56 * s.wid) * sc,
                            col(0, 0, .55) if prosthetic else (s.skin if s.dress or "runner" in n or "swimmer" in n or "sumo" in n else s.cloth2), rim)
                if want("trunk", f"foot_{nm}"):
                    a = J[f"an_{side}"]; poly(d, [(a[0]-24*sc, a[1]+22*sc), (a[0]+44*sc, a[1]+22*sc),
                        (a[0]+48*sc, a[1]+2*sc), (a[0]-8*sc, a[1]-8*sc)], s.fill, rim)
            # torso + hips
            sw, hw = J["sw"], J["hw"]; sh_y, hip_y = J["sh_l"][1], J["hips"][1]; hx = s.hunch * .6 * sc
            if want("trunk", "torso"):
                if any(k in n for k in ("king", "duel-king", "bride")):
                    poly(d, [(cx-sw+hx, sh_y), (cx-sw-64*sc, feet-24*sc), (cx+sw+64*sc, feet-24*sc), (cx+sw+hx, sh_y)],
                         (235,235,245,105) if "bride" in n else s.cloth2, rim)
                poly(d, [(cx-24*sc+hx, sh_y-58*sc), (cx+24*sc+hx, sh_y-58*sc), (cx+24*sc+hx, sh_y+6*sc), (cx-24*sc+hx, sh_y+6*sc)], s.skin, rim, 4)
                poly(d, [(cx-sw+hx, sh_y+6*sc), (cx-sw*.72+hx, sh_y-24*sc), (cx+sw*.72+hx, sh_y-24*sc), (cx+sw+hx, sh_y+6*sc),
                         (cx+hw*.92+s.belly*.5*sc, hip_y+34*sc), (cx-hw*.92, hip_y+34*sc)], s.cloth, rim)
                d.line([(cx-sw*.8+hx, sh_y+64*sc), (cx+sw*.8+hx, sh_y+64*sc)], fill=rim, width=int(6*sc))
                poly(d, [(cx-30*sc+hx, sh_y-20*sc), (cx+30*sc+hx, sh_y-20*sc), (cx+hx, sh_y+34*sc)], s.fill, rim, 4)
                if s.belly: ell(d, [cx-hw*.95, hip_y-145*sc, cx+hw*.95+s.belly*1.15*sc, hip_y+58*sc], s.cloth, rim)
                if "suit" in n or "doctor" in n:  # lapels / coat opening
                    poly(d, [(cx-34*sc+hx, sh_y), (cx+34*sc+hx, sh_y), (cx, hip_y)], col(0, 0, .85) if "doctor" in n else s.fill, rim, 5)
                if "doctor" in n:
                    d.line([(cx-52*sc, sh_y+70*sc), (cx-20*sc, sh_y+70*sc)], fill=(255, 60, 60, 255), width=int(13*sc))
                    d.line([(cx-36*sc, sh_y+54*sc), (cx-36*sc, sh_y+86*sc)], fill=(255, 60, 60, 255), width=int(13*sc))
                if "backpack" in n:
                    poly(d, [(cx-sw-46*sc, sh_y+10*sc), (cx-sw+6*sc, sh_y+10*sc), (cx-sw+6*sc, hip_y), (cx-sw-46*sc, hip_y)], s.cloth2, rim)
                if "astronaut" in n:
                    poly(d, [(cx-52*sc, sh_y+50*sc), (cx+52*sc, sh_y+50*sc), (cx+52*sc, sh_y+140*sc), (cx-52*sc, sh_y+140*sc)], col(0, 0, .8), rim, 5)
                    for i, c in enumerate([(255,80,80,255),(80,255,140,255),(90,170,255,255)]):
                        ell(d, [cx-36*sc+i*30*sc, sh_y+78*sc, cx-14*sc+i*30*sc, sh_y+100*sc], c, rim, 3)
            if want("trunk", "hips"):
                poly(d, [(cx-hw-8*sc, hip_y-24*sc), (cx+hw+8*sc, hip_y-24*sc),
                         (cx+hw, hip_y+62*sc), (cx-hw, hip_y+62*sc)], s.cloth2, rim)
            if want("trunk", "cloth"):
                if s.dress:
                    hem = feet - (300 if "ballerina" in n or "dancer" in n else 130) * sc
                    flare = (150 if "ballerina" in n or "dancer" in n else 118) * s.wid * sc
                    poly(d, [(cx-hw, hip_y-10*sc), (cx+hw, hip_y-10*sc), (cx+flare, hem), (cx-flare, hem)], s.cloth2, rim)
                elif "sumo" in n:
                    poly(d, [(cx-hw-16*sc, hip_y-30*sc), (cx+hw+16*sc, hip_y-30*sc), (cx+hw, hip_y+58*sc), (cx-hw, hip_y+58*sc)], col(0,0,.85), rim)
                elif True:
                    poly(d, [(cx-hw-6*sc, hip_y-20*sc), (cx+hw+6*sc, hip_y-20*sc), (cx+hw, hip_y+92*sc), (cx-hw, hip_y+92*sc)], s.cloth2, rim)
                    d.line([(cx-hw-6*sc, hip_y-20*sc), (cx+hw+6*sc, hip_y-20*sc)], fill=rim, width=int(8*sc))
                if "swimmer" in n or "runner" in n or "boxer" in n or "basketball" in n:
                    poly(d, [(cx-hw-6*sc, hip_y-20*sc), (cx+hw+6*sc, hip_y-20*sc), (cx+hw, hip_y+92*sc), (cx-hw, hip_y+92*sc)], s.cloth2, rim)
            # head + hair + hats (faceless: no eyes/mouth ever)
            if want("trunk", "head"):
                hc, hr = J["head_c"], J["hr"]
                if "astronaut" in n:
                    ell(d, [hc[0]-hr-26*sc, hc[1]-hr-26*sc, hc[0]+hr+26*sc, hc[1]+hr+26*sc], col(.55,.3,.75), rim, 9)
                    ell(d, [hc[0]-hr+8*sc, hc[1]-hr+16*sc, hc[0]+hr-8*sc, hc[1]+hr-4*sc], s.skin, rim, 5)
                else:
                    ell(d, [hc[0]-hr, hc[1]-hr, hc[0]+hr, hc[1]+hr*1.08], s.skin, rim)
                    bald = any(k in n for k in ("monk", "sumo", "elder", "old", "grandmother", "baby"))
                    if not bald:
                        d.pieslice([hc[0]-hr-4*sc, hc[1]-hr-10*sc, hc[0]+hr+4*sc, hc[1]+hr*.95], 175, 365, fill=s.hair, outline=rim, width=6)
                        if s.fem:  # long hair sides
                            poly(d, [(hc[0]-hr, hc[1]-10*sc), (hc[0]-hr+22*sc, hc[1]-10*sc), (hc[0]-hr+16*sc, hc[1]+hr*1.7), (hc[0]-hr-8*sc, hc[1]+hr*1.7)], s.hair, rim, 5)
                            poly(d, [(hc[0]+hr-22*sc, hc[1]-10*sc), (hc[0]+hr, hc[1]-10*sc), (hc[0]+hr+8*sc, hc[1]+hr*1.7), (hc[0]+hr-16*sc, hc[1]+hr*1.7)], s.hair, rim, 5)
                        if "clown" in n:
                            for dx in (-hr, 0, hr): ell(d, [hc[0]+dx-30*sc, hc[1]-hr-34*sc, hc[0]+dx+30*sc, hc[1]-hr+26*sc], s.rim, rim, 5)
                        if "ballerina" in n or "dancer" in n or "grandmother" in n:
                            ell(d, [hc[0]-26*sc, hc[1]-hr-44*sc, hc[0]+26*sc, hc[1]-hr+8*sc], s.hair, rim, 5)
                    hat_y = hc[1] - hr * .82
                    if "chef" in n:
                        poly(d, [(hc[0]-hr*.8, hat_y+16*sc), (hc[0]+hr*.8, hat_y+16*sc), (hc[0]+hr*.8, hat_y-58*sc), (hc[0]-hr*.8, hat_y-58*sc)], col(0,0,.92), rim)
                        ell(d, [hc[0]-hr, hat_y-96*sc, hc[0]+hr, hat_y-34*sc], col(0,0,.92), rim)
                    elif "witch" in n:
                        poly(d, [(hc[0]-hr*.75, hat_y+10*sc), (hc[0]+hr*.75, hat_y+10*sc), (hc[0]+14*sc, hat_y-150*sc)], s.fill, rim)
                        ell(d, [hc[0]-hr*1.35, hat_y-6*sc, hc[0]+hr*1.35, hat_y+22*sc], s.fill, rim)
                    elif "king" in n:
                        pts = [(hc[0]-hr*.85, hat_y+22*sc)]
                        for i in range(5): pts += [(hc[0]-hr*.85+i*hr*.425, hat_y-(52 if i % 2 == 0 else 14)*sc)]
                        pts += [(hc[0]+hr*.85, hat_y+22*sc)]
                        poly(d, pts, col(.13, .9, .95), rim)
                    elif "pirate" in n:
                        d.pieslice([hc[0]-hr*1.25, hat_y-56*sc, hc[0]+hr*1.25, hat_y+44*sc], 180, 360, fill=s.fill, outline=rim, width=6)
                        ell(d, [hc[0]-18*sc, hat_y-44*sc, hc[0]+18*sc, hat_y-8*sc], col(0,0,.9), rim, 4)
                    elif "farmer" in n or "skateboard" in n:
                        ell(d, [hc[0]-hr*1.4, hat_y-8*sc, hc[0]+hr*1.4, hat_y+20*sc], col(.12,.7,.55), rim)
                        d.pieslice([hc[0]-hr*.75, hat_y-52*sc, hc[0]+hr*.75, hat_y+18*sc], 180, 360, fill=col(.12,.7,.55), outline=rim, width=6)
                    elif "soldier" in n:
                        d.pieslice([hc[0]-hr*1.08, hat_y-40*sc, hc[0]+hr*1.08, hat_y+58*sc], 180, 360, fill=col(.3,.5,.3), outline=rim, width=6)
                    elif "swimmer" in n:
                        d.pieslice([hc[0]-hr, hc[1]-hr-6*sc, hc[0]+hr, hc[1]+hr*.7], 180, 360, fill=s.rim, outline=rim, width=6)
                    elif "bride" in n:
                        ell(d, [hc[0]-hr*.9, hat_y-30*sc, hc[0]+hr*.9, hat_y+16*sc], col(0,0,.95), rim)
            # props on trunk
            if layer == "trunk":
                if "wheelchair" in n:
                    for side in ("l", "r"):
                        capsule(d, J[f"hip_{side}"], J[f"kn_{side}"], 62*sc, s.cloth2, rim)
                        capsule(d, J[f"kn_{side}"], J[f"an_{side}"], 48*sc, s.cloth2, rim)
                    for dx in (-118, 118):
                        ell(d, [cx+dx*sc-105*sc, feet-215*sc, cx+dx*sc+105*sc, feet-5*sc], (0,0,0,0), rim, 12)
                        d.line([(cx+dx*sc-105*sc, feet-110*sc), (cx+dx*sc+105*sc, feet-110*sc)], fill=rim, width=int(7*sc))
                        d.line([(cx+dx*sc, feet-215*sc), (cx+dx*sc, feet-5*sc)], fill=rim, width=int(7*sc))
                    poly(d, [(cx-hw-30*sc, hip_y+40*sc), (cx+hw+30*sc, hip_y+40*sc), (cx+hw+30*sc, hip_y+72*sc), (cx-hw-30*sc, hip_y+72*sc)], s.fill, rim)
                if "cane" in n or "elder-hunched" in n:
                    x = J["wr_r"][0] + 6; d.line([(x, J["wr_r"][1]-10), (x, feet)], fill=rim, width=int(11*sc))
                    d.arc([x-2, J["wr_r"][1]-58*sc, x+52*sc, J["wr_r"][1]-4], 180, 360, fill=rim, width=int(11*sc))
                if "crutches" in n:
                    for side in ("l", "r"):
                        x = J[f"wr_{side}"][0]; d.line([(x, J[f"sh_{side}"][1]+30*sc), (x, feet)], fill=rim, width=int(10*sc))
                        d.line([(x-30*sc, J[f"sh_{side}"][1]+30*sc), (x+30*sc, J[f"sh_{side}"][1]+30*sc)], fill=rim, width=int(10*sc))
                if "walker" in n:
                    for dx in (-120, 120): d.line([(cx+dx*sc, hip_y-40*sc), (cx+dx*sc, feet)], fill=rim, width=int(10*sc))
                    d.line([(cx-120*sc, hip_y-40*sc), (cx+120*sc, hip_y-40*sc)], fill=rim, width=int(10*sc))
                if "skateboard" in n:
                    poly(d, [(cx-150*sc, feet+2), (cx+150*sc, feet+2), (cx+138*sc, feet-18*sc), (cx-138*sc, feet-18*sc)], s.cloth2, rim)
                    for dx in (-95, 95): ell(d, [cx+dx*sc-17*sc, feet-2, cx+dx*sc+17*sc, feet+32*sc], s.fill, rim, 5)
                if "ball-man" in n or "basketball" in n:
                    bx, by, br = cx + 150*sc, hip_y + 30*sc, 78*sc
                    ell(d, [bx-br, by-br, bx+br, by+br], s.cloth2, rim, 8)
                    d.arc([bx-br, by-br*.45, bx+br, by+br*.45], 0, 360, fill=rim, width=int(5*sc))
                    d.arc([bx-br*.45, by-br, bx+br*.45, by+br], 0, 360, fill=rim, width=int(5*sc))
            # shoulder caps stay on trunk so lifted arms never open a hole
            if layer == "trunk":
                for side in ("l", "r"):
                    p = J[f"sh_{side}"]; r = 34 * s.wid * sc
                    ell(d, [p[0]-r, p[1]-r, p[0]+r, p[1]+r], s.cloth, s.cloth, 2)
    # ---- arms ----
    for side, nm in (("l", "left"), ("r", "right")):
        if layer not in (f"arm_{nm}", f"upper_arm_{nm}", f"forearm_{nm}", f"hand_{nm}", "weapon"):
            continue
        aw = (76 if any(k in n for k in ("muscular", "bodybuilder", "sumo", "boxer")) else 60) * min(s.wid, 1.3) * sc
        if layer in (f"arm_{nm}", f"upper_arm_{nm}"):
            capsule(d, J[f"sh_{side}"], J[f"el_{side}"], aw, s.cloth, rim)
        if layer in (f"arm_{nm}", f"forearm_{nm}"):
            capsule(d, J[f"el_{side}"], J[f"wr_{side}"], aw * .86, s.skin, rim)
        if layer in (f"arm_{nm}", f"hand_{nm}"):
            p = J[f"wr_{side}"]; r = (48 if "boxer" in n else 31) * sc
            ell(d, [p[0]-r, p[1]-r*.4, p[0]+r, p[1]+r*1.5], s.rim if "boxer" in n else s.skin, rim, 6)
        if side == "r" and layer in ("arm_right", "weapon") and any(k in n for k in ("duelist", "pirate", "soldier", "king")):
            p = J["wr_r"]; tip = (p[0] + 185*sc, p[1] + 120*sc)
            d.line([p, tip], fill=col(0, 0, .9), width=int(13*sc))
            d.line([(p[0]-8*sc, p[1]+26*sc), (p[0]+30*sc, p[1]-16*sc)], fill=rim, width=int(10*sc))
    return im, J

PARTS = [("upper_arm_left",1),("forearm_left",2),("hand_left",3),("cloth",4),("thigh_left",5),
         ("shin_left",6),("foot_left",7),("thigh_right",8),("shin_right",9),("foot_right",10),
         ("hips",11),("torso",12),("upper_arm_right",13),("forearm_right",14),("hand_right",15),("head",16)]
PIVOT = {"upper_arm_left":"sh_l","forearm_left":"el_l","hand_left":"wr_l","cloth":"hips",
         "thigh_left":"hip_l","shin_left":"kn_l","foot_left":"an_l","thigh_right":"hip_r",
         "shin_right":"kn_r","foot_right":"an_r","hips":"hips","torso":"neck",
         "upper_arm_right":"sh_r","forearm_right":"el_r","hand_right":"wr_r","head":"neck","weapon":"wr_r"}

def bbox(im):
    b = im.getchannel("A").getbbox()
    return [round(b[0]/W,4), round(b[1]/H,4), round(b[2]/W,4), round(b[3]/H,4)] if b else None

def main():
    for i, name in enumerate(NAMES):
        s = Spec(name, i); dst = os.path.join(ROOT, name)
        if os.path.exists(dst): shutil.rmtree(dst)
        os.makedirs(os.path.join(dst, "parts"))
        if "twins" in name:
            layers = {}
            for layer in ("trunk", "arm_left", "arm_right"):
                base = Image.new("RGBA", (W, H), (0, 0, 0, 0))
                for cx in (185, 415):
                    im, J = draw(s, layer, cx=cx, feet=972, scale=.78); base.alpha_composite(im)
                layers[layer] = base
            _, J = draw(s, "trunk")
        else:
            layers = {l: draw(s, l)[0] for l in ("trunk", "arm_left", "arm_right")}
            _, J = draw(s, "trunk")
        body = Image.new("RGBA", (W, H), (0, 0, 0, 0))
        for l in ("arm_left", "trunk", "arm_right"): body.alpha_composite(layers[l])
        body.save(os.path.join(dst, "body.png"))
        for l, im in layers.items(): im.save(os.path.join(dst, f"{l}.png"))
        parts = []
        plist = PARTS + ([("weapon", 20)] if any(k in name for k in ("duelist","pirate","soldier","king")) else [])
        for pname, z in plist:
            if "twins" in name:
                im = Image.new("RGBA", (W, H), (0, 0, 0, 0))
                for cx in (185, 415): im.alpha_composite(draw(s, pname, cx=cx, feet=972, scale=.78)[0])
            else:
                im = draw(s, pname)[0]
            im.save(os.path.join(dst, "parts", f"{pname}.png"))
            pv = J[PIVOT[pname]]
            parts.append({"name": pname, "file": f"parts/{pname}.png", "z": z,
                          "pivot": [round(pv[0]/W,4), round(pv[1]/H,4)], "bbox": bbox(im), "empty": bbox(im) is None})
        json.dump({"name": name, "format": "neon-model/1", "canvas": {"width": W, "height": H},
                   "style": "front", "rim_color": list(s.rim[:3]), "parts": parts,
                   "face_anchor": None, "faceless": True, "layered": True, "arms": "free",
                   "body": s.body_kind, "motion": [0.9, 0.9, 0.8, 0.5], "reach": [1, 1, 0.8, 0.5],
                   "notes": "Fresh procedural model drawn from scratch 2026-12-28; no old pixels, faceless, layered trunk + free arms."},
                  open(os.path.join(dst, "model.json"), "w"), indent=1)
    print("models", len(NAMES))

if __name__ == "__main__": main()
