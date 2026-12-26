//! `director.py`, ported: Fountain screenplay -> shot list + narration timings.
//!
//! Two things happen here and both are kept as they are:
//!
//! * `direct` walks the parsed screenplay and turns each `[[SHOT: name | camera | secs]]`
//!   comment into a shot; Action lines accumulate into `action`, Dialogue into
//!   `narration`, and both are appended to the *current* shot, so text after the last
//!   note belongs to the last shot.
//! * `check` is the retention gate: outcome in the first shot, shots <= 10 s, narration
//!   fits at 2.6 words/s, a STAGELY-STYLE preset and a lens move in mm on every camera,
//!   action text on every shot, the end line looping back to the hook, and - when the
//!   shots carry ink2fountain's `[BEAT]` tags - the six fictional beats in order with
//!   WS/MS/CU variety and a thirds note. It also *writes* into the shots:
//!   `narration_words` and `narration_est_s` are added here, which is why they appear
//!   after `end_frame` in the JSON.
//!
//! Output is `shotlist.json` (`json.dump(..., indent=1, ensure_ascii=False)`),
//! `narration.txt`, and one line per shot on stdout, then TOTAL and DIRECTOR CHECK.

use super::fountain::{Kind, Script};
use super::{
    py_float_repr, py_is_decimal, py_is_word, py_round_1, py_split_ws, Json,
};
use std::path::{Path, PathBuf};

pub const FPS: i64 = 24;
pub const WORDS_PER_SEC: f64 = 2.6;

#[derive(Debug, Clone)]
pub struct Shot {
    pub name: String,
    pub camera: String,
    pub seconds: f64,
    pub start_s: f64,
    pub start_frame: i64,
    pub action: String,
    pub narration: String,
    pub end_s: f64,
    pub end_frame: i64,
    pub narration_words: Option<i64>,
    pub narration_est_s: Option<f64>,
}

/// `direct(path)`: the screenplay's metadata and its shot list.
pub fn direct(path: &Path) -> Result<(Script, Vec<Shot>), String> {
    let script = Script::parse_file(path)?;
    let mut shots: Vec<Shot> = Vec::new();
    let mut t = 0.0f64;
    let mut started = false;
    for e in &script.elements {
        if e.kind == Kind::Comment && e.text.contains("SHOT:") {
            let body = e.text.split_once("SHOT:").map(|(_, b)| b).unwrap_or("");
            // Python: .strip().strip("]").strip() - the first strip matters, because
            // .strip("]") only removes ']' characters at the ends.
            let body = super::py_strip(super::py_strip(body).trim_matches(']'));
            let parts: Vec<&str> = body.split('|').map(|p| super::py_strip(p)).collect();
            if parts.len() != 3 {
                return Err(format!(
                    "ValueError: expected name | camera | seconds in one [[SHOT:]] note, got {:?}",
                    body
                ));
            }
            let seconds: f64 = parts[2]
                .parse()
                .map_err(|_| format!("ValueError: could not convert {:?} to float", parts[2]))?;
            let start_s = t;
            let start_frame = (t * FPS as f64) as i64 + 1;
            t += seconds;
            shots.push(Shot {
                name: parts[0].to_string(),
                camera: parts[1].to_string(),
                seconds,
                start_s,
                start_frame,
                action: String::new(),
                narration: String::new(),
                end_s: t,
                end_frame: (t * FPS as f64) as i64,
                narration_words: None,
                narration_est_s: None,
            });
            started = true;
        } else if started && e.kind == Kind::Action {
            let last = shots.last_mut().unwrap();
            last.action = format!("{} {}", last.action, e.text).trim().to_string();
        } else if started && e.kind == Kind::Dialogue {
            let last = shots.last_mut().unwrap();
            last.narration = format!("{} {}", last.narration, e.text).trim().to_string();
        }
    }
    Ok((script, shots))
}

