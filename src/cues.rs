//! CUES. A film's cue sheet: every event it says happens, with the frame it lands on, written out as
//! JSON for the sound mix (`tools/track.mjs mix`) and checked against an older sheet so a mix built
//! from a stale one is caught. Ported from the engine's `tools/cues.mjs` and the two pure functions it
//! borrows from `src/canvas-core/cues.ts`, `sheetCues` and `diffSheets` (with `diffCues` under it);
//! the written file and the printed lines are the same bytes, because the mix reads the file.
//!
//!   cute3d-render cues <film> [--cues cues.json] [--out out/<film>.cues.json]
//!   cute3d-render cues <film> --cues cues.json --check out/<film>.cues.json
//!
//! THE ONE THING THIS CANNOT DO, said loudly rather than quietly: the JavaScript reads a film's cues
//! by bundling `src/canvas-core/<film>.ts` with esbuild and importing it. The binary carries no
//! bundler, so the cues come in as JSON with `--cues`: the film's `cues` array, a film object with
//! `cues`, or one with `meta`. Without it the command is a FAIL at exit 1 that says this.
//!
//! WHAT IS NOT HERE, and why: `cueSheet` / `cueFrame` / `withCues` / `invertRemap` resolve a cue
//! declared as a SCENE time through the film's time maps. Those maps are functions in TypeScript, and
//! by the time a film object exists the resolution has already happened - `film.cues` is the resolved
//! sheet - so the binary only ever needs the data half: `sheetCues` (name, frame, time, sound, sync)
//! and the sheet diffs. Nothing is approximated.

use serde_json::Value;

const USAGE: &str = "cute3d-render cues <film> [--cues cues.json] [--out out/<film>.cues.json] [--check out/<film>.cues.json]";

#[derive(Clone)]
pub(crate) struct Cue {
    name: String,
    frame: i64,
    t: f64,
    sound: Option<String>,
    sync: bool,
    note: Option<String>,
}

pub fn dispatch(args: &[String]) -> Option<i32> {
    match args.first().map(|s| s.as_str()) {
        Some("cues") => Some(run(&args[1..])),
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
    let takes = |a: &str| matches!(a, "--cues" | "--out" | "--check" | "--fps" | "--duration-frames");
    let name = argv
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || !takes(argv[i - 1].as_str())))
        .map(|(_, a)| a.clone());
    let Some(name) = name else {
        eprintln!("usage: {USAGE}");
        return 2;
    };

    // A .film states its cues on its own `sound` lines, so a film written in that format needs
    // nothing but this binary. Any other name still needs --cues: the binary carries no bundler.
    let from_film = opt("--cues").is_none() && name.ends_with(".film");
    let mut cues_file = String::new();
    let (cues, fps, duration) = if from_film {
        match film_sheet(&name, opt("--fps")) {
            Ok(v) => v,
            Err(why) => {
                eprintln!("cues: {why}");
                return 2;
            }
        }
    } else {
    cues_file = match opt("--cues") {
        None => {
            eprintln!(
                "cues: {name}: the binary cannot read a TypeScript film's cues (tools/cues.mjs bundles src/canvas-core/<film>.ts with esbuild and imports it); pass them with --cues <file.json>: the film's cues array, or a film object with cues / meta"
            );
            return 1;
        }
        Some(p) => p,
    };
    let text = match std::fs::read_to_string(&cues_file) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("cues: cannot read {cues_file}: {e}");
            return 2;
        }
    };
    let json: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("cues: {cues_file} is not valid JSON: {e}");
            return 2;
        }
    };

    let (raw, fps, duration) = match read_film(&json, opt("--fps"), opt("--duration-frames")) {
        Ok(v) => v,
        Err(why) => {
            eprintln!("cues: {why}");
            return 2;
        }
    };
    if raw.is_empty() {
        // cues.mjs's own sentence, and its exit code: a film with no cue sheet is a loud 2
        eprintln!(
            "cues: {name} declares no cues. Wrap the film: export const {name} = withCues(film, [{{ name: \"x-lock\", at: {{ scene: 22, through: [master] }} }}, ...]) (src/canvas-core/cues.ts). Sound and sync are cued from these, never from a hand-copied timing file."
        );
        return 2;
    }
    (sheet_cues(&raw, fps), fps, duration)
    };
    if cues.is_empty() {
        eprintln!("cues: {name}: no sound line in the film, so there is no cue sheet to write");
        return 2;
    }

    if let Some(path) = opt("--check") {
        let was = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(_) => {
                eprintln!("cues: no sheet at {path}");
                return 2;
            }
        };
        let was: Value = match serde_json::from_str(&was) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("cues: {path} is not valid JSON: {e}");
                return 2;
            }
        };
        let d = diff_sheets(&was, fps, duration, &cues);
        if !d.is_empty() {
            println!("CUES  {name}: the sheet {path} is out of date, so is any mix built from it:");
            for x in &d {
                println!("  {x}");
            }
            // The one line that deliberately differs from cues.mjs: its own hint says `node
            // tools/cues.mjs`, and in a tree with no Node that sends a person to a command that
            // cannot run. The verdict, the diagnosis and every check line above are byte-identical.
            let how = if from_film {
                format!("cute3d-render cues {name} --out {path}")
            } else {
                format!("cute3d-render cues {name} --cues {cues_file} --out {path}")
            };
            println!("fix: {how}, then rebuild the mix (the mix step is still the engine's: node tools/track.mjs mix ...)\nVERDICT: FAIL");
            return 1;
        }
        println!("CUES  {name}: {} cues match {path}\nVERDICT: PASS", cues.len());
        return 0;
    }

    let out = opt("--out").unwrap_or_else(|| format!("out/{name}.cues.json"));
    if let Some(dir) = std::path::Path::new(&out).parent() {
        if !dir.as_os_str().is_empty() {
            if let Err(e) = std::fs::create_dir_all(dir) {
                eprintln!("cues: cannot make {}: {e}", dir.display());
                return 2;
            }
        }
    }
    let body = sheet_json(&name, fps, duration, &cues);
    if let Err(e) = std::fs::write(&out, body) {
        eprintln!("cues: cannot write {out}: {e}");
        return 2;
    }
    println!("CUES  {name}: {} cues over {} s -> {}", cues.len(), js_num(round4(duration as f64 / fps)), resolve(&out));
    for c in &cues {
        println!(
            "  {:>6}  {:>8} s  {:<24} {}{}",
            c.frame,
            format!("{:.3}", c.t),
            c.name,
            c.sound.clone().unwrap_or_default(),
            if c.sync { "  (sync marker)" } else { "" }
        );
    }
    0
}

