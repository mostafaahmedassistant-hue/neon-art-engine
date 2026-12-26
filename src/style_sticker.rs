//! STICKER SHEET, ported from the engine's `canvas-core/episode-kit.sticker.ts`.
//!
//! The medium, physically: die-cut vinyl stickers on a wooden table. Every element is a sticker - a
//! cream face, a white die-cut margin, a soft drop shadow and a thin extruded edge - so it reads as a
//! cut object lying on the table rather than ink on paper. Stickers are slapped down: they arrive
//! over-size and over-rotated and settle in about a fifth of a second, each at its own small angle,
//! because a hand never places two of them square. The table drifts a few tenths of a pixel all the
//! time so no frame is ever a copy of the one before it.
//!
//! Ported so far: the table, the die-cut card, the type fit and the two text scenes (a punchline and a
//! label). The subject scenes (thermometer, hand, block), arrows, bars, counters and before/after are
//! still in the TypeScript only - see STATE.md.

use crate::canvas::{Canvas, Face, Paint, Path, Rgba};
use crate::frame_gate::Gate;
use crate::probe;

pub const W0: usize = 1080;
pub const H0: usize = 1920;

// ---------------------------------------------------------------- palette
fn hex(s: &str, a: f32) -> Rgba {
    let h = s.strip_prefix('#').unwrap_or(s);
    let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) as f32 / 255.0;
    [p(0), p(2), p(4), a]
}
fn ink_col() -> Rgba { hex("#2b2016", 1.0) }
fn cream() -> Rgba { hex("#f3e0b8", 1.0) }
fn cream_deep() -> Rgba { hex("#cdb387", 1.0) }
fn die() -> Rgba { hex("#fffdf5", 1.0) }
fn shadow_col() -> Rgba { [58.0 / 255.0, 36.0 / 255.0, 16.0 / 255.0, 0.28] }

// ---------------------------------------------------------------- the table
/// The grain is the most expensive thing in the frame and it never changes, so it is drawn once per
/// size and kept.
fn table(w: usize, h: usize) -> Canvas {
    let mut c = Canvas::new(w, h);
    let (wf, hf) = (w as f32, h as f32);
    c.fill(&Path::rect(0.0, 0.0, wf, hf), &Paint::solid(hex("#a97d51", 1.0)));
    let mut r = crate::style_board::Rng::new(4242);
    let planks = 4;
    let pw = wf / 4.0;
    for i in 0..planks {
        let x0 = i as f32 * pw;
        let tint = 0.92 + r.next() as f32 * 0.16;
        c.fill(&Path::rect(x0, 0.0, pw + 1.0, hf),
               &Paint::solid([176.0 / 255.0 * tint, 133.0 / 255.0 * tint, 90.0 / 255.0 * tint, 1.0]));
        for _ in 0..42 {
            let gx = x0 + r.next() as f32 * pw;
            let lw = 0.6 + r.next() as f32 * 2.2;
            let a = 0.05 + r.next() as f32 * 0.14;
            let mut p = Path::new();
            let y0 = r.next() as f32 * hf;
            p.move_to(gx, y0);
            p.quad_to(gx + (r.next() as f32 - 0.5) * 6.0, y0 + hf * 0.5, gx + (r.next() as f32 - 0.5) * 8.0, y0 + hf);
            c.stroke(&p, lw, &Paint::solid([96.0 / 255.0, 62.0 / 255.0, 32.0 / 255.0, a]));
        }
    }
    c
}

// ---------------------------------------------------------------- shapes
fn round_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Path {
    let rr = r.min(w / 2.0).min(h / 2.0);
    let mut p = Path::new();
    p.move_to(x + rr, y);
    p.line_to(x + w - rr, y);
    p.quad_to(x + w, y, x + w, y + rr);
    p.line_to(x + w, y + h - rr);
    p.quad_to(x + w, y + h, x + w - rr, y + h);
    p.line_to(x + rr, y + h);
    p.quad_to(x, y + h, x, y + h - rr);
    p.line_to(x, y + rr);
    p.quad_to(x, y, x + rr, y);
    p.close();
    p
}

