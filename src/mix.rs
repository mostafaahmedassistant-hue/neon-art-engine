//! THE SOUND MIX, in the binary. `tools/track.mjs mix` ported: a film's cues rendered as effects,
//! panned to where they happen, the music bed ducked under the ones that matter, every cue measured
//! against the bed at its own moment and raised until it is heard, the whole mix through the delivery
//! master, out as one 32-bit float stereo wav plus the `mix.json` the engine writes beside it.
//!
//! Ported from the JavaScript, function for function, by reading it (the ledger and cues ports went
//! wrong only where they guessed at the contract):
//!   tools/track.mjs `mix`            the command, the cue sheet, the sounds map, the two files it writes
//!   src/canvas-core/music/trackMix   mixOverTrack, parseSoundSpec, checkTrackCues, the report
//!   src/canvas-core/launchSound      mixLaunch: pan by screen x, duck, the three-pass raise, the master
//!   src/canvas-core/music/sfxMix     placeSfx, sfxDuck, sfxAudibility
//!   src/canvas-core/music/sfxKit     the kit: 15 hand-built kinds + 13 physical ones
//!   sfxCore, dsp, roomSmall, sfxPhysics, sfxModels, sfxAudit, meter, delivery, mixDsp, track
//!
//! THE THREE RULES SURVIVE, at the same places the JavaScript enforces them:
//!   1. Effects are transients, never notes. A tuned kind under a track is REFUSED in checkTrackCues
//!      with the JavaScript's own words; every placed sound's pitch salience must stay under 0.5
//!      unless the cue carries `pitched` (a written reason).
//!   2. Every cue is heard: sfxAudibility measures each cue against the ducked bed over its own
//!      window (floor -6 dB), the raise loop lifts it at most 8 dB, and a cue still buried fails.
//!   3. The music never ends before the picture: lastSoundOf against the film's length, 0.3 s of slack.
//!
//! THE BAR GRID IS AN INPUT, because a `.film` cannot state a tempo and neither can a cue sheet yet.
//! The cue sheet now carries `bpm` / `beatZeroS` / `beatsPerBar` (the same keys the JavaScript plan
//! uses); `--bpm` / `--beat-zero` / `--beats-per-bar` override them. A cue that must snap to the grid
//! with no tempo anywhere is a refusal that says where to put it - never a silent 120.
//!
//! ENTRY POINTS (for the merge):
//!   pub fn mix_files(req: &MixRequest) -> Result<MixOutput, String>   the whole job, in process
//!   pub fn dispatch(args: &[String]) -> Option<i32>                    the `mix` subcommand
//!   cute3d-render mix --music cut.wav --cues cues.json [--sounds map.json] -o mix.wav [--stem sfx.wav]
//!                     [--bpm N] [--beat-zero S] [--beats-per-bar N] [--json]
//!
//! WHAT THIS DELIBERATELY DOES NOT DO: `cut` (analyze a track, plan a cut by bars, render it - it is
//! src/cut.rs, its own module, the same way the JavaScript keeps it in its own command) and `master`
//! (loudnorm + the limiter over an encoded picture - that is `encode`, src/sidecar.rs). This module
//! starts from an already-cut bed, exactly as `track.mjs mix` does, so a mix can be compared before
//! any mastering touches it.

use serde_json::Value;
use std::process::Command;

pub const SR: usize = 48000;
const PI: f64 = std::f64::consts::PI;
const TAU: f64 = std::f64::consts::TAU;

// --------------------------------------------------------------------------------------- numbers
pub fn db(x: f64) -> f64 { 10f64.powf(x / 20.0) }
fn lin2db(x: f64) -> f64 { 20.0 * x.max(1e-12).log10() }
fn clamp(x: f64, a: f64, b: f64) -> f64 { if x < a { a } else if x > b { b } else { x } }
fn secs(sr: usize, s: f64) -> usize { let v = (s * sr as f64).round(); if v < 0.0 { 0 } else { v as usize } }
fn buf(n: usize) -> Vec<f64> { vec![0.0; n] }
fn pan(p: f64) -> (f64, f64) { let a = ((clamp(p, -1.0, 1.0) + 1.0) * PI) / 4.0; (a.cos(), a.sin()) }

/// The engine's own rng (core.ts): 32-bit, integer state, so both sides draw the same numbers.
pub struct Rng { a: u32 }
impl Rng {
    pub fn new(seed: u32) -> Rng { Rng { a: seed } }
    pub fn next(&mut self) -> f64 {
        let a = self.a.wrapping_add(0x6d2b79f5);
        self.a = a;
        let mut t = (a ^ (a >> 15)).wrapping_mul(a | 1);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        ((t ^ (t >> 14)) as f64) / 4294967296.0
    }
}
fn mix_seed(a: u32, b: u32) -> u32 {
    let mut h = a.wrapping_mul(0x9e3779b1) ^ b.wrapping_mul(0x85ebca6b);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
    h ^ (h >> 16)
}
fn str_seed(s: &str) -> u32 { let mut h: u32 = 2166136261; for b in s.bytes() { h = (h ^ b as u32).wrapping_mul(16777619); } h }

