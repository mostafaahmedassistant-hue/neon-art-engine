//! TRACK CUTTING in the binary: `tools/track.mjs cut` ported, function for function.
//!
//! The last piece of the sound path that still needed Node. What it does, in the JavaScript's order:
//!   analyzeTrack  tempo by a comb over the onset curve (coarse 0.5 bpm, then 0.01 around the winner),
//!                 the bar phase from the kick band, the bar grid and each bar's level, sections, the
//!                 Krumhansl-Kessler key from a 16384-point chroma, the real last-note time, stops
//!   parseSegs     a cut list in seconds or in whole bars, read the way people write it
//!   planCut       every join on a downbeat, the outro keeping the track's own ending, no silence
//!                 carried past the last note, the music never ending before the picture
//!   renderCut     the edit: a centred equal-power crossfade at each join, so the length is exactly the
//!                 sum of the segments and every bar stays where planCut said it is
//!
//! ENTRY POINTS (for the merge):
//!   pub fn cut_file(&CutRequest) -> Result<CutOutput, String>   the whole job, in process
//!   pub fn analyze_file(&str, AnalyzeOpts) -> Result<Analysis, String>
//!   pub fn dispatch(&[String]) -> Option<i32>                   the `cut` and `analyze` subcommands
//!   cute3d-render cut <audio> (--segs "0:6,8:36" | --segs-file f | --bars "0-3,4-18")
//!                 [--film f.film | --film-s S] [--fade-out S] [--end-tol S] [--xfade MS]
//!                 [--bpm N] [--downbeat S] -o cut.wav
//!   cute3d-render analyze <audio> [--bpm N] [--downbeat S] [--json] [--out a.json]
//!
//! THE FLOAT PATH IS THE JAVASCRIPT'S. `monoOf` stores into a Float32Array, so the mono mix is rounded
//! to f32 per sample and everything downstream reads that; `renderCut` accumulates into Float32Arrays,
//! so each crossfade add is rounded to f32; the FFT twiddles are built by the JavaScript's own
//! recurrence, not from cos(k*ang), because the recurrence is what its numbers are. Doing any of those
//! in f64 throughout would look tidier and would not be the same wav.
//!
//! WHAT IT DOES NOT DO: `master` (loudnorm + limiter over an encoded picture, which is `encode`'s job
//! in this binary) and `mix` (its own module). A `.film` cannot state a tempo, so a bar list or a beat
//! grid needs `--bpm` or the analysis; there is no silent 120 anywhere in this file.

use std::collections::HashMap;

// ------------------------------------------------------------------------------------ numbers
fn js_round(x: f64) -> f64 {
    if !x.is_finite() { return x; }
    (x + 0.5).floor()
}
/// JS number to string: shortest round trip, integers without a decimal point, and no "-0".
pub fn jsnum(x: f64) -> String {
    if x.is_nan() { return "NaN".into(); }
    if x == f64::INFINITY { return "Infinity".into(); }
    if x == f64::NEG_INFINITY { return "-Infinity".into(); }
    if x == 0.0 { return "0".into(); }
    format!("{x}")
}
/// Number.prototype.toFixed(dp).
fn fixed(x: f64, dp: usize) -> String {
    if !x.is_finite() { return jsnum(x); }
    let s = format!("{:.*}", dp, x);
    if s == "-0" || s.starts_with("-0.") && s[2..].bytes().all(|c| c == b'0') { return s[1..].to_string(); }
    s
}
/// `+x.toFixed(dp)` - the rounded number itself, which is what the analysis carries.
fn round_to(x: f64, dp: i32) -> f64 {
    if !x.is_finite() { return x; }
    format!("{:.*}", dp as usize, x).parse::<f64>().unwrap_or(x)
}
fn db(x: f64) -> f64 { 10.0 * (x + 1e-20).log10() }

