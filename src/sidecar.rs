//! SIDECAR. A rendered file says which film it is, in `<file>.film.json` beside it, so a file that
//! has been renamed or versioned (`out/brandLaunch-v12.mp4` from the film `brandHook`) still
//! resolves. Ported from the engine's `tools/sidecar.mjs` (the read half) and the writer at the end
//! of `tools/render.mjs` (the write half), with the record byte-shaped the same: same keys, same
//! order, one-space indent, one trailing newline.
//!
//!   cute3d-render sidecar <file>                     what this file says it is (and whether it still is)
//!   cute3d-render encode <stem> -o out/<film>.mp4 [--film films/<film>.film]
//!                                   [--from N] [--to N] [--scale S] [--poster N]
//!
//! `encode` is the step that makes a sidecar honest: it writes the single file the sidecar names,
//! with ffmpeg (which this binary already calls for verify), and then the record beside it. The
//! renderer on its own writes a frame sequence and a mux script; this turns that into the deliverable
//! the rest of the tools read.
//!
//! A record is:
//!   { "film", "file", "sha256", "frames": [from, to], "scale", "blur", "poster",
//!     "meta": { "title", "W", "H", "fps", "durationFrames" } }
//! The JavaScript's `meta` is the film's whole meta object, most of which is TypeScript the binary
//! cannot see; the keys it can state truthfully from the film file are the five above, and a key the
//! film does not declare is left out rather than guessed, exactly as `JSON.stringify` drops an
//! undefined value. `blur` is null: this renderer has no sub-frame blur.

use serde_json::Value;
use std::process::{Command, Stdio};

const USAGE: &str = "cute3d-render sidecar <file>\n       cute3d-render encode <stem> -o out/<film>.mp4 [--film films/<film>.film] [--from N] [--to N] [--scale S] [--poster N]";

pub fn dispatch(args: &[String]) -> Option<i32> {
    match args.first().map(|s| s.as_str()) {
        Some("sidecar") => Some(run_sidecar(&args[1..])),
        Some("encode") => Some(run_encode(&args[1..])),
        _ => None,
    }
}

// ---------------------------------------------------------------- sha256

/// SHA-256, so the record's hash is the same hash `crypto.createHash("sha256")` gives. Small enough
/// to keep here rather than take a dependency for one call.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) = (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g; g = f; f = e; e = d.wrapping_add(t1);
            d = c; c = b; b = a; a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a); h[1] = h[1].wrapping_add(b); h[2] = h[2].wrapping_add(c); h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e); h[5] = h[5].wrapping_add(f); h[6] = h[6].wrapping_add(g); h[7] = h[7].wrapping_add(hh);
    }
    h.iter().map(|v| format!("{v:08x}")).collect()
}

fn sha_file(path: &str) -> Option<String> {
    std::fs::read(path).ok().map(|b| sha256_hex(&b))
}

// ---------------------------------------------------------------- the read half

/// `readSidecar`: the record beside `file`, with `stale` set when the file changed after it was written.
pub fn read_sidecar(file: &str) -> Option<Value> {
    let p = format!("{file}.film.json");
    let text = std::fs::read_to_string(&p).ok()?;
    let mut rec: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => {
            let mut m = serde_json::Map::new();
            m.insert("error".to_string(), Value::String(format!("unreadable sidecar {p}: {e}")));
            return Some(Value::Object(m));
        }
    };
    let stale = match (std::path::Path::new(file).exists(), rec.get("sha256").and_then(|s| s.as_str()), sha_file(file)) {
        (true, Some(want), Some(got)) => want != got,
        _ => false,
    };
    if let Value::Object(m) = &mut rec {
        m.insert("stale".to_string(), Value::Bool(stale));
    }
    Some(rec)
}