// ----------------------------------------------------------------------------------------- dsp
#[derive(Clone, Copy, Default)]
pub struct Biquad { x1: f64, x2: f64, y1: f64, y2: f64, b0: f64, b1: f64, b2: f64, a1: f64, a2: f64 }
impl Biquad {
    pub fn make(sr: usize, ty: &str, f: f64, q: f64, gain_db: f64) -> Biquad {
        let mut bq = Biquad { b0: 1.0, ..Default::default() };
        let w = (TAU * f.min(0.45 * sr as f64)) / sr as f64;
        let (c, s) = (w.cos(), w.sin());
        let al = s / (2.0 * q);
        let a = 10f64.powf(gain_db / 40.0);
        let (mut b0, mut b1, mut b2, mut a0, mut a1, mut a2) = (1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
        if ty == "lp" { b0 = (1.0 - c) / 2.0; b1 = 1.0 - c; b2 = b0; a0 = 1.0 + al; a1 = -2.0 * c; a2 = 1.0 - al; }
        else if ty == "hp" { b0 = (1.0 + c) / 2.0; b1 = -(1.0 + c); b2 = b0; a0 = 1.0 + al; a1 = -2.0 * c; a2 = 1.0 - al; }
        else if ty == "bp" { b0 = al; b1 = 0.0; b2 = -al; a0 = 1.0 + al; a1 = -2.0 * c; a2 = 1.0 - al; }
        else if ty == "peak" { b0 = 1.0 + al * a; b1 = -2.0 * c; b2 = 1.0 - al * a; a0 = 1.0 + al / a; a1 = -2.0 * c; a2 = 1.0 - al / a; }
        else {
            let sq = 2.0 * a.sqrt() * al; let sh = if ty == "lowshelf" { 1.0 } else { -1.0 };
            b0 = a * ((a + 1.0) - sh * (a - 1.0) * c + sq); b1 = sh * 2.0 * a * ((a - 1.0) - sh * (a + 1.0) * c); b2 = a * ((a + 1.0) - sh * (a - 1.0) * c - sq);
            a0 = (a + 1.0) + sh * (a - 1.0) * c + sq; a1 = -sh * 2.0 * ((a - 1.0) + sh * (a + 1.0) * c); a2 = (a + 1.0) + sh * (a - 1.0) * c - sq;
        }
        bq.b0 = b0 / a0; bq.b1 = b1 / a0; bq.b2 = b2 / a0; bq.a1 = a1 / a0; bq.a2 = a2 / a0; bq
    }
    pub fn tick(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1; self.x1 = x; self.y2 = self.y1; self.y1 = y; y
    }
    pub fn run(&mut self, b: &mut [f64]) {
        let (b0, b1, b2, a1, a2) = (self.b0, self.b1, self.b2, self.a1, self.a2);
        let (mut x1, mut x2, mut y1, mut y2) = (self.x1, self.x2, self.y1, self.y2);
        for v in b.iter_mut() { let x = *v; let y = b0 * x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2; x2 = x1; x1 = x; y2 = y1; y1 = y; *v = y; }
        self.x1 = x1; self.x2 = x2; self.y1 = y1; self.y2 = y2;
    }
    pub fn run32(&mut self, b: &mut [f32]) {
        let (b0, b1, b2, a1, a2) = (self.b0, self.b1, self.b2, self.a1, self.a2);
        let (mut x1, mut x2, mut y1, mut y2) = (self.x1, self.x2, self.y1, self.y2);
        for v in b.iter_mut() { let x = *v as f64; let y = b0 * x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2; x2 = x1; x1 = x; y2 = y1; y1 = y; *v = y as f32; }
        self.x1 = x1; self.x2 = x2; self.y1 = y1; self.y2 = y2;
    }
}

#[derive(Clone, Copy, Default)]
pub struct Svf { ic1: f64, ic2: f64, g: f64, k: f64, a1: f64, a2: f64, a3: f64, lp: f64, bp: f64, hp: f64, sr: f64 }
impl Svf {
    pub fn new(sr: usize, f: f64, q: f64) -> Svf { let mut s = Svf { sr: sr as f64, ..Default::default() }; s.set(f, q); s }
    pub fn set(&mut self, f: f64, q: f64) {
        self.g = (PI * clamp(f, 5.0, self.sr * 0.49) / self.sr).tan(); self.k = 1.0 / q;
        self.a1 = 1.0 / (1.0 + self.g * (self.g + self.k)); self.a2 = self.g * self.a1; self.a3 = self.g * self.a2;
    }
    pub fn tick(&mut self, x: f64) -> f64 {
        let v3 = x - self.ic2; let v1 = self.a1 * self.ic1 + self.a2 * v3; let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1; self.ic2 = 2.0 * v2 - self.ic2;
        self.lp = v2; self.bp = v1; self.hp = x - self.k * v1 - v2; v2
    }
}
fn one_pole_coef(sr: usize, f: f64) -> f64 { 1.0 - (-TAU * f / sr as f64).exp() }

// ----------------------------------------------------------------------------------------- bus
/// A stereo bus. Mono layers are placed with a pan (constant, or per sample) and an optional Haas offset.
pub struct Bus { pub sr: usize, pub n: usize, pub l: Vec<f64>, pub r: Vec<f64> }
impl Bus {
    pub fn new(sr: usize, n: usize) -> Bus { Bus { sr, n, l: buf(n), r: buf(n) } }
    pub fn add_fixed(&mut self, sig: &[f64], at: i64, g: f64, p: f64, haas_ms: f64) { self.add(sig, at, g, |_| p, haas_ms) }
    pub fn add<P: Fn(usize) -> f64>(&mut self, sig: &[f64], at: i64, g: f64, p: P, haas_ms: f64) {
        let d = ((haas_ms.abs() * self.sr as f64) / 1000.0).round() as i64;
        let (dl, dr) = (if haas_ms < 0.0 { d } else { 0 }, if haas_ms > 0.0 { d } else { 0 });
        for i in 0..sig.len() {
            let v = sig[i] * g; if v == 0.0 { continue; }
            let (gl, gr) = pan(p(i));
            let a = at + i as i64 + dl; let b = at + i as i64 + dr;
            if a >= 0 && (a as usize) < self.n { self.l[a as usize] += v * gl; }
            if b >= 0 && (b as usize) < self.n { self.r[b as usize] += v * gr; }
        }
    }
    pub fn add2(&mut self, l: &[f64], r: &[f64], at: i64, g: f64) {
        for i in 0..l.len() {
            let k = at + i as i64; if k < 0 || k as usize >= self.n { continue; }
            self.l[k as usize] += l[i] * g; self.r[k as usize] += r[i] * g;
        }
    }
}

// ------------------------------------------------------------------------------------- sources
pub fn white(r: &mut Rng, n: usize) -> Vec<f64> { let mut o = buf(n); for v in o.iter_mut() { *v = r.next() * 2.0 - 1.0; } o }
/// Pink noise (Paul Kellet's refined filter), ~unit RMS-ish.
pub fn pink(r: &mut Rng, n: usize) -> Vec<f64> {
    let mut o = buf(n); let (mut b0, mut b1, mut b2, mut b3, mut b4, mut b5, mut b6) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for v in o.iter_mut() {
        let w = r.next() * 2.0 - 1.0;
        b0 = 0.99886 * b0 + w * 0.0555179; b1 = 0.99332 * b1 + w * 0.0750759; b2 = 0.969 * b2 + w * 0.153852;
        b3 = 0.8665 * b3 + w * 0.3104856; b4 = 0.55 * b4 + w * 0.5329522; b5 = -0.7616 * b5 - w * 0.016898;
        *v = (b0 + b1 + b2 + b3 + b4 + b5 + b6 + w * 0.5362) * 0.11; b6 = w * 0.115926;
    }
    o
}
/// One mode of a struck object: a damped sinusoid, optionally gliding.
#[derive(Clone, Copy, Default)]
pub struct Mode { pub f: f64, pub tau: f64, pub a: f64, pub t0: f64, pub att: f64, pub ph: f64, pub glide: f64, pub glide_tau: f64, pub rise: f64 }
pub fn mode(f: f64, tau: f64, a: f64) -> Mode { Mode { f, tau, a, att: 0.00006, glide_tau: 0.01, ..Default::default() } }
pub fn modal(sr: usize, n: usize, modes: &[Mode]) -> Vec<f64> {
    let mut o = buf(n); let ny = 0.45 * sr as f64;
    for m in modes {
        if !(m.f > 0.0) || m.f > ny { continue; }
        let i0 = secs(sr, m.t0); let att = if m.att == 0.0 { 0.00006 } else { m.att };
        let end = o.len().min(i0 + (m.tau * 11.5 * sr as f64).ceil() as usize); let rise_end = m.tau * 6.9;
        let mut ph = m.ph;
        for i in i0..end {
            let t = (i - i0) as f64 / sr as f64;
            let gt = if m.glide_tau > 0.0 { m.glide_tau } else { 0.01 };
            let f = m.f * (1.0 + m.glide * (1.0 - (-t / gt).exp())) * (1.0 + m.rise * t.min(rise_end));
            o[i] += ph.sin() * m.a * (1.0 - (-t / att).exp()) * (-t / m.tau).exp();
            ph += (TAU * f.min(ny)) / sr as f64;
        }
    }
    o
}
/// Raised-cosine fade over the last `s` seconds of a layer.
pub fn end_fade(o: &mut Vec<f64>, sr: usize, s: f64) -> Vec<f64> {
    let f = o.len().min(secs(sr, s));
    if f > 0 { let l = o.len(); for i in 0..f { o[l - 1 - i] *= 0.5 - 0.5 * (PI * i as f64 / f as f64).cos(); } }
    std::mem::take(o)
}
/// A sine whose frequency and amplitude are functions of time (phase-accumulated, so glides never click).
pub fn chirp(sr: usize, n: usize, f: &dyn Fn(f64) -> f64, env: &dyn Fn(f64) -> f64, ph0: f64) -> Vec<f64> {
    let mut o = buf(n); let mut ph = ph0;
    for i in 0..o.len() { let t = i as f64 / sr as f64; let e = env(t); o[i] = ph.sin() * e; ph += (TAU * f(t).min(sr as f64 * 0.45)) / sr as f64; }
    end_fade(&mut o, sr, 0.03)
}
pub fn filt(s: &mut Vec<f64>, sr: usize, hp: Option<f64>, lp: Option<f64>, bp: Option<f64>, q: f64) {
    if let Some(f) = hp { let mut b = Biquad::make(sr, "hp", f, 0.707, 0.0); b.run(s); }
    if let Some(f) = lp { let mut b = Biquad::make(sr, "lp", f, 0.707, 0.0); b.run(s); }
    if let Some(f) = bp { let mut b = Biquad::make(sr, "bp", f, q, 0.0); b.run(s); }
}
/// Enveloped noise burst, optionally band-limited: the contact transient of almost every hit.
pub fn burst(sr: usize, r: &mut Rng, len: f64, tau: f64, hp: Option<f64>, lp: Option<f64>, bp: Option<f64>, q: f64, pink_noise: bool) -> Vec<f64> {
    let n = secs(sr, len); let mut s = if pink_noise { pink(r, n) } else { white(r, n) };
    for i in 0..n { s[i] *= (-(i as f64) / sr as f64 / tau).exp() * (i as f64 / (sr as f64 * 0.00008) + 0.35).min(1.0); }
    filt(&mut s, sr, hp, lp, bp, q); end_fade(&mut s, sr, 0.008)
}
pub fn sweep(s: &mut [f64], sr: usize, f: &dyn Fn(f64) -> f64, q: &dyn Fn(f64) -> f64, mode: &str) {
    let mut sv = Svf::new(sr, f(0.0), q(0.0));
    for i in 0..s.len() {
        if i & 15 == 0 { let t = i as f64 / sr as f64; sv.set(clamp(f(t), 20.0, sr as f64 * 0.45), q(t)); }
        sv.tick(s[i]);
        s[i] = if mode == "lp" { sv.lp } else if mode == "bp" { sv.bp } else { sv.hp };
    }
}
pub fn shape(s: &mut Vec<f64>, sr: usize, env: &dyn Fn(f64) -> f64) { for i in 0..s.len() { s[i] *= env(i as f64 / sr as f64); } }
pub fn ad(a: f64, tau: f64) -> impl Fn(f64) -> f64 { move |t: f64| if t < a { 0.5 - 0.5 * (PI * t / a).cos() } else { (-(t - a) / tau).exp() } }
pub fn smooth(u: f64) -> f64 { let x = clamp(u, 0.0, 1.0); x * x * (3.0 - 2.0 * x) }
/// DC block, air roll-off, NaN guard, trailing silence trimmed, 4 ms end fade. The last thing a sound sees.
pub fn finish(b: &Bus, keep: usize) -> (Vec<f32>, Vec<f32>) {
    let sr = b.sr; let top = 16500.0f64.min(sr as f64 * 0.4);
    let mut chans = [b.l.clone(), b.r.clone()];
    for c in chans.iter_mut() {
        let mut h = Biquad::make(sr, "hp", 22.0, 0.707, 0.0);
        let mut l1 = Biquad::make(sr, "lp", top, 0.5412, 0.0);
        let mut l2 = Biquad::make(sr, "lp", top, 1.3066, 0.0);
        for v in c.iter_mut() { let x = l2.tick(l1.tick(h.tick(*v))); *v = if x.is_finite() { x } else { 0.0 }; }
    }
    let mut peak = 0.0f64; for i in 0..b.n { peak = peak.max(chans[0][i].abs()).max(chans[1][i].abs()); }
    let mut end = b.n; let floor = peak * 1e-4;
    while end > keep + 1 && chans[0][end - 1].abs() < floor && chans[1][end - 1].abs() < floor { end -= 1; }
    let rang = end == b.n;
    end = b.n.min(end + secs(sr, 0.004));
    let fade = end.min(if rang { secs(sr, 0.4).min((end as f64 * 0.2).round() as usize) } else { secs(sr, 0.004) });
    let mut l = vec![0f32; end]; let mut r = vec![0f32; end];
    for i in 0..end {
        let g = if fade > 0 && i >= end - fade { 0.5 - 0.5 * (PI * (end - 1 - i) as f64 / fade as f64).cos() } else { 1.0 };
        l[i] = (chans[0][i] * g) as f32; r[i] = (chans[1][i] * g) as f32;
    }
    (l, r)
}

// --------------------------------------------------------------- measurement: K-weighted power
pub fn k_weight(x: &[f32], sr: usize) -> Vec<f64> {
    let mut out = vec![0.0f64; x.len()];
    {
        let (g, q, fc) = (3.999843853973347f64, 0.7071752369554196f64, 1681.974450955533f64);
        let k = (PI * fc / sr as f64).tan(); let vh = 10f64.powf(g / 20.0); let vb = vh.powf(0.4996667741545416);
        let a0 = 1.0 + k / q + k * k;
        let (b0, b1, b2) = ((vh + (vb * k) / q + k * k) / a0, (2.0 * (k * k - vh)) / a0, (vh - (vb * k) / q + k * k) / a0);
        let (a1, a2) = ((2.0 * (k * k - 1.0)) / a0, (1.0 - k / q + k * k) / a0);
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        for i in 0..x.len() { let xi = x[i] as f64; let y = b0 * xi + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2; x2 = x1; x1 = xi; y2 = y1; y1 = y; out[i] = y; }
    }
    {
        let (fc, q) = (38.13547087602444f64, 0.5003270373238773f64);
        let k = (PI * fc / sr as f64).tan(); let a0 = 1.0 + k / q + k * k;
        let (a1, a2) = ((2.0 * (k * k - 1.0)) / a0, (1.0 - k / q + k * k) / a0);
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        for i in 0..out.len() { let xi = out[i]; let y = xi - 2.0 * x1 + x2 - a1 * y1 - a2 * y2; x2 = x1; x1 = xi; y2 = y1; y1 = y; out[i] = y; }
    }
    out
}
/// Loudness (LUFS-scaled, ungated) of K-weighted channels over samples [a, b).
pub fn win_lufs(kl: &[f64], kr: &[f64], a: usize, b: usize) -> f64 {
    let lo = a; let hi = b.min(kl.len()); if hi <= lo { return -0.691 + 10.0 * (1e-20f64).log10(); }
    let mut s = 0.0; for i in lo..hi { s += kl[i] * kl[i] + kr[i] * kr[i]; }
    -0.691 + 10.0 * (s / (hi - lo) as f64).max(1e-20).log10()
}
/// The window where a sound actually speaks: 10 ms frames within 10 dB of the loudest, grown to the
/// contiguous run around it, clamped to 15..500 ms.
pub fn speaking_window(kl: &[f64], kr: &[f64], sr: usize) -> (usize, usize) {
    let hop = secs(sr, 0.01).max(1); let nf = (kl.len() + hop - 1) / hop; let mut e = vec![0.0f64; nf];
    for f in 0..nf { let mut s = 0.0; for i in f * hop..(f + 1) * hop { if i < kl.len() { s += kl[i] * kl[i] + kr[i] * kr[i]; } } e[f] = s; }
    let mut mx = 0.0; let mut at = 0;
    for f in 0..nf { if e[f] > mx { mx = e[f]; at = f; } }
    let (mut a, mut b) = (at, at); let th = mx * 0.1;
    while a > 0 && e[a - 1] >= th { a -= 1; }
    while b + 1 < nf && e[b + 1] >= th { b += 1; }
    let mut s0 = a * hop; let mut s1 = kl.len().min((b + 1) * hop);
    let min = secs(sr, 0.015); let max = secs(sr, 0.5);
    if s1 - s0 > max { let c = at * hop + hop / 2; s0 = s0.max((c as f64 - max as f64 / 2.0).round() as usize); s1 = s1.min(s0 + max); }
    if s1 - s0 < min { s1 = kl.len().min(s0 + min); }
    (s0, s1)
}

// ------------------------------------------------------------------------------------ small room
fn hadamard8(x: &mut [f64; 8]) {
    let mut s = 1; while s < 8 { let mut j = 0; while j < 8 { let mut q = j; while q < j + s { let a = x[q]; let b = x[q + s]; x[q] = a + b; x[q + s] = a - b; q += 1; } j += s << 1; } s <<= 1; }
    for v in x.iter_mut() { *v *= 0.35355339059327373; }
}
pub struct SmallRoomOpts { pub rt60: f64, pub size: f64, pub er: f64, pub late: f64, pub predelay: f64, pub hp: f64, pub lp: f64, pub damp: f64, pub seed: u32 }
impl Default for SmallRoomOpts {
    fn default() -> Self { SmallRoomOpts { rt60: 0.3, size: 1.0, er: 0.5, late: 0.6, predelay: 0.006, hp: 200.0, lp: 8000.0, damp: 5200.0, seed: 1 } }
}
/// Returns the WET signal only: (L, R, lateL, lateR).
pub fn small_room(l: &[f64], r: &[f64], sr: usize, o: &SmallRoomOpts) -> (Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>) {
    let n = l.len();
    let seed_f = o.seed as f64 * 2654435761.0;
    let mut rng = Rng::new((seed_f as u64 & 0xffff_ffff) as u32);
    let mut inl = l.to_vec(); let mut inr = r.to_vec();
    for c in [&mut inl, &mut inr] {
        let mut h = Biquad::make(sr, "hp", o.hp, 0.7, 0.0); let mut lp = Biquad::make(sr, "lp", o.lp, 0.7, 0.0);
        for v in c.iter_mut() { *v = lp.tick(h.tick(*v)); }
    }
    let pd = (o.predelay * sr as f64).round() as usize;
    struct Step { lens: Vec<usize>, bufs: Vec<Vec<f64>>, idx: Vec<usize>, flip: Vec<f64>, perm: Vec<usize> }
    let mut steps: Vec<Step> = Vec::new();
    for w in [0.003f64, 0.006, 0.012, 0.024] {
        // the JavaScript draws all eight lengths, THEN all eight polarities, then the permutation
        let mut lens: Vec<usize> = Vec::new();
        for c in 0..8 { let len = (((w * o.size * (c as f64 + rng.next())) / 8.0) * sr as f64).round().max(1.0) as usize; lens.push(len); }
        let mut flip: Vec<f64> = Vec::new();
        for _ in 0..8 { flip.push(if rng.next() < 0.5 { -1.0 } else { 1.0 }); }
        let bufs: Vec<Vec<f64>> = lens.iter().map(|l| vec![0.0; l + 1]).collect();
        let idx: Vec<usize> = vec![0; 8];
        let mut perm: Vec<usize> = (0..8).collect();
        let mut i = 7; while i > 0 { let j = (rng.next() * (i as f64 + 1.0)) as usize; perm.swap(i, j); i -= 1; }
        steps.push(Step { lens, bufs, idx, flip, perm });
    }
    const N: usize = 8;
    let mut base = [0.0f64; N];
    for c in 0..N { base[c] = 0.018 * o.size * (55.0f64 / 18.0).powf((c as f64 + 0.5 * rng.next()) / N as f64); }
    let max_mod = 0.0006 * sr as f64;
    let lens: Vec<usize> = base.iter().map(|s| (s * sr as f64).round() as usize).collect();
    let mut fb: Vec<Vec<f64>> = lens.iter().map(|l| vec![0.0; l + max_mod.ceil() as usize + 4]).collect();
    let mut w = [0usize; N];
    let gain: Vec<f64> = base.iter().map(|s| 10f64.powf((-3.0 * s) / o.rt60.max(0.05))).collect();
    let dk = one_pole_coef(sr, o.damp);
    let mut lp = [0.0f64; N];
    let mut mod_hz = [0.0f64; N]; let mut mod_ph = [0.0f64; N]; let mut mod_amt = [0.0f64; N];
    // the JavaScript draws three whole arrays in turn: all eight modHz, then all modPh, then all modAmt
    for c in 0..N { mod_hz[c] = 0.35 + 0.9 * rng.next(); }
    for c in 0..N { mod_ph[c] = rng.next() * TAU; }
    for c in 0..N { mod_amt[c] = max_mod * (0.4 + 0.6 * rng.next()); }
    let mut outl = vec![0f32; n]; let mut outr = vec![0f32; n]; let mut tl = vec![0f32; n]; let mut tr = vec![0f32; n];
    let mut x = [0.0f64; N]; let mut y = [0.0f64; N];
    for i in 0..n {
        let a = if i >= pd { inl[i - pd] } else { 0.0 };
        let b = if i >= pd { inr[i - pd] } else { 0.0 };
        for c in 0..N { x[c] = if c & 1 == 1 { b } else { a }; }
        for k in 0..4 {
            let st = &mut steps[k];
            for c in 0..N {
                let l0 = st.bufs[c].len(); let wi = st.idx[c]; let nx = if wi + 1 == l0 { 0 } else { wi + 1 };
                st.bufs[c][wi] = x[c]; y[c] = st.bufs[c][nx] * st.flip[c]; st.idx[c] = nx;
            }
            let perm = st.perm.clone();
            for c in 0..N { x[c] = y[perm[c]]; }
            hadamard8(&mut x);
        }
        let (mut el, mut er) = (0.0, 0.0);
        for c in 0..N { if c & 1 == 1 { er += x[c] * if c & 2 == 2 { -1.0 } else { 1.0 }; } else { el += x[c] * if c & 2 == 2 { -1.0 } else { 1.0 }; } }
        let mut sum = 0.0;
        for c in 0..N {
            let l0 = fb[c].len();
            let d = lens[c] as f64 + mod_amt[c] * (mod_ph[c] + (TAU * mod_hz[c] * i as f64) / sr as f64).sin();
            let rp = w[c] as f64 - d; let j = rp.floor(); let f = rp - j;
            let i0 = (((j as i64 % l0 as i64) + l0 as i64) % l0 as i64) as usize; let i1 = (i0 + 1) % l0;
            y[c] = fb[c][i0] + (fb[c][i1] - fb[c][i0]) * f; sum += y[c];
        }
        let h = (2.0 / N as f64) * sum;
        let (mut ll, mut lr) = (0.0, 0.0);
        for c in 0..N {
            let v = (y[c] - h) * gain[c]; lp[c] += dk * (v - lp[c]);
            let l0 = fb[c].len(); fb[c][w[c]] = lp[c] + x[c] * 0.5; w[c] = (w[c] + 1) % l0;
            if c & 1 == 1 { lr += y[c] * if c & 2 == 2 { -1.0 } else { 1.0 }; } else { ll += y[c] * if c & 2 == 2 { -1.0 } else { 1.0 }; }
        }
        tl[i] = (ll * o.late * 0.5) as f32; tr[i] = (lr * o.late * 0.5) as f32;
        outl[i] = (el * o.er * 0.5 + tl[i] as f64) as f32; outr[i] = (er * o.er * 0.5 + tr[i] as f64) as f32;
    }
    (outl, outr, tl, tr)
}

/// The space every kit sound sits in: a diffused small room, its size following the decay asked for,
/// with its own seed and +-8 % decay and level per trigger.
fn space(b: &mut Bus, r: &mut Rng, rt60: f64, mix: f64, er: f64, predelay: f64, hp: f64, lp: f64) {
    let rt = rt60 * (0.92 + 0.16 * r.next());
    let m = mix * (0.92 + 0.16 * r.next());
    let seed = (r.next() * 4294967295.0) as u32;
    if std::env::var("MIX_SPACE_DEBUG").is_ok() { eprintln!("space rt={rt:.9} mix={m:.9} seed={seed}"); }
    let o = SmallRoomOpts { rt60: rt, size: clamp(0.35 + rt * 0.55, 0.35, 1.8), er: er * 1.1, late: 0.75, predelay, hp, lp, damp: lp * 0.7, seed };
    let (wl, wr, _, _) = small_room(&b.l, &b.r, b.sr, &o);
    for i in 0..b.n { b.l[i] += wl[i] as f64 * m; b.r[i] += wr[i] as f64 * m; }
}
/// Transient shaper: the fast/slow envelope ratio is large only on the attack.
fn punch(b: &mut Bus, amt: f64) {
    let sr = b.sr; let ka = |t: f64| 1.0 - (-1.0 / (t * sr as f64)).exp();
    let (fa, fr, sa, srl, sm) = (ka(0.0002), ka(0.006), ka(0.007), ka(0.07), ka(0.0008));
    let (mut f, mut s, mut g) = (0.0, 0.0, 1.0);
    for i in 0..b.n {
        let x = b.l[i].abs().max(b.r[i].abs());
        f += (if x > f { fa } else { fr }) * (x - f); s += (if x > s { sa } else { srl }) * (x - s);
        let want = if s > 1e-9 { clamp((f / s).powf(amt), 1.0, 2.8) } else { 1.0 };
        g += sm * (want - g);
        b.l[i] *= g; b.r[i] *= g;
    }
}

// ----------------------------------------------------------------------------------- physical kit
fn env(t: f64, attack: f64, hold: f64, decay: f64) -> f64 {
    if t < 0.0 { 0.0 } else if t < attack { (1.0 - (PI * t / attack).cos()) / 2.0 } else if t < attack + hold { 1.0 } else { (-(t - attack - hold) / decay).exp() }
}
/// Raised-cosine contact force drives second-order damped resonators.
fn strike(sr: usize, n: usize, f: f64, ratios: &[f64], decay: f64, contact: f64, r: &mut Rng) -> Vec<f64> {
    let mut out = buf(n); let count = secs(sr, contact).max(2);
    for (k, ratio) in ratios.iter().enumerate() {
        let freq = f * ratio * (1.0 + (r.next() - 0.5) * 0.006);
        let rad = (-1.0 / (sr as f64 * decay / ratio.sqrt())).exp();
        let a = 2.0 * rad * (TAU * freq / sr as f64).cos(); let b = rad * rad;
        let (mut y1, mut y2) = (0.0, 0.0);
        for i in 0..n {
            let force = if i < count { (1.0 - (TAU * i as f64 / count as f64).cos()) / count as f64 } else { 0.0 };
            let y = a * y1 - b * y2 + force; y2 = y1; y1 = y; out[i] += y / (1.0 + k as f64 * 0.9);
        }
    }
    out
}
fn phys_room(bus: &mut Bus, input: &[f64], seed: u32, mix: f64) {
    let o = SmallRoomOpts { rt60: 0.22, size: 0.4, er: 0.55, late: 0.55, predelay: 0.004, hp: 600.0, lp: 9500.0, damp: 6500.0, seed };
    let (l, r, _, _) = small_room(input, input, bus.sr, &o);
    let lf: Vec<f64> = l.iter().map(|v| *v as f64).collect(); let rf: Vec<f64> = r.iter().map(|v| *v as f64).collect();
    bus.add2(&lf, &rf, 0, mix);
}
fn click(bus: &mut Bus, at: usize, sr: usize, r: &mut Rng, freq: f64, gain: f64) -> Vec<f64> {
    let n = secs(sr, 0.065); let mut snap = white(r, n); let mut grit = white(r, n);
    filt(&mut snap, sr, Some(2500.0), Some(11000.0), None, 0.707); filt(&mut grit, sr, None, None, Some(4600.0), 0.8);
    for i in 0..n { let t = i as f64 / sr as f64; snap[i] *= env(t, 0.0002, 0.0, 0.0006); grit[i] *= env(t, 0.0003, 0.0, 0.002); }
    let tink = strike(sr, n, freq, &[1.0, 1.62, 2.16], 0.005, 0.0003, r);
    let body = strike(sr, n, 550.0, &[1.0, 1.7], 0.009, 0.001, r);
    let mut transient = buf(n); for i in 0..n { transient[i] = snap[i] * 0.4 + grit[i] * 0.1; }
    bus.add_fixed(&transient, at as i64, gain, 0.0, 0.0);
    bus.add_fixed(&tink, at as i64, gain * 0.5, 0.0, 0.0);
    bus.add_fixed(&body, at as i64, gain * 0.1, 0.0, 0.0);
    transient
}
pub struct Made { pub bus: Bus, pub hit: usize, pub fade_start_db: Option<f64> }
pub fn make_physics(kind: &str, seed: u32, length_s: Option<f64>, pitch: f64, key_hz: Option<f64>, dir: f64, sr: usize) -> Made {
    let mut r = Rng::new(seed);
    let p = 2f64.powf(pitch / 12.0);
    let length = length_s.unwrap_or(match kind {
        "whoosh-short" => 0.55, "whoosh-long" => 1.2, "dark-riser" => 2.0, "typing" => 1.3,
        "impact" => 3.8, "sub-drop" => 1.5, "pop" => 0.16, _ => 0.3 });
    let n = secs(sr, length + if kind.starts_with("whoosh") { 0.45 } else if kind == "typing" { 0.2 } else { 0.0 });
    let mut bus = Bus::new(sr, n); let mut hit = 0usize;
    if kind == "click" || kind.starts_with("toggle") {
        let t = click(&mut bus, 0, sr, &mut r, 2200.0, 1.0);
        phys_room(&mut bus, &t, seed, 0.08);
        if kind.starts_with("toggle") { let f = if kind == "toggle-on" { 2200.0 * 1.15 } else { 2200.0 / 1.15 }; click(&mut bus, secs(sr, 0.052), sr, &mut r, f, 0.7); }
        for c in [&mut bus.l, &mut bus.r] {
            let mut hp = Biquad::make(sr, "hp", 200.0, 0.707, 0.0); let mut dip = Biquad::make(sr, "peak", 3200.0, 1.0, -3.0);
            for v in c.iter_mut() { *v = dip.tick(hp.tick(*v)); }
        }
    } else if kind == "typing" {
        let mut at = 0.0f64; let mut previous: i64 = -1;
        while at < length - 0.14 {
            let mut key = (r.next() * 12.0) as i64; if key == previous { key = (key + 1) % 12; } previous = key;
            let g0 = 0.65 + r.next() * 0.25;
            click(&mut bus, secs(sr, at), sr, &mut r, 1800.0 + key as f64 * 105.0, g0);
            bus.add_fixed(&strike(sr, secs(sr, 0.055), 1050.0 + key as f64 * 37.0, &[1.0, 1.23, 1.57, 1.93, 2.35, 2.82, 3.34], 0.0045, 0.000076, &mut r), secs(sr, at) as i64, 0.13, 0.0, 0.0);
            bus.add_fixed(&strike(sr, secs(sr, 0.09), 120.0 + key as f64 * 9.0, &[1.0, 1.8], 0.018, 0.000076, &mut r), secs(sr, at + 0.02) as i64, 0.15, 0.0, 0.0);
            bus.add_fixed(&strike(sr, secs(sr, 0.06), 9000.0, &[1.0], 0.001, 0.000076, &mut r), secs(sr, at + 0.003) as i64, 0.008, 0.0, 0.0);
            click(&mut bus, secs(sr, at + 0.07 + r.next() * 0.04), sr, &mut r, 2900.0 + key as f64 * 70.0, 0.12);
            at += 0.062 + r.next() * 0.086;
        }
        let mut floor = pink(&mut r, n); for i in 0..n { floor[i] *= 0.0006 * (i as f64 / (sr as f64 * 0.005)).min(1.0); }
        bus.add_fixed(&floor, 0, 1.0, 0.0, 0.0);
    } else if kind == "pop" || kind == "pop-in" {
        let mut a = buf(n); let mut breath = pink(&mut r, n); let mut phase = 0.0;
        filt(&mut breath, sr, None, None, Some(if kind == "pop" { 620.0 } else { 1800.0 }), 0.8);
        if kind == "pop" { hit = secs(sr, 0.033); }
        let lead = if kind == "pop" { 0.03 } else { 0.0 };
        for i in 0..n {
            let t = i as f64 / sr as f64 - lead; if t < 0.0 { continue; }
            let e = env(t, if kind == "pop" { 0.024 } else { 0.004 }, if kind == "pop" { 0.015 } else { 0.0 }, if kind == "pop" { 0.041 } else { 0.045 });
            let f = if kind == "pop" { 370.0 * 2f64.powf(0.7 / 12.0 * (-t / 0.0075).exp()) } else { 108.0 * (1.0 + 0.35 * (-t / 0.025).exp()) };
            phase += TAU * f * p / sr as f64;
            a[i] = e * (phase.sin() + if kind == "pop" { 0.57 * (2.0 * phase).sin() + 0.35 * (3.0 * phase).sin() + 0.12 * (1.72 * phase).sin() } else { 0.0 })
                + breath[i] * e * 0.2 + (TAU * 129.0 * t).sin() * env(t, 0.005, 0.0, 0.025) * 0.16;
        }
        filt(&mut a, sr, Some(112.0), Some(3500.0), None, 0.707); bus.add_fixed(&a, 0, 1.0, 0.0, 0.0);
        if kind == "pop-in" { click(&mut bus, 0, sr, &mut r, 3500.0, 0.18); }
    } else if kind.starts_with("whoosh") {
        let nn = secs(sr, length); let apex = length * 0.48; let source = pink(&mut r, nn); let mut sig = buf(nn);
        let mut fs = [Svf::new(sr, 1000.0, 1.0), Svf::new(sr, 1000.0, 1.0), Svf::new(sr, 1000.0, 1.0)]; let mut lp = Svf::new(sr, 1000.0, 0.7);
        hit = secs(sr, apex);
        for i in 0..nn {
            let t = i as f64 / sr as f64;
            let d = if t < apex { -30.0 * ((apex - t) / apex).powf(0.7) } else { -30.0 * ((t - apex) / (length - apex)).powf(1.3) };
            let amp = 10f64.powf(d / 20.0);
            let wake = if t > apex { 2f64.powf(-0.6 * (1.0 - (-(t - apex) / 0.25).exp())) } else { 1.0 };
            let f = 420.0 * (0.35 + 2.5 * amp.sqrt()) * wake * 2f64.powf(-0.35 * ((t - apex) / 0.06).tanh());
            let mut x = 0.0;
            for j in 0..3 { fs[j].set(f * [1.0, 1.6, 2.5][j], 1.0); fs[j].tick(source[i]); x += fs[j].bp / (1.0 + j as f64); }
            lp.set(f * 4.0, 0.7); lp.tick(x);
            sig[i] = lp.lp * amp * (i as f64 / (sr as f64 * 0.008)).min(1.0) * (((nn - i - 1) as f64) / (sr as f64 * 0.015)).min(1.0);
        }
        let ap = apex; let dd = dir; let srr = sr as f64;
        let sigc = sig.clone();
        bus.add(&sig, 0, 1.0, move |i| dd * 0.06 * ((i as f64 / srr - ap) / 0.06).tanh(), 0.0);
        phys_room(&mut bus, &sigc, seed, 0.06);
    } else if kind == "dark-riser" {
        let nn = secs(sr, length); let noise = pink(&mut r, nn); let mut sig = buf(nn); let mut sv = Svf::new(sr, 150.0, 1.0); hit = nn;
        for i in 0..nn {
            let t = i as f64 / sr as f64; let u = t / length;
            let amp = 10f64.powf(-42.0 * (1.0 - u).powf(1.4) / 20.0);
            sv.set(150.0 + 350.0 * u, 1.0); sv.tick(noise[i]);
            let back = length - 0.03 - t;
            let phase = TAU * (20.0 * back - 6.0 * back * back / (0.3 * length - 0.03).max(0.001));
            let depth = (((u - 0.7) * length) / 0.02).min(1.0).max(0.0);
            let gate = if u < 0.7 || back <= 0.0 { 1.0 } else { 1.0 - depth * (0.5 - 0.5 * phase.cos()) };
            sig[i] = amp * (sv.bp + 0.28 * (TAU * 48.0 * t).sin()) * gate * (((nn - 1 - i) as f64) / (sr as f64 * 0.025)).min(1.0);
        }
        bus.add_fixed(&sig, 0, 1.0, 0.0, 0.0);
    } else if kind == "impact" || kind == "cut-hit" || kind == "sub-drop" {
        let mut a = buf(n); let mut noise = pink(&mut r, n); filt(&mut noise, sr, None, Some(140.0), None, 0.707);
        let mut ph = 0.0; let root = key_hz.unwrap_or(44.0) * p; let mut kick = 0.0;
        for i in 0..n {
            let t = i as f64 / sr as f64;
            let f = if kind == "sub-drop" { root * (1.0 + 0.45 * (-t / 0.75).exp()) } else { 46.0 + (if kind == "cut-hit" { 179.0 } else { 94.0 }) * (-t / 0.048).exp() };
            ph += TAU * f / sr as f64;
            let e = env(t, 0.003, if kind == "sub-drop" { 0.15 } else { 0.0 }, if kind == "sub-drop" { 0.45 } else { 0.19 });
            let mut v = ph.sin() * e;
            if kind == "cut-hit" { kick += TAU * (93.0 + 82.0 * (-t / 0.04).exp()) / sr as f64; v += 0.5 * kick.sin() * env(t, 0.002, 0.0, 0.06); }
            if kind == "sub-drop" { for h in 2..=6 { v += (ph * h as f64).sin() * e * 0.23 / h as f64; } }
            if kind == "impact" { v += noise[i] * 8.0 * env(t, 0.04, 3.0, 0.18); }
            a[i] = v;
        }
        bus.add_fixed(&a, 0, 1.0, 0.0, 0.0);
        if kind != "sub-drop" {
            bus.add_fixed(&strike(sr, n, 140.0, &[1.0, 1.59, 2.14, 2.30], 0.14, 0.001, &mut r), 0, 0.08, 0.0, 0.0);
            click(&mut bus, 0, sr, &mut r, 2200.0, 0.25);
            if kind == "impact" {
                let mut blast = pink(&mut r, secs(sr, 0.35)); filt(&mut blast, sr, None, None, Some(900.0), 0.8);
                for i in 0..blast.len() { blast[i] *= env(i as f64 / sr as f64, 0.002, 0.0, 0.06); }
                bus.add_fixed(&blast, 0, 0.8, 0.0, 0.0); phys_room(&mut bus, &blast, seed, 0.1);
            }
        }
    } else {
        let mut a = strike(sr, n, 1820.0 * p, &[1.0, 3.42, 0.5], 0.14, 0.0003, &mut r);
        for i in 0..n { let t = i as f64 / sr as f64; a[i] *= (if t < 0.032 { 1.0 } else { 0.063 + 0.937 * (-(t - 0.032) / 0.002).exp() }) * (1.0 + 0.08 * (TAU * 24.0 * t).sin()); }
        bus.add_fixed(&a, 0, 1.0, 0.0, 0.0);
    }
    let fade = n.min(secs(sr, if kind == "impact" { 0.25 } else if kind == "pop" { 0.025 } else { 0.035 }));
    let mut peak = 0.0f64; let mut tail = 0.0f64;
    for c in [&bus.l, &bus.r] { for i in 0..n { let x = c[i].abs(); peak = peak.max(x); if i >= n.saturating_sub(fade + secs(sr, 0.005)) && i < n - fade { tail = tail.max(x); } } }
    let fade_start_db = 20.0 * (tail.max(1e-20) / peak.max(1e-20)).log10();
    for c in [&mut bus.l, &mut bus.r] { for i in 0..fade { c[n - 1 - i] *= (1.0 - (PI * i as f64 / fade as f64).cos()) / 2.0; } }
    Made { bus, hit, fade_start_db: Some(fade_start_db) }
}

// ---------------------------------------------------------------------------------- typing models
fn key_properties(key: i64) -> ([f64; 4], f64) {
    let mut r = Rng::new(((key + 1) * 739391) as u32);
    let mut bands = [0.0f64; 4];
    for (i, f) in [180.0f64, 420.0, 900.0, 2200.0].iter().enumerate() { bands[i] = f * (0.93 + 0.14 * r.next()); }
    (bands, 10f64.powf((r.next() * 4.0 - 2.0) / 20.0))
}
pub fn typing_real(seed: u32, length: f64, sr: usize) -> Made {
    let mut r = Rng::new(seed); let mut bus = Bus::new(sr, secs(sr, length + 0.2));
    let mut at = 0.015f64; let mut count = 0i64;
    while at < (length - 0.16).max(0.016) {
        let space = count % (4 + (r.next() * 5.0) as i64) == 3;
        let velocity = 10f64.powf((r.next() * 20.0 - 10.0) / 20.0); let p = (r.next() - 0.5) * 0.16;
        let mut hit = |bus: &mut Bus, time: f64, gain: f64, decay: f64, r: &mut Rng| {
            let mut a = white(r, secs(sr, 0.2)); filt(&mut a, sr, Some(120.0), Some(4800.0), None, 0.707);
            for i in 0..a.len() { a[i] *= ((-(i as f64) / sr as f64 / decay).exp() + 0.04 * (-(i as f64) / sr as f64 / 0.033).exp()) * (i as f64 / (sr as f64 * 0.002)).min(1.0); }
            bus.add_fixed(&a, secs(sr, time) as i64, gain * velocity, p, 0.0);
        };
        hit(&mut bus, at, if space { 0.8 } else { 1.0 }, 0.006 + r.next() * 0.003, &mut r);
        let t2 = at + 0.045 + r.next() * 0.055; hit(&mut bus, t2, 0.28 + r.next() * 0.18, 0.003 + r.next() * 0.003, &mut r);
        at += (if space { 0.20 } else { 0.09 }) + r.next() * (if space { 0.14 } else { 0.12 }) + if count % 13 == 12 { 0.2 + r.next() * 0.2 } else { 0.0 };
        count += 1;
    }
    let mut ambience = white(&mut r, bus.n); filt(&mut ambience, sr, Some(200.0), Some(6000.0), None, 0.707);
    bus.add_fixed(&ambience, 0, 0.0012, 0.0, 0.0);
    if length <= 0.176 {
        let end = secs(sr, length); let fade = secs(sr, 0.035f64.min(length / 2.0));
        for c in [&mut bus.l, &mut bus.r] { for i in end.saturating_sub(fade)..c.len() { c[i] *= if i >= end { 0.0 } else { (0.5 + 0.5 * (PI * (i - (end - fade)) as f64 / fade as f64).cos()).powi(3) }; } }
    }
    Made { bus, hit: 0, fade_start_db: None }
}
pub fn typing_models(variant: &str, seed: u32, length: f64, sr: usize) -> Made {
    let mut r = Rng::new(seed); let n = secs(sr, length + 0.2); let mut bus = Bus::new(sr, n);
    let laptop = variant == "laptop"; let soft = variant == "soft";
    let mut at = 0.0f64; let mut count = 0i64; let mut word = 3 + (r.next() * 6.0) as i64; let mut pos = 0i64;
    while at < (length - 0.15).max(0.001) {
        let space = pos == word; let key = if space { 29 } else { (r.next() * 29.0) as i64 };
        let (bands, kgain) = key_properties(key);
        let p = if space { 0.0 } else { ((key % 10) as f64 / 9.0 - 0.5) * 0.3 };
        let velocity = 10f64.powf(((r.next() * 6.0 - 3.0) + if pos == 0 { 1.0 } else { 0.0 }) / 20.0) * kgain * if laptop { 0.708 } else { 1.0 };
        let mut event = |bus: &mut Bus, r: &mut Rng, when: f64, bright: f64, gain: f64, decay_scale: f64| -> Vec<f64> {
            let size = secs(sr, 0.16); let source = white(r, size); let mut sig = buf(size);
            for j in 0..4 {
                let mut b = source.clone();
                let f = bands[j] * if space { 0.7 } else { 1.0 } * if soft { 0.85 } else { 1.0 } * if laptop { 1.5 } else { 1.0 } * bright;
                filt(&mut b, sr, None, None, Some(f), 3.0);
                let decay = (if space { 0.045 } else if laptop { [0.015, 0.013, 0.010, 0.008][j] } else { [0.035, 0.028, 0.021, 0.015][j] }) * decay_scale;
                for i in 0..size { sig[i] += b[i] * (-(i as f64) / sr as f64 / decay).exp() * [650.0, 30.0, 2.0, 0.25][j]; }
            }
            bus.add_fixed(&sig, secs(sr, when) as i64, gain * velocity, p, 0.0);
            sig
        };
        let bottom = at + if soft { 0.0 } else { 0.003 };
        let body = event(&mut bus, &mut r, bottom, 1.0, 1.0, 1.0);
        if !soft {
            let mut c = white(&mut r, secs(sr, 0.004)); filt(&mut c, sr, Some(2000.0), Some(5000.0), None, 0.707);
            let (mut ce, mut be) = (0.0, 0.0);
            for i in 0..c.len() { c[i] *= (PI * i as f64 / c.len() as f64).sin(); ce += c[i] * c[i]; if i < body.len() { be += body[i] * body[i]; } }
            bus.add_fixed(&c, secs(sr, at) as i64, (be / ce.max(1e-30)).sqrt() * 0.2 * velocity, p, 0.0);
        }
        if !laptop { let t = bottom + 0.055 + 0.065 * r.next(); event(&mut bus, &mut r, t, 1.45, 0.32, 0.4); }
        if space { event(&mut bus, &mut r, bottom + 0.007, 1.4, 0.08, 0.25); event(&mut bus, &mut r, bottom + 0.015, 1.4, 0.07, 0.25); }
        count += 1; pos += 1;
        if space { let g = 0.18 + 0.14 * r.next(); pos = 0; word = 3 + (r.next() * 6.0) as i64; at += if count % 12 == 0 { 0.4 + 0.3 * r.next() } else { g }; }
        else { let z = (-2.0 * r.next().max(1e-8).ln()).sqrt() * (TAU * r.next()).cos(); let gap = (0.115 * (0.28 * z).exp()).max(0.07).min(0.19); at += if count % 12 == 0 { 0.4 + 0.3 * r.next() } else { gap }; }
    }
    for c in [&mut bus.l, &mut bus.r] {
        let mut hp = Biquad::make(sr, "hp", 70.0, 0.707, 0.0); let mut lp = Biquad::make(sr, "lp", 9000.0, 0.707, 0.0);
        for v in c.iter_mut() { *v = lp.tick(hp.tick(*v)); }
    }
    let l = bus.l.clone(); let rr = bus.r.clone(); let delay = secs(sr, 0.004);
    for i in delay..n { bus.l[i] += l[i - delay] * 0.158; bus.r[i] += rr[i - delay] * 0.158; }
    let (wl, wr, _, _) = small_room(&l, &rr, sr, &SmallRoomOpts { rt60: 0.12, size: 0.4, er: 0.4, late: 0.4, predelay: 0.004, hp: 200.0, lp: 9000.0, damp: 6500.0, seed });
    let wlf: Vec<f64> = wl.iter().map(|v| *v as f64).collect(); let wrf: Vec<f64> = wr.iter().map(|v| *v as f64).collect();
    bus.add2(&wlf, &wrf, 0, 0.063);
    let end = secs(sr, length); let fade = secs(sr, 0.035f64.min(length / 2.0));
    for c in [&mut bus.l, &mut bus.r] { for i in end.saturating_sub(fade)..n { c[i] *= if i >= end { 0.0 } else { (0.5 + 0.5 * (PI * (i - (end - fade)) as f64 / fade as f64).cos()).powi(3) }; } }
    Made { bus, hit: 0, fade_start_db: None }
}
pub fn notification_models(variant: &str, seed: u32, root: f64, sr: usize) -> Made {
    let mut r = Rng::new(seed); let n = secs(sr, 0.7); let mut bus = Bus::new(sr, n); let mut a = buf(n);
    let bar = variant == "bar";
    let note = |a: &mut Vec<f64>, start: f64, f: f64, gain: f64, ratios: &[f64], decay: f64, attack: f64, bar: bool| {
        for i in secs(sr, start)..n {
            let t = i as f64 / sr as f64 - start; let rise = (t / attack).min(1.0);
            let e = (0.5 - 0.5 * (PI * rise).cos()) * (-t / decay).exp();
            for (j, ratio) in ratios.iter().enumerate() {
                a[i] += gain * e * (TAU * f * ratio * t).sin() / (1.0 + j as f64 * 2.0) * (-t * (if bar && j > 0 { 3.0 } else { j as f64 / 0.8 }) / decay).exp();
            }
        }
    };
    if bar { note(&mut a, 0.0, root, 1.0, &[1.0, 3.9, 9.2], 0.035, 0.005, true); note(&mut a, 0.075, root * 1.25, 0.794, &[1.0, 3.9, 9.2], 0.035, 0.005, true); }
    else if variant == "glass" {
        note(&mut a, 0.0, root - 0.4, 0.5, &[1.0, 2.32, 4.25, 6.63], 0.5, 0.0015, false);
        note(&mut a, 0.0, root + 0.4, 0.5, &[1.0], 0.5, 0.0015, false);
        let mut tap = white(&mut r, secs(sr, 0.0015)); filt(&mut tap, sr, None, None, Some(4000.0), 2.0);
        for i in 0..tap.len() { a[i] += tap[i] * 3.0 * (PI * i as f64 / tap.len() as f64).sin(); }
    } else {
        let mut phase = 0.0;
        for i in 0..secs(sr, 0.06) { let t = i as f64 / sr as f64; phase += TAU * root * (1.0 + 0.6 * t / 0.06) / sr as f64; a[i] += phase.sin() * (PI * (t / 0.003).min(1.0) / 2.0).sin() * (-t / 0.012).exp(); }
        let mut tick = white(&mut r, secs(sr, 0.001));
        for i in 0..tick.len() { a[i] += tick[i] * 0.05 * (PI * i as f64 / tick.len() as f64).sin(); }
    }
    for i in 0..n { let t = i as f64 / sr as f64; a[i] *= (0.0f64).max(((0.7 - t) / 0.1).min(1.0)); }
    bus.add_fixed(&a, 0, 1.0, 0.0, 0.0);
    Made { bus, hit: 0, fade_start_db: None }
}

// ------------------------------------------------------------------------------------ sfx audit
pub struct Audit { pub ok: bool, pub failures: Vec<String>, pub peak: f64 }
pub fn has_rising_glide(samples: &[f32], sr: usize) -> bool {
    let hop = ((sr as f64 * 0.01).round() as usize).max(1); let size = ((sr as f64 * 0.02).round() as usize).max(2);
    let mut freqs: Vec<f64> = Vec::new();
    let mut start = 0usize;
    while start + size <= samples.len() {
        let mut best = 0.0; let mut lag_best = 0usize; let mut previous = -1.0; let mut previous_lag = 0usize; let mut rising = false;
        let lag_lo = (sr as f64 / 3500.0).floor().max(2.0) as usize; let lag_hi = ((sr as f64 / 100.0).floor() as usize).min(size >> 1);
        let mut lag = lag_lo;
        while lag <= lag_hi {
            let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
            let mut i = 0; while i < size - lag { let a = samples[start + i] as f64; let b = samples[start + i + lag] as f64; ab += a * b; aa += a * a; bb += b * b; i += 2; }
            let corr = ab / (aa * bb).max(1e-30).sqrt();
            if rising && corr < previous && previous > 0.8 { best = previous; lag_best = previous_lag; break; }
            rising = corr > previous; previous = corr; previous_lag = lag; lag += 1;
        }
        freqs.push(if best > 0.8 { sr as f64 / lag_best as f64 } else { 0.0 });
        start += hop;
    }
    let mut i = 0;
    while i + 5 < freqs.len() {
        let part = &freqs[i..i + 6];
        let ok = part.iter().enumerate().all(|(j, f)| *f > 0.0 && (j == 0 || *f >= part[j - 1] * 0.98));
        if ok && part[5] / part[0] > 2f64.powf(4.0 / 12.0) { return true; }
        i += 1;
    }
    false
}
pub fn audit_sfx(chans: &[&[f32]], sr: usize, whip: bool) -> Audit {
    let n = chans[0].len(); let mut failures: Vec<String> = Vec::new();
    let mut peak = 0.0f64; let mut invalid = false;
    for c in chans { for i in 0..n { let v = c[i] as f64; if !v.is_finite() { invalid = true; } else { peak = peak.max(v.abs()); } } }
    if invalid { failures.push("non-finite samples".into()); }
    if whip && has_rising_glide(chans[0], sr) { failures.push("rising glide".into()); }
    if peak < 0.001 { failures.push("silence".into()); }
    if peak == 0.0 { return Audit { ok: false, failures, peak }; }
    let edge = peak * 0.01;
    if chans.iter().any(|c| (c[0] as f64).abs() > edge || (c[n - 1] as f64).abs() > edge) { failures.push("edge".into()); }
    if chans.iter().any(|c| { let mut s = 0.0; for v in c.iter() { s += *v as f64; } (s / n as f64).abs() > edge }) { failures.push("dc".into()); }
    let radius = ((sr as f64 * 0.005).round() as usize).max(2);
    let mut clicked = false;
    for c in chans {
        let mut prefix = vec![0.0f64; n + 1];
        for i in 1..n - 1 { let d = c[i + 1] as f64 - 2.0 * c[i] as f64 + c[i - 1] as f64; prefix[i + 1] = d * d; }
        for i in 1..=n { prefix[i] += prefix[i - 1]; }
        let mut i = 1;
        while i < n - 1 && !clicked {
            let d = c[i + 1] as f64 - 2.0 * c[i] as f64 + c[i - 1] as f64;
            let a = (i.saturating_sub(radius)).max(1); let b = (i + radius + 1).min(n - 1);
            let rms = ((prefix[b] - prefix[a] - d * d).max(0.0) / (b - a).max(1) as f64).sqrt();
            if (c[i] as f64).abs() > peak * 0.5 && d.abs() > peak * 0.5 && d.abs() > rms * 10f64.powf(18.0 / 20.0) { clicked = true; }
            i += 1;
        }
    }
    if clicked { failures.push("second-difference click".into()); }
    let tail = ((sr as f64 * 0.005).round() as usize).max(1); let mut tail_peak = 0.0f64;
    for c in chans { for i in n.saturating_sub(tail)..n { tail_peak = tail_peak.max((c[i] as f64).abs()); } }
    if tail_peak > peak * 10f64.powf(-45.0 / 20.0) { failures.push("truncated tail".into()); }
    let mut first = n; let mut last = 0usize;
    for i in 0..n { if chans.iter().any(|c| c[i] != 0.0) { first = first.min(i); last = i; } }
    let gap_limit = ((sr as f64 * 0.002).ceil() as usize).max(1); let mut gap = 0usize;
    if first < n { for i in first..=last { gap = if chans.iter().all(|c| c[i] == 0.0) { gap + 1 } else { 0 }; if gap >= gap_limit { failures.push("digital silence gap".into()); break; } } }
    Audit { ok: failures.is_empty(), failures, peak }
}

// -------------------------------------------------------------------------------------- the kit
#[derive(Clone, Default)]
pub struct Opts {
    pub seed: u32, pub variant: Option<String>, pub pitch: f64, pub length_s: Option<f64>,
    pub beats: Option<f64>, pub bpm: Option<f64>, pub key: Option<String>, pub dir: f64, pub gain_db: f64,
    pub legacy: Option<bool>, pub sfx_version: Option<i64>,
}
pub struct Cx<'a> { pub sr: usize, pub r: &'a mut Rng, pub p: f64, pub dir: f64, pub key: Option<(i32, bool)>, pub bpm: f64, pub len: Option<f64>, pub beats: Option<f64> }
fn jj(c: &mut Cx, x: f64, amt: f64) -> f64 { x * (1.0 + (c.r.next() * 2.0 - 1.0) * amt) }
fn key_hz(c: &Cx, octave: i32, semis: i32) -> f64 {
    let (pc, _) = c.key.unwrap();
    440.0 * 2f64.powf((pc + semis + 12 * (octave + 1) - 69) as f64 / 12.0)
}
fn parse_key(key: &str) -> Result<(i32, bool), String> {
    let t = key.trim();
    let b = t.as_bytes();
    if b.is_empty() || !(b'A'..=b'G').contains(&b[0]) { return Err(format!("sfx: bad key \"{key}\" (use e.g. \"C\", \"Eb\", \"F#m\")")); }
    let mut pc = match b[0] { b'C' => 0, b'D' => 2, b'E' => 4, b'F' => 5, b'G' => 7, b'A' => 9, _ => 11 };
    let mut i = 1;
    if i < b.len() && (b[i] == b'#' || b[i] == b'b') { pc += if b[i] == b'#' { 1 } else { -1 }; i += 1; }
    let rest = &t[i..];
    if !(rest.is_empty() || rest == "m" || rest == "min" || rest == "minor") { return Err(format!("sfx: bad key \"{key}\" (use e.g. \"C\", \"Eb\", \"F#m\")")); }
    Ok(((pc + 12) % 12, !rest.is_empty()))
}
fn glock(f: f64, tau: f64, a: f64, t0: f64) -> Vec<Mode> {
    vec![ Mode { f, tau, a, t0, ..Default::default() }, Mode { f: f * 2.756, tau: tau * 0.42, a: a * 0.32, t0, ..Default::default() },
          Mode { f: f * 5.404, tau: tau * 0.18, a: a * 0.14, t0, ..Default::default() }, Mode { f: f * 8.933, tau: tau * 0.09, a: a * 0.06, t0, ..Default::default() } ]
}
/// A pass-by: the source moves along a line past the listener (distance sets level and air, radial
/// velocity sets the doppler glide, angle sets the pan). hit = the closest point.
struct PassBy { air: f64, tone: f64, tone_q: f64, body: f64, tone_amt: f64, body_amt: f64, dop: f64, spread: f64 }
fn pass_by(c: &mut Cx, b: &mut Bus, len: f64, o: &PassBy) -> usize {
    let (sr, p, dir) = (c.sr, c.p, c.dir);
    let n = secs(sr, len); let tc = len * 0.56; let w = len * 0.2;
    let geo = move |t: f64| { let x = (t - tc) / w; let d = (1.0 + x * x).sqrt(); (x, d, 1.0 / (1.0 + o.dop * (x / d))) };
    let edge = move |t: f64| (t / 0.03).min(1.0).min((len - t) / 0.03);
    let amp = move |t: f64| { let (_, d, _) = geo(t); d.powf(-1.7) * edge(t).max(0.0) };
    let spread = o.spread;
    let pan_at = move |i: usize| { let (x, d, _) = geo(i as f64 / sr as f64); clamp(dir * spread * (x / d), -1.0, 1.0) };
    let mut air = [pink(c.r, n), pink(c.r, n)];
    for s in air.iter_mut() {
        let (airf, pp) = (o.air, p);
        sweep(s, sr, &move |t: f64| { let (_, d, dd) = geo(t); airf * pp * dd * (0.55 + 0.45 / d) }, &|_| 0.7, "bp");
        for i in 0..n { s[i] *= amp(i as f64 / sr as f64); }
    }
    let mono: Vec<f64> = (0..n).map(|i| air[0][i] * 0.75 + air[1][i] * 0.25).collect();
    b.add(&mono, 0, 3.2, &pan_at, 0.0);
    b.add2(&air[1], &air[0], 0, 0.9);
    let mut edge_air = pink(c.r, n); filt(&mut edge_air, sr, Some(5200.0), None, None, 0.707);
    for i in 0..n { let t = i as f64 / sr as f64; edge_air[i] *= amp(t) * geo(t).2.powi(3); }
    b.add(&edge_air, -(secs(sr, 0.003) as i64), 0.55, &pan_at, 0.0);
    if o.tone_amt > 0.0 {
        let mut t = white(c.r, n); let (tone, tq, pp) = (o.tone, o.tone_q, p);
        sweep(&mut t, sr, &move |tt: f64| tone * pp * geo(tt).2, &move |_| tq, "bp");
        for i in 0..n { t[i] *= amp(i as f64 / sr as f64); }
        b.add(&t, 0, o.tone_amt, &pan_at, 0.0);
    }
    if o.body_amt > 0.0 {
        let mut s = pink(c.r, n); let body = o.body;
        sweep(&mut s, sr, &move |tt: f64| body * geo(tt).2, &|_| 0.8, "lp");
        for i in 0..n { s[i] *= amp(i as f64 / sr as f64); }
        b.add(&s, 0, o.body_amt, &|i| pan_at(i) * 0.4, 0.0);
    }
    secs(sr, tc)
}
pub fn make_tap(c: &mut Cx, v: &str) -> Made {
    let sr = c.sr; let p0 = (c.r.next() - 0.5) * 0.3;
    if v == "tick" || v == "tickHi" {
        let hi = v == "tickHi"; let mut b = Bus::new(sr, secs(sr, 0.05));
        let tau = jj(c, if hi { 0.0007 } else { 0.0013 }, 0.1);
        let s = burst(sr, c.r, if hi { 0.01 } else { 0.016 }, tau, Some(if hi { 3200.0 } else { 1800.0 }), Some(if hi { 14000.0 } else { 9000.0 }), None, 0.707, false);
        b.add_fixed(&s, 0, 1.0, p0, 0.0);
        b.add_fixed(&burst(sr, c.r, 0.004, 0.0004, Some(if hi { 6000.0 } else { 4000.0 }), None, None, 0.707, false), 0, 0.5, p0, 0.0);
        punch(&mut b, 0.3);
        return Made { bus: b, hit: 0, fade_start_db: None };
    }
    if v == "tock" {
        let mut b = Bus::new(sr, secs(sr, 0.08));
        let tau = jj(c, 0.0045, 0.1);
        b.add_fixed(&burst(sr, c.r, 0.03, tau, Some(450.0), Some(5500.0), None, 0.707, false), 0, 1.0, p0, 0.0);
        b.add_fixed(&burst(sr, c.r, 0.004, 0.0005, Some(2500.0), None, None, 0.707, false), 0, 0.45, p0, 0.0);
        punch(&mut b, 0.35);
        return Made { bus: b, hit: 0, fade_start_db: None };
    }
    let big = v == "impact"; let n = secs(sr, if big { 1.8 } else { 0.16 }); let mut b = Bus::new(sr, n);
    let lo = jj(c, if big { 42.0 } else { 48.0 }, 0.04); let tau = if big { 0.42 } else { 0.045 };
    let ch = chirp(sr, secs(sr, if big { 1.7 } else { 0.15 }), &move |t: f64| lo + 65.0 * (-t / 0.018).exp(), &ad(0.0015, tau), 0.0);
    let ch: Vec<f64> = ch.iter().map(|x| (x * 1.6).tanh() / 1.6f64.tanh()).collect();
    b.add_fixed(&ch, 0, 1.0, 0.0, 0.0);
    let t2 = jj(c, if big { 0.35 } else { 0.03 }, 0.1);
    let mut body = burst(sr, c.r, if big { 1.6 } else { 0.12 }, t2, None, Some(if big { 500.0 } else { 160.0 }), None, 0.707, false);
    filt(&mut body, sr, None, Some(if big { 500.0 } else { 160.0 }), None, 0.707);
    b.add_fixed(&body, 0, if big { 1.6 } else { 1.2 }, p0 * 0.5, 0.0);
    b.add_fixed(&burst(sr, c.r, 0.006, 0.0009, Some(1200.0), Some(6000.0), None, 0.707, false), 0, if big { 0.22 } else { 0.3 }, p0, 0.0);
    if big { space(&mut b, c.r, 0.9, 0.12, 0.5, 0.008, 120.0, 3000.0); }
    punch(&mut b, 0.3);
    Made { bus: b, hit: 0, fade_start_db: None }
}
pub fn make_whoosh(c: &mut Cx, v: &str) -> Made {
    let sr = c.sr;
    let cfg = match v {
        "air" => (0.7, 950.0, 1750.0, 7.0, 220.0, 0.5, 0.3, 0.22, 0.8),
        "fast" => (0.38, 1400.0, 2600.0, 8.0, 260.0, 0.55, 0.15, 0.32, 0.85),
        "deep" => (1.05, 460.0, 780.0, 5.0, 150.0, 0.3, 0.9, 0.2, 0.7),
        _ => (0.9, 620.0, 1050.0, 5.0, 180.0, 0.35, 0.25, 0.14, 0.6),
    };
    let len = c.len.unwrap_or_else(|| jj(c, cfg.0, 0.08));
    let mut b = Bus::new(sr, secs(sr, len + 0.8));
    let pb = PassBy { air: jj(c, cfg.1, 0.1), tone: jj(c, cfg.2, 0.1), tone_q: cfg.3, body: cfg.4, tone_amt: cfg.5, body_amt: cfg.6, dop: cfg.7, spread: cfg.8 };
    let hit = pass_by(c, &mut b, len, &pb);
    space(&mut b, c.r, if v == "deep" { 1.2 } else { 0.7 }, 0.12, 0.5, 0.008, 300.0, 7000.0);
    Made { bus: b, hit, fade_start_db: None }
}
pub fn make_swish(c: &mut Cx, v: &str) -> Made {
    let sr = c.sr;
    let len = c.len.unwrap_or_else(|| jj(c, if v == "soft" { 0.28 } else { 0.2 }, 0.1));
    let n = secs(sr, len); let mut b = Bus::new(sr, secs(sr, len + 0.5));
    let (f1, f2): (f64, f64) = if v == "out" { (3400.0, 1300.0) } else if v == "soft" { (900.0, 1900.0) } else { (1300.0, 3400.0) };
    let pk = 0.35; let p = c.p; let dir = c.dir;
    let f = move |t: f64| f1 * (f2 / f1).powf(smooth(t / len)) * p;
    let envf = move |t: f64| { let u = t / len; if u < pk { 0.5 - 0.5 * (PI * u / pk).cos() } else { (-(u - pk) * 4.5).exp() * (1.0 - smooth((u - 0.85) / 0.15)) } };
    let panf = move |i: usize| dir * (-0.35 + (0.7 * i as f64) / n as f64);
    for side in 0..2 {
        let mut s = pink(c.r, n);
        sweep(&mut s, sr, &f, &|_| if v == "soft" { 0.9 } else { 1.3 }, "bp");
        sweep(&mut s, sr, &f, &|_| 0.8, "bp");
        shape(&mut s, sr, &envf);
        b.add(&s, 0, 1.4, &|i| panf(i) + if side == 1 { 0.2 } else { -0.2 }, 0.0);
    }
    let mut t = white(c.r, n); sweep(&mut t, sr, &f, &|_| 6.0, "bp"); shape(&mut t, sr, &envf);
    b.add(&t, 0, if v == "soft" { 0.1 } else { 0.2 }, &panf, 0.0);
    space(&mut b, c.r, 0.35, 0.08, 0.5, 0.008, 250.0, 7000.0);
    Made { bus: b, hit: secs(sr, len * pk), fade_start_db: None }
}
pub fn make_riser(c: &mut Cx, v: &str) -> Made {
    let sr = c.sr;
    let len = c.len.unwrap_or_else(|| ((c.beats.unwrap_or(4.0)) * 60.0) / c.bpm);
    let n = secs(sr, len); let mut b = Bus::new(sr, n + secs(sr, 0.03));
    let (nz, tn) = if v == "air" { (1.0, 0.0) } else if v == "tonal" { (0.45, 1.0) } else { (0.8, 0.55) };
    let cut = move |t: f64| ((len - t) / 0.02).min(1.0);
    for side in 0..2 {
        let mut s = pink(c.r, n);
        sweep(&mut s, sr, &move |t: f64| 250.0 * 40f64.powf((t / len).powf(1.4)), &move |t: f64| 1.2 + 1.6 * (t / len), "lp");
        filt(&mut s, sr, Some(160.0), None, None, 0.707);
        shape(&mut s, sr, &move |t: f64| (t / len).powf(2.2) * cut(t));
        b.add(&s, 0, nz * 1.6, &move |i| if side == 1 { 1.0 } else { -1.0 } * (0.15 + 0.6 * (i as f64 / n as f64)), 0.0);
    }
    if tn > 0.0 {
        let beat = c.bpm / 60.0;
        let voices = [(key_hz(c, 3, 0), -0.5, 0.0), (key_hz(c, 3, 7), 0.5, 0.5), (key_hz(c, 4, 0), 0.0, 0.25), (key_hz(c, 5, 0), 0.0, 0.75)];
        let p = c.p;
        for (vi, (f, panv, phase)) in voices.iter().enumerate() {
            let mut s = buf(n); let mut ph = 0.0; let mut tp = *phase;
            for i in 0..n {
                let t = i as f64 / sr as f64; let u = t / len;
                let rate = beat * if u < 0.5 { 2.0 } else if u < 0.8 { 4.0 } else { 8.0 };
                let intens = 0.2 + 1.6 * u;
                tp += rate / sr as f64; ph += (TAU * f * p) / sr as f64;
                let trem = 1.0 - (0.25 + 0.45 * u) * (0.5 + 0.5 * (TAU * tp).cos());
                let fade_in = if vi == 3 { smooth((u - 0.55) / 0.35) } else { 1.0 };
                s[i] = (ph + intens * (2.0 * ph).sin()).sin() * trem * u.powf(1.8) * fade_in * cut(t);
            }
            let pv = *panv;
            b.add(&s, 0, tn * 0.22, &move |_| pv, 0.0);
        }
    }
    for ch in [&mut b.l, &mut b.r] { for v in ch.iter_mut() { *v = (*v * 1.3).tanh() / 1.3; } }
    Made { bus: b, hit: n, fade_start_db: None }
}
pub fn make_impact(c: &mut Cx, v: &str) -> Made {
    let sr = c.sr; let soft = v == "soft"; let pre = if v == "bloom" { secs(sr, 0.28) } else { 0 };
    let n = pre + secs(sr, if soft { 4.5 } else { 7.5 }); let mut b = Bus::new(sr, n); let p = c.p;
    let lo = jj(c, if soft { 40.0 } else { 44.0 }, 0.04) * p; let sub_tau = jj(c, if soft { 0.3 } else { 0.38 }, 0.1);
    let ch = chirp(sr, secs(sr, sub_tau * 8.0), &move |t: f64| lo + (if soft { 55.0 } else { 72.0 }) * p * (-t / 0.07).exp(), &ad(0.002, sub_tau), 0.0);
    let ch: Vec<f64> = ch.iter().map(|x| (x * 1.8).tanh() / 1.8f64.tanh()).collect();
    b.add_fixed(&ch, pre as i64, 1.0, 0.0, 0.0);
    let bt = if soft { 0.05 } else { 0.07 }; let blp = if soft { 500.0 } else { 950.0 };
    b.add_fixed(&burst(sr, c.r, 0.35, bt, None, Some(blp), None, 0.707, true), pre as i64, if soft { 0.9 } else { 1.3 }, -0.1, 0.4);
    b.add_fixed(&burst(sr, c.r, 0.35, bt, None, Some(blp), None, 0.707, true), pre as i64, if soft { 0.9 } else { 1.3 }, 0.1, -0.4);
    let f1 = jj(c, 170.0, 0.06) * p; let f2 = jj(c, 96.0, 0.06) * p;
    b.add_fixed(&modal(sr, n, &[ Mode { f: f1, tau: 0.09, a: 1.0, att: 0.001, ..Default::default() }, Mode { f: f2, tau: 0.15, a: 0.8, att: 0.001, ..Default::default() } ]), pre as i64, if soft { 0.25 } else { 0.4 }, 0.0, 0.0);
    if !soft { b.add_fixed(&burst(sr, c.r, 0.004, 0.0007, Some(1500.0), None, None, 0.707, false), pre as i64, 0.35, 0.0, 0.0); }
    if v == "bloom" {
        for side in 0..2 {
            let mut s = pink(c.r, pre);
            sweep(&mut s, sr, &|t: f64| 400.0 * 8f64.powf(t / 0.28), &|_| 1.0, "lp");
            shape(&mut s, sr, &|t: f64| (t / 0.28).powi(3));
            b.add_fixed(&s, 0, 0.8, if side == 1 { 0.4 } else { -0.4 }, 0.0);
        }
        let third = if c.key.unwrap().1 { 3 } else { 4 };
        let notes = [(key_hz(c, 5, 0), -0.6), (key_hz(c, 5, third), 0.6), (key_hz(c, 5, 7), -0.3), (key_hz(c, 6, 2), 0.3), (key_hz(c, 6, 0), 0.0)];
        for (k, (f, panv)) in notes.iter().enumerate() {
            let ms: Vec<Mode> = glock(f * p, 1.5, 1.0, 0.02 + k as f64 * 0.012).into_iter().map(|m| Mode { att: 0.03, ..m }).collect();
            b.add_fixed(&modal(sr, n, &ms), pre as i64, 0.09, *panv, 0.0);
        }
    }
    punch(&mut b, if soft { 0.25 } else { 0.2 });
    space(&mut b, c.r, if soft { 1.2 } else { 2.4 }, if soft { 0.2 } else { 0.34 }, 0.35, 0.02, 120.0, 3500.0);
    Made { bus: b, hit: pre, fade_start_db: None }
}