// ------------------------------------------------------------------------------------ json
/// A JSON value that KEEPS the order its keys were written in. `serde_json`'s Map is sorted, and the
/// JavaScript's documents are ordered, so the two would never be byte-identical through it.
pub enum J {
    Num(f64),
    Str(String),
    Bool(bool),
    Arr(Vec<J>),
    Obj(Vec<(&'static str, J)>),
    Null,
}
fn jnum(x: f64) -> String {
    if !x.is_finite() { return "null".into(); }
    if x.fract() == 0.0 && x.abs() < 1e15 { return format!("{}", x as i64); }
    jsnum(x)
}
/// JSON.stringify(v, null, 1), byte for byte: 1 space per level, one element per line.
fn pretty(v: &J, indent: usize) -> String {
    let pad = " ".repeat(indent);
    match v {
        J::Num(x) => jnum(*x),
        J::Bool(b) => b.to_string(),
        J::Null => "null".into(),
        J::Str(s) => serde_json::to_string(s).unwrap(),
        J::Arr(a) => {
            if a.is_empty() { return "[]".into(); }
            let items: Vec<String> = a.iter().map(|x| format!("{}{}", " ".repeat(indent + 1), pretty(x, indent + 1))).collect();
            format!("[\n{}\n{}]", items.join(",\n"), pad)
        }
        J::Obj(m) => {
            if m.is_empty() { return "{}".into(); }
            let items: Vec<String> = m.iter().map(|(k, x)| format!("{}{}: {}", " ".repeat(indent + 1), serde_json::to_string(k).unwrap(), pretty(x, indent + 1))).collect();
            format!("{{\n{}\n{}}}", items.join(",\n"), pad)
        }
    }
}

// ------------------------------------------------------------------------------------ arguments
#[derive(Default)]
pub struct Args { pub pos: Vec<String>, pub o: HashMap<String, String>, pub flags: HashMap<String, bool> }
/// tools/track.mjs parseArgs, same rules: `-o v`, `--k v`, `--flag` (a `--k` whose next word starts
/// with `--` is a flag, not a key with a value), anything else positional.
pub fn parse_args(argv: &[String]) -> Args {
    let mut a = Args::default();
    let mut i = 0;
    while i < argv.len() {
        let cur = &argv[i];
        if cur == "-o" {
            if let Some(v) = argv.get(i + 1) { a.o.insert("out".into(), v.clone()); }
            i += 2;
            continue;
        }
        if let Some(k) = cur.strip_prefix("--") {
            let nx = argv.get(i + 1);
            let is_flag = nx.is_none() || nx.map(|v| v.starts_with("--")).unwrap_or(false) || k == "json" || k == "from-pack";
            if is_flag { a.flags.insert(k.to_string(), true); i += 1; }
            else { a.o.insert(k.to_string(), nx.unwrap().clone()); i += 2; }
            continue;
        }
        a.pos.push(cur.clone());
        i += 1;
    }
    a
}
impl Args {
    pub fn get(&self, k: &str) -> Option<&String> { self.o.get(k) }
    pub fn num(&self, k: &str) -> Result<Option<f64>, String> {
        match self.o.get(k) {
            None => Ok(None),
            Some(v) => match v.parse::<f64>() {
                Ok(n) if n.is_finite() => Ok(Some(n)),
                _ => Err(format!("--{k} wants a number, got \"{v}\"")),
            },
        }
    }
}

// ------------------------------------------------------------------------------------ analysis
pub struct Bar { pub i: usize, pub t: f64, pub rms_db: f64 }
pub struct Section { pub from_bar: usize, pub to_bar: usize, pub from_s: f64, pub to_s: f64, pub level: String, pub rms_db: f64 }
pub struct Analysis {
    pub sr: usize, pub duration_s: f64,
    pub bpm: f64, pub beat_s: f64, pub beats_per_bar: f64, pub bar_s: f64,
    pub tempo_candidates: Vec<(f64, f64)>,
    pub downbeat_s: f64,
    pub bars: Vec<Bar>, pub sections: Vec<Section>,
    pub key: (String, f64, String),
    pub body_db: f64, pub last_sound_s: f64, pub tail_s: f64,
    pub stops: Vec<(f64, f64)>,
}

/// Mean power per block of `hop` samples, as dB.
fn levels(x: &[f32], hop: usize) -> Vec<f64> {
    let n = x.len() / hop;
    let mut out = vec![0f64; n];
    for b in 0..n {
        let mut s = 0f64;
        for i in b * hop..(b + 1) * hop { s += (x[i] as f64) * (x[i] as f64); }
        out[b] = db(s / hop as f64);
    }
    out
}
fn median(a: &[f64]) -> f64 {
    if a.is_empty() { return f64::NEG_INFINITY; }
    let mut s = a.to_vec();
    s.sort_by(|p, q| p.partial_cmp(q).unwrap_or(std::cmp::Ordering::Equal));
    s[s.len() >> 1]
}

/// Onset strength at a 5 ms hop: the rise of log energy (full band) and of the low band (the kick),
/// mean removed. The one-pole low band keeps its state across blocks, exactly as the JavaScript does.
fn onset_curves(x: &[f32], sr: usize) -> (f64, Vec<f64>, Vec<f64>) {
    let hop = std::cmp::max(1, js_round(sr as f64 * 0.005) as usize);
    let n = x.len() / hop;
    let mut full = vec![0f64; n];
    let mut low = vec![0f64; n];
    let k = 1.0 - (-2.0 * std::f64::consts::PI * 120.0 / sr as f64).exp();
    let mut lp = 0f64;
    for b in 0..n {
        let mut s = 0f64;
        let mut sl = 0f64;
        for i in b * hop..(b + 1) * hop {
            let v = x[i] as f64;
            lp += k * (v - lp);
            s += v * v;
            sl += lp * lp;
        }
        full[b] = (1e-9 + s / hop as f64).ln();
        low[b] = (1e-9 + sl / hop as f64).ln();
    }
    let flux = |e: &[f64]| -> Vec<f64> {
        let mut o = vec![0f64; n];
        for b in 1..n { o[b] = (e[b] - e[b - 1]).max(0.0); }
        let mut m = 0f64;
        for v in &o { m += v; }
        m /= if n > 0 { n as f64 } else { 1.0 };
        for v in o.iter_mut() { *v -= m; }
        o
    };
    (hop as f64 / sr as f64, flux(&full), flux(&low))
}
/// Mean onset strength on a beat comb of period P hops starting at phase ph (fractional, linear read).
fn comb_at(o: &[f64], p: f64, ph: f64) -> f64 {
    let mut s = 0f64;
    let mut c = 0usize;
    let mut t = ph;
    while t < o.len() as f64 - 1.0 {
        let i = t.floor();
        let f = t - i;
        let i = i as usize;
        s += o[i] * (1.0 - f) + o[i + 1] * f;
        c += 1;
        t += p;
    }
    if c > 0 { s / c as f64 } else { f64::NEG_INFINITY }
}
fn best_phase(o: &[f64], p: f64, step: f64) -> (f64, f64) {
    let mut best = f64::NEG_INFINITY;
    let mut ph = 0f64;
    let mut q = 0f64;
    while q < p {
        let v = comb_at(o, p, q);
        if v > best { best = v; ph = q; }
        q += step;
    }
    (ph, best)
}

const KK_MAJOR: [f64; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
const KK_MINOR: [f64; 12] = [6.33, 2.68, 3.52, 5.38, 2.6, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
const NAMES: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];
fn corr(a: &[f64], b: &[f64]) -> f64 {
    let ma = a.iter().sum::<f64>() / a.len() as f64;
    let mb = b.iter().sum::<f64>() / b.len() as f64;
    let mut s = 0f64;
    let mut da = 0f64;
    let mut dbv = 0f64;
    for i in 0..a.len() {
        s += (a[i] - ma) * (b[i] - mb);
        da += (a[i] - ma) * (a[i] - ma);
        dbv += (b[i] - mb) * (b[i] - mb);
    }
    if da != 0.0 && dbv != 0.0 { s / (da * dbv).sqrt() } else { 0.0 }
}

/// The JavaScript's own FFT: bit-reversal swaps, then per stage twiddles built by the butterfly's
/// recurrence (cr,ci) <- (cr*wr - ci*wi, cr*wi + ci*wr). Built the same way so the numbers are the same.
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 { j ^= bit; bit >>= 1; }
        j ^= bit;
        if i < j { re.swap(i, j); im.swap(i, j); }
    }
    let mut len = 2usize;
    while len <= n {
        let h = len / 2;
        let ang = -2.0 * std::f64::consts::PI / len as f64;
        let (wr, wi) = (ang.cos(), ang.sin());
        let mut tr = vec![0f64; h];
        let mut ti = vec![0f64; h];
        let (mut cr, mut ci) = (1f64, 0f64);
        for q in 0..h { tr[q] = cr; ti[q] = ci; let t = cr * wr - ci * wi; ci = cr * wi + ci * wr; cr = t; }
        let mut i = 0usize;
        while i < n {
            for q in 0..h {
                let (cr, ci) = (tr[q], ti[q]);
                let a = i + q;
                let b = a + h;
                let xr = re[b] * cr - im[b] * ci;
                let xi = re[b] * ci + im[b] * cr;
                re[b] = re[a] - xr;
                im[b] = im[a] - xi;
                re[a] += xr;
                im[a] += xi;
            }
            i += len;
        }
        len <<= 1;
    }
}

/// Pitch-class energy from 55 Hz to 2 kHz: frames of 16384 samples, power of spectral PEAKS only.
fn chroma(x: &[f32], sr: usize) -> [f64; 12] {
    const N: usize = 16384;
    let mut out = [0f64; 12];
    let raw_frames = (x.len() as f64 - N as f64) / (N as f64 / 2.0);
    let frames = std::cmp::max(1i64, raw_frames.floor() as i64) as usize;
    let stride = std::cmp::max(1usize, frames / 200);
    let mut re = vec![0f64; N];
    let mut im = vec![0f64; N];
    let win: Vec<f64> = (0..N).map(|i| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / N as f64).cos()).collect();
    let mut pw = vec![0f64; N / 2];
    let k_lo = std::cmp::max(1, (55.0 * N as f64 / sr as f64).ceil() as usize);
    let k_hi = (2000.0 * N as f64 / sr as f64).floor() as usize;
    let mut f = 0usize;
    while f < frames {
        let a = f * (N / 2);
        if a + N > x.len() { break; }
        for i in 0..N { re[i] = x[a + i] as f64 * win[i]; im[i] = 0.0; }
        fft(&mut re, &mut im);
        for k in 0..N / 2 { pw[k] = re[k] * re[k] + im[k] * im[k]; }
        for k in k_lo..=k_hi {
            if !(pw[k] > pw[k - 1] && pw[k] >= pw[k + 1]) { continue; }
            let den = pw[k - 1] - 2.0 * pw[k] + pw[k + 1];
            let d = (0.5 * (pw[k - 1] - pw[k + 1])) / if den == 0.0 { 1.0 } else { den };
            let hz = ((k as f64 + d) * sr as f64) / N as f64;
            let r = js_round(12.0 * (hz / 440.0).log2()) as i64;
            let idx = (((r % 12) + 12 + 9) % 12) as usize;
            out[idx] += pw[k].sqrt();
        }
        f += stride;
    }
    out
}
fn key_of(ch: &[f64]) -> (String, f64, String) {
    let mut all: Vec<(String, f64)> = Vec::with_capacity(24);
    for t in 0..12usize {
        let rot = |p: &[f64; 12]| -> Vec<f64> { (0..12).map(|i| p[(i + 12 - t) % 12]).collect() };
        all.push((NAMES[t].to_string(), corr(ch, &rot(&KK_MAJOR))));
        all.push((format!("{}m", NAMES[t]), corr(ch, &rot(&KK_MINOR))));
    }
    all.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    (all[0].0.clone(), round_to(all[0].1 - all[1].1, 3), all[1].0.clone())
}

