//! CAPTIONS. The words a viewer reads in a film, as sidecar caption files: SubRip (`.srt`) and
//! WebVTT (`.vtt`), timed in the film's own frames. Ported from the engine's `tools/captions.mjs`
//! and the `toSrt` / `toVtt` / `wrap` / `stamp` helpers in `tools/avsync.mjs`; the bytes are the
//! same bytes, because a caption file is read by a platform, not by us.
//!
//!   cute3d-render captions <film>[-<shape>] [--captions captions.json] [--out out/<film>]
//!
//! THE ONE THING THIS CANNOT DO, and it says so instead of writing an empty file: the JavaScript
//! gets a film's captions by bundling `src/canvas-core/<film>.ts` with esbuild and reading
//! `meta.captions`, and it gets a `-9x16` shape's captions by calling that film's own `reshape()`.
//! The binary carries no TypeScript bundler and no reshape, so the captions come in as JSON with
//! `--captions`: the array itself, a film object with `meta.captions`, or one with `captions`.
//! Without it the command is a FAIL at exit 1 that says exactly this - a tool that cannot look is
//! never a pass, and an empty .srt would look like a film with no words.
//!
//! A caption entry is `{ "from": <frame>, "to": <frame>, "text": "..." }`, the shape `meta.captions`
//! has; `fps` comes from the same JSON (`meta.fps`, `fps`, or `--fps N`, default 30).

use serde_json::Value;

const USAGE: &str = "cute3d-render captions <film>[-<shape>] [--captions captions.json] [--out out/<film>]";

/// One caption, in frames, exactly as `meta.captions` carries it.
struct Cap {
    from: f64,
    to: f64,
    text: String,
}

pub fn dispatch(args: &[String]) -> Option<i32> {
    match args.first().map(|s| s.as_str()) {
        Some("captions") => Some(run(&args[1..])),
        _ => None,
    }
}

pub fn run(argv: &[String]) -> i32 {
    if argv.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return 0;
    }
    let opt = |k: &str| -> Option<String> {
        argv.iter().position(|a| a == k).and_then(|i| argv.get(i + 1)).cloned()
    };
    // facts.mjs's rule: the film is the first argument that is not a flag and not a flag's value.
    let takes = |a: &str| matches!(a, "--captions" | "--out" | "--fps");
    let name = argv
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || !takes(argv[i - 1].as_str())))
        .map(|(_, a)| a.clone());
    let Some(name) = name else {
        eprintln!("usage: {USAGE}");
        return 2;
    };

    // A .film carries its captions on its own `shot` lines, so a film written in that format needs
    // nothing but this binary: no dump tool, no --captions. Every other name still needs --captions,
    // because the binary carries no TypeScript bundler to read meta.captions.
    let from_film = opt("--captions").is_none() && name.ends_with(".film");
    let (list, fps) = if from_film {
        match read_film_captions(&name, opt("--fps")) {
            Ok(v) => v,
            Err(why) => {
                eprintln!("captions: {why}");
                return 2;
            }
        }
    } else {
        let caps_file = match opt("--captions") {
            None => {
                let why = if is_shape(&name) {
                    "the binary cannot reshape a TypeScript film, so a shape's captions are its own"
                } else {
                    "the binary cannot read a TypeScript film's meta.captions"
                };
                eprintln!(
                    "captions: {name}: {why} (tools/captions.mjs bundles src/canvas-core/<film>.ts with esbuild and reads meta.captions); pass them with --captions <file.json>: the captions array, or a film object with meta.captions"
                );
                return 1;
            }
            Some(p) => p,
        };
        let text = match std::fs::read_to_string(&caps_file) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("captions: cannot read {caps_file}: {e}");
                return 2;
            }
        };
        let json: Value = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("captions: {caps_file} is not valid JSON: {e}");
                return 2;
            }
        };

        match read_captions(&json, opt("--fps")) {
            Ok(v) => v,
            Err(why) => {
                eprintln!("captions: {name}: {why}");
                return 2;
            }
        }
    };
    if list.is_empty() {
        // captions.mjs: a film with no meta.captions is an error, never an empty pair of files
        if from_film {
            eprintln!("captions: {name}: no shot line in the film carries a caption, so there is nothing to write");
        } else {
            eprintln!("captions: {name} has no meta.captions (a launch template film writes them; add your own to meta.captions)");
        }
        return 1;
    }

    let out = opt("--out").unwrap_or_else(|| format!("out/{name}"));
    let srt = format!("{out}.srt");
    let vtt = format!("{out}.vtt");
    if let Some(dir) = std::path::Path::new(&out).parent() {
        if !dir.as_os_str().is_empty() {
            if let Err(e) = std::fs::create_dir_all(dir) {
                eprintln!("captions: cannot make {}: {e}", dir.display());
                return 2;
            }
        }
    }
    if let Err(e) = std::fs::write(&srt, to_srt(&list, fps)) {
        eprintln!("captions: cannot write {srt}: {e}");
        return 2;
    }
    if let Err(e) = std::fs::write(&vtt, to_vtt(&list, fps)) {
        eprintln!("captions: cannot write {vtt}: {e}");
        return 2;
    }
    println!("captions: {} cues -> {}, {}", list.len(), resolve(&srt), resolve(&vtt));
    0
}