struct CardOpt { rot: f32, depth: f32, die: f32, sh: f32, fill: Rgba, edge: Rgba }

impl Default for CardOpt {
    fn default() -> Self { CardOpt { rot: 0.0, depth: 5.0, die: 9.0, sh: 1.0, fill: cream(), edge: cream_deep() } }
}

/// A die-cut card: shadow, white margin, cream face, a lit top edge.
fn card(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, o: &CardOpt) {
    c.save();
    c.translate(x + w / 2.0, y + h / 2.0);
    c.rotate(o.rot);
    c.translate(-w / 2.0, -h / 2.0);
    let r = w.min(h) * 0.12;
    if o.sh != 0.0 {
        let p = round_rect(4.0 * o.sh + 2.0, 6.0 * o.sh + o.depth, w, h, r);
        c.fill(&p, &Paint::solid(shadow_col()));
    }
    let p = round_rect(0.0, o.depth, w, h, r);
    c.fill(&p, &Paint::solid(o.edge));
    let p = round_rect(0.0, 0.0, w, h, r);
    c.fill(&p, &Paint::solid(die()));
    let p = round_rect(o.die, o.die, w - o.die * 2.0, h - o.die * 2.0, r * 0.72);
    c.fill(&p, &Paint::solid(o.fill));
    let p = round_rect(o.die, o.die, w - o.die * 2.0, (h * 0.055).max(3.0), r * 0.5);
    c.fill(&p, &Paint::solid([1.0, 1.0, 1.0, 0.5]));
    c.restore();
}

// ---------------------------------------------------------------- type
fn measure(text: &str, size: f32, track: f32) -> f32 {
    let mut acc = 0.0;
    let n = text.chars().count();
    for ch in text.chars() { acc += crate::canvas::text_width(Face::SansBold, size, &ch.to_string()) + size * track; }
    acc - if n > 0 { size * track } else { 0.0 }
}

/// Shrink until it fits, exactly as the kit does: 24 tries at 0.94 each.
fn fit(text: &str, size: f32, max_w: f32, track: f32) -> f32 {
    let mut s = size;
    for _ in 0..24 {
        if measure(text, s, track) <= max_w { break; }
        s *= 0.94;
    }
    s
}

fn ink(c: &mut Canvas, text: &str, x: f32, y: f32, size: f32, col: Rgba, track: f32, align: &str) {
    let w = measure(text, size, track);
    let mut left = match align { "center" => x - w / 2.0, "right" => x - w, _ => x };
    let base = y + size * 0.36;
    let paint = Paint::solid(col);
    for ch in text.chars() {
        if ch != ' ' {
            c.text(Face::SansBold, size, left.round(), base.round(), &ch.to_string(), &paint);
        }
        left += crate::canvas::text_width(Face::SansBold, size, &ch.to_string()) + size * track;
    }
}

/// The slap: a sticker arrives too big and too crooked and settles. `p` is the beat's own progress,
/// so the settle always takes the same slice of the beat however long the beat is.
fn settle(p: f64, fps: f64, start: f64, end: f64, seed: u32) -> (f64, f64, f64) {
    let mut r = crate::style_board::Rng::new(seed);
    let tilt = (r.next() - 0.5) * 0.075;
    let t = (1.0f64).min((p * ((end - start) / fps)) / 0.22);
    let e = 1.0 - (1.0 - t).powi(3);
    let over = 1.0 + 0.16 * (1.0 - e);
    (over, tilt * (2.1 - 1.1 * e), tilt)
}

