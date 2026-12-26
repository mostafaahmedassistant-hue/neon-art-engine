//! filmcheck: the film check suite, `tools/film_checks.py`, as a subcommand of this binary.
//!
//! Same rules, same order, same printed lines and the same exit codes as the Python original:
//! every check records one PASS/FAIL line, a delivery run may not finish without a report, and
//! any FAIL exits 1.
//!
//!     cute3d-render filmcheck <shot_list.json> [--frames DIR] [--sheet OUT.jpg]
//!        [--mute-sheet OUT.jpg] [--report OUT.md] [--pre]
//!        [--prev-frames DIR --changes 6.5-12.5,26.5-28,...]
//!        [--selftest 26.5-28,41-49]
//!
//! The geometry and script half needs nothing but the shot list. The pixel half reads the PNG
//! frames the renderer writes (f_0000.png at the film's fps) and needs the `image` crate, which
//! this crate already carries for GLB textures.

use std::path::{Path, PathBuf};

// ---------------------------------------------------------------- JSON

#[derive(Clone, Debug)]
enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    fn get(&self, k: &str) -> Option<&J> {
        match self {
            J::Obj(m) => m.iter().find(|(key, _)| key == k).map(|(_, v)| v),
            _ => None,
        }
    }
    fn arr(&self) -> &[J] {
        match self {
            J::Arr(a) => a,
            _ => &[],
        }
    }
    fn num(&self) -> f64 {
        match self {
            J::Num(n) => *n,
            J::Bool(b) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            _ => 0.0,
        }
    }
    fn as_str(&self) -> &str {
        match self {
            J::Str(s) => s,
            _ => "",
        }
    }
    fn truthy(&self) -> bool {
        match self {
            J::Null => false,
            J::Bool(b) => *b,
            J::Num(n) => *n != 0.0,
            J::Str(s) => !s.is_empty(),
            J::Arr(a) => !a.is_empty(),
            J::Obj(m) => !m.is_empty(),
        }
    }
    fn f(&self, k: &str) -> f64 {
        self.get(k).map(|v| v.num()).unwrap_or(0.0)
    }
    fn s(&self, k: &str) -> String {
        self.get(k).map(|v| v.as_str().to_string()).unwrap_or_default()
    }
    fn pair(&self, k: &str) -> (f64, f64) {
        match self.get(k) {
            Some(J::Arr(a)) => (
                a.first().map(|v| v.num()).unwrap_or(0.0),
                a.get(1).map(|v| v.num()).unwrap_or(0.0),
            ),
            _ => (0.0, 0.0),
        }
    }
    fn strings(&self, k: &str) -> Vec<String> {
        match self.get(k) {
            Some(J::Arr(a)) => a.iter().map(|v| v.as_str().to_string()).collect(),
            _ => Vec::new(),
        }
    }
}

struct P<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> P<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\n' | b'\r' | b'\t') {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: u8) {
        if self.i < self.b.len() && self.b[self.i] == c {
            self.i += 1;
        }
    }
    fn hex4(&mut self) -> u32 {
        let mut v = 0u32;
        for _ in 0..4 {
            if self.i >= self.b.len() {
                break;
            }
            let c = self.b[self.i];
            let d = match c {
                b'0'..=b'9' => (c - b'0') as u32,
                b'a'..=b'f' => (c - b'a' + 10) as u32,
                b'A'..=b'F' => (c - b'A' + 10) as u32,
                _ => 0,
            };
            v = v * 16 + d;
            self.i += 1;
        }
        v
    }
    fn string(&mut self) -> String {
        let mut out = String::new();
        if self.i < self.b.len() && self.b[self.i] == b'"' {
            self.i += 1;
        }
        while self.i < self.b.len() {
            let c = self.b[self.i];
            self.i += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    if self.i >= self.b.len() {
                        break;
                    }
                    let e = self.b[self.i];
                    self.i += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let cp = self.hex4();
                            out.push(char::from_u32(cp).unwrap_or('?'));
                        }
                        other => out.push(other as char),
                    }
                }
                _ => out.push(c as char),
            }
        }
        out
    }
    fn value(&mut self) -> J {
        self.ws();
        if self.i >= self.b.len() {
            return J::Null;
        }
        match self.b[self.i] {
            b'{' => {
                self.i += 1;
                let mut m = Vec::new();
                loop {
                    self.ws();
                    if self.i < self.b.len() && self.b[self.i] == b'}' {
                        self.i += 1;
                        break;
                    }
                    if self.i >= self.b.len() {
                        break;
                    }
                    let k = self.string();
                    self.ws();
                    self.eat(b':');
                    let v = self.value();
                    m.push((k, v));
                    self.ws();
                    if self.i < self.b.len() && self.b[self.i] == b',' {
                        self.i += 1;
                    }
                }
                J::Obj(m)
            }
            b'[' => {
                self.i += 1;
                let mut a = Vec::new();
                loop {
                    self.ws();
                    if self.i < self.b.len() && self.b[self.i] == b']' {
                        self.i += 1;
                        break;
                    }
                    if self.i >= self.b.len() {
                        break;
                    }
                    a.push(self.value());
                    self.ws();
                    if self.i < self.b.len() && self.b[self.i] == b',' {
                        self.i += 1;
                    }
                }
                J::Arr(a)
            }
            b'"' => J::Str(self.string()),
            b't' => {
                self.i += 4;
                J::Bool(true)
            }
            b'f' => {
                self.i += 5;
                J::Bool(false)
            }
            b'n' => {
                self.i += 4;
                J::Null
            }
            _ => {
                let s = self.i;
                while self.i < self.b.len() {
                    let c = self.b[self.i];
                    if matches!(c, b',' | b'}' | b']' | b' ' | b'\n' | b'\r' | b'\t') {
                        break;
                    }
                    self.i += 1;
                }
                let t = std::str::from_utf8(&self.b[s..self.i]).unwrap_or("0");
                J::Num(t.parse().unwrap_or(0.0))
            }
        }
    }
}

fn parse_json(b: &[u8]) -> J {
    let mut p = P { b, i: 0 };
    p.value()
}

// ---------------------------------------------------------------- the shot list

#[derive(Clone)]
struct Actor {
    name: String,
    x: f64,
    z: f64,
    yaw: f64,
    pose: String,
    mood: String,
    gesture: String,
    mov: Option<(f64, f64)>,
}

#[derive(Clone)]
struct Caption {
    text: String,
    t0: f64,
    t1: f64,
    dur: Option<f64>,
    words: Vec<String>,
    sentences: usize,
    hook: bool,
    outro: bool,
}

#[derive(Clone)]
struct Cam {
    lens: (f64, f64),
    dist: (f64, f64),
    height: (f64, f64),
    look: ((f64, f64), (f64, f64)),
    look_y: f64,
    az: f64,
}

#[derive(Clone)]
struct Shot {
    id: String,
    start: f64,
    end: f64,
    size: String,
    angle: String,
    hero: String,
    action: String,
    captions: Vec<Caption>,
    cam: Cam,
    actors: Vec<Actor>,
}

struct Proof {
    id: String,
    typ: String,
    shot: String,
    actor: String,
    other: String,
    others: Vec<String>,
    gesture: String,
    proof_time: f64,
    town_shot: String,
}

struct Expr {
    actor: String,
    from_shot: String,
    to_shot: String,
    moment: String,
}

struct Mute {
    beat: String,
    shot: String,
    proof: String,
}

struct Data {
    fps: f64,
    duration: f64,
    shots: Vec<Shot>,
    proofs: Vec<Proof>,
    exprs: Vec<Expr>,
    mutes: Vec<Mute>,
}

fn load_shot_list(path: &str) -> Result<Data, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let j = parse_json(&bytes);
    let mut shots = Vec::new();
    for s in j.get("shots").map(|v| v.arr()).unwrap_or(&[]) {
        let cam = s.get("cam");
        let lens = cam.map(|c| c.pair("lens")).unwrap_or((0.0, 0.0));
        let dist = cam.map(|c| c.pair("dist")).unwrap_or((0.0, 0.0));
        let height = cam.map(|c| c.pair("height")).unwrap_or((0.0, 0.0));
        let look = cam
            .and_then(|c| c.get("look"))
            .map(|l| {
                (
                    l.at_pair(0),
                    l.at_pair(1),
                )
            })
            .unwrap_or(((0.0, 0.0), (0.0, 0.0)));
        let camv = Cam {
            lens,
            dist,
            height,
            look,
            look_y: cam.map(|c| c.f("look_y")).unwrap_or(0.0),
            az: cam.map(|c| c.f("az")).unwrap_or(0.0),
        };
        let mut captions = Vec::new();
        for c in s.get("captions").map(|v| v.arr()).unwrap_or(&[]) {
            captions.push(Caption {
                text: c.s("text"),
                t0: c.f("t0"),
                t1: c.f("t1"),
                dur: c.get("dur").map(|d| d.num()),
                words: c.strings("words"),
                sentences: c.get("sentences").map(|v| v.arr().len()).unwrap_or(0),
                hook: c.get("hook").map(|v| v.truthy()).unwrap_or(false),
                outro: c.get("outro").map(|v| v.truthy()).unwrap_or(false),
            });
        }
        let mut actors = Vec::new();
        for a in s.get("actors").map(|v| v.arr()).unwrap_or(&[]) {
            actors.push(Actor {
                name: a.s("name"),
                x: a.f("x"),
                z: a.f("z"),
                yaw: a.f("yaw"),
                pose: a.s("pose"),
                mood: a.s("mood"),
                gesture: a.s("gesture"),
                mov: a.get("move").and_then(|m| {
                    let v = m.arr();
                    if v.len() >= 2 {
                        Some((v[0].num(), v[1].num()))
                    } else {
                        None
                    }
                }),
            });
        }
        shots.push(Shot {
            id: s.s("id"),
            start: s.f("start"),
            end: s.f("end"),
            size: s.s("size"),
            angle: s.s("angle"),
            hero: s.s("hero"),
            action: s.s("action"),
            captions,
            cam: camv,
            actors,
        });
    }
    let mut proofs = Vec::new();
    for p in j.get("action_proofs").map(|v| v.arr()).unwrap_or(&[]) {
        proofs.push(Proof {
            id: p.s("id"),
            typ: p.s("type"),
            shot: p.s("shot"),
            actor: p.s("actor"),
            other: p.s("other"),
            others: p.strings("others"),
            gesture: p.s("gesture"),
            proof_time: p.f("proof_time"),
            town_shot: p.s("town_shot"),
        });
    }
    let mut exprs = Vec::new();
    for e in j.get("expressions").map(|v| v.arr()).unwrap_or(&[]) {
        exprs.push(Expr {
            actor: e.s("actor"),
            from_shot: e.s("from_shot"),
            to_shot: e.s("to_shot"),
            moment: e.s("moment"),
        });
    }
    let mut mutes = Vec::new();
    for m in j.get("mute_beats").map(|v| v.arr()).unwrap_or(&[]) {
        mutes.push(Mute {
            beat: m.s("beat"),
            shot: m.s("shot"),
            proof: m.s("proof"),
        });
    }
    Ok(Data {
        fps: j.f("fps"),
        duration: j.f("duration"),
        shots,
        proofs,
        exprs,
        mutes,
    })
}

impl J {
    fn at_pair(&self, i: usize) -> (f64, f64) {
        match self.arr().get(i) {
            Some(J::Arr(a)) => (
                a.first().map(|v| v.num()).unwrap_or(0.0),
                a.get(1).map(|v| v.num()).unwrap_or(0.0),
            ),
            _ => (0.0, 0.0),
        }
    }
}

// ---------------------------------------------------------------- the engine's own geometry

fn scale(name: &str) -> f64 {
    match name {
        "nora" => 0.72,
        "sam" => 0.95,
        "mayor" => 1.06,
        "baker" => 1.0,
        "teacher" => 0.98,
        "kid" => 0.68,
        "parade1" => 1.02,
        "parade2" => 0.97,
        "parade3" => 1.04,
        "parade4" => 0.92,
        _ => 0.95,
    }
}

fn height(name: &str) -> f64 {
    scale(name) * 2.85
}

fn smooth(p: f64) -> f64 {
    p * p * (3.0 - 2.0 * p)
}

fn lerp(a: f64, b: f64, p: f64) -> f64 {
    a + (b - a) * p
}

