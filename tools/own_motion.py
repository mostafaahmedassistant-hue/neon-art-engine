#!/usr/bin/env python3
"""One hand-tuned looping movement per model, written into each model.json ("own").
Edit a row and run `python3 tools/own_motion.py` again; no rebuild is needed.
period = seconds per loop; sway/bounce/breath/arm/flow/lift are fractions of the height; nod is degrees."""
import json, os
KEYS = "period sway bounce breath nod arm flow lift".split()
T = {
 # model                     period sway   bounce breath nod  arm    flow   lift   idea
 "blue-duelist":            (3.2, .010, .010, .016, 2.0, .007, .012, 0, "calm guard, cloth in wind"),
 "red-duelist":             (2.6, .013, .012, .018, 2.5, .009, .014, 0, "restless guard"),
 "sheet04-01-thin-tall":    (3.6, .016, .006, .012, 3.5, .010, .009, 0, "lazy tall sway"),
 "sheet04-02-fat":          (3.4, .014, .014, .030, 1.5, .006, .003, 0, "heavy breathing, weight shift"),
 "sheet04-03-muscular-tall":(3.0, .008, .008, .028, 1.5, .006, .008, 0, "chest-first breathing"),
 "sheet04-04-child":        (1.6, .012, .028, .012, 4.0, .012, .004, 0, "eager little bounce"),
 "sheet04-05-slim-woman":   (3.4, .018, .006, .012, 3.0, .010, .016, 0, "graceful hip sway"),
 "sheet04-06-curvy-woman":  (2.8, .020, .009, .014, 3.0, .011, .012, 0, "confident sway"),
 "sheet04-07-elder-hunched":(4.6, .008, .008, .012, 2.0, .004, .009, 0, "slow old breathing"),
 "sheet04-08-stocky-muscular":(2.4, .010, .016, .024, 2.0, .008, .003, 0, "warming up"),
 "sheet05-01-pregnant":     (4.0, .012, .005, .022, 2.0, .006, .009, 0, "gentle rocking"),
 "sheet05-02-wheelchair":   (3.6, .006, .000, .016, 3.0, .008, .000, 0, "upper body only"),
 "sheet05-03-tall-dress":   (4.2, .012, .004, .010, 2.0, .006, .018, 0, "flowing dress"),
 "sheet05-04-short-fat":    (2.2, .016, .022, .028, 3.0, .009, .003, 0, "jolly wobble"),
 "sheet05-05-runner":       (1.3, .008, .030, .018, 2.0, .012, .000, 0, "bouncing on toes"),
 "sheet05-06-average-man":  (3.2, .011, .008, .016, 3.0, .008, .004, 0, "relaxed idle"),
 "sheet05-07-backpack-girl":(2.4, .014, .016, .012, 4.0, .009, .010, 0, "cheerful rocking"),
 "sheet05-08-muscular":     (2.8, .009, .012, .026, 1.5, .007, .006, 0, "power breathing"),
 "sheet05-09-hunched-belly":(4.0, .012, .012, .026, 3.0, .006, .002, 0, "tired slump"),
 "sheet05-10-toddler":      (1.4, .024, .024, .012, 6.0, .014, .003, 0, "wobbly toddler"),
 "sheet06-01-sumo":         (3.0, .022, .026, .028, 1.0, .008, .003, 0, "stamp from side to side"),
 "sheet06-02-ballerina":    (2.4, .016, .006, .008, 4.0, .014, .010, .018, "rise on pointe"),
 "sheet06-03-basketball-tall":(1.5, .010, .026, .016, 3.0, .014, .002, 0, "dribble rhythm"),
 "sheet06-04-grandmother":  (4.8, .010, .004, .012, 3.0, .004, .007, 0, "soft slow rock"),
 "sheet06-05-bodybuilder-woman":(2.6, .009, .012, .032, 2.0, .008, .008, 0, "flex breathing"),
 "sheet06-06-slouch-teen":  (4.4, .018, .006, .012, 5.0, .006, .003, 0, "bored slouch"),
 "sheet06-07-crutches":     (3.8, .007, .004, .016, 3.0, .000, .003, 0, "breathing on crutches"),
 "sheet06-08-robe-woman":   (4.4, .008, .003, .012, 2.0, .005, .019, .008, "floating robe"),
 "sheet06-09-dwarf":        (2.8, .012, .016, .028, 2.0, .007, .007, 0, "sturdy rocking"),
 "sheet06-10-big-round-head":(2.2, .014, .016, .010, 7.0, .009, .007, 0, "curious head tilt"),
 "sheet07-01-boxer":        (1.0, .016, .024, .016, 3.0, .016, .002, 0, "quick guard bounce"),
 "sheet07-02-thin-old-cane":(5.0, .007, .004, .012, 3.0, .000, .008, 0, "leaning on cane"),
 "sheet07-03-fat-tall":     (3.8, .016, .010, .028, 2.0, .007, .003, 0, "slow big sway"),
 "sheet07-04-small-girl":   (1.8, .020, .022, .010, 6.0, .012, .014, 0, "playful swing"),
 "sheet07-05-swimmer-woman":(2.6, .010, .008, .024, 2.5, .012, .006, 0, "loosening shoulders"),
 "sheet07-06-prosthetic-man":(3.4, .008, .006, .016, 2.5, .008, .006, 0, "steady stance"),
 "sheet07-07-short-fat-round":(1.9, .020, .026, .024, 3.0, .009, .002, 0, "roly-poly"),
 "sheet07-08-broad-hips-woman":(3.0, .022, .008, .014, 2.5, .010, .012, 0, "hip swing"),
 "sheet07-09-lanky-man":    (2.9, .020, .012, .010, 5.0, .015, .009, 0, "loose limbs"),
 "sheet07-10-baby-crawling":(1.6, .006, .030, .020, 6.0, .012, .002, 0, "baby rocking"),
 "sheet08-01-chef":         (2.0, .010, .014, .016, 4.0, .012, .004, 0, "busy chef"),
 "sheet08-02-doctor":       (3.6, .007, .005, .016, 3.5, .007, .009, 0, "attentive nod"),
 "sheet08-03-farmer":       (3.2, .012, .010, .018, 2.5, .008, .004, 0, "easy rocking"),
 "sheet08-04-bride":        (4.6, .009, .003, .009, 2.5, .004, .017, 0, "veil and train drifting"),
 "sheet08-05-soldier":      (3.8, .003, .004, .022, 1.0, .003, .002, 0, "at attention"),
 "sheet08-06-monk":         (5.4, .003, .000, .020, 1.5, .002, .008, .014, "meditating float"),
 "sheet08-07-clown":        (1.5, .024, .024, .012, 7.0, .015, .010, 0, "silly bobbing"),
 "sheet08-08-astronaut":    (5.0, .014, .002, .012, 2.0, .010, .000, .028, "weightless float"),
 "sheet08-09-witch":        (3.6, .010, .003, .010, 4.0, .008, .019, .016, "hovering"),
 "sheet08-10-king":         (4.4, .006, .004, .018, 2.0, .004, .016, 0, "regal, cape moving"),
 "sheet09-01-pirate":       (2.8, .022, .006, .014, 4.0, .009, .014, 0, "deck roll"),
 "sheet09-02-dancer":       (2.0, .022, .016, .010, 5.0, .016, .019, .012, "dance sway"),
 "sheet09-03-ball-man":     (1.8, .024, .034, .020, 3.0, .008, .003, 0, "bouncy ball"),
 "sheet09-04-twins":        (2.2, .016, .016, .010, 0.0, .008, .008, 0, "mirrored sway"),
 "sheet09-05-giant":        (5.0, .010, .010, .030, 1.5, .006, .008, 0, "huge slow breaths"),
 "sheet09-06-tiny-woman":   (1.7, .018, .020, .010, 5.0, .011, .016, 0, "light skipping"),
 "sheet09-07-suit-man":     (3.4, .008, .005, .014, 2.5, .006, .002, 0, "composed"),
 "sheet09-08-suit-woman":   (3.0, .012, .006, .012, 3.0, .007, .010, 0, "composed weight shift"),
 "sheet09-09-walker-elder": (5.0, .005, .005, .012, 3.0, .000, .005, 0, "resting on walker"),
 "sheet09-10-skateboard-youth":(2.0, .014, .020, .012, 5.0, .008, .004, 0, "tapping to music"),
}
root = os.path.join(os.path.dirname(__file__), "..", "assets2d", "models")
have = sorted(n for n in os.listdir(root) if os.path.isfile(f"{root}/{n}/model.json"))
missing = [n for n in have if n not in T]
if missing: print("no row yet (engine uses a gentle default):", missing)
for n in have:
    if n not in T: continue
    p = f"{root}/{n}/model.json"
    v = json.load(open(p, encoding="utf-8"))
    v["own"] = dict(zip(KEYS, T[n][:8]), note=T[n][8], mirror=n.endswith("twins"))
    json.dump(v, open(p, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
print(len([n for n in have if n in T]), "models written")