// ---------------------------------------------------------------- the scenes
/// A punchline: one card per line, each at its own angle, stacked down the frame.
fn hold_punchline(c: &mut Canvas, p: f64, fps: f64, lines: &[String], cap: f32, y0: f32, w: usize, start: f64, end: f64, st: Stage) {
    let (_, _, tilt) = settle(p, fps, start, end, 11);
    let mut y = y0;
    for (i, line) in lines.iter().enumerate() {
        if line.trim().is_empty() { continue; }
        let size = fit(line, cap, w as f32 - 220.0, 0.02);
        let bw = measure(line, size, 0.02) + 92.0;
        let bh = size * 1.5;
        let x = w as f32 / 2.0 - bw / 2.0;
        let rot = tilt as f32 * if i % 2 == 1 { -1.0 } else { 1.0 } * 1.4;
        card(c, x, y, bw, bh, &CardOpt { rot, depth: 6.0, die: 12.0, ..Default::default() });
        probe::probe_rect(st.fx(x) as f64, st.fy(y) as f64, (bw * st.s) as f64, (bh * st.s) as f64, &format!("card:{}", &line.chars().take(24).collect::<String>()), "box");
        let z = probe::set_zone(Some(&format!("card:{}", &line.chars().take(24).collect::<String>())));
        ink(c, line, w as f32 / 2.0, y + bh / 2.0 + size * 0.04, size, ink_col(), 0.02, "center");
        probe::set_zone(z.as_deref());
        y += bh + 10.0;
    }
}

/// A label: a single pill, centred on a point.
fn label(c: &mut Canvas, p: f64, fps: f64, text: &str, at: (f32, f32), cap: f32, w: usize, start: f64, end: f64, st: Stage) {
    let (_, _, tilt) = settle(p, fps, start, end, 23);
    let size = fit(text, cap, w as f32 - 240.0, 0.02);
    let bw = measure(text, size, 0.02) + 88.0;
    let bh = size * 1.9;
    let x = at.0 - bw / 2.0;
    let y = at.1 - bh / 2.0;
    card(c, x, y, bw, bh, &CardOpt { rot: tilt as f32, depth: 5.0, die: 11.0, ..Default::default() });
    probe::probe_rect(st.fx(x) as f64, st.fy(y) as f64, (bw * st.s) as f64, (bh * st.s) as f64, &format!("pill:{text}"), "box");
    let z = probe::set_zone(Some(&format!("pill:{text}")));
    ink(c, text, at.0, at.1 + size * 0.04, size, ink_col(), 0.02, "center");
    probe::set_zone(z.as_deref());
}

/// The logical stage: the kit lays out at 1080x1920, and the frame may be any shape, so the stage is
/// scaled to fit and centred, and the table is drawn at the frame's own size behind it.
#[derive(Clone, Copy)]
struct Stage { s: f32, ox: f32, oy: f32 }
impl Stage {
    fn new(w: usize, h: usize) -> Stage {
        let s = (w as f32 / W0 as f32).min(h as f32 / H0 as f32);
        Stage { s, ox: (w as f32 - W0 as f32 * s) / 2.0, oy: (h as f32 - H0 as f32 * s) / 2.0 }
    }
    fn fx(&self, x: f32) -> f32 { self.ox + x * self.s }
    fn fy(&self, y: f32) -> f32 { self.oy + y * self.s }
}

// ---------------------------------------------------------------- the film pass
struct Beat { start: f64, end: f64, lines: Vec<String>, y: f32, cap: f32 }

/// The film's own words and timing: one text beat per captioned shot. The first shot is a title and
/// sits at the top; every shot after it is a punchline at the bottom, which is the plan's own layout.
fn beats_from_shots(film: &[crate::FilmShot]) -> Vec<Beat> {
    let mut out = Vec::new();
    let mut first = true;
    for sh in film {
        if sh.caption.is_empty() { continue; }
        let lines: Vec<String> = sh.caption.split(" | ").map(|x| x.trim().to_string()).collect();
        let (y, cap) = if first { (260.0, 48.0) } else { (1295.0, 48.0) };
        out.push(Beat { start: sh.start as f64, end: sh.end as f64, lines, y, cap });
        first = false;
    }
    out
}