// ------------------------------------------------------------------------------ the kit's table
pub const KINDS: &[&str] = &["tick", "press", "pop", "ink", "scratch", "paper", "whoosh", "swish", "riser", "impact", "chime", "bubble", "brick", "thread", "tap",
    "click", "pop-in", "whoosh-short", "whoosh-long", "dark-riser", "cut-hit", "sub-drop", "typing", "notification", "toggle-on", "toggle-off"];
pub fn variants(kind: &str) -> &'static [&'static str] {
    match kind {
        "tick" => &["key", "soft", "ui", "space"],
        "press" => &["thock", "soft", "confirm"],
        "pop" => &["pop", "cork", "tiny"],
        "ink" => &["plip", "double", "bloom"],
        "scratch" => &["nib", "pencil", "marker"],
        "paper" => &["slide", "flip", "rustle"],
        "whoosh" => &["soft", "air", "fast", "deep"],
        "swish" => &["in", "out", "soft"],
        "riser" => &["soft", "air", "tonal"],
        "impact" => &["boom", "soft", "bloom"],
        "chime" => &["sparkle", "bell", "glint"],
        "bubble" => &["bubbles", "splash", "gloop"],
        "brick" => &["clack", "snap", "tumble"],
        "thread" => &["pull", "pierce", "stitch"],
        "tap" => &["tick", "tickHi", "tock", "thump", "impact"],
        "typing" => &["default", "mech", "laptop", "soft", "real", "old", "new"],
        "notification" => &["default", "bar", "glass", "drop", "old", "new"],
        _ => &["default", "old", "new"],
    }
}
pub fn kind_level(kind: &str) -> f64 {
    match kind { "tick" => -20.5, "press" => -13.0, "pop" => -16.0, "ink" => -15.0, "scratch" => -18.5, "paper" => -18.0,
        "whoosh" => -16.0, "swish" => -17.0, "riser" => -15.0, "impact" => -9.0, "chime" => -17.0, "bubble" => -16.5,
        "brick" => -15.0, "thread" => -17.5, "tap" => -19.0, _ => -16.0 }
}
pub fn kind_duck(kind: &str) -> f64 {
    match kind { "press" => 2.0, "pop" => 1.0, "ink" => 2.0, "scratch" => 1.5, "paper" => 1.5, "whoosh" => 2.0, "swish" => 1.0,
        "riser" => 2.0, "impact" => 6.0, "chime" => 1.5, "bubble" => 1.5, "brick" => 1.5, "thread" => 1.5, _ => 0.0 }
}
fn variant_level(kind: &str, v: &str) -> Option<f64> {
    match format!("{kind}:{v}").as_str() { "tap:tickHi" => Some(-22.0), "tap:tock" => Some(-18.0), "tap:thump" => Some(-14.0), "tap:impact" => Some(-10.0), "typing:laptop" => Some(-19.0), _ => None }
}
pub fn sfx_duck_db(kind: &str, v: &str) -> f64 {
    match format!("{kind}:{v}").as_str() { "tap:thump" => 1.5, "tap:impact" => 6.0, _ => kind_duck(kind) }
}
pub fn sfx_needs(kind: &str, v: &str) -> (bool, bool) {
    let key = kind == "chime" || (kind == "riser" && v != "air") || (kind == "press" && v == "confirm") || (kind == "impact" && v == "bloom");
    let bpm = kind == "riser";
    (key, bpm)
}
pub struct SfxSound { pub l: Vec<f32>, pub r: Vec<f32>, pub kind: String, pub variant: String, pub seed: u32, pub hit: usize, pub window: (usize, usize), pub lufs: f64, pub raw_invalid: bool, pub fade_start_db: Option<f64> }

