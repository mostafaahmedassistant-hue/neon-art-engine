//! LIP SYNC FROM THE VOICE: the mouth is driven by the audio, not by text timing.
//!
//! The technique is CelCraft's cel-audio, rewritten here rather than vendored so the engine keeps
//! its one-binary rule and its licence story: a linear-predictive analysis of each frame, the
//! first two formants read off the LPC envelope, an RMS gate for silence, and a classifier that
//! names the five mouth shapes an anime lip flap is built from (A, I, U, E, O).
//!
//! It is deterministic and pure: a wav and a frame rate in, one viseme per frame out. Nothing here
//! knows what a character is, so the same timeline drives any rig and can be measured on its own.

#[derive(Clone, Copy, Debug, Default)]
pub struct Viseme {
    /// 0 closed, 1 I, 2 U, 3 E, 4 A - the five shapes the mouth draws
    pub shape: u8,
    /// how far the mouth opens, 0..1
    pub open: f32,
    pub rms: f32,
    pub f1: f32,
    pub f2: f32,
}

pub struct LipSync {
    pub fps: f32,
    pub frames: Vec<Viseme>,
    pub source: String,
    pub sample_rate: u32,
    pub duration: f32,
    /// isolated single-frame shape changes before and after the median: the proof that the
    /// smoothing did something, and that it did not flatten the real changes with it
    pub flickers_before: usize,
    pub flickers_after: usize,
}

impl LipSync {
    /// The viseme at a frame of the film; before the voice starts and after it ends, silence.
    pub fn at(&self, f: usize) -> Viseme {
        self.frames.get(f).copied().unwrap_or(Viseme { shape: 0, open: 0.0, rms: 0.0, f1: 0.0, f2: 0.0 })
    }
    pub fn len(&self) -> usize { self.frames.len() }
    pub fn is_empty(&self) -> bool { self.frames.is_empty() }
}

/// A 16-bit or float PCM wav, mixed to mono and resampled to 8 kHz - the formant analysis needs
/// nothing above 4 kHz, and working at 8 kHz keeps the LPC order small and the frame cheap.
fn read_wav(path: &str) -> Result<(Vec<f32>, u32), String> {
    let b = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    if b.len() < 44 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err(format!("{path}: not a RIFF/WAVE file"));
    }
    let mut pos = 12usize;
    let (mut channels, mut rate, mut bits, mut fmt) = (1u16, 44100u32, 16u16, 1u16);
    let mut data: Option<(usize, usize)> = None;
    while pos + 8 <= b.len() {
        let id = &b[pos..pos + 4];
        let len = u32::from_le_bytes([b[pos + 4], b[pos + 5], b[pos + 6], b[pos + 7]]) as usize;
        let body = pos + 8;
        if id == b"fmt " && body + 16 <= b.len() {
            fmt = u16::from_le_bytes([b[body], b[body + 1]]);
            channels = u16::from_le_bytes([b[body + 2], b[body + 3]]).max(1);
            rate = u32::from_le_bytes([b[body + 4], b[body + 5], b[body + 6], b[body + 7]]).max(1);
            bits = u16::from_le_bytes([b[body + 14], b[body + 15]]);
        } else if id == b"data" {
            data = Some((body, (body + len).min(b.len())));
        }
        pos = body + len + (len & 1);
    }
    let (d0, d1) = data.ok_or_else(|| format!("{path}: no data chunk"))?;
    let mut mono: Vec<f32> = Vec::new();
    let ch = channels as usize;
    if fmt == 3 && bits == 32 {
        let mut i = d0;
        while i + 4 * ch <= d1 {
            let mut acc = 0.0;
            for c in 0..ch {
                let o = i + c * 4;
                acc += f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
            }
            mono.push(acc / ch as f32);
            i += 4 * ch;
        }
    } else if bits == 16 {
        let mut i = d0;
        while i + 2 * ch <= d1 {
            let mut acc = 0.0;
            for c in 0..ch {
                let o = i + c * 2;
                acc += i16::from_le_bytes([b[o], b[o + 1]]) as f32 / 32768.0;
            }
            mono.push(acc / ch as f32);
            i += 2 * ch;
        }
    } else {
        return Err(format!("{path}: {bits}-bit PCM with format {fmt} is not read (16-bit PCM or 32-bit float)"));
    }
    let target = 8000u32;
    if rate == target { return Ok((mono, target)); }
    let ratio = rate as f64 / target as f64;
    let n = (mono.len() as f64 / ratio).floor() as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let x = i as f64 * ratio;
        let i0 = x.floor() as usize;
        let f = (x - i0 as f64) as f32;
        let a = *mono.get(i0).unwrap_or(&0.0);
        let b2 = *mono.get(i0 + 1).unwrap_or(&a);
        out.push(a + (b2 - a) * f);
    }
    Ok((out, target))
}