fn actor_pos(shot: &Shot, a: &Actor, t: f64) -> (f64, f64) {
    let d = (shot.end - shot.start).max(1e-6);
    let p = smooth(((t - shot.start) / d).clamp(0.0, 1.0));
    if let Some(m) = a.mov {
        return (lerp(a.x, m.0, p), lerp(a.z, m.1, p));
    }
    (a.x, a.z)
}

fn cam_at(shot: &Shot, t: f64) -> ([f64; 3], [f64; 3], f64) {
    let c = &shot.cam;
    let d = (shot.end - shot.start).max(1e-6);
    let p = smooth(((t - shot.start) / d).clamp(0.0, 1.0));
    let lens = lerp(c.lens.0, c.lens.1, p);
    let dist = lerp(c.dist.0, c.dist.1, p);
    let h = lerp(c.height.0, c.height.1, p);
    let lx = lerp(c.look.0 .0, c.look.1 .0, p);
    let lz = lerp(c.look.0 .1, c.look.1 .1, p);
    let az = c.az.to_radians();
    let pos = [lx + dist * az.sin(), c.look_y + h, lz + dist * az.cos()];
    let look = [lx, c.look_y, lz];
    let fov = 2.0 * (12.0 / lens).atan();
    (pos, look, fov)
}

/// (sx, sy, depth) in 0..1 screen space, sy down; sx/sy are None when the point is behind.
fn project(shot: &Shot, t: f64, pt: [f64; 3]) -> (Option<f64>, Option<f64>, f64) {
    let (pos, look, fov) = cam_at(shot, t);
    let mut f = [look[0] - pos[0], look[1] - pos[1], look[2] - pos[2]];
    let fl = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
    f = [f[0] / fl, f[1] / fl, f[2] / fl];
    let mut r = [-f[2], 0.0, f[0]];
    let rl = (r[0] * r[0] + r[2] * r[2]).sqrt();
    if rl != 0.0 {
        r = [r[0] / rl, 0.0, r[2] / rl];
    }
    let u = [
        r[1] * f[2] - r[2] * f[1],
        r[2] * f[0] - r[0] * f[2],
        r[0] * f[1] - r[1] * f[0],
    ];
    let d = [pt[0] - pos[0], pt[1] - pos[1], pt[2] - pos[2]];
    let depth = d[0] * f[0] + d[1] * f[1] + d[2] * f[2];
    if depth <= 0.05 {
        return (None, None, depth);
    }
    let aspect = 720.0 / 1280.0;
    let tanv = (fov / 2.0).tan();
    let sx = 0.5 + (d[0] * r[0] + d[1] * r[1] + d[2] * r[2]) / depth / (2.0 * tanv * aspect);
    let sy = 0.5 - (d[0] * u[0] + d[1] * u[1] + d[2] * u[2]) / depth / (2.0 * tanv);
    (Some(sx), Some(sy), depth)
}

#[derive(Clone, Copy)]
struct BBox {
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    depth: f64,
    h_frac: f64,
}

fn actor_bbox(shot: &Shot, a: &Actor, t: f64) -> Option<BBox> {
    let (x, z) = actor_pos(shot, a, t);
    let h = height(&a.name);
    let (_, sy_top, depth) = project(shot, t, [x, h, z]);
    let (_, sy_bot, _) = project(shot, t, [x, 0.0, z]);
    let (sx, _, _) = project(shot, t, [x, h / 2.0, z]);
    let sx = sx?;
    let sy_top = sy_top?;
    let sy_bot = sy_bot?;
    // width: profile narrow, front wide, by yaw vs camera azimuth
    let rel = (a.yaw - shot.cam.az).to_radians().cos().abs();
    let w_world = scale(&a.name) * (0.8 + 0.95 * rel);
    let (_, _, fov) = cam_at(shot, t);
    let w_frac = w_world / (2.0 * depth * (fov / 2.0).tan() * (720.0 / 1280.0));
    Some(BBox {
        x0: sx - w_frac / 2.0,
        x1: sx + w_frac / 2.0,
        y0: sy_top.min(sy_bot),
        y1: sy_top.max(sy_bot),
        depth,
        h_frac: (sy_bot - sy_top).abs(),
    })
}

fn find_actor<'a>(shot: &'a Shot, name: &str) -> Option<&'a Actor> {
    shot.actors.iter().find(|a| a.name == name)
}

fn facing(a: &Actor) -> (f64, f64) {
    let y = a.yaw.to_radians();
    (y.sin(), y.cos())
}

fn move_dir(a: &Actor) -> (f64, f64) {
    match a.mov {
        None => (0.0, 0.0),
        Some(m) => {
            let dx = m.0 - a.x;
            let dz = m.1 - a.z;
            let l = (dx * dx + dz * dz).sqrt();
            if l == 0.0 {
                (0.0, 0.0)
            } else {
                (dx / l, dz / l)
            }
        }
    }
}

fn face_dot(shot: &Shot, a: &Actor) -> f64 {
    (a.yaw - shot.cam.az).to_radians().cos()
}

fn clipped_area(bb: &BBox) -> f64 {
    let w = (bb.x1.min(1.0) - bb.x0.max(0.0)).max(0.0);
    let h = (bb.y1.min(1.0) - bb.y0.max(0.0)).max(0.0);
    w * h
}

fn centre(bb: &BBox) -> (f64, f64) {
    ((bb.x0 + bb.x1) / 2.0, (bb.y0 + bb.y1) / 2.0)
}

fn head_visible_frac(shot: &Shot, name: &str, t: f64) -> f64 {
    let a = match find_actor(shot, name) {
        Some(a) => a,
        None => return 0.0,
    };
    let bb = match actor_bbox(shot, a, t) {
        Some(b) => b,
        None => return 0.0,
    };
    if bb.y0 < -0.02 {
        return 0.0;
    }
    let hy1 = bb.y0 + 0.32 * (bb.y1 - bb.y0);
    let others: Vec<BBox> = shot
        .actors
        .iter()
        .filter(|o| o.name != name)
        .filter_map(|o| actor_bbox(shot, o, t))
        .filter(|o| o.depth < bb.depth - 0.05)
        .collect();
    let mut cov = 0;
    let mut tot = 0;
    for i in 0..20 {
        for j in 0..20 {
            let x = bb.x0 + (bb.x1 - bb.x0) * (i as f64 + 0.5) / 20.0;
            let y = bb.y0 + (hy1 - bb.y0) * (j as f64 + 0.5) / 20.0;
            tot += 1;
            if others.iter().any(|o| o.x0 <= x && x <= o.x1 && o.y0 <= y && y <= o.y1) {
                cov += 1;
            }
        }
    }
    1.0 - cov as f64 / tot as f64
}

fn visible_frac(shot: &Shot, hero_name: &str, t: f64) -> f64 {
    let hero = match find_actor(shot, hero_name) {
        Some(h) => h,
        None => return 0.0,
    };
    let hb = match actor_bbox(shot, hero, t) {
        Some(b) => b,
        None => return 0.0,
    };
    let others: Vec<BBox> = shot
        .actors
        .iter()
        .filter(|a| a.name != hero_name)
        .filter_map(|a| actor_bbox(shot, a, t))
        .filter(|o| o.depth < hb.depth - 0.05)
        .collect();
    let mut cov = 0;
    let mut tot = 0;
    for i in 0..20 {
        for j in 0..40 {
            let x = hb.x0 + (hb.x1 - hb.x0) * (i as f64 + 0.5) / 20.0;
            let y = hb.y0 + (hb.y1 - hb.y0) * (j as f64 + 0.5) / 40.0;
            tot += 1;
            if others.iter().any(|o| o.x0 <= x && x <= o.x1 && o.y0 <= y && y <= o.y1) {
                cov += 1;
            }
        }
    }
    1.0 - cov as f64 / tot as f64
}

// ---------------------------------------------------------------- results and formatting

struct Result_ {
    name: String,
    ok: bool,
    detail: String,
    when: Option<String>,
    times: Vec<f64>,
}

struct Ctx {
    results: Vec<Result_>,
}

impl Ctx {
    fn record(&mut self, name: &str, ok: bool, detail: String, when: Option<String>, times: Option<Vec<f64>>) {
        let times = match (times, &when) {
            (Some(t), _) => t,
            (None, Some(w)) => {
                let t = w.trim_end_matches('s');
                match t.parse::<f64>() {
                    Ok(v) => vec![v],
                    Err(_) => Vec::new(),
                }
            }
            (None, None) => Vec::new(),
        };
        let tag = match (&when, ok) {
            (Some(w), false) => format!(" @{w}"),
            _ => String::new(),
        };
        println!("{} {}{}: {}", if ok { "PASS" } else { "FAIL" }, name, tag, detail);
        self.results.push(Result_ {
            name: name.to_string(),
            ok,
            detail,
            when,
            times,
        });
    }
}

fn parse_intervals(spec: &str) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some((a, b)) = part.split_once('-') {
            out.push((a.parse().unwrap_or(0.0), b.parse().unwrap_or(0.0)));
        }
    }
    out
}

/// Python's repr of a list of strings: ['a', 'b']
fn py_list(v: &[String]) -> String {
    let items: Vec<String> = v.iter().map(|s| format!("'{s}'")).collect();
    format!("[{}]", items.join(", "))
}

/// Python's repr of a list of ints: [1, 2]
fn py_list_i(v: &[i64]) -> String {
    let items: Vec<String> = v.iter().map(|x| x.to_string()).collect();
    format!("[{}]", items.join(", "))
}

/// Python's round(x, 1) / round(x): round half to even on the decimal value.
fn py_round(x: f64, dp: usize) -> f64 {
    let s = format!("{:.*}", dp, x);
    s.parse().unwrap_or(x)
}

fn py_bool(b: bool) -> &'static str {
    if b {
        "True"
    } else {
        "False"
    }
}

/// Python's str(float): a whole number keeps its .0 ("4.0", not "4").
fn py_float(x: f64) -> String {
    if x == x.trunc() && x.is_finite() {
        format!("{x:.1}")
    } else {
        format!("{x}")
    }
}

fn py_mod(a: f64, b: f64) -> f64 {
    let r = a % b;
    if r < 0.0 {
        r + b
    } else {
        r
    }
}
impl Ctx {
    fn rec(&mut self, name: &str, ok: bool, detail: String) {
        self.record(name, ok, detail, None, None);
    }
    fn rec_w(&mut self, name: &str, ok: bool, detail: String, when: Option<String>, times: Vec<f64>) {
        self.record(name, ok, detail, when, Some(times));
    }
}

fn by_id<'a>(data: &'a Data, id: &str) -> Option<&'a Shot> {
    data.shots.iter().find(|s| s.id == id)
}

fn times_of(v: &[(f64, String)]) -> Vec<f64> {
    v.iter().map(|(t, _)| *t).collect()
}

fn first_time(v: &[(f64, String)]) -> Option<String> {
    v.first().map(|(t, _)| format!("{t:.1}s"))
}

fn sort_by_time(v: &mut Vec<(f64, String)>) {
    v.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.1.cmp(&b.1))
    });
}

// ---------------------------------------------------------------- the checks

fn check1(ctx: &mut Ctx, data: &Data) {
    let mut bad: Vec<String> = Vec::new();
    for s in &data.shots {
        for (k, missing) in [
            ("size", s.size.is_empty()),
            ("angle", s.angle.is_empty()),
            ("hero", s.hero.is_empty()),
            ("action", s.action.is_empty()),
        ] {
            if missing {
                bad.push(format!("{} missing {}", s.id, k));
            }
        }
        if s.end - s.start > 4.0 + 1e-6 {
            bad.push(format!("{} {:.2}s > 4s", s.id, s.end - s.start));
        }
        if find_actor(s, &s.hero).is_none() {
            bad.push(format!("{} hero {} not in cast", s.id, s.hero));
        }
    }
    let maxd = data.shots.iter().map(|s| s.end - s.start).fold(f64::MIN, f64::max);
    let detail = format!("{} shots, max {:.2}s", data.shots.len(), maxd)
        + &if bad.is_empty() { String::new() } else { format!("; {}", py_list(&bad)) };
    ctx.rec("1 shot_list", bad.is_empty(), detail);
}