pub fn run_film(args: &[String], w0: usize, h0: usize, film: &[crate::FilmShot]) {
    let (w, h) = args.iter().position(|a| a == "--size")
        .and_then(|k| args.get(k + 1))
        .and_then(|v| v.split_once('x'))
        .map(|(a, b)| (a.parse::<usize>().unwrap_or(w0), b.parse::<usize>().unwrap_or(h0)))
        .unwrap_or((w0, h0));
    let out = args.first().cloned().unwrap_or_else(|| "sticker.png".to_string());
    let stem = out.strip_suffix(".png").unwrap_or(&out).to_string();
    let end_all = film.last().map(|x| x.end).unwrap_or(0);
    let s0 = args.iter().position(|a| a == "--start").and_then(|k| args.get(k + 1)).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let start = s0.min(end_all);
    let end = match args.iter().position(|a| a == "--frames").and_then(|k| args.get(k + 1)).and_then(|v| v.parse::<usize>().ok()) {
        Some(n) => (start + n).min(end_all),
        None => end_all,
    };
    let fps = args.iter().position(|a| a == "--fps").and_then(|k| args.get(k + 1)).and_then(|v| v.parse::<f64>().ok()).unwrap_or(30.0);
    let beats = beats_from_shots(film);
    let ground = table(w, h);
    let mut gate = Gate::new("sticker");
    let t0 = std::time::Instant::now();
    for f in start..end {
        let mut c = Canvas::new(w, h);
        // the table, drifting a fraction of a pixel so no frame is ever a copy of the one before it
        let drift = 0.9 * ((f as f64) * 0.045).sin() as f32;
        // the table is a base colour first, so the drift can never leave a bare strip at the frame
        // edge - the frame gate caught exactly that as a black hairline on the border
        c.fill(&Path::rect(0.0, 0.0, w as f32, h as f32), &Paint::solid(hex("#a97d51", 1.0)));
        c.save();
        c.translate(drift, drift * 0.4);
        ground.compose_at(&mut c, 0.0, 0.0);
        c.restore();
        probe::reset();
        let stage = Stage::new(w, h);
        c.save();
        c.translate(stage.ox, stage.oy);
        c.scale(stage.s, stage.s);
        for b in &beats {
            let t = f as f64;
            if t < b.start { continue; }
            // a punchline ends with its shot: a sticker slapped down for one line does not stay under
            // the next line. The title is the exception - it holds for the whole film, which is the
            // plan's own look.
            if t >= b.end && b.y > 600.0 { continue; }
            let p = if t >= b.end { 1.0 } else { (t - b.start) / (b.end - b.start).max(1.0) };
            if b.y < 600.0 {
                hold_punchline(&mut c, p, fps, &b.lines, b.cap, b.y, W0, b.start, b.end, stage);
            } else {
                let text = b.lines.join(" ");
                label(&mut c, p, fps, &text, (W0 as f32 / 2.0, b.y), b.cap, W0, b.start, b.end, stage);
            }
        }
        // the shot's own subjects, placed on the table and settled the way the cards settle
        if let Some(sh) = film.iter().find(|x| f >= x.start && f < x.end) {
            let p = ((f - sh.start) as f64) / ((sh.end - sh.start).max(1) as f64);
            let (sc, _, tilt) = settle(p, fps, sh.start as f64, sh.end as f64, 31);
            for sj in &sh.subjects {
                match sj.kind.as_str() {
                    "thermometer" => thermometer(&mut c, (sj.x, sj.y, sj.w, sj.h), sj.value, sj.range, tilt as f32, sc as f32, stage),
                    "metalBlock" => block(&mut c, (sj.x, sj.y, sj.w, sj.h), tilt as f32, sc as f32, hex("#c8d2dc", 1.0), stage),
                    "woodBlock" => block(&mut c, (sj.x, sj.y, sj.w, sj.h), tilt as f32, sc as f32, hex("#c98f5a", 1.0), stage),
                    "hand" => hand(&mut c, (sj.x, sj.y, sj.w, sj.h), tilt as f32, sc as f32, stage),
                    // an arrow uses the box as two points: from (x,y) to (w,h)
                    "arrow" => arrow(&mut c, (sj.x, sj.y), (sj.w, sj.h), 12.0, 58.0, if sj.value > 0.0 { sj.value } else { 1.0 }, hex("#f3c1cf", 1.0), stage),
                    other => panic!("sticker: subject kind \"{other}\" is not ported yet"),
                }
            }
        }
        c.restore();
        let mut rgb = vec![0u8; w * h * 3];
        c.compose_into(&mut rgb);
        gate.check(&rgb, w, h, f, None);
        probe::assert_inside_frame(w, h, "sticker");
        crate::write_png(&format!("{stem}_{f:04}.png"), &rgb, w as u32, h as u32).expect("write sticker frame");
    }
    println!("STICKER {} frames {}..{} in {:.1} ms", end - start, start, end, t0.elapsed().as_secs_f64() * 1000.0);
    gate.finish();
}

