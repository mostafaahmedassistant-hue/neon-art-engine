//! VERIFY-EXPORT. The gate proves the SOURCE draws the same frame every time; this proves the
//! FILE that came out of the encoder is that film.
//!
//! Ported from the 0.17.1 engine's `tools/verify-export.mjs`. It is a behaviour port: the same
//! checks, on the same inputs, with the same pass/fail bar and the same exit codes, because the
//! point of the tool is that it refuses a file the original would have refused. Every measurement
//! is made with the external `ffmpeg`/`ffprobe` the binary already shells out to, and nothing
//! here touches the renderer, the gates or a rendered frame.
//!
//!   cute3d-render verify <film.film> [--file out/<film>.mp4] [--scale N] [--width W]
//!                                   [--first-frame #rrggbb] [--tol N] [--loop]
//!                                   [--fidelity-psnr N] [--frame N] [--delivery]
//!                                   [--sync-tol MS]
//!
//! Always checked: the file decodes, its pixel size, its exact frame count, its duration against
//! the film's own numbers, and for an MP4 the score (an audio stream exactly when the film has
//! one, as long as the picture, not silent). Everything else is asked for explicitly:
//!   --first-frame #rrggbb   the average colour the decoded first frame must have (--tol N, 8)
//!   --loop                  the last-to-first seam must read like any other step of the loop
//!   --fidelity-psnr N       a decoded frame must sit within N dB of the frame the source drew
//!   --delivery              frame 0 is a platform thumbnail: near-blank FAILS, and the true peak
//!                           after the encode must be at or under -1 dBTP
//!   --sync-tol MS           decoded sound may sit this far from the master mix (default 1 ms)
//!
//! WHERE THE FILM'S NUMBERS COME FROM. The JS asks the page (`adapter.open(film).info()`). There is
//! no page here, so the film file is read directly: `fps`, the shot lines (the film ends at the
//! last shot's `end`), `title`, and `audio`/`sound` for whether there is a score and for the master
//! mix the sync check compares against. Sizes come from the renderer's own W and H.
//!
//! NOT PORTED, and why (reported, not dropped quietly):
//!   * the sidecar checks (`<file>.film.json`: which film the file is, a stale hash, placeholders).
//!     The Rust renderer writes no sidecar and has no placeholder assets, so there is nothing to
//!     read; the film is named on the command line instead of inferred from the file.
//!   * `meta.checks.music.track` provenance (`trackProvenance`): that is the JS track/cue-sheet
//!     path (`track.mjs`), which this tree does not have.
//!   * `--adapter`: there is one way to read a film here.

use std::path::Path;
use std::process::{Command, Stdio};

const DASHES: usize = 58;

/// `--flag value` set the JS parser treats as taking a value; every other flag is a boolean.
fn takes_value(name: &str) -> bool {
    matches!(name, "file" | "width" | "first-frame" | "tol" | "fidelity-psnr" | "scale" | "frame" | "sync-tol" | "adapter")
}

struct Opts {
    film: String,
    file: Option<String>,
    width: Option<String>,
    first_frame: Option<String>,
    tol: Option<String>,
    fidelity_psnr: Option<String>,
    frame: Option<String>,
    sync_tol: Option<String>,
    scale: Option<String>,
    delivery: bool,
    loop_seam: bool,
    adapter: Option<String>,
}

fn die(m: &str) -> ! {
    eprintln!("verify-export: {m}");
    std::process::exit(2);
}

/// A film as this tree writes one: enough of the file for the checks, nothing more.
struct Film {
    title: String,
    fps: f64,
    frames: usize,
    audio: Option<String>,
    cues: Vec<(usize, String, f64)>,
    /// `size <W> <H>`: the pixel size the film is rendered at. Absent means the renderer's own.
    size: Option<(u32, u32)>,
}

fn read_film(path: &str) -> Film {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => die(&format!("film {path}: {e}")),
    };
    let mut title = String::new();
    let mut fps = 24.0f64;
    let mut end = 0usize;
    let mut audio: Option<String> = None;
    let mut cues: Vec<(usize, String, f64)> = Vec::new();
    let mut size: Option<(u32, u32)> = None;
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (head, rest) = match line.split_once(' ') {
            Some((h, r)) => (h.trim_end_matches(':'), r.trim()),
            None => continue,
        };
        match head {
            "title" => title = rest.to_string(),
            "fps" => {
                if let Ok(v) = rest.trim().parse::<f64>() {
                    if v > 0.0 {
                        fps = v;
                    }
                }
            }
            "shot" => {
                let f: Vec<&str> = rest.split_whitespace().collect();
                if f.len() < 2 {
                    die(&format!("{path}:{}: shot needs <start> <end>", n + 1));
                }
                if let Ok(e) = f[1].parse::<usize>() {
                    end = end.max(e);
                }
            }
            "size" => {
                // size <width> <height> - the size the film is rendered at. Two positive whole
                // numbers; anything else is a typo, and a typo here would silently check the wrong
                // expectation, so it stops instead.
                let f: Vec<&str> = rest.split_whitespace().collect();
                let ok = f.len() == 2
                    && f[0].parse::<u32>().map(|v| v > 0).unwrap_or(false)
                    && f[1].parse::<u32>().map(|v| v > 0).unwrap_or(false);
                if !ok {
                    die(&format!("{path}:{}: size wants a width and a height as whole numbers above zero, like `size 720 1280` (got `size {rest}`)", n + 1));
                }
                size = Some((f[0].parse().unwrap(), f[1].parse().unwrap()));
            }
            "audio" => audio = Some(rest.to_string()),
            "sound" => {
                let f: Vec<&str> = rest.split_whitespace().collect();
                let frame: usize = f.first().and_then(|v| v.parse().ok()).unwrap_or(0);
                let p = f.get(1).map(|v| v.to_string()).unwrap_or_default();
                let level: f64 = f.get(2).and_then(|v| v.parse().ok()).unwrap_or(1.0);
                if !p.is_empty() {
                    cues.push((frame, p, level));
                }
            }
            _ => {}
        }
    }
    if end == 0 {
        die(&format!("{path}: no shot lines, so the film has no length"));
    }
    Film { title, fps, frames: end, audio, cues, size }
}