fn check2(ctx: &mut Ctx, data: &Data) {
    let mut worst: Vec<(f64, String)> = Vec::new();
    for s in &data.shots {
        if s.size == "WS" {
            continue;
        }
        let t = (s.start + s.end) / 2.0;
        let bb = find_actor(s, &s.hero).and_then(|a| actor_bbox(s, a, t));
        worst.push((bb.map(|b| b.h_frac).unwrap_or(0.0), s.id.clone()));
    }
    sort_by_time(&mut worst);
    let head: Vec<String> = worst
        .iter()
        .take(4)
        .map(|(v, i)| format!("{} {:.0}%", i, v * 100.0))
        .collect();
    let min = worst.first().map(|x| x.0).unwrap_or(0.0);
    ctx.rec(
        "2 framing_check",
        min >= 0.35,
        "hero height min (WS exempt) ".to_string() + &head.join(", "),
    );
}

fn check3(ctx: &mut Ctx, data: &Data) {
    let mut occ: Vec<(f64, String)> = Vec::new();
    for s in &data.shots {
        let t = (s.start + s.end) / 2.0;
        occ.push((visible_frac(s, &s.hero, t), s.id.clone()));
    }
    sort_by_time(&mut occ);
    let head: Vec<String> = occ
        .iter()
        .take(4)
        .map(|(v, i)| format!("{} {:.0}%", i, v * 100.0))
        .collect();
    let min = occ.first().map(|x| x.0).unwrap_or(0.0);
    ctx.rec(
        "3 occlusion_check",
        min >= 0.70,
        "hero visible min ".to_string() + &head.join(", "),
    );
}

fn dot_move(a: &Actor) -> f64 {
    let md = move_dir(a);
    let fc = facing(a);
    md.0 * fc.0 + md.1 * fc.1
}

fn check4(ctx: &mut Ctx, data: &Data) {
    let mut fb: Vec<String> = Vec::new();
    for s in &data.shots {
        for a in &s.actors {
            if (a.pose == "walk" || a.pose == "run") && a.mov.is_some() {
                let _ = dot_move(a);
            }
        }
        let hero = match find_actor(s, &s.hero) {
            Some(h) => h,
            None => continue,
        };
        if s.angle.contains("side") && !s.angle.contains("front") && hero.mov.is_some() {
            let md = move_dir(hero);
            let az = s.cam.az.to_radians();
            let view = (-az.sin(), -az.cos());
            let side = (md.0 * view.0 + md.1 * view.1).abs();
            if side > 0.45 {
                fb.push(format!("{} not side-on ({:.2})", s.id, side));
            }
        }
    }
    for pr in &data.proofs {
        if pr.typ == "backward_walk" {
            if let Some(s) = by_id(data, &pr.shot) {
                if let Some(a) = find_actor(s, &pr.actor) {
                    let dot = dot_move(a);
                    if dot > -0.8 {
                        fb.push(format!("{} facing·move={:.2}", pr.id, dot));
                    }
                }
            }
        }
    }
    let detail = "backward = face opposite move, side camera".to_string()
        + &if fb.is_empty() { String::new() } else { format!("; {}", py_list(&fb)) };
    ctx.rec("4 facing_check", fb.is_empty(), detail);
}

fn check5(ctx: &mut Ctx, data: &Data) -> Vec<String> {
    let mut ap_bad: Vec<String> = Vec::new();
    let mut ap_ok: Vec<String> = Vec::new();
    for pr in &data.proofs {
        let s = match by_id(data, &pr.shot) {
            Some(s) => s,
            None => continue,
        };
        let a = match find_actor(s, &pr.actor) {
            Some(a) => a,
            None => continue,
        };
        let t = pr.proof_time;
        let ok;
        let why;
        match pr.typ.as_str() {
            "backward_walk" => {
                let dot = dot_move(a);
                ok = dot < -0.8 && a.pose == "walk";
                why = format!("face·move={:.2}", dot);
            }
            "forward_run" | "forward_walk" => {
                let dot = dot_move(a);
                ok = dot > 0.8;
                why = format!("face·move={:.2} pose={}", dot, a.pose);
            }
            "gesture" => {
                ok = a.gesture == pr.gesture;
                why = format!("gesture={}", a.gesture);
            }
            "gap_closing" => {
                let o = match find_actor(s, &pr.other) {
                    Some(o) => o,
                    None => continue,
                };
                let gap = |tt: f64| {
                    let pa = actor_pos(s, a, tt);
                    let po = actor_pos(s, o, tt);
                    ((pa.0 - po.0).powi(2) + (pa.1 - po.1).powi(2)).sqrt()
                };
                let g0 = gap(s.start + 0.05);
                let g1 = gap(s.end - 0.05);
                ok = g1 < g0 - 0.3;
                why = format!("gap {:.2}->{:.2}", g0, g1);
            }
            "grab" => {
                let o = match find_actor(s, &pr.other) {
                    Some(o) => o,
                    None => continue,
                };
                let pa = actor_pos(s, a, t);
                let po = actor_pos(s, o, t);
                let fc = facing(a);
                let hand = (
                    pa.0 + fc.0 * 0.95 * scale(&a.name),
                    pa.1 + fc.1 * 0.95 * scale(&a.name),
                );
                let d = ((hand.0 - po.0).powi(2) + (hand.1 - po.1).powi(2)).sqrt();
                ok = a.gesture == "grab" && d <= 0.55;
                why = format!("hand-to-{}={:.2} (<=0.55)", pr.other, d);
            }
            "clear_of_parade" => {
                let o = match find_actor(s, &pr.other) {
                    Some(o) => o,
                    None => continue,
                };
                let pa = actor_pos(s, a, t);
                let po = actor_pos(s, o, t);
                let d = ((pa.0 - po.0).powi(2) + (pa.1 - po.1).powi(2)).sqrt();
                ok = d >= 1.6;
                why = format!("nora-parade={:.2} (>=1.6)", d);
            }
            "hug" => {
                let mut ds = Vec::new();
                for nm in &pr.others {
                    if let Some(o) = find_actor(s, nm) {
                        let pa = actor_pos(s, a, t);
                        let po = actor_pos(s, o, t);
                        ds.push(((pa.0 - po.0).powi(2) + (pa.1 - po.1).powi(2)).sqrt());
                    }
                }
                let maxd = ds.iter().cloned().fold(f64::MIN, f64::max);
                ok = a.gesture == "hug" && maxd <= 1.45;
                let list: Vec<String> = ds.iter().map(|d| format!("{d:.2}")).collect();
                why = format!("mayor-to-kids={} (<=1.45) gesture=hug", py_list(&list));
            }
            "final_contrast" => {
                let sam = find_actor(s, "sam");
                let nora = find_actor(s, "nora");
                let town_id = if pr.town_shot.is_empty() {
                    pr.shot.clone()
                } else {
                    pr.town_shot.clone()
                };
                let town: Vec<&Actor> = by_id(data, &town_id)
                    .map(|ts| {
                        ["baker", "teacher", "kid"]
                            .iter()
                            .filter_map(|n| find_actor(ts, n))
                            .collect()
                    })
                    .unwrap_or_default();
                let (ds, dn) = match (sam, nora) {
                    (Some(sam), Some(nora)) => (dot_move(sam), dot_move(nora)),
                    _ => (0.0, 0.0),
                };
                ok = ds > 0.8 && dn > 0.8 && !town.is_empty() && town.iter().all(|x| dot_move(x) < -0.8);
                why = "sam/nora forward, town backward".to_string();
            }
            "hand_hold" => {
                let o = match find_actor(s, &pr.other) {
                    Some(o) => o,
                    None => continue,
                };
                let pa = actor_pos(s, a, t);
                let po = actor_pos(s, o, t);
                let d = ((pa.0 - po.0).powi(2) + (pa.1 - po.1).powi(2)).sqrt();
                let reachy = |g: &str| g == "grab" || g == "reach" || g == "reach_left";
                ok = d <= 1.15
                    && reachy(&a.gesture)
                    && reachy(&o.gesture)
                    && face_dot(s, a) > 0.8
                    && face_dot(s, o) > 0.8;
                why = format!(
                    "sam-nora={:.2} (<=1.15) gestures={}/{} front-facing",
                    d, a.gesture, o.gesture
                );
            }
            _ => {
                ok = false;
                why = String::new();
            }
        }
        let entry = format!("{}({})", pr.id, why);
        if ok {
            ap_ok.push(entry);
        } else {
            ap_bad.push(entry);
        }
    }
    let mut all = ap_ok.clone();
    all.extend(ap_bad.clone());
    ctx.rec("5 action_proof", ap_bad.is_empty(), all.join("; "));
    ap_bad
}

fn check6(ctx: &mut Ctx, data: &Data) {
    let mut ex_bad: Vec<String> = Vec::new();
    let mut ex_ok: Vec<String> = Vec::new();
    for e in &data.exprs {
        let s_from = by_id(data, &e.from_shot);
        let s_to = by_id(data, &e.to_shot);
        let (a_from, a_to) = match (s_from, s_to) {
            (Some(sf), Some(st)) => (find_actor(sf, &e.actor), find_actor(st, &e.actor)),
            _ => (None, None),
        };
        let frac = match (s_to, a_to) {
            (Some(st), Some(at)) => actor_bbox(st, at, (st.start + st.end) / 2.0)
                .map(|b| b.h_frac)
                .unwrap_or(0.0),
            _ => 0.0,
        };
        let ok = a_from.is_some()
            && a_to.is_some()
            && a_from.unwrap().mood != a_to.unwrap().mood
            && frac >= 0.45;
        let entry = format!(
            "{} {}->{} @{:.0}%",
            e.actor,
            a_from.map(|a| a.mood.clone()).unwrap_or_else(|| "?".to_string()),
            a_to.map(|a| a.mood.clone()).unwrap_or_else(|| "?".to_string()),
            frac * 100.0
        );
        if ok {
            ex_ok.push(entry);
        } else {
            ex_bad.push(entry);
        }
    }
    let mut all = ex_ok.clone();
    all.extend(ex_bad.clone());
    ctx.rec("6 expression_check", ex_bad.is_empty(), all.join("; "));
}

fn check7_script(ctx: &mut Ctx, data: &Data) {
    let mut cap_bad: Vec<String> = Vec::new();
    for s in &data.shots {
        for c in &s.captions {
            if c.sentences > 1 {
                cap_bad.push(format!("{} caption crosses sentence: {}", s.id, c.text));
            }
            if c.text.split_whitespace().count() > 5 && !c.hook && !c.outro {
                cap_bad.push(format!("{} caption too long: {}", s.id, c.text));
            }
            if !c.text.is_empty() && c.text.split_whitespace().count() < 3 {
                cap_bad.push(format!("{} caption under 3 words: {}", s.id, c.text));
            }
        }
    }
    let detail = "cuts on sentence boundaries, 3-5 words".to_string()
        + &if cap_bad.is_empty() { String::new() } else { format!("; {}", py_list(&cap_bad)) };
    ctx.rec("7 caption_lint(script)", cap_bad.is_empty(), detail);
}

fn check8(ctx: &mut Ctx, data: &Data) {
    let s0 = match data.shots.first() {
        Some(s) => s,
        None => {
            ctx.rec("8 hook_check", false, "no shots".to_string());
            return;
        }
    };
    let bb = find_actor(s0, &s0.hero).and_then(|a| actor_bbox(s0, a, 1.0));
    let danger = find_actor(s0, "parade1").and_then(|a| actor_bbox(s0, a, 1.0));
    let in_frame = match danger {
        Some(d) => {
            let cx = (d.x0 + d.x1) / 2.0;
            0.0 < cx && cx < 1.0 && d.y1 > 0.0 && d.y0 < 1.0
        }
        None => false,
    };
    let hf = bb.map(|b| b.h_frac).unwrap_or(0.0);
    ctx.rec(
        "8 hook_check",
        bb.is_some() && hf >= 0.35 && in_frame,
        format!("hero {:.0}% at 1.0s, parade in frame={}", hf * 100.0, py_bool(in_frame)),
    );
}

fn check13(ctx: &mut Ctx, data: &Data) {
    let mut sz_bad: Vec<String> = Vec::new();
    for s in &data.shots {
        let bb = find_actor(s, &s.hero).and_then(|a| actor_bbox(s, a, (s.start + s.end) / 2.0));
        let bb = match bb {
            Some(b) => b,
            None => {
                sz_bad.push(format!("{} hero off-camera", s.id));
                continue;
            }
        };
        let cx = (bb.x0 + bb.x1) / 2.0;
        let cy = (bb.y0 + bb.y1) / 2.0;
        if !(0.08 <= cx && cx <= 0.92 && 0.05 <= cy && cy <= 0.95) {
            sz_bad.push(format!("{} hero centre {:.2},{:.2}", s.id, cx, cy));
        }
    }
    let detail = "hero centre inside safe zone every shot".to_string()
        + &if sz_bad.is_empty() { String::new() } else { format!("; {}", py_list(&sz_bad)) };
    ctx.rec("13 safe_zone_check", sz_bad.is_empty(), detail);
}