/// The sheet a `.film` asks for, read from its own `sound` lines.
///
/// A cue's NAME is its sound file's stem, and when one stem is used more than once the second and
/// later carry ` #k` in film order, so the sheet stays unique and reproducible. A cue from a `.film`
/// carries sync ABSENT, never false: the format has no sync field, and absent and false are
/// different claims about a cue. The extra keys a line may carry (kind, variant, gaindb, x, role,
/// label) are validated here through the same parser the renderer uses, so the two cannot disagree
/// about what a sound line says.
pub(crate) fn film_sheet(path: &str, fps_opt: Option<String>) -> Result<(Vec<Cue>, f64, i64), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let mut fps = 30.0f64;
    let mut duration: i64 = 0;
    let mut raw: Vec<crate::SoundCue> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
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
                // the last shot's end is the film's length; nothing else on the line is this
                // command's business
                let f: Vec<&str> = rest.split_whitespace().take(2).collect();
                if let Some(end) = f.get(1).and_then(|v| v.parse::<i64>().ok()) {
                    duration = duration.max(end);
                }
            }
            "sound" => raw.push(crate::parse_sound_line(rest, &format!("{path}:{}", n + 1))?),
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
    raw.sort_by_key(|c| c.frame);
    let mut seen: Vec<(String, usize)> = Vec::new();
    let mut out: Vec<Cue> = Vec::with_capacity(raw.len());
    for c in &raw {
        let stem = std::path::Path::new(&c.path)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| c.path.clone());
        let k = match seen.iter_mut().find(|(n, _)| *n == stem) {
            Some((_, k)) => {
                *k += 1;
                *k
            }
            None => {
                seen.push((stem.clone(), 1));
                1
            }
        };
        out.push(Cue {
            name: if k == 1 { stem.clone() } else { format!("{stem} #{k}") },
            frame: c.frame as i64,
            t: c.frame as f64 / fps,
            sound: Some(c.path.clone()),
            sync: false,
            note: None,
        });
    }
    Ok((out, fps, duration))
}

fn field<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(m) => m.get(key),
        _ => None,
    }
}

