#!/usr/bin/env python3
"""Film-engine checks. Any FAIL exits 1 and stops delivery.

Checks 1-10 + 11-17 as first built (flicker/alias/safe-zone/continuity/
caption-timing/loop/colour). The user-specified 11-17 (overfill, face_visible,
travel, clearance, caption_cast_sync, mood, static_shot) were MISSING from
that set; they are now checks 18-24. Checks 25-27: change_proof,
check_report, check_selftest. Checks 28-35: head_in_frame, turn_proof,
hand_contact, safe_distance, shot_size_match, frozen_pose,
intersection_check, regression_check.

Usage: film_checks.py <shot_list.json> [--frames DIR] [--sheet OUT.jpg]
       [--mute-sheet OUT.jpg] [--report OUT.md] [--pre]
       [--prev-frames DIR --changes 6.5-12.5,26.5-28,...]
       [--selftest 26.5-28,41-49]
--changes: requested-edit intervals; each must differ from --prev-frames.
--selftest: intervals where the current film MUST fail; if no check fails
inside an interval the check set is broken and selftest itself FAILs.
Delivery (non --pre) without --report FAILs check_report.
--pre runs only the geometry/script checks (1-8,10 predicates) before rendering.
Full mode also measures caption pill position in pixels, builds the contact
sheet (9) and a caption-free mute sheet, and verifies proof frames exist.
"""
import argparse, json, math, pathlib, sys

SCALE = {'nora': 0.72, 'sam': 0.95, 'mayor': 1.06, 'baker': 1.0, 'teacher': 0.98,
         'kid': 0.68, 'parade1': 1.02, 'parade2': 0.97, 'parade3': 1.04, 'parade4': 0.92}
def scale(name): return SCALE.get(name, 0.95)
def height(name): return scale(name) * 2.85

def smooth(p): return p * p * (3 - 2 * p)
def lerp(a, b, p): return a + (b - a) * p

def actor_pos(shot, a, t):
    p = smooth(min(max((t - shot['start']) / max(shot['end'] - shot['start'], 1e-6), 0), 1))
    if a.get('move'):
        return (lerp(a['x'], a['move'][0], p), lerp(a['z'], a['move'][1], p))
    return (a['x'], a['z'])

def cam_at(shot, t):
    c = shot['cam']
    p = smooth(min(max((t - shot['start']) / max(shot['end'] - shot['start'], 1e-6), 0), 1))
    lens = lerp(c['lens'][0], c['lens'][1], p)
    dist = lerp(c['dist'][0], c['dist'][1], p)
    h = lerp(c['height'][0], c['height'][1], p)
    lx = lerp(c['look'][0][0], c['look'][1][0], p)
    lz = lerp(c['look'][0][1], c['look'][1][1], p)
    az = math.radians(c['az'])
    pos = (lx + dist * math.sin(az), c['look_y'] + h, lz + dist * math.cos(az))
    look = (lx, c['look_y'], lz)
    fov = 2 * math.atan(12.0 / lens)
    return pos, look, fov

def project(shot, t, pt):
    """pt=(x,y,z) -> (sx, sy, depth) in 0..1 screen space, sy down."""
    pos, look, fov = cam_at(shot, t)
    f = [look[i] - pos[i] for i in range(3)]
    fl = math.sqrt(sum(v * v for v in f)); f = [v / fl for v in f]
    r = [f[2] * 0 - 1 * f[1] * 0, 0, 0]  # placeholder replaced below
    # right = normalize(cross(f, up)) with up=(0,1,0) -> ( -f[2], 0, f[0] ) negated for RH
    # screen right = normalize(cross(f, up)), up=(0,1,0)
    r = [-f[2], 0.0, f[0]]
    rl = math.hypot(r[0], r[2]) or 1.0
    r = [r[0] / rl, 0.0, r[2] / rl]
    u = [r[1] * f[2] - r[2] * f[1], r[2] * f[0] - r[0] * f[2], r[0] * f[1] - r[1] * f[0]]
    d = [pt[i] - pos[i] for i in range(3)]
    depth = sum(d[i] * f[i] for i in range(3))
    if depth <= 0.05:
        return (None, None, depth)
    aspect = 720 / 1280
    tanv = math.tan(fov / 2)
    sx = 0.5 + (sum(d[i] * r[i] for i in range(3)) / depth) / (2 * tanv * aspect)
    sy = 0.5 - (sum(d[i] * u[i] for i in range(3)) / depth) / (2 * tanv)
    return (sx, sy, depth)

def actor_bbox(shot, a, t):
    x, z = actor_pos(shot, a, t)
    h = height(a['name'])
    _, sy_top, depth = project(shot, t, (x, h, z))
    _, sy_bot, _ = project(shot, t, (x, 0.0, z))
    sx, _, _ = project(shot, t, (x, h / 2, z))
    if sx is None:
        return None
    # width: profile narrow, front wide, by yaw vs camera azimuth
    rel = abs(math.cos(math.radians(a['yaw'] - shot['cam']['az'])))
    w_world = scale(a['name']) * (0.8 + 0.95 * rel)
    pos, look, fov = cam_at(shot, t)
    w_frac = w_world / (2 * depth * math.tan(fov / 2) * (720 / 1280))
    return dict(x0=sx - w_frac / 2, x1=sx + w_frac / 2,
                y0=min(sy_top, sy_bot), y1=max(sy_top, sy_bot), depth=depth,
                h_frac=abs(sy_bot - sy_top))

def find_actor(shot, name):
    return next((a for a in shot['actors'] if a['name'] == name), None)

def facing(a):
    y = math.radians(a['yaw'])
    return (math.sin(y), math.cos(y))  # (x,z)

def move_dir(a):
    if not a.get('move'):
        return (0.0, 0.0)
    dx, dz = a['move'][0] - a['x'], a['move'][1] - a['z']
    l = math.hypot(dx, dz) or 1.0
    return (dx / l, dz / l)

RESULTS = []
def record(name, ok, detail, when=None, times=None):
    if times is None and when:
        try:
            times = [float(str(when).rstrip('s'))]
        except ValueError:
            times = []
    RESULTS.append((name, ok, detail, when, times or []))
    tag = f" @{when}" if (when and not ok) else ''
    print(f"{'PASS' if ok else 'FAIL'} {name}{tag}: {detail}")

def parse_intervals(spec):
    out = []
    for part in (spec or '').split(','):
        part = part.strip()
        if not part:
            continue
        a, b = part.split('-', 1)
        out.append((float(a), float(b)))
    return out

def face_dot(shot, a):
    return math.cos(math.radians(a['yaw'] - shot['cam']['az']))

def clipped_area(bb):
    if not bb:
        return 0.0
    w = max(0.0, min(bb['x1'], 1.0) - max(bb['x0'], 0.0))
    h = max(0.0, min(bb['y1'], 1.0) - max(bb['y0'], 0.0))
    return w * h