pub struct AnalyzeOpts { pub bpm: Option<f64>, pub bpm_range: Option<(f64, f64)>, pub beats_per_bar: Option<f64>, pub downbeat_s: Option<f64> }
/// Measure a track. `bpm` pins the tempo; otherwise it is found between bpm_range by a comb over the
/// onset curve and refined to 0.01 bpm. `downbeat_s` pins the bar phase when the ear disagrees.
pub fn analyze_track(l: &[f32], r: &[f32], sr: usize, o: &AnalyzeOpts) -> Result<Analysis, String> {
    if sr < 4000 { return Err(format!("analyzeTrack: sample rate must be an integer of at least 4000, got {sr}")); }
    if l.len() < sr * 2 { return Err(format!("analyzeTrack: the track is {:.2} s; at least 2 s are needed to find a tempo", l.len() as f64 / sr as f64)); }
    let x = crate::mix::mono_of(l, r);
    let duration_s = x.len() as f64 / sr as f64;
    let beats_per_bar = o.beats_per_bar.unwrap_or(4.0);
    let (lo, hi) = o.bpm_range.unwrap_or((70.0, 180.0));
    if let Some(b) = o.bpm { if !(b >= 20.0 && b <= 300.0) { return Err(format!("analyzeTrack: bpm must be 20..300, got {}", jsnum(b))); } }
    let (hop_s, full, low) = onset_curves(&x, sr);
    let mut bpm = o.bpm.unwrap_or(0.0);
    let mut coarse: Vec<(f64, f64)> = Vec::new();
    if bpm == 0.0 {
        let mut best = f64::NEG_INFINITY;
        let mut b = lo;
        while b <= hi + 1e-9 {
            let p = 60.0 / b / hop_s;
            let s = best_phase(&full, p, 2.0).1;
            coarse.push((b, s));
            if s > best { best = s; bpm = b; }
            b += 0.5;
        }
        let mut fine_best = f64::NEG_INFINITY;
        let mut fine = bpm;
        let mut b = bpm - 0.6;
        while b <= bpm + 0.6 + 1e-9 {
            let p = 60.0 / b / hop_s;
            let s = best_phase(&full, p, 1.0).1;
            if s > fine_best { fine_best = s; fine = b; }
            b += 0.01;
        }
        bpm = js_round(fine * 100.0) / 100.0;
    }
    let beat_s = 60.0 / bpm;
    let p = beat_s / hop_s;
    let bar_s = beat_s * beats_per_bar;
    let beat_ph = best_phase(&full, p, 0.25).0 * hop_s;
    let mut downbeat_s = o.downbeat_s;
    if downbeat_s.is_none() {
        let mut best = f64::NEG_INFINITY;
        let mut db = beat_ph;
        for k in 0..(beats_per_bar as usize) {
            let t = beat_ph + k as f64 * beat_s;
            let s = comb_at(&low, bar_s / hop_s, t / hop_s) + 0.5 * comb_at(&full, bar_s / hop_s, t / hop_s);
            if s > best { best = s; db = t; }
        }
        downbeat_s = Some(db);
    }
    let downbeat_s = ((downbeat_s.unwrap() % bar_s) + bar_s) % bar_s;
    // bars and their levels
    let mut bars: Vec<Bar> = Vec::new();
    let mut i = 0usize;
    loop {
        let t = downbeat_s + i as f64 * bar_s;
        if !(t < duration_s - 1e-6) { break; }
        let a = (t * sr as f64).floor() as i64;
        let b = std::cmp::min(x.len() as i64, ((t + bar_s) * sr as f64).floor() as i64);
        let mut s = 0f64;
        let mut j = a;
        while j < b { s += (x[j as usize] as f64) * (x[j as usize] as f64); j += 1; }
        bars.push(Bar { i, t: round_to(t, 4), rms_db: round_to(db(s / std::cmp::max(1, b - a) as f64), 1) });
        i += 1;
    }
    let body_db = median(&bars.iter().filter(|b| b.rms_db > -70.0).map(|b| b.rms_db).collect::<Vec<f64>>());
    let cls = |v: f64| -> &'static str {
        if v < body_db - 30.0 { "silent" } else if v < body_db - 9.0 { "quiet" } else if v < body_db - 3.0 { "mid" } else { "full" }
    };
    let mut sections: Vec<Section> = Vec::new();
    for b in &bars {
        let c = cls(b.rms_db);
        match sections.last_mut() {
            Some(last) if last.level == c => {
                last.to_bar = b.i + 1;
                last.to_s = round_to((duration_s).min(b.t + bar_s), 3);
                last.rms_db = last.rms_db.max(b.rms_db);
            }
            _ => sections.push(Section { from_bar: b.i, to_bar: b.i + 1, from_s: b.t, to_s: round_to((duration_s).min(b.t + bar_s), 3), level: c.to_string(), rms_db: b.rms_db }),
        }
    }
    // the real end and the stops, on 50 ms blocks against the body level
    let blk = js_round(sr as f64 * 0.05) as usize;
    let lv = levels(&x, blk);
    let body50 = median(&lv.iter().cloned().filter(|v| *v > -70.0).collect::<Vec<f64>>());
    let mut last: i64 = lv.len() as i64 - 1;
    while last >= 0 && lv[last as usize] < body50 - 40.0 { last -= 1; }
    let last_sound_s = round_to(((last + 1) as f64 * blk as f64) / sr as f64, 3);
    let mut stops: Vec<(f64, f64)> = Vec::new();
    let mut first = 0usize;
    while first < lv.len() && lv[first] < body50 - 40.0 { first += 1; }
    let mut b = first as i64;
    while b <= last {
        if lv[b as usize] >= body50 - 30.0 { b += 1; continue; }
        let a = b;
        while b <= last && lv[b as usize] < body50 - 30.0 { b += 1; }
        let len = ((b - a) as f64 * blk as f64) / sr as f64;
        if len >= 0.2 { stops.push((round_to((a as f64 * blk as f64) / sr as f64, 2), round_to(len, 2))); }
    }
    // the strongest tempo peaks, relative to the winner
    let mut peaks: Vec<(f64, f64)> = Vec::new();
    for i in 0..coarse.len() {
        let v = coarse[i].1;
        let prev = if i > 0 { coarse[i - 1].1 } else { f64::NEG_INFINITY };
        let next = if i + 1 < coarse.len() { coarse[i + 1].1 } else { f64::NEG_INFINITY };
        if v > prev && v >= next { peaks.push(coarse[i]); }
    }
    peaks.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    peaks.truncate(4);
    let top = peaks.first().map(|p| p.1).unwrap_or(1.0);
    let tempo_candidates: Vec<(f64, f64)> = peaks.iter().map(|(b, v)| (*b, round_to(v / if top == 0.0 { 1.0 } else { top }, 3))).collect();
    let key = key_of(&chroma(&x, sr));
    Ok(Analysis {
        sr, duration_s: round_to(duration_s, 3),
        bpm, tempo_candidates, beat_s: round_to(beat_s, 5), beats_per_bar, bar_s: round_to(bar_s, 5), downbeat_s: round_to(downbeat_s, 4),
        bars, sections, key, body_db: round_to(body_db, 1), last_sound_s, tail_s: round_to(0f64.max(duration_s - last_sound_s), 3), stops,
    })
}