/// `filmOfFile`: the sidecar first, then the file's own name. `known` is the films that exist here.
pub fn film_of_file(file: &str, known: &[String]) -> Result<(String, String), String> {
    if let Some(sc) = read_sidecar(file) {
        if let Some(film) = sc.get("film").and_then(|f| f.as_str()) {
            let how = if sc.get("stale").and_then(|s| s.as_bool()).unwrap_or(false) {
                "sidecar (STALE: the file changed after render wrote it)"
            } else {
                "sidecar"
            };
            return Ok((film.to_string(), how.to_string()));
        }
    }
    let base = std::path::Path::new(file)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let by_name = base.split('.').next().unwrap_or("").to_string();
    if known.iter().any(|k| *k == by_name) {
        return Ok((by_name, "file name".to_string()));
    }
    let sc_name = format!("{base}.film.json");
    Err(format!("'{base}' has no sidecar ({sc_name}) and its name is not a film. Name the film: cute3d-render verify <film.film> --file {file}"))
}

fn run_sidecar(argv: &[String]) -> i32 {
    let Some(file) = argv.iter().find(|a| !a.starts_with("--")) else {
        eprintln!("usage: {USAGE}");
        return 2;
    };
    match read_sidecar(file) {
        None => {
            println!("sidecar: no {} beside {}", format!("{file}.film.json"), file);
            1
        }
        Some(sc) => {
            if let Some(err) = sc.get("error").and_then(|e| e.as_str()) {
                eprintln!("sidecar: {err}");
                return 2;
            }
            let film = sc.get("film").and_then(|f| f.as_str()).unwrap_or("(no film)");
            let stale = sc.get("stale").and_then(|s| s.as_bool()).unwrap_or(false);
            let frames = sc.get("frames").and_then(|f| f.as_array()).cloned().unwrap_or_default();
            let range = match (frames.first().and_then(|v| v.as_i64()), frames.get(1).and_then(|v| v.as_i64())) {
                (Some(a), Some(b)) => format!("{a}..{b}"),
                _ => "?".to_string(),
            };
            println!("SIDECAR  {file}\n  film   {film}\n  frames {range}\n  sha256 {}", sc.get("sha256").and_then(|s| s.as_str()).unwrap_or("(none)"));
            if stale {
                println!("  STALE  the file changed after render wrote this record");
                1
            } else {
                println!("  ok     the record still matches the file");
                0
            }
        }
    }
}

// ---------------------------------------------------------------- the write half

/// What the film file says, for the encode and the record.
struct FilmFile {
    title: String,
    fps: f64,
    frames: usize,
    audio: Option<String>,
    cues: Vec<(usize, String, f64)>,
    size: Option<(u32, u32)>,
}

fn read_film_file(path: &str) -> Result<FilmFile, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("film plan {path}: {e}"))?;
    let mut f = FilmFile { title: String::new(), fps: 24.0, frames: 0, audio: None, cues: Vec::new(), size: None };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (head, rest) = match line.split_once(' ') {
            Some((h, r)) => (h.trim_end_matches(':'), r.trim()),
            None => continue,
        };
        match head {
            "title" => f.title = rest.to_string(),
            "fps" => {
                if let Ok(v) = rest.parse::<f64>() {
                    if v > 0.0 {
                        f.fps = v;
                    }
                }
            }
            "shot" => {
                let p: Vec<&str> = rest.split_whitespace().collect();
                if let Some(e) = p.get(1).and_then(|v| v.parse::<usize>().ok()) {
                    f.frames = f.frames.max(e);
                }
            }
            "size" => {
                let p: Vec<&str> = rest.split_whitespace().collect();
                if p.len() == 2 {
                    if let (Ok(w), Ok(h)) = (p[0].parse::<u32>(), p[1].parse::<u32>()) {
                        f.size = Some((w, h));
                    }
                }
            }
            "audio" => f.audio = Some(rest.to_string()),
            "sound" => {
                let p: Vec<&str> = rest.split_whitespace().collect();
                if p.len() >= 2 {
                    let fr = p[0].parse::<usize>().unwrap_or(0);
                    let lv = p.get(2).and_then(|v| v.parse::<f64>().ok()).unwrap_or(1.0);
                    f.cues.push((fr, p[1].to_string(), lv));
                }
            }
            _ => {}
        }
    }
    if f.frames == 0 {
        return Err(format!("{path}: no shot lines, so the film has no length"));
    }
    Ok(f)
}