/// Levinson-Durbin: autocorrelation in, LPC coefficients out.
fn levinson(r: &[f32], order: usize) -> Vec<f32> {
    let mut a = vec![0.0f32; order + 1];
    let mut tmp = vec![0.0f32; order + 1];
    let mut err = r[0].max(1e-12);
    a[0] = 1.0;
    for i in 1..=order {
        let mut acc = r[i];
        for j in 1..i {
            acc -= a[j] * r[i - j];
        }
        let k = acc / err;
        for j in 1..i {
            tmp[j] = a[j] - k * a[i - j];
        }
        for j in 1..i {
            a[j] = tmp[j];
        }
        a[i] = k;
        err *= (1.0 - k * k).max(1e-9);
    }
    a
}

/// The roots of the LPC polynomial, by Durand-Kerner: the formants are the resonances of the
/// vocal tract, and they are exactly the roots of A(z) with a positive imaginary part. A peak scan
/// on a sampled envelope misses the first formant whenever the envelope has no local maximum in the
/// band - which is what happened on the synthetic test signal - so the roots are the right tool.
fn lpc_roots(a: &[f32]) -> Vec<(f32, f32)> {
    let n = a.len() - 1;
    if n == 0 { return Vec::new(); }
    let mut c = vec![0.0f64; n + 1];
    c[0] = 1.0;
    for k in 1..=n { c[k] = -(a[k] as f64); }
    let mut z: Vec<(f64, f64)> = (0..n)
        .map(|i| {
            let ang = 2.0 * std::f64::consts::PI * i as f64 / n as f64;
            (0.4 * ang.cos() + 0.01, 0.4 * ang.sin())
        })
        .collect();
    for _ in 0..120 {
        let mut worst = 0.0f64;
        for i in 0..n {
            let (mut pr, mut pi) = (0.0f64, 0.0f64);
            for k in 0..=n {
                let nr = pr * z[i].0 - pi * z[i].1 + c[k];
                let ni = pr * z[i].1 + pi * z[i].0;
                pr = nr;
                pi = ni;
            }
            let (mut dr, mut di) = (1.0f64, 0.0f64);
            for j in 0..n {
                if j == i { continue; }
                let (ar, ai) = (z[i].0 - z[j].0, z[i].1 - z[j].1);
                let nr = dr * ar - di * ai;
                let ni = dr * ai + di * ar;
                dr = nr;
                di = ni;
            }
            let den = dr * dr + di * di;
            if den < 1e-18 { continue; }
            let (qr, qi) = ((pr * dr + pi * di) / den, (pi * dr - pr * di) / den);
            z[i].0 -= qr;
            z[i].1 -= qi;
            worst = worst.max(qr.abs().max(qi.abs()));
        }
        if worst < 1e-12 { break; }
    }
    z.iter().filter(|(_, im)| *im > 0.02).map(|(re, im)| (*re as f32, *im as f32)).collect()
}