fn check14(ctx: &mut Ctx, data: &Data) {
    let mut ct_bad: Vec<String> = Vec::new();
    for s in &data.shots {
        let dur = (s.end - s.start).max(1e-6);
        for a in &s.actors {
            if let Some(m) = a.mov {
                let sp = ((m.0 - a.x).powi(2) + (m.1 - a.z).powi(2)).sqrt() / dur;
                if sp > 2.2 {
                    ct_bad.push(format!("{} {} {:.1}u/s", s.id, a.name, sp));
                }
            }
        }
        if (s.cam.lens.1 - s.cam.lens.0).abs() > 12.0 {
            ct_bad.push(format!("{} lens jump", s.id));
        }
        if (s.cam.dist.1 - s.cam.dist.0).abs() > 1.5 {
            ct_bad.push(format!("{} dist jump", s.id));
        }
    }
    let detail = "actor speed <=2.2u/s, lens/dist moves smooth".to_string()
        + &if ct_bad.is_empty() { String::new() } else { format!("; {}", py_list(&ct_bad)) };
    ctx.rec("14 continuity_check", ct_bad.is_empty(), detail);
}

fn check15(ctx: &mut Ctx, data: &Data) {
    let mut seen: Vec<(Vec<String>, String)> = Vec::new();
    let mut tm_bad: Vec<String> = Vec::new();
    let mut durs: Vec<f64> = Vec::new();
    for s in &data.shots {
        for c in &s.captions {
            let key = (c.words.clone(), c.text.clone());
            if seen.contains(&key) || c.text.is_empty() {
                continue;
            }
            seen.push(key);
            let dur = c.dur.unwrap_or(c.t1 - c.t0);
            durs.push(dur);
            if dur < 0.45 {
                tm_bad.push(format!("{} {:.2}s", c.text, dur));
            }
            if c.text.split_whitespace().count() as f64 / dur.max(1e-6) > 7.5 {
                tm_bad.push(format!("{} too fast", c.text));
            }
        }
    }
    let min = if durs.is_empty() {
        0.0
    } else {
        durs.iter().cloned().fold(f64::MAX, f64::min)
    };
    let detail = format!("{} captions, min {:.2}s", durs.len(), min)
        + &if tm_bad.is_empty() { String::new() } else { format!("; {}", py_list(&tm_bad)) };
    ctx.rec("15 caption_timing_check", tm_bad.is_empty(), detail);
}

fn check16(ctx: &mut Ctx, data: &Data) {
    let last = match data.shots.last() {
        Some(s) => s,
        None => {
            ctx.rec("16 loop_check", false, "no shots".to_string());
            return;
        }
    };
    let first = &data.shots[0];
    let loop_ok = first.hero == "nora"
        && find_actor(first, "parade1").is_some()
        && last.captions.iter().any(|c| c.outro)
        && data.proofs.iter().any(|p| p.typ == "final_contrast");
    ctx.rec("16 loop_check", loop_ok, "hook danger -> final contrast -> outro".to_string());
}

fn check18(ctx: &mut Ctx, data: &Data) {
    let mut of_bad: Vec<(f64, String)> = Vec::new();
    for s in &data.shots {
        for t in [s.start + 0.1, (s.start + s.end) / 2.0, s.end - 0.1] {
            for a in &s.actors {
                let bb = match actor_bbox(s, a, t) {
                    Some(b) => b,
                    None => continue,
                };
                let area = clipped_area(&bb);
                if area > 0.70 {
                    let face_reads = bb.y0 >= -0.02 && face_dot(s, a) > 0.5;
                    if !face_reads {
                        of_bad.push((
                            t,
                            format!(
                                "{} {} fills {:.0}% of frame, head cropped/no face (y0={:.2})",
                                s.id,
                                a.name,
                                area * 100.0,
                                bb.y0
                            ),
                        ));
                    }
                }
            }
        }
    }
    // sorted({round(t, 1): (t, m) for t, m in of_bad}.values()): last message per rounded time
    let mut dedup: Vec<(f64, (f64, String))> = Vec::new();
    for (t, m) in of_bad {
        let k = py_round(t, 1);
        if let Some(slot) = dedup.iter_mut().find(|(kk, _)| *kk == k) {
            slot.1 = (t, m);
        } else {
            dedup.push((k, (t, m)));
        }
    }
    let mut vals: Vec<(f64, String)> = dedup.into_iter().map(|(_, v)| v).collect();
    sort_by_time(&mut vals);
    let detail = "no body >70% of frame without a readable face".to_string()
        + &if vals.is_empty() {
            String::new()
        } else {
            let msgs: Vec<String> = vals.iter().take(4).map(|(_, m)| m.clone()).collect();
            format!("; {}", msgs.join("; "))
        };
    let when = vals.first().map(|(t, _)| format!("{t:.1}s"));
    ctx.rec_w("18 overfill_check", vals.is_empty(), detail, when, times_of(&vals));
}

fn check19(ctx: &mut Ctx, data: &Data) {
    // (shot id, actor, t, why)
    let mut moments: Vec<(String, String, f64, String)> = Vec::new();
    for e in &data.exprs {
        if let Some(s) = by_id(data, &e.to_shot) {
            moments.push((s.id.clone(), e.actor.clone(), (s.start + s.end) / 2.0, e.moment.clone()));
        }
    }
    for pr in &data.proofs {
        let s = match by_id(data, &pr.shot) {
            Some(s) => s,
            None => continue,
        };
        match pr.typ.as_str() {
            "grab" => {
                moments.push((s.id.clone(), pr.actor.clone(), pr.proof_time, "grab".to_string()));
                moments.push((s.id.clone(), pr.other.clone(), pr.proof_time, "grab".to_string()));
            }
            "hug" | "hand_hold" | "final_contrast" => {
                if pr.typ == "final_contrast" {
                    let names = ["sam".to_string(), "nora".to_string()];
                    for s2 in &data.shots {
                        if s2.start >= s.start {
                            for nm in &names {
                                moments.push((
                                    s2.id.clone(),
                                    nm.clone(),
                                    (s2.start + s2.end) / 2.0,
                                    "final".to_string(),
                                ));
                            }
                        }
                    }
                    continue;
                }
                let mut names = vec![pr.actor.clone()];
                names.extend(pr.others.iter().cloned());
                if !pr.other.is_empty() {
                    names.push(pr.other.clone());
                }
                for nm in names {
                    moments.push((s.id.clone(), nm, pr.proof_time, pr.typ.clone()));
                }
            }
            _ => {}
        }
    }
    let mut fv_bad: Vec<(f64, String)> = Vec::new();
    for (sid, nm, t, why) in &moments {
        let s = match by_id(data, sid) {
            Some(s) => s,
            None => continue,
        };
        let a = match find_actor(s, nm) {
            Some(a) => a,
            None => {
                fv_bad.push((*t, format!("{} {} absent at {}", sid, nm, why)));
                continue;
            }
        };
        let hv = head_visible_frac(s, nm, *t);
        let cx = actor_bbox(s, a, *t).map(|b| centre(&b).0).unwrap_or(9.0);
        if hv < 0.50 || face_dot(s, a) < 0.10 || !(0.0..=1.0).contains(&cx) {
            fv_bad.push((
                *t,
                format!(
                    "{} {} face not visible at {} (head {:.0}% visible, face·cam={:.2})",
                    sid,
                    nm,
                    why,
                    hv * 100.0,
                    face_dot(s, a)
                ),
            ));
        }
    }
    sort_by_time(&mut fv_bad);
    let detail = format!("{} emotion/rescue/final face moments visible", moments.len())
        + &if fv_bad.is_empty() {
            String::new()
        } else {
            let msgs: Vec<String> = fv_bad.iter().take(5).map(|(_, m)| m.clone()).collect();
            format!("; {}", msgs.join("; "))
        };
    let when = first_time(&fv_bad);
    ctx.rec_w("19 face_visible", fv_bad.is_empty(), detail, when, times_of(&fv_bad));
}

fn check20(ctx: &mut Ctx, data: &Data) {
    let mut tv_bad: Vec<(f64, String)> = Vec::new();
    let mut tv_ok: Vec<(f64, String)> = Vec::new();
    for pr in &data.proofs {
        if pr.typ != "forward_run" && pr.typ != "grab" {
            continue;
        }
        let s = match by_id(data, &pr.shot) {
            Some(s) => s,
            None => continue,
        };
        let mut names = vec![pr.actor.clone()];
        if pr.typ == "grab" {
            names.push(pr.other.clone());
        }
        for nm in names {
            let a = match find_actor(s, &nm) {
                Some(a) => a,
                None => continue,
            };
            let c0 = actor_bbox(s, a, s.start + 0.05).map(|b| centre(&b)).unwrap_or((0.0, 0.0));
            let c1 = actor_bbox(s, a, s.end - 0.05).map(|b| centre(&b)).unwrap_or((0.0, 0.0));
            let d = ((c1.0 - c0.0).powi(2) + (c1.1 - c0.1).powi(2)).sqrt();
            let entry = (pr.proof_time, format!("{} {} screen travel {:.2} (>=0.20)", pr.id, nm, d));
            if d >= 0.20 {
                tv_ok.push(entry);
            } else {
                tv_bad.push(entry);
            }
        }
    }
    sort_by_time(&mut tv_bad);
    let mut all = tv_ok.clone();
    all.extend(tv_bad.clone());
    let detail: Vec<String> = all.iter().map(|(_, m)| m.clone()).collect();
    let when = first_time(&tv_bad);
    ctx.rec_w("20 travel_check", tv_bad.is_empty(), detail.join("; "), when, times_of(&tv_bad));
}

fn check21(ctx: &mut Ctx, data: &Data) {
    let mut cl_bad: Vec<(f64, String)> = Vec::new();
    let mut cl_ok: Vec<(f64, String)> = Vec::new();
    for pr in &data.proofs {
        if pr.typ != "clear_of_parade" {
            continue;
        }
        let s = match by_id(data, &pr.shot) {
            Some(s) => s,
            None => continue,
        };
        let (a, o) = match (find_actor(s, &pr.actor), find_actor(s, &pr.other)) {
            (Some(a), Some(o)) => (a, o),
            _ => continue,
        };
        let t = pr.proof_time;
        let pa = actor_pos(s, a, t);
        let po = actor_pos(s, o, t);
        let wd = ((pa.0 - po.0).powi(2) + (pa.1 - po.1).powi(2)).sqrt();
        let ca = actor_bbox(s, a, t).map(|b| centre(&b)).unwrap_or((0.0, 0.0));
        let co = actor_bbox(s, o, t).map(|b| centre(&b)).unwrap_or((0.0, 0.0));
        let sd = ((ca.0 - co.0).powi(2) + (ca.1 - co.1).powi(2)).sqrt();
        let ok = wd >= 1.6 && sd >= 0.20;
        let entry = (
            t,
            format!("{} world {:.2} (>=1.6), screen {:.2} (>=0.20)", pr.id, wd, sd),
        );
        if ok {
            cl_ok.push(entry);
        } else {
            cl_bad.push(entry);
        }
    }
    let mut all = cl_ok.clone();
    all.extend(cl_bad.clone());
    let msgs: Vec<String> = all.iter().map(|(_, m)| m.clone()).collect();
    let detail = if msgs.is_empty() {
        "no clearance proof declared".to_string()
    } else {
        msgs.join("; ")
    };
    let when = first_time(&cl_bad);
    ctx.rec_w(
        "21 clearance_check",
        !cl_ok.is_empty() && cl_bad.is_empty(),
        detail,
        when,
        times_of(&cl_bad),
    );
}