fn run_encode(argv: &[String]) -> i32 {
    if argv.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return 0;
    }
    let opt = |k: &str| -> Option<String> { argv.iter().position(|a| a == k).and_then(|i| argv.get(i + 1)).cloned() };
    let takes = |a: &str| matches!(a, "-o" | "--film" | "--from" | "--to" | "--scale" | "--poster" | "--film-name" | "--fps");
    let Some(stem) = argv.iter().enumerate().find(|(i, a)| !a.starts_with("--") && !a.starts_with('-') && (*i == 0 || !takes(argv[i - 1].as_str()))).map(|(_, a)| a.clone()) else {
        eprintln!("usage: {USAGE}");
        return 2;
    };
    let Some(out) = opt("-o").or_else(|| opt("--out")) else {
        eprintln!("encode: name the file to write: -o out/<film>.mp4\nusage: {USAGE}");
        return 2;
    };
    let film_path = opt("--film");
    let film = match &film_path {
        Some(p) => match read_film_file(p) {
            Ok(f) => Some(f),
            Err(e) => {
                eprintln!("encode: {e}");
                return 2;
            }
        },
        None => None,
    };
    let fps = match opt("--film") {
        Some(_) => film.as_ref().map(|f| f.fps).unwrap_or(30.0),
        None => opt("--fps").and_then(|v| v.parse::<f64>().ok()).unwrap_or(30.0),
    };
    let from = opt("--from").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let to = opt("--to").and_then(|v| v.parse::<usize>().ok()).or_else(|| film.as_ref().map(|f| f.frames)).unwrap_or(0);
    let scale = opt("--scale").and_then(|v| v.parse::<f64>().ok()).unwrap_or(1.0);
    let poster = opt("--poster").and_then(|v| v.parse::<i64>().ok());
    let has_audio = film.as_ref().map(|f| f.audio.is_some() || !f.cues.is_empty()).unwrap_or(false);
    let master = has_audio && !argv.iter().any(|a| a == "--no-master");
    let lufs_t: f64 = opt("--lufs").and_then(|v| v.parse().ok()).unwrap_or(-14.0);
    let tp_t: f64 = opt("--tp").and_then(|v| v.parse().ok()).unwrap_or(-1.0);
    let pic_s = (to.saturating_sub(from)) as f64 / fps;

    // The delivery chain `tools/track.mjs master` runs, in its order: the MIX is mastered on its own at
    // its own length, and only then muxed against the picture. Mastering inside the mux hands loudnorm a
    // stream the muxer is about to cut to the picture, and on a short film it settles on near-silence -
    // a film that ships quiet, which is the failure this whole path exists to prevent.
    let run_ff = |cmd: &mut Command| -> Result<(), String> {
        let st = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).output();
        match st {
            Ok(o) if o.status.success() => Ok(()),
            Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
            Err(e) => Err(format!("could not run ffmpeg: {e}")),
        }
    };

    // the mix on its own: the same cue graph the encode used to build inline, written to a wav
    let mix_tmp = format!("{}.mix.tmp.wav", out);
    let master_tmp = format!("{}.master.tmp.wav", out);
    let mut mastered: Option<(f64, f64, String, String)> = None;
    let mut final_limit = 0f64;
    let mut code = 0;
    if master {
        let f = film.as_ref().expect("master needs a film");
        let mut mix_cmd = Command::new("ffmpeg");
        mix_cmd.args(["-v", "error", "-y"]);
        if let Some(a) = &f.audio {
            mix_cmd.arg("-i").arg(a);
        }
        for (_, p, _) in &f.cues {
            mix_cmd.arg("-i").arg(p);
        }
        // in the mix-only command the audio is input 0 (there is no frame sequence in front of it)
        let base = if f.audio.is_some() { 1 } else { 0 };
        let mut parts = Vec::new();
        for (k, (fr, _, lv)) in f.cues.iter().enumerate() {
            let ms = ((*fr as f64) / fps * 1000.0).round() as i64;
            parts.push(format!("[{b}:a]volume={lv},adelay={ms}|{ms}[c{k}]", b = base + k));
        }
        let ins: String = parts.join(";");
        let mut mixin = String::new();
        if f.audio.is_some() {
            mixin.push_str("[0:a]");
        }
        mixin.push_str(&(0..f.cues.len()).map(|k| format!("[c{k}]")).collect::<String>());
        let n = f.cues.len() + if f.audio.is_some() { 1 } else { 0 };
        let pre = if ins.is_empty() { String::new() } else { format!("{ins};") };
        let chain = format!("{pre}{mixin}amix=inputs={n}:duration=longest[a]");
        mix_cmd.args(["-filter_complex", &chain, "-map", "[a]", "-ar", "48000", "-ac", "2", &mix_tmp]);
        if let Err(e) = run_ff(&mut mix_cmd) {
            let _ = std::fs::remove_file(&mix_tmp);
            eprintln!("encode: the mix failed: {e}");
            return 2;
        }
        let mut limit_db = tp_t - 2.6;
        final_limit = limit_db;
        for pass in 0..5 {
            let lim = 10f64.powf(limit_db / 20.0);
            let af = format!("loudnorm=I={lufs_t}:TP={}:LRA=11:linear=true,alimiter=limit={lim:.4}:level=false:attack=3:release=60", tp_t - 0.5);
            let mut m = Command::new("ffmpeg");
            m.args(["-v", "error", "-y", "-i", &mix_tmp, "-af", &af, "-ar", "48000", &master_tmp]);
            if let Err(e) = run_ff(&mut m) {
                let _ = std::fs::remove_file(&mix_tmp);
                eprintln!("encode: mastering failed: {e}");
                return 2;
            }
            let mut cmd = Command::new("ffmpeg");
            cmd.args(["-v", "error", "-y", "-framerate", &format!("{fps}"), "-i", &format!("{stem}_%04d.png"), "-i", &master_tmp]);
            cmd.args(["-t", &format!("{pic_s:.4}"), "-map", "0:v", "-map", "1:a", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "256k", &out]);
            if let Err(e) = run_ff(&mut cmd) {
                let _ = std::fs::remove_file(&mix_tmp);
                let _ = std::fs::remove_file(&master_tmp);
                eprintln!("encode: ffmpeg failed: {e}");
                return 2;
            }
            match crate::soundcheck::ebur_of(&out) {
                Ok((lu, tp, ls, ts)) => {
                    mastered = Some((lu, tp, ls, ts));
                    if tp <= tp_t { break; }
                    limit_db -= tp - tp_t + 0.3;
                    final_limit = limit_db;
                    if pass == 4 { code = 1; }
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&mix_tmp);
                    let _ = std::fs::remove_file(&master_tmp);
                    eprintln!("encode: {e}");
                    return 2;
                }
            }
        }
        let _ = std::fs::remove_file(&mix_tmp);
        let _ = std::fs::remove_file(&master_tmp);
    } else {
        // no audio, or --no-master: the plain encode, unchanged
        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-v", "error", "-y", "-framerate", &format!("{fps}"), "-i", &format!("{stem}_%04d.png")]);
        if let Some(f) = &film {
            if let Some(a) = &f.audio {
                cmd.arg("-i").arg(a);
            }
            for (_, p, _) in &f.cues {
                cmd.arg("-i").arg(p);
            }
            if !f.cues.is_empty() || f.audio.is_some() {
                let base = if f.audio.is_some() { 1 } else { 0 };
                let mut parts = Vec::new();
                for (k, (fr, _, lv)) in f.cues.iter().enumerate() {
                    let ms = ((*fr as f64) / fps * 1000.0).round() as i64;
                    parts.push(format!("[{b}:a]volume={lv},adelay={ms}|{ms}[c{k}]", b = base + k));
                }
                let ins: String = parts.join(";");
                let mut mixin = String::new();
                if f.audio.is_some() {
                    mixin.push_str("[1:a]");
                }
                mixin.push_str(&(0..f.cues.len()).map(|k| format!("[c{k}]")).collect::<String>());
                let n = f.cues.len() + if f.audio.is_some() { 1 } else { 0 };
                let chain = format!("{ins};{mixin}amix=inputs={n}:duration=longest[a]");
                cmd.args(["-filter_complex", &chain, "-map", "0:v", "-map", "[a]", "-c:a", "aac", "-shortest"]);
            }
        }
        cmd.args(["-c:v", "libx264", "-pix_fmt", "yuv420p", &out]);
        if let Err(e) = run_ff(&mut cmd) {
            eprintln!("encode: ffmpeg failed: {e}");
            return 2;
        }
    }
    if let Some((lu, tp, _, _)) = mastered {
        println!("MASTER  {out}: {} LUFS, {} dBTP after AAC (limiter at {:.2} dB)", crate::soundcheck::fmt_num(lu), crate::soundcheck::fmt_num(tp), final_limit);
    }
    let sha = match sha_file(&out) {
        Some(s) => s,
        None => {
            eprintln!("encode: ffmpeg wrote no {out}");
            return 2;
        }
    };
    let file_name = std::path::Path::new(&out).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| out.clone());
    let film_name = opt("--film-name").or_else(|| {
        film_path.as_ref().and_then(|p| {
            std::path::Path::new(p)
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .map(|s| s.trim_end_matches(".film").to_string())
        })
    }).unwrap_or_default();
    let (w, h) = film.as_ref().and_then(|f| f.size).unwrap_or((0, 0));
    let record = record_json(&film_name, &file_name, &sha, from, to, scale, poster, film.as_ref(), w, h);
    let side = format!("{out}.film.json");
    if let Err(e) = std::fs::write(&side, record) {
        eprintln!("encode: cannot write {side}: {e}");
        return 2;
    }
    println!("ENCODED {out}\nsidecar: {side}");
    if master {
        match crate::soundcheck::check_with(&out, Some(to as f64 / fps), Some(fps), Some(lufs_t), Some(tp_t), None) {
            Ok((rows, verdict, _, _, _, _)) => {
                print!("{}", crate::soundcheck::rows_text("CHECK (the muxed file)", &rows, verdict));
                if verdict != "PASS" { code = 1; }
            }
            Err(e) => {
                eprintln!("encode: {e}");
                return 2;
            }
        }
    }
    code
}