impl Film {
    fn has_score(&self) -> bool {
        self.audio.is_some() || !self.cues.is_empty()
    }
}

/// One external command: status, stdout, stderr.
fn run(cmd: &str, args: &[String]) -> (bool, Vec<u8>, Vec<u8>) {
    match Command::new(cmd).args(args).stdin(Stdio::null()).output() {
        Ok(o) => (o.status.success(), o.stdout, o.stderr),
        Err(e) => (false, Vec::new(), format!("{cmd}: {e}").into_bytes()),
    }
}

fn s(v: &str) -> String {
    v.to_string()
}

/// `ffprobe -v error <args>` -> trimmed stdout, or die (the JS dies the same way).
fn ffprobe(args: &[&str]) -> String {
    let mut a: Vec<String> = vec![s("-v"), s("error")];
    a.extend(args.iter().map(|x| s(x)));
    let (ok, out, err) = run("ffprobe", &a);
    if !ok {
        die(&format!("ffprobe: {}", String::from_utf8_lossy(&err).trim()));
    }
    String::from_utf8_lossy(&out).trim().to_string()
}

fn first_line(v: &str) -> &str {
    v.split('\n').next().unwrap_or("")
}

/// The report: PASS/FAIL lines and notes, exactly the shape the original prints.
struct Report {
    fails: usize,
    checks: usize,
}

impl Report {
    fn say(&mut self, ok: bool, label: &str, detail: impl AsRef<str>) {
        let detail = detail.as_ref();
        self.checks += 1;
        if !ok {
            self.fails += 1;
        }
        if detail.is_empty() {
            println!("  {}  {label}", if ok { "PASS" } else { "FAIL" });
        } else {
            println!("  {}  {label}   {detail}", if ok { "PASS" } else { "FAIL" });
        }
    }
    fn note(&self, label: &str, detail: impl AsRef<str>) {
        let detail = detail.as_ref();
        if detail.is_empty() {
            println!("  ----  {label}");
        } else {
            println!("  ----  {label}   {detail}");
        }
    }
}

fn head(n: &str, t: &str) {
    println!("\n{n}. {t}\n{}", "-".repeat(DASHES));
}

/// Entry point from `main.rs`: `Some(exit code)` when the arguments name this subcommand.
pub fn dispatch(args: &[String]) -> Option<i32> {
    match args.first().map(|s| s.as_str()) {
        Some("verify") => Some(verify_main(&args[1..])),
        _ => None,
    }
}

fn abs(p: &str) -> String {
    match std::fs::canonicalize(p) {
        Ok(c) => c.to_string_lossy().to_string(),
        Err(_) => p.to_string(),
    }
}