fn check22(ctx: &mut Ctx, data: &Data) {
    let cast = |w: &str| -> Option<&'static str> {
        match w {
            "sam" => Some("sam"),
            "nora" => Some("nora"),
            "mayor" => Some("mayor"),
            "baker" => Some("baker"),
            "bakers" => Some("baker"),
            "teacher" => Some("teacher"),
            "teachers" => Some("teacher"),
            "sister" => Some("nora"),
            _ => None,
        }
    };
    // (caption text, actor, shot id, t0)
    let mut found: Vec<(String, String, String, f64)> = Vec::new();
    for s in &data.shots {
        for c in &s.captions {
            if c.text.is_empty() {
                continue;
            }
            let lower = c.text.to_lowercase().replace("'s", "");
            let mut named: Vec<String> = Vec::new();
            for w in lower.split_whitespace() {
                if let Some(nm) = cast(w) {
                    if !named.iter().any(|x| x == nm) {
                        named.push(nm.to_string());
                    }
                }
            }
            for nm in named {
                found.push((c.text.clone(), nm, s.id.clone(), c.t0));
            }
        }
    }
    // pass if visible in ANY shot carrying the caption
    let mut sync: Vec<((String, String), bool, f64)> = Vec::new();
    for (text, nm, sid, t0) in &found {
        let s = match by_id(data, sid) {
            Some(s) => s,
            None => continue,
        };
        let mut vis = false;
        if let Some(a) = find_actor(s, nm) {
            for f in [0.15, 0.5, 0.85] {
                let t = s.start + f * (s.end - s.start);
                if let Some(bb) = actor_bbox(s, a, t) {
                    let (cx, cy) = centre(&bb);
                    let area = clipped_area(&bb);
                    let full = ((bb.x1 - bb.x0) * (bb.y1 - bb.y0)).max(1e-6);
                    if (0.0..=1.0).contains(&cx) && (0.02..=0.98).contains(&cy) && area >= 0.3 * full {
                        vis = true;
                    }
                }
            }
        }
        let key = (text.clone(), nm.clone());
        if let Some(slot) = sync.iter_mut().find(|(k, _, _)| *k == key) {
            slot.1 = slot.1 || vis;
            if *t0 < slot.2 {
                slot.2 = *t0;
            }
        } else {
            sync.push((key, vis, *t0));
        }
    }
    let mut cs_fail: Vec<(f64, String)> = sync
        .iter()
        .filter(|(_, v, _)| !*v)
        .map(|((text, nm), _, t0)| (*t0, format!("'{}' names {}, not in frame", text, nm)))
        .collect();
    sort_by_time(&mut cs_fail);
    let detail = format!("{} named-character captions synced", sync.len())
        + &if cs_fail.is_empty() {
            String::new()
        } else {
            let msgs: Vec<String> = cs_fail.iter().take(5).map(|(_, m)| m.clone()).collect();
            format!("; {}", msgs.join("; "))
        };
    let when = first_time(&cs_fail);
    ctx.rec_w("22 caption_cast_sync", cs_fail.is_empty(), detail, when, times_of(&cs_fail));
}

fn check23(ctx: &mut Ctx, data: &Data) {
    let rules: [(&str, &str, &[&str]); 12] = [
        ("S03", "mayor", &["calm", "happy"]),
        ("S04", "mayor", &["calm", "happy"]),
        ("S08b", "sam", &["scared", "worried"]),
        ("S11", "nora", &["scared", "surprised"]),
        ("S13a", "mayor", &["stern"]),
        ("S13b", "mayor", &["surprised"]),
        ("S15", "mayor", &["joy", "happy"]),
        ("S16", "sam", &["happy", "joy"]),
        ("S17", "sam", &["happy", "joy"]),
        ("S17", "nora", &["happy", "joy"]),
        ("S18", "sam", &["happy", "joy"]),
        ("S18", "nora", &["happy", "joy"]),
    ];
    let mut md_bad: Vec<(f64, String)> = Vec::new();
    for (sid, nm, allowed) in rules {
        let s = match data.shots.iter().find(|x| x.id.starts_with(sid)) {
            Some(s) => s,
            None => continue,
        };
        if let Some(a) = find_actor(s, nm) {
            if !allowed.contains(&a.mood.as_str()) {
                let mut sorted: Vec<&str> = allowed.to_vec();
                sorted.sort();
                md_bad.push((
                    (s.start + s.end) / 2.0,
                    format!("{} {} mood={}, expected {}", s.id, nm, a.mood, sorted.join("/")),
                ));
            }
        }
    }
    sort_by_time(&mut md_bad);
    let detail = "moods match beats (mayor normal early, stern->surprised->joy, final happy)".to_string()
        + &if md_bad.is_empty() {
            String::new()
        } else {
            let msgs: Vec<String> = md_bad.iter().map(|(_, m)| m.clone()).collect();
            format!("; {}", msgs.join("; "))
        };
    let when = first_time(&md_bad);
    ctx.rec_w("23 mood_check", md_bad.is_empty(), detail, when, times_of(&md_bad));
}

fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn check24(ctx: &mut Ctx, data: &Data) {
    let mut st_bad: Vec<(f64, String)> = Vec::new();
    let mut run_start: Option<f64> = None;
    let mut run_key: Option<(String, String, f64)> = None;
    let mut prev_end = 0.0f64;
    for idx in 0..=data.shots.len() {
        let s = data.shots.get(idx);
        let key = s.map(|s| (s.hero.clone(), s.angle.clone(), s.cam.az));
        if key != run_key {
            if let (Some(k), Some(rs)) = (run_key.clone(), run_start) {
                let dur = prev_end - rs;
                if dur > 4.0 {
                    st_bad.push((rs, format!("{} {} angle fixed {:.1}s (>4s)", k.0, k.1, dur)));
                }
            }
            run_key = key;
            run_start = s.map(|s| s.start);
        }
        if let Some(s) = s {
            prev_end = s.end;
            let (p0, l0, _) = cam_at(s, s.start + 0.01);
            let (p1, l1, _) = cam_at(s, s.end - 0.01);
            let moved = dist3(p0, p1) + dist3(l0, l1);
            if moved < 0.05 && (s.cam.lens.1 - s.cam.lens.0).abs() < 2.0 {
                st_bad.push((s.start, format!("{} camera static inside shot", s.id)));
            }
        }
    }
    sort_by_time(&mut st_bad);
    let detail = "no fixed angle over 4s, camera moves every shot".to_string()
        + &if st_bad.is_empty() {
            String::new()
        } else {
            let msgs: Vec<String> = st_bad.iter().map(|(_, m)| m.clone()).collect();
            format!("; {}", msgs.join("; "))
        };
    let when = first_time(&st_bad);
    ctx.rec_w("24 static_shot_check", st_bad.is_empty(), detail, when, times_of(&st_bad));
}

fn head_bbox(shot: &Shot, a: &Actor, t: f64) -> Option<(f64, f64, f64, f64)> {
    let (x, z) = actor_pos(shot, a, t);
    let sc = scale(&a.name);
    let (sx, sy_top, depth) = project(shot, t, [x, 2.85 * sc, z]);
    let (_, sy_bot, _) = project(shot, t, [x, 2.02 * sc, z]);
    let sx = sx?;
    let sy_top = sy_top?;
    let sy_bot = sy_bot?;
    let (_, _, fov) = cam_at(shot, t);
    let w = 0.80 * sc / (2.0 * depth * (fov / 2.0).tan() * (720.0 / 1280.0));
    Some((sx - w / 2.0, sx + w / 2.0, sy_top, sy_bot))
}

fn check28(ctx: &mut Ctx, data: &Data) {
    let mut hd_bad: Vec<(f64, String)> = Vec::new();
    for s in &data.shots {
        let a = match find_actor(s, &s.hero) {
            Some(a) => a,
            None => continue,
        };
        let mut t = s.start;
        while t < s.end - 1e-6 {
            let bb = head_bbox(s, a, t);
            let bad = match bb {
                None => true,
                Some((x0, x1, y0, y1)) => x0 < 0.0 || x1 > 1.0 || y0 < 0.0 || y1 > 1.0,
            };
            if bad {
                let msg = match bb {
                    Some((x0, x1, y0, y1)) => format!(
                        "{} {} head cropped [{:.2},{:.2}]x[{:.2},{:.2}]",
                        s.id, s.hero, x0, x1, y0, y1
                    ),
                    None => format!("{} {} head off-camera", s.id, s.hero),
                };
                hd_bad.push((t, msg));
                break;
            }
            t += 0.1;
        }
    }
    let detail = "hero head fully in frame every shot".to_string()
        + &if hd_bad.is_empty() {
            String::new()
        } else {
            let msgs: Vec<String> = hd_bad.iter().take(6).map(|(_, m)| m.clone()).collect();
            format!("; {}", msgs.join("; "))
        };
    let when = first_time(&hd_bad);
    ctx.rec_w("28 head_in_frame", hd_bad.is_empty(), detail, when, times_of(&hd_bad));
}

fn check29(ctx: &mut Ctx, data: &Data) {
    let mut tn_bad: Vec<(f64, String)> = Vec::new();
    let mut tn_ok: Vec<(f64, String)> = Vec::new();
    let shots = &data.shots;
    let mut i = 0usize;
    while i < shots.len() {
        let mut j = i;
        while j + 1 < shots.len() && shots[j + 1].hero == shots[i].hero {
            j += 1;
        }
        let run = &shots[i..=j];
        let hero = run[0].hero.clone();
        let yaws: Vec<f64> = run
            .iter()
            .filter_map(|s| find_actor(s, &hero).map(|a| a.yaw))
            .collect();
        let span = yaws.iter().cloned().fold(f64::MIN, f64::max)
            - yaws.iter().cloned().fold(f64::MAX, f64::min);
        if span >= 90.0 {
            let rels: Vec<f64> = run
                .iter()
                .filter_map(|s| {
                    find_actor(s, &hero).map(|a| py_mod(a.yaw - s.cam.az + 180.0, 360.0) - 180.0).map(|r| r.abs())
                })
                .collect();
            let back = rels.iter().any(|r| *r > 135.0);
            let side = rels.iter().any(|r| *r >= 60.0 && *r <= 120.0);
            let front = rels.iter().any(|r| *r < 45.0);
            let mut missing: Vec<String> = Vec::new();
            if !back {
                missing.push("back".to_string());
            }
            if !side {
                missing.push("side".to_string());
            }
            if !front {
                missing.push("front".to_string());
            }
            let rels_i: Vec<i64> = rels.iter().map(|r| py_round(*r, 0) as i64).collect();
            let msg = format!(
                "{} turn {}-{} rel-yaw {}",
                hero,
                run[0].id,
                run[run.len() - 1].id,
                py_list_i(&rels_i)
            ) + &if !missing.is_empty() {
                format!(" missing {}", py_list(&missing))
            } else {
                " back+side+front".to_string()
            };
            let entry = (run[0].start, msg);
            if missing.is_empty() {
                tn_ok.push(entry);
            } else {
                tn_bad.push(entry);
            }
        }
        i = j + 1;
    }
    let mut all = tn_ok.clone();
    all.extend(tn_bad.clone());
    let msgs: Vec<String> = all.iter().map(|(_, m)| m.clone()).collect();
    let detail = if msgs.is_empty() {
        "no turn declared".to_string()
    } else {
        msgs.join("; ")
    };
    let when = first_time(&tn_bad);
    ctx.rec_w(
        "29 turn_proof",
        (!tn_ok.is_empty() || !tn_bad.is_empty()) && tn_bad.is_empty(),
        detail,
        when,
        times_of(&tn_bad),
    );
}

fn hand_centres(shot: &Shot, a: &Actor, t: f64) -> Vec<(f64, f64)> {
    let p = actor_pos(shot, a, t);
    let yaw = a.yaw.to_radians();
    let sc = scale(&a.name);
    let sides: Vec<f64> = match a.gesture.as_str() {
        "grab" => vec![-1.0, 1.0],
        "reach" => vec![1.0],
        "reach_left" => vec![-1.0],
        _ => Vec::new(),
    };
    let mut out = Vec::new();
    for side in sides {
        let lx = side * 0.7 * sc;
        let lz = 0.87 * sc;
        out.push((
            p.0 + yaw.cos() * lx + yaw.sin() * lz,
            p.1 - yaw.sin() * lx + yaw.cos() * lz,
        ));
    }
    out
}