fn render_once(kind: &str, o: &Opts, sr: usize) -> Result<SfxSound, String> {
    let vs = variants(kind);
    let variant = o.variant.clone().unwrap_or_else(|| vs[0].to_string());
    let seed = if o.seed == 0 { 1 } else { o.seed };
    let mut r = Rng::new(seed ^ 0x5f3759df);
    let (need_key, need_bpm) = sfx_needs(kind, &variant);
    if need_key && o.key.is_none() { return Err(format!("sfx: {kind}:{variant} is tuned and needs a key (opts.key, or in a plan: plan.key or plan.score = the film's piece); there is no default key")); }
    if need_bpm && o.bpm.is_none() { return Err(format!("sfx: {kind}:{variant} is tempo-synced and needs a bpm (opts.bpm, or in a plan: plan.bpm or plan.score); there is no default tempo")); }
    let wobble = if need_key { 1.0 } else { 1.0 + (r.next() * 2.0 - 1.0) * 0.03 };
    let p = 2f64.powf(o.pitch / 12.0) * wobble;
    let key = match &o.key { Some(k) => Some(parse_key(k)?), None => None };
    let bpm = o.bpm.unwrap_or(f64::NAN);
    let mut c = Cx { sr, r: &mut r, p, dir: if o.dir == 0.0 { 1.0 } else { o.dir }, key, bpm, len: o.length_s, beats: o.beats };
    let added = ["click", "pop-in", "whoosh-short", "whoosh-long", "dark-riser", "cut-hit", "sub-drop", "typing", "notification", "toggle-on", "toggle-off"];
    let physical = added.contains(&kind) || ((o.legacy == Some(false) || (o.legacy != Some(true) && o.sfx_version == Some(2) && kind == "impact")) && ["pop", "whoosh", "riser", "impact"].contains(&kind));
    let made = if physical {
        if kind == "typing" && variant == "real" { typing_real(seed, o.length_s.unwrap_or(1.3), sr) }
        else if kind == "typing" && ["mech", "laptop", "soft"].contains(&variant.as_str()) { typing_models(&variant, seed, o.length_s.unwrap_or(1.3), sr) }
        else if kind == "notification" && ["bar", "glass", "drop"].contains(&variant.as_str()) {
            let root = match c.key { Some(_) => key_hz(&c, 5, 0), None => 659.255 } * 2f64.powf(o.pitch / 12.0);
            notification_models(&variant, seed, root, sr)
        } else {
            let kh = if c.key.is_some() { Some(key_hz(&c, 1, 0)) } else { None };
            make_physics(kind, seed, o.length_s, o.pitch, kh, o.dir, sr)
        }
    } else {
        match kind {
            "tap" => make_tap(&mut c, &variant),
            "tick" => make_tick(&mut c, &variant),
            "press" => make_press(&mut c, &variant),
            "pop" => make_pop(&mut c, &variant),
            "ink" => make_ink(&mut c, &variant),
            "scratch" => make_scratch(&mut c, &variant),
            "paper" => make_paper(&mut c, &variant),
            "chime" => make_chime(&mut c, &variant),
            "bubble" => make_bubble(&mut c, &variant),
            "brick" => make_brick(&mut c, &variant),
            "thread" => make_thread(&mut c, &variant),
            "whoosh" => make_whoosh(&mut c, &variant),
            "swish" => make_swish(&mut c, &variant),
            "riser" => make_riser(&mut c, &variant),
            "impact" => make_impact(&mut c, &variant),
            other => return Err(format!("mix: the kit's kind \"{other}\" is not ported (all 26 kinds are; this is a gap in src/mix.rs, not a film's mistake")),
        }
    };
    let mut made = made;
    let raw_invalid = made.bus.l.iter().chain(made.bus.r.iter()).any(|v| !v.is_finite());
    let (mut l, mut rr) = finish(&made.bus, made.hit);
    if (kind == "typing" && ["mech", "laptop", "soft", "real"].contains(&variant.as_str())) || (kind == "notification" && ["bar", "glass", "drop"].contains(&variant.as_str())) {
        let size = secs(sr, if kind == "typing" { o.length_s.unwrap_or(1.3) } else { 0.7 });
        let mut ln = vec![0f32; size]; let mut rn = vec![0f32; size];
        for i in 0..size.min(l.len()) { ln[i] = l[i]; rn[i] = rr[i]; }
        l = ln; rr = rn;
    }
    if physical && (kind == "whoosh" || kind == "whoosh-short" || kind == "whoosh-long") {
        let w = (sr as f64 * 0.005).round() as usize; let mut sum = 0.0f64; let mut best = 0.0f64; let mut pos = made.hit as i64;
        for i in 0..l.len() {
            sum += (l[i] as f64).powi(2) + (rr[i] as f64).powi(2);
            if i >= w { sum -= (l[i - w] as f64).powi(2) + (rr[i - w] as f64).powi(2); }
            if sum > best { best = sum; pos = i as i64 - (w / 2) as i64; }
        }
        made.hit = pos.max(0) as usize;
    }
    let kl = k_weight(&l, sr); let kr = k_weight(&rr, sr);
    let window = speaking_window(&kl, &kr, sr);
    let now = win_lufs(&kl, &kr, window.0, window.1);
    let mut g = variant_level(kind, &variant).unwrap_or_else(|| kind_level(kind)) + (r.next() * 2.0 - 1.0) + o.gain_db - now;
    let mut peak = 0.0f64; for i in 0..l.len() { peak = peak.max((l[i] as f64).abs()).max((rr[i] as f64).abs()); }
    g = g.min(-1.0 - 20.0 * peak.max(1e-9).log10());
    let gg = db(g); for i in 0..l.len() { l[i] = (l[i] as f64 * gg) as f32; rr[i] = (rr[i] as f64 * gg) as f32; }
    let hit = made.hit.min(l.len().saturating_sub(1));
    Ok(SfxSound { l, r: rr, kind: kind.to_string(), variant, seed, hit, window, lufs: now + g, raw_invalid, fade_start_db: made.fade_start_db })
}
/// Render one sound. Pure in (kind, opts, sr). The level is calibrated over the speaking window.
pub fn render_sfx(kind: &str, o: &Opts, sr: usize) -> Result<SfxSound, String> {
    if !KINDS.contains(&kind) { return Err(format!("sfx: unknown kind \"{kind}\" (kinds: {})", KINDS.join(", "))); }
    if let Some(v) = &o.variant {
        if (v == "old" || v == "new") && ["pop", "whoosh", "riser", "impact"].contains(&kind) {
            let mut o2 = o.clone(); o2.variant = None; o2.legacy = Some(v == "old");
            let mut s = render_sfx(kind, &o2, sr)?; s.variant = v.clone(); return Ok(s);
        }
        if !variants(kind).contains(&v.as_str()) { return Err(format!("sfx: {kind} has no variant \"{v}\" (variants: {})", variants(kind).join(", "))); }
    }
    let added = ["click", "pop-in", "whoosh-short", "whoosh-long", "dark-riser", "cut-hit", "sub-drop", "typing", "notification", "toggle-on", "toggle-off"];
    let old: &[(&str, &str, &str)] = &[("click", "tick", "ui"), ("pop-in", "pop", "cork"), ("whoosh-short", "whoosh", "fast"), ("whoosh-long", "whoosh", "soft"),
        ("dark-riser", "riser", "soft"), ("cut-hit", "tap", "impact"), ("sub-drop", "impact", "soft"), ("typing", "tick", "key"), ("notification", "chime", "bell"),
        ("toggle-on", "press", "soft"), ("toggle-off", "press", "soft")];
    let default_physical = ["whoosh-short", "whoosh-long", "toggle-on", "toggle-off"];
    let vnone = o.variant.is_none() || o.variant.as_deref() == Some("default");
    if added.contains(&kind) && (o.variant.as_deref() == Some("old") || (vnone && (o.legacy == Some(true) || (o.legacy != Some(false) && (o.sfx_version.is_none() || !default_physical.contains(&kind)) && kind != "typing" && kind != "notification")))) {
        let (_, k, v) = old.iter().find(|(a, _, _)| *a == kind).unwrap();
        let mut o2 = o.clone(); o2.variant = Some(v.to_string()); o2.legacy = Some(true);
        return render_sfx(k, &o2, sr);
    }
    let mut o = o.clone();
    if o.sfx_version == Some(2) && o.legacy.is_none() && vnone && kind == "notification" { o.variant = Some("drop".into()); }
    if o.sfx_version == Some(2) && o.legacy.is_none() && vnone && kind == "typing" { o.variant = Some("real".into()); }
    let physical = added.contains(&kind) || ((o.legacy == Some(false) || (o.legacy != Some(true) && o.sfx_version == Some(2) && kind == "impact")) && ["pop", "whoosh", "riser", "impact"].contains(&kind));
    if !physical { return render_once(kind, &o, sr); }
    let mut failures = Vec::new();
    for attempt in 0..4u32 {
        let s = render_once(kind, &Opts { seed: (o.seed.wrapping_add(1000 * attempt)), ..o.clone() }, sr)?;
        let whip = kind == "whoosh-short" || (kind == "whoosh" && o.variant.as_deref() == Some("fast"));
        let mut a = audit_sfx(&[&s.l, &s.r], sr, whip);
        if s.raw_invalid { a.failures.push("non-finite model samples".into()); }
        if !["riser", "dark-riser"].contains(&kind) { if let Some(f) = s.fade_start_db { if f > -12.0 { a.failures.push("truncated before gate".into()); } } }
        a.ok = a.failures.is_empty();
        if a.ok { return Ok(s); }
        failures = a.failures;
    }
    Err(format!("sfx: failed audit after 4 takes: {}", failures.join(", ")))
}