fn verify_main(args: &[String]) -> i32 {
    let usage = "cute3d-render verify <film.film> [--file out/<film>.mp4] [--first-frame #rrggbb] [--loop] [--fidelity-psnr N] [--frame N] [--delivery]";
    let mut pos: Vec<String> = Vec::new();
    let mut o = Opts { film: String::new(), file: None, width: None, first_frame: None, tol: None, fidelity_psnr: None, frame: None, sync_tol: None, scale: None, delivery: false, loop_seam: false, adapter: None };
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if let Some(name) = a.strip_prefix("--") {
            if takes_value(name) {
                i += 1;
                let v = args.get(i).cloned().unwrap_or_default();
                match name {
                    "file" => o.file = Some(v),
                    "width" => o.width = Some(v),
                    "first-frame" => o.first_frame = Some(v),
                    "tol" => o.tol = Some(v),
                    "fidelity-psnr" => o.fidelity_psnr = Some(v),
                    "frame" => o.frame = Some(v),
                    "sync-tol" => o.sync_tol = Some(v),
                    "scale" => o.scale = Some(v),
                    "adapter" => o.adapter = Some(v),
                    _ => {}
                }
            } else {
                match name {
                    "delivery" => o.delivery = true,
                    "loop" => o.loop_seam = true,
                    _ => {}
                }
            }
        } else {
            pos.push(a.clone());
        }
        i += 1;
    }
    if let Some(ad) = &o.adapter {
        die(&format!("--adapter {ad}: this tree has one way to read a film, so there is no adapter to choose"));
    }
    if pos.is_empty() {
        die(usage);
    }
    // A media path names the file. The JS also infers the film from it (sidecar, then the name);
    // there is no sidecar here, so the film has to be named, and this says so instead of guessing.
    let looks_like_media = {
        let l = pos[0].to_lowercase();
        [".mp4", ".m4v", ".mov", ".gif", ".webm", ".apng", ".png"].iter().any(|e| l.ends_with(e))
    };
    if looks_like_media {
        if o.file.is_some() {
            die(&format!("give the file once: '{}' or --file {}", pos[0], o.file.clone().unwrap_or_default()));
        }
        if !Path::new(&pos[0]).exists() {
            die(&format!("no file '{}'", pos[0]));
        }
        die(&format!("'{}' is a file, not a film: this tree writes no sidecar, so name the film too: cute3d-render verify <film.film> --file {}", pos[0], pos[0]));
    }
    o.film = pos[0].clone();
    if !Path::new(&o.film).exists() {
        die(&format!("no film '{}'", o.film));
    }

    let film = read_film(&o.film);
    let scale: f64 = o.scale.as_deref().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let n = film.frames;
    // A film that declares `size` is checked at that size; one that does not is checked at the
    // renderer's own, exactly as before, so no existing film changes behaviour.
    let (base_w, base_h) = match film.size {
        Some((w, h)) => (w as f64, h as f64),
        None => (crate::W as f64, crate::H as f64),
    };
    let (fw, fh) = ((base_w * scale).round(), (base_h * scale).round());
    let stem = Path::new(&o.film).file_stem().map(|v| v.to_string_lossy().to_string()).unwrap_or_default();
    let file = abs(&o.file.clone().unwrap_or_else(|| format!("out/{stem}.mp4")));
    println!("VERIFY-EXPORT   film \"{}\"   file {file}", film.title);
    if !Path::new(&file).exists() {
        die(&format!("{file} not found"));
    }
    let lower = file.to_lowercase();
    let is_mp4 = lower.ends_with(".mp4") || lower.ends_with(".m4v") || lower.ends_with(".mov");
    if o.width.is_some() && is_mp4 {
        die("--width does not apply to an MP4: render writes it at the film's own size (x --scale); use --scale to check a scaled render");
    }
    let frame: usize = match &o.frame {
        None => 0,
        Some(v) => match v.parse::<usize>() {
            Ok(f) if f < n => f,
            _ => die(&format!("--frame wants a frame number in [0, {}], got '{}'", n - 1, v)),
        },
    };
    let mut r = Report { fails: 0, checks: 0 };

    // ------------------------------------------------------------- 0. the sidecar, when there is one
    // A delivered file that says which film it is must be that film, and a record whose hash no
    // longer matches the bytes means the file changed after the render wrote it. Said here, in the
    // sidecar's own words, rather than surfacing later as a wrong size or a frame count that happens
    // to be off. (The JavaScript notes a stale hash; this fails it - a stale file is not the film.)
    let side = crate::sidecar::read_sidecar(&file);
    if let Some(sc) = &side {
        if let Some(err) = sc.get("error").and_then(|e| e.as_str()) {
            die(err);
        }
        if let Some(who) = sc.get("film").and_then(|f| f.as_str()) {
            if who != stem {
                let base = Path::new(&file).file_name().map(|v| v.to_string_lossy().to_string()).unwrap_or_default();
                die(&format!("{base} was rendered from film '{who}' (its sidecar), not '{stem}'"));
            }
        }
    }

    // ------------------------------------------------------------- 1. the container
    head("1", "CONTAINER  the file is the film's size, length and duration");
    if let Some(sc) = &side {
        if sc.get("stale").and_then(|s| s.as_bool()).unwrap_or(false) {
            r.say(false, "the sidecar's hash does not match the file", "STALE: the file changed after the render wrote it: re-render, or check what touched it");
        } else {
            r.say(true, "the file is the one its sidecar recorded", "sha256 matches");
        }
    }
    let vline = ffprobe(&["-select_streams", "v:0", "-show_entries", "stream=codec_name,width,height,pix_fmt", "-of", "csv=p=0", &file]);
    let vf: Vec<&str> = first_line(&vline).split(',').collect();
    let codec = vf.first().copied().unwrap_or("").to_string();
    let sw = vf.get(1).and_then(|v| v.parse::<f64>().ok());
    let sh = vf.get(2).and_then(|v| v.parse::<f64>().ok());
    let want_w = match &o.width {
        Some(w) => w.parse::<f64>().unwrap_or(f64::NAN),
        None => fw,
    };
    let want_h = ((want_w * fh) / fw / 2.0).round() * 2.0;
    let size_ok = match (sw, sh) {
        (Some(a), Some(b)) => a == want_w && (b - want_h).abs() <= 2.0,
        _ => false,
    };
    let pix = vf.get(3).map(|v| format!(", {v}")).unwrap_or_default();
    r.say(size_ok, &format!("pixel size {}x{}", sw.map(fmt0).unwrap_or_else(|| "?".into()), sh.map(fmt0).unwrap_or_else(|| "?".into())), &format!("expected {}x{} ({codec}{pix})", fmt0(want_w), fmt0(want_h)));
    let counted: f64 = first_line(&ffprobe(&["-select_streams", "v:0", "-count_frames", "-show_entries", "stream=nb_read_frames", "-of", "csv=p=0", &file])).parse().unwrap_or(f64::NAN);
    r.say(counted == n as f64, &format!("decoded frame count is {}", fmt0(counted)), &format!("the film is {n}"));
    let dur: f64 = ffprobe(&["-show_entries", "format=duration", "-of", "csv=p=0", &file]).parse().unwrap_or(f64::NAN);
    let want_dur = n as f64 / film.fps;
    let slack = 1.0 / film.fps + 0.05;
    r.say((dur - want_dur).abs() <= slack, &format!("duration {:.3} s", dur), &format!("expected {:.3} s +/- {:.3} (container rounding)", want_dur, slack));

    // ------------------------------------------------------------- 1b. the score
    if is_mp4 {
        head("1b", "SOUND  the score is in the file, as long as the picture, and audible");
        let aline = ffprobe(&["-select_streams", "a", "-show_entries", "stream=codec_name,duration,sample_rate,channels", "-of", "csv=p=0", &file]);
        let streams: Vec<&str> = aline.split('\n').map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
        if !film.has_score() {
            r.say(streams.is_empty(), "no audio stream (the film has no score)", if streams.is_empty() { String::new() } else { format!("found {}: {}", streams.len(), streams.join(" | ")) });
        } else if streams.is_empty() {
            r.say(false, "an audio stream (the film has a score)", "none found: was it a range render?");
        } else {
            // ffprobe's csv order is codec_name, sample_rate, channels, duration
            let f: Vec<&str> = streams[0].split(',').collect();
            let acodec = f.first().copied().unwrap_or("");
            let rate = f.get(1).copied().unwrap_or("?");
            let ch = f.get(2).copied().unwrap_or("?");
            let ad = f.get(3).and_then(|v| v.parse::<f64>().ok()).unwrap_or(f64::NAN);
            r.say(streams.len() == 1, &format!("one audio stream ({acodec}, {rate} Hz, {ch} ch)"), if streams.len() > 1 { format!("found {}", streams.len()) } else { String::new() });
            r.say((ad - want_dur).abs() <= slack + 0.05, &format!("audio duration {:.3} s", ad), &format!("picture is {:.3} s +/- {:.3} (AAC priming)", want_dur, slack + 0.05));
            let (_, vo, ve) = run("ffmpeg", &[s("-v"), s("info"), s("-i"), file.clone(), s("-map"), s("0:a:0"), s("-af"), s("volumedetect"), s("-f"), s("null"), s("-")]);
            let vtxt = format!("{}{}", String::from_utf8_lossy(&vo), String::from_utf8_lossy(&ve));
            let mx = regex_number(&vtxt, "max_volume:");
            r.say(mx.map(|v| v > -40.0 && v <= 0.0).unwrap_or(false), &format!("audio peak {} dBFS", mx.map(|v| format!("{v:.1}")).unwrap_or_else(|| "-inf".into())), "audible (> -40 dBFS) and not clipped past 0");

            sync_section(&mut r, &film, &file, n, want_dur, slack);
            peak_section(&mut r, &film, &file, &o);
        }
    }

    // ------------------------------------------------------------- 2. the first frame
    head("2", "FIRST FRAME  what the audience's first instant actually looks like");
    let thumb = first_frame_blank(&file);
    if thumb.unknown {
        r.note("thumbnail check skipped", &thumb.detail);
    } else if o.delivery {
        r.say(!thumb.blank, "frame 0 (the platform thumbnail) is legible, not near-blank", &format!("{}{}", thumb.detail, if thumb.blank { "  -> render --poster-frame N" } else { "" }));
    } else if thumb.blank {
        r.note("WARNING frame 0 is near-blank", &format!("{}; platforms show frame 0 as the thumbnail: render --poster-frame N (pass --delivery to fail on this)", thumb.detail));
    } else {
        r.note("frame 0 is not blank", &thumb.detail);
    }
    let (aok, aout, aerr) = run("ffmpeg", &[s("-v"), s("error"), s("-i"), file.clone(), s("-vf"), s("select=eq(n\\,0),scale=1:1"), s("-vsync"), s("0"), s("-frames:v"), s("1"), s("-f"), s("rawvideo"), s("-pix_fmt"), s("rgb24"), s("-")]);
    if !aok || aout.len() < 3 {
        die(&format!("ffmpeg could not average frame 0: {}", String::from_utf8_lossy(&aerr).trim()));
    }
    let hex = format!("#{:02x}{:02x}{:02x}", aout[0], aout[1], aout[2]);
    match &o.first_frame {
        Some(want) => {
            let w = want.trim_start_matches('#');
            if w.len() != 6 || !w.chars().all(|c| c.is_ascii_hexdigit()) {
                die(&format!("--first-frame wants #rrggbb, got '{want}'"));
            }
            let tol: f64 = o.tol.as_deref().and_then(|v| v.parse().ok()).unwrap_or(8.0);
            let wr = i32::from_str_radix(&w[0..2], 16).unwrap_or(0);
            let wg = i32::from_str_radix(&w[2..4], 16).unwrap_or(0);
            let wb = i32::from_str_radix(&w[4..6], 16).unwrap_or(0);
            let off = [(aout[0] as i32 - wr).abs(), (aout[1] as i32 - wg).abs(), (aout[2] as i32 - wb).abs()];
            r.say(off.iter().all(|v| *v as f64 <= tol), &format!("decoded first frame averages {hex}"), &format!("expected {want} +/- {} per channel (off by {}/{}/{})", fmt0(tol), off[0], off[1], off[2]));
        }
        None => r.note("no --first-frame given", &format!("decoded first frame averages {hex}; nothing asserted (a transparent or non-uniform first frame has no single right colour)")),
    }

    fidelity_section(&mut r, &o, &o.film.clone(), &file, frame);
    if o.loop_seam {
        loop_section(&mut r, &file, n, want_w, want_h);
    }

    println!("\n{}", "=".repeat(DASHES));
    if r.fails > 0 {
        println!("VERIFY-EXPORT: FAIL   {} of {} checks failed", r.fails, r.checks);
        1
    } else {
        println!("VERIFY-EXPORT: PASS   {}/{} checks", r.checks, r.checks);
        0
    }
}