// ------------------------------------------------------------------------------------ cutting
#[derive(Clone, Copy, Debug)]
pub struct Seg { pub from: f64, pub to: f64 }

/// A cut list from text, read the way people write it: one segment per line ("8 36"), comma lists
/// ("0:6, 8:36", "0-6"), comments after #, CRLF, no final newline. "bars 0-2, 4-17" means whole bars,
/// end exclusive, and needs the analysis. Anything else refuses with the part it could not read.
pub fn parse_segs(text: &str, a: Option<&Analysis>) -> Result<Vec<Seg>, String> {
    // strip "#" to end of line, then trim (the JavaScript's /#.*$/gm)
    let mut stripped = String::new();
    for line in text.split_inclusive('\n') {
        match line.find('#') { Some(i) => { stripped.push_str(&line[..i]); if line.ends_with('\n') { stripped.push('\n'); } } None => stripped.push_str(line) }
    }
    let body = stripped.trim();
    if body.is_empty() { return Err("cut: the segment list is empty".into()); }
    let is_bars = body.len() >= 4 && body[..4].eq_ignore_ascii_case("bars") && (body.len() == 4 || body.as_bytes()[4] == b' ' || body.as_bytes()[4] == b'\t');
    if is_bars && a.is_none() { return Err("cut: a bar list needs the track's analysis (tempo and downbeat)".into()); }
    let rest = if is_bars { body[4..].trim_start() } else { body };
    let parts: Vec<&str> = rest.split(|c| c == '\n' || c == ',' || c == ';').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    let mut out = Vec::with_capacity(parts.len());
    for p in parts {
        let (x, y) = match read_seg(p) { Some(v) => v, None => return Err(format!("cut: cannot read segment \"{p}\" (write \"from to\" in seconds, or \"bars a-b\")")) };
        out.push(if is_bars { let an = a.unwrap(); Seg { from: round_to(an.downbeat_s + x * an.bar_s, 4), to: round_to(an.downbeat_s + y * an.bar_s, 4) } } else { Seg { from: x, to: y } });
    }
    Ok(out)
}
/// The JavaScript's /^(-?\d+(?:\.\d+)?)\s*(?:[\s:\-]|to)\s*(-?\d+(?:\.\d+)?)$/ over "a b", "a:b", "a-b",
/// "a to b", whitespace collapsed first.
fn read_seg(p: &str) -> Option<(f64, f64)> {
    let s: String = p.split_whitespace().collect::<Vec<&str>>().join(" ");
    let b = s.as_bytes();
    let num = |i: usize| -> Option<(f64, usize)> {
        let mut j = i;
        if j < b.len() && b[j] == b'-' { j += 1; }
        let d0 = j;
        while j < b.len() && b[j].is_ascii_digit() { j += 1; }
        if j == d0 { return None; }
        if j < b.len() && b[j] == b'.' {
            let f0 = j + 1;
            let mut k = f0;
            while k < b.len() && b[k].is_ascii_digit() { k += 1; }
            if k == f0 { return None; }
            j = k;
        }
        s[i..j].parse::<f64>().ok().map(|v| (v, j))
    };
    let (x, i) = num(0)?;
    // \s* then a separator: one space/colon/dash, or the word "to"; \s* again
    let mut j = i;
    while j < b.len() && (b[j] as char).is_whitespace() { j += 1; }
    let sep_at = |j: usize| -> Option<usize> {
        if j >= b.len() { return None; }
        if b[j] == b':' || b[j] == b'-' || (b[j] as char).is_whitespace() { return Some(j + 1); }
        if j + 1 < b.len() && b[j] == b't' && b[j + 1] == b'o' { return Some(j + 2); }
        None
    };
    let mut k = match sep_at(j) {
        Some(k) => k,
        None => match sep_at(i) { Some(k) => k, None => return None },
    };
    while k < b.len() && (b[k] as char).is_whitespace() { k += 1; }
    let (y, end) = num(k)?;
    if end != b.len() { return None; }
    Some((x, y))
}

