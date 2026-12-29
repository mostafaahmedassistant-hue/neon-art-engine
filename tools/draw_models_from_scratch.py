#!/usr/bin/env python3
"""60 anime/neon models (2 duelists + sheets 04-09, exactly neon-characters-all.jpg) drawn FROM SCRATCH procedurally (2026-12-28).
No old model file is read or copied: shapes are original vector polygons
(tapered limbs, spiky/long hair, jaw-shaped faceless heads, clothing folds,
shading, glowing neon rim) generated from the character name only.
Layered: body.png + trunk.png + arm_left/right.png + parts/*.png + model.json."""
import colorsys, json, math, os, shutil
from PIL import Image, ImageDraw, ImageFilter

ROOT = os.path.expanduser("~/workspace/engine-new28dec-original/assets2d/models")
W, H = 700, 1020
NAMES = """blue-duelist red-duelist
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

def C(h,s,v,a=255):
    r,g,b=colorsys.hsv_to_rgb(h%1,s,v); return (int(r*255),int(g*255),int(b*255),int(a*255) if a<=1 else int(a))
def shade(c,f): return (int(c[0]*f),int(c[1]*f),int(c[2]*f),c[3])

class S:
    def __init__(s,name,i):
        s.name=name; n=name
        hue={"blue-duelist":.58,"red-duelist":.98}.get(n,(i*.61803)%1); s.hue=hue
        s.rim=C(hue,.95,1); s.dark=C(hue,.65,.07); s.cloth=C(hue,.62,.14); s.cloth2=C(hue,.58,.10)
        s.skin=C(hue,.55,.16); s.skin2=C(hue,.6,.11); s.hair=C(hue,.7,.09); s.hair2=C(hue,.9,.6)
        s.wid=s.hgt=s.head=1.0; s.hunch=s.belly=0
        s.dress=any(k in n for k in("dress","bride","ballerina","dancer","robe","monk","witch","grandmother"))
        s.fem=any(k in n for k in("woman","girl","bride","ballerina","grandmother","pregnant","dancer","witch"))
        for k,v in [("thin",(.6,1.05)),("lanky",(.58,1.06)),("fat",(1.5,.94)),("round",(1.55,.9)),
          ("muscular",(1.34,1.0)),("bodybuilder",(1.46,.98)),("stocky",(1.4,.88)),("sumo",(1.7,.92)),
          ("giant",(1.4,1.06)),("basketball",(.78,1.08)),("tall",(.84,1.06)),("short",(1.12,.84)),
          ("dwarf",(1.08,.72)),("tiny",(.8,.68)),("child",(.82,.72)),("toddler",(.98,.55)),
          ("small-girl",(.76,.7)),("slim",(.66,1.0)),("curvy",(1.24,.97)),("broad-hips",(1.3,.96)),
          ("elder",(.96,.9)),("old",(.8,.9)),("grandmother",(1.08,.86)),("slouch",(.86,.95)),
          ("runner",(.82,1.0)),("swimmer",(.86,1.0)),("boxer",(1.3,.98))]:
            if k in n: s.wid,s.hgt=v
        if "big-round-head" in n: s.head=1.6
        if any(k in n for k in("child","toddler","small-girl")): s.head=1.35
        if any(k in n for k in("hunched","slouch","elder","old","grandmother","walker")): s.hunch=36
        if any(k in n for k in("pregnant","belly","sumo","fat","round")): s.belly=34

def joints(s,cx=350,feet=978,sc=1.0):
    h=905*s.hgt*sc; top=feet-h; hr=66*s.head*sc*(.85+.15*s.hgt)
    neck=(cx+s.hunch*sc,top+hr*2.05+10*sc); hip_y=feet-h*.455; sh_y=neck[1]+24*sc
    sw=94*s.wid*sc; hw=64*s.wid*sc
    if "wheelchair" in s.name: hip_y=feet-305*sc
    J=dict(head_c=(cx+s.hunch*sc,top+hr),hr=hr,neck=neck,sh_l=(cx-sw+s.hunch*.6*sc,sh_y),
      sh_r=(cx+sw+s.hunch*.6*sc,sh_y),hip_l=(cx-hw*.55,hip_y),hip_r=(cx+hw*.55,hip_y),
      hips=(cx,hip_y),sw=sw,hw=hw,feet=feet,sc=sc,cx=cx)
    al=305*sc*(.8+.2*s.hgt)
    J["el_l"]=(J["sh_l"][0]-46*sc,sh_y+al*.52); J["wr_l"]=(J["el_l"][0]-14*sc,sh_y+al)
    J["el_r"]=(J["sh_r"][0]+46*sc,sh_y+al*.52); J["wr_r"]=(J["el_r"][0]+14*sc,sh_y+al)
    if "wheelchair" in s.name:
        J.update(kn_l=(cx-74*sc,hip_y+10),kn_r=(cx+74*sc,hip_y+10),
                 an_l=(cx-76*sc,feet-48*sc),an_r=(cx+76*sc,feet-48*sc))
    elif "crawling" in s.name:
        J.update(head_c=(cx+165,feet-195),hr=60,neck=(cx+100,feet-175),sh_l=(cx+78,feet-155),
          sh_r=(cx+120,feet-150),el_l=(cx+66,feet-72),el_r=(cx+140,feet-72),wr_l=(cx+58,feet-8),
          wr_r=(cx+160,feet-8),hip_l=(cx-115,feet-155),hip_r=(cx-84,feet-145),hips=(cx-100,feet-150),
          kn_l=(cx-168,feet-62),kn_r=(cx-126,feet-57),an_l=(cx-214,feet-12),an_r=(cx-172,feet-10),sw=72,hw=62)
    else:
        J.update(kn_l=(cx-hw*.62,(hip_y+feet)/2),kn_r=(cx+hw*.62,(hip_y+feet)/2),
                 an_l=(cx-hw*.7,feet-28*sc),an_r=(cx+hw*.7,feet-28*sc))
    return J

# ---------- drawing primitives (original vector shapes) ----------
def poly(d,pts,fill,rim,w=6):
    d.polygon(pts,fill=fill); d.line(pts+[pts[0]],fill=rim,width=w,joint="curve")
def ell(d,box,fill,rim,w=6): d.ellipse(box,fill=fill,outline=rim,width=w)
def limb(d,a,b,w1,w2,fill,rim):
    """Tapered anime limb with shading stripe."""
    dx,dy=b[0]-a[0],b[1]-a[1]; L=max(math.hypot(dx,dy),1); nx,ny=-dy/L,dx/L
    pts=[(a[0]+nx*w1/2,a[1]+ny*w1/2),(b[0]+nx*w2/2,b[1]+ny*w2/2),
         (b[0]-nx*w2/2,b[1]-ny*w2/2),(a[0]-nx*w1/2,a[1]-ny*w1/2)]
    poly(d,pts,fill,rim,6)
    for p,w in((a,w1),(b,w2)): ell(d,[p[0]-w/2,p[1]-w/2,p[0]+w/2,p[1]+w/2],fill,fill,2)
    d.line([(a[0]+nx*w1*.22,a[1]+ny*w1*.22),(b[0]+nx*w2*.22,b[1]+ny*w2*.22)],fill=shade(fill,.62),width=max(4,int(w2*.28)))
    d.line([(a[0]-nx*w1*.3,a[1]-ny*w1*.3),(b[0]-nx*w2*.3,b[1]-ny*w2*.3)],fill=rim,width=4)
def curve_pts(p0,p1,p2,n=14):
    return [((1-t)**2*p0[0]+2*(1-t)*t*p1[0]+t*t*p2[0],(1-t)**2*p0[1]+2*(1-t)*t*p1[1]+t*t*p2[1]) for t in [i/n for i in range(n+1)]]

def draw(s,layer,cx=350,feet=978,sc=1.0):
    im=Image.new("RGBA",(W,H),(0,0,0,0)); d=ImageDraw.Draw(im)
    J=joints(s,cx,feet,sc); n=s.name; rim=s.rim
    def want(*names): return layer=="trunk" and "trunk" in names or layer in names
    if want("trunk","cloth","torso","hips","head") or layer.startswith(("thigh","shin","foot")):
        if "crawling" in n:
            if want("trunk","torso","hips","cloth"): limb(d,(cx-125,feet-155),(cx+85,feet-170),118,96,s.cloth,rim)
            if want("trunk","head"):
                hc,hr=J["head_c"],J["hr"]; ell(d,[hc[0]-hr,hc[1]-hr,hc[0]+hr,hc[1]+hr*1.05],s.skin,rim)
                d.arc([hc[0]-hr,hc[1]-hr-8,hc[0]+hr,hc[1]+24],180,350,fill=s.hair,width=22)
            for side in("l","r"):
                nm="left" if side=="l" else "right"
                if want("trunk",f"thigh_{nm}"): limb(d,J[f"hip_{side}"],J[f"kn_{side}"],48,38,s.cloth2,rim)
                if want("trunk",f"shin_{nm}"): limb(d,J[f"kn_{side}"],J[f"an_{side}"],36,26,s.skin,rim)
                if want("trunk",f"foot_{nm}"):
                    a=J[f"an_{side}"]; ell(d,[a[0]-28,a[1]-15,a[0]+28,a[1]+17],s.skin,rim,5)
        else:
            sw,hw=J["sw"],J["hw"]; sh_y,hip_y=J["sh_l"][1],J["hips"][1]; hx=s.hunch*.6*sc
            # cape / gown behind
            if want("trunk","torso") and any(k in n for k in("king","bride","witch","monk")):
                poly(d,curve_pts((cx-sw+hx,sh_y),(cx-sw-95*sc,(sh_y+feet)/2),(cx-sw-70*sc,feet-16*sc))+
                       curve_pts((cx-sw-70*sc,feet-16*sc),(cx,feet+6*sc),(cx+sw+70*sc,feet-16*sc))+
                       curve_pts((cx+sw+70*sc,feet-16*sc),(cx+sw+95*sc,(sh_y+feet)/2),(cx+sw+hx,sh_y)),
                     C(0,0,.92,.55) if "bride" in n else shade(s.cloth2,.55),rim,5)
            # legs: tapered pants / skin, crease line, boots
            for side,nm in(("l","left"),("r","right")):
                prost="prosthetic" in n and side=="r"
                bare=s.dress or any(k in n for k in("runner","swimmer","sumo","ballerina","dancer"))
                if want("trunk",f"thigh_{nm}"): limb(d,J[f"hip_{side}"],J[f"kn_{side}"],76*s.wid*sc,54*s.wid*sc,s.skin if bare else s.cloth2,rim)
                if want("trunk",f"shin_{nm}"):
                    limb(d,J[f"kn_{side}"],J[f"an_{side}"],(30 if prost else 52*s.wid)*sc,(22 if prost else 36*s.wid)*sc,
                         C(0,0,.6) if prost else (s.skin if bare else s.cloth2),rim)
                    if not bare: d.line([J[f"kn_{side}"],J[f"an_{side}"]],fill=shade(s.cloth2,.6),width=5)
                if want("trunk",f"foot_{nm}"):
                    a=J[f"an_{side}"]
                    poly(d,[(a[0]-26*sc,a[1]+24*sc),(a[0]+52*sc,a[1]+24*sc),(a[0]+56*sc,a[1]+4*sc),
                            (a[0]+18*sc,a[1]-6*sc),(a[0]-14*sc,a[1]-16*sc)],s.dark,rim)
                    d.line([(a[0]-26*sc,a[1]+24*sc),(a[0]+52*sc,a[1]+24*sc)],fill=rim,width=7)
            # torso: tapered waist, chest shade, collar, folds, belt
            if want("trunk","torso"):
                poly(d,[(cx-24*sc+hx,sh_y-62*sc),(cx+24*sc+hx,sh_y-62*sc),(cx+22*sc+hx,sh_y+4*sc),(cx-22*sc+hx,sh_y+4*sc)],s.skin2,rim,4)
                waist=hw*.78+s.belly*.4*sc
                pts=curve_pts((cx-sw+hx,sh_y+8*sc),(cx-sw*.98+hx,sh_y+90*sc),(cx-waist,hip_y-40*sc))+\
                    [(cx-waist-6*sc,hip_y+36*sc),(cx+waist+6*sc+s.belly*.5*sc,hip_y+36*sc)]+\
                    curve_pts((cx+waist,hip_y-40*sc),(cx+sw*.98+hx,sh_y+90*sc),(cx+sw+hx,sh_y+8*sc))+\
                    [(cx+sw*.7+hx,sh_y-26*sc),(cx-sw*.7+hx,sh_y-26*sc)]
                poly(d,pts,s.cloth,rim,7)
                poly(d,[(cx+hx,sh_y-24*sc),(cx+sw*.82+hx,sh_y+16*sc),(cx+waist*.9,hip_y+30*sc),(cx+hx,hip_y+30*sc)],shade(s.cloth,.72),shade(s.cloth,.72),2)
                for fx in(-.55,-.25,.3,.6):  # clothing folds
                    d.line(curve_pts((cx+sw*fx+hx,sh_y+40*sc),(cx+sw*fx*.8+hx,(sh_y+hip_y)/2),(cx+waist*fx,hip_y+24*sc)),fill=shade(s.cloth,.55),width=5)
                poly(d,[(cx-36*sc+hx,sh_y-26*sc),(cx+36*sc+hx,sh_y-26*sc),(cx+hx,sh_y+42*sc)],s.dark,rim,5)  # V collar
                d.line([(cx-waist-4*sc,hip_y+8*sc),(cx+waist+4*sc+s.belly*.5*sc,hip_y+8*sc)],fill=rim,width=int(9*sc))
                ell(d,[cx-16*sc,hip_y-6*sc,cx+16*sc,hip_y+22*sc],C(.13,.9,.95),rim,4)  # buckle
                if s.belly: ell(d,[cx-hw*.98,hip_y-150*sc,cx+hw*.98+s.belly*1.2*sc,hip_y+60*sc],s.cloth,rim)
                if "suit" in n or "doctor" in n:
                    poly(d,[(cx-40*sc+hx,sh_y-10*sc),(cx+40*sc+hx,sh_y-10*sc),(cx,hip_y+30*sc)],C(0,0,.88) if "doctor" in n else s.dark,rim,5)
                    if "suit" in n: poly(d,[(cx-11*sc+hx,sh_y+6*sc),(cx+11*sc+hx,sh_y+6*sc),(cx+hx,sh_y+120*sc)],rim,rim,3)
                if "doctor" in n:
                    d.line([(cx-58*sc,sh_y+74*sc),(cx-22*sc,sh_y+74*sc)],fill=(255,60,60,255),width=int(14*sc))
                    d.line([(cx-40*sc,sh_y+56*sc),(cx-40*sc,sh_y+92*sc)],fill=(255,60,60,255),width=int(14*sc))
                if "backpack" in n:
                    poly(d,[(cx-sw-52*sc,sh_y+8*sc),(cx-sw+8*sc,sh_y+8*sc),(cx-sw+8*sc,hip_y+10*sc),(cx-sw-52*sc,hip_y+10*sc)],s.cloth2,rim)
                    d.line([(cx-sw-52*sc,sh_y+70*sc),(cx-sw+8*sc,sh_y+70*sc)],fill=rim,width=6)
                if "astronaut" in n:
                    poly(d,[(cx-56*sc,sh_y+48*sc),(cx+56*sc,sh_y+48*sc),(cx+56*sc,sh_y+146*sc),(cx-56*sc,sh_y+146*sc)],C(0,0,.82),rim,5)
                    for i,c in enumerate([(255,80,80,255),(80,255,140,255),(90,170,255,255)]):
                        ell(d,[cx-40*sc+i*32*sc,sh_y+80*sc,cx-16*sc+i*32*sc,sh_y+104*sc],c,rim,3)
                if "soldier" in n:
                    for i in range(3): d.line([(cx-sw*.6+hx,sh_y+(60+i*44)*sc),(cx+sw*.6+hx,sh_y+(60+i*44)*sc)],fill=shade(s.cloth,.55),width=7)
            if want("trunk","hips"):
                poly(d,[(cx-hw-10*sc,hip_y-26*sc),(cx+hw+10*sc,hip_y-26*sc),(cx+hw,hip_y+64*sc),(cx-hw,hip_y+64*sc)],s.cloth2,rim)
            if want("trunk","cloth"):
                if s.dress:
                    hem=feet-(310 if any(k in n for k in("ballerina","dancer")) else 135)*sc
                    flare=(165 if any(k in n for k in("ballerina","dancer")) else 128)*s.wid*sc
                    pts=curve_pts((cx-hw,hip_y-12*sc),(cx-flare*.8,(hip_y+hem)/2),(cx-flare,hem))
                    for i in range(9):  # frilled hem
                        x=cx-flare+2*flare*i/8; pts.append((x,hem+(20 if i%2 else -4)*sc))
                    pts+=curve_pts((cx+flare,hem),(cx+flare*.8,(hip_y+hem)/2),(cx+hw,hip_y-12*sc))
                    poly(d,pts,s.cloth2,rim,7)
                    for fx in(-.6,-.3,0,.3,.6):
                        d.line(curve_pts((cx+hw*fx,hip_y),(cx+flare*fx*.9,(hip_y+hem)/2),(cx+flare*fx,hem-8*sc)),fill=shade(s.cloth2,.55),width=5)
                elif "sumo" in n:
                    poly(d,[(cx-hw-18*sc,hip_y-32*sc),(cx+hw+18*sc,hip_y-32*sc),(cx+hw,hip_y+60*sc),(cx-hw,hip_y+60*sc)],C(0,0,.88),rim)
                else:
                    poly(d,[(cx-hw-8*sc,hip_y-22*sc),(cx+hw+8*sc,hip_y-22*sc),(cx+hw,hip_y+96*sc),(cx-hw,hip_y+96*sc)],s.cloth2,rim)
                    d.line([(cx-hw-8*sc,hip_y-22*sc),(cx+hw+8*sc,hip_y-22*sc)],fill=rim,width=int(8*sc))
                    d.line([(cx,hip_y-16*sc),(cx,hip_y+92*sc)],fill=shade(s.cloth2,.55),width=5)
            # head: jaw-shaped faceless face, spiky/long hair, hats
            if want("trunk","head"):
                hc,hr=J["head_c"],J["hr"]
                if "astronaut" in n:
                    ell(d,[hc[0]-hr-28*sc,hc[1]-hr-28*sc,hc[0]+hr+28*sc,hc[1]+hr+28*sc],C(.55,.35,.8),rim,9)
                    ell(d,[hc[0]-hr+6*sc,hc[1]-hr+14*sc,hc[0]+hr-6*sc,hc[1]+hr-2*sc],s.skin,rim,5)
                    d.arc([hc[0]-hr,hc[1]-hr,hc[0]+hr*.4,hc[1]+hr*.4],180,300,fill=(255,255,255,200),width=9)
                else:
                    face=[(hc[0]-hr*.82,hc[1]-hr*.55),(hc[0]-hr*.88,hc[1]+hr*.25),(hc[0]-hr*.45,hc[1]+hr*.92),
                          (hc[0],hc[1]+hr*1.12),(hc[0]+hr*.45,hc[1]+hr*.92),(hc[0]+hr*.88,hc[1]+hr*.25),(hc[0]+hr*.82,hc[1]-hr*.55),
                          (hc[0]+hr*.4,hc[1]-hr*.95),(hc[0]-hr*.4,hc[1]-hr*.95)]
                    poly(d,face,s.skin,rim,6)
                    poly(d,[(hc[0],hc[1]-hr*.9),(hc[0]+hr*.82,hc[1]-hr*.55),(hc[0]+hr*.88,hc[1]+hr*.25),
                            (hc[0]+hr*.45,hc[1]+hr*.92),(hc[0],hc[1]+hr*1.12)],s.skin2,s.skin2,2)
                    bald=any(k in n for k in("monk","sumo","elder","old","grandmother","baby"))
                    if not bald:
                        spikes=[]
                        for i in range(9):
                            t=i/8; ang=math.pi*(1-t)
                            spikes.append((hc[0]+math.cos(ang)*hr*1.02,hc[1]-math.sin(ang)*hr*.92-hr*.12))
                            if i<8:
                                ang2=math.pi*(1-(t+1/16))
                                spikes.append((hc[0]+math.cos(ang2)*hr*.8,hc[1]-math.sin(ang2)*hr*.72-hr*.05))
                        poly(d,spikes+[(hc[0]+hr*.9,hc[1]+hr*.15),(hc[0]+hr*.55,hc[1]-hr*.28),
                                       (hc[0]+hr*.2,hc[1]+hr*.02),(hc[0]-hr*.15,hc[1]-hr*.3),
                                       (hc[0]-hr*.5,hc[1]+hr*.05),(hc[0]-hr*.9,hc[1]+hr*.15)],s.hair,rim,6)
                        for i in range(4):  # hair shine strands
                            x=hc[0]-hr*.6+i*hr*.4
                            d.line(curve_pts((x,hc[1]-hr*.95),(x+14*sc,hc[1]-hr*.6),(x+6*sc,hc[1]-hr*.3)),fill=s.hair2,width=6)
                        if s.fem:
                            for sg in(-1,1):
                                poly(d,curve_pts((hc[0]+sg*hr*.85,hc[1]-hr*.4),(hc[0]+sg*hr*1.12,hc[1]+hr*.8),(hc[0]+sg*hr*.92,hc[1]+hr*2.0))+
                                       [(hc[0]+sg*hr*.55,hc[1]+hr*1.75)]+
                                       curve_pts((hc[0]+sg*hr*.6,hc[1]+hr*.7),(hc[0]+sg*hr*.62,hc[1]),(hc[0]+sg*hr*.7,hc[1]-hr*.4)),s.hair,rim,5)
                        if "clown" in n:
                            for dx in(-hr,0,hr): ell(d,[hc[0]+dx-32*sc,hc[1]-hr-38*sc,hc[0]+dx+32*sc,hc[1]-hr+26*sc],rim,rim,5)
                        if any(k in n for k in("ballerina","dancer","grandmother")):
                            ell(d,[hc[0]-28*sc,hc[1]-hr-48*sc,hc[0]+28*sc,hc[1]-hr+8*sc],s.hair,rim,5)
                    hat_y=hc[1]-hr*.8
                    if "chef" in n:
                        poly(d,[(hc[0]-hr*.82,hat_y+18*sc),(hc[0]+hr*.82,hat_y+18*sc),(hc[0]+hr*.82,hat_y-56*sc),(hc[0]-hr*.82,hat_y-56*sc)],C(0,0,.94),rim)
                        ell(d,[hc[0]-hr*1.02,hat_y-100*sc,hc[0]+hr*1.02,hat_y-32*sc],C(0,0,.94),rim)
                    elif "witch" in n:
                        poly(d,[(hc[0]-hr*.78,hat_y+12*sc),(hc[0]+hr*.78,hat_y+12*sc),(hc[0]+18*sc,hat_y-158*sc)],s.dark,rim)
                        ell(d,[hc[0]-hr*1.4,hat_y-6*sc,hc[0]+hr*1.4,hat_y+24*sc],s.dark,rim)
                    elif "king" in n:
                        pts=[(hc[0]-hr*.88,hat_y+24*sc)]
                        for i in range(5): pts.append((hc[0]-hr*.88+i*hr*.44,hat_y-(56 if i%2==0 else 16)*sc))
                        pts.append((hc[0]+hr*.88,hat_y+24*sc)); poly(d,pts,C(.13,.92,.97),rim)
                        for i in range(3): ell(d,[hc[0]-hr*.5+i*hr*.5-9*sc,hat_y-2*sc,hc[0]-hr*.5+i*hr*.5+9*sc,hat_y+16*sc],rim,rim,3)
                    elif "pirate" in n:
                        d.pieslice([hc[0]-hr*1.3,hat_y-60*sc,hc[0]+hr*1.3,hat_y+46*sc],180,360,fill=s.dark,outline=rim,width=6)
                        ell(d,[hc[0]-19*sc,hat_y-46*sc,hc[0]+19*sc,hat_y-8*sc],C(0,0,.92),rim,4)
                    elif "farmer" in n or "skateboard" in n:
                        ell(d,[hc[0]-hr*1.45,hat_y-8*sc,hc[0]+hr*1.45,hat_y+22*sc],C(.12,.72,.58),rim)
                        d.pieslice([hc[0]-hr*.78,hat_y-54*sc,hc[0]+hr*.78,hat_y+18*sc],180,360,fill=C(.12,.72,.58),outline=rim,width=6)
                    elif "soldier" in n:
                        d.pieslice([hc[0]-hr*1.1,hat_y-42*sc,hc[0]+hr*1.1,hat_y+60*sc],180,360,fill=C(.3,.52,.32),outline=rim,width=6)
                    elif "swimmer" in n:
                        d.pieslice([hc[0]-hr,hc[1]-hr-8*sc,hc[0]+hr,hc[1]+hr*.7],180,360,fill=rim,outline=rim,width=6)
                    elif "bride" in n:
                        ell(d,[hc[0]-hr*.92,hat_y-32*sc,hc[0]+hr*.92,hat_y+18*sc],C(0,0,.96),rim)
            if layer=="trunk":
                if "wheelchair" in n:
                    for side in("l","r"):
                        limb(d,J[f"hip_{side}"],J[f"kn_{side}"],66*sc,52*sc,s.cloth2,rim)
                        limb(d,J[f"kn_{side}"],J[f"an_{side}"],50*sc,38*sc,s.cloth2,rim)
                    for dx in(-122,122):
                        ell(d,[cx+dx*sc-108*sc,feet-218*sc,cx+dx*sc+108*sc,feet-4*sc],(0,0,0,0),rim,12)
                        for a in range(0,360,45):
                            d.line([(cx+dx*sc,feet-111*sc),(cx+dx*sc+math.cos(math.radians(a))*104*sc,feet-111*sc+math.sin(math.radians(a))*104*sc)],fill=rim,width=5)
                    poly(d,[(cx-hw-32*sc,hip_y+42*sc),(cx+hw+32*sc,hip_y+42*sc),(cx+hw+32*sc,hip_y+76*sc),(cx-hw-32*sc,hip_y+76*sc)],s.dark,rim)
                if "cane" in n or "elder-hunched" in n:
                    x=J["wr_r"][0]+6; d.line([(x,J["wr_r"][1]-8),(x,feet)],fill=rim,width=int(11*sc))
                    d.arc([x-2,J["wr_r"][1]-60*sc,x+54*sc,J["wr_r"][1]-4],180,360,fill=rim,width=int(11*sc))
                if "crutches" in n:
                    for side in("l","r"):
                        x=J[f"wr_{side}"][0]; d.line([(x,J[f"sh_{side}"][1]+32*sc),(x,feet)],fill=rim,width=int(10*sc))
                        d.line([(x-32*sc,J[f"sh_{side}"][1]+32*sc),(x+32*sc,J[f"sh_{side}"][1]+32*sc)],fill=rim,width=int(10*sc))
                if "walker" in n:
                    for dx in(-124,124): d.line([(cx+dx*sc,hip_y-42*sc),(cx+dx*sc,feet)],fill=rim,width=int(10*sc))
                    d.line([(cx-124*sc,hip_y-42*sc),(cx+124*sc,hip_y-42*sc)],fill=rim,width=int(10*sc))
                if "skateboard" in n:
                    poly(d,[(cx-155*sc,feet+2),(cx+155*sc,feet+2),(cx+142*sc,feet-18*sc),(cx-142*sc,feet-18*sc)],s.cloth2,rim)
                    for dx in(-98,98): ell(d,[cx+dx*sc-18*sc,feet-2,cx+dx*sc+18*sc,feet+34*sc],s.dark,rim,5)
                if "ball-man" in n or "basketball" in n:
                    bx,by,br=cx+158*sc,hip_y+32*sc,80*sc
                    ell(d,[bx-br,by-br,bx+br,by+br],s.cloth2,rim,8)
                    d.arc([bx-br,by-br*.45,bx+br,by+br*.45],0,360,fill=rim,width=5)
                    d.arc([bx-br*.45,by-br,bx+br*.45,by+br],0,360,fill=rim,width=5)
                for side in("l","r"):  # shoulder caps
                    p=J[f"sh_{side}"]; r=36*s.wid*sc
                    ell(d,[p[0]-r,p[1]-r,p[0]+r,p[1]+r],s.cloth,s.cloth,2)
    for side,nm in(("l","left"),("r","right")):
        if layer not in(f"arm_{nm}",f"upper_arm_{nm}",f"forearm_{nm}",f"hand_{nm}","weapon"): continue
        aw=(82 if any(k in n for k in("muscular","bodybuilder","sumo","boxer")) else 62)*min(s.wid,1.3)*sc
        if layer in(f"arm_{nm}",f"upper_arm_{nm}"): limb(d,J[f"sh_{side}"],J[f"el_{side}"],aw,aw*.78,s.cloth,rim)
        if layer in(f"arm_{nm}",f"forearm_{nm}"): limb(d,J[f"el_{side}"],J[f"wr_{side}"],aw*.72,aw*.52,s.skin,rim)
        if layer in(f"arm_{nm}",f"hand_{nm}"):
            p=J[f"wr_{side}"]; r=(52 if "boxer" in n else 32)*sc
            ell(d,[p[0]-r,p[1]-r*.4,p[0]+r,p[1]+r*1.55],rim if "boxer" in n else s.skin,rim,6)
            if "boxer" not in n:
                for i in range(3): d.line([(p[0]-r*.5+i*r*.5,p[1]+r*.9),(p[0]-r*.5+i*r*.5,p[1]+r*1.4)],fill=s.skin2,width=5)
        if side=="r" and layer in("arm_right","weapon") and any(k in n for k in("duelist","pirate","soldier","king")):
            p=J["wr_r"]; tip=(p[0]+192*sc,p[1]+124*sc)
            poly(d,[(p[0]-7*sc,p[1]+7*sc),(tip[0],tip[1]),(p[0]+9*sc,p[1]-9*sc)],C(0,0,.92),rim,4)
            d.line([(p[0]-10*sc,p[1]+28*sc),(p[0]+32*sc,p[1]-18*sc)],fill=C(.13,.9,.95),width=int(11*sc))
    # neon glow: blurred rim copy under the drawing
    glow=Image.new("RGBA",(W,H),(0,0,0,0)); ga=im.getchannel("A").filter(ImageFilter.GaussianBlur(9))
    glow.paste(Image.new("RGBA",(W,H),s.rim[:3]+(110,)),(0,0),ga); glow.alpha_composite(im)
    return glow,J

PARTS=[("upper_arm_left",1),("forearm_left",2),("hand_left",3),("cloth",4),("thigh_left",5),
 ("shin_left",6),("foot_left",7),("thigh_right",8),("shin_right",9),("foot_right",10),
 ("hips",11),("torso",12),("upper_arm_right",13),("forearm_right",14),("hand_right",15),("head",16)]
PIVOT={"upper_arm_left":"sh_l","forearm_left":"el_l","hand_left":"wr_l","cloth":"hips",
 "thigh_left":"hip_l","shin_left":"kn_l","foot_left":"an_l","thigh_right":"hip_r","shin_right":"kn_r",
 "foot_right":"an_r","hips":"hips","torso":"neck","upper_arm_right":"sh_r","forearm_right":"el_r",
 "hand_right":"wr_r","head":"neck","weapon":"wr_r"}
def bbox(im):
    b=im.getchannel("A").getbbox()
    return [round(b[0]/W,4),round(b[1]/H,4),round(b[2]/W,4),round(b[3]/H,4)] if b else None

def main():
    if os.path.isdir(ROOT): shutil.rmtree(ROOT)   # old models deleted completely
    os.makedirs(ROOT)
    for i,name in enumerate(NAMES):
        s=S(name,i); dst=os.path.join(ROOT,name); os.makedirs(os.path.join(dst,"parts"))
        def render(layer):
            if "twins" in name:
                base=Image.new("RGBA",(W,H),(0,0,0,0))
                for cx in(215,485): base.alpha_composite(draw(s,layer,cx=cx,feet=978,sc=.78)[0])
                return base
            return draw(s,layer)[0]
        layers={l:render(l) for l in("trunk","arm_left","arm_right")}
        _,J=draw(s,"trunk")
        body=Image.new("RGBA",(W,H),(0,0,0,0))
        for l in("arm_left","trunk","arm_right"): body.alpha_composite(layers[l])
        body.save(os.path.join(dst,"body.png"))
        for l,im in layers.items(): im.save(os.path.join(dst,f"{l}.png"))
        parts=[]; plist=PARTS+([("weapon",20)] if any(k in name for k in("duelist","pirate","soldier","king")) else [])
        for pname,z in plist:
            im=render(pname); im.save(os.path.join(dst,"parts",f"{pname}.png"))
            pv=J[PIVOT[pname]]
            parts.append({"name":pname,"file":f"parts/{pname}.png","z":z,
              "pivot":[round(pv[0]/W,4),round(pv[1]/H,4)],"bbox":bbox(im),"empty":bbox(im) is None})
        json.dump({"name":name,"format":"neon-model/1","canvas":{"width":W,"height":H},"style":"front",
          "rim_color":list(s.rim[:3]),"parts":parts,"face_anchor":None,"faceless":True,"layered":True,
          "arms":"free","motion":[0.9,0.9,0.8,0.5],"reach":[1,1,0.8,0.5],
          "notes":"Drawn from scratch 2026-12-28: original procedural anime/neon vector shapes, old models deleted completely, no old pixels/source, faceless, layered trunk + free arms."},
          open(os.path.join(dst,"model.json"),"w"),indent=1)
    print("models",len(NAMES))
if __name__=="__main__": main()