// ---------------------------------------------------------------------------------------- meters
pub struct Loudness { pub integrated: f64, pub lra: f64, pub short_max: f64, pub momentary_max: f64 }
pub fn loudness(chans: &[&[f32]], sr: usize) -> Loudness {
    let k: Vec<Vec<f64>> = chans.iter().map(|c| k_weight(c, sr)).collect();
    let n = chans[0].len();
    let ms = |a: usize, len: usize| -> f64 { let mut s = 0.0; for c in k.iter() { let mut e = 0.0; for i in a..(a + len).min(n) { e += c[i] * c[i]; } s += e / len as f64; } s };
    let lufs = |z: f64| -0.691 + 10.0 * z.max(1e-20).log10();
    let bl = (0.4 * sr as f64).round() as usize; let hop = (0.1 * sr as f64).round() as usize;
    let mut blocks = Vec::new(); let mut a = 0; while a + bl <= n { blocks.push(ms(a, bl)); a += hop; }
    let abs: Vec<f64> = blocks.iter().cloned().filter(|z| lufs(*z) > -70.0).collect();
    let rel = lufs(abs.iter().sum::<f64>() / abs.len().max(1) as f64) - 10.0;
    let gated: Vec<f64> = abs.iter().cloned().filter(|z| lufs(*z) > rel).collect();
    let integrated = lufs(gated.iter().sum::<f64>() / gated.len().max(1) as f64);
    let sl = (3.0 * sr as f64).round() as usize; let mut st = Vec::new(); let mut a = 0; while a + sl <= n { st.push(ms(a, sl)); a += hop; }
    let st_abs: Vec<f64> = st.iter().cloned().filter(|z| lufs(*z) > -70.0).collect();
    let st_rel = lufs(st_abs.iter().sum::<f64>() / st_abs.len().max(1) as f64) - 20.0;
    let mut st_g: Vec<f64> = st_abs.iter().map(|z| lufs(*z)).filter(|l| *l > st_rel).collect();
    st_g.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let pct = |p: f64| if st_g.is_empty() { f64::NAN } else { st_g[((p / 100.0) * (st_g.len() - 1) as f64).round() as usize] };
    let short_max = st.iter().map(|z| lufs(*z)).fold(f64::NEG_INFINITY, f64::max);
    let momentary_max = blocks.iter().map(|z| lufs(*z)).fold(f64::NEG_INFINITY, f64::max);
    Loudness { integrated, lra: pct(95.0) - pct(10.0), short_max, momentary_max }
}
/// 4x oversampled (windowed-sinc polyphase) true peak, dBTP.
pub fn true_peak(chans: &[&[f32]]) -> (f64, f64) {
    const O: usize = 4; const T: usize = 16;
    let mut h: Vec<[f64; T]> = Vec::new();
    for ph in 0..O { let mut row = [0.0f64; T]; for t in 0..T { let x = t as f64 - T as f64 / 2.0 + 1.0 - ph as f64 / O as f64; let w = 0.5 + 0.5 * (PI * x / (T as f64 / 2.0)).cos(); row[t] = if x == 0.0 { 1.0 } else { (PI * x).sin() / (PI * x) * w }; } h.push(row); }
    let mut peak = 0.0f64; let mut sample = 0.0f64;
    for c in chans {
        for i in 0..c.len() {
            let a = (c[i] as f64).abs(); if a > sample { sample = a; }
            if a < peak * 0.5 { continue; }
            for ph in 1..O {
                let mut s = 0.0; for t in 0..T { let j = i as i64 + t as i64 - T as i64 / 2 + 1; if j >= 0 && (j as usize) < c.len() { s += c[j as usize] as f64 * h[ph][t]; } }
                let v = s.abs(); if v > peak { peak = v; }
            }
            if a > peak { peak = a; }
        }
    }
    (20.0 * peak.max(1e-12).log10(), 20.0 * sample.max(1e-12).log10())
}
/// Inter-sample peak per sample (4x windowed sinc), skipped where the sample itself is far below `floor`.
fn isp_peak(c: &[f32], out: &mut [f32], floor: f64) {
    const O: usize = 4; const T: usize = 16;
    let mut h: Vec<[f64; T]> = Vec::new();
    for ph in 1..O { let mut row = [0.0f64; T]; for t in 0..T { let x = t as f64 - T as f64 / 2.0 + 1.0 - ph as f64 / O as f64; let w = 0.5 + 0.5 * (PI * x / (T as f64 / 2.0)).cos(); row[t] = if x == 0.0 { 1.0 } else { (PI * x).sin() / (PI * x) * w }; } h.push(row); }
    let n = c.len();
    for i in 0..n {
        let mut p = (c[i] as f64).abs();
        if p > floor || (i + 1 < n && (c[i + 1] as f64).abs() > floor) {
            for row in h.iter() {
                let mut s = 0.0; for t in 0..T { let j = i as i64 + t as i64 - 7; if j >= 0 && (j as usize) < n { s += c[j as usize] as f64 * row[t]; } }
                let v = s.abs(); if v > p { p = v; }
            }
        }
        if p > out[i] as f64 { out[i] = p as f32; }
    }
}
/// Smooth true-peak limiter: 4x detection, look-ahead hold, instant-attack release, box-filter ramp.
pub fn smooth_limiter(l: &mut [f32], r: &mut [f32], sr: usize, ceil: f64, look_ms: f64, release_ms: f64) -> f64 {
    let n = l.len(); let d = (((look_ms / 1000.0) * sr as f64).round() as usize).max(2);
    let mut pk = vec![0f32; n];
    isp_peak(l, &mut pk, ceil * 0.5); isp_peak(r, &mut pk, ceil * 0.5);
    let mut need = vec![0f32; n]; for i in 0..n { need[i] = if (pk[i] as f64) > ceil { (ceil / pk[i] as f64) as f32 } else { 1.0 }; }
    let mut m = vec![0f32; n]; let mut dq = vec![0i64; n]; let (mut hh, mut tt) = (0usize, 0usize);
    for j in 0..n {
        while tt > hh && need[dq[tt - 1] as usize] >= need[j] { tt -= 1; }
        dq[tt] = j as i64; tt += 1;
        while dq[hh] < j as i64 - d as i64 { hh += 1; }
        m[j] = need[dq[hh] as usize];
    }
    let rc = 1.0 - (-1.0 / ((release_ms / 1000.0) * sr as f64)).exp(); let mut rr = 1.0f32;
    for j in 0..n { rr = (m[j] as f64).min(rr as f64 + (1.0 - rr as f64) * rc) as f32; m[j] = rr; }
    let at = |j: i64| -> f64 { if j >= 0 && (j as usize) < n { m[j as usize] as f64 } else { 1.0 } };
    let mut acc = 0.0f64; for j in 1..=d as i64 { acc += at(j); }
    let mut max_gr = 0.0f64;
    for i in 0..n {
        let g = acc / d as f64;
        l[i] = (l[i] as f64 * g) as f32; r[i] = (r[i] as f64 * g) as f32;
        if g < 1.0 { max_gr = max_gr.max(-lin2db(g)); }
        acc += at(i as i64 + 1 + d as i64) - at(i as i64 + 1);
    }
    max_gr
}
/// The old peak-only ceiling (render.ts limiter), used when master is "none".
pub fn limiter(l: &mut [f32], r: &mut [f32], sr: usize, ceil: f64) {
    let n = l.len(); let la = (0.0015 * sr as f64).round() as usize; let rel = (-1.0 / (0.12 * sr as f64)).exp();
    let mut need = vec![1.0f64; n];
    for i in 0..n { let a = (l[i] as f64).abs().max((r[i] as f64).abs()) * 1.12; need[i] = if a > ceil { ceil / a } else { 1.0 }; }
    let mut g = vec![1.0f64; n];
    for i in (0..n).rev() { let mut m = 1.0f64; for j in i..(i + la).min(n) { m = m.min(need[j]); } g[i] = m; }
    let mut cur = 1.0f64;
    for i in 0..n { cur = if g[i] < cur { g[i] } else { 1.0 - (1.0 - cur) * rel }; if cur > g[i] { cur = g[i]; } l[i] = (l[i] as f64 * cur) as f32; r[i] = (r[i] as f64 * cur) as f32; }
}

// ------------------------------------------------------------------------------------ delivery
pub struct Delivered { pub target_lufs: f64, pub gain_db: f64, pub limit_db: f64, pub lufs: f64, pub dbtp: f64, pub short_lu: f64 }
pub fn target_of(mode: &str) -> f64 { if mode == "dense" { -14.0 } else if mode == "none" { 0.0 } else { -16.0 } }
pub fn deliver(l: &mut [f32], r: &mut [f32], sr: usize, mode: &str, ceiling_db: f64, max_limit_db: Option<f64>) -> Delivered {
    let n = l.len(); let ceil = ceiling_db; let max_lim = max_limit_db.unwrap_or(if mode == "dense" { 6.0 } else { 4.0 }); let target = target_of(mode);
    let before = if n as f64 >= sr as f64 * 0.4 { loudness(&[&l[..], &r[..]], sr).integrated } else { f64::NEG_INFINITY };
    if mode == "none" || !before.is_finite() { let (dbtp, _) = true_peak(&[&l[..], &r[..]]); return Delivered { target_lufs: target, gain_db: 0.0, limit_db: 0.0, lufs: before, dbtp, short_lu: 0.0 }; }
    let src = (l.to_vec(), r.to_vec());
    let mut gain_db = target - before; let mut limit_db = 0.0;
    for _ in 0..4 {
        l.copy_from_slice(&src.0); r.copy_from_slice(&src.1);
        if gain_db != 0.0 { let g = db(gain_db); for i in 0..n { l[i] = (l[i] as f64 * g) as f32; r[i] = (r[i] as f64 * g) as f32; } }
        limit_db = smooth_limiter(l, r, sr, db(ceil - 0.15), 5.0, 90.0);
        let lu = loudness(&[&l[..], &r[..]], sr).integrated; let room = target - lu;
        if limit_db > max_lim + 0.05 { gain_db -= limit_db - max_lim; }
        else if room > 0.1 && limit_db < max_lim - 0.1 { gain_db += room.min(max_lim - limit_db); }
        else { break; }
    }
    let (tp, _) = true_peak(&[&l[..], &r[..]]);
    if tp > ceil { gain_db -= tp - ceil + 0.02; let g = db(-(tp - ceil + 0.02)); for i in 0..n { l[i] = (l[i] as f64 * g) as f32; r[i] = (r[i] as f64 * g) as f32; } }
    let lufs = loudness(&[&l[..], &r[..]], sr).integrated; let (dbtp, _) = true_peak(&[&l[..], &r[..]]);
    Delivered { target_lufs: target, gain_db, limit_db, lufs, dbtp, short_lu: (target - lufs).max(0.0) }
}
/// Room tone: seeded pink noise, band-limited 80 Hz..5 kHz and nearly mono, faded in 20 ms and out 0.4 s.
struct XorShift { x: u32 }
impl XorShift { fn next(&mut self) -> f64 { self.x ^= self.x << 13; self.x ^= self.x >> 17; self.x ^= self.x << 5; (self.x as f64) / 4294967296.0 * 2.0 - 1.0 } }
struct Pink { b0: f64, b1: f64, b2: f64 }
impl Pink { fn next(&mut self, w: f64) -> f64 { self.b0 = 0.99765 * self.b0 + w * 0.099046; self.b1 = 0.963 * self.b1 + w * 0.2965164; self.b2 = 0.57 * self.b2 + w * 1.0526913; (self.b0 + self.b1 + self.b2 + w * 0.1848) * 0.2 } }
pub fn room_tone(n: usize, sr: usize, seed: u32) -> (Vec<f64>, Vec<f64>) {
    let mut src = XorShift { x: seed.wrapping_mul(2654435761) };
    let mut shared = Pink { b0: 0.0, b1: 0.0, b2: 0.0 };
    let mut side_l = Pink { b0: 0.0, b1: 0.0, b2: 0.0 };
    let mut side_r = Pink { b0: 0.0, b1: 0.0, b2: 0.0 };
    let mut l = buf(n); let mut r = buf(n);
    let hp = 1.0 - (-TAU * 80.0 / sr as f64).exp(); let lp = 1.0 - (-TAU * 5000.0 / sr as f64).exp();
    let mut st = [0.0f64; 4];
    let fin = (0.02 * sr as f64).round() as usize; let fout = (0.4 * sr as f64).round() as usize;
    for i in 0..n {
        let c = shared.next(src.next()); let ll = c + 0.35 * side_l.next(src.next()); let rr = c + 0.35 * side_r.next(src.next());
        st[0] += (ll - st[0]) * lp; st[1] += (rr - st[1]) * lp; st[2] += (st[0] - st[2]) * hp; st[3] += (st[1] - st[3]) * hp;
        let g = 1.0f64.min(i as f64 / fin as f64).min((n - 1 - i) as f64 / fout as f64);
        l[i] = (st[0] - st[2]) * g; r[i] = (st[1] - st[3]) * g;
    }
    (l, r)
}
/// Lay room tone under an effects-only mix, `bed_db` under the effects' own loudness.
pub fn lay_bed(l: &mut [f32], r: &mut [f32], fxl: &[f32], fxr: &[f32], sr: usize, seed: u32, bed_db: f64) {
    let n = l.len(); if n < (sr as f64 * 0.4) as usize { return; }
    let fx_lu = loudness(&[fxl, fxr], sr).integrated; if !fx_lu.is_finite() { return; }
    let (bl, br) = room_tone(n, sr, seed);
    let blf: Vec<f32> = bl.iter().map(|v| *v as f32).collect(); let brf: Vec<f32> = br.iter().map(|v| *v as f32).collect();
    let b_lu = loudness(&[&blf, &brf], sr).integrated; let g = db(fx_lu - bed_db - b_lu);
    for i in 0..n { l[i] = (l[i] as f64 + bl[i] * g) as f32; r[i] = (r[i] as f64 + br[i] * g) as f32; }
}

// ------------------------------------------------------------------------------------ the track
pub fn mono_of(l: &[f32], r: &[f32]) -> Vec<f32> { let mut m = vec![0f32; l.len()]; for i in 0..l.len() { m[i] = (0.5 * (l[i] as f64 + r[i] as f64)) as f32; } m }
pub const PITCHED: f64 = 0.5;
pub struct Salience { pub salience: f64, pub hz: f64, pub ring_ms: f64, pub raw: f64 }
/// How much a short sound carries a note, 0..1: the autocorrelation's highest peak between 90 Hz and
/// 2 kHz, scaled by how long the sound rings within 20 dB of its peak, against 60 ms.
pub fn pitch_salience(x: &[f32], sr: usize) -> Salience {
    let mut pk = 0.0f64; let mut at = 0usize;
    for i in 0..x.len() { let v = (x[i] as f64).abs(); if v > pk { pk = v; at = i; } }
    if pk < 1e-6 { return Salience { salience: 0.0, hz: f64::NAN, ring_ms: 0.0, raw: 0.0 }; }
    let w = ((sr as f64 * 0.002).round() as usize).max(1); let floor = pk * 0.1; let mut end = at;
    let mut i = at;
    while i < x.len() { let mut m = 0.0f64; for j in i..(i + w).min(x.len()) { m = m.max((x[j] as f64).abs()); } if m >= floor { end = i + w; } else { break; } i += w; }
    let ring_ms = ((end - at) as f64 / sr as f64) * 1000.0;
    let a = at.saturating_sub((sr as f64 * 0.002).round() as usize);
    let b = x.len().min(end.max(a + (sr as f64 * 0.01).round() as usize)).min(a + (sr as f64 * 0.12).round() as usize);
    let n = b - a;
    let lag_min = ((sr as f64 / 2000.0).floor() as usize).max(1); let lag_max = (n.saturating_sub(1)).min((sr as f64 / 90.0).ceil() as usize);
    let mut r0 = 0.0; for i in a..b { r0 += (x[i] as f64) * (x[i] as f64); }
    if r0 <= 0.0 || lag_max <= lag_min { return Salience { salience: 0.0, hz: f64::NAN, ring_ms, raw: 0.0 }; }
    let corr = |lag: usize| -> f64 { let mut s = 0.0; let mut i = a; while i + lag < b { s += (x[i] as f64) * (x[i + lag] as f64); i += 1; } s / r0 };
    let mut lag = 1; while lag < lag_max && corr(lag) > 0.0 { lag += 1; }
    let mut raw = 0.0; let mut best = f64::NAN;
    for l in lag.max(lag_min)..=lag_max { let v = corr(l); if v > raw { raw = v; best = l as f64; } }
    let salience = raw * (ring_ms / 60.0).min(1.0);
    Salience { salience, hz: if best.is_finite() { sr as f64 / best } else { f64::NAN }, ring_ms, raw }
}
/// When the music in a mix stops being audible (s), on 50 ms blocks against its own body level.
pub fn last_sound_of(l: &[f32], r: &[f32], sr: usize) -> f64 {
    let blk = (sr as f64 * 0.05).round() as usize; let x = mono_of(l, r);
    let n = x.len() / blk; let mut lv = vec![0.0f64; n];
    for b in 0..n { let mut s = 0.0; for i in b * blk..(b + 1) * blk { s += (x[i] as f64) * (x[i] as f64); } lv[b] = 10.0 * (s / blk as f64).max(1e-20).log10(); }
    let mut body: Vec<f64> = lv.iter().cloned().filter(|v| *v > -70.0).collect();
    if body.is_empty() { return 0.0; }
    body.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let med = body[body.len() >> 1];
    let mut last = lv.len() as i64 - 1;
    while last >= 0 && lv[last as usize] < med - 40.0 { last -= 1; }
    ((last + 1) as f64 * blk as f64) / sr as f64
}