pub struct Join { pub at_s: f64, pub from_off_ms: f64, pub to_off_ms: f64 }
pub struct Quiet { pub from_s: f64, pub to_s: f64, pub reason: String }
pub struct CutPlan { pub segs: Vec<Seg>, pub length_s: f64, pub joins: Vec<Join>, pub downbeats: Vec<f64>, pub quiet: Vec<Quiet>, pub errors: Vec<String>, pub warnings: Vec<String> }
fn off_bar(a: &Analysis, t: f64) -> (f64, f64, f64) { // ms off, bar index, the bar's own time
    let k = js_round((t - a.downbeat_s) / a.bar_s);
    ((t - (a.downbeat_s + k * a.bar_s)) * 1000.0, k, a.downbeat_s + k * a.bar_s)
}
/// Check a cut against the track before rendering it. Errors (refuse): a segment outside the file, a
/// join off a downbeat by more than 30 ms, an outro that stops before the track's last note (unless
/// the film fades it on purpose), a segment that carries silence from after the last note, and an edit
/// shorter than the picture. Warnings: an edit that runs past the picture (the mux cuts it).
pub fn plan_cut(a: &Analysis, segs: &[Seg], o: &PlanOpts) -> CutPlan {
    let mut errors: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let tol = o.bar_tol_ms.unwrap_or(30.0);
    let end_tol = o.end_tol_s.unwrap_or(0.5);
    if segs.is_empty() { errors.push("the cut has no segments".into()); }
    for (i, s) in segs.iter().enumerate() {
        let wh = format!("segment {} ({}-{} s)", i + 1, jsnum(s.from), jsnum(s.to));
        if !(s.from.is_finite() && s.to.is_finite()) || s.to <= s.from { errors.push(format!("{wh} has no length")); }
        if s.from < 0.0 || s.to > a.duration_s + 1e-6 { errors.push(format!("{wh} lies outside the track (0-{} s)", jsnum(a.duration_s))); }
        if i > 0 || s.from > 0.05 {
            let (ms, bar, at) = off_bar(a, s.from);
            if ms.abs() > tol { errors.push(format!("{wh} starts {} ms off a downbeat: start at bar {} ({} s)", fixed(ms, 0), jsnum(bar), fixed(at, 3))); }
        }
        if i < segs.len() - 1 {
            let (ms, bar, at) = off_bar(a, s.to);
            if ms.abs() > tol { errors.push(format!("{wh} ends {} ms off a downbeat: end at bar {} ({} s)", fixed(ms, 0), jsnum(bar), fixed(at, 3))); }
        }
        if s.to > a.last_sound_s + end_tol {
            errors.push(format!("{wh} runs {} s past the track's last note at {} s, so the edit carries silence; end it at {} s (a brand launch film went silent 4 s early this way)", fixed(s.to - a.last_sound_s, 2), jsnum(a.last_sound_s), jsnum(a.last_sound_s)));
        }
    }
    let last_seg = segs.last().copied();
    if let Some(ls) = last_seg {
        if ls.to < a.last_sound_s - 0.05 && !(o.fade_out_s.unwrap_or(0.0) > 0.0) {
            errors.push(format!("the outro stops at {} s, before the track's last note at {} s: end the last segment on the track's own ending (cut whole bars earlier instead), or fade it on purpose with fadeOutS", jsnum(ls.to), jsnum(a.last_sound_s)));
        }
    }
    let length_s = segs.iter().map(|s| s.to - s.from).sum::<f64>();
    if let Some(film_s) = o.film_s {
        let sound_end = match last_seg {
            Some(ls) => length_s - (ls.to - ls.to.min(ls.from.max(a.last_sound_s))),
            None => 0.0,
        };
        if sound_end < film_s - 0.5 {
            errors.push(format!("the music is last heard at {} s of the edit and the picture runs to {} s: {} s of silence at the end; add {} bar(s) before the outro, or end the picture with the music", fixed(sound_end, 2), fixed(film_s, 2), fixed(film_s - sound_end, 2), jsnum(((film_s - sound_end) / a.bar_s).ceil())));
        } else if sound_end > film_s + 0.5 {
            let over = sound_end - film_s;
            let bars = (over / a.bar_s).floor();
            warnings.push(format!("the music plays {} s past the picture; the mux would cut its ending mid-note: {}extend the last shot by {} s", fixed(over, 2), if bars > 0.0 { format!("drop {} bar(s) before the outro, or ", jsnum(bars)) } else { String::new() }, fixed(over, 2)));
        }
    }
    let mut joins: Vec<Join> = Vec::new();
    let mut downbeats: Vec<f64> = Vec::new();
    let mut quiet: Vec<Quiet> = Vec::new();
    let mut at = 0f64;
    for (i, s) in segs.iter().enumerate() {
        if i > 0 {
            let prev = segs[i - 1];
            joins.push(Join { at_s: round_to(at, 4), from_off_ms: round_to(off_bar(a, prev.to).0, 1), to_off_ms: round_to(off_bar(a, s.from).0, 1) });
        }
        for b in &a.bars { if b.t >= s.from - 1e-6 && b.t < s.to - 1e-6 { downbeats.push(round_to(at + b.t - s.from, 4)); } }
        for st in &a.stops {
            let x = st.0.max(s.from);
            let y = (st.0 + st.1).min(s.to);
            if y > x { quiet.push(Quiet { from_s: round_to(0f64.max(at + x - s.from - 0.1), 3), to_s: round_to(at + y - s.from + 0.1, 3), reason: format!("the track's own stop at {} s", jsnum(st.0)) }); }
        }
        at += s.to - s.from;
    }
    CutPlan { segs: segs.to_vec(), length_s: round_to(length_s, 4), joins, downbeats, quiet, errors, warnings }
}
pub struct PlanOpts { pub film_s: Option<f64>, pub bar_tol_ms: Option<f64>, pub fade_out_s: Option<f64>, pub end_tol_s: Option<f64> }