fn check30(ctx: &mut Ctx, data: &Data) {
    let mut hc_bad: Vec<(f64, String)> = Vec::new();
    let mut hc_ok: Vec<(f64, String)> = Vec::new();
    for pr in &data.proofs {
        if pr.typ != "grab" && pr.typ != "hand_hold" {
            continue;
        }
        let s = match by_id(data, &pr.shot) {
            Some(s) => s,
            None => continue,
        };
        let (a, o) = match (find_actor(s, &pr.actor), find_actor(s, &pr.other)) {
            (Some(a), Some(o)) => (a, o),
            _ => continue,
        };
        let mut worst_gap = -9.0f64;
        let mut worst_t = s.start;
        let mut t = s.start;
        while t < s.end - 1e-6 {
            let ha = hand_centres(s, a, t);
            let ho = hand_centres(s, o, t);
            if ha.is_empty() || ho.is_empty() {
                worst_gap = 9.0;
                worst_t = t;
                break;
            }
            let mut d = f64::MAX;
            for x in &ha {
                for y in &ho {
                    let v = ((x.0 - y.0).powi(2) + (x.1 - y.1).powi(2)).sqrt();
                    if v < d {
                        d = v;
                    }
                }
            }
            if d - 0.34 > worst_gap {
                worst_gap = d - 0.34;
                worst_t = t;
            }
            t += 0.1;
        }
        let entry = (
            worst_t,
            format!("{} hand surface gap max {:.2} (<=0.05 = touching)", pr.id, worst_gap),
        );
        if worst_gap <= 0.05 {
            hc_ok.push(entry);
        } else {
            hc_bad.push(entry);
        }
    }
    sort_by_time(&mut hc_bad);
    let mut all = hc_ok.clone();
    all.extend(hc_bad.clone());
    let msgs: Vec<String> = all.iter().map(|(_, m)| m.clone()).collect();
    let detail = if msgs.is_empty() {
        "no grab/hand-hold proof declared".to_string()
    } else {
        msgs.join("; ")
    };
    let when = first_time(&hc_bad);
    ctx.rec_w(
        "30 hand_contact",
        !hc_ok.is_empty() && hc_bad.is_empty(),
        detail,
        when,
        times_of(&hc_bad),
    );
}

fn check31(ctx: &mut Ctx, data: &Data) {
    let mut sd_bad: Vec<(f64, String)> = Vec::new();
    let mut sd_ok: Vec<(f64, String)> = Vec::new();
    for pr in &data.proofs {
        if pr.typ != "clear_of_parade" {
            continue;
        }
        let s = match by_id(data, &pr.shot) {
            Some(s) => s,
            None => continue,
        };
        let hero = match find_actor(s, &pr.actor) {
            Some(h) => h,
            None => continue,
        };
        let parade: Vec<&Actor> = s.actors.iter().filter(|a| a.name.starts_with("parade")).collect();
        let mut worst = 99.0f64;
        let mut worst_t = s.start;
        let mut t = s.start;
        while t < s.end - 1e-6 {
            let pa = actor_pos(s, hero, t);
            for o in &parade {
                let po = actor_pos(s, o, t);
                let d = ((pa.0 - po.0).powi(2) + (pa.1 - po.1).powi(2)).sqrt();
                if d < worst {
                    worst = d;
                    worst_t = t;
                }
            }
            t += 0.1;
        }
        let entry = (
            worst_t,
            format!("{} min hero-parade {:.2} (>=2.0 = two person-widths)", pr.id, worst),
        );
        if worst >= 2.0 {
            sd_ok.push(entry);
        } else {
            sd_bad.push(entry);
        }
    }
    let mut all = sd_ok.clone();
    all.extend(sd_bad.clone());
    let msgs: Vec<String> = all.iter().map(|(_, m)| m.clone()).collect();
    let detail = if msgs.is_empty() {
        "no rescue proof declared".to_string()
    } else {
        msgs.join("; ")
    };
    let when = first_time(&sd_bad);
    ctx.rec_w(
        "31 safe_distance",
        !sd_ok.is_empty() && sd_bad.is_empty(),
        detail,
        when,
        times_of(&sd_bad),
    );
}

fn check32(ctx: &mut Ctx, data: &Data) {
    let mut ss_bad: Vec<(f64, String)> = Vec::new();
    let mut ss_ok: Vec<(f64, String)> = Vec::new();
    for s in &data.shots {
        if s.size != "WS" {
            continue;
        }
        let mut tallest = 0.0f64;
        let mut who = String::new();
        let mut wt = s.start;
        for t in [s.start + 0.05, (s.start + s.end) / 2.0, s.end - 0.05] {
            for a in &s.actors {
                if let Some(bb) = actor_bbox(s, a, t) {
                    if bb.h_frac > tallest {
                        tallest = bb.h_frac;
                        who = a.name.clone();
                        wt = t;
                    }
                }
            }
        }
        let entry = (
            wt,
            format!("{} WS tallest {} {:.0}% (<=35%)", s.id, who, tallest * 100.0),
        );
        if tallest <= 0.35 {
            ss_ok.push(entry);
        } else {
            ss_bad.push(entry);
        }
    }
    let mut all = ss_ok.clone();
    all.extend(ss_bad.clone());
    let msgs: Vec<String> = all.iter().map(|(_, m)| m.clone()).collect();
    let detail = if msgs.is_empty() {
        "no WS shot declared".to_string()
    } else {
        msgs.join("; ")
    };
    let when = first_time(&ss_bad);
    ctx.rec_w(
        "32 shot_size_match",
        (!ss_ok.is_empty() || !ss_bad.is_empty()) && ss_bad.is_empty(),
        detail,
        when,
        times_of(&ss_bad),
    );
}

fn actor_moving(a: &Actor) -> bool {
    if a.pose == "walk" || a.pose == "run" || a.gesture == "wave" {
        return true;
    }
    match a.mov {
        Some(m) => ((m.0 - a.x).powi(2) + (m.1 - a.z).powi(2)).sqrt() > 0.15,
        None => false,
    }
}

fn check33(ctx: &mut Ctx, data: &Data) {
    let mut fz_bad: Vec<(f64, String)> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for s in &data.shots {
        for a in &s.actors {
            if !names.contains(&a.name) {
                names.push(a.name.clone());
            }
        }
    }
    names.sort();
    for nm in &names {
        let mut span_start: Option<f64> = None;
        let mut span_end = 0.0f64;
        for idx in 0..=data.shots.len() {
            let s = data.shots.get(idx);
            let mut frozen = false;
            if let Some(s) = s {
                if let Some(a) = find_actor(s, nm) {
                    if !actor_moving(a) {
                        if let Some(bb) = actor_bbox(s, a, (s.start + s.end) / 2.0) {
                            frozen = clipped_area(&bb) > 0.01;
                        }
                    }
                }
            }
            if frozen {
                let s = s.unwrap();
                if span_start.is_none() {
                    span_start = Some(s.start);
                }
                span_end = s.end;
            } else {
                if let Some(st) = span_start {
                    if span_end - st > 2.0 {
                        fz_bad.push((
                            st,
                            format!(
                                "{} frozen {:.1}-{:.1}s ({:.1}s > 2s)",
                                nm,
                                st,
                                span_end,
                                span_end - st
                            ),
                        ));
                    }
                }
                span_start = None;
                span_end = 0.0;
            }
        }
    }
    sort_by_time(&mut fz_bad);
    let detail = "no visible character frozen over 2s".to_string()
        + &if fz_bad.is_empty() {
            String::new()
        } else {
            let msgs: Vec<String> = fz_bad.iter().map(|(_, m)| m.clone()).collect();
            format!("; {}", msgs.join("; "))
        };
    let when = first_time(&fz_bad);
    ctx.rec_w("33 frozen_pose", fz_bad.is_empty(), detail, when, times_of(&fz_bad));
}

type Obb = ((f64, f64), [(f64, f64); 2], [f64; 2]);

fn torso_obb(shot: &Shot, a: &Actor, t: f64) -> Obb {
    let p = actor_pos(shot, a, t);
    let yaw = a.yaw.to_radians();
    let sc = scale(&a.name);
    let axes = [(yaw.cos(), -yaw.sin()), (yaw.sin(), yaw.cos())];
    (p, axes, [0.50 * sc, 0.26 * sc])
}

fn obb_overlap(a: Obb, b: Obb) -> bool {
    let mut axes: Vec<(f64, f64)> = a.1.to_vec();
    axes.extend(b.1.to_vec());
    for ax in axes {
        let proj = |o: &Obb| {
            let c = o.0 .0 * ax.0 + o.0 .1 * ax.1;
            let r: f64 = (0..2).map(|k| o.2[k] * (o.1[k].0 * ax.0 + o.1[k].1 * ax.1).abs()).sum();
            (c - r, c + r)
        };
        let (a1, a2) = proj(&a);
        let (b1, b2) = proj(&b);
        if a2 <= b1 || b2 <= a1 {
            return false;
        }
    }
    true
}

fn check34(ctx: &mut Ctx, data: &Data) {
    let mut ix_bad: Vec<(String, String, String, f64)> = Vec::new();
    for s in &data.shots {
        let mut t = s.start;
        while t < s.end - 1e-6 {
            for ii in 0..s.actors.len() {
                for jj in (ii + 1)..s.actors.len() {
                    let a = &s.actors[ii];
                    let b = &s.actors[jj];
                    let already = ix_bad
                        .iter()
                        .any(|(sid, x, y, _)| sid == &s.id && x == &a.name && y == &b.name);
                    if !already && obb_overlap(torso_obb(s, a, t), torso_obb(s, b, t)) {
                        ix_bad.push((s.id.clone(), a.name.clone(), b.name.clone(), t));
                    }
                }
            }
            t += 0.1;
        }
    }
    let mut ix_list: Vec<(f64, String)> = ix_bad
        .iter()
        .map(|(sid, a, b, t)| (*t, format!("{} {} inside {}", sid, a, b)))
        .collect();
    sort_by_time(&mut ix_list);
    let detail = "no body inside another body".to_string()
        + &if ix_list.is_empty() {
            String::new()
        } else {
            let msgs: Vec<String> = ix_list.iter().take(8).map(|(_, m)| m.clone()).collect();
            format!("; {}", msgs.join("; "))
        };
    let when = first_time(&ix_list);
    ctx.rec_w("34 intersection_check", ix_list.is_empty(), detail, when, times_of(&ix_list));
}

fn check10_predicates(ctx: &mut Ctx, data: &Data, ap_bad: &[String]) {
    let bad_ids: Vec<String> = ap_bad
        .iter()
        .map(|x| x.split('(').next().unwrap_or("").to_string())
        .collect();
    let mut mute_bad: Vec<String> = Vec::new();
    for mb in &data.mutes {
        let s = match by_id(data, &mb.shot) {
            Some(s) => s,
            None => continue,
        };
        let vis = visible_frac(s, &s.hero, (s.start + s.end) / 2.0);
        if !mb.proof.is_empty() && bad_ids.contains(&mb.proof) {
            mute_bad.push(mb.beat.clone());
        }
        if vis < 0.70 {
            mute_bad.push(format!("{} hero {:.0}% visible", mb.beat, vis * 100.0));
        }
    }
    let detail = format!(
        "{} beats readable without sound/captions (visual predicates)",
        data.mutes.len()
    ) + &if mute_bad.is_empty() { String::new() } else { format!("; {}", py_list(&mute_bad)) };
    ctx.rec("10 mute_test(predicates)", mute_bad.is_empty(), detail);
}
// ---------------------------------------------------------------- pixels

use image::imageops::FilterType;

const TW: u32 = 288;
const TH: u32 = 512;

fn load_rgb(path: &Path) -> Option<image::RgbImage> {
    let img = image::open(path).ok()?;
    Some(img.to_rgb8())
}

/// The frame at 360x640 as floats, the way numpy reads PIL's resize: (h, w, 3) row-major.
fn load_small(path: &Path) -> Option<Vec<f64>> {
    let img = load_rgb(path)?;
    let small = image::imageops::resize(&img, 360, 640, FilterType::CatmullRom);
    let mut out = Vec::with_capacity(360 * 640 * 3);
    for p in small.pixels() {
        out.push(p[0] as f64);
        out.push(p[1] as f64);
        out.push(p[2] as f64);
    }
    Some(out)
}

fn frame_path(dir: &Path, n: i64) -> PathBuf {
    dir.join(format!("f_{n:04}.png"))
}