/// JS `toFixed(0)`-ish for the sizes and counts in the labels.
fn fmt0(v: f64) -> String {
    if v.is_finite() {
        format!("{:.0}", v)
    } else {
        "?".into()
    }
}

/// The first number after `key` in `text`, as `Number(match[1])` does in the JS.
fn regex_number(text: &str, key: &str) -> Option<f64> {
    let i = text.find(key)? + key.len();
    let tail = text[i..].trim_start();
    let t: String = tail.chars().take_while(|c| c.is_ascii_digit() || *c == '-' || *c == '.' || *c == 'e' || *c == '+').collect();
    if t.is_empty() || t == "-" {
        return None;
    }
    t.parse().ok()
}

// ---------------------------------------------------------------- 1c. sync and shape

const SR: usize = 48000;

/// The film's own mix, at 48 kHz stereo: its `audio` track and every `sound` cue, delayed to the
/// frame it belongs to and mixed under the track - the same mix the renderer's mux script builds.
/// The JS asks the page for this (`s.audio(48000)`); here ffmpeg makes it from the same sources.
fn master_mix(film: &Film) -> Option<(Vec<f32>, Vec<f32>)> {
    let mut args: Vec<String> = vec![s("-v"), s("error")];
    let mut n_in = 0;
    if let Some(a) = &film.audio {
        args.push(s("-i"));
        args.push(a.clone());
        n_in += 1;
    }
    for (_, p, _) in &film.cues {
        args.push(s("-i"));
        args.push(p.clone());
        n_in += 1;
    }
    if n_in == 0 {
        return None;
    }
    let base = if film.audio.is_some() { 1 } else { 0 };
    let mut parts: Vec<String> = Vec::new();
    for (k, (fr, _, lv)) in film.cues.iter().enumerate() {
        let ms = (*fr as f64 / film.fps * 1000.0).round() as i64;
        parts.push(format!("[{}:a]volume={lv},adelay={ms}|{ms}[c{k}]", base + k));
    }
    let ins: String = (0..film.cues.len()).map(|k| format!("[c{k}]")).collect();
    let fc = if film.cues.is_empty() {
        String::from("[0:a]anull[a]")
    } else if film.audio.is_some() {
        format!("{};[1:a]{ins}amix=inputs={}:duration=longest[a]", parts.join(";"), n_in)
    } else {
        format!("{};{ins}amix=inputs={}:duration=longest[a]", parts.join(";"), n_in)
    };
    args.extend([s("-filter_complex"), fc, s("-map"), s("[a]"), s("-f"), s("f32le"), s("-ac"), s("2"), s("-ar"), SR.to_string(), s("-")]);
    let (ok, out, err) = run("ffmpeg", &args);
    if !ok {
        die(&format!("ffmpeg could not build the master mix: {}", String::from_utf8_lossy(&err).trim()));
    }
    Some(split_stereo(&out))
}