// ------------------------------------------------------------------------------------ mix over track
#[derive(Clone, Default)]
pub struct TrackCue {
    pub kind: String, pub variant: Option<String>, pub frame: i64, pub label: Option<String>,
    pub gain_db: f64, pub pan: f64, pub duck_db: Option<f64>, pub snap: Option<String>, pub pitched: Option<String>,
    pub min_db: Option<f64>, pub length_s: Option<f64>, pub beats: Option<f64>,
}
pub struct TrackPlan {
    pub fps: f64, pub frames: f64, pub cues: Vec<TrackCue>, pub seed: u32,
    pub bpm: Option<f64>, pub beat_zero: f64, pub beats_per_bar: f64, pub snap: Option<String>,
    pub min_db: f64, pub ceiling_db: f64, pub master: String, pub bed: Option<f64>,
    pub duck_attack: f64, pub duck_release: f64, pub duck_max: f64,
}
impl Default for TrackPlan {
    fn default() -> Self {
        TrackPlan { fps: 0.0, frames: 0.0, cues: Vec::new(), seed: 0, bpm: None, beat_zero: 0.0, beats_per_bar: 4.0, snap: None,
            min_db: -6.0, ceiling_db: -1.0, master: "dense".into(), bed: None, duck_attack: 0.04, duck_release: 0.28, duck_max: 9.0 }
    }
}
/// "tap:thump -9 pan=0.3" -> a cue (gain optional, in dB on top of the kind's level).
pub fn parse_sound_spec(spec: &str) -> Result<TrackCue, String> {
    let parts: Vec<&str> = spec.trim().split_whitespace().collect();
    let head: Vec<&str> = parts[0].split(':').collect();
    let kind = head[0];
    if !KINDS.contains(&kind) { return Err(format!("sound \"{spec}\": unknown kind \"{kind}\" (kinds: {})", KINDS.join(", "))); }
    let variant = head.get(1).map(|s| s.to_string());
    if let Some(v) = &variant { if !variants(kind).contains(&v.as_str()) { return Err(format!("sound \"{spec}\": {kind} has no variant \"{v}\" (variants: {})", variants(kind).join(", "))); } }
    let mut c = TrackCue { kind: kind.to_string(), variant, ..Default::default() };
    for p in &parts[1..] {
        if let Some(eq) = p.find('=') {
            let (k, v) = (&p[..eq], &p[eq + 1..]);
            match k {
                "pan" => c.pan = v.parse::<f64>().map_err(|_| format!("sound \"{spec}\": cannot read \"{p}\""))?,
                "duck" => c.duck_db = Some(v.parse::<f64>().map_err(|_| format!("sound \"{spec}\": cannot read \"{p}\""))?),
                "snap" => c.snap = Some(v.to_string()),
                _ => return Err(format!("sound \"{spec}\": cannot read \"{p}\" (write e.g. \"tap:thump -9 pan=0.3\")")),
            }
            continue;
        }
        if let Ok(g) = p.parse::<f64>() { c.gain_db = g; continue; }
        return Err(format!("sound \"{spec}\": cannot read \"{p}\" (write e.g. \"tap:thump -9 pan=0.3\")"));
    }
    if !(-1.0..=1.0).contains(&c.pan) { return Err(format!("sound \"{spec}\": pan must be -1..1")); }
    Ok(c)
}
/// Refuse tuned kinds under a track the engine does not control, unless the cue says why.
pub fn check_track_cues(plan: &TrackPlan) -> Result<(), String> {
    for (i, c) in plan.cues.iter().enumerate() {
        let v = c.variant.clone().unwrap_or_else(|| variants(&c.kind)[0].to_string());
        let (needs_key, _) = sfx_needs(&c.kind, &v);
        if needs_key && c.pitched.as_ref().map(|p| p.trim().is_empty()).unwrap_or(true) {
            return Err(format!("track mix: cue #{i} {}:{v}{} is tuned to a key, and the music here is a track the engine did not write: under someone else's music, effects are transients, never notes. Use tap:{} (or another tap variant), or set pitched: \"<why this note belongs>\"",
                c.kind, c.label.as_ref().map(|l| format!(" \"{l}\"")).unwrap_or_default(), if c.kind == "impact" { "impact" } else { "tock" }));
        }
    }
    Ok(())
}
pub struct PlacedCue { pub i: usize, pub kind: String, pub variant: String, pub label: String, pub sound: SfxSound, pub hit_s: f64, pub start: i64, pub window: (i64, i64), pub duck_db: Option<f64>, pub min_db: Option<f64>, pub pan: f64, pub gain_db: f64 }
pub struct Aud { pub i: usize, pub kind: String, pub variant: String, pub label: String, pub at_s: f64, pub cue_lufs: f64, pub music_lufs: f64, pub margin_db: f64, pub min_db: f64, pub ok: bool }
fn place_sfx(plan: &TrackPlan, sr: usize) -> Result<Vec<PlacedCue>, String> {
    let film_s = plan.frames / plan.fps;
    let mut seen: Vec<(String, u32)> = Vec::new();
    let mut out = Vec::new();
    for (i, cue) in plan.cues.iter().enumerate() {
        if cue.frame < 0 || cue.frame as f64 >= plan.frames {
            return Err(format!("sfx plan: cue #{i} ({}{}{} @ frame {}): frame must be 0..{}",
                cue.kind, cue.variant.as_ref().map(|v| format!(":{v}")).unwrap_or_default(),
                cue.label.as_ref().map(|l| format!(" \"{l}\"")).unwrap_or_default(), cue.frame, plan.frames as i64 - 1));
        }
        let k = format!("{}@{}", cue.kind, cue.frame);
        let occ = match seen.iter().position(|(a, _)| *a == k) { Some(idx) => { seen[idx].1 += 1; seen[idx].1 - 1 } None => { seen.push((k, 1)); 0 } };
        let seed = mix_seed(plan.seed, str_seed(&cue.kind) ^ ((cue.frame * 1000) as i32 as u32) ^ (occ.wrapping_mul(7919)));
        let t0 = cue.frame as f64 / plan.fps;
        let snap = cue.snap.clone().or_else(|| plan.snap.clone()).unwrap_or_else(|| "none".into());
        let mut hit_s = t0;
        if snap != "none" {
            let bpm = match plan.bpm { Some(b) => b, None => return Err("mix: a cue snaps to the beat grid and no tempo is given. A .film cannot state a tempo: put \"bpm\" (with \"beatZeroS\" and \"beatsPerBar\") in the cue sheet, or pass --bpm. There is no default, because a wrong tempo puts every cue in the wrong place.".into()) };
            let beat = 60.0 / bpm;
            let g = if snap == "bar" { beat * plan.beats_per_bar } else { beat * if snap == "beat" { 1.0 } else if snap == "8th" { 0.5 } else { 0.25 } };
            let z = plan.beat_zero;
            hit_s = z + ((t0 - z) / g).round() * g;
            if hit_s >= film_s { hit_s -= g; }
            if hit_s < 0.0 { hit_s += g; }
        }
        let opts = Opts { seed, variant: cue.variant.clone(), pitch: 0.0, length_s: cue.length_s, beats: cue.beats, bpm: plan.bpm, key: None, dir: 1.0, gain_db: cue.gain_db, legacy: None, sfx_version: None };
        let sound = render_sfx(&cue.kind, &opts, sr)?;
        let start = (hit_s * sr as f64).round() as i64 - sound.hit as i64;
        if start < 0 {
            let pre = sound.hit as f64 / sr as f64;
            return Err(format!("sfx plan: cue #{i} ({}{}{} @ frame {}): its {pre:.2} s pre-roll starts before frame 0; move it to frame >= {} or shorten it (lengthS/beats)",
                cue.kind, cue.variant.as_ref().map(|v| format!(":{v}")).unwrap_or_default(),
                cue.label.as_ref().map(|l| format!(" \"{l}\"")).unwrap_or_default(), cue.frame, (pre * plan.fps).ceil() as i64));
        }
        let window = (start + sound.window.0 as i64, start + sound.window.1 as i64);
        out.push(PlacedCue { i, kind: cue.kind.clone(), variant: sound.variant.clone(), label: cue.label.clone().unwrap_or_default(), sound, hit_s, start, window, duck_db: cue.duck_db, min_db: cue.min_db, pan: cue.pan, gain_db: cue.gain_db });
    }
    Ok(out)
}
fn balance(l: &mut [f32], r: &mut [f32], p: f64) {
    if p == 0.0 { return; }
    let a = ((p + 1.0) * PI) / 4.0; let gl = a.cos() * std::f64::consts::SQRT_2; let gr = a.sin() * std::f64::consts::SQRT_2;
    for i in 0..l.len() { let m = (l[i] as f64 + r[i] as f64) / 2.0; let s = (l[i] as f64 - r[i] as f64) / 2.0; l[i] = (m * gl + s) as f32; r[i] = (m * gr - s) as f32; }
}
/// The bed's gain under the cues: raised-cosine dip before each cue's window, held, released.
fn sfx_duck(placed: &[PlacedCue], n: usize, sr: usize, plan: &TrackPlan) -> Vec<f32> {
    let mut g = vec![1f32; n]; let att = secs(sr, plan.duck_attack).max(1);
    for pc in placed {
        let depth = plan.duck_max.min(pc.duck_db.unwrap_or_else(|| sfx_duck_db(&pc.kind, &pc.variant)));
        if depth <= 0.0 { continue; }
        let rel = secs(sr, if pc.kind == "impact" { 1.2 } else { plan.duck_release }).max(1);
        let lo = db(-depth); let (a, b) = pc.window;
        let from = (a - att as i64).max(0); let to = (b + rel as i64).min(n as i64);
        for i in from..to {
            let s = if i < a { 0.5 - 0.5 * (PI * (i - (a - att as i64)) as f64 / att as f64).cos() }
                    else if i < b { 1.0 }
                    else { 0.5 + 0.5 * (PI * (i - b) as f64 / rel as f64).cos() };
            let v = (1.0 - (1.0 - lo) * s) as f32;
            if v < g[i as usize] { g[i as usize] = v; }
        }
    }
    g
}
/// Audibility of each placed cue vs the (ducked) bed over the cue's speaking window (bed window >= 100 ms).
fn sfx_audibility(placed: &[PlacedCue], music: &(Vec<f32>, Vec<f32>), sr: usize, min_db_default: f64) -> Vec<Aud> {
    let kl = k_weight(&music.0, sr); let kr = k_weight(&music.1, sr); let min_win = secs(sr, 0.1);
    placed.iter().map(|pc| {
        let s = &pc.sound; let skl = k_weight(&s.l, sr); let skr = k_weight(&s.r, sr);
        let cue_lufs = win_lufs(&skl, &skr, s.window.0, s.window.1);
        let (mut a, mut b) = pc.window;
        if b - a < min_win as i64 { let c = (a + b) >> 1; a = c - (min_win as i64 >> 1); b = a + min_win as i64; }
        let a2 = a.max(0) as usize; let b2 = b.max(0) as usize;
        let music_lufs = win_lufs(&kl, &kr, a2, b2);
        let min_db = pc.min_db.unwrap_or(min_db_default);
        let silent = music_lufs < -70.0;
        let margin = if silent { 99.0 } else { cue_lufs - music_lufs };
        Aud { i: pc.i, kind: pc.kind.clone(), variant: pc.variant.clone(), label: pc.label.clone(), at_s: pc.hit_s, cue_lufs, music_lufs, margin_db: margin, min_db, ok: margin >= min_db }
    }).collect()
}
pub struct MixOut {
    pub l: Vec<f32>, pub r: Vec<f32>, pub sfx: (Vec<f32>, Vec<f32>), pub placed: Vec<PlacedCue>, pub aud: Vec<Aud>,
    pub raised: Vec<(usize, f64)>, pub pitch: Vec<(usize, String, String, f64, f64, f64, Option<String>, bool)>,
    pub music_end_s: f64, pub film_s: f64, pub ending_ok: bool, pub lufs: f64, pub dbtp: f64, pub ok: bool, pub problems: Vec<String>,
}
/// The film's effects over someone else's music, with the three rules enforced where the JavaScript does.
pub fn mix_over_track(music: Option<&(Vec<f32>, Vec<f32>)>, plan: &TrackPlan, sr: usize, max_raise: f64) -> Result<MixOut, String> {
    check_track_cues(plan)?;
    let film_s = plan.frames / plan.fps; let n = (film_s * sr as f64).round() as usize;
    let mut problems: Vec<String> = Vec::new();
    let mut placed = Vec::new(); let mut aud: Vec<Aud> = Vec::new(); let mut raised: Vec<(usize, f64)> = Vec::new();
    let mut fxl = vec![0f32; n]; let mut fxr = vec![0f32; n]; let mut ml = vec![0f32; n]; let mut mr = vec![0f32; n];
    let mut gains: Vec<f64> = plan.cues.iter().map(|c| c.gain_db).collect();
    for _pass in 0..3 {
        let p2 = TrackPlan { fps: plan.fps, frames: plan.frames, seed: plan.seed, bpm: plan.bpm, beat_zero: plan.beat_zero, beats_per_bar: plan.beats_per_bar, snap: plan.snap.clone(), min_db: plan.min_db, ceiling_db: plan.ceiling_db, master: plan.master.clone(), bed: plan.bed, duck_attack: plan.duck_attack, duck_release: plan.duck_release, duck_max: plan.duck_max,
            cues: plan.cues.iter().enumerate().map(|(i, c)| { let mut c2 = c.clone(); c2.gain_db = gains[i]; c2 }).collect() };
        placed = place_sfx(&p2, sr)?;
        fxl = vec![0f32; n]; fxr = vec![0f32; n];
        for pc in placed.iter_mut() {
            balance(&mut pc.sound.l, &mut pc.sound.r, pc.pan);
            for i in 0..pc.sound.l.len() { let k = pc.start + i as i64; if k >= 0 && (k as usize) < n { fxl[k as usize] += pc.sound.l[i]; fxr[k as usize] += pc.sound.r[i]; } }
        }
        let duck = sfx_duck(&placed, n, sr, plan);
        ml = vec![0f32; n]; mr = vec![0f32; n];
        if let Some(m) = music {
            let lim = n.min(m.0.len());
            for i in 0..lim { ml[i] = (m.0[i] as f64 * duck[i] as f64) as f32; mr[i] = (m.1[i] as f64 * duck[i] as f64) as f32; }
        }
        aud = sfx_audibility(&placed, &(ml.clone(), mr.clone()), sr, plan.min_db);
        let bad: Vec<&Aud> = aud.iter().filter(|a| !a.ok).collect();
        if bad.is_empty() { break; }
        let mut moved = false;
        for a in bad {
            let now = raised.iter().find(|(i, _)| *i == a.i).map(|(_, d)| *d).unwrap_or(0.0);
            let up = (max_raise - now).min(a.min_db - a.margin_db + 0.5);
            if up > 0.05 { gains[a.i] += up; if let Some(e) = raised.iter_mut().find(|(i, _)| *i == a.i) { e.1 = now + up; } else { raised.push((a.i, now + up)); } moved = true; }
        }
        if !moved { break; }
    }
    let mut l = vec![0f32; n]; let mut r = vec![0f32; n];
    for i in 0..n { l[i] = ml[i] + fxl[i]; r[i] = mr[i] + fxr[i]; }
    if music.is_none() && !placed.is_empty() { let seed = (plan.cues.len() * 7919 + plan.frames as usize) as u32; lay_bed(&mut l, &mut r, &fxl, &fxr, sr, seed, plan.bed.unwrap_or(22.0)); }
    if plan.master == "none" { limiter(&mut l, &mut r, sr, db(-1.3)); }
    else { let _ = deliver(&mut l, &mut r, sr, &plan.master, -1.3, None); }
    let (tp0, _) = true_peak(&[&l, &r]);
    if tp0 > -1.05 { let g = db(-1.1 - tp0); for i in 0..n { l[i] = (l[i] as f64 * g) as f32; r[i] = (r[i] as f64 * g) as f32; } }
    let fade = n.min((0.015 * sr as f64).round() as usize);
    for i in 0..fade { let g = i as f64 / fade as f64; l[n - 1 - i] = (l[n - 1 - i] as f64 * g) as f32; r[n - 1 - i] = (r[n - 1 - i] as f64 * g) as f32; }
    let lufs = if n as f64 >= 0.4 * sr as f64 { loudness(&[&l, &r], sr).integrated } else { f64::NAN };
    let (dbtp, _) = true_peak(&[&l, &r]);
    let pitch: Vec<(usize, String, String, f64, f64, f64, Option<String>, bool)> = placed.iter().map(|pc| {
        let mono = mono_of(&pc.sound.l, &pc.sound.r); let s = pitch_salience(&mono, sr);
        let allowed = pc.label.clone(); let _ = allowed;
        let cue = plan.cues.get(pc.i);
        let pitched = cue.and_then(|c| c.pitched.clone()).filter(|p| !p.trim().is_empty());
        let label = cue.and_then(|c| c.label.clone()).unwrap_or_else(|| format!("{}:{}", pc.kind, pc.variant));
        (pc.i, label, format!("{}:{}", pc.kind, pc.variant), s.salience, s.hz, s.ring_ms, pitched.clone(), pitched.is_some() || s.salience <= PITCHED)
    }).collect();
    for p in &pitch {
        if !p.7 { problems.push(format!("cue #{} \"{}\" ({}) carries a note (pitch salience {:.2} at {} Hz, rings {} ms): use a tap variant, or set pitched with the reason", p.0, p.1, p.2, p.3, num1(p.4), num1(p.5))); }
    }
    for a in &aud {
        if !a.ok { problems.push(format!("cue #{} \"{}\" is buried {:.1} dB under the track at {:.2} s even after raising it 8 dB: give it a bigger kind (tock, thump) or a duck", a.i, a.label, a.margin_db, a.at_s)); }
    }
    let music_end_s = match music { Some(m) => last_sound_of(&m.0, &m.1, sr).min(m.0.len() as f64 / sr as f64), None => 0.0 };
    let ending_ok = music.is_none() || music_end_s >= film_s - 0.3;
    if !ending_ok {
        problems.push(format!("the music ends at {music_end_s:.2} s and the picture at {film_s:.2} s: {:.2} s of silence at the end. Extend the outro by whole bars (track.mjs cut --film-s {film_s:.2}) or end the picture with the music", film_s - music_end_s));
    }
    let ok = problems.is_empty();
    Ok(MixOut { l, r, sfx: (fxl, fxr), placed, aud, raised, pitch, music_end_s, film_s, ending_ok, lufs, dbtp, ok, problems })
}
/// The mix as a table a person reads: each cue's margin over the track, any raise, its pitch salience.
pub fn track_mix_report(m: &MixOut) -> String {
    let mut o = vec![format!("MIX OVER TRACK  {} cues, {:.1} LUFS, {:.2} dBTP; music ends {} s, picture {} s", m.placed.len(), m.lufs, m.dbtp, fmt3(m.music_end_s), fmt3(m.film_s))];
    o.push(format!("  {:>7}  {:<26} {:<13} {:>7} {:>7} {:>6}", "at s", "cue", "kind", "margin", "raised", "pitch"));
    for (k, a) in m.aud.iter().enumerate() {
        let p = &m.pitch[k];
        let raised = m.raised.iter().find(|(i, _)| *i == a.i).map(|(_, d)| format!("+{d:.1}")).unwrap_or_default();
        let label = if a.label.is_empty() { p.1.clone() } else { a.label.clone() };
        o.push(format!("  {:>7}  {:<26} {:<13} {:>6.1}  {:>7} {:>6.2}{}", fmt2(a.at_s), trunc(&label, 26), p.2, a.margin_db, raised, p.3, if a.ok && p.7 { "" } else { "  <-" }));
    }
    for p in &m.problems { o.push(format!("  FAIL  {p}")); }
    o.join("\n")
}
fn fmt2(x: f64) -> String { format!("{x:.2}") }
fn num1(x: f64) -> String { if !x.is_finite() { return "NaN".into(); } if x.fract() == 0.0 { format!("{x:.0}") } else { format!("{x:.1}") } }
fn fmt3(x: f64) -> String { let s = format!("{x:.3}"); s.trim_end_matches('0').trim_end_matches('.').to_string() }
fn trunc(s: &str, n: usize) -> String { if s.len() <= n { s.to_string() } else { s.chars().take(n).collect() } }

// ------------------------------------------------------------------------------------- files
/// 32-bit float stereo WAV, exactly the bytes `track.mjs writeWav` writes.
pub fn write_wav(path: &str, l: &[f32], r: &[f32], sr: usize) -> std::io::Result<()> {
    let n = l.len(); let mut out = Vec::with_capacity(44 + n * 8);
    let data_len = (n * 8) as u32;
    out.extend_from_slice(b"RIFF"); out.extend_from_slice(&(36 + data_len).to_le_bytes()); out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); out.extend_from_slice(&3u16.to_le_bytes()); out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&(sr as u32).to_le_bytes()); out.extend_from_slice(&((sr * 8) as u32).to_le_bytes());
    out.extend_from_slice(&8u16.to_le_bytes()); out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(b"data"); out.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..n { out.extend_from_slice(&l[i].to_le_bytes()); out.extend_from_slice(&r[i].to_le_bytes()); }
    if let Some(dir) = std::path::Path::new(path).parent() { if !dir.as_os_str().is_empty() { let _ = std::fs::create_dir_all(dir); } }
    std::fs::write(path, out)
}
/// Decode any audio file to 32-bit float stereo at `sr`, with ffmpeg - the same call the JavaScript makes.
pub fn decode(path: &str, sr: usize) -> Result<(Vec<f32>, Vec<f32>), String> {
    let out = Command::new("ffmpeg").args(["-v", "error", "-i", path, "-vn", "-f", "f32le", "-acodec", "pcm_f32le", "-ac", "2", "-ar", &sr.to_string(), "pipe:1"]).output()
        .map_err(|e| format!("mix: could not run ffmpeg to decode {path}: {e}"))?;
    if !out.status.success() { return Err(format!("mix: ffmpeg could not decode {path}: {}", String::from_utf8_lossy(&out.stderr).trim())); }
    let bytes = out.stdout; let n = bytes.len() / 8;
    let mut l = vec![0f32; n]; let mut r = vec![0f32; n];
    for i in 0..n {
        l[i] = f32::from_le_bytes([bytes[i * 8], bytes[i * 8 + 1], bytes[i * 8 + 2], bytes[i * 8 + 3]]);
        r[i] = f32::from_le_bytes([bytes[i * 8 + 4], bytes[i * 8 + 5], bytes[i * 8 + 6], bytes[i * 8 + 7]]);
    }
    Ok((l, r))
}
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,0xe49b69c1,0xefbe4786,0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967,0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85,0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2];
    let mut h: [u32; 8] = [0x6a09e667,0xbb67ae85,0x3c6ef372,0xa54ff53a,0x510e527f,0x9b05688c,0x1f83d9ab,0x5be0cd19];
    let mut msg = data.to_vec(); let bit_len = (data.len() as u64) * 8;
    msg.push(0x80); while msg.len() % 64 != 56 { msg.push(0); } msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 { w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]); }
        for i in 16..64 { let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3); let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10); w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1); }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) = (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25); let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22); let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g; g = f; f = e; e = d.wrapping_add(t1); d = c; c = b; b = a; a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a); h[1] = h[1].wrapping_add(b); h[2] = h[2].wrapping_add(c); h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e); h[5] = h[5].wrapping_add(f); h[6] = h[6].wrapping_add(g); h[7] = h[7].wrapping_add(hh);
    }
    h.iter().map(|v| format!("{v:08x}")).collect()
}
fn pretty1(v: &Value, indent: usize) -> String {
    let pad = " ".repeat(indent);
    match v {
        Value::Array(a) => {
            if a.is_empty() { return "[]".into(); }
            let items: Vec<String> = a.iter().map(|x| format!("{}{}", " ".repeat(indent + 1), pretty1(x, indent + 1))).collect();
            format!("[\n{}\n{}]", items.join(",\n"), pad)
        }
        Value::Object(m) => {
            if m.is_empty() { return "{}".into(); }
            let items: Vec<String> = m.iter().map(|(k, x)| format!("{}{}: {}", " ".repeat(indent + 1), serde_json::to_string(k).unwrap(), pretty1(x, indent + 1))).collect();
            format!("{{\n{}\n{}}}", items.join(",\n"), pad)
        }
        Value::Number(n) => {
            // JSON.stringify writes 7 for 7.0; serde_json writes 7.0, so match the JavaScript's shortest form
            if let Some(f) = n.as_f64() { if f.fract() == 0.0 && f.abs() < 1e15 { return format!("{}", f as i64); } }
            serde_json::to_string(&Value::Number(n.clone())).unwrap()
        }
        other => serde_json::to_string(other).unwrap(),
    }
}
fn num_or_null(x: f64) -> String { if x.is_finite() { format!("{x}") } else { "null".into() } }