// ---- the style contract ----------------------------------------------------
pub fn wants(ctx: &crate::StyleCtx) -> bool { let _ = ctx; std::env::var("CUTE3D_STICKER").is_ok() }
pub fn is_pass(film: &[crate::FilmShot]) -> bool { film.iter().any(|s| s.scene == "sticker") }
pub fn run_ctx(ctx: &crate::StyleCtx) -> i32 {
    if ctx.args.iter().any(|a| a == "--stickerprove") {
        prove(ctx.args, ctx.w, ctx.h);
    } else {
        run_film(ctx.args, ctx.w, ctx.h, ctx.shots);
    }
    0
}

// ---------------------------------------------------------------- subjects
// A die-cut shape that is not a card: the white margin is the same path stroked behind itself, wider,
// in the die colour - exactly the kit's trick.
fn die_cut(c: &mut Canvas, path: &Path, fill: Rgba, die_w: f32, depth: f32) {
    c.save();
    {
        let mut sh = path.clone();
        sh = sh.transformed(crate::canvas::Mat::translate(4.0 + 2.0, 6.0 + depth));
        c.fill(&sh, &Paint::solid(shadow_col()));
    }
    let deep = path.transformed(crate::canvas::Mat::translate(0.0, depth));
    c.stroke(&deep, die_w * 2.0, &Paint::solid(cream_deep()));
    c.fill(&deep, &Paint::solid(cream_deep()));
    c.stroke(path, die_w * 2.0, &Paint::solid(die()));
    c.fill(path, &Paint::solid(die()));
    c.fill(path, &Paint::solid(fill));
    c.restore();
}

fn round_join_stroke(c: &mut Canvas, path: &Path, width: f32, col: Rgba) {
    c.stroke(path, width, &Paint::solid(col));
}