fn split_stereo(bytes: &[u8]) -> (Vec<f32>, Vec<f32>) {
    let n = bytes.len() / 4;
    let mut all: Vec<f32> = Vec::with_capacity(n);
    for i in 0..n {
        let b = [bytes[4 * i], bytes[4 * i + 1], bytes[4 * i + 2], bytes[4 * i + 3]];
        all.push(f32::from_le_bytes(b));
    }
    let frames = all.len() / 2;
    let mut l = Vec::with_capacity(frames);
    let mut rr = Vec::with_capacity(frames);
    for i in 0..frames {
        l.push(all[2 * i]);
        rr.push(all[2 * i + 1]);
    }
    (l, rr)
}

fn mono(l: &[f32], r: &[f32]) -> Vec<f32> {
    let n = l.len().min(r.len());
    (0..n).map(|i| 0.5 * (l[i] + r[i])).collect()
}

/// Lag (in samples; + = the decoded sound is late) of `dec` against `ref` around time `t` (s).
/// A port of `xcorrOffset` in avsync.mjs: win 0.3 s, max lag 40 ms, sub-sample by a parabola
/// through the peak.
fn xcorr_offset(reference: &[f32], dec: &[f32], t: f64, sr: f64) -> (f64, f64, f64) {
    let win = 0.3f64;
    let max_lag_ms = 40.0f64;
    let w = (win * sr).round() as isize;
    let a = (0f64).max((t * sr).round() - (w as f64) / 3.0) as isize;
    let b = (reference.len() as isize).min(a + w);
    let l = ((max_lag_ms / 1000.0) * sr).round() as isize;
    let mut e = 0f64;
    for i in a..b {
        let v = reference[i as usize] as f64;
        e += v * v;
    }
    if e < 1e-9 {
        return (f64::NAN, f64::NAN, 0.0);
    }
    let at = |lag: isize| -> f64 {
        let mut sum = 0f64;
        let mut d = 0f64;
        for i in a..b {
            let j = i + lag;
            let v = if j >= 0 && (j as usize) < dec.len() { dec[j as usize] as f64 } else { 0.0 };
            sum += reference[i as usize] as f64 * v;
            d += v * v;
        }
        if d > 0.0 {
            sum / (e * d).sqrt()
        } else {
            0.0
        }
    };
    let mut best: isize = 0;
    let mut bc = f64::NEG_INFINITY;
    for lag in -l..=l {
        let v = at(lag);
        if v > bc {
            bc = v;
            best = lag;
        }
    }
    // the parabola needs the neighbours of the winning lag, which the sweep above may have passed
    let prev = at(best - 1);
    let next = at(best + 1);
    let den = prev - 2.0 * bc + next;
    let frac = if den < 0.0 { 0.5 * (prev - next) / den } else { 0.0 };
    let lag = best as f64 + frac.max(-0.5).min(0.5);
    (lag, (lag / sr) * 1000.0, bc)
}

/// The onset time (s) of the sound that starts nearest `t` in [t - 50 ms, t + 80 ms], or NaN:
/// the first 1 ms hop whose energy rises 12 dB over the quiet just before the window.
fn onset_near(x: &[f32], t: f64, sr: f64) -> f64 {
    let before = 0.05f64;
    let after = 0.08f64;
    let rise_db = 12.0f64;
    let hop = ((1.0 / 1000.0) * sr).round().max(1.0) as usize;
    let energy = |i: usize| -> f64 {
        let mut sum = 0f64;
        let hi = (i + hop).min(x.len());
        for k in i..hi {
            let v = x[k] as f64;
            sum += v * v;
        }
        sum / hop as f64
    };
    let a = (0f64).max(((t - before) * sr).round()) as usize;
    let b = (x.len().saturating_sub(hop)).min(((t + after) * sr).round() as usize);
    let mut pre: Vec<f64> = Vec::new();
    let p0 = (a as f64 - (0.06 * sr).round()).max(0.0) as usize;
    let mut i = p0;
    while i < a {
        pre.push(energy(i));
        i += hop;
    }
    pre.sort_by(|p, q| p.partial_cmp(q).unwrap_or(std::cmp::Ordering::Equal));
    let floor = pre.get(pre.len() >> 1).copied().unwrap_or(0.0).max(1e-10);
    let thr = floor * 10f64.powf(rise_db / 10.0);
    let mut i = a;
    while i < b {
        if energy(i) > thr {
            return i as f64 / sr;
        }
        i += hop;
    }
    f64::NAN
}