// ------------------------------------------------------------------------------- the entry point
pub struct MixRequest { pub music: String, pub cues: String, pub sounds: Option<String>, pub out: String, pub stem: Option<String>, pub bpm: Option<f64>, pub beat_zero: Option<f64>, pub beats_per_bar: Option<f64> }
pub struct MixOutput { pub out: String, pub stem: Option<String>, pub mix_json: String, pub lufs: f64, pub dbtp: f64, pub ok: bool, pub report: String, pub problems: Vec<String> }
/// The whole job: read the cue sheet and the sounds map, decode the bed, mix, write the wav, the stem
/// and mix.json. This is what the `mix` subcommand calls and what the merge should call.
pub fn mix_files(req: &MixRequest) -> Result<MixOutput, String> {
    let cues_text = std::fs::read_to_string(&req.cues).map_err(|e| format!("mix: cannot read {}: {e}", req.cues))?;
    let cues_doc: Value = serde_json::from_str(&cues_text).map_err(|e| format!("mix: {} is not valid JSON: {e}", req.cues))?;
    let arr = cues_doc.get("cues").and_then(|v| v.as_array()).ok_or_else(|| format!("mix: {} is not a cue sheet (write one with: cute3d-render cues <film> --cues <film cues.json>)", req.cues))?;
    let fps = cues_doc.get("fps").and_then(|v| v.as_f64()).ok_or_else(|| format!("mix: {} is not a cue sheet (no fps)", req.cues))?;
    let frames = cues_doc.get("durationFrames").and_then(|v| v.as_f64()).ok_or_else(|| format!("mix: {} is not a cue sheet (no durationFrames)", req.cues))?;
    let map: Value = match &req.sounds { Some(p) => { let t = std::fs::read_to_string(p).map_err(|e| format!("mix: cannot read {p}: {e}"))?; serde_json::from_str(&t).map_err(|e| format!("mix: {p} is not valid JSON: {e}"))? } None => Value::Object(Default::default()) };
    let mut plan = TrackPlan { fps, frames, ..Default::default() };
    plan.bpm = req.bpm.or_else(|| cues_doc.get("bpm").and_then(|v| v.as_f64()));
    plan.beat_zero = req.beat_zero.or_else(|| cues_doc.get("beatZeroS").and_then(|v| v.as_f64())).unwrap_or(0.0);
    plan.beats_per_bar = req.beats_per_bar.or_else(|| cues_doc.get("beatsPerBar").and_then(|v| v.as_f64())).unwrap_or(4.0);
    plan.seed = cues_doc.get("seed").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
    let mut unsounded: Vec<String> = Vec::new();
    for c in arr {
        let name = c.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let spec = c.get("sound").and_then(|v| v.as_str()).map(|s| s.to_string()).or_else(|| {
            if let Some(v) = map.get(name) { return v.as_str().map(|s| s.to_string()); }
            if let Some(obj) = map.as_object() {
                for (k, v) in obj { if let Some(prefix) = k.strip_suffix('*') { if name.starts_with(prefix) { return v.as_str().map(|s| s.to_string()); } } }
            }
            None
        });
        let spec = match spec { Some(s) => s, None => { unsounded.push(name.to_string()); continue; } };
        if spec == "none" { continue; }
        let mut cue = parse_sound_spec(&spec)?;
        cue.frame = c.get("frame").and_then(|v| v.as_i64()).ok_or_else(|| format!("mix: cue \"{name}\" has no frame"))?;
        cue.label = Some(name.to_string());
        plan.cues.push(cue);
    }
    if !unsounded.is_empty() {
        println!("  note: {} cue(s) have no sound (silent on purpose?): {}{}", unsounded.len(), unsounded.iter().take(8).cloned().collect::<Vec<_>>().join(", "), if unsounded.len() > 8 { " ..." } else { "" });
    }
    let (ml, mr) = decode(&req.music, SR)?;
    let music = (ml, mr);
    let m = mix_over_track(Some(&music), &plan, SR, 8.0)?;
    let report = track_mix_report(&m);
    if !m.ok { return Ok(MixOutput { out: req.out.clone(), stem: None, mix_json: String::new(), lufs: m.lufs, dbtp: m.dbtp, ok: false, report, problems: m.problems }); }
    write_wav(&req.out, &m.l, &m.r, SR).map_err(|e| format!("mix: cannot write {}: {e}", req.out))?;
    if let Some(s) = &req.stem { write_wav(s, &m.sfx.0, &m.sfx.1, SR).map_err(|e| format!("mix: cannot write {s}: {e}"))?; }
    let cut_json = format!("{}.cut.json", req.music);
    let quiet = std::fs::read_to_string(&cut_json).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.get("quiet").cloned()).unwrap_or(Value::Array(vec![]));
    let abs = |p: &str| std::fs::canonicalize(p).map(|x| x.to_string_lossy().to_string()).unwrap_or_else(|_| p.to_string());
    let music_sha = std::fs::read(&req.music).map(|b| sha256_hex(&b)).unwrap_or_default();
    let cues_sha = std::fs::read(&req.cues).map(|b| sha256_hex(&b)).unwrap_or_default();
    let film = cues_doc.get("film").cloned().unwrap_or(Value::Null);
    let mut doc = String::from("{\n");
    doc += &format!(" \"music\": {},\n", serde_json::to_string(&abs(&req.music)).unwrap());
    doc += &format!(" \"musicSha256\": {},\n", serde_json::to_string(&music_sha).unwrap());
    doc += &format!(" \"cues\": {},\n", serde_json::to_string(&abs(&req.cues)).unwrap());
    doc += &format!(" \"cuesSha256\": {},\n", serde_json::to_string(&cues_sha).unwrap());
    doc += &format!(" \"film\": {},\n", pretty1(&film, 1));
    doc += &format!(" \"lufs\": {},\n", num_or_null(m.lufs));
    doc += &format!(" \"dbtp\": {},\n", num_or_null(m.dbtp));
    doc += &format!(" \"quiet\": {}\n", pretty1(&quiet, 1));
    doc += "}\n";
    let mix_json = format!("{}.mix.json", req.out);
    std::fs::write(&mix_json, &doc).map_err(|e| format!("mix: cannot write {mix_json}: {e}"))?;
    Ok(MixOutput { out: req.out.clone(), stem: req.stem.clone(), mix_json, lufs: m.lufs, dbtp: m.dbtp, ok: true, report, problems: vec![] })
}
const MIX_USAGE: &str = "cute3d-render mix --music cut.wav --cues cues.json [--sounds map.json] -o mix.wav [--stem sfx.wav] [--bpm N] [--beat-zero S] [--beats-per-bar N]";

/// One kind, one wav, no cue sheet and no pitch gate: the door the parity check needs for a kind
/// `mix` refuses (pop:cork crosses the 0.5 pitch line on the JS side, so track.mjs writes nothing).
///   cute3d-render mix-kit <kind>[:variant] [-o out.wav] [--seed N] [--pitch N]
pub fn run_kit(argv: &[String]) -> i32 {
    if argv.is_empty() { eprintln!("usage: cute3d-render mix-kit <kind>[:variant] [-o out.wav] [--seed N] [--pitch N]"); return 2; }
    let spec = argv[0].clone();
    let opt = |k: &str| argv.iter().position(|a| a == k).and_then(|i| argv.get(i + 1)).cloned();
    let out = opt("-o").unwrap_or_else(|| "/tmp/kit.wav".into());
    let cue = match parse_sound_spec(&spec) { Ok(c) => c, Err(e) => { eprintln!("{e}"); return 2; } };
    let seed: u32 = opt("--seed").and_then(|v| v.parse().ok()).unwrap_or(1);
    let o = Opts { seed, variant: cue.variant.clone(), pitch: opt("--pitch").and_then(|v| v.parse().ok()).unwrap_or(0.0), length_s: None, beats: None, bpm: Some(120.0), key: None, dir: 1.0, gain_db: 0.0, legacy: None, sfx_version: None };
    match render_sfx(&cue.kind, &o, SR) {
        Ok(s) => {
            if let Err(e) = write_wav(&out, &s.l, &s.r, SR) { eprintln!("mix-kit: cannot write {out}: {e}"); return 2; }
            let mono = mono_of(&s.l, &s.r); let p = pitch_salience(&mono, SR);
            println!("KIT {out}: {}:{} {} frames, hit {}, window {:?}, lufs {:.2}, salience {:.2} at {} Hz, rings {} ms", cue.kind, s.variant, s.l.len(), s.hit, s.window, s.lufs, p.salience, num1(p.hz), num1(p.ring_ms));
            0
        }
        Err(e) => { eprintln!("{e}"); 1 }
    }
}

pub fn dispatch(args: &[String]) -> Option<i32> { match args.first().map(|s| s.as_str()) { Some("mix") => Some(run(&args[1..])), Some("mix-kit") => Some(run_kit(&args[1..])), _ => None } }
pub fn run(argv: &[String]) -> i32 {
    if argv.iter().any(|a| a == "--help" || a == "-h") { println!("{MIX_USAGE}"); return 0; }
    let opt = |k: &str| argv.iter().position(|a| a == k).and_then(|i| argv.get(i + 1)).cloned();
    let out = match opt("-o").or_else(|| opt("--out")) { Some(o) => o, None => { eprintln!("usage: {MIX_USAGE}"); return 2; } };
    let music = match opt("--music") { Some(m) => m, None => { eprintln!("usage: {MIX_USAGE}"); return 2; } };
    let cues = match opt("--cues") { Some(c) => c, None => { eprintln!("usage: {MIX_USAGE}"); return 2; } };
    let req = MixRequest {
        music, cues, sounds: opt("--sounds"), out, stem: opt("--stem"),
        bpm: opt("--bpm").and_then(|v| v.parse().ok()),
        beat_zero: opt("--beat-zero").and_then(|v| v.parse().ok()),
        beats_per_bar: opt("--beats-per-bar").and_then(|v| v.parse().ok()),
    };
    match mix_files(&req) {
        Err(e) => { eprintln!("track: {e}"); 2 }
        Ok(o) => {
            println!("{}", o.report);
            if !o.ok { println!("VERDICT: FAIL (nothing written)"); return 1; }
            println!("wrote {}{}", o.out, if let Some(s) = &o.stem { format!(" and {s}") } else { String::new() });
            println!("VERDICT: PASS");
            0
        }
    }
}

pub fn make_tick(c: &mut Cx, v: &str) -> Made {
    let sr = c.sr; let n = secs(sr, 0.22); let mut b = Bus::new(sr, n); let p0 = (c.r.next() - 0.5) * 0.5; let p = c.p;
    if v == "ui" {
        let f = jj(c, 4300.0, 0.05) * p;
        b.add_fixed(&modal(sr, n, &[Mode { f, tau: 0.0017, a: 1.0, ..Default::default() }, Mode { f: f * 2.03, tau: 0.0009, a: 0.3, ..Default::default() }, Mode { f: f * 0.51, tau: 0.004, a: 0.25, ..Default::default() }]), 0, 0.8, p0, 0.0);
        b.add_fixed(&burst(sr, c.r, 0.002, 0.00028, Some(5500.0), None, None, 0.707, false), 0, 0.45, p0, 0.0);
        space(&mut b, c.r, 0.18, 0.05, 0.5, 0.008, 1500.0, 7000.0);
        return Made { bus: b, hit: 0, fade_start_db: None };
    }
    let soft = v == "soft"; let spc = v == "space";
    let f1 = jj(c, if soft { 1550.0 } else if spc { 1900.0 } else { 3150.0 }, 0.07) * p;
    b.add_fixed(&burst(sr, c.r, 0.0016, 0.00035, Some(if soft { 1200.0 } else { 2800.0 }), None, None, 0.707, false), 0, if soft { 0.3 } else { 0.55 }, p0, 0.0);
    let r2 = jj(c, 1.63, 0.03); let r3 = jj(c, 2.41, 0.03);
    b.add_fixed(&modal(sr, n, &[Mode { f: f1, tau: if soft { 0.0024 } else { 0.0031 }, a: 1.0, ..Default::default() }, Mode { f: f1 * r2, tau: 0.002, a: 0.5, ..Default::default() }, Mode { f: f1 * r3, tau: 0.0014, a: 0.3, ..Default::default() }]), 0, if soft { 0.45 } else { 0.65 }, p0, 0.12);
    let fl = jj(c, if spc { 145.0 } else if soft { 205.0 } else { 265.0 }, 0.1) * p; let t0 = jj(c, 0.0028, 0.3);
    let fh = jj(c, if spc { 520.0 } else { 780.0 }, 0.1) * p;
    b.add_fixed(&modal(sr, n, &[Mode { f: fl, tau: if spc { 0.02 } else { 0.009 }, a: 1.0, t0, att: 0.0004, ..Default::default() }, Mode { f: fh, tau: 0.004, a: 0.35, t0: 0.003, ..Default::default() }]), 0, if spc { 0.9 } else { 0.55 }, p0, 0.0);
    if spc {
        let fa = jj(c, 2500.0, 0.1) * p; let fb = jj(c, 4100.0, 0.1) * p; let at = jj(c, 0.0065, 0.25);
        b.add_fixed(&modal(sr, n, &[Mode { f: fa, tau: 0.004, a: 1.0, ..Default::default() }, Mode { f: fb, tau: 0.002, a: 0.5, ..Default::default() }]), secs(sr, at) as i64, 0.28, p0 + 0.15, 0.0);
    }
    if !soft {
        let up = secs(sr, jj(c, if spc { 0.12 } else { 0.085 }, 0.25));
        b.add_fixed(&modal(sr, n, &[Mode { f: f1 * 1.18, tau: 0.0017, a: 1.0, ..Default::default() }, Mode { f: f1 * 1.9, tau: 0.001, a: 0.4, ..Default::default() }]), up as i64, 0.17, p0, 0.0);
        b.add_fixed(&burst(sr, c.r, 0.001, 0.00025, Some(4000.0), None, None, 0.707, false), up as i64, 0.1, p0, 0.0);
    }
    if soft { for ch in [&mut b.l, &mut b.r] { filt(ch, sr, None, Some(6000.0), None, 0.707); } }
    punch(&mut b, if soft { 0.25 } else { 0.4 });
    space(&mut b, c.r, 0.22, 0.06, 0.5, 0.008, 600.0, 7000.0);
    Made { bus: b, hit: 0, fade_start_db: None }
}
pub fn make_press(c: &mut Cx, v: &str) -> Made {
    let sr = c.sr; let n = secs(sr, if v == "confirm" { 2.8 } else { 1.2 }); let mut b = Bus::new(sr, n);
    let soft = v == "soft"; let p = c.p;
    let lo = jj(c, if soft { 70.0 } else { 84.0 }, 0.05) * p; let drop = jj(c, if soft { 105.0 } else { 150.0 }, 0.1) * p; let tau = jj(c, if soft { 0.065 } else { 0.052 }, 0.1);
    let body = chirp(sr, secs(sr, 0.5), &move |t: f64| lo + drop * (-t / 0.017).exp(), &ad(0.0006, tau), 0.0);
    let body: Vec<f64> = body.iter().map(|x| (x * 1.5).tanh() / 1.5f64.tanh()).collect();
    b.add_fixed(&body, 0, 1.0, 0.0, 0.0);
    b.add_fixed(&burst(sr, c.r, 0.004, if soft { 0.001 } else { 0.0006 }, Some(500.0), Some(if soft { 2500.0 } else { 7000.0 }), None, 0.707, false), 0, if soft { 0.3 } else { 0.5 }, 0.0, 0.0);
    if !soft {
        let f1 = jj(c, 1060.0, 0.05) * p; let f2 = jj(c, 1790.0, 0.05) * p; let f3 = jj(c, 2870.0, 0.05) * p;
        b.add_fixed(&modal(sr, n, &[Mode { f: f1, tau: 0.007, a: 1.0, ..Default::default() }, Mode { f: f2, tau: 0.005, a: 0.6, ..Default::default() }, Mode { f: f3, tau: 0.0035, a: 0.4, ..Default::default() }]), 0, 0.42, 0.08, 0.3);
        let up = secs(sr, jj(c, 0.14, 0.2));
        let g1 = jj(c, 1420.0, 0.05) * p; let g2 = jj(c, 2330.0, 0.05) * p;
        b.add_fixed(&modal(sr, n, &[Mode { f: g1, tau: 0.003, a: 1.0, ..Default::default() }, Mode { f: g2, tau: 0.002, a: 0.5, ..Default::default() }]), up as i64, 0.13, 0.05, 0.0);
        let lo2 = lo;
        b.add_fixed(&chirp(sr, secs(sr, 0.1), &move |_| lo2 * 1.6, &ad(0.0005, 0.012), 0.0), up as i64, 0.12, 0.0, 0.0);
    }
    if v == "confirm" {
        let f = key_hz(c, 6, 0);
        b.add_fixed(&modal(sr, n, &glock(f, 0.35, 1.0, 0.012)), 0, 0.18, -0.25, 0.0);
        b.add_fixed(&modal(sr, n, &glock(f * 1.5, 0.28, 1.0, 0.07)), 0, 0.12, 0.3, 0.0);
    }
    punch(&mut b, if soft { 0.3 } else { 0.5 });
    space(&mut b, c.r, if v == "confirm" { 0.9 } else { 0.4 }, if v == "confirm" { 0.16 } else { 0.1 }, 0.5, 0.008, 220.0, 7000.0);
    Made { bus: b, hit: 0, fade_start_db: None }
}
pub fn make_pop(c: &mut Cx, v: &str) -> Made {
    let sr = c.sr; let n = secs(sr, 0.5); let mut b = Bus::new(sr, n); let p0 = (c.r.next() - 0.5) * 0.3; let p = c.p;
    let (f0, rise, tau, nz) = if v == "cork" { (260.0, 0.9, 0.032, 0.7) } else if v == "tiny" { (920.0, 1.1, 0.012, 0.3) } else { (420.0, 1.6, 0.022, 0.45) };
    let f = jj(c, f0, 0.1) * p; let tt = jj(c, tau, 0.15);
    b.add_fixed(&chirp(sr, n, &move |t: f64| f * (1.0 + rise * (1.0 - (-t / 0.005).exp())), &ad(0.0004, tt), 0.0), 0, 1.0, p0, 0.0);
    b.add_fixed(&burst(sr, c.r, 0.005, if v == "cork" { 0.0014 } else { 0.0008 }, None, None, Some(if v == "tiny" { 3200.0 } else if v == "cork" { 900.0 } else { 1400.0 }), 1.4, false), 0, nz * 2.2, p0, 0.0);
    if v != "tiny" { let ff = jj(c, if v == "cork" { 110.0 } else { 140.0 }, 0.1) * p; b.add_fixed(&modal(sr, n, &[Mode { f: ff, tau: 0.01, a: 1.0, att: 0.0005, ..Default::default() }]), 0, 0.3, 0.0, 0.0); }
    if v == "cork" { let mut air = pink(c.r, secs(sr, 0.12)); filt(&mut air, sr, Some(1800.0), None, None, 0.707); shape(&mut air, sr, &ad(0.004, 0.025)); b.add_fixed(&air, secs(sr, 0.004) as i64, 0.25, p0, 0.0); }
    punch(&mut b, 0.35);
    space(&mut b, c.r, 0.35, 0.1, 0.5, 0.008, 250.0, 7000.0);
    Made { bus: b, hit: 0, fade_start_db: None }
}
fn drop_at(c: &mut Cx, b: &mut Bus, at: usize, f0: f64, tau: f64, g: f64, p: f64) {
    let sr = c.sr;
    b.add_fixed(&burst(sr, c.r, 0.001, 0.00025, Some(2500.0), None, None, 0.707, false), at as i64, 0.35 * g, p, 0.0);
    b.add_fixed(&modal(sr, b.n, &[Mode { f: f0, tau, a: 1.0, t0: 0.0015, att: 0.0012, rise: 0.4 / tau, ..Default::default() }, Mode { f: f0 * 2.01, tau: tau * 0.3, a: 0.08, t0: 0.0015, att: 0.0012, rise: 0.4 / tau, ..Default::default() }]), at as i64, g, p, 0.0);
}
pub fn make_ink(c: &mut Cx, v: &str) -> Made {
    let sr = c.sr; let n = secs(sr, 3.5); let mut b = Bus::new(sr, n); let p0 = (c.r.next() - 0.5) * 0.3;
    let f0 = jj(c, 1150.0, 0.12) * c.p; let tau = jj(c, 0.04, 0.15);
    drop_at(c, &mut b, 0, f0, tau, 1.0, p0);
    if v == "double" { let at = secs(sr, jj(c, 0.085, 0.2)); let f = f0 * jj(c, 1.35, 0.06); drop_at(c, &mut b, at, f, tau * 0.7, 0.42, p0 + 0.25); }
    if v == "bloom" {
        let mut sw = pink(c.r, secs(sr, 1.5)); filt(&mut sw, sr, Some(120.0), Some(750.0), None, 0.707); shape(&mut sw, sr, &ad(0.09, 0.45));
        let mut sw2 = pink(c.r, secs(sr, 1.5)); filt(&mut sw2, sr, Some(120.0), Some(750.0), None, 0.707); shape(&mut sw2, sr, &ad(0.11, 0.45));
        b.add2(&sw, &sw2, secs(sr, 0.02) as i64, 0.5);
        // the JavaScript draws the jitter INSIDE the frequency function, so it fires once per sample
        let nn2 = secs(sr, 2.2); let mut low = buf(nn2); let mut ph = 0.0f64; let envf = ad(0.05, 0.34);
        for i in 0..nn2 {
            let t = i as f64 / sr as f64;
            let f = jj(c, 98.0, 0.04) * c.p * (1.0 - 0.06 * smooth(t / 0.6));
            low[i] = ph.sin() * envf(t); ph += (TAU * f.min(sr as f64 * 0.45)) / sr as f64;
        }
        let low = end_fade(&mut low, sr, 0.03);
        b.add_fixed(&low, secs(sr, 0.01) as i64, 0.22, 0.0, 0.0);
    }
    punch(&mut b, 0.3);
    space(&mut b, c.r, if v == "bloom" { 1.1 } else { 0.6 }, if v == "bloom" { 0.22 } else { 0.14 }, 0.5, 0.008, 300.0, 7000.0);
    Made { bus: b, hit: 0, fade_start_db: None }
}