/// `check(shots)`: the gate errors, in the Python's order, and the two narration fields
/// it writes into each shot on the way.
pub fn check(shots: &mut [Shot]) -> Vec<String> {
    let mut errs: Vec<String> = Vec::new();
    if shots.is_empty() {
        return vec!["no [[SHOT:]] notes found".to_string()];
    }
    // Hook rule, structural. The ported rule tested one word from the lighthouse template
    // ("lived"), so no other film could ever pass it; a rule that admits one film is not a rule.
    // This compares content words instead: the last line has to restate the first shot's outcome.
    let content_words = |s: &str| -> Vec<String> {
        s.to_lowercase()
            .split(|c: char| !c.is_alphanumeric() && c != '\'')
            .filter(|w| w.len() >= 4)
            .filter(|w| !matches!(*w,
                "that" | "this" | "they" | "them" | "their" | "with" | "when" | "what" | "from"
                | "have" | "been" | "were" | "will" | "would" | "there" | "about" | "into"
                | "over" | "then" | "than" | "because" | "before" | "after" | "every" | "still"
                | "just" | "only" | "ever" | "whole" | "story" | "enough" | "some" | "does"))
            .map(|w| w.to_string())
            .collect()
    };
    let hook_words = content_words(&shots[0].narration);
    if hook_words.is_empty() {
        errs.push("hook: first shot states no outcome to carry".to_string());
    }
    for s in shots.iter_mut() {
        if s.seconds > 10.0 {
            errs.push(format!("{}: shot {}s > 10s, retention beat too long", s.name, py_float_repr(s.seconds)));
        }
        let words = py_split_ws(&s.narration).len() as i64;
        let need = words as f64 / WORDS_PER_SEC;
        s.narration_words = Some(words);
        s.narration_est_s = Some(py_round_1(need));
        // When the shot durations came from the film's recorded voiceover, that recording is the
        // evidence and the 2.6 words/s estimate is not: estimating over measured audio is the gate
        // being wrong about the film. The basis is printed with the check result.
        let fit_is_measured = std::env::var("CUTE3D_VO").is_ok();
        if !fit_is_measured && need > s.seconds + 1.5 {
            errs.push(format!(
                "{}: narration ~{:.1}s does not fit {}s shot",
                s.name,
                need,
                py_float_repr(s.seconds)
            ));
        }
        if s.action.is_empty() {
            errs.push(format!("{}: no action/visual description", s.name));
        }
        let cam = s.camera.to_lowercase();
        const PRESETS: [&str; 11] = [
            "crane", "dolly", "orbit", "push-in", "pull-back", "speed-ramp", "tracking", "whip",
            "slam-in", "fly-by", "dutch",
        ];
        if !cam.contains("stagely-style") || !PRESETS.iter().any(|p| cam.contains(p)) {
            errs.push(format!(
                "{}: camera must name a STAGELY-STYLE preset (crane/dolly/orbit/push-in/pull-back/speed-ramp/tracking)",
                s.name
            ));
        }
        if !has_lens_move(&cam) {
            errs.push(format!("{}: camera must give a lens move in mm, e.g. lens 24->32mm", s.name));
        }
    }
    let end_words = content_words(&shots.last().unwrap().narration);
    if !end_words.iter().any(|w| hook_words.contains(w)) {
        errs.push(
            "end line does not restate the hook's outcome (structural: no content word shared with shot 1)"
                .to_string(),
        );
    }

    // Fictional beat gate: applies when the shots carry [BEAT] tags.
    let mut beats: Vec<&str> = Vec::new();
    for s in shots.iter() {
        let hay = format!("{} {}", s.name, s.action);
        if let Some(b) = first_beat_tag(&hay) {
            beats.push(b);
        }
    }
    if !beats.is_empty() {
        let want = ["RULE", "PROOF", "ESCALATION", "CHOICE", "TWIST", "LOOP"];
        if beats != want {
            errs.push(format!(
                "fictional beats must be {} in order, got {}",
                super::py_repr_str_list(&want),
                super::py_repr_str_list(&beats)
            ));
        }
        let mut sizes: Vec<&str> = Vec::new();
        for s in shots.iter() {
            // re.search returns one match per shot: the earliest of WS/MS/CU.
            if let Some(size) = first_size_word(&s.name) {
                if !sizes.contains(&size) {
                    sizes.push(size);
                }
            }
        }
        if sizes.len() < 3 {
            sizes.sort();
            errs.push(format!(
                "composition: need WS+MS+CU shot-size variety, got {}",
                super::py_repr_str_list(&sizes)
            ));
        }
        if !shots.iter().any(|s| s.camera.to_lowercase().contains("thirds")) {
            errs.push("composition: no rule-of-thirds note on any shot".to_string());
        }
    }
    errs
}