/// Render a cut. Each join is a centred equal-power crossfade of `xfadeMs` (default 12): the outgoing
/// segment runs half a fade past its end and the incoming one starts half a fade early, so the edit is
/// exactly the sum of the segments and every bar stays where planCut said it is. The accumulators are
/// f32, as the JavaScript's Float32Arrays are: every crossfade add rounds, and that is the wav.
pub fn render_cut(l: &[f32], r: &[f32], sr: usize, segs: &[Seg], xfade_ms: f64, fade_out_s: Option<f64>) -> (Vec<f32>, Vec<f32>) {
    let h = js_round((xfade_ms / 1000.0) * sr as f64 / 2.0) as i64;
    let total: i64 = segs.iter().map(|s| js_round(s.to * sr as f64) as i64 - js_round(s.from * sr as f64) as i64).sum();
    let mut ol = vec![0f32; total.max(0) as usize];
    let mut or = vec![0f32; total.max(0) as usize];
    let mut at: i64 = 0;
    for (i, s) in segs.iter().enumerate() {
        let a = js_round(s.from * sr as f64) as i64;
        let b = js_round(s.to * sr as f64) as i64;
        let pre = if i > 0 { h } else { 0 };
        let post = if i < segs.len() - 1 { h } else { 0 };
        let mut j = -pre;
        while j < (b - a) + post {
            let src = a + j;
            let dst = at + j;
            if src < 0 || src >= l.len() as i64 || dst < 0 || dst >= total { j += 1; continue; }
            let mut g = 1f64;
            if j < pre { g = ((std::f64::consts::PI / 2.0) * ((j + pre) as f64 / (2 * pre) as f64)).sin(); }
            if j >= (b - a) - post { g *= ((std::f64::consts::PI / 2.0) * ((j - ((b - a) - post)) as f64 / (2 * post) as f64)).cos(); }
            let (si, di) = (src as usize, dst as usize);
            ol[di] = (ol[di] as f64 + l[si] as f64 * g) as f32;
            or[di] = (or[di] as f64 + r[si] as f64 * g) as f32;
            j += 1;
        }
        at += b - a;
    }
    if let Some(f) = fade_out_s {
        if f > 0.0 {
            let n = std::cmp::min(total.max(0), js_round(f * sr as f64) as i64);
            for i in 0..n {
                let g = ((std::f64::consts::PI / 2.0) * (i as f64 / n as f64)).sin();
                let k = (total - 1 - i) as usize;
                ol[k] = (ol[k] as f64 * g) as f32;
                or[k] = (or[k] as f64 * g) as f32;
            }
        }
    }
    (ol, or)
}

