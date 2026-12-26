//! THE DELIVERED FILE'S SOUND, MEASURED: `tools/track.mjs check` as a subcommand.
//!
//! What a delivered film's mix has to pass, measured on the exact file that ships: integrated
//! loudness near the target, true peak at or under the ceiling AFTER encoding (AAC adds peak), and the
//! film's shape - the sound starts with the picture, never drops out mid-film, and does not stop before
//! the picture does. A silence the film means is declared in the `quiet` array of the `mix.json` beside
//! the file and is not a fault.
//!
//! Parity: `tools/track.mjs check` is the reference. Same file, same options, the same rows, the same
//! verdict and the same exit code. The two fix hints still name the engine's command because the
//! reference does; when `master` lands here they will name this binary instead, and that is a
//! deliberate difference to record then, not now.
//!
//! Exit: 0 PASS, 1 FAIL, 2 bad input (the reference's own codes).

use std::io::Write;
use std::process::Command;

const SR: usize = 48000;

/// The film's shape, in the reference's own numbers: 100 ms blocks judged against the mix's own body
/// level, so a quiet film and a loud one are judged alike.
struct Shape { first_s: f64, hole_s: f64, end_s: f64, quiet_db: f64, body_db: f64 }
const SHAPE: Shape = Shape { first_s: 0.5, hole_s: 0.25, end_s: 0.5, quiet_db: 30.0, body_db: 20.0 };

pub fn dispatch(args: &[String]) -> Option<i32> {
    match args.first().map(|s| s.as_str()) {
        Some("check") => Some(run(&args[1..])),
        _ => None,
    }
}

const USAGE: &str = "usage: cute3d-render check <file.mp4|wav> [--film-s S] [--fps N] [--lufs -14] [--tp -1] [--quiet-from F] [--json]";

fn die(msg: &str, code: i32) -> i32 {
    eprintln!("track: {msg}");
    code
}

fn opt(argv: &[String], k: &str) -> Option<String> {
    argv.iter().position(|a| a == k).and_then(|i| argv.get(i + 1)).cloned()
}

fn num(v: Option<String>, name: &str) -> Result<Option<f64>, String> {
    match v {
        None => Ok(None),
        Some(s) => s.parse::<f64>().map(Some).map_err(|_| format!("--{name} wants a number, got \"{s}\"")),
    }
}

struct Probe { video: Option<f64>, fps: f64, duration: f64, audio: bool }

fn probe(file: &str) -> Result<Probe, String> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "stream=codec_type,duration,avg_frame_rate:format=duration", "-of", "json", file])
        .output()
        .map_err(|e| format!("ffprobe: {e}"))?;
    if !out.status.success() { return Err(format!("ffprobe could not read {file}")); }
    let j: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| format!("ffprobe json: {e}"))?;
    let streams = j.get("streams").and_then(|s| s.as_array()).cloned().unwrap_or_default();
    let fmt_dur = j.pointer("/format/duration").and_then(|d| d.as_str()).and_then(|d| d.parse::<f64>().ok()).unwrap_or(0.0);
    let mut video = None;
    let mut fps = 0.0;
    let mut audio = false;
    for s in &streams {
        match s.get("codec_type").and_then(|c| c.as_str()) {
            Some("video") => {
                let d = s.get("duration").and_then(|d| d.as_str()).and_then(|d| d.parse::<f64>().ok()).unwrap_or(fmt_dur);
                video = Some(d);
                if let Some(r) = s.get("avg_frame_rate").and_then(|r| r.as_str()) {
                    if let Some((a, b)) = r.split_once('/') {
                        let (a, b) = (a.parse::<f64>().unwrap_or(0.0), b.parse::<f64>().unwrap_or(0.0));
                        if b != 0.0 { fps = a / b; }
                    }
                }
            }
            Some("audio") => audio = true,
            _ => {}
        }
    }
    Ok(Probe { video, fps, duration: fmt_dur, audio })
}

/// The file as two channels of f32 at 48 kHz, exactly as the reference decodes it.
fn decode(file: &str) -> Result<(Vec<f32>, Vec<f32>), String> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i", file, "-vn", "-f", "f32le", "-acodec", "pcm_f32le", "-ac", "2", "-ar", "48000", "pipe:1"])
        .output()
        .map_err(|e| format!("ffmpeg: {e}"))?;
    if !out.status.success() { return Err(format!("ffmpeg could not decode {file}")); }
    let b = &out.stdout;
    let n = b.len() / 4;
    let mut l = Vec::with_capacity(n / 2);
    let mut r = Vec::with_capacity(n / 2);
    let mut i = 0;
    while i + 1 < n {
        let a = f32::from_le_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]]);
        let c = f32::from_le_bytes([b[(i + 1) * 4], b[(i + 1) * 4 + 1], b[(i + 1) * 4 + 2], b[(i + 1) * 4 + 3]]);
        l.push(a);
        r.push(c);
        i += 2;
    }
    Ok((l, r))
}