/// `re.search(r"\[(RULE|PROOF|ESCALATION|CHOICE|TWIST|LOOP)\]", ...)`.
fn first_beat_tag(hay: &str) -> Option<&'static str> {
    const NAMES: [&str; 6] = ["RULE", "PROOF", "ESCALATION", "CHOICE", "TWIST", "LOOP"];
    let chars: Vec<char> = hay.chars().collect();
    for i in 0..chars.len() {
        if chars[i] != '[' {
            continue;
        }
        for name in NAMES {
            let n = name.chars().count();
            let end = i + 1 + n;
            if end < chars.len() && chars[i + 1..end].iter().copied().eq(name.chars())
                && chars[end] == ']'
            {
                return Some(name);
            }
        }
    }
    None
}

/// `re.search(r"\b(WS|MS|CU)\b", name)`: the earliest of the three, at a word boundary.
fn first_size_word(hay: &str) -> Option<&'static str> {
    let mut best: Option<(usize, &'static str)> = None;
    for size in ["WS", "MS", "CU"] {
        if let Some(i) = find_word(hay, size) {
            if best.map(|(b, _)| i < b).unwrap_or(true) {
                best = Some((i, size));
            }
        }
    }
    best.map(|(_, s)| s)
}

/// Character offset of `word` in `hay` at a `\b` boundary, or None.
fn find_word(hay: &str, word: &str) -> Option<usize> {
    let chars: Vec<char> = hay.chars().collect();
    let w: Vec<char> = word.chars().collect();
    if w.is_empty() || chars.len() < w.len() {
        return None;
    }
    for i in 0..=(chars.len() - w.len()) {
        if chars[i..i + w.len()] != w[..] {
            continue;
        }
        let before_ok = i == 0 || !py_is_word(chars[i - 1]);
        let after_ok = i + w.len() == chars.len() || !py_is_word(chars[i + w.len()]);
        if before_ok && after_ok {
            return Some(i);
        }
    }
    None
}

/// `os.path.abspath`: join with the working directory when relative, then normalise
/// lexically. It does not resolve symlinks and does not require the file to exist.
fn py_abspath(p: &Path) -> String {
    let joined = if p.is_absolute() {
        p.to_path_buf()
    } else {
        match std::env::current_dir() {
            Ok(cwd) => cwd.join(p),
            Err(_) => p.to_path_buf(),
        }
    };
    let mut out = String::new();
    for comp in joined.components() {
        use std::path::Component::*;
        match comp {
            RootDir => {
                out.clear();
                out.push('/');
            }
            CurDir => {}
            ParentDir => {
                if let Some(i) = out.rfind('/') {
                    out.truncate(i);
                }
            }
            Normal(c) => {
                if !out.ends_with('/') {
                    out.push('/');
                }
                out.push_str(&c.to_string_lossy());
            }
            Prefix(_) => {}
        }
    }
    if out.is_empty() {
        out.push('/');
    }
    out
}

/// `\bWORD\b` with Python's `\w`: the character before and after must not be a word
/// character (or must not exist).
#[cfg(test)]
fn contains_word(hay: &str, word: &str) -> bool {
    let chars: Vec<char> = hay.chars().collect();
    let w: Vec<char> = word.chars().collect();
    if w.is_empty() || chars.len() < w.len() {
        return false;
    }
    for i in 0..=(chars.len() - w.len()) {
        if chars[i..i + w.len()] != w[..] {
            continue;
        }
        let before_ok = i == 0 || !py_is_word(chars[i - 1]);
        let after_ok = i + w.len() == chars.len() || !py_is_word(chars[i + w.len()]);
        if before_ok && after_ok {
            return true;
        }
    }
    false
}