fn glyph(c: char) -> [u8; 7] {
    let c = c.to_ascii_uppercase();
    match c {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111],
        '3' => [0b11111, 0b00010, 0b00100, 0b00010, 0b00001, 0b10001, 0b01110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        '.' => [0, 0, 0, 0, 0, 0b01100, 0b01100],
        ':' => [0, 0b01100, 0b01100, 0, 0b01100, 0b01100, 0],
        '-' => [0, 0, 0, 0b11111, 0, 0, 0],
        '_' => [0, 0, 0, 0, 0, 0, 0b11111],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        _ => [0; 7],
    }
}

fn draw_text(img: &mut image::RgbImage, x: u32, y: u32, s: &str, scale: u32, col: [u8; 3]) {
    let (w, h) = (img.width(), img.height());
    let mut cx = x;
    for ch in s.chars() {
        let g = glyph(ch);
        for (ry, row) in g.iter().enumerate() {
            for rx in 0..5u32 {
                if row & (1 << (4 - rx)) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = cx + rx * scale + sx;
                            let py = y + ry as u32 * scale + sy;
                            if px < w && py < h {
                                img.put_pixel(px, py, image::Rgb(col));
                            }
                        }
                    }
                }
            }
        }
        cx += 6 * scale;
    }
}

fn save_jpeg(img: &image::RgbImage, path: &str, quality: u8) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{path}: {e}"))?;
    let mut w = std::io::BufWriter::new(file);
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut w, quality);
    img.write_with_encoder(enc).map_err(|e| format!("{path}: {e}"))?;
    Ok(())
}

fn check7_pixels(ctx: &mut Ctx, data: &Data, frames: &Path) {
    let fps = data.fps;
    let n = (5.0 * fps) as i64;
    let path = frame_path(frames, n);
    let img = match load_rgb(&path) {
        Some(i) => i,
        None => {
            ctx.rec(
                "7 caption_lint(pixels)",
                false,
                format!("frame f_{n:04}.png missing"),
            );
            return;
        }
    };
    let (w, h) = (img.width(), img.height());
    let mut pill_rows: Vec<u32> = Vec::new();
    let mut y = (h as f64 * 0.45) as u32;
    while y < h {
        let mut white = 0u32;
        let mut x = 0u32;
        while x < w {
            let p = img.get_pixel(x, y);
            if p[0] > 225 && p[1] > 225 && p[2] > 225 {
                white += 1;
            }
            x += 4;
        }
        if white as f64 > (w as f64 / 4.0) * 0.55 {
            pill_rows.push(y);
        }
        y += 1;
    }
    if let (Some(first), Some(last)) = (pill_rows.first(), pill_rows.last()) {
        let centre = (*first as f64 + *last as f64) / 2.0 / h as f64;
        ctx.rec(
            "7 caption_lint(pixels)",
            (0.64..=0.76).contains(&centre),
            format!("pill centre at {:.1}% height (target ~70%)", centre * 100.0),
        );
    } else {
        ctx.rec("7 caption_lint(pixels)", false, "caption pill not found".to_string());
    }
}

fn check9_sheet(ctx: &mut Ctx, data: &Data, frames: &Path, sheet_path: Option<&str>) {
    let fps = data.fps;
    let picks: Vec<(String, f64)> = data
        .shots
        .iter()
        .map(|s| (s.id.clone(), (s.start + s.end) / 2.0))
        .collect();
    let cols: u32 = 5;
    let rows = (picks.len() as f64 / cols as f64).ceil() as u32;
    let mut sheet = image::RgbImage::from_pixel(cols * TW, rows * (TH + 22), image::Rgb([20, 20, 24]));
    let mut missing: Vec<String> = Vec::new();
    for (i, (label, t)) in picks.iter().enumerate() {
        let fp = frame_path(frames, (*t * fps) as i64);
        let img = match load_rgb(&fp) {
            Some(i) => i,
            None => {
                missing.push(label.clone());
                continue;
            }
        };
        let thumb = image::imageops::resize(&img, TW, TH, FilterType::CatmullRom);
        let x = (i as u32 % cols) * TW;
        let y = (i as u32 / cols) * (TH + 22);
        image::imageops::overlay(&mut sheet, &thumb, x as i64, (y + 22) as i64);
        draw_text(&mut sheet, x + 6, y + 5, &format!("{} {:.1}s", label, t), 1, [255, 255, 255]);
    }
    if let Some(p) = sheet_path {
        if let Err(e) = save_jpeg(&sheet, p, 88) {
            eprintln!("{e}");
        }
    }
    for pr in &data.proofs {
        if !frame_path(frames, (pr.proof_time * fps) as i64).exists() {
            missing.push(pr.id.clone());
        }
    }
    let target = sheet_path.unwrap_or("None");
    let detail = format!("{} shot frames -> {}", picks.len(), target)
        + &if missing.is_empty() { String::new() } else { format!("; missing {}", py_list(&missing)) };
    ctx.rec("9 contact_sheet", missing.is_empty(), detail);
}

fn check10_sheet(ctx: &mut Ctx, data: &Data, frames: &Path, mute_path: &str) {
    let fps = data.fps;
    let picks: Vec<(String, f64)> = data
        .mutes
        .iter()
        .filter_map(|mb| {
            by_id(data, &mb.shot).map(|s| {
                let label: String = mb.beat.chars().take(28).collect();
                (label, (s.start + s.end) / 2.0)
            })
        })
        .collect();
    let cols: u32 = 4;
    let rows = (picks.len() as f64 / 4.0).ceil() as u32;
    let mut sheet = image::RgbImage::from_pixel(cols * TW, rows * (TH + 22), image::Rgb([20, 20, 24]));
    for (i, (label, t)) in picks.iter().enumerate() {
        let fp = frame_path(frames, (*t * fps) as i64);
        let mut img = match load_rgb(&fp) {
            Some(i) => i,
            None => continue,
        };
        // mask the caption pill band (62%-78% height)
        let h = img.height();
        let y0 = (h as f64 * 0.62) as u32;
        let y1 = (h as f64 * 0.78) as u32;
        for y in y0..y1.min(h) {
            for x in 0..img.width() {
                img.put_pixel(x, y, image::Rgb([30, 30, 36]));
            }
        }
        let thumb = image::imageops::resize(&img, TW, TH, FilterType::CatmullRom);
        let x = (i as u32 % cols) * TW;
        let y = (i as u32 / cols) * (TH + 22);
        image::imageops::overlay(&mut sheet, &thumb, x as i64, (y + 22) as i64);
        draw_text(&mut sheet, x + 6, y + 5, label, 1, [255, 255, 255]);
    }
    if let Err(e) = save_jpeg(&sheet, mute_path, 88) {
        eprintln!("{e}");
    }
    ctx.rec(
        "10 mute_test(sheet)",
        true,
        format!("caption-masked beat sheet -> {mute_path}"),
    );
}

fn check11_12_17(ctx: &mut Ctx, data: &Data, frames: &Path) {
    let fps_i = data.fps as i64;
    let mut osc_vals: Vec<f64> = Vec::new();
    let mut hard_vals: Vec<f64> = Vec::new();
    let mut inter_vals: Vec<f64> = Vec::new();
    let mut jump_vals: Vec<f64> = Vec::new();
    for s in &data.shots {
        let mid = (((s.start + s.end) / 2.0) * fps_i as f64) as i64;
        let trio: Vec<Option<Vec<f64>>> = [mid - 1, mid, mid + 1]
            .iter()
            .map(|f| load_small(&frame_path(frames, *f)))
            .collect();
        if trio.iter().any(|t| t.is_none()) {
            continue;
        }
        let a = trio[0].as_ref().unwrap();
        let b = trio[1].as_ref().unwrap();
        let c = trio[2].as_ref().unwrap();
        let n = 360 * 640;
        let mut osc = 0usize;
        let mut jump = 0.0f64;
        let mut ch_a = [0.0f64; 3];
        let mut ch_b = [0.0f64; 3];
        for i in 0..n {
            let mut d1 = [0.0f64; 3];
            let mut d2 = [0.0f64; 3];
            for k in 0..3 {
                d1[k] = b[i * 3 + k] - a[i * 3 + k];
                d2[k] = c[i * 3 + k] - b[i * 3 + k];
                ch_a[k] += a[i * 3 + k];
                ch_b[k] += b[i * 3 + k];
            }
            let big = d1.iter().any(|v| v.abs() > 60.0) && d2.iter().any(|v| v.abs() > 60.0);
            let flip = (0..3).any(|k| d1[k] * d2[k] < 0.0);
            if big && flip {
                osc += 1;
            }
        }
        osc_vals.push(osc as f64 / n as f64 * 100.0);
        for k in 0..3 {
            let d = (ch_b[k] / n as f64 - ch_a[k] / n as f64).abs();
            if d > jump {
                jump = d;
            }
        }
        jump_vals.push(jump);
        // horizontal gradient of the frame's own luma, |diff| along x
        let mut hard = 0usize;
        let mut inter = 0usize;
        let mut tot = 0usize;
        for y in 0..640usize {
            let mut prev: Option<f64> = None;
            for x in 0..360usize {
                let i = (y * 360 + x) * 3;
                let l = (b[i] + b[i + 1] + b[i + 2]) / 3.0;
                if let Some(p) = prev {
                    let g = (l - p).abs();
                    if g >= 90.0 {
                        hard += 1;
                    } else if g > 15.0 {
                        inter += 1;
                    }
                    tot += 1;
                }
                prev = Some(l);
            }
        }
        hard_vals.push(hard as f64 / tot as f64 * 100.0);
        inter_vals.push(inter as f64 / tot as f64 * 100.0);
    }
    let mean = |v: &Vec<f64>| v.iter().sum::<f64>() / v.len().max(1) as f64;
    if !osc_vals.is_empty() {
        let m = mean(&osc_vals);
        ctx.rec(
            "11 temporal_flicker_check",
            m < 0.32,
            format!("oscillating pixels mean {m:.3}% (<0.32, MSAA)"),
        );
        let ratio = mean(&inter_vals) / mean(&hard_vals).max(1e-6);
        let maxh = hard_vals.iter().cloned().fold(f64::MIN, f64::max);
        ctx.rec(
            "12 edge_alias_check",
            maxh < 0.75 && ratio > 3.0,
            format!("hard edges max {maxh:.2}%, intermediate/hard ratio {ratio:.1} (>3 = MSAA)"),
        );
        let maxj = jump_vals.iter().cloned().fold(f64::MIN, f64::max);
        ctx.rec(
            "17 color_stability_check",
            maxj < 3.0,
            format!("mean colour jump max {maxj:.2} (<3.0, no pumping)"),
        );
    } else {
        for nm in [
            "11 temporal_flicker_check",
            "12 edge_alias_check",
            "17 color_stability_check",
        ] {
            ctx.rec(nm, false, "no comparable frame trios".to_string());
        }
    }
}

fn mean_abs_diff(a: &[f64], b: &[f64]) -> (f64, f64) {
    let n = a.len().min(b.len());
    let mut sum = 0.0f64;
    let mut changed = 0usize;
    for i in 0..n / 3 {
        let mut mx = 0.0f64;
        for k in 0..3 {
            let d = (a[i * 3 + k] - b[i * 3 + k]).abs();
            sum += d;
            if d > mx {
                mx = d;
            }
        }
        if mx > 10.0 {
            changed += 1;
        }
    }
    (sum / n as f64, changed as f64 / (n / 3) as f64 * 100.0)
}

fn check35(
    ctx: &mut Ctx,
    data: &Data,
    frames: Option<&Path>,
    prev: Option<&Path>,
    edited: &[(f64, f64)],
    pre: bool,
) {
    if pre {
        ctx.rec(
            "35 regression_check",
            true,
            "pre-render run, regression required at delivery".to_string(),
        );
        return;
    }
    let (frames, prev) = match (frames, prev) {
        (Some(f), Some(p)) => (f, p),
        _ => {
            ctx.rec(
                "35 regression_check",
                false,
                "no --frames/--prev-frames: unedited shots unproven, delivery stopped".to_string(),
            );
            return;
        }
    };
    let fps_i = data.fps as i64;
    let mut rg_bad: Vec<(f64, String)> = Vec::new();
    let mut compared = 0;
    let mut t = 0.25f64;
    while t < data.duration {
        if !edited.iter().any(|(a, b)| a - 0.01 <= t && t <= b + 0.01) {
            let fno = (t * fps_i as f64) as i64;
            let fp = frame_path(frames, fno);
            let fq = frame_path(prev, fno);
            if fp.exists() && fq.exists() {
                if let (Some(ia), Some(ib)) = (load_small(&fp), load_small(&fq)) {
                    compared += 1;
                    let (mad, _) = mean_abs_diff(&ia, &ib);
                    if mad > 0.5 {
                        rg_bad.push((
                            t,
                            format!("unedited frame {t:.1}s changed mean|diff|={mad:.1}"),
                        ));
                    }
                }
            }
        }
        t += 0.5;
    }
    let detail = format!("{compared} unedited frames identical to previous version")
        + &if rg_bad.is_empty() {
            String::new()
        } else {
            let msgs: Vec<String> = rg_bad.iter().take(6).map(|(_, m)| m.clone()).collect();
            format!("; {}", msgs.join("; "))
        };
    let when = first_time(&rg_bad);
    ctx.rec_w(
        "35 regression_check",
        compared > 0 && rg_bad.is_empty(),
        detail,
        when,
        times_of(&rg_bad),
    );
}