fn strokes(c: &mut Cx, n: usize, mean_s: f64) -> Vec<f64> {
    let sr = c.sr; let mut v = buf(n); let mut i = 0usize;
    while i < n {
        let d = secs(sr, jj(c, mean_s, 0.5)); let peak = 0.55 + 0.45 * c.r.next();
        for k in 0..d { if i + k < n { v[i + k] = peak * (PI * k as f64 / d as f64).sin().powf(0.7); } }
        i += d + if c.r.next() < 0.3 { secs(sr, jj(c, 0.05, 0.5)) } else { secs(sr, jj(c, 0.012, 0.5)) };
    }
    let k = 1.0 - (-TAU * 60.0 / sr as f64).exp(); let mut z = 0.0;
    for q in 0..n { z += k * (v[q] - z); v[q] = z; }
    v
}
pub fn make_scratch(c: &mut Cx, v: &str) -> Made {
    let sr = c.sr; let len = c.len.unwrap_or(1.0); let n = secs(sr, len + 0.15); let mut b = Bus::new(sr, n); let big_n = secs(sr, len);
    let (base, span, q, rate, crack, fric, body, mean): (f64, f64, f64, f64, f64, f64, f64, f64) = if v == "pencil" { (1400.0, 1800.0, 1.1, 500.0, 0.35, 0.7, 0.3, 0.13) }
        else if v == "marker" { (850.0, 900.0, 1.6, 70.0, 0.1, 0.8, 0.35, 0.16) } else { (2700.0, 2600.0, 2.2, 950.0, 0.55, 0.55, 0.14, 0.1) };
    let vel = strokes(c, big_n, mean); let p = c.p; let dir = c.dir;
    let pan_at = move |i: usize| clamp(dir * (-0.3 + (0.6 * i as f64) / big_n.max(1) as f64) + 0.05 * (i as f64 / sr as f64 * 7.0).sin(), -1.0, 1.0);
    let mut fr = white(c.r, big_n);
    let f_of = { let vel = vel.clone(); move |t: f64| (base + span * vel[(big_n - 1).min((t * sr as f64).round() as usize)]) * p };
    sweep(&mut fr, sr, &f_of, &move |_| q, "bp"); sweep(&mut fr, sr, &f_of, &move |_| q * 0.7, "bp");
    for i in 0..big_n { fr[i] *= vel[i] * vel[i]; }
    b.add(&fr, 0, fric * 3.2, &pan_at, 0.0);
    let mut cr = buf(big_n);
    for i in 0..big_n { if c.r.next() < (rate * vel[i]) / sr as f64 { let a = (c.r.next() - 0.5) * 2.0 * (0.4 + 0.6 * c.r.next()); for k in 0..secs(sr, 0.0012) { if i + k < big_n { cr[i + k] += a * (-(k as f64) / (sr as f64 * 0.00015)).exp(); } } } }
    filt(&mut cr, sr, Some(2500.0), None, None, 0.707); b.add(&cr, 0, crack, &pan_at, 0.0);
    let mut bd = pink(c.r, big_n); filt(&mut bd, sr, Some(150.0), Some(700.0), None, 0.707);
    for i in 0..big_n { bd[i] *= vel[i]; }
    b.add(&bd, 0, body, &pan_at, 0.0);
    if v == "marker" {
        let f = jj(c, 1300.0, 0.1) * p; let vel2 = vel.clone();
        let vel3 = vel2.clone();
        b.add(&chirp(sr, big_n, &move |t: f64| f * (1.0 + 0.15 * vel2[(big_n - 1).min((t * sr as f64).round() as usize)]), &move |t: f64| vel3[(big_n - 1).min((t * sr as f64).round() as usize)].powi(3), 0.0), 0, 0.05, &pan_at, 0.0);
    }
    let fade = secs(sr, 0.008); for i in 0..fade { let g = i as f64 / fade as f64; b.l[i] *= g; b.r[i] *= g; }
    space(&mut b, c.r, 0.3, 0.08, 0.5, 0.008, 400.0, 7000.0);
    Made { bus: b, hit: 0, fade_start_db: None }
}
pub fn make_paper(c: &mut Cx, v: &str) -> Made {
    let sr = c.sr; let p = c.p; let dir = c.dir;
    if v == "flip" {
        let len = c.len.unwrap_or_else(|| jj(c, 0.32, 0.1)); let nn = secs(sr, len); let mut b = Bus::new(sr, nn + secs(sr, 0.6));
        let mut am = buf(nn); let mut ph = 0.0;
        for i in 0..nn { let u = i as f64 / nn as f64; ph += (TAU * (55.0 - 30.0 * u)) / sr as f64; am[i] = 1.0 - 0.55 * (0.5 + 0.5 * ph.sin()); }
        let envf = move |t: f64| { let u = t / len; smooth(u / 0.55) * if u < 0.55 { 1.0 } else { 1.0 - smooth((u - 0.55) / 0.45) * 0.85 } };
        for side in 0..2 {
            let mut s = white(c.r, nn);
            sweep(&mut s, sr, &move |t: f64| (1500.0 + 2700.0 * (PI * (t / len).min(1.0)).sin()) * p, &|_| 0.9, "bp");
            for i in 0..nn { s[i] *= am[i] * envf(i as f64 / sr as f64); }
            b.add_fixed(&s, 0, 1.1, if side == 1 { 0.2 * dir } else { -0.2 * dir }, 0.0);
        }
        let snap = nn - secs(sr, 0.01);
        b.add_fixed(&burst(sr, c.r, 0.006, 0.0009, Some(1500.0), None, None, 0.707, false), snap as i64, 0.55, 0.25 * dir, 0.0);
        let f1 = jj(c, 880.0, 0.1) * p; let f2 = jj(c, 190.0, 0.1) * p;
        b.add_fixed(&modal(sr, b.n, &[Mode { f: f1, tau: 0.005, a: 1.0, ..Default::default() }, Mode { f: f2, tau: 0.012, a: 0.6, att: 0.0005, ..Default::default() }]), snap as i64, 0.3, 0.2 * dir, 0.0);
        space(&mut b, c.r, 0.4, 0.1, 0.5, 0.008, 250.0, 7000.0);
        return Made { bus: b, hit: snap, fade_start_db: None };
    }
    if v == "rustle" {
        let len = c.len.unwrap_or_else(|| jj(c, 0.5, 0.15)); let nn = secs(sr, len); let mut b = Bus::new(sr, nn + secs(sr, 0.5));
        let k = 28 + (c.r.next() * 24.0) as i64;
        for _ in 0..k {
            let t = len * c.r.next().powf(1.3); let gl = jj(c, 0.008, 0.6); let f = (1500.0 + 4500.0 * c.r.next()) * p;
            // the JavaScript renders the burst (which draws its noise) before the gain and pan draws
            let bst = burst(sr, c.r, gl, gl * 0.35, None, None, Some(f), 1.3, false);
            let g = (0.4 + c.r.next()) * 1.2 * (PI * (t / len + 0.05).min(1.0)).sin(); let pn = (c.r.next() - 0.5) * 0.8;
            b.add_fixed(&bst, secs(sr, t) as i64, g, pn, 0.0);
        }
        let mut bed = pink(c.r, nn); filt(&mut bed, sr, Some(500.0), Some(3200.0), None, 0.707); shape(&mut bed, sr, &move |t: f64| (PI * (t / len).min(1.0)).sin());
        b.add_fixed(&bed, 0, 0.35, 0.0, 0.0);
        space(&mut b, c.r, 0.35, 0.08, 0.5, 0.008, 250.0, 7000.0);
        return Made { bus: b, hit: 0, fade_start_db: None };
    }
    let len = c.len.unwrap_or_else(|| jj(c, 0.45, 0.12)); let nn = secs(sr, len); let land = secs(sr, len * 0.86); let mut b = Bus::new(sr, nn + secs(sr, 0.6));
    let sp = move |t: f64| { let u = t / (len * 0.86); if u < 1.0 { smooth(u / 0.3) * (1.0 - 0.4 * u) } else { 0.15 * (-(t - len * 0.86) / 0.02).exp() } };
    let panf = move |i: usize| dir * (-0.3 + 0.55 * (i as f64 / land as f64).min(1.0));
    for side in 0..2 {
        let mut s = pink(c.r, nn);
        sweep(&mut s, sr, &move |t: f64| (1000.0 + 1700.0 * sp(t)) * p, &|_| 0.8, "bp");
        for i in 0..nn { s[i] *= sp(i as f64 / sr as f64); }
        b.add(&s, 0, 1.3, &move |i| panf(i) + if side == 1 { 0.15 } else { -0.15 }, 0.0);
    }
    let mut fib = buf(nn);
    for i in 0..nn { if c.r.next() < (180.0 * sp(i as f64 / sr as f64)) / sr as f64 { fib[i] = (c.r.next() - 0.5) * 2.0; } }
    filt(&mut fib, sr, Some(3000.0), None, None, 0.707); b.add(&fib, 0, 0.35, &panf, 0.0);
    let f1 = jj(c, 150.0, 0.1) * p; let f2 = jj(c, 620.0, 0.1) * p;
    b.add_fixed(&modal(sr, b.n, &[Mode { f: f1, tau: 0.02, a: 1.0, att: 0.0008, ..Default::default() }, Mode { f: f2, tau: 0.006, a: 0.3, ..Default::default() }]), land as i64, 0.45, panf(land), 0.0);
    b.add_fixed(&burst(sr, c.r, 0.008, 0.0015, None, Some(3000.0), None, 0.707, true), land as i64, 0.5, panf(land), 0.0);
    space(&mut b, c.r, 0.4, 0.1, 0.5, 0.008, 250.0, 7000.0);
    Made { bus: b, hit: land, fade_start_db: None }
}
pub fn make_chime(c: &mut Cx, v: &str) -> Made {
    let sr = c.sr; let n = secs(sr, if v == "bell" { 7.0 } else if v == "glint" { 2.5 } else { 5.5 }); let mut b = Bus::new(sr, n);
    let minor = c.key.unwrap().1; let scale: [i32; 5] = if minor { [0, 3, 5, 7, 10] } else { [0, 2, 4, 7, 9] };
    let p = c.p; let dir = c.dir;
    if v == "bell" {
        b.add_fixed(&modal(sr, n, &glock(key_hz(c, 5, 0) * p, 1.4, 1.0, 0.0)), 0, 1.0, -0.1, 0.0);
        b.add_fixed(&modal(sr, n, &glock(key_hz(c, 6, 7) * p, 0.9, 1.0, 0.004)), 0, 0.3, 0.3, 0.0);
        b.add_fixed(&burst(sr, c.r, 0.003, 0.0005, Some(5000.0), None, None, 0.707, false), 0, 0.2, 0.0, 0.0);
        space(&mut b, c.r, 1.6, 0.25, 0.5, 0.008, 400.0, 7000.0);
        return Made { bus: b, hit: 0, fade_start_db: None };
    }
    let count = if v == "glint" { 2 } else { 4 + (c.r.next() * 3.0) as i64 };
    let oct = if v == "glint" { 7 } else { 6 }; let start = (c.r.next() * 3.0) as i64;
    let mut t = 0.0f64;
    for k in 0..count {
        let d = start + k; let f = key_hz(c, oct + (d / 5) as i32, scale[(d % 5) as usize]) * p; let g = 0.6 + (0.4 * k as f64) / count as f64;
        let pv = dir * (-0.55 + (1.1 * k as f64) / (count - 1).max(1) as f64) * if k % 2 == 1 { 1.0 } else { 0.8 };
        let tau = if v == "glint" { 0.14 } else { jj(c, 0.5, 0.15) };
        b.add_fixed(&modal(sr, n, &glock(f, tau, 1.0, 0.0)), secs(sr, t) as i64, g, pv, 0.0);
        t += jj(c, if v == "glint" { 0.04 } else { 0.055 }, 0.15);
    }
    if v == "sparkle" {
        let mut s0 = white(c.r, secs(sr, 1.0)); let mut s1 = white(c.r, secs(sr, 1.0));
        for x in [&mut s0, &mut s1] { filt(x, sr, Some(7500.0), None, None, 0.707); shape(x, sr, &ad(0.06, 0.3)); }
        b.add2(&s0, &s1, 0, 0.035);
    }
    space(&mut b, c.r, if v == "glint" { 0.8 } else { 1.8 }, if v == "glint" { 0.15 } else { 0.3 }, 0.5, 0.015, 400.0, 7000.0);
    Made { bus: b, hit: 0, fade_start_db: None }
}
fn bubble_at(c: &mut Cx, b: &mut Bus, at: usize, f0: f64, tau: f64, g: f64, p: f64) {
    let sr = c.sr;
    b.add_fixed(&modal(sr, b.n, &[Mode { f: f0, tau, a: 1.0, att: 0.001, rise: 0.45 / tau, ..Default::default() }, Mode { f: f0 * 2.02, tau: tau * 0.25, a: 0.06, att: 0.001, rise: 0.45 / tau, ..Default::default() }]), at as i64, g, p, 0.0);
}
pub fn make_bubble(c: &mut Cx, v: &str) -> Made {
    let sr = c.sr; let n = secs(sr, 1.6); let mut b = Bus::new(sr, n); let p = c.p;
    if v == "gloop" {
        let f = jj(c, 270.0, 0.1) * p; let tau = jj(c, 0.075, 0.15);
        let pn = (c.r.next() - 0.5) * 0.4;
        bubble_at(c, &mut b, 0, f, tau, 1.0, pn);
        let at = secs(sr, jj(c, 0.09, 0.2)); let f2 = jj(c, 390.0, 0.1) * p;
        let pn2 = (c.r.next() - 0.5) * 0.6;
        bubble_at(c, &mut b, at, f2, 0.05, 0.5, pn2);
        for ch in [&mut b.l, &mut b.r] { filt(ch, sr, None, Some(2800.0), None, 0.707); }
    } else {
        let mut t = 0.0f64;
        if v == "splash" {
            for side in 0..2 { b.add_fixed(&burst(sr, c.r, 0.3, 0.06, None, None, Some(1200.0), 0.7, true), 0, 1.5, if side == 1 { 0.35 } else { -0.35 }, 0.0); }
            b.add_fixed(&burst(sr, c.r, 0.12, 0.028, Some(3000.0), None, None, 0.707, false), 0, 0.35, 0.0, 0.0);
            let k = 4 + (c.r.next() * 4.0) as i64;
            for _ in 0..k {
                let f = (1800.0 + 1700.0 * c.r.next()) * p; let tau = 0.008 + 0.012 * c.r.next();
                b.add_fixed(&modal(sr, n, &[Mode { f, tau, a: 1.0, rise: 30.0, ..Default::default() }]), secs(sr, 0.04 + 0.22 * c.r.next()) as i64, 0.22, (c.r.next() - 0.5) * 0.9, 0.0);
            }
            t = 0.05;
        }
        let k = if v == "splash" { 2 } else { 4 + (c.r.next() * 5.0) as i64 };
        for q in 0..k {
            let f0 = (350.0 + 1100.0 * c.r.next().powf(1.5)) * p; let tau = 0.012 + 12.0 / f0;
            let g = 0.5 + 0.5 * c.r.next(); let pn = (c.r.next() - 0.5) * 1.0;
            bubble_at(c, &mut b, secs(sr, t), f0, tau, g, pn);
            t += jj(c, 0.07, 0.8) * (1.0 - q as f64 / (k + 2) as f64);
        }
        for ch in [&mut b.l, &mut b.r] { filt(ch, sr, None, Some(5000.0), None, 0.707); }
    }
    space(&mut b, c.r, 0.55, 0.12, 0.5, 0.008, 300.0, 7000.0);
    Made { bus: b, hit: 0, fade_start_db: None }
}
const BRICK: [(f64, f64, f64); 5] = [(1850.0, 0.02, 1.0), (2720.0, 0.013, 0.7), (3990.0, 0.009, 0.55), (5240.0, 0.006, 0.4), (7380.0, 0.004, 0.25)];
fn clack(c: &mut Cx, b: &mut Bus, at: usize, g: f64, p: f64, face: f64) {
    let sr = c.sr; let p_pitch = c.p;
    let mut modes: Vec<Mode> = Vec::new();
    for (f, tau, a) in BRICK {
        let fm = f * jj(c, 1.0, 0.035) * p_pitch * face; let tm = tau * jj(c, 1.0, 0.2); let am = a * jj(c, 1.0, 0.25);
        modes.push(Mode { f: fm, tau: tm, a: am, ..Default::default() });
    }
    let f7 = jj(c, 720.0, 0.08) * p_pitch * face;
    modes.push(Mode { f: f7, tau: 0.016, a: 0.45, ..Default::default() });
    b.add_fixed(&modal(sr, b.n, &modes), at as i64, g, p, 0.0);
    b.add_fixed(&burst(sr, c.r, 0.0008, 0.00015, Some(4000.0), None, None, 0.707, false), at as i64, 0.5 * g, p, 0.0);
}
pub fn make_brick(c: &mut Cx, v: &str) -> Made {
    let sr = c.sr; let n = secs(sr, 1.2); let mut b = Bus::new(sr, n); let p0 = (c.r.next() - 0.5) * 0.5; let p = c.p;
    if v == "snap" {
        clack(c, &mut b, 0, 0.45, p0, 1.08);
        let at = secs(sr, jj(c, 0.024, 0.2)); clack(c, &mut b, at, 1.0, p0, 0.94);
        let f = jj(c, 380.0, 0.08) * p;
        b.add_fixed(&modal(sr, n, &[Mode { f, tau: 0.012, a: 1.0, att: 0.0003, ..Default::default() }]), at as i64, 0.5, p0, 0.0);
        punch(&mut b, 0.35);
        space(&mut b, c.r, 0.35, 0.08, 0.5, 0.008, 250.0, 7000.0);
        return Made { bus: b, hit: at, fade_start_db: None };
    }
    if v == "tumble" {
        let mut t = 0.0f64; let mut gap = jj(c, 0.11, 0.2); let mut g = 1.0; let k = 3 + (c.r.next() * 3.0) as i64;
        for _ in 0..k {
            let pv = clamp(p0 + (c.r.next() - 0.5) * 0.4, -1.0, 1.0); let face = 0.9 + 0.2 * c.r.next();
            clack(c, &mut b, secs(sr, t), g, pv, face);
            t += gap; gap *= jj(c, 0.62, 0.1); g *= jj(c, 0.6, 0.15);
        }
    } else { clack(c, &mut b, 0, 1.0, p0, 1.0); }
    punch(&mut b, 0.35);
    space(&mut b, c.r, 0.35, 0.08, 0.5, 0.008, 250.0, 7000.0);
    Made { bus: b, hit: 0, fade_start_db: None }
}
pub fn make_thread(c: &mut Cx, v: &str) -> Made {
    let sr = c.sr; let mut b = Bus::new(sr, secs(sr, 1.6)); let p0 = (c.r.next() - 0.5) * 0.3; let p = c.p; let dir = c.dir;
    let mut pierce = |c: &mut Cx, b: &mut Bus, at: usize| -> usize {
        let k = 3 + (c.r.next() * 3.0) as i64;
        for q in 0..k {
            let bst = burst(sr, c.r, 0.0006, 0.00012, Some(3500.0), None, None, 0.707, false);
            let off = secs(sr, q as f64 * 0.006 + c.r.next() * 0.003); let g = 0.15 + 0.15 * c.r.next();
            b.add_fixed(&bst, at as i64 + off as i64, g, p0, 0.0);
        }
        let pop = at + secs(sr, jj(c, 0.03, 0.2));
        let f1 = jj(c, 3600.0, 0.06) * p; let f2 = jj(c, 5900.0, 0.06) * p;
        b.add_fixed(&modal(sr, b.n, &[Mode { f: f1, tau: 0.002, a: 1.0, ..Default::default() }, Mode { f: f2, tau: 0.0012, a: 0.4, ..Default::default() }]), pop as i64, 0.5, p0, 0.0);
        b.add_fixed(&burst(sr, c.r, 0.001, 0.0002, Some(2500.0), None, None, 0.707, false), pop as i64, 0.5, p0, 0.0);
        b.add_fixed(&burst(sr, c.r, 0.06, 0.015, None, None, Some(2400.0), 2.0, false), pop as i64, 0.6, p0, 0.0);
        pop
    };
    let mut pull = |c: &mut Cx, b: &mut Bus, at: usize| -> usize {
        let len = c.len.unwrap_or_else(|| jj(c, 0.45, 0.15)); let nn = secs(sr, len); let mut s = white(c.r, nn);
        let sp = move |t: f64| (PI * (t / len).min(1.0).powf(0.8)).sin().powf(1.2);
        sweep(&mut s, sr, &move |t: f64| (1500.0 + 1800.0 * sp(t)) * p, &|_| 3.0, "bp");
        sweep(&mut s, sr, &move |t: f64| (1500.0 + 1800.0 * sp(t)) * p, &|_| 2.0, "bp");
        let mut ph = 0.0;
        for i in 0..nn { let t = i as f64 / sr as f64; ph += (TAU * (70.0 + 110.0 * sp(t))) / sr as f64; s[i] *= sp(t) * (1.0 - 0.5 * (0.5 + 0.5 * ph.sin())); }
        b.add(&s, at as i64, 2.2, &move |i| p0 + dir * (-0.1 + (0.3 * i as f64) / nn as f64), 0.0);
        let mut hiss = white(c.r, nn); filt(&mut hiss, sr, Some(5000.0), None, None, 0.707);
        for i in 0..nn { hiss[i] *= sp(i as f64 / sr as f64); }
        b.add_fixed(&hiss, at as i64, 0.08, p0, 0.0);
        let tug = at + nn - secs(sr, 0.004);
        let f = jj(c, 230.0, 0.1) * p;
        b.add_fixed(&modal(sr, b.n, &[Mode { f, tau: 0.012, a: 1.0, att: 0.0005, ..Default::default() }]), tug as i64, 0.4, p0, 0.0);
        b.add_fixed(&burst(sr, c.r, 0.001, 0.0002, Some(3000.0), None, None, 0.707, false), tug as i64, 0.18, p0, 0.0);
        tug
    };
    let hit = if v == "pierce" { pierce(c, &mut b, 0) }
        else if v == "stitch" { let h = pierce(c, &mut b, 0); pull(c, &mut b, h + secs(sr, 0.1)); h }
        else { pull(c, &mut b, 0) };
    space(&mut b, c.r, 0.3, 0.07, 0.5, 0.008, 400.0, 7000.0);
    Made { bus: b, hit, fade_start_db: None }
}