/// The cues, the frame rate and the length, out of the JSON `--cues` was given.
fn read_film(v: &Value, fps_opt: Option<String>, dur_opt: Option<String>) -> Result<(Vec<Value>, f64, i64), String> {
    let list = v
        .as_array()
        .or_else(|| field(v, "cues").and_then(|c| c.as_array()))
        .or_else(|| field(v, "meta").and_then(|m| field(m, "cues")).and_then(|c| c.as_array()))
        .ok_or("--cues has no cues: give the film's cues array, or a film object with cues / meta")?;
    let meta = field(v, "meta").unwrap_or(v);
    let fps = match fps_opt {
        Some(s) => s.parse::<f64>().map_err(|_| format!("--fps wants a number, got '{s}'"))?,
        None => field(meta, "fps").or_else(|| field(v, "fps")).and_then(|f| f.as_f64()).unwrap_or(30.0),
    };
    if !(fps > 0.0) {
        return Err(format!("fps {fps} is not a frame rate"));
    }
    let duration = match dur_opt {
        Some(s) => s.parse::<i64>().map_err(|_| format!("--duration-frames wants a whole number, got '{s}'"))?,
        None => field(meta, "durationFrames")
            .or_else(|| field(v, "durationFrames"))
            .and_then(|d| d.as_i64())
            .ok_or("--cues has no durationFrames: give the film object, or --duration-frames N")?,
    };
    Ok((list.clone(), fps, duration))
}

/// `sheetCues`: a resolved sheet passes through; a launch template film's sound cues (frame, kind,
/// variant, label - no name, no time) get a name, a time, and `kind:variant` as their sound.
fn sheet_cues(raw: &[Value], fps: f64) -> Vec<Cue> {
    let mut sorted: Vec<&Value> = raw.iter().collect();
    sorted.sort_by_key(|c| field(c, "frame").and_then(|f| f.as_i64()).unwrap_or(0));
    let mut seen: Vec<(String, usize)> = Vec::new();
    let mut out = Vec::with_capacity(sorted.len());
    for c in sorted {
        let frame = field(c, "frame").and_then(|f| f.as_i64()).unwrap_or(0);
        let name = field(c, "name").and_then(|n| n.as_str()).filter(|s| !s.is_empty());
        let t = field(c, "t").and_then(|x| x.as_f64());
        if let (Some(name), Some(t)) = (name, t) {
            out.push(Cue {
                name: name.to_string(),
                frame,
                t,
                sound: field(c, "sound").and_then(|s| s.as_str()).map(|s| s.to_string()),
                sync: field(c, "sync").map(|s| s.as_bool().unwrap_or(false)).unwrap_or(false),
                note: field(c, "note").and_then(|s| s.as_str()).map(|s| s.to_string()),
            });
            continue;
        }
        let base = name
            .map(|s| s.to_string())
            .or_else(|| field(c, "label").and_then(|s| s.as_str()).map(|s| s.to_string()))
            .or_else(|| field(c, "kind").and_then(|s| s.as_str()).map(|s| s.to_string()))
            .unwrap_or_else(|| "cue".to_string());
        let k = match seen.iter_mut().find(|(n, _)| *n == base) {
            Some((_, k)) => {
                *k += 1;
                *k
            }
            None => {
                seen.push((base.clone(), 1));
                1
            }
        };
        let sound = field(c, "sound")
            .and_then(|s| s.as_str())
            .map(|s| s.to_string())
            .or_else(|| {
                field(c, "kind").and_then(|k| k.as_str()).map(|kind| match field(c, "variant").and_then(|v| v.as_str()) {
                    Some(v) => format!("{kind}:{v}"),
                    None => kind.to_string(),
                })
            });
        out.push(Cue {
            name: if k == 1 { base.clone() } else { format!("{base} #{k}") },
            frame,
            t: frame as f64 / fps,
            sound,
            sync: field(c, "sync").map(|s| s.as_bool().unwrap_or(false)).unwrap_or(false),
            note: field(c, "note").and_then(|s| s.as_str()).map(|s| s.to_string()),
        });
    }
    out
}