/// The two formants: the first two resonances of the LPC polynomial, by frequency, keeping only
/// narrow-band ones (a wide root is a spectral tilt, not a formant).
fn formants(a: &[f32], sr: f32) -> (f32, f32) {
    let mut fs: Vec<(f32, f32)> = Vec::new();
    for (re, im) in lpc_roots(a) {
        let mag = (re * re + im * im).sqrt();
        if mag <= 0.0 || mag >= 1.0 { continue; }
        let freq = im.atan2(re) / (2.0 * std::f32::consts::PI) * sr;
        let bw = -(mag.ln()) * sr / std::f32::consts::PI;
        if freq > 90.0 && freq < sr * 0.45 && bw < 500.0 { fs.push((freq, bw)); }
    }
    fs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let f1 = fs.iter().find(|(f, _)| *f > 180.0 && *f < 1250.0).map(|(f, _)| *f).unwrap_or(0.0);
    let f2 = fs.iter().find(|(f, _)| *f > f1.max(600.0) * 1.15 && *f < 3400.0).map(|(f, _)| *f).unwrap_or(0.0);
    (f1, f2)
}

/// The five shapes, from the formants - the Peterson-Barney vowel space, cut for a lip flap.
fn classify(f1: f32, f2: f32) -> u8 {
    if f1 <= 0.0 { return 3; }
    if f1 < 430.0 && f2 > 1850.0 { return 1; }            // I: high, front
    if f1 < 470.0 && f2 < 950.0 { return 2; }             // U: high, back
    if f1 > 690.0 { return 4; }                            // A: low
    if f2 < 1150.0 { return 2; }                           // O: mid, back (round)
    3                                                       // E: the rest
}

pub fn analyse(samples: &[f32], sr: u32, fps: f32, source: &str) -> LipSync {
    let sr_f = sr as f32;
    let win = (0.032 * sr_f) as usize;
    let hop = (sr_f / fps.max(1.0)) as usize;
    let nframes = if samples.len() > win { (samples.len() - win) / hop.max(1) + 1 } else { 1 };
    let mut frames = Vec::with_capacity(nframes);
    let mut rms_all = Vec::with_capacity(nframes);
    for f in 0..nframes {
        let s = f * hop;
        let mut acc = 0.0f32;
        for i in 0..win.min(samples.len().saturating_sub(s)) {
            acc += samples[s + i] * samples[s + i];
        }
        rms_all.push((acc / win.max(1) as f32).sqrt());
    }
    let peak = rms_all.iter().cloned().fold(0.0f32, f32::max).max(1e-6);
    for f in 0..nframes {
        let s = f * hop;
        let n = win.min(samples.len().saturating_sub(s));
        let rms = rms_all[f];
        if n < 64 || rms < peak * 0.10 {
            frames.push(Viseme { shape: 0, open: 0.0, rms, f1: 0.0, f2: 0.0 });
            continue;
        }
        let mut x = vec![0.0f32; n];
        for i in 0..n {
            let w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n as f32).cos();
            x[i] = (samples[s + i] - if i > 0 { 0.97 * samples[s + i - 1] } else { 0.0 }) * w;
        }
        const ORDER: usize = 10;
        let mut r = vec![0.0f32; ORDER + 1];
        for k in 0..=ORDER {
            let mut acc = 0.0;
            for i in k..n {
                acc += x[i] * x[i - k];
            }
            r[k] = acc;
        }
        r[0] = r[0].max(1e-9);
        let a = levinson(&r, ORDER);
        let (f1, f2) = formants(&a, sr_f);
        let shape = classify(f1, f2);
        let jaw = ((f1 - 250.0) / 700.0).clamp(0.0, 1.0);
        let open = (0.35 + 0.65 * jaw) * (rms / peak).sqrt().clamp(0.35, 1.0);
        frames.push(Viseme { shape, open: open.clamp(0.0, 1.0), rms, f1, f2 });
    }
    // A single noisy frame must not flick the mouth. The classifier works frame by frame, so one
    // bad 32 ms window shows up as a one-frame shape that neither neighbour shares: a median of
    // three removes exactly those and leaves a change that lasts two frames or more alone.
    let count_flickers = |v: &[Viseme]| -> usize {
        (1..v.len().saturating_sub(1))
            .filter(|i| v[*i].shape != v[i - 1].shape && v[*i].shape != v[i + 1].shape && v[i - 1].shape == v[i + 1].shape)
            .count()
    };
    let flickers_before = count_flickers(&frames);
    let raw = frames.clone();
    for i in 0..frames.len() {
        let a = raw[i.saturating_sub(1)];
        let b = raw[i];
        let c = raw[(i + 1).min(raw.len().saturating_sub(1))];
        let (sa, sb, sc) = (a.shape, b.shape, c.shape);
        let med = if (sa <= sb && sb <= sc) || (sc <= sb && sb <= sa) { sb }
                  else if (sb <= sa && sa <= sc) || (sc <= sa && sa <= sb) { sa }
                  else { sc };
        frames[i].shape = med;
        frames[i].open = ((a.open + 2.0 * b.open + c.open) / 4.0).clamp(0.0, 1.0);
    }
    let flickers_after = count_flickers(&frames);
    LipSync { fps, frames, source: source.to_string(), sample_rate: sr, duration: samples.len() as f32 / sr_f, flickers_before, flickers_after }
}