/// ffmpeg's own EBU R128 reading of the file: integrated loudness and true peak, as the platform
/// measures them. The numbers are kept as the strings ffmpeg printed, because the reference prints
/// what it parsed.
/// The file's duration, from ffprobe: what the refusal above compares against the picture.
pub fn duration_of(file: &str) -> Option<f64> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "format=duration", "-of", "default=nw=1:nk=1", file])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse::<f64>().ok()
}

pub fn ebur_of(file: &str) -> Result<(f64, f64, String, String), String> {
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-nostats", "-i", file, "-vn", "-af", "ebur128=peak=true", "-f", "null", "-"])
        .output()
        .map_err(|e| format!("ffmpeg: {e}"))?;
    let err = String::from_utf8_lossy(&out.stderr).to_string();
    let s = match err.rfind("Summary:") { Some(i) => &err[i..], None => return Err(format!("could not meter {file}: {}", &err[err.len().saturating_sub(300)..])) };
    let grab = |key: &str, unit: &str| -> Option<String> {
        for line in s.lines() {
            let t = line.trim_start();
            if let Some(rest) = t.strip_prefix(key) {
                let rest = rest.trim_start();
                let v = rest.split_whitespace().next().unwrap_or("");
                if rest.trim_start().get(v.len()..).map(|x| x.trim_start().starts_with(unit)).unwrap_or(false) {
                    return Some(v.to_string());
                }
            }
        }
        None
    };
    let iv = grab("I:", "LUFS").ok_or_else(|| format!("could not meter {file}: no integrated loudness"))?;
    let pv = grab("Peak:", "dBFS").ok_or_else(|| format!("could not meter {file}: no true peak"))?;
    let i: f64 = if iv == "-inf" { f64::NEG_INFINITY } else { iv.parse().map_err(|_| format!("could not meter {file}: I {iv}"))? };
    let p: f64 = if pv == "-inf" { f64::NEG_INFINITY } else { pv.parse().map_err(|_| format!("could not meter {file}: peak {pv}"))? };
    Ok((i, p, iv, pv))
}