/// Whether a film's sound has the shape of a finished piece: it starts with the picture, never
/// drops out mid-film, and ends with the film. 100 ms blocks against the mix's own body level.
struct Shape {
    problems: Vec<String>,
    first_s: f64,
    end_s: f64,
    hole_s: f64,
}

fn film_shape(l: &[f32], r: &[f32], sr: f64, fps: f64, quiet: &[(usize, usize)]) -> Shape {
    let block = (sr * 0.1).round() as usize;
    let nb = l.len() / block;
    let mut lv: Vec<f64> = Vec::with_capacity(nb);
    for b in 0..nb {
        let mut sum = 0f64;
        for i in b * block..(b + 1) * block {
            let a = l[i] as f64;
            let c = r[i] as f64;
            sum += a * a + c * c;
        }
        lv.push(10.0 * (sum / (2.0 * block as f64) + 1e-20).log10());
    }
    let mut active: Vec<f64> = lv.iter().copied().filter(|v| *v > -70.0).collect();
    active.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let body = if active.is_empty() { f64::NEG_INFINITY } else { active[active.len() / 2] };
    let quiet_s: Vec<(f64, f64)> = quiet.iter().map(|(a, b)| (*a as f64 / fps, *b as f64 / fps)).collect();
    let declared = |t0: f64, t1: f64| quiet_s.iter().any(|(a, b)| *a <= t0 + 0.05 && *b >= t1 - 0.05);
    let silent = |b: usize| lv[b] < body - 30.0;
    if !body.is_finite() {
        return Shape { problems: vec![format!("the whole film is silent")], first_s: f64::NAN, end_s: f64::NAN, hole_s: 0.0 };
    }
    let mut problems: Vec<String> = Vec::new();
    let mut first = 0usize;
    while first < nb && lv[first] < body - 20.0 {
        first += 1;
    }
    let first_s = first as f64 / 10.0;
    if first_s > 0.5 && !declared(0.0, first_s) {
        problems.push(format!("nothing reaches body level until {}", clock(first_s)));
    }
    let mut last = nb as isize - 1;
    while last >= 0 && silent(last as usize) {
        last -= 1;
    }
    let end_s = (nb as isize - 1 - last) as f64 / 10.0;
    if end_s > 0.5 && !declared((last + 1) as f64 / 10.0, nb as f64 / 10.0) {
        problems.push(format!("the sound stops at {} and the picture runs {:.1} s more", clock((last + 1) as f64 / 10.0), end_s));
    }
    let mut hole_s = 0f64;
    let mut b = first as isize;
    while b <= last {
        if !silent(b as usize) {
            b += 1;
            continue;
        }
        let a = b;
        while b <= last && silent(b as usize) {
            b += 1;
        }
        let d = (b - a) as f64 / 10.0;
        if d > hole_s {
            hole_s = d;
        }
        if d > 0.25 && !declared(a as f64 / 10.0, b as f64 / 10.0) {
            problems.push(format!("a {:.1} s hole at {}", d, clock(a as f64 / 10.0)));
        }
    }
    Shape { problems, first_s, end_s, hole_s }
}

fn clock(s: f64) -> String {
    format!("{}:{:04.1}", (s / 60.0).floor() as i64, s % 60.0)
}

fn sync_section(r: &mut Report, film: &Film, file: &str, n: usize, want_dur: f64, slack: f64) {
    let _ = (want_dur, slack);
    head("1c", "SYNC  the delivered sound sits on the picture's frames");
    let (ok, out, err) = run("ffmpeg", &[s("-v"), s("error"), s("-i"), file.to_string(), s("-map"), s("0:a:0"), s("-f"), s("f32le"), s("-ac"), s("2"), s("-ar"), SR.to_string(), s("-")]);
    if !ok {
        die(&format!("ffmpeg could not decode the audio: {}", String::from_utf8_lossy(&err).trim()));
    }
    let (dl, dr) = split_stereo(&out);
    let master = master_mix(film);
    let (ml, mr) = match master {
        Some(v) => v,
        None => (Vec::new(), Vec::new()),
    };
    let shape = film_shape(&dl, &dr, SR as f64, film.fps, &[]);
    r.say(
        shape.problems.is_empty(),
        &format!("the sound has a finished shape (starts {:.1} s, longest hole {:.1} s, dead air at the end {:.1} s)", shape.first_s, shape.hole_s, shape.end_s),
        if shape.problems.is_empty() { "sound from the start, no hole over 0.25 s, the last sound within 0.5 s of the end".to_string() } else { shape.problems.join("; ") },
    );
    let reference = mono(&ml, &mr);
    let got = mono(&dl, &dr);
    let tol: f64 = 1.0;
    // A sync marker is a place the picture and the sound must agree. The JS film declares them in
    // `meta.sync` (the presses and the impact of a launch film); here a film declares them by
    // naming its cues - `sound <frame> <path>` - and the cue's file is the label. A film with no
    // cues gets three evenly spaced points, exactly as the JS does for a film with no meta.sync.
    let has_markers = !film.cues.is_empty();
    let marks: Vec<(usize, String)> = if has_markers {
        film.cues.iter().map(|(f, p, _)| (*f, p.clone())).collect()
    } else {
        vec![
            (((0.25 * n as f64).round()) as usize, "25 % in".to_string()),
            (((0.5 * n as f64).round()) as usize, "50 % in".to_string()),
            (((0.75 * n as f64).round()) as usize, "75 % in".to_string()),
        ]
    };
    if !has_markers {
        r.note("no sync markers in meta.sync", "checking three points of the mix instead (a launch template film names its presses and its impact)");
    }
    for (frame, label) in &marks {
        let t = *frame as f64 / film.fps;
        let (_, ms, corr) = xcorr_offset(&reference, &got, t, SR as f64);
        if !ms.is_finite() {
            r.note(&format!("frame {frame} ({label}): the master is silent there"), "nothing to line up");
            continue;
        }
        let sign = if ms >= 0.0 { "+" } else { "" };
        r.say(
            ms.abs() <= tol && corr > 0.5,
            &format!("frame {frame} {label}: decoded vs master {sign}{ms:.2} ms"),
            &format!("limit {} ms (correlation {corr:.3})", fmt0(tol)),
        );
        // the cue's attack, heard in the file, against where the master put it: a sound may be
        // designed to lead its hit, so the frame itself is the master's truth
        if has_markers {
            let on = onset_near(&got, t, SR as f64);
            let want = onset_near(&reference, t, SR as f64);
            if on.is_finite() && want.is_finite() {
                r.say(
                    (on - want).abs() * 1000.0 <= 5.0,
                    &format!("frame {frame} {label}: the attack starts {:.1} ms from its frame", (on - t) * 1000.0),
                    &format!("the master's attack is at {:.1} ms (the sound's own lead); delivered within 5 ms of it (AAC pre-echo can pull a sharp attack a few ms early)", (want - t) * 1000.0),
                );
            } else {
                r.note(&format!("frame {frame} {label}: no attack found within 80 ms"), "a soft attack; the cross-correlation above is the sync measurement");
            }
        }
    }
}