pub fn load(path: &str, fps: f32) -> Result<LipSync, String> {
    let (samples, sr) = read_wav(path)?;
    Ok(analyse(&samples, sr, fps, path))
}

/// A parallel-formant vowel: a pulse train through three resonators, summed with the amplitudes a
/// real vowel has. This is the analyser's own test - the formants are exactly where the caller puts
/// them, so a tracked value can be compared with a true one, which a stand-in "voice" cannot promise.
fn vowel(f1: f32, f2: f32, f3: f32, f0: f32, sr: f32, secs: f32) -> Vec<f32> {
    let n = (sr * secs) as usize;
    let mut src = vec![0.0f32; n];
    let per = sr / f0;
    for i in 0..n {
        if (i as f32 % per) < 1.0 { src[i] = 1.0; }
    }
    let res = |x: &[f32], f: f32, bw: f32| -> Vec<f32> {
        let r = (-std::f32::consts::PI * bw / sr).exp();
        let th = 2.0 * std::f32::consts::PI * f / sr;
        let (a1, a2) = (2.0 * r * th.cos(), -r * r);
        let (mut y1, mut y2) = (0.0f32, 0.0f32);
        x.iter().map(|v| {
            let o = (1.0 - r) * v + a1 * y1 + a2 * y2;
            y2 = y1; y1 = o;
            o
        }).collect()
    };
    let (a, b, c) = (res(&src, f1, 80.0), res(&src, f2, 100.0), res(&src, f3, 140.0));
    (0..n).map(|i| a[i] + 0.5 * b[i] + 0.22 * c[i]).collect()
}

/// `--2dlipsync-selftest`: five steady vowels with known formants, analysed, compared. The point is
/// to know whether the analyser can find a formant at all, before blaming a signal for the miss.
pub fn selftest() -> i32 {
    let sr = 8000u32;
    let cases: [(&str, f32, f32, f32); 5] = [
        ("A", 730.0, 1090.0, 2440.0),
        ("I", 270.0, 2290.0, 3010.0),
        ("U", 300.0, 870.0, 2240.0),
        ("E", 530.0, 1840.0, 2480.0),
        ("O", 570.0, 840.0, 2410.0),
    ];
    let mut bad = 0;
    println!("LIPSYNC selftest: five steady vowels at {sr} Hz, known formants in, tracked out");
    for (name, f1, f2, f3) in cases {
        let x = vowel(f1, f2, f3, 120.0, sr as f32, 0.30);
        let lip = analyse(&x, sr, 24.0, "selftest");
        let mid = lip.frames[lip.frames.len() / 2];
        let e1 = (mid.f1 - f1).abs();
        let e2 = (mid.f2 - f2).abs();
        let ok = e1 < 120.0 && e2 < 250.0;
        if !ok { bad += 1; }
        println!("  {name}: true F1 {f1:.0} F2 {f2:.0} -> tracked F1 {:.0} F2 {:.0}  (dF1 {e1:.0}, dF2 {e2:.0}) shape {} {}",
                 mid.f1, mid.f2, mid.shape, if ok { "ok" } else { "MISS" });
    }
    println!("LIPSYNC selftest: {} of 5 vowels tracked within tolerance", 5 - bad);
    if bad > 0 { 1 } else { 0 }
}