/// `diffSheets`: frame rate, then length, then every cue by name.
fn diff_sheets(was: &Value, fps: f64, duration: i64, now: &[Cue]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let wfps = field(was, "fps").and_then(|f| f.as_f64());
    if wfps != Some(fps) {
        out.push(format!(
            "the film runs at {} fps now, {} fps when the sheet was written",
            js_num(fps),
            wfps.map(js_num).unwrap_or_else(|| "no".to_string())
        ));
    }
    let wdur = field(was, "durationFrames").and_then(|d| d.as_i64());
    if wdur != Some(duration) {
        out.push(format!(
            "the film is {duration} frames now, {} when the sheet was written",
            wdur.map(|d| d.to_string()).unwrap_or_else(|| "no".to_string())
        ));
    }
    let was_cues = field(was, "cues").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    let was_sheet = sheet_cues(&was_cues, wfps.unwrap_or(fps));
    out.extend(diff_cues(&was_sheet, now));
    out
}

/// `diffCues`: moved, added, removed, and a changed sound or sync mark.
fn diff_cues(was: &[Cue], now: &[Cue]) -> Vec<String> {
    let mut out = Vec::new();
    for c in now {
        match was.iter().find(|o| o.name == c.name) {
            None => out.push(format!("added \"{}\" at frame {}", c.name, c.frame)),
            Some(o) => {
                if o.frame != c.frame {
                    out.push(format!(
                        "moved \"{}\" from frame {} to {} ({} frames)",
                        c.name,
                        o.frame,
                        c.frame,
                        c.frame - o.frame
                    ));
                }
                let os = o.sound.clone().unwrap_or_default();
                let ns = c.sound.clone().unwrap_or_default();
                if os != ns {
                    out.push(format!(
                        "\"{}\" changed its sound from {} to {}",
                        c.name,
                        if os.is_empty() { "none" } else { &os },
                        if ns.is_empty() { "none" } else { &ns }
                    ));
                }
                if o.sync != c.sync {
                    out.push(format!("\"{}\" {} its sync mark", c.name, if c.sync { "gained" } else { "lost" }));
                }
            }
        }
    }
    for o in was {
        if !now.iter().any(|c| c.name == o.name) {
            out.push(format!("removed \"{}\"", o.name));
        }
    }
    out
}

/// `JSON.stringify(sheet, null, 1) + "\n"`: the same keys in the same order, one-space indent.
fn sheet_json(name: &str, fps: f64, duration: i64, cues: &[Cue]) -> String {
    let mut s = String::new();
    s.push_str("{\n");
    s.push_str(&format!(" \"film\": {},\n", quote(name)));
    s.push_str(&format!(" \"fps\": {},\n", js_num(fps)));
    s.push_str(&format!(" \"durationFrames\": {duration},\n"));
    s.push_str(&format!(" \"durationS\": {},\n", js_num(round4(duration as f64 / fps))));
    if cues.is_empty() {
        s.push_str(" \"cues\": []\n");
    } else {
        s.push_str(" \"cues\": [\n");
        for (i, c) in cues.iter().enumerate() {
            s.push_str("  {\n");
            s.push_str(&format!("   \"name\": {},\n", quote(&c.name)));
            s.push_str(&format!("   \"frame\": {},\n", c.frame));
            s.push_str(&format!("   \"t\": {}", js_num(c.t)));
            let mut tail: Vec<String> = Vec::new();
            if let Some(sound) = &c.sound {
                tail.push(format!("   \"sound\": {}", quote(sound)));
            }
            if c.sync {
                tail.push("   \"sync\": true".to_string());
            }
            if let Some(note) = &c.note {
                tail.push(format!("   \"note\": {}", quote(note)));
            }
            if tail.is_empty() {
                s.push('\n');
            } else {
                s.push_str(",\n");
                s.push_str(&tail.join(",\n"));
                s.push('\n');
            }
            s.push_str(if i + 1 == cues.len() { "  }\n" } else { "  },\n" });
        }
        s.push_str(" ]\n");
    }
    s.push_str("}\n");
    s
}

fn round4(v: f64) -> f64 {
    // `+(x).toFixed(4)`
    let r = format!("{v:.4}").parse::<f64>().unwrap_or(v);
    if r == 0.0 { 0.0 } else { r }
}

/// A JavaScript number as `JSON.stringify` prints it: an integer stays an integer, and `-0` is `0`.
fn js_num(v: f64) -> String {
    if v == 0.0 {
        return "0".to_string();
    }
    if v.fract() == 0.0 && v.abs() < 1e21 {
        return format!("{v:.0}");
    }
    format!("{v}")
}

/// `JSON.stringify` of a string: quotes and the escapes it emits, and nothing else.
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
            '\u{08}' => o.push_str("\\b"),
            '\u{0c}' => o.push_str("\\f"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// `path.resolve` for a path that need not exist yet.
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