// ---------------------------------------------------------------- 1d. the true peak

fn peak_section(r: &mut Report, _film: &Film, file: &str, o: &Opts) {
    head("1d", "PEAK  the true peak of the file as delivered (after the encode)");
    let (_, so, se) = run("ffmpeg", &[s("-v"), s("info"), s("-nostats"), s("-i"), file.to_string(), s("-map"), s("0:a:0"), s("-af"), s("ebur128=peak=true"), s("-f"), s("null"), s("-")]);
    let txt = format!("{}{}", String::from_utf8_lossy(&so), String::from_utf8_lossy(&se));
    let tp = after_key(&txt, "True peak:", "Peak:");
    let il = after_key(&txt, "Integrated loudness:", "I:");
    let tp = match tp {
        Some(v) => v,
        None => {
            let tail: Vec<&str> = txt.split('\n').rev().take(4).collect();
            r.note("true peak unreadable from ffmpeg's ebur128", &tail.into_iter().rev().collect::<Vec<_>>().join(" "));
            return;
        }
    };
    if o.delivery {
        r.say(tp <= -1.0, &format!("true peak after the encode {tp:.2} dBTP"), &format!("ceiling -1 dBTP; integrated {} LUFS", il.map(|v| format!("{v:.1}")).unwrap_or_else(|| "?".into())));
        let lk = il.unwrap_or(f64::NAN);
        r.say(lk.is_finite() && lk >= -19.0 && lk <= -13.0, &format!("integrated loudness {} LUFS", if lk.is_finite() { format!("{lk:.1}") } else { "?".into() }), "-19..-13 (the delivery master puts gentle films at -16, dense at -14)");
        if lk.is_finite() && lk < -17.0 && lk >= -19.0 {
            r.note(&format!("quiet: {lk:.1} LUFS"), "its peaks hold it down: in a score, stagger the bass under the loudest downbeat and roll the big chord (music/README.md, Peaks); in effects, soften the sharpest cue's attack or lower it a little so the rest can come up");
        }
    } else {
        let over = if tp > -1.0 { "  (over -1: --delivery fails this)" } else { "" };
        r.note(&format!("true peak after the encode {tp:.2} dBTP{over}"), &format!("integrated {} LUFS", il.map(|v| format!("{v:.1}")).unwrap_or_else(|| "?".into())));
    }
}

/// The number after `inner` following `outer` in a multi-line ffmpeg report (`True peak:` then
/// `Peak:`), which is what the JS regexes match.
fn after_key(text: &str, outer: &str, inner: &str) -> Option<f64> {
    let i = text.find(outer)? + outer.len();
    let j = text[i..].find(inner)? + i + inner.len();
    let tail = text[j..].trim_start();
    let t: String = tail.chars().take_while(|c| c.is_ascii_digit() || *c == '-' || *c == '.').collect();
    if t.is_empty() || t == "-" {
        return None;
    }
    t.parse().ok()
}

// ---------------------------------------------------------------- 2. the first frame

struct Thumb {
    blank: bool,
    unknown: bool,
    detail: String,
}

/// Thumbnail guard, a port of `firstFrameBlank` in thumb.mjs: decoded frame 0 at thumbnail size is
/// near-blank when it is one flat tone - a tiny luma spread, or almost every pixel within 6 levels
/// of the median. A small logo on a blank ground still counts as blank, on purpose.
fn first_frame_blank(file: &str) -> Thumb {
    const W: usize = 96;
    const H: usize = 54;
    let (ok, out, err) = run("ffmpeg", &[s("-v"), s("error"), s("-i"), file.to_string(), s("-vf"), s("select=eq(n\\,0),scale=96:54:flags=area"), s("-vsync"), s("0"), s("-frames:v"), s("1"), s("-f"), s("rawvideo"), s("-pix_fmt"), s("gray"), s("-")]);
    if !ok || out.len() != W * H {
        let why = String::from_utf8_lossy(&err).trim().to_string();
        return Thumb { blank: false, unknown: true, detail: format!("could not decode frame 0: {}", if why.is_empty() { "short read".to_string() } else { why }) };
    }
    let n = out.len();
    let mean = out.iter().map(|v| *v as f64).sum::<f64>() / n as f64;
    let sd = (out.iter().map(|v| (*v as f64 - mean).powi(2)).sum::<f64>() / n as f64).sqrt();
    let mut sorted: Vec<u8> = out.clone();
    sorted.sort_unstable();
    let med = sorted[n >> 1];
    let flat = out.iter().filter(|v| (**v as i32 - med as i32).abs() <= 6).count() as f64 / n as f64;
    Thumb { blank: sd < 3.0 || flat >= 0.985, unknown: false, detail: format!("luma spread {sd:.1}, {:.1}% of pixels within 6 levels of {med}", flat * 100.0) }
}