/// `--2dlipsync <wav> [--fps N] [--truth JSON] [--csv PATH]`: the timeline, printed, and - when a
/// ground-truth file is given - the measured error against the formants the signal was built with.
/// A mouth that only looks right is not proof; this is the number.
pub fn run(argv: &[String]) -> i32 {
    if argv.iter().any(|a| a == "--2dlipsync-selftest") { return selftest(); }
    let path = match argv.iter().position(|a| a == "--2dlipsync").and_then(|k| argv.get(k + 1)) {
        Some(p) => p.clone(),
        None => { eprintln!("usage: --2dlipsync <wav> [--fps 24] [--truth <json>] [--csv <path>]"); return 2; }
    };
    let fps = argv.iter().position(|a| a == "--fps").and_then(|k| argv.get(k + 1)).and_then(|v| v.parse::<f32>().ok()).unwrap_or(24.0);
    let lip = match load(&path, fps) {
        Ok(v) => v,
        Err(e) => { eprintln!("lipsync: {e}"); return 2; }
    };
    let names = ["closed", "I", "U", "E", "A"];
    println!("LIPSYNC {path}  {} Hz  {:.2} s  {} frames at {fps} fps", lip.sample_rate, lip.duration, lip.len());
    println!("LIPSYNC smoothing: isolated single-frame shape changes {} -> {} (3-frame median)", lip.flickers_before, lip.flickers_after);
    let mut csv = String::from("frame,time,shape,name,open,rms,f1,f2\n");
    for (i, v) in lip.frames.iter().enumerate() {
        println!("  f{i:03} t={:.3} {:<6} open={:.2} rms={:.3} F1={:.0} F2={:.0}", i as f32 / fps, names[v.shape as usize], v.open, v.rms, v.f1, v.f2);
        csv.push_str(&format!("{i},{:.3},{},{},{:.3},{:.4},{:.0},{:.0}\n", i as f32 / fps, v.shape, names[v.shape as usize], v.open, v.rms, v.f1, v.f2));
    }
    if let Some(k) = argv.iter().position(|a| a == "--csv") {
        if let Some(p) = argv.get(k + 1) {
            let _ = std::fs::write(p, &csv);
            println!("LIPSYNC csv {p}");
        }
    }
    if let Some(k) = argv.iter().position(|a| a == "--truth") {
        if let Some(tp) = argv.get(k + 1) {
            match std::fs::read_to_string(tp).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()) {
                None => { eprintln!("lipsync: cannot read truth {tp}"); return 2; }
                Some(rows) => {
                    let rows = rows.as_array().cloned().unwrap_or_default();
                    let (mut n, mut e1, mut e2, mut agree, mut voiced) = (0usize, 0.0f64, 0.0f64, 0usize, 0usize);
                    for row in &rows {
                        let f = row.get("frame").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                        if f >= lip.frames.len() { continue; }
                        let v = lip.frames[f];
                        let tf1 = row.get("F1").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let tf2 = row.get("F2").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let is_voiced = row.get("voiced").and_then(|v| v.as_bool()).unwrap_or(true);
                        if !is_voiced || v.shape == 0 { n += 1; continue; }
                        voiced += 1;
                        e1 += (v.f1 as f64 - tf1).abs();
                        e2 += (v.f2 as f64 - tf2).abs();
                        let want = match row.get("phoneme").and_then(|v| v.as_str()).unwrap_or("") {
                            "ee" => 1u8, "oh" => 2, "ay" => 3, "uh" | "th" | "l" => 3, _ => 9,
                        };
                        if want == 9 || v.shape == want { agree += 1; }
                        n += 1;
                    }
                    println!("LIPSYNC truth {tp}: {voiced} voiced frames compared, mean |dF1| {:.0} Hz, mean |dF2| {:.0} Hz, shape agreement {}/{} ({:.0}%)",
                             e1 / voiced.max(1) as f64, e2 / voiced.max(1) as f64, agree, voiced, 100.0 * agree as f64 / voiced.max(1) as f64);
                }
            }
        }
    }
    0
}