def head_visible_frac(shot, name, t):
    a = find_actor(shot, name)
    if not a:
        return 0.0
    bb = actor_bbox(shot, a, t)
    if not bb or bb['y0'] < -0.02:
        return 0.0
    hy1 = bb['y0'] + 0.32 * (bb['y1'] - bb['y0'])
    others = [actor_bbox(shot, o, t) for o in shot['actors'] if o['name'] != name]
    others = [o for o in others if o and o['depth'] < bb['depth'] - 0.05]
    cov = tot = 0
    for i in range(20):
        for j in range(20):
            x = bb['x0'] + (bb['x1'] - bb['x0']) * (i + 0.5) / 20
            y = bb['y0'] + (hy1 - bb['y0']) * (j + 0.5) / 20
            tot += 1
            if any(o['x0'] <= x <= o['x1'] and o['y0'] <= y <= o['y1'] for o in others):
                cov += 1
    return 1 - cov / tot

def centre(bb):
    return ((bb['x0'] + bb['x1']) / 2, (bb['y0'] + bb['y1']) / 2)

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('shot_list')
    ap.add_argument('--frames')
    ap.add_argument('--sheet')
    ap.add_argument('--mute-sheet')
    ap.add_argument('--report')
    ap.add_argument('--pre', action='store_true')
    ap.add_argument('--prev-frames')
    ap.add_argument('--changes', help='requested-edit intervals, e.g. 6.5-12.5,26.5-28')
    ap.add_argument('--selftest', help='intervals that MUST fail, e.g. 26.5-28,41-49')
    ap.add_argument('--edited', help='edited intervals for regression_check (default: --changes)')
    args = ap.parse_args()
    data = json.load(open(args.shot_list))
    shots = data['shots']
    by_id = {s['id']: s for s in shots}

    # 1 shot_list
    bad = []
    for s in shots:
        for k in ('size', 'angle', 'hero', 'action'):
            if not s.get(k):
                bad.append(f"{s['id']} missing {k}")
        if s['end'] - s['start'] > 4.0 + 1e-6:
            bad.append(f"{s['id']} {s['end']-s['start']:.2f}s > 4s")
        if not find_actor(s, s['hero']):
            bad.append(f"{s['id']} hero {s['hero']} not in cast")
    record('1 shot_list', not bad,
           f"{len(shots)} shots, max {max(s['end']-s['start'] for s in shots):.2f}s" + (f"; {bad}" if bad else ''))

    # 2 framing_check: hero >=35% frame height at shot mid (and event proofs)
    worst = []
    for s in shots:
        if s['size'] == 'WS':
            continue  # wide shots are exempt: shot_size_match caps them instead
        t = (s['start'] + s['end']) / 2
        bb = actor_bbox(s, find_actor(s, s['hero']), t)
        worst.append((bb['h_frac'] if bb else 0, s['id']))
    worst.sort()
    record('2 framing_check', worst[0][0] >= 0.35,
           'hero height min (WS exempt) ' + ', '.join(f"{i} {v*100:.0f}%" for v, i in worst[:4]))

    # 3 occlusion_check: hero >=70% visible at mid + proof times of its shot
    def visible_frac(shot, hero_name, t):
        hero = find_actor(shot, hero_name)
        hb = actor_bbox(shot, hero, t)
        if not hb:
            return 0.0
        # grid-sample hero bbox; covered if inside a nearer actor bbox
        others = [actor_bbox(shot, a, t) for a in shot['actors'] if a['name'] != hero_name]
        others = [o for o in others if o and o['depth'] < hb['depth'] - 0.05]
        cov = tot = 0
        for i in range(20):
            for j in range(40):
                x = hb['x0'] + (hb['x1'] - hb['x0']) * (i + 0.5) / 20
                y = hb['y0'] + (hb['y1'] - hb['y0']) * (j + 0.5) / 40
                tot += 1
                if any(o['x0'] <= x <= o['x1'] and o['y0'] <= y <= o['y1'] for o in others):
                    cov += 1
        return 1 - cov / tot
    occ = []
    for s in shots:
        occ.append((visible_frac(s, s['hero'], (s['start'] + s['end']) / 2), s['id']))
    occ.sort()
    record('3 occlusion_check', occ[0][0] >= 0.70,
           'hero visible min ' + ', '.join(f"{i} {v*100:.0f}%" for v, i in occ[:4]))

    # 4 facing_check: backward walkers face opposite movement, camera side-on
    fb = []
    for s in shots:
        for a in s['actors']:
            if a['pose'] in ('walk', 'run') and a.get('move'):
                md, fc = move_dir(a), facing(a)
                dot = md[0] * fc[0] + md[1] * fc[1]
                a['_dot'] = dot
        hero = find_actor(s, s['hero'])
        if 'side' in s['angle'] and 'front' not in s['angle'] and hero.get('move'):
            md = move_dir(hero)
            # camera view dir horizontal; side-on = view perpendicular to movement
            az = math.radians(s['cam']['az'])
            view = (-math.sin(az), -math.cos(az))
            side = abs(md[0] * view[0] + md[1] * view[1])
            if side > 0.45:
                fb.append(f"{s['id']} not side-on ({side:.2f})")
    # every backward-designated proof actor must have dot < -0.8
    for pr in data['action_proofs']:
        if pr['type'] == 'backward_walk':
            a = find_actor(by_id[pr['shot']], pr['actor'])
            md, fc = move_dir(a), facing(a)
            dot = md[0] * fc[0] + md[1] * fc[1]
            if dot > -0.8:
                fb.append(f"{pr['id']} facing·move={dot:.2f}")
    record('4 facing_check', not fb, 'backward = face opposite move, side camera' + (f"; {fb}" if fb else ''))

    # 5 action_proof
    ap_bad, ap_ok = [], []
    for pr in data['action_proofs']:
        s = by_id[pr['shot']]
        a = find_actor(s, pr['actor'])
        t = pr['proof_time']
        ok, why = False, ''
        if pr['type'] == 'backward_walk':
            md, fc = move_dir(a), facing(a)
            ok = md[0] * fc[0] + md[1] * fc[1] < -0.8 and a['pose'] == 'walk'
            why = f"face·move={md[0]*fc[0]+md[1]*fc[1]:.2f}"
        elif pr['type'] in ('forward_run', 'forward_walk'):
            md, fc = move_dir(a), facing(a)
            ok = md[0] * fc[0] + md[1] * fc[1] > 0.8
            why = f"face·move={md[0]*fc[0]+md[1]*fc[1]:.2f} pose={a['pose']}"
        elif pr['type'] == 'gesture':
            ok = a['gesture'] == pr['gesture']
            why = f"gesture={a['gesture']}"
        elif pr['type'] == 'gap_closing':
            o = find_actor(s, pr['other'])
            def gap(tt):
                pa, po = actor_pos(s, a, tt), actor_pos(s, o, tt)
                return math.hypot(pa[0] - po[0], pa[1] - po[1])
            ok = gap(s['end'] - 0.05) < gap(s['start'] + 0.05) - 0.3
            why = f"gap {gap(s['start']+0.05):.2f}->{gap(s['end']-0.05):.2f}"
        elif pr['type'] == 'grab':
            o = find_actor(s, pr['other'])
            pa, po = actor_pos(s, a, t), actor_pos(s, o, t)
            fc = facing(a)
            hand = (pa[0] + fc[0] * 0.95 * scale(a['name']), pa[1] + fc[1] * 0.95 * scale(a['name']))
            d = math.hypot(hand[0] - po[0], hand[1] - po[1])
            ok = a['gesture'] == 'grab' and d <= 0.55
            why = f"hand-to-{pr['other']}={d:.2f} (<=0.55)"
        elif pr['type'] == 'clear_of_parade':
            o = find_actor(s, pr['other'])
            pa, po = actor_pos(s, a, t), actor_pos(s, o, t)
            d = math.hypot(pa[0] - po[0], pa[1] - po[1])
            ok = d >= 1.6
            why = f"nora-parade={d:.2f} (>=1.6)"
        elif pr['type'] == 'hug':
            ds = []
            for nm in pr['others']:
                o = find_actor(s, nm)
                pa, po = actor_pos(s, a, t), actor_pos(o, t) if False else actor_pos(s, o, t)
                ds.append(math.hypot(pa[0] - po[0], pa[1] - po[1]))
            ok = a['gesture'] == 'hug' and max(ds) <= 1.45
            why = f"mayor-to-kids={[f'{d:.2f}' for d in ds]} (<=1.45) gesture=hug"
        elif pr['type'] == 'final_contrast':
            sam, nora = find_actor(s, 'sam'), find_actor(s, 'nora')
            ts = by_id[pr.get('town_shot', pr['shot'])]
            town = [find_actor(ts, n) for n in ('baker', 'teacher', 'kid')]
            town = [x for x in town if x]
            def dot(x):
                md, fc = move_dir(x), facing(x)
                return md[0] * fc[0] + md[1] * fc[1]
            ok = dot(sam) > 0.8 and dot(nora) > 0.8 and town and all(dot(x) < -0.8 for x in town)
            why = f"sam/nora forward, town backward"
        elif pr['type'] == 'hand_hold':
            o = find_actor(s, pr['other'])
            pa, po = actor_pos(s, a, t), actor_pos(s, o, t)
            d = math.hypot(pa[0] - po[0], pa[1] - po[1])
            ok = (d <= 1.15 and a['gesture'] in ('grab', 'reach', 'reach_left')
                  and o['gesture'] in ('grab', 'reach', 'reach_left')
                  and face_dot(s, a) > 0.8 and face_dot(s, o) > 0.8)
            why = f"sam-nora={d:.2f} (<=1.15) gestures={a['gesture']}/{o['gesture']} front-facing"
        (ap_ok if ok else ap_bad).append(f"{pr['id']}({why})")
    record('5 action_proof', not ap_bad, '; '.join(ap_ok + ap_bad))

    # 6 expression_check
    ex_bad, ex_ok = [], []
    for e in data['expressions']:
        s_from, s_to = by_id[e['from_shot']], by_id[e['to_shot']]
        a_from, a_to = find_actor(s_from, e['actor']), find_actor(s_to, e['actor'])
        bb = actor_bbox(s_to, a_to, (s_to['start'] + s_to['end']) / 2)
        frac = bb['h_frac'] if bb else 0
        ok = a_from and a_to and a_from['mood'] != a_to['mood'] and frac >= 0.45
        (ex_ok if ok else ex_bad).append(
            f"{e['actor']} {a_from['mood'] if a_from else '?'}->{a_to['mood'] if a_to else '?'} @{frac*100:.0f}%")
    record('6 expression_check', not ex_bad, '; '.join(ex_ok + ex_bad))

    # 7 caption_lint (script part; pixel part in full mode)
    cap_bad = []
    for s in shots:
        for c in s['captions']:
            if len(c.get('sentences', [])) > 1:
                cap_bad.append(f"{s['id']} caption crosses sentence: {c['text']}")
            if len(c['text'].split()) > 5 and not c.get('hook') and not c.get('outro'):
                cap_bad.append(f"{s['id']} caption too long: {c['text']}")
            if c['text'] and len(c['text'].split()) < 3:
                cap_bad.append(f"{s['id']} caption under 3 words: {c['text']}")
    record('7 caption_lint(script)', not cap_bad,
           'cuts on sentence boundaries, 3-5 words' + (f"; {cap_bad}" if cap_bad else ''))

    # 8 hook_check: first 2s hero close + danger in frame
    s0 = shots[0]
    bb = actor_bbox(s0, find_actor(s0, s0['hero']), 1.0)
    danger = actor_bbox(s0, find_actor(s0, 'parade1'), 1.0)
    in_frame = danger and 0 < (danger['x0'] + danger['x1']) / 2 < 1 and danger['y1'] > 0 and danger['y0'] < 1
    record('8 hook_check', bool(bb and bb['h_frac'] >= 0.35 and in_frame),
           f"hero {bb['h_frac']*100:.0f}% at 1.0s, parade in frame={bool(in_frame)}")


    # 13 safe_zone_check: hero centre inside safe margins at shot mid
    sz_bad = []
    for s in shots:
        bb = actor_bbox(s, find_actor(s, s['hero']), (s['start'] + s['end']) / 2)
        if not bb:
            sz_bad.append(f"{s['id']} hero off-camera"); continue
        cx, cy = (bb['x0'] + bb['x1']) / 2, (bb['y0'] + bb['y1']) / 2
        if not (0.08 <= cx <= 0.92 and 0.05 <= cy <= 0.95):
            sz_bad.append(f"{s['id']} hero centre {cx:.2f},{cy:.2f}")
    record('13 safe_zone_check', not sz_bad,
           'hero centre inside safe zone every shot' + (f"; {sz_bad}" if sz_bad else ''))

    # 14 continuity_check: no teleport / camera jump inside a shot
    ct_bad = []
    for s in shots:
        dur = max(s['end'] - s['start'], 1e-6)
        for a in s['actors']:
            if a.get('move'):
                sp = math.hypot(a['move'][0] - a['x'], a['move'][1] - a['z']) / dur
                if sp > 2.2:
                    ct_bad.append(f"{s['id']} {a['name']} {sp:.1f}u/s")
        if abs(s['cam']['lens'][1] - s['cam']['lens'][0]) > 12:
            ct_bad.append(f"{s['id']} lens jump")
        if abs(s['cam']['dist'][1] - s['cam']['dist'][0]) > 1.5:
            ct_bad.append(f"{s['id']} dist jump")
    record('14 continuity_check', not ct_bad,
           'actor speed <=2.2u/s, lens/dist moves smooth' + (f"; {ct_bad}" if ct_bad else ''))

    # 15 caption_timing_check: readable duration / pace (full chunk, not shot-clipped)
    seen, tm_bad, durs = set(), [], []
    for s in shots:
        for c in s['captions']:
            key = (tuple(c.get('words', [])), c['text'])
            if key in seen or not c['text']:
                continue
            seen.add(key)
            dur = c.get('dur', c['t1'] - c['t0'])
            durs.append(dur)
            if dur < 0.45:
                tm_bad.append(f"{c['text']} {dur:.2f}s")
            if len(c['text'].split()) / max(dur, 1e-6) > 7.5:
                tm_bad.append(f"{c['text']} too fast")
    record('15 caption_timing_check', not tm_bad,
           f"{len(durs)} captions, min {min(durs):.2f}s" + (f"; {tm_bad}" if tm_bad else ''))

    # 16 loop_check: end loops to hook (danger/outcome), outro present
    last = shots[-1]
    # final_contrast proof result is checked in 5; here require its presence + outro + hook
    loop_ok = bool(shots[0]['hero'] == 'nora' and find_actor(shots[0], 'parade1')
                   and any(c.get('outro') for c in last['captions'])
                   and any(pr['type'] == 'final_contrast' for pr in data['action_proofs']))
    record('16 loop_check', loop_ok, 'hook danger -> final contrast -> outro')

    # ---- user-specified checks that were missing from the first 17 ----
    # 18 overfill_check: no body fills >70% of frame without face/action read
    of_bad = []
    for s in shots:
        for t in (s['start'] + 0.1, (s['start'] + s['end']) / 2, s['end'] - 0.1):
            for a in s['actors']:
                bb = actor_bbox(s, a, t)
                area = clipped_area(bb)
                if area > 0.70:
                    face_reads = bb['y0'] >= -0.02 and face_dot(s, a) > 0.5
                    if not face_reads:
                        of_bad.append((t, f"{s['id']} {a['name']} fills {area*100:.0f}% of frame, "
                                          f"head cropped/no face (y0={bb['y0']:.2f})"))
    of_bad = sorted({round(t, 1): (t, m) for t, m in of_bad}.values())
    record('18 overfill_check', not of_bad,
           'no body >70% of frame without a readable face'
           + ('; ' + '; '.join(m for _, m in of_bad[:4]) if of_bad else ''),
           when=f"{of_bad[0][0]:.1f}s" if of_bad else None,
           times=[t for t, _ in of_bad])

    # 19 face_visible: emotion/rescue/final moments, hero face actually visible
    fv_moments = []
    for e in data['expressions']:
        s = by_id[e['to_shot']]
        fv_moments.append((s, e['actor'], (s['start'] + s['end']) / 2, e['moment']))
    for pr in data['action_proofs']:
        s = by_id[pr['shot']]
        if pr['type'] == 'grab':
            fv_moments += [(s, pr['actor'], pr['proof_time'], 'grab'),
                           (s, pr['other'], pr['proof_time'], 'grab')]
        elif pr['type'] in ('hug', 'hand_hold', 'final_contrast'):
            names = [pr['actor']] + list(pr.get('others', [])) + ([pr['other']] if pr.get('other') else [])
            if pr['type'] == 'final_contrast':
                names = ['sam', 'nora']
                # every shot from the proof shot to the end must keep both faces
                for s2 in shots:
                    if s2['start'] >= s['start']:
                        for nm in names:
                            fv_moments.append((s2, nm, (s2['start'] + s2['end']) / 2, 'final'))
                continue
            for nm in names:
                fv_moments.append((s, nm, pr['proof_time'], pr['type']))
    fv_bad = []
    for s, nm, t, why in fv_moments:
        a = find_actor(s, nm)
        if not a:
            fv_bad.append((t, f"{s['id']} {nm} absent at {why}")); continue
        hv = head_visible_frac(s, nm, t)
        bb = actor_bbox(s, a, t)
        cx, _ = centre(bb) if bb else (9, 9)
        if hv < 0.50 or face_dot(s, a) < 0.10 or not (0.0 <= cx <= 1.0):
            fv_bad.append((t, f"{s['id']} {nm} face not visible at {why} "
                              f"(head {hv*100:.0f}% visible, face·cam={face_dot(s, a):.2f})"))
    fv_bad.sort()
    record('19 face_visible', not fv_bad,
           f"{len(fv_moments)} emotion/rescue/final face moments visible"
           + ('; ' + '; '.join(m for _, m in fv_bad[:5]) if fv_bad else ''),
           when=f"{fv_bad[0][0]:.1f}s" if fv_bad else None,
           times=[t for t, _ in fv_bad])

    # 20 travel_check: run/pull must cover real screen distance
    tv_bad, tv_ok = [], []
    for pr in data['action_proofs']:
        if pr['type'] not in ('forward_run', 'grab'):
            continue
        s = by_id[pr['shot']]
        names = [pr['actor']] + ([pr['other']] if pr['type'] == 'grab' else [])
        for nm in names:
            a = find_actor(s, nm)
            c0 = centre(actor_bbox(s, a, s['start'] + 0.05))
            c1 = centre(actor_bbox(s, a, s['end'] - 0.05))
            d = math.hypot(c1[0] - c0[0], c1[1] - c0[1])
            (tv_ok if d >= 0.20 else tv_bad).append(
                (pr['proof_time'], f"{pr['id']} {nm} screen travel {d:.2f} (>=0.20)"))
    tv_bad.sort()
    record('20 travel_check', not tv_bad,
           '; '.join(m for _, m in tv_ok + tv_bad),
           when=f"{tv_bad[0][0]:.1f}s" if tv_bad else None,
           times=[t for t, _ in tv_bad])

    # 21 clearance_check: after rescue, clear distance hero <-> danger
    cl_bad, cl_ok = [], []
    for pr in data['action_proofs']:
        if pr['type'] != 'clear_of_parade':
            continue
        s = by_id[pr['shot']]
        a, o = find_actor(s, pr['actor']), find_actor(s, pr['other'])
        t = pr['proof_time']
        pa, po = actor_pos(s, a, t), actor_pos(s, o, t)
        wd = math.hypot(pa[0] - po[0], pa[1] - po[1])
        ca = centre(actor_bbox(s, a, t)); co = centre(actor_bbox(s, o, t))
        sd = math.hypot(ca[0] - co[0], ca[1] - co[1])
        ok = wd >= 1.6 and sd >= 0.20
        (cl_ok if ok else cl_bad).append(
            (t, f"{pr['id']} world {wd:.2f} (>=1.6), screen {sd:.2f} (>=0.20)"))
    record('21 clearance_check', bool(cl_ok) and not cl_bad,
           '; '.join(m for _, m in cl_ok + cl_bad) or 'no clearance proof declared',
           when=f"{cl_bad[0][0]:.1f}s" if cl_bad else None)

    # 22 caption_cast_sync: named character in frame at their word
    CAST = {'sam': 'sam', 'nora': 'nora', 'mayor': 'mayor', 'baker': 'baker',
            'bakers': 'baker', 'teacher': 'teacher', 'teachers': 'teacher',
            'sister': 'nora'}
    cs_bad, cs_n = [], 0
    seen_cap = set()
    for s in shots:
        for c in s['captions']:
            key = (tuple(c.get('words', [])), c['text'])
            if not c['text']:
                continue
            if key not in seen_cap:
                seen_cap.add(key)
                cs_n += 0  # counted per named character below, once per caption
            named = {CAST[w] for w in c['text'].lower().replace("'s", '').split() if w in CAST}
            for nm in named:
                cs_n += 1
                # visible at some sampled moment of the caption inside this shot;
                # a caption carrying across a cut must sync in at least one shot,
                # so collect per-caption and judge after the loop
                cs_bad.append([c['text'], nm, s, c, False])
    # judge: pass if visible in ANY shot carrying the caption
    sync = {}
    for text, nm, s, c, _ in cs_bad:
        a = find_actor(s, nm)
        vis = False
        if a:
            for f in (0.15, 0.5, 0.85):
                t = s['start'] + f * (s['end'] - s['start'])
                bb = actor_bbox(s, a, t)
                if bb:
                    cx, cy = centre(bb)
                    if 0.0 <= cx <= 1.0 and 0.02 <= cy <= 0.98 and clipped_area(bb) >= 0.3 * max((bb['x1']-bb['x0'])*(bb['y1']-bb['y0']), 1e-6):
                        vis = True
        sync[(text, nm)] = sync.get((text, nm), False) or vis
    cs_fail = [(min(c['t0'] for _, n2, _, c, _ in cs_bad if (c['text'], n2) == k),
                f"'{k[0]}' names {k[1]}, not in frame") for k, v in sync.items() if not v]
    cs_fail.sort()
    record('22 caption_cast_sync', not cs_fail,
           f"{len(sync)} named-character captions synced"
           + ('; ' + '; '.join(m for _, m in cs_fail[:5]) if cs_fail else ''),
           when=f"{cs_fail[0][0]:.1f}s" if cs_fail else None,
           times=[t for t, _ in cs_fail])

    # 23 mood_check: expression matches the scene beat
    MOOD_RULES = [  # (shot-id prefix or proof type, actor, allowed moods)
        ('S03', 'mayor', {'calm', 'happy'}), ('S04', 'mayor', {'calm', 'happy'}),
        ('S08b', 'sam', {'scared', 'worried'}), ('S11', 'nora', {'scared', 'surprised'}),
        ('S13a', 'mayor', {'stern'}), ('S13b', 'mayor', {'surprised'}),
        ('S15', 'mayor', {'joy', 'happy'}), ('S16', 'sam', {'happy', 'joy'}),
        ('S17', 'sam', {'happy', 'joy'}), ('S17', 'nora', {'happy', 'joy'}),
        ('S18', 'sam', {'happy', 'joy'}), ('S18', 'nora', {'happy', 'joy'}),
    ]
    md_bad = []
    for sid, nm, allowed in MOOD_RULES:
        s = next((x for x in shots if x['id'].startswith(sid)), None)
        if not s:
            continue
        a = find_actor(s, nm)
        if a and a['mood'] not in allowed:
            md_bad.append(((s['start'] + s['end']) / 2,
                           f"{s['id']} {nm} mood={a['mood']}, expected {'/'.join(sorted(allowed))}"))
    md_bad.sort()
    record('23 mood_check', not md_bad,
           'moods match beats (mayor normal early, stern->surprised->joy, final happy)'
           + ('; ' + '; '.join(m for _, m in md_bad) if md_bad else ''),
           when=f"{md_bad[0][0]:.1f}s" if md_bad else None,
           times=[t for t, _ in md_bad])

    # 24 static_shot_check: no fixed angle >4s (same hero+angle+az run),
    # and camera must move inside every shot
    st_bad = []
    run_start, run_key = None, None
    for s in shots + [None]:
        key = (s['hero'], s['angle'], s['cam']['az']) if s else None
        if key != run_key:
            if run_key and run_start is not None:
                dur = (prev_end - run_start)
                if dur > 4.0:
                    st_bad.append((run_start, f"{run_key[0]} {run_key[1]} angle fixed {dur:.1f}s (>4s)"))
            run_key, run_start = key, (s['start'] if s else None)
        if s:
            prev_end = s['end']
            p0, l0, _ = cam_at(s, s['start'] + 0.01)
            p1, l1, _ = cam_at(s, s['end'] - 0.01)
            move = math.dist(p0, p1) + math.dist(l0, l1)
            if move < 0.05 and abs(s['cam']['lens'][1] - s['cam']['lens'][0]) < 2:
                st_bad.append((s['start'], f"{s['id']} camera static inside shot"))
    st_bad.sort()
    record('24 static_shot_check', not st_bad,
           'no fixed angle over 4s, camera moves every shot'
           + ('; ' + '; '.join(m for _, m in st_bad) if st_bad else ''),
           when=f"{st_bad[0][0]:.1f}s" if st_bad else None,
           times=[t for t, _ in st_bad])


    # ---- checks 28-35 ----
    def head_bbox(shot, a, t):
        x, z = actor_pos(shot, a, t)
        sc = scale(a['name'])
        sx, sy_top, depth = project(shot, t, (x, 2.85 * sc, z))
        _, sy_bot, _ = project(shot, t, (x, 2.02 * sc, z))
        if sx is None:
            return None
        _, _, fov = cam_at(shot, t)
        w = 0.80 * sc / (2 * depth * math.tan(fov / 2) * (720 / 1280))
        return (sx - w / 2, sx + w / 2, sy_top, sy_bot)

    # 28 head_in_frame: hero head fully inside frame for the whole shot
    hd_bad = []
    for s in shots:
        t = s['start']
        while t < s['end'] - 1e-6:
            bb = head_bbox(s, find_actor(s, s['hero']), t)
            if not bb or bb[0] < 0 or bb[1] > 1 or bb[2] < 0 or bb[3] > 1:
                hd_bad.append((t, f"{s['id']} {s['hero']} head cropped "
                                  f"[{bb[0]:.2f},{bb[1]:.2f}]x[{bb[2]:.2f},{bb[3]:.2f}]" if bb
                                  else f"{s['id']} {s['hero']} head off-camera"))
                break
            t += 0.1
    record('28 head_in_frame', not hd_bad,
           'hero head fully in frame every shot'
           + ('; ' + '; '.join(m for _, m in hd_bad[:6]) if hd_bad else ''),
           when=f"{hd_bad[0][0]:.1f}s" if hd_bad else None,
           times=[t for t, _ in hd_bad])

    # 29 turn_proof: a turn (>=90deg yaw change across consecutive same-hero
    # shots) must show back, side and front frames (yaw relative to camera)
    tn_bad, tn_ok = [], []
    i = 0
    while i < len(shots):
        j = i
        while j + 1 < len(shots) and shots[j + 1]['hero'] == shots[i]['hero']:
            j += 1
        run = shots[i:j + 1]
        hero = run[0]['hero']
        yaws = [find_actor(s, hero)['yaw'] for s in run]
        if max(yaws) - min(yaws) >= 90:
            rels = [abs((find_actor(s, hero)['yaw'] - s['cam']['az'] + 180) % 360 - 180)
                    for s in run]
            views = {'back': any(r > 135 for r in rels),
                     'side': any(60 <= r <= 120 for r in rels),
                     'front': any(r < 45 for r in rels)}
            missing = [k for k, v in views.items() if not v]
            (tn_bad if missing else tn_ok).append(
                (run[0]['start'], f"{hero} turn {run[0]['id']}-{run[-1]['id']} "
                                  f"rel-yaw {[round(r) for r in rels]}"
                                  + (f" missing {missing}" if missing else ' back+side+front')))
        i = j + 1
    record('29 turn_proof', bool(tn_ok or tn_bad) and not tn_bad,
           '; '.join(m for _, m in tn_ok + tn_bad) or 'no turn declared',
           when=f"{tn_bad[0][0]:.1f}s" if tn_bad else None,
           times=[t for t, _ in tn_bad])

    # 30 hand_contact: in grab/hand-hold, hand surfaces touch (gap ~0)
    # hand centre: shoulder (+-0.7, fwd 0.87) in actor-local units x scale,
    # from the engine arm geometry; hand box half-extent ~0.17 each.
    def hand_centres(shot, a, t):
        p = actor_pos(shot, a, t)
        yaw = math.radians(a['yaw'])
        sc = scale(a['name'])
        sides = {'grab': (-1, 1), 'reach': (1,), 'reach_left': (-1,)}.get(a['gesture'], ())
        out = []
        for side in sides:
            lx, lz = side * 0.7 * sc, 0.87 * sc
            out.append((p[0] + math.cos(yaw) * lx + math.sin(yaw) * lz,
                        p[1] - math.sin(yaw) * lx + math.cos(yaw) * lz))
        return out
    hc_bad, hc_ok = [], []
    for pr in data['action_proofs']:
        if pr['type'] not in ('grab', 'hand_hold'):
            continue
        s = by_id[pr['shot']]
        a, o = find_actor(s, pr['actor']), find_actor(s, pr['other'])
        worst_gap, worst_t = -9, s['start']
        t = s['start']
        while t < s['end'] - 1e-6:
            ha, ho = hand_centres(s, a, t), hand_centres(s, o, t)
            if not ha or not ho:
                worst_gap, worst_t = 9, t
                break
            d = min(math.hypot(x[0] - y[0], x[1] - y[1]) for x in ha for y in ho)
            if d - 0.34 > worst_gap:
                worst_gap, worst_t = d - 0.34, t
            t += 0.1
        (hc_ok if worst_gap <= 0.05 else hc_bad).append(
            (worst_t, f"{pr['id']} hand surface gap max {worst_gap:.2f} (<=0.05 = touching)"))
    hc_bad.sort()
    record('30 hand_contact', bool(hc_ok) and not hc_bad,
           '; '.join(m for _, m in hc_ok + hc_bad) or 'no grab/hand-hold proof declared',
           when=f"{hc_bad[0][0]:.1f}s" if hc_bad else None,
           times=[t for t, _ in hc_bad])

    # 31 safe_distance: after rescue, >=2 person-widths hero <-> parade
    sd_bad, sd_ok = [], []
    for pr in data['action_proofs']:
        if pr['type'] != 'clear_of_parade':
            continue
        s = by_id[pr['shot']]
        hero = find_actor(s, pr['actor'])
        parade = [a for a in s['actors'] if a['name'].startswith('parade')]
        worst, worst_t = 99, s['start']
        t = s['start']
        while t < s['end'] - 1e-6:
            pa = actor_pos(s, hero, t)
            for o in parade:
                po = actor_pos(s, o, t)
                d = math.hypot(pa[0] - po[0], pa[1] - po[1])
                if d < worst:
                    worst, worst_t = d, t
            t += 0.1
        (sd_ok if worst >= 2.0 else sd_bad).append(
            (worst_t, f"{pr['id']} min hero-parade {worst:.2f} (>=2.0 = two person-widths)"))
    record('31 safe_distance', bool(sd_ok) and not sd_bad,
           '; '.join(m for _, m in sd_ok + sd_bad) or 'no rescue proof declared',
           when=f"{sd_bad[0][0]:.1f}s" if sd_bad else None,
           times=[t for t, _ in sd_bad])

    # 32 shot_size_match: a declared wide shot (WS) really is wide:
    # tallest character <=35% of frame height (framing_check exempt there)
    ss_bad, ss_ok = [], []
    for s in shots:
        if s['size'] != 'WS':
            continue
        tallest, who, wt = 0, '', s['start']
        for t in (s['start'] + 0.05, (s['start'] + s['end']) / 2, s['end'] - 0.05):
            for a in s['actors']:
                bb = actor_bbox(s, a, t)
                if bb and bb['h_frac'] > tallest:
                    tallest, who, wt = bb['h_frac'], a['name'], t
        (ss_ok if tallest <= 0.35 else ss_bad).append(
            (wt, f"{s['id']} WS tallest {who} {tallest*100:.0f}% (<=35%)"))
    record('32 shot_size_match', bool(ss_ok or ss_bad) and not ss_bad,
           '; '.join(m for _, m in ss_ok + ss_bad) or 'no WS shot declared',
           when=f"{ss_bad[0][0]:.1f}s" if ss_bad else None,
           times=[t for t, _ in ss_bad])

    # 33 frozen_pose: no visible character motionless for over 2s
    def actor_moving(a):
        if a['pose'] in ('walk', 'run') or a['gesture'] == 'wave':
            return True
        return bool(a.get('move')) and math.hypot(
            a['move'][0] - a['x'], a['move'][1] - a['z']) > 0.15
    fz_bad = []
    names = {a['name'] for s in shots for a in s['actors']}
    for nm in sorted(names):
        span_start, span_end = None, None
        for s in shots + [None]:
            frozen = False
            if s:
                a = find_actor(s, nm)
                if a and not actor_moving(a):
                    bb = actor_bbox(s, a, (s['start'] + s['end']) / 2)
                    frozen = bool(bb) and clipped_area(bb) > 0.01
            if frozen:
                if span_start is None:
                    span_start = s['start']
                span_end = s['end']
            else:
                if span_start is not None and span_end - span_start > 2.0:
                    fz_bad.append((span_start, f"{nm} frozen {span_start:.1f}-{span_end:.1f}s "
                                               f"({span_end-span_start:.1f}s > 2s)"))
                span_start = span_end = None
    fz_bad.sort()
    record('33 frozen_pose', not fz_bad,
           'no visible character frozen over 2s'
           + ('; ' + '; '.join(m for _, m in fz_bad) if fz_bad else ''),
           when=f"{fz_bad[0][0]:.1f}s" if fz_bad else None,
           times=[t for t, _ in fz_bad])

    # 34 intersection_check: no torso inside another torso (OBB SAT,
    # half extents 0.50 x 0.26 actor-local units x scale)
    def torso_obb(shot, a, t):
        p = actor_pos(shot, a, t)
        yaw = math.radians(a['yaw'])
        sc = scale(a['name'])
        axes = [(math.cos(yaw), -math.sin(yaw)), (math.sin(yaw), math.cos(yaw))]
        return p, axes, [0.50 * sc, 0.26 * sc]
    def obb_overlap(A, B):
        for ax in A[1] + B[1]:
            def proj(O):
                c = O[0][0] * ax[0] + O[0][1] * ax[1]
                r = sum(O[2][k] * abs(O[1][k][0] * ax[0] + O[1][k][1] * ax[1])
                        for k in range(2))
                return c - r, c + r
            a1, a2 = proj(A)
            b1, b2 = proj(B)
            if a2 <= b1 or b2 <= a1:
                return False
        return True
    ix_bad = {}
    for s in shots:
        t = s['start']
        while t < s['end'] - 1e-6:
            for ii, a in enumerate(s['actors']):
                for b in s['actors'][ii + 1:]:
                    if obb_overlap(torso_obb(s, a, t), torso_obb(s, b, t)):
                        ix_bad.setdefault((s['id'], a['name'], b['name']), t)
            t += 0.1
    ix_list = sorted((t, f"{sid} {a} inside {b}") for (sid, a, b), t in ix_bad.items())
    record('34 intersection_check', not ix_list,
           'no body inside another body'
           + ('; ' + '; '.join(m for _, m in ix_list[:8]) if ix_list else ''),
           when=f"{ix_list[0][0]:.1f}s" if ix_list else None,
           times=[t for t, _ in ix_list])

    # 35 regression_check: shots outside the edited intervals must be
    # frame-identical to the previous version
    edited = parse_intervals(args.edited) or parse_intervals(args.changes)
    if args.pre:
        record('35 regression_check', True, 'pre-render run, regression required at delivery')
    elif not args.frames or not args.prev_frames:
        record('35 regression_check', False,
               'no --frames/--prev-frames: unedited shots unproven, delivery stopped')
    else:
        from PIL import Image
        import numpy as np
        cur, prev = pathlib.Path(args.frames), pathlib.Path(args.prev_frames)
        fps_i = int(data['fps'])
        rg_bad, compared = [], 0
        t = 0.25
        while t < data['duration']:
            if not any(a - 0.01 <= t <= b + 0.01 for a, b in edited):
                fno = int(t * fps_i)
                fp, fq = cur / f"f_{fno:04d}.png", prev / f"f_{fno:04d}.png"
                if fp.exists() and fq.exists():
                    compared += 1
                    ia = np.asarray(Image.open(fp).convert('RGB').resize((360, 640)), dtype=float)
                    ib = np.asarray(Image.open(fq).convert('RGB').resize((360, 640)), dtype=float)
                    mad = np.abs(ia - ib).mean()
                    if mad > 0.5:
                        rg_bad.append((t, f"unedited frame {t:.1f}s changed mean|diff|={mad:.1f}"))
            t += 0.5
        record('35 regression_check', compared > 0 and not rg_bad,
               f"{compared} unedited frames identical to previous version"
               + ('; ' + '; '.join(m for _, m in rg_bad[:6]) if rg_bad else ''),
               when=f"{rg_bad[0][0]:.1f}s" if rg_bad else None,
               times=[t for t, _ in rg_bad])

    # 10 mute_test predicates (sheet in full mode)
    proof_ok = {pr['id']: True for pr in data['action_proofs']}
    # recompute: a mute beat passes if its proof passed (not in ap_bad) and hero visible
    bad_ids = {x.split('(')[0] for x in ap_bad}
    mute_bad = []
    for mb in data['mute_beats']:
        s = by_id[mb['shot']]
        vis = visible_frac(s, s['hero'], (s['start'] + s['end']) / 2)
        if mb['proof'] and mb['proof'] in bad_ids:
            mute_bad.append(mb['beat'])
        if vis < 0.70:
            mute_bad.append(f"{mb['beat']} hero {vis*100:.0f}% visible")
    record('10 mute_test(predicates)', not mute_bad,
           f"{len(data['mute_beats'])} beats readable without sound/captions (visual predicates)"
           + (f"; {mute_bad}" if mute_bad else ''))

    if not args.pre:
        if not args.frames:
            record('9 contact_sheet', False, 'no --frames given')
            for nm in ('11 temporal_flicker_check', '12 edge_alias_check', '17 color_stability_check'):
                record(nm, False, 'no --frames given')
        else:
            from PIL import Image, ImageDraw
            frames = pathlib.Path(args.frames)
            fps = data['fps']
            # 7 pixel part: caption pill centre ~70% height
            im = Image.open(frames / f"f_{int(5.0*fps):04d}.png").convert('RGB')
            w, h = im.size
            px = im.load()
            pill_rows = []
            for y in range(int(h * 0.45), h):
                white = sum(1 for x in range(0, w, 4)
                            if px[x, y][0] > 225 and px[x, y][1] > 225 and px[x, y][2] > 225)
                if white > (w / 4) * 0.55:
                    pill_rows.append(y)
            if pill_rows:
                pill_centre = (pill_rows[0] + pill_rows[-1]) / 2 / h
                record('7 caption_lint(pixels)', 0.64 <= pill_centre <= 0.76,
                       f"pill centre at {pill_centre*100:.1f}% height (target ~70%)")
            else:
                record('7 caption_lint(pixels)', False, 'caption pill not found')
            # 9 contact sheet: one frame per shot + proof frames
            picks = [(s['id'], (s['start'] + s['end']) / 2) for s in shots]
            cols, tw, th = 5, 288, 512
            rows = math.ceil(len(picks) / cols)
            sheet = Image.new('RGB', (cols * tw, rows * (th + 22)), (20, 20, 24))
            dr = ImageDraw.Draw(sheet)
            missing = []
            for i, (label, t) in enumerate(picks):
                fp = frames / f"f_{int(t*fps):04d}.png"
                if not fp.exists():
                    missing.append(label); continue
                thumb = Image.open(fp).convert('RGB').resize((tw, th))
                x, y = (i % cols) * tw, (i // cols) * (th + 22)
                sheet.paste(thumb, (x, y + 22))
                dr.text((x + 6, y + 5), f"{label} {t:.1f}s", fill=(255, 255, 255))
            if args.sheet:
                sheet.save(args.sheet, quality=88)
            # proof frames exist
            for pr in data['action_proofs']:
                if not (frames / f"f_{int(pr['proof_time']*fps):04d}.png").exists():
                    missing.append(pr['id'])
            record('9 contact_sheet', not missing,
                   f"{len(picks)} shot frames -> {args.sheet}" + (f"; missing {missing}" if missing else ''))
            # mute sheet: caption band masked out, beats only
            if args.mute_sheet:
                mpicks = [(mb['beat'][:28], (by_id[mb['shot']]['start'] + by_id[mb['shot']]['end']) / 2)
                          for mb in data['mute_beats']]
                mcols, rows2 = 4, math.ceil(len(mpicks) / 4)
                msheet = Image.new('RGB', (mcols * tw, rows2 * (th + 22)), (20, 20, 24))
                mdr = ImageDraw.Draw(msheet)
                for i, (label, t) in enumerate(mpicks):
                    fp = frames / f"f_{int(t*fps):04d}.png"
                    thumb = Image.open(fp).convert('RGB')
                    # mask caption pill band (62%-78% height)
                    d2 = ImageDraw.Draw(thumb)
                    d2.rectangle([0, int(thumb.height * 0.62), thumb.width, int(thumb.height * 0.78)],
                                 fill=(30, 30, 36))
                    thumb = thumb.resize((tw, th))
                    x, y = (i % mcols) * tw, (i // mcols) * (th + 22)
                    msheet.paste(thumb, (x, y + 22))
                    mdr.text((x + 6, y + 5), label, fill=(255, 255, 255))
                msheet.save(args.mute_sheet, quality=88)
                record('10 mute_test(sheet)', True, f"caption-masked beat sheet -> {args.mute_sheet}")

            # 11/12/17 pixel stability checks (flicker defect, v3 -> v4)
            try:
                import numpy as np
                fps_i = int(fps)
                osc_vals, hard_vals, inter_vals, jump_vals = [], [], [], []
                for s in shots:
                    mid = int((s['start'] + s['end']) / 2 * fps_i)
                    trio = []
                    for fno in (mid - 1, mid, mid + 1):
                        fp = frames / f"f_{fno:04d}.png"
                        trio.append(np.asarray(Image.open(fp).convert('RGB').resize((360, 640)), dtype=float)
                                    if fp.exists() else None)
                    if any(t is None for t in trio):
                        continue
                    a, b, cimg = trio
                    d1, d2 = b - a, cimg - b
                    osc_vals.append(((np.abs(d1).max(2) > 60) & (np.abs(d2).max(2) > 60)
                                     & ((d1 * d2).min(2) < 0)).mean() * 100)
                    jump_vals.append(np.abs(b.mean((0, 1)) - a.mean((0, 1))).max())
                    g = np.abs(np.diff(b.mean(2), axis=1))
                    hard_vals.append((g >= 90).mean() * 100)
                    inter_vals.append(((g > 15) & (g < 90)).mean() * 100)
                # mean, not max: fast limb motion (feet CU) oscillates legitimately;
                # shimmer is the background level across all shots
                record('11 temporal_flicker_check',
                       bool(osc_vals) and sum(osc_vals) / len(osc_vals) < 0.32,
                       f"oscillating pixels mean {sum(osc_vals)/len(osc_vals):.3f}% (<0.32, MSAA)")
                # MSAA signature: many intermediate edge pixels, few hard 1px edges
                # (no-MSAA v3 measured ratio ~1.8, MSAA v4 ~6)
                ratio = (sum(inter_vals) / len(inter_vals)) / max(sum(hard_vals) / len(hard_vals), 1e-6)
                record('12 edge_alias_check',
                       bool(hard_vals) and max(hard_vals) < 0.75 and ratio > 3.0,
                       f"hard edges max {max(hard_vals):.2f}%, intermediate/hard ratio {ratio:.1f} (>3 = MSAA)")
                record('17 color_stability_check', bool(jump_vals) and max(jump_vals) < 3.0,
                       f"mean colour jump max {max(jump_vals):.2f} (<3.0, no pumping)")
            except Exception as e:
                for nm in ('11 temporal_flicker_check', '12 edge_alias_check', '17 color_stability_check'):
                    record(nm, False, f'pixel check error: {e}')

    # 25 change_proof: every requested edit's frames differ from previous version
    changes = parse_intervals(args.changes)
    if changes:
        if not args.frames or not args.prev_frames:
            record('25 change_proof', False,
                   '--changes given but --frames/--prev-frames missing: edits unproven',
                   when=f"{changes[0][0]:.1f}s")
        else:
            from PIL import Image
            import numpy as np
            cur, prev = pathlib.Path(args.frames), pathlib.Path(args.prev_frames)
            fps_i = int(data['fps'])
            cp_bad, cp_ok = [], []
            for a, b in changes:
                diffs = []
                t = a + 0.1
                while t < b:
                    fno = int(t * fps_i)
                    fp, fq = cur / f"f_{fno:04d}.png", prev / f"f_{fno:04d}.png"
                    if fp.exists() and fq.exists():
                        ia = np.asarray(Image.open(fp).convert('RGB').resize((360, 640)), dtype=float)
                        ib = np.asarray(Image.open(fq).convert('RGB').resize((360, 640)), dtype=float)
                        diffs.append((np.abs(ia - ib).mean(),
                                      (np.abs(ia - ib).max(2) > 10).mean() * 100))
                    t += 0.25
                if not diffs:
                    cp_bad.append((a, f"{a}-{b}s no comparable frames"))
                else:
                    mad = sum(d[0] for d in diffs) / len(diffs)
                    chg = sum(d[1] for d in diffs) / len(diffs)
                    ok = mad > 0.5 and chg > 1.0  # identical frames are mad=0, chg=0
                    (cp_ok if ok else cp_bad).append(
                        (a, f"{a}-{b}s mean|diff|={mad:.1f} changed={chg:.1f}%"
                            + ('' if ok else ' IDENTICAL to previous version = edit not done')))
            cp_bad.sort()
            record('25 change_proof', not cp_bad,
                   '; '.join(m for _, m in cp_ok + cp_bad),
                   when=f"{cp_bad[0][0]:.1f}s" if cp_bad else None)
    else:
        record('25 change_proof', True,
               'no requested edits declared (after an edit pass --changes + --prev-frames)')

    # 27 check_selftest: known-bad intervals MUST fail some check
    if args.selftest:
        intervals = parse_intervals(args.selftest)
        fail_times = []
        for name, ok, detail, when, times in RESULTS:
            if not ok:
                fail_times += [(t, name) for t in times]
        st_bad = []
        for a, b in intervals:
            hits = [n for t, n in fail_times if a <= t <= b]
            if not hits:
                st_bad.append((a, f"{a}-{b}s PASSED every check: check set is broken, fix the check"))
        record('27 check_selftest', not st_bad,
               ('known-bad intervals fail as required: ' +
                '; '.join(f"{a}-{b}s -> " + ','.join(n for t, n in fail_times if a <= t <= b)
                          for a, b in intervals))
               + ('; ' + '; '.join(m for _, m in st_bad) if st_bad else ''),
               when=f"{st_bad[0][0]:.1f}s" if st_bad else None,
           times=[t for t, _ in st_bad])
    else:
        record('27 check_selftest', True,
               'not run (pass --selftest 26.5-28,41-49 on a known-bad cut)')

    # 26 check_report: no delivery without a report listing every check,
    # its result and the problem time
    if args.pre:
        record('26 check_report', True, 'pre-render run, report required at delivery')
    elif not args.report:
        record('26 check_report', False,
               'no --report given: delivery forbidden without check report')
    else:
        record('26 check_report', True,
               f'report -> {args.report} (every check, result, problem time)')

    failed = [r for r in RESULTS if not r[1]]
    if args.report:
        lines = [f"# Film checks — {len(RESULTS)} checks", '',
                 '| check | result | problem time | detail |',
                 '|---|---|---|---|']
        for name, ok, detail, when, times in RESULTS:
            lines.append(f"| {name} | {'PASS' if ok else 'FAIL'} | "
                         f"{when if (when and not ok) else '-'} | {detail} |")
        lines.append('')
        lines.append('ALL PASS' if not failed else f'{len(failed)} FAIL — delivery stopped')
        pathlib.Path(args.report).write_text('\n'.join(lines) + '\n')
        # verify the report really lists every check
        txt = pathlib.Path(args.report).read_text()
        missing = [n for n, _, _, _, _ in RESULTS if n not in txt]
        if missing:
            print(f'FAIL check_report verify: report missing {missing}')
            return 1
    print('ALL PASS' if not failed else f'{len(failed)} FAIL — delivery stopped')
    return 1 if failed else 0

if __name__ == '__main__':
    sys.exit(main())