/// The thermometer: one die-cut path of tube and bulb, mercury up to the value, tick marks beside it,
/// and the number on its own little sticker beside the bulb - two thermometers that agree is the
/// whole argument, so the number has to be legible on its own.
fn thermometer(c: &mut Canvas, b: (f32, f32, f32, f32), value: f32, range: (f32, f32), rot: f32, scale: f32, st: Stage) {
    let (bx, by, bw, bh) = b;
    let cx = bx + bw / 2.0;
    let bulb_r = bw * 0.19;
    let top_y = by + bh * 0.06;
    let bulb_y = by + bh - bulb_r * 1.05;
    let tube_w = bw * 0.15;
    let frac = ((value - range.0) / (range.1 - range.0)).clamp(0.0, 1.0);
    c.save();
    c.translate(cx, (top_y + bulb_y) / 2.0);
    c.rotate(rot);
    c.scale(scale, scale);
    c.translate(-cx, -(top_y + bulb_y) / 2.0);
    let mut p = Path::new();
    p.move_to(cx - tube_w / 2.0, top_y + tube_w);
    p.quad_to(cx - tube_w / 2.0, top_y, cx, top_y);
    p.quad_to(cx + tube_w / 2.0, top_y, cx + tube_w / 2.0, top_y + tube_w);
    p.line_to(cx + tube_w / 2.0, bulb_y - bulb_r * 0.4);
    // the bulb's outer arc, from -PI/2+0.35 round the right side to PI/2-0.35
    let (a0, a1) = (-std::f32::consts::FRAC_PI_2 + 0.35, std::f32::consts::FRAC_PI_2 - 0.35);
    let (s0, c0) = (a0.sin(), a0.cos());
    let (s1, c1) = (a1.sin(), a1.cos());
    let ax = cx + bulb_r * c0;
    let ay = bulb_y + bulb_r * s0;
    let bxp = cx + bulb_r * c1;
    let byp = bulb_y + bulb_r * s1;
    let k = bulb_r * 0.932;
    p.line_to(ax, ay);
    p.cubic_to(ax + k * (-s0), ay + k * c0, bxp + k * (-s1), byp + k * c1, bxp, byp);
    p.line_to(cx - tube_w / 2.0, top_y + tube_w);
    p.close();
    die_cut(c, &p, hex("#efe7d6", 1.0), 11.0, 5.0);
    // the column
    let col_top = bulb_y - (bulb_y - top_y - tube_w * 1.4) * frac;
    c.fill(&Path::circle(cx, bulb_y, bulb_r * 0.62), &Paint::solid(hex("#d8452f", 1.0)));
    let mut col = Path::new();
    col.move_to(cx - tube_w * 0.28, bulb_y);
    col.line_to(cx - tube_w * 0.28, col_top);
    col.line_to(cx + tube_w * 0.28, col_top);
    col.line_to(cx + tube_w * 0.28, bulb_y);
    col.close();
    c.fill(&col, &Paint::solid(hex("#d8452f", 1.0)));
    // ticks
    for i in 0..=5 {
        let y = top_y + tube_w * 1.2 + (bulb_y - bulb_r * 0.5 - top_y - tube_w * 1.2) * (i as f32 / 5.0);
        let mut t = Path::new();
        t.move_to(cx + tube_w * 0.62, y);
        t.line_to(cx + tube_w * 0.62 + if i % 5 == 0 { 20.0 } else { 11.0 }, y);
        round_join_stroke(c, &t, 2.2, [43.0 / 255.0, 32.0 / 255.0, 22.0 / 255.0, 0.55]);
    }
    c.restore();
    // the reading, on its own sticker beside the bulb
    let read = format!("{}°C", value as i32);
    let rfs = (bw * 0.30).min(62.0);
    let rw = (measure(&read, rfs, 0.0) + rfs * 1.5).max(rfs * 2.7);
    card(c, cx + bulb_r * 1.25, bulb_y - rfs * 0.95, rw, rfs * 1.9,
         &CardOpt { rot: -0.02, depth: 4.0, die: 8.0, ..Default::default() });
    ink(c, &read, cx + bulb_r * 1.25 + rw / 2.0, bulb_y, rfs, ink_col(), 0.0, "center");
    probe::probe_rect(st.fx(cx - bulb_r) as f64, st.fy(top_y) as f64, (bw * 0.9 * st.s) as f64, (bh * 0.95 * st.s) as f64, "thermometer", "box");
}