fn check25(
    ctx: &mut Ctx,
    data: &Data,
    frames: Option<&Path>,
    prev: Option<&Path>,
    changes: &[(f64, f64)],
) {
    if changes.is_empty() {
        ctx.rec(
            "25 change_proof",
            true,
            "no requested edits declared (after an edit pass --changes + --prev-frames)".to_string(),
        );
        return;
    }
    let (frames, prev) = match (frames, prev) {
        (Some(f), Some(p)) => (f, p),
        _ => {
            let when = changes.first().map(|(a, _)| format!("{a:.1}s"));
            ctx.rec_w(
                "25 change_proof",
                false,
                "--changes given but --frames/--prev-frames missing: edits unproven".to_string(),
                when,
                changes.iter().map(|(a, _)| *a).collect(),
            );
            return;
        }
    };
    let fps_i = data.fps as i64;
    let mut cp_bad: Vec<(f64, String)> = Vec::new();
    let mut cp_ok: Vec<(f64, String)> = Vec::new();
    for (a, b) in changes {
        let mut diffs: Vec<(f64, f64)> = Vec::new();
        let mut t = a + 0.1;
        while t < *b {
            let fno = (t * fps_i as f64) as i64;
            let fp = frame_path(frames, fno);
            let fq = frame_path(prev, fno);
            if fp.exists() && fq.exists() {
                if let (Some(ia), Some(ib)) = (load_small(&fp), load_small(&fq)) {
                    diffs.push(mean_abs_diff(&ia, &ib));
                }
            }
            t += 0.25;
        }
        if diffs.is_empty() {
            cp_bad.push((*a, format!("{}-{}s no comparable frames", py_float(*a), py_float(*b))));
        } else {
            let mad = diffs.iter().map(|d| d.0).sum::<f64>() / diffs.len() as f64;
            let chg = diffs.iter().map(|d| d.1).sum::<f64>() / diffs.len() as f64;
            let ok = mad > 0.5 && chg > 1.0;
            let entry = (
                *a,
                format!("{}-{}s mean|diff|={mad:.1} changed={chg:.1}%", py_float(*a), py_float(*b))
                    + if ok {
                        ""
                    } else {
                        " IDENTICAL to previous version = edit not done"
                    },
            );
            if ok {
                cp_ok.push(entry);
            } else {
                cp_bad.push(entry);
            }
        }
    }
    sort_by_time(&mut cp_bad);
    let mut all = cp_ok.clone();
    all.extend(cp_bad.clone());
    let msgs: Vec<String> = all.iter().map(|(_, m)| m.clone()).collect();
    let when = first_time(&cp_bad);
    ctx.rec_w(
        "25 change_proof",
        cp_bad.is_empty(),
        msgs.join("; "),
        when,
        times_of(&cp_bad),
    );
}

fn check27(ctx: &mut Ctx, spec: &str) {
    let intervals = parse_intervals(spec);
    let mut fail_times: Vec<(f64, String)> = Vec::new();
    for r in &ctx.results {
        if !r.ok {
            for t in &r.times {
                fail_times.push((*t, r.name.clone()));
            }
        }
    }
    let mut st_bad: Vec<(f64, String)> = Vec::new();
    let mut parts: Vec<String> = Vec::new();
    for (a, b) in &intervals {
        let hits: Vec<String> = fail_times
            .iter()
            .filter(|(t, _)| a <= t && t <= b)
            .map(|(_, n)| n.clone())
            .collect();
        if hits.is_empty() {
            st_bad.push((
                *a,
                format!("{}-{}s PASSED every check: check set is broken, fix the check", py_float(*a), py_float(*b)),
            ));
        }
        parts.push(format!("{}-{}s -> {}", py_float(*a), py_float(*b), hits.join(",")));
    }
    let detail = "known-bad intervals fail as required: ".to_string()
        + &parts.join("; ")
        + &if st_bad.is_empty() {
            String::new()
        } else {
            let msgs: Vec<String> = st_bad.iter().map(|(_, m)| m.clone()).collect();
            format!("; {}", msgs.join("; "))
        };
    let when = first_time(&st_bad);
    ctx.rec_w(
        "27 check_selftest",
        st_bad.is_empty(),
        detail,
        when,
        times_of(&st_bad),
    );
}

// ---------------------------------------------------------------- the command

struct Args {
    shot_list: String,
    frames: Option<String>,
    sheet: Option<String>,
    mute_sheet: Option<String>,
    report: Option<String>,
    pre: bool,
    prev_frames: Option<String>,
    changes: Option<String>,
    selftest: Option<String>,
    edited: Option<String>,
}

const USAGE: &str = "usage: cute3d-render filmcheck <shot_list.json> [--frames DIR] [--sheet OUT.jpg]\n\
       [--mute-sheet OUT.jpg] [--report OUT.md] [--pre]\n\
       [--prev-frames DIR --changes 6.5-12.5,26.5-28,...]\n\
       [--selftest 26.5-28,41-49]";

fn parse_args(a: &[String]) -> Result<Args, String> {
    let mut pos: Vec<String> = Vec::new();
    let mut opt: Vec<(String, Option<String>)> = Vec::new();
    let mut i = 0;
    while i < a.len() {
        let s = &a[i];
        if let Some(name) = s.strip_prefix("--") {
            match name {
                "pre" => opt.push(("pre".to_string(), None)),
                "frames" | "sheet" | "mute-sheet" | "report" | "prev-frames" | "changes"
                | "selftest" | "edited" => {
                    let v = a.get(i + 1).cloned().ok_or_else(|| format!("argument --{name}: expected one argument"))?;
                    opt.push((name.to_string(), Some(v)));
                    i += 1;
                }
                other => return Err(format!("unrecognized arguments: --{other}")),
            }
        } else {
            pos.push(s.clone());
        }
        i += 1;
    }
    let get = |k: &str| opt.iter().find(|(n, _)| n == k).and_then(|(_, v)| v.clone());
    let shot_list = pos.first().cloned().ok_or_else(|| "the following arguments are required: shot_list".to_string())?;
    Ok(Args {
        shot_list,
        frames: get("frames"),
        sheet: get("sheet"),
        mute_sheet: get("mute-sheet"),
        report: get("report"),
        pre: opt.iter().any(|(n, _)| n == "pre"),
        prev_frames: get("prev-frames"),
        changes: get("changes"),
        selftest: get("selftest"),
        edited: get("edited"),
    })
}

pub fn run(argv: &[String]) -> i32 {
    let args = match parse_args(argv) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{USAGE}");
            eprintln!("filmcheck: error: {e}");
            return 2;
        }
    };
    let data = match load_shot_list(&args.shot_list) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("filmcheck: {e}");
            return 1;
        }
    };
    let mut ctx = Ctx { results: Vec::new() };

    check1(&mut ctx, &data);
    check2(&mut ctx, &data);
    check3(&mut ctx, &data);
    check4(&mut ctx, &data);
    let ap_bad = check5(&mut ctx, &data);
    check6(&mut ctx, &data);
    check7_script(&mut ctx, &data);
    check8(&mut ctx, &data);
    check13(&mut ctx, &data);
    check14(&mut ctx, &data);
    check15(&mut ctx, &data);
    check16(&mut ctx, &data);
    check18(&mut ctx, &data);
    check19(&mut ctx, &data);
    check20(&mut ctx, &data);
    check21(&mut ctx, &data);
    check22(&mut ctx, &data);
    check23(&mut ctx, &data);
    check24(&mut ctx, &data);
    check28(&mut ctx, &data);
    check29(&mut ctx, &data);
    check30(&mut ctx, &data);
    check31(&mut ctx, &data);
    check32(&mut ctx, &data);
    check33(&mut ctx, &data);
    check34(&mut ctx, &data);

    let edited = {
        let e = args.edited.as_deref().map(parse_intervals).unwrap_or_default();
        if e.is_empty() {
            args.changes.as_deref().map(parse_intervals).unwrap_or_default()
        } else {
            e
        }
    };
    check35(
        &mut ctx,
        &data,
        args.frames.as_deref().map(Path::new),
        args.prev_frames.as_deref().map(Path::new),
        &edited,
        args.pre,
    );
    check10_predicates(&mut ctx, &data, &ap_bad);

    if !args.pre {
        match args.frames.as_deref() {
            None => {
                ctx.rec("9 contact_sheet", false, "no --frames given".to_string());
                for nm in [
                    "11 temporal_flicker_check",
                    "12 edge_alias_check",
                    "17 color_stability_check",
                ] {
                    ctx.rec(nm, false, "no --frames given".to_string());
                }
            }
            Some(fr) => {
                let frames = Path::new(fr);
                check7_pixels(&mut ctx, &data, frames);
                check9_sheet(&mut ctx, &data, frames, args.sheet.as_deref());
                if let Some(ms) = args.mute_sheet.as_deref() {
                    check10_sheet(&mut ctx, &data, frames, ms);
                }
                check11_12_17(&mut ctx, &data, frames);
            }
        }
    }

    let changes = args.changes.as_deref().map(parse_intervals).unwrap_or_default();
    check25(
        &mut ctx,
        &data,
        args.frames.as_deref().map(Path::new),
        args.prev_frames.as_deref().map(Path::new),
        &changes,
    );

    if let Some(sel) = args.selftest.as_deref() {
        check27(&mut ctx, sel);
    } else {
        ctx.rec(
            "27 check_selftest",
            true,
            "not run (pass --selftest 26.5-28,41-49 on a known-bad cut)".to_string(),
        );
    }

    if args.pre {
        ctx.rec(
            "26 check_report",
            true,
            "pre-render run, report required at delivery".to_string(),
        );
    } else if args.report.is_none() {
        ctx.rec(
            "26 check_report",
            false,
            "no --report given: delivery forbidden without check report".to_string(),
        );
    } else {
        ctx.rec(
            "26 check_report",
            true,
            format!(
                "report -> {} (every check, result, problem time)",
                args.report.clone().unwrap_or_default()
            ),
        );
    }

    let failed = ctx.results.iter().filter(|r| !r.ok).count();
    if let Some(path) = args.report.as_deref() {
        let mut lines: Vec<String> = vec![
            format!("# Film checks — {} checks", ctx.results.len()),
            String::new(),
            "| check | result | problem time | detail |".to_string(),
            "|---|---|---|---|".to_string(),
        ];
        for r in &ctx.results {
            let when = match (&r.when, r.ok) {
                (Some(w), false) => w.clone(),
                _ => "-".to_string(),
            };
            lines.push(format!(
                "| {} | {} | {} | {} |",
                r.name,
                if r.ok { "PASS" } else { "FAIL" },
                when,
                r.detail
            ));
        }
        lines.push(String::new());
        lines.push(if failed == 0 {
            "ALL PASS".to_string()
        } else {
            format!("{failed} FAIL — delivery stopped")
        });
        let body = lines.join("\n") + "\n";
        if let Err(e) = std::fs::write(path, &body) {
            eprintln!("filmcheck: {path}: {e}");
            return 1;
        }
        let missing: Vec<String> = ctx
            .results
            .iter()
            .filter(|r| !body.contains(&r.name))
            .map(|r| r.name.clone())
            .collect();
        if !missing.is_empty() {
            println!("FAIL check_report verify: report missing {}", py_list(&missing));
            return 1;
        }
    }
    if failed == 0 {
        println!("ALL PASS");
        0
    } else {
        println!("{failed} FAIL — delivery stopped");
        1
    }
}