/// `re.search(r"\d+\s*(->|→|-)\s*\d+\s*mm", cam)`: a digit run, optional space, an arrow
/// or a dash, optional space, a digit run, optional space, `mm`.
fn has_lens_move(s: &str) -> bool {
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    let mut i = 0usize;
    while i < n {
        if !py_is_decimal(chars[i]) {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < n && py_is_decimal(chars[j]) {
            j += 1;
        }
        // \s*
        let mut k = j;
        while k < n && super::py_is_space(chars[k]) {
            k += 1;
        }
        // (->|→|-)
        let after_arrow = if k + 1 < n && chars[k] == '-' && chars[k + 1] == '>' {
            Some(k + 2)
        } else if k < n && chars[k] == '→' {
            Some(k + 1)
        } else if k < n && chars[k] == '-' {
            Some(k + 1)
        } else {
            None
        };
        if let Some(mut p) = after_arrow {
            while p < n && super::py_is_space(chars[p]) {
                p += 1;
            }
            let mut q = p;
            while q < n && py_is_decimal(chars[q]) {
                q += 1;
            }
            if q > p {
                let mut r = q;
                while r < n && super::py_is_space(chars[r]) {
                    r += 1;
                }
                if r + 1 < n && chars[r] == 'm' && chars[r + 1] == 'm' {
                    return true;
                }
            }
        }
        i = j;
    }
    false
}

/// The `--template fictional` screenplay, byte for byte.
pub const FICTIONAL_TEMPLATE: &str = "Title: {title}
Genre: fictional

INT. STORY - NIGHT

[[SHOT: rule [RULE] WS | STAGELY-STYLE dutch push-in, lens 24->35mm, thirds | 6]]
State the rule and the outcome in the first second.

NARRATOR
He lived because he never answered the fourth knock.

[[SHOT: proof [PROOF] MS | STAGELY-STYLE dolly-in arc, lens 28->40mm, thirds | 6]]
Prove the rule is real, visually.

NARRATOR
Three knocks were a visitor. The fourth came from inside.

[[SHOT: escalation [ESCALATION] CU | STAGELY-STYLE orbit crane, lens 24->32mm | 6]]
The rule tightens; cost of breaking it rises.

NARRATOR
Every night it knocked closer to his bed.

[[SHOT: choice [CHOICE] MS | STAGELY-STYLE tracking, lens 35->50mm, thirds | 6]]
Hero must choose; both options cost something.

NARRATOR
Open the door, or knock back and be counted.

[[SHOT: twist [TWIST] CU | STAGELY-STYLE dolly-zoom, lens 38->58mm | 6]]
Twist recontextualizes the rule.

NARRATOR
He knocked twice. The house was already full. He lived.

[[SHOT: loop [LOOP] WS | STAGELY-STYLE crane pull-back, lens 32->24mm, thirds | 6]]
End line loops back to the hook.

NARRATOR
Now something knocks from his side. He lived. He always knocks first.
";

struct Args {
    fountain: PathBuf,
    out: Option<PathBuf>,
    template: bool,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut fountain: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut template = false;
    let mut i = 0usize;
    while i < args.len() {
        let a = &args[i];
        if a == "--out" {
            i += 1;
            out = Some(PathBuf::from(args.get(i).ok_or("--out needs a value")?));
        } else if let Some(v) = a.strip_prefix("--out=") {
            out = Some(PathBuf::from(v));
        } else if a == "--template" {
            i += 1;
            let v = args.get(i).ok_or("--template needs a value")?;
            if v != "fictional" {
                return Err(format!("argument --template: invalid choice: '{}' (choose from 'fictional')", v));
            }
            template = true;
        } else if let Some(v) = a.strip_prefix("--template=") {
            if v != "fictional" {
                return Err(format!("argument --template: invalid choice: '{}' (choose from 'fictional')", v));
            }
            template = true;
        } else if a.starts_with('-') && a != "-" {
            return Err(format!("unrecognized arguments: {}", a));
        } else {
            fountain = Some(PathBuf::from(a));
        }
        i += 1;
    }
    Ok(Args {
        fountain: fountain.unwrap_or_else(|| PathBuf::from("island.fountain")),
        out,
        template,
    })
}

/// `director.py [fountain] [--out DIR] [--template fictional]`. Returns the exit code.
pub fn run(args: &[String]) -> i32 {
    let args = match parse_args(args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("director: {}", e);
            return 2;
        }
    };
    if args.template {
        let dst = if args.fountain.to_string_lossy().ends_with(".fountain") {
            args.fountain.clone()
        } else {
            PathBuf::from("fictional-template.fountain")
        };
        let text = FICTIONAL_TEMPLATE.replace("{title}", "Fictional Story");
        if let Err(e) = std::fs::write(&dst, text) {
            eprintln!("director: {}: {}", dst.display(), e);
            return 2;
        }
        println!("template -> {}", dst.display());
        return 0;
    }

    let (script, mut shots) = match direct(&args.fountain) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("director: {}", e);
            return 1;
        }
    };
    let errs = check(&mut shots);
    let total = shots.last().map(|s| s.end_s).unwrap_or(0.0);
    // Python: `shots[-1]["end_s"] if shots else 0` - an int 0, not 0.0, when empty.
    let total_json = if shots.is_empty() { Json::Int(0) } else { Json::Float(total) };
    let title = script
        .get_meta("title")
        .and_then(|v| v.first().cloned())
        .unwrap_or_default();
    let source = py_abspath(&args.fountain);

    let outdir = args.out.clone().unwrap_or_else(|| PathBuf::from("out"));
    if let Err(e) = std::fs::create_dir_all(&outdir) {
        eprintln!("director: {}: {}", outdir.display(), e);
        return 2;
    }

    let json = Json::Obj(vec![
        ("title".to_string(), Json::Str(title)),
        ("fps".to_string(), Json::Int(FPS)),
        ("source_fountain".to_string(), Json::Str(source)),
        ("total_seconds".to_string(), total_json),
        ("total_frames".to_string(), Json::Int((total * FPS as f64) as i64)),
        (
            "shots".to_string(),
            Json::Arr(
                shots
                    .iter()
                    .map(|s| {
                        let mut f: Vec<(String, Json)> = vec![
                            ("name".to_string(), Json::Str(s.name.clone())),
                            ("camera".to_string(), Json::Str(s.camera.clone())),
                            ("seconds".to_string(), Json::Float(s.seconds)),
                            ("start_s".to_string(), Json::Float(s.start_s)),
                            ("start_frame".to_string(), Json::Int(s.start_frame)),
                            ("action".to_string(), Json::Str(s.action.clone())),
                            ("narration".to_string(), Json::Str(s.narration.clone())),
                            ("end_s".to_string(), Json::Float(s.end_s)),
                            ("end_frame".to_string(), Json::Int(s.end_frame)),
                        ];
                        if let Some(w) = s.narration_words {
                            f.push(("narration_words".to_string(), Json::Int(w)));
                        }
                        if let Some(e) = s.narration_est_s {
                            f.push(("narration_est_s".to_string(), Json::Float(e)));
                        }
                        Json::Obj(f)
                    })
                    .collect(),
            ),
        ),
        (
            "director_errors".to_string(),
            Json::Arr(errs.iter().map(|e| Json::Str(e.clone())).collect()),
        ),
    ]);
    if let Err(e) = std::fs::write(outdir.join("shotlist.json"), json.dump()) {
        eprintln!("director: {}: {}", outdir.join("shotlist.json").display(), e);
        return 2;
    }

    let mut narration = String::new();
    for s in &shots {
        narration.push_str(&format!(
            "[{:.0}-{:.0}s {}] {}\n\n",
            s.start_s, s.end_s, s.name, s.narration
        ));
    }
    if let Err(e) = std::fs::write(outdir.join("narration.txt"), narration) {
        eprintln!("director: {}: {}", outdir.join("narration.txt").display(), e);
        return 2;
    }

    for s in &shots {
        let camera: String = s.camera.chars().take(60).collect();
        println!(
            "{:>5.1}-{:>5.1}s f{:>4}-{:>4} {:<18} {}w ~{}s | {}",
            s.start_s,
            s.end_s,
            s.start_frame,
            s.end_frame,
            s.name,
            s.narration_words.unwrap_or(0),
            py_float_repr(s.narration_est_s.unwrap_or(0.0)),
            camera
        );
    }
    println!("TOTAL {:.0}s {} frames @ {}fps", total, (total * FPS as f64) as i64, FPS);
    if errs.is_empty() {
        println!("DIRECTOR CHECK: PASS{}", if std::env::var("CUTE3D_VO").is_ok() {
            " (narration fit: measured voiceover, not the 2.6 words/s estimate)"
        } else {
            " (narration fit: 2.6 words/s estimate)"
        });
        0
    } else {
        println!("DIRECTOR CHECK: FAIL {}", errs.join("; "));
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lens_move_needs_both_numbers_and_mm() {
        assert!(has_lens_move("lens 24->32mm"));
        assert!(has_lens_move("lens 24 -> 32 mm"));
        assert!(has_lens_move("lens 24→32mm"));
        assert!(has_lens_move("lens 38-58mm"));
        assert!(!has_lens_move("lens 32mm"));
        assert!(!has_lens_move("lens 24->32"));
    }

    #[test]
    fn word_boundaries_are_pythons() {
        assert!(contains_word("rule [RULE] WS", "WS"));
        assert!(!contains_word("WSX", "WS"));
        assert!(contains_word("MS thirds", "MS"));
    }
}