/// `<film>-<shape>`: the four shapes `names.mjs` knows. Kept only so the refusal can say why.
fn is_shape(name: &str) -> bool {
    ["-16x9", "-1x1", "-4x5", "-9x16"].iter().any(|s| name.ends_with(s))
}

fn field<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(m) => m.get(key),
        _ => None,
    }
}

/// The captions and the frame rate out of the JSON `--captions` was given.
fn read_captions(v: &Value, fps_opt: Option<String>) -> Result<(Vec<Cap>, f64), String> {
    let list = if let Some(a) = v.as_array() {
        a
    } else if let Some(a) = field(v, "captions").and_then(|c| c.as_array()) {
        a
    } else if let Some(a) = field(v, "meta").and_then(|m| field(m, "captions")).and_then(|c| c.as_array()) {
        a
    } else {
        return Err("--captions has no captions: give the captions array, or a film object with meta.captions".to_string());
    };
    let fps = match fps_opt {
        Some(s) => s.parse::<f64>().map_err(|_| format!("--fps wants a number, got '{s}'"))?,
        None => field(v, "fps")
            .or_else(|| field(v, "meta").and_then(|m| field(m, "fps")))
            .and_then(|f| f.as_f64())
            .unwrap_or(30.0),
    };
    if !(fps > 0.0) {
        return Err(format!("fps {fps} is not a frame rate"));
    }
    let mut out = Vec::with_capacity(list.len());
    for (i, c) in list.iter().enumerate() {
        let from = field(c, "from").and_then(|x| x.as_f64());
        let to = field(c, "to").and_then(|x| x.as_f64());
        let text = field(c, "text").and_then(|x| x.as_str());
        match (from, to, text) {
            (Some(from), Some(to), Some(text)) => out.push(Cap { from, to, text: text.to_string() }),
            _ => return Err(format!("caption {} is not {{ from, to, text }} in frames", i + 1)),
        }
    }
    Ok((out, fps))
}