/// A block: a card in the block's own colour, die-cut the same way.
fn block(c: &mut Canvas, b: (f32, f32, f32, f32), rot: f32, scale: f32, fill: Rgba, st: Stage) {
    let (bx, by, bw, bh) = b;
    c.save();
    c.translate(bx + bw / 2.0, by + bh / 2.0);
    c.rotate(rot);
    c.scale(scale, scale);
    c.translate(-(bx + bw / 2.0), -(by + bh / 2.0));
    card(c, bx, by, bw, bh, &CardOpt { fill, die: 10.0, depth: 6.0, ..Default::default() });
    c.restore();
    probe::probe_rect(st.fx(bx) as f64, st.fy(by) as f64, (bw * st.s) as f64, (bh * st.s) as f64, "block", "box");
}

/// `--stickerprove`: draw one still per subject so the ported medium can be looked at before a film
/// can carry the parameters. Writes `<out>_thermometer.png`, `<out>_block.png`.
pub fn prove(args: &[String], w: usize, h: usize) {
    let out = args.first().cloned().unwrap_or_else(|| "stickerprove.png".to_string());
    let stem = out.strip_suffix(".png").unwrap_or(&out).to_string();
    let stage = Stage::new(w, h);
    let t = table(w, h);
    // thermometer
    let mut c = Canvas::new(w, h);
    t.compose_at(&mut c, 0.0, 0.0);
    c.save();
    c.translate(stage.ox, stage.oy);
    c.scale(stage.s, stage.s);
    thermometer(&mut c, (200.0, 700.0, 300.0, 900.0), 4.0, (0.0, 10.0), 0.02, 1.0, stage);
    c.restore();
    let mut rgb = vec![0u8; w * h * 3];
    c.compose_into(&mut rgb);
    crate::write_png(&format!("{stem}_thermometer.png"), &rgb, w as u32, h as u32).expect("write");
    // block
    let mut c = Canvas::new(w, h);
    t.compose_at(&mut c, 0.0, 0.0);
    c.save();
    c.translate(stage.ox, stage.oy);
    c.scale(stage.s, stage.s);
    block(&mut c, (200.0, 700.0, 400.0, 400.0), -0.05, 1.0, hex("#c8d2dc", 1.0), stage);
    c.restore();
    let mut rgb2 = vec![0u8; w * h * 3];
    c.compose_into(&mut rgb2);
    crate::write_png(&format!("{stem}_block.png"), &rgb2, w as u32, h as u32).expect("write");
    // hand
    let mut c = Canvas::new(w, h);
    t.compose_at(&mut c, 0.0, 0.0);
    c.save();
    c.translate(stage.ox, stage.oy);
    c.scale(stage.s, stage.s);
    hand(&mut c, (300.0, 800.0, 400.0, 500.0), 0.02, 1.0, stage);
    c.restore();
    let mut rgb3 = vec![0u8; w * h * 3];
    c.compose_into(&mut rgb3);
    crate::write_png(&format!("{stem}_hand.png"), &rgb3, w as u32, h as u32).expect("write");
    println!("STICKERPROVE {stem}_thermometer.png {stem}_block.png {stem}_hand.png");
}

/// The hand's silhouette: palm plus four fingers, index highest and pinky lowest, as one path.
fn hand_sil(b: (f32, f32, f32, f32)) -> Path {
    let (bx, by, bw, bh) = b;
    let cx = bx + bw / 2.0;
    let base = by + bh;
    let pw = bw * 0.66;
    let top = by + bh * 0.54;
    let fw = pw / 4.0;
    let tips = [-0.02f32, 0.05, 0.14, 0.25];
    let mut p = Path::new();
    p.move_to(cx - pw / 2.0, base - bh * 0.04);
    p.line_to(cx - pw / 2.0, top);
    for i in 0..4 {
        let x0 = cx - pw / 2.0 + i as f32 * fw;
        let tip_y = by + bh * tips[i];
        p.line_to(x0, tip_y + fw * 0.55);
        p.quad_to(x0, tip_y, x0 + fw / 2.0, tip_y);
        p.quad_to(x0 + fw, tip_y, x0 + fw, tip_y + fw * 0.55);
        if i < 3 { p.line_to(x0 + fw, top + fw * 0.30); }
    }
    p.line_to(cx + pw / 2.0, top);
    p.line_to(cx + pw / 2.0, base - bh * 0.10);
    p.quad_to(cx, base + bh * 0.01, cx - pw / 2.0, base - bh * 0.10);
    p.close();
    p
}