// ------------------------------------------------------------------------------------ documents
pub fn analysis_json(a: &Analysis) -> String {
    let v = J::Obj(vec![
        ("sr", J::Num(a.sr as f64)),
        ("durationS", J::Num(a.duration_s)),
        ("bpm", J::Num(a.bpm)),
        ("tempoCandidates", J::Arr(a.tempo_candidates.iter().map(|(b, r)| J::Obj(vec![("bpm", J::Num(*b)), ("rel", J::Num(*r))])).collect())),
        ("beatS", J::Num(a.beat_s)),
        ("beatsPerBar", J::Num(a.beats_per_bar)),
        ("barS", J::Num(a.bar_s)),
        ("downbeatS", J::Num(a.downbeat_s)),
        ("bars", J::Arr(a.bars.iter().map(|b| J::Obj(vec![("i", J::Num(b.i as f64)), ("t", J::Num(b.t)), ("rmsDb", J::Num(b.rms_db))])).collect())),
        ("sections", J::Arr(a.sections.iter().map(|s| J::Obj(vec![
            ("fromBar", J::Num(s.from_bar as f64)), ("toBar", J::Num(s.to_bar as f64)),
            ("fromS", J::Num(s.from_s)), ("toS", J::Num(s.to_s)),
            ("level", J::Str(s.level.clone())), ("rmsDb", J::Num(s.rms_db))])).collect())),
        ("key", J::Obj(vec![("name", J::Str(a.key.0.clone())), ("confidence", J::Num(a.key.1)), ("runnerUp", J::Str(a.key.2.clone()))])),
        ("bodyDb", J::Num(a.body_db)),
        ("lastSoundS", J::Num(a.last_sound_s)),
        ("tailS", J::Num(a.tail_s)),
        ("stops", J::Arr(a.stops.iter().map(|(at, len)| J::Obj(vec![("atS", J::Num(*at)), ("lenS", J::Num(*len))])).collect())),
    ]);
    format!("{}\n", pretty(&v, 0))
}
/// The cut sidecar: the edit's own record, which `mix` reads for the track's designed silences.
pub fn cut_json(a: &Analysis, plan: &CutPlan, source: &str, sha: &str) -> String {
    let v = J::Obj(vec![
        ("source", J::Str(source.to_string())),
        ("sourceSha256", J::Str(sha.to_string())),
        ("segs", J::Arr(plan.segs.iter().map(|s| J::Obj(vec![("from", J::Num(s.from)), ("to", J::Num(s.to))])).collect())),
        ("lengthS", J::Num(plan.length_s)),
        ("downbeats", J::Arr(plan.downbeats.iter().map(|d| J::Num(*d)).collect())),
        ("quiet", J::Arr(plan.quiet.iter().map(|q| J::Obj(vec![("fromS", J::Num(q.from_s)), ("toS", J::Num(q.to_s)), ("reason", J::Str(q.reason.clone()))])).collect())),
        ("bpm", J::Num(a.bpm)),
    ]);
    format!("{}\n", pretty(&v, 0))
}
fn pad_start(s: &str, n: usize) -> String { if s.len() >= n { s.to_string() } else { format!("{}{}", " ".repeat(n - s.len()), s) } }
fn pad_end(s: &str, n: usize) -> String { if s.len() >= n { s.to_string() } else { format!("{}{}", s, " ".repeat(n - s.len())) } }
/// tools/track.mjs fmtAnalysis, line for line.
pub fn fmt_analysis(a: &Analysis, file: &str) -> String {
    let mut o: Vec<String> = Vec::new();
    o.push(format!("TRACK  {file}"));
    o.push(format!("  {} s, {} bpm (beat {} s, bar {} s), first downbeat {} s", jsnum(a.duration_s), jsnum(a.bpm), jsnum(a.beat_s), jsnum(a.bar_s), jsnum(a.downbeat_s)));
    let cands = if a.tempo_candidates.is_empty() { "pinned with --bpm".to_string() } else {
        format!("{}  <- if your ear or the prompt says another, pin it with --bpm", a.tempo_candidates.iter().map(|(b, r)| format!("{} ({})", jsnum(*b), jsnum(*r))).collect::<Vec<String>>().join(", "))
    };
    o.push(format!("  tempo candidates: {cands}"));
    let (name, conf, runner) = &a.key;
    o.push(format!("  key {name}{}", if *conf < 0.1 { format!(" (unclear: margin {conf} over {runner}; a generated take often ignores the key asked for)") } else { format!(" (margin {conf} over {runner})") }));
    o.push(format!("  last note ends {} s; {} s of silence after it{}", jsnum(a.last_sound_s), jsnum(a.tail_s), if a.tail_s > 0.5 { "  <- an edit must not reach past the last note" } else { "" }));
    let stops = if a.stops.is_empty() { "none".to_string() } else { a.stops.iter().map(|(at, len)| format!("{} s for {} s", jsnum(*at), jsnum(*len))).collect::<Vec<String>>().join(", ") };
    o.push(format!("  stops (designed drop-outs): {stops}"));
    o.push(String::new());
    o.push(format!("  SECTIONS (by bar level against the body, {} dB)", jsnum(a.body_db)));
    for s in &a.sections {
        o.push(format!("    bars {}-{} {}-{} {} peak bar {} dB", pad_start(&s.from_bar.to_string(), 3), pad_end(&s.to_bar.to_string(), 4), pad_start(&jsnum(s.from_s), 7), pad_end(&jsnum(s.to_s), 8), pad_end(&s.level, 6), jsnum(s.rms_db)));
    }
    o.push(String::new());
    o.push("  BARS (bar: start s, level dB)".to_string());
    let mut i = 0;
    while i < a.bars.len() {
        let row: Vec<String> = a.bars[i..std::cmp::min(i + 6, a.bars.len())].iter().map(|b| format!("{}: {} {}", pad_start(&b.i.to_string(), 3), pad_start(&fixed(b.t, 2), 6), pad_start(&jsnum(b.rms_db), 6))).collect();
        o.push(format!("    {}", row.join("   ")));
        i += 6;
    }
    o.join("\n")
}