struct Problem { kind: &'static str, msg: String }

struct ShapeOut { body: f64, problems: Vec<Problem>, first_s: f64, end_s: f64, hole_s: f64 }

fn fmt_time(s: f64) -> String {
    let m = (s / 60.0).floor();
    let rest = s % 60.0;
    format!("{}:{:0>4.1}", m as i64, rest)
}

/// `tools/filmshape.mjs`, transcribed: 100 ms blocks against the mix's own body level.
fn film_shape(l: &[f32], r: &[f32], fps: f64, quiet: &[(f64, f64)]) -> ShapeOut {
    let b = SR / 10;
    let nb = l.len() / b;
    let mut lv = vec![0f64; nb];
    for k in 0..nb {
        let mut s = 0f64;
        for i in (k * b)..((k + 1) * b) { s += (l[i] as f64) * (l[i] as f64) + (r[i] as f64) * (r[i] as f64); }
        lv[k] = 10.0 * (s / (2.0 * b as f64) + 1e-20).log10();
    }
    let mut active: Vec<f64> = lv.iter().cloned().filter(|v| *v > -70.0).collect();
    active.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let body = if active.is_empty() { f64::NEG_INFINITY } else { active[active.len() / 2] };
    let q: Vec<(f64, f64)> = quiet.iter().map(|(a, b)| (a / fps, b / fps)).collect();
    let declared = |t0: f64, t1: f64| q.iter().any(|(a, b)| *a <= t0 + 0.05 && *b >= t1 - 0.05);
    let silent = |k: usize| lv[k] < body - SHAPE.quiet_db;
    if !body.is_finite() {
        return ShapeOut { body, problems: vec![Problem { kind: "silent", msg: "the whole film is silent".into() }], first_s: f64::NAN, end_s: f64::NAN, hole_s: 0.0 };
    }
    let mut problems = Vec::new();
    let mut first = 0usize;
    while first < nb && lv[first] < body - SHAPE.body_db { first += 1; }
    let first_s = first as f64 / 10.0;
    if first_s > SHAPE.first_s && !declared(0.0, first_s) {
        problems.push(Problem { kind: "late start", msg: format!("nothing reaches body level until {}", fmt_time(first_s)) });
    }
    let mut last = nb as i64 - 1;
    while last >= 0 && silent(last as usize) { last -= 1; }
    let end_s = (nb as i64 - 1 - last) as f64 / 10.0;
    if end_s > SHAPE.end_s && !declared((last + 1) as f64 / 10.0, nb as f64 / 10.0) {
        problems.push(Problem { kind: "dead end", msg: format!("the sound stops at {} and the picture runs {:.1} s more", fmt_time((last + 1) as f64 / 10.0), end_s) });
    }
    let mut hole_s = 0f64;
    let mut k = first as i64;
    while k <= last {
        if !silent(k as usize) { k += 1; continue; }
        let a = k;
        while k <= last && silent(k as usize) { k += 1; }
        let d = (k - a) as f64 / 10.0;
        if d > hole_s { hole_s = d; }
        if d > SHAPE.hole_s && !declared(a as f64 / 10.0, k as f64 / 10.0) {
            problems.push(Problem { kind: "hole", msg: format!("a {:.1} s hole at {}", d, fmt_time(a as f64 / 10.0)) });
        }
    }
    ShapeOut { body, problems, first_s, end_s, hole_s }
}

pub struct Row { pub ok: bool, pub label: String, pub value: String, pub fix: Option<String> }

pub fn rows_text(title: &str, rows: &[Row], verdict: &str) -> String {
    let mut s = String::new();
    s.push_str(title);
    s.push('\n');
    for r in rows {
        let st = if r.ok { "PASS" } else { "FAIL" };
        s.push_str(&format!("  {:<5} {:<28} {}", st, r.label, r.value));
        if let Some(f) = &r.fix { s.push_str(&format!("\n        fix: {f}")); }
        s.push('\n');
    }
    s.push_str(&format!("VERDICT: {verdict}\n"));
    s
}

fn json_escape(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

pub fn run(argv: &[String]) -> i32 {
    if argv.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return 0;
    }
    let takes = |a: &str| matches!(a, "--film-s" | "--fps" | "--lufs" | "--tp" | "--quiet-from");
    let file = match argv.iter().enumerate().find(|(i, a)| !a.starts_with("--") && (*i == 0 || !takes(argv[i - 1].as_str()))) {
        Some((_, a)) => a.clone(),
        None => return die(USAGE, 2),
    };
    let json = argv.iter().any(|a| a == "--json");
    match check(&file, argv) {
        Ok((rows, verdict, lufs, tp, lufs_s, tp_s)) => {
            if json {
                let mut out = String::from("{\n \"file\": \"");
                out.push_str(&json_escape(&file));
                out.push_str("\",\n \"rows\": [");
                for (i, r) in rows.iter().enumerate() {
                    if i > 0 { out.push(','); }
                    out.push_str(&format!("\n  {{\n   \"status\": \"{}\",\n   \"label\": \"{}\",\n   \"value\": \"{}\"", if r.ok { "PASS" } else { "FAIL" }, json_escape(&r.label), json_escape(&r.value)));
                    if let Some(f) = &r.fix { out.push_str(&format!(",\n   \"fix\": \"{}\"", json_escape(f))); }
                    out.push_str("\n  }");
                }
                out.push_str(&format!("\n ],\n \"verdict\": \"{verdict}\",\n \"lufs\": {},\n \"tp\": {}\n}}", fmt_num(lufs), fmt_num(tp)));
                println!("{out}");
            } else {
                let text = rows_text(&format!("TRACK CHECK  {file}"), &rows, verdict);
                print!("{text}");
                let _ = std::io::stdout().flush();
            }
            if verdict == "PASS" { 0 } else { 1 }
        }
        Err(e) => die(&e, 2),
    }
}

/// The check, with its inputs given directly: what `encode` needs after it masters, and what the
/// `check` subcommand builds from its arguments.
pub fn check_with(file: &str, film_s: Option<f64>, fps_o: Option<f64>, lufs_o: Option<f64>, tp_o: Option<f64>, quiet_from: Option<String>) -> Result<(Vec<Row>, &'static str, f64, f64, String, String), String> {
    let p = probe(file)?;
    if !p.audio { return Err(format!("{} has no audio stream", file.rsplit('/').next().unwrap_or(file))); }
    let (l, r) = decode(file)?;
    let (lufs, tp, lufs_s, tp_s) = ebur_of(file)?;
    let fps = fps_o.unwrap_or(if p.fps > 0.0 { p.fps } else { 30.0 });
    let lufs_t = lufs_o.unwrap_or(-14.0);
    let tp_t = tp_o.unwrap_or(-1.0);
    let pic_s = film_s.unwrap_or_else(|| p.video.unwrap_or(p.duration));
    let sound_s = l.len() as f64 / SR as f64;
    let mut rows: Vec<Row> = Vec::new();
    let mut add = |ok: bool, label: String, value: String, fix: Option<&str>| {
        rows.push(Row { ok, label, value, fix: if ok { None } else { fix.map(|f| f.to_string()) } });
    };
    add(
        (lufs - lufs_t).abs() <= 1.0,
        "integrated loudness".into(),
        format!("{} LUFS (target {})", fmt_num(lufs), fmt_num(lufs_t)),
        Some(&format!("re-master to {} LUFS: node tools/track.mjs master <picture> <mix.wav> -o <out>", fmt_num(lufs_t))),
    );
    add(
        tp <= tp_t,
        "true peak after encoding".into(),
        format!("{} dBTP (ceiling {})", fmt_num(tp), fmt_num(tp_t)),
        Some("AAC adds about 3 dB of peak: master again (track.mjs master lowers the limiter until the ENCODED file passes)"),
    );
    let quiet = quiet_from_paths(file, quiet_from)?;
    let quiet_frames: Vec<(f64, f64)> = quiet.iter().map(|(a, b)| (*a * fps, *b * fps)).collect();
    let shape = film_shape(&l, &r, fps, &quiet_frames);
    if shape.problems.is_empty() {
        add(true, "sound shape".into(), format!("starts {:.1} s, longest hole {:.1} s, ends {:.1} s before the picture", shape.first_s, shape.hole_s, shape.end_s), None);
    } else {
        for pr in &shape.problems {
            let fix = if pr.kind == "dead end" {
                "the music ends before the picture: extend the outro by whole bars (track.mjs cut --film-s), or end the picture on the music's last note"
            } else {
                "declare a designed silence in meta.quiet, or fill it"
            };
            add(false, format!("sound shape: {}", pr.kind), pr.msg.clone(), Some(fix));
        }
    }
    if p.video.is_some() || film_s.is_some() {
        add(sound_s >= pic_s - 0.1, "sound covers the picture".into(), format!("{:.2} s of sound for {:.2} s of picture", sound_s, pic_s), Some("the audio stream is shorter than the picture: rebuild the mix at the film's length"));
    }
    let verdict = if rows.iter().any(|r| !r.ok) { "FAIL" } else { "PASS" };
    Ok((rows, verdict, lufs, tp, lufs_s, tp_s))
}

fn check(file: &str, argv: &[String]) -> Result<(Vec<Row>, &'static str, f64, f64, String, String), String> {
    let opt_s = |k: &str| opt(argv, k);
    let fps = num(opt_s("--fps"), "fps")?;
    let lufs = num(opt_s("--lufs"), "lufs")?;
    let tp = num(opt_s("--tp"), "tp")?;
    let film_s = num(opt_s("--film-s"), "film-s")?;
    check_with(file, film_s, fps, lufs, tp, opt_s("--quiet-from"))
}

pub fn fmt_num(v: f64) -> String {
    if v.is_infinite() { return if v > 0.0 { "Infinity".into() } else { "-Infinity".into() }; }
    if v.fract() == 0.0 { format!("{}", v as i64) } else { format!("{v}") }
}

/// The `quiet` array of the `mix.json` (or `cut.json`) beside the file: designed silences, in frames.
fn quiet_from_paths(file: &str, explicit: Option<String>) -> Result<Vec<(f64, f64)>, String> {
    if let Some(f) = &explicit {
        if !std::path::Path::new(f).exists() { return Err(format!("--quiet-from: no such file {f}")); }
    }
    let mut cands: Vec<String> = Vec::new();
    if let Some(f) = explicit { cands.push(f); }
    cands.push(format!("{file}.mix.json"));
    cands.push(format!("{file}.cut.json"));
    for c in cands {
        if std::path::Path::new(&c).exists() {
            let txt = std::fs::read_to_string(&c).map_err(|e| format!("{c}: {e}"))?;
            let j: serde_json::Value = serde_json::from_str(&txt).map_err(|e| format!("{c}: {e}"))?;
            let mut out = Vec::new();
            if let Some(arr) = j.get("quiet").and_then(|q| q.as_array()) {
                for pair in arr {
                    if let Some(p) = pair.as_array() {
                        let a = p.first().and_then(|x| x.as_f64()).unwrap_or(0.0);
                        let b = p.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0);
                        out.push((a, b));
                    }
                }
            }
            return Ok(out);
        }
    }
    Ok(Vec::new())
}