/// A die-cut hand, palm up, four fingers and a thumb, pointing at the top of its box.
fn hand(c: &mut Canvas, b: (f32, f32, f32, f32), rot: f32, scale: f32, st: Stage) {
    let (bx, by, bw, bh) = b;
    c.save();
    c.translate(bx + bw / 2.0, by + bh / 2.0);
    c.rotate(rot);
    c.scale(scale, scale);
    c.translate(-(bx + bw / 2.0), -(by + bh / 2.0));
    let cx = bx + bw / 2.0;
    let base = by + bh;
    let pw = bw * 0.62;
    die_cut(c, &hand_sil(b), hex("#f4e3c2", 1.0), 12.0, 5.0);
    // the thumb: a separate wedge on the index side, angled out from the palm
    let mut t = Path::new();
    t.move_to(cx - pw / 2.0 + 14.0, base - bh * 0.26);
    t.quad_to(cx - bw * 0.58, base - bh * 0.34, cx - bw * 0.54, base - bh * 0.58);
    t.quad_to(cx - bw * 0.50, base - bh * 0.70, cx - pw / 2.0 + 20.0, base - bh * 0.58);
    t.close();
    die_cut(c, &t, hex("#f4e3c2", 1.0), 9.0, 4.0);
    c.restore();
    probe::probe_rect(st.fx(bx) as f64, st.fy(by) as f64, (bw * st.s) as f64, (bh * st.s) as f64, "hand", "box");
}

/// The arrow's outline: a shaft from `a` towards `b`, a head at the end, `up_to` letting it travel.
fn arrow_path(a: (f32, f32), b: (f32, f32), w: f32, head: f32, up_to: f32) -> Path {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt().max(1e-3);
    let (ux, uy) = (dx / len, dy / len);
    let (nx, ny) = (-uy, ux);
    let head_len = (head * 1.15).min(len * 0.5);
    let tip_at = len * up_to.min(1.0);
    let shaft_end = (tip_at - if up_to >= 0.999 { head_len } else { 0.0 }).max(0.0);
    let hw = head * 0.78;
    let mut p = Path::new();
    p.move_to(a.0 + nx * w, a.1 + ny * w);
    p.line_to(a.0 + ux * shaft_end + nx * w, a.1 + uy * shaft_end + ny * w);
    if up_to >= 0.999 {
        p.line_to(a.0 + ux * shaft_end + nx * hw, a.1 + uy * shaft_end + ny * hw);
        p.line_to(b.0, b.1);
        p.line_to(a.0 + ux * shaft_end - nx * hw, a.1 + uy * shaft_end - ny * hw);
    }
    p.line_to(a.0 + ux * shaft_end - nx * w, a.1 + uy * shaft_end - ny * w);
    p.line_to(a.0 - nx * w, a.1 - ny * w);
    p.close();
    p
}

fn arrow(c: &mut Canvas, a: (f32, f32), b: (f32, f32), w: f32, head: f32, up_to: f32, col: Rgba, st: Stage) {
    die_cut(c, &arrow_path(a, b, w, head, up_to), col, 10.0, 5.0);
    let x0 = a.0.min(b.0) - head;
    let y0 = a.1.min(b.1) - head;
    probe::probe_rect(st.fx(x0) as f64, st.fy(y0) as f64, ((b.0 - a.0).abs() + head * 2.0) as f64 * st.s as f64,
                      ((b.1 - a.1).abs() + head * 2.0) as f64 * st.s as f64, "arrow", "box");
}