// ------------------------------------------------------------------------------------ the job
pub struct AnalyzeOptsIn { pub bpm: Option<f64>, pub downbeat_s: Option<f64> }
pub fn analyze_file(path: &str, o: &AnalyzeOptsIn) -> Result<Analysis, String> {
    let (l, r) = crate::mix::decode(path, crate::mix::SR)?;
    analyze_track(&l, &r, crate::mix::SR, &AnalyzeOpts { bpm: o.bpm, bpm_range: None, beats_per_bar: None, downbeat_s: o.downbeat_s })
}
pub struct CutRequest { pub audio: String, pub segs: Option<String>, pub segs_file: Option<String>, pub bars: Option<String>, pub film: Option<String>, pub film_s: Option<f64>, pub fade_out_s: Option<f64>, pub end_tol_s: Option<f64>, pub xfade_ms: Option<f64>, pub bpm: Option<f64>, pub downbeat_s: Option<f64>, pub out: String }
pub struct CutOutput { pub out: String, pub cut_json: String, pub length_s: f64, pub wav_s: f64, pub ok: bool, pub report: String }
/// A film's length in seconds, from the film file itself: its shots' end frames and its fps.
pub fn film_seconds(path: &str) -> Result<f64, String> {
    let (_, fps, frames) = crate::cues::film_sheet(path, None)?;
    if frames <= 0 { return Err(format!("{path} has no shots, so it has no length")); }
    Ok(frames as f64 / fps)
}
pub fn cut_file(req: &CutRequest) -> Result<CutOutput, String> {
    let (l, r) = crate::mix::decode(&req.audio, crate::mix::SR)?;
    let a = analyze_track(&l, &r, crate::mix::SR, &AnalyzeOpts { bpm: req.bpm, bpm_range: None, beats_per_bar: None, downbeat_s: req.downbeat_s })?;
    // exactly one of --segs, --segs-file, --bars, as the JavaScript insists
    let given = [req.segs.is_some(), req.segs_file.is_some(), req.bars.is_some()].iter().filter(|b| **b).count();
    if given != 1 { return Err("cut wants exactly one of --segs, --segs-file or --bars".into()); }
    let text = match (&req.segs_file, &req.bars, &req.segs) {
        (Some(f), _, _) => std::fs::read_to_string(f).map_err(|e| format!("cannot read {f}: {e}"))?,
        (_, Some(b), _) => format!("bars {b}"),
        (_, _, Some(s)) => s.clone(),
        _ => unreachable!(),
    };
    let segs = parse_segs(&text, Some(&a))?;
    let film_s = match (&req.film, req.film_s) {
        (Some(f), _) => Some(film_seconds(f)?),
        (None, s) => s,
    };
    let plan = plan_cut(&a, &segs, &PlanOpts { film_s, bar_tol_ms: None, fade_out_s: req.fade_out_s, end_tol_s: req.end_tol_s });
    let mut o: Vec<String> = Vec::new();
    o.push(format!("CUT  {}  ({} bpm, bar {} s, last note {} s)", req.audio, jsnum(a.bpm), jsnum(a.bar_s), jsnum(a.last_sound_s)));
    for (i, s) in plan.segs.iter().enumerate() {
        o.push(format!("  {}. {}-{} s  ({} s, {} bars)", pad_start(&(i + 1).to_string(), 2), jsnum(s.from), jsnum(s.to), fixed(s.to - s.from, 2), fixed((s.to - s.from) / a.bar_s, 2)));
    }
    o.push(format!("  edit length {} s; joins at {}", jsnum(plan.length_s), if plan.joins.is_empty() { "none".to_string() } else { plan.joins.iter().map(|j| fixed(j.at_s, 2)).collect::<Vec<String>>().join(", ") }));
    for w in &plan.warnings { o.push(format!("  WARN  {w}")); }
    for e in &plan.errors { o.push(format!("  FAIL  {e}")); }
    let report = o.join("\n");
    if !plan.errors.is_empty() { return Ok(CutOutput { out: req.out.clone(), cut_json: String::new(), length_s: plan.length_s, wav_s: 0.0, ok: false, report }); }
    let (ol, or) = render_cut(&l, &r, crate::mix::SR, &plan.segs, req.xfade_ms.unwrap_or(12.0), req.fade_out_s);
    crate::mix::write_wav(&req.out, &ol, &or, crate::mix::SR).map_err(|e| format!("cannot write {}: {e}", req.out))?;
    let source = std::path::absolute(&req.audio).map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|_| req.audio.clone());
    let sha = std::fs::read(&req.audio).map(|b| crate::mix::sha256_hex(&b)).unwrap_or_default();
    let cj = format!("{}.cut.json", req.out);
    std::fs::write(&cj, cut_json(&a, &plan, &source, &sha)).map_err(|e| format!("cannot write {cj}: {e}"))?;
    Ok(CutOutput { out: req.out.clone(), cut_json: cj, length_s: plan.length_s, wav_s: ol.len() as f64 / crate::mix::SR as f64, ok: true, report })
}

// ------------------------------------------------------------------------------------ the commands
const CUT_USAGE: &str = "usage: cute3d-render cut <audio> (--segs \"0:6,8:36\" | --segs-file f.txt | --bars \"0-3,4-18\") [--film <film.film> | --film-s S] [--fade-out S] [--end-tol S] [--xfade MS] [--bpm N] [--downbeat S] -o cut.wav";
const ANALYZE_USAGE: &str = "usage: cute3d-render analyze <audio> [--bpm N] [--downbeat S] [--json] [--out a.json]";
pub fn dispatch(args: &[String]) -> Option<i32> {
    match args.first().map(|s| s.as_str()) {
        Some("cut") => Some(run_cut(&args[1..])),
        Some("analyze") => Some(run_analyze(&args[1..])),
        _ => None,
    }
}
pub fn run_cut(argv: &[String]) -> i32 {
    if argv.iter().any(|a| a == "--help" || a == "-h") { println!("{CUT_USAGE}"); return 0; }
    let args = parse_args(argv);
    let out = match args.get("out") { Some(o) => o.clone(), None => { eprintln!("track: {CUT_USAGE}"); return 2; } };
    let audio = match args.pos.first() { Some(a) => a.clone(), None => { eprintln!("track: {CUT_USAGE}"); return 2; } };
    let req = match (args.num("bpm"), args.num("downbeat"), args.num("film-s"), args.num("fade-out"), args.num("end-tol"), args.num("xfade")) {
        (Ok(bpm), Ok(downbeat_s), Ok(film_s), Ok(fade_out_s), Ok(end_tol_s), Ok(xfade_ms)) => CutRequest {
            audio, segs: args.get("segs").cloned(), segs_file: args.get("segs-file").cloned(), bars: args.get("bars").cloned(),
            film: args.get("film").cloned(), film_s, fade_out_s, end_tol_s, xfade_ms, bpm, downbeat_s, out,
        },
        (a, b, c, d, e, f) => {
            for r in [a, b, c, d, e, f] { if let Err(m) = r { eprintln!("track: {m}"); return 2; } }
            unreachable!()
        }
    };
    match cut_file(&req) {
        Err(e) => { eprintln!("track: {e}"); 2 }
        Ok(o) => {
            println!("{}", o.report);
            if !o.ok { println!("VERDICT: REFUSED (nothing written)"); return 1; }
            println!("wrote {} ({} s) and {} (the edit's downbeats, for trackGrid)\nVERDICT: PASS", o.out, fixed(o.wav_s, 3), o.cut_json);
            0
        }
    }
}
pub fn run_analyze(argv: &[String]) -> i32 {
    if argv.iter().any(|a| a == "--help" || a == "-h") { println!("{ANALYZE_USAGE}"); return 0; }
    let args = parse_args(argv);
    let audio = match args.pos.first() { Some(a) => a.clone(), None => { eprintln!("track: {ANALYZE_USAGE}"); return 2; } };
    let (bpm, downbeat_s) = match (args.num("bpm"), args.num("downbeat")) {
        (Ok(b), Ok(d)) => (b, d),
        (a, b) => { for r in [a, b] { if let Err(m) = r { eprintln!("track: {m}"); return 2; } } unreachable!() }
    };
    match analyze_file(&audio, &AnalyzeOptsIn { bpm, downbeat_s }) {
        Err(e) => { eprintln!("track: {e}"); 2 }
        Ok(a) => {
            let json = analysis_json(&a);
            if let Some(o) = args.get("out") {
                if let Err(e) = std::fs::write(o, &json) { eprintln!("track: cannot write {o}: {e}"); return 2; }
            }
            if args.flags.contains_key("json") { print!("{json}"); } else { println!("{}", fmt_analysis(&a, &audio)); }
            0
        }
    }
}