/// The captions and the frame rate out of a `.film` file: one caption per `shot` line, in frames,
/// which is exactly the `{from, to, text}` an engine film carries in `meta.captions`.
///
/// The lines are read with the grammar `load_script` in `main.rs` uses - `fps <n>` and
/// `shot <start> <end> <preset> <lens_in> <lens_out> <roll> <dist> <look> "caption"` - and a shot
/// line that would make the renderer panic makes this fail with the same words, so the two readers
/// cannot disagree about what a caption is. Every other line in the file is none of this command's
/// business and is skipped, not validated: `captions` must not refuse a film over a prop it does
/// not draw.
///
/// One deliberate translation: `" | "` inside a caption is the board style's own two-line split, not
/// text a viewer reads, so it becomes a single space here. The pipe never reaches a .srt.
fn read_film_captions(path: &str, fps_opt: Option<String>) -> Result<(Vec<Cap>, f64), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let mut fps = 30.0f64;
    let mut out: Vec<Cap> = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((head, rest)) = line.split_once(' ') else { continue };
        match head.trim_end_matches(':') {
            "fps" => {
                if let Ok(v) = rest.trim().parse::<f64>() {
                    if v > 0.0 {
                        fps = v;
                    }
                }
            }
            "shot" => {
                let q0 = rest
                    .find('"')
                    .ok_or_else(|| format!("{path}:{}: shot line has no quoted caption", n + 1))?;
                let q1 = rest.rfind('"').unwrap_or(q0);
                if q1 <= q0 {
                    return Err(format!("{path}:{}: shot line has no quoted caption", n + 1));
                }
                let fields: Vec<&str> = rest[..q0].split_whitespace().collect();
                if fields.len() != 8 {
                    return Err(format!(
                        "{path}:{}: shot needs 8 fields before the caption (start end preset lens_in lens_out roll dist look), found {}",
                        n + 1,
                        fields.len()
                    ));
                }
                let from: f64 = fields[0]
                    .parse()
                    .map_err(|_| format!("{path}:{}: bad start frame {:?}", n + 1, fields[0]))?;
                let to: f64 = fields[1]
                    .parse()
                    .map_err(|_| format!("{path}:{}: bad end frame {:?}", n + 1, fields[1]))?;
                if to <= from {
                    return Err(format!(
                        "{path}:{}: end frame {to} is not after start frame {from}",
                        n + 1
                    ));
                }
                let caption = rest[q0 + 1..q1].replace(" | ", " ");
                if caption.trim().is_empty() {
                    continue;
                }
                out.push(Cap { from, to, text: caption });
            }
            _ => {}
        }
    }
    let fps = match fps_opt {
        Some(s) => s.parse::<f64>().map_err(|_| format!("--fps wants a number, got '{s}'"))?,
        None => fps,
    };
    if !(fps > 0.0) {
        return Err(format!("fps {fps} is not a frame rate"));
    }
    Ok((out, fps))
}

/// `stamp`: hh:mm:ss<sep>mmm, from a time in seconds. `Math.round` on a positive number is `round`.
fn stamp(sec: f64, sep: char) -> String {
    let ms = sec * 1000.0;
    let ms = ms.round() as i64;
    let h = ms / 3_600_000;
    let m = (ms / 60_000) % 60;
    let s = (ms / 1000) % 60;
    format!("{h:02}:{m:02}:{s:02}{sep}{:03}", ms % 1000)
}

/// `wrap`: at most two lines, the second taking whatever is left over. `split(/\s+/)` is not
/// `split_whitespace` - a leading or trailing run of whitespace yields an empty first or last
/// piece in JavaScript, and the pieces are joined with single spaces, so this follows it exactly.
fn wrap(s: &str) -> Vec<String> {
    let width = 42;
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    for w in split_ws(s) {
        let joined = format!("{line} {w}");
        if joined.trim().chars().count() > width && !line.is_empty() {
            out.push(line);
            line = w;
        } else {
            line = joined.trim().to_string();
        }
    }
    out.push(line);
    if out.len() > 2 {
        vec![out[0].clone(), out[1..].join(" ")]
    } else {
        out
    }
}

/// JavaScript's `String.prototype.split(/\s+/)`, including the empty pieces at the ends.
fn split_ws(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in s.chars() {
        if ch.is_whitespace() {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(ch);
        }
    }
    out.push(cur);
    out
}

fn to_srt(caps: &[Cap], fps: f64) -> String {
    caps.iter()
        .enumerate()
        .map(|(i, c)| {
            format!(
                "{}\n{} --> {}\n{}\n",
                i + 1,
                stamp(c.from / fps, ','),
                stamp(c.to / fps, ','),
                wrap(&c.text).join("\n")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn to_vtt(caps: &[Cap], fps: f64) -> String {
    let body = caps
        .iter()
        .map(|c| {
            format!(
                "{} --> {}\n{}\n",
                stamp(c.from / fps, '.'),
                stamp(c.to / fps, '.'),
                wrap(&c.text).join("\n")
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!("WEBVTT\n\n{body}")
}

/// `path.resolve` for a path that need not exist yet: absolute and lexically normalised.
fn resolve(p: &str) -> String {
    let path = std::path::Path::new(p);
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("/")).join(path)
    };
    let mut out = std::path::PathBuf::new();
    for c in abs.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out.to_string_lossy().to_string()
}