// ---------------------------------------------------------------- 3. fidelity to the source

/// `--fidelity-psnr N`: the decoded frame against the frame the source drew. The source frame is
/// drawn by this same binary (`--script <film> --frames <FRAME+1>`, so the run stops on the frame
/// asked for), which is what `s.frame(FRAME)` gives the JS.
fn fidelity_section(r: &mut Report, o: &Opts, film_path: &str, file: &str, frame: usize) {
    let bar = match &o.fidelity_psnr {
        Some(v) => v.clone(),
        None => return,
    };
    let bar_v: f64 = bar.parse().unwrap_or(f64::NAN);
    head("3", "FIDELITY  the decoded frame is the frame the source drew");
    let tmp = std::env::temp_dir().join("cute3d-verify");
    if let Err(e) = std::fs::create_dir_all(&tmp) {
        die(&format!("could not make {}: {e}", tmp.display()));
    }
    let stem = tmp.join("source");
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => die(&format!("could not find this binary to draw the source frame: {e}")),
    };
    let st = Command::new(&exe)
        .arg(&stem)
        .args(["--script", film_path, "--frames", &(frame + 1).to_string()])
        // the renderer's own progress lines ("FILM 2 spans", "CUTAWAY frame 0") go to stderr; the
        // JS prints none of them, so a parity run would differ by them and nothing else.
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let drawn = tmp.join(format!("source_{frame:04}.png"));
    match st {
        Ok(s) if s.success() && drawn.exists() => {}
        Ok(s) => die(&format!("this binary could not draw source frame {frame} (exit {s}); --fidelity-psnr needs a renderer that runs here")),
        Err(e) => die(&format!("could not run this binary to draw source frame {frame}: {e}")),
    }
    let dec = tmp.join(format!("decoded-{frame}.png"));
    let (ok, _, err) = run("ffmpeg", &[s("-v"), s("error"), s("-i"), file.to_string(), s("-vf"), format!("select=eq(n\\,{frame})"), s("-vsync"), s("0"), s("-frames:v"), s("1"), s("-y"), dec.to_string_lossy().to_string()]);
    if !ok {
        die(&format!("ffmpeg could not lift frame {frame}: {}", String::from_utf8_lossy(&err).trim()));
    }
    let (_, so, se) = run("ffmpeg", &[s("-v"), s("error"), s("-i"), dec.to_string_lossy().to_string(), s("-i"), drawn.to_string_lossy().to_string(), s("-lavfi"), s("psnr=stats_file=-"), s("-f"), s("null"), s("-")]);
    let txt = format!("{}{}", String::from_utf8_lossy(&so), String::from_utf8_lossy(&se));
    let v = match txt.find("psnr_avg:") {
        Some(i) => {
            let tail: String = txt[i + 9..].chars().take_while(|c| c.is_ascii_digit() || *c == '.' || c.is_ascii_alphabetic()).collect();
            if tail.starts_with("inf") { f64::INFINITY } else { tail.parse().unwrap_or(f64::NAN) }
        }
        None => f64::NAN,
    };
    let shown = if v == f64::INFINITY { "inf".to_string() } else { format!("{v:.2}") };
    r.say(v >= bar_v, &format!("decoded frame {frame} vs source frame {frame}: {shown} dB"), &format!("bar {bar} dB"));
}

// ---------------------------------------------------------------- 4. the seam, if it loops

fn grab(file: &str, n: usize, w: usize, h: usize) -> Vec<u8> {
    let (ok, out, err) = run("ffmpeg", &[s("-v"), s("error"), s("-i"), file.to_string(), s("-vf"), format!("select=eq(n\\,{n}),scale={w}:{h}"), s("-vsync"), s("0"), s("-frames:v"), s("1"), s("-f"), s("rawvideo"), s("-pix_fmt"), s("gray"), s("-")]);
    if !ok {
        die(&format!("ffmpeg could not decode frame {n}: {}", String::from_utf8_lossy(&err).trim()));
    }
    if out.len() != w * h {
        die(&format!("frame {n} decoded to {} bytes, expected {}", out.len(), w * h));
    }
    out
}

fn changed(a: &[u8], b: &[u8], threshold: i32) -> f64 {
    let mut n = 0usize;
    for i in 0..a.len().min(b.len()) {
        if (a[i] as i32 - b[i] as i32).abs() > threshold {
            n += 1;
        }
    }
    n as f64 / a.len() as f64
}

fn loop_section(r: &mut Report, file: &str, n: usize, want_w: f64, want_h: f64) {
    head("4", "LOOP SEAM  the join reads like any other step of the loop");
    if n < 4 {
        r.note("film too short to judge a seam", &format!("{n} frames"));
        return;
    }
    let w = 270usize;
    let h = ((w as f64 * want_h) / want_w).round().max(2.0) as usize;
    let first = grab(file, 0, w, h);
    let last = grab(file, n - 1, w, h);
    let seam = changed(&last, &first, 4);
    let samples = 11usize.min(n - 1);
    let mut deltas: Vec<f64> = Vec::new();
    for i in 0..samples {
        let f = 1 + ((i * (n - 2)) as f64 / (samples.max(2) - 1) as f64).round() as usize;
        if f >= n {
            continue;
        }
        deltas.push(changed(&grab(file, f - 1, w, h), &grab(file, f, w, h), 4));
    }
    deltas.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let med = deltas.get(deltas.len() >> 1).copied().unwrap_or(0.0);
    let ceiling = (2.0 * med).max(0.005);
    r.say(seam <= ceiling, &format!("last-to-first step changes {:.2}% of the frame", seam * 100.0), &format!("mid-loop median {:.2}%, ceiling {:.2}% (2x median, 0.5% floor)", med * 100.0, ceiling * 100.0));
}
