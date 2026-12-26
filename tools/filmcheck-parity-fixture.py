#!/usr/bin/env python3
"""Build a shot list and its frames for the film-check parity run.

`pass` is a cut the checks should accept; `bad` is the same film with the defects
the --selftest intervals name (a 5 s static shot, a six-word caption, a mood that
breaks its rule).
"""
import json, os, sys
from PIL import Image, ImageDraw, ImageFilter

OUT = sys.argv[1] if len(sys.argv) > 1 else "/tmp/fc"
VARIANT = sys.argv[2] if len(sys.argv) > 2 else "pass"
FPS = 30

def actor(name, x, z, yaw=0.0, pose="stand", mood="calm", gesture="", move=None):
    a = {"name": name, "x": x, "z": z, "yaw": yaw, "pose": pose, "mood": mood, "gesture": gesture}
    if move:
        a["move"] = move
    return a

def cam(az=0.0, lens=(35, 40), dist=(7.0, 6.6), height=(1.15, 0.85), look=((0, 0), (0, 0)), look_y=1.2):
    return {"az": az, "lens": list(lens), "dist": list(dist), "height": list(height),
            "look": [list(look[0]), list(look[1])], "look_y": look_y}

def caption(text, t0, t1, hook=False, outro=False):
    return {"text": text, "t0": t0, "t1": t1, "words": text.split(),
            "sentences": [text], "hook": hook, "outro": outro}

def shot(sid, start, end, size, angle, hero, action, caps, camera, actors):
    return {"id": sid, "start": start, "end": end, "size": size, "angle": angle,
            "hero": hero, "action": action, "captions": caps, "cam": camera, "actors": actors}

shots = [
    # the turn: nora front, side, back (turn_proof needs all three views)
    shot("S01", 0.0, 2.0, "MS", "front", "nora", "see the parade",
         [caption("NORA SEES THE PARADE", 0.0, 2.0, hook=True)],
         cam(az=0.0, dist=(7.0, 6.6), look=((0, -0.8), (0, -0.8))),
         [actor("nora", 0.0, -0.8, yaw=0), actor("parade1", 2.2, 1.0, yaw=180),
          actor("parade2", 2.8, 0.6, yaw=180)]),
    shot("S02", 2.0, 4.0, "MS", "side", "nora", "turn to the noise",
         [caption("NORA TURNS TO LOOK", 2.0, 4.0)],
         cam(az=0.0, dist=(7.0, 6.6), look=((0, -0.8), (0, -0.8))),
         [actor("nora", 0.0, -0.8, yaw=90, mood="scared"), actor("parade1", 2.2, 1.0, yaw=180)]),
    shot("S03", 4.0, 6.0, "MS", "back", "nora", "look back at the town",
         [caption("THE PARADE IS BEHIND", 4.0, 6.0)],
         cam(az=0.0, dist=(7.0, 6.6), look=((0, -0.8), (0, -0.8))),
         [actor("nora", 0.0, -0.8, yaw=180, mood="scared"), actor("parade1", 2.2, 1.0, yaw=180)]),
    # sam runs forward
    shot("S04", 6.0, 8.0, "MS", "front", "sam", "run to the town",
         [caption("SAM RUNS TO TOWN", 6.0, 8.0)],
         cam(az=0.0, dist=(7.2, 6.8), look=((0, -1.0), (0, -1.0))),
         [actor("sam", 0.0, -1.6, yaw=0, pose="run", move=(0.0, -0.4)),
          actor("parade1", 3.0, 1.2, yaw=180)]),
    # the town backs away, mayor stern, wide
    shot("S05", 8.0, 10.0, "WS", "front", "mayor", "town backs away",
         [caption("THE TOWN BACKS AWAY", 8.0, 10.0)],
         cam(az=0.0, lens=(26, 30), dist=(10.0, 9.9), look=((0, -1.0), (0, -1.0))),
         [actor("mayor", 0.0, -1.0, yaw=0, mood="stern"),
          actor("baker", -1.4, 0.4, yaw=180, pose="walk", move=(-1.4, 2.2)),
          actor("teacher", 1.4, 0.4, yaw=180, pose="walk", move=(1.4, 2.2)),
          actor("kid", 2.4, 0.9, yaw=180, pose="walk", move=(2.4, 2.6))]),
    # sam and nora, final contrast, outro
    shot("S06", 10.0, 12.0, "MS", "front", "sam", "stand together at the end",
         [caption("EVERYTHING CHANGED", 10.0, 12.0, outro=True)],
         cam(az=0.0, dist=(6.8, 6.4), look=((0, -1.2), (0, -1.2))),
         [actor("sam", -0.7, -1.2, yaw=0, mood="happy", move=(-0.6, -1.0)),
          actor("nora", 0.7, -1.2, yaw=0, mood="happy", move=(0.6, -1.0))]),
]

proofs = [
    {"id": "P1", "type": "backward_walk", "shot": "S05", "actor": "baker", "proof_time": 9.0},
    {"id": "P2", "type": "forward_run", "shot": "S04", "actor": "sam", "proof_time": 7.0},
    {"id": "P3", "type": "final_contrast", "shot": "S06", "actor": "sam", "town_shot": "S05", "proof_time": 11.0},
]
expressions = [{"actor": "nora", "from_shot": "S01", "to_shot": "S02", "moment": "fear"}]
mute_beats = [
    {"beat": "the parade arrives", "shot": "S01", "proof": "P2"},
    {"beat": "the town backs away", "shot": "S05", "proof": "P1"},
]

if VARIANT == "bad":
    # 5 s static shot, a six-word caption, and a mood that breaks its rule
    shots[0]["end"] = 5.0
    shots[0]["cam"] = cam(az=0.0, lens=(35, 35), dist=(7.0, 7.0), look=((0, -0.8), (0, -0.8)))
    shots[0]["captions"] = [caption("NORA SEES THE WHOLE PARADE TODAY", 0.0, 5.0, hook=True)]
    for i in range(1, len(shots)):
        shots[i]["start"] += 3.0
        shots[i]["end"] += 3.0
        for c in shots[i]["captions"]:
            c["t0"] += 3.0
            c["t1"] += 3.0
    shots[4]["actors"][0]["mood"] = "happy"
    for p in proofs:
        p["proof_time"] += 3.0

data = {"fps": FPS, "duration": max(s["end"] for s in shots), "shots": shots,
        "action_proofs": proofs, "expressions": expressions, "mute_beats": mute_beats}

os.makedirs(OUT, exist_ok=True)
json.dump(data, open(os.path.join(OUT, "shot_list.json"), "w"), indent=1)

def frames(dirname, shift=0.0):
    d = os.path.join(OUT, dirname)
    os.makedirs(d, exist_ok=True)
    n = int(data["duration"] * FPS)
    for i in range(n):
        img = Image.new("RGB", (720, 1280), (176, 231, 254))
        dr = ImageDraw.Draw(img)
        for y in range(1280):
            t = y / 1280.0
            dr.line([(0, y), (720, y)], fill=(int(176 + 60 * t), int(231 - 40 * t), int(254 - 90 * t)))
        x = int(120 + (i * 1.6 + shift) % 400)
        dr.rectangle([x, 520, x + 160, 760], fill=(40, 46, 60))
        dr.rectangle([18, 880, 702, 940], fill=(250, 250, 250))
        img = img.filter(ImageFilter.GaussianBlur(1.6))
        img.save(os.path.join(d, f"f_{i:04d}.png"))

frames("frames")
frames("prev", shift=-8.0)
print("wrote", OUT, VARIANT, data["duration"], "s", int(data["duration"] * FPS), "frames")