/// `JSON.stringify(record, null, 1) + "\n"`, the record `render.mjs` writes, with the meta keys this
/// side can state truthfully.
fn record_json(film: &str, file: &str, sha: &str, from: usize, to: usize, scale: f64, poster: Option<i64>, f: Option<&FilmFile>, w: u32, h: u32) -> String {
    let mut s = String::from("{\n");
    s.push_str(&format!(" \"film\": {},\n", quote(film)));
    s.push_str(&format!(" \"file\": {},\n", quote(file)));
    s.push_str(&format!(" \"sha256\": {},\n", quote(sha)));
    s.push_str(&format!(" \"frames\": [\n  {from},\n  {to}\n ],\n"));
    s.push_str(&format!(" \"scale\": {},\n", js_num(scale)));
    s.push_str(" \"blur\": null,\n");
    match poster {
        Some(p) => s.push_str(&format!(" \"poster\": {p},\n")),
        None => s.push_str(" \"poster\": null,\n"),
    }
    s.push_str(" \"meta\": {");
    let mut meta: Vec<String> = Vec::new();
    if let Some(f) = f {
        if !f.title.is_empty() {
            meta.push(format!("\n  \"title\": {}", quote(&f.title)));
        }
        if w > 0 && h > 0 {
            meta.push(format!("\n  \"W\": {w}"));
            meta.push(format!("\n  \"H\": {h}"));
        }
        meta.push(format!("\n  \"fps\": {}", js_num(f.fps)));
        meta.push(format!("\n  \"durationFrames\": {}", f.frames));
    }
    if meta.is_empty() {
        s.push_str("}\n");
    } else {
        s.push_str(&meta.join(","));
        s.push_str("\n }\n");
    }
    s.push_str("}\n");
    s
}

fn js_num(v: f64) -> String {
    if v == 0.0 {
        return "0".to_string();
    }
    if v.fract() == 0.0 && v.abs() < 1e21 {
        return format!("{v:.0}");
    }
    format!("{v}")
}

fn quote(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for ch in s.chars() {
        match ch {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}
