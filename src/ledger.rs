//! THE FACTS LEDGER, ported from the engine's `tools/facts.mjs` and `tools/factsrules.mjs`.
//!
//! WHAT THE LEDGER IS. Every claim a film makes, on screen or narrated, is listed in `facts.json`
//! with the exact sentence it comes from and where that sentence lives (a URL or a file). Nothing
//! is invented: no testimonial, rating, price, result or real person. What the film generates (a
//! slogan, a drawn scene, a mock UI) is labelled `generated`. This is the explainer's research
//! ledger, and `tools/ship.mjs` fails a film whose declared claims are not in it with a source, so
//! it is the record a film cannot ship without.
//!
//!   facts.json
//!   { "version": 1, "claims": [
//!     { "claim": "Ships in 40 minutes.", "where": "on-screen",
//!       "source": { "sentence": "Setup takes about 40 minutes.", "url": "https://example.com/docs" } },
//!     { "claim": "IDEA IN. ART OUT.", "where": "on-screen", "generated": true, "note": "slogan written for this film, states no fact" } ] }
//!
//!   cute3d-render ledger check <film>[-<shape>] [--facts facts.json] [--claims claims.json]
//!   cute3d-render ledger init [--facts facts.json]
//!
//! (`ledger <film>` without `check` works too: it is the shape `node tools/facts.mjs <film>` has,
//! so a command line ports across by changing only the program name.)
//!
//! THE RULES, as the JavaScript holds them (the check is light on purpose: it cannot know a
//! sentence is true, so it holds what it can):
//!   - every declared claim has an entry (matched ignoring case, spacing and end punctuation);
//!   - a sourced entry has the exact sentence and a URL (http/https) or a file;
//!   - a generated entry says what it is, and states no number (a number needs a source);
//!   - every number in a sourced claim appears in its source sentence;
//!   - a TODO is not a claim yet;
//!   - a fact is said once: the same line twice, or the same number in two entries, needs
//!     `reuse: "<reason>"`;
//!   - a site source ({ kind: "site", url, fetched: "YYYY-MM-DD" }) carries the day it was read.
//!
//! THIS IS A BEHAVIOUR PORT, NOT A CLEANUP. The output is the same bytes the JavaScript prints and
//! the exit codes are the same (0 PASS or N/A, 1 FAIL, 2 bad input), because the point of the port
//! is that a film checked by one is checked by the other. The helpers at the bottom of this file
//! exist for that reason: JavaScript's `\s`, `.trim()`, `String()`, `\b`, `slice()` and number
//! printing are not Rust's, and each difference would change an output.
//!
//! THE ONE THING THIS CANNOT DO, and it fails loudly instead of passing quietly: the JavaScript
//! gets a film's declared claims by bundling the TypeScript film module (`loadFilm` in
//! `tools/captions.mjs` runs esbuild over `src/canvas-core/<film>.ts` and imports the bundle) and
//! then taking `film.claims ?? film.meta.claims`. The binary carries no TypeScript bundler, so it
//! takes those claims as JSON through `--claims`: the claims array itself, a film object with
//! `claims`, or one with `meta.claims` (the two shapes `claimsOf` reads). With no `--claims` the
//! check is a FAIL that says so, because a check that cannot look is never a pass.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

// ------------------------------------------------------------------------------------ the command

const USAGE: &str = "cute3d-render ledger check <film>[-<shape>] [--facts facts.json] [--claims claims.json]\n       cute3d-render ledger init [--facts facts.json]";

/// `factsrules.mjs`'s `EMPTY_FACTS`, byte for byte as `JSON.stringify(EMPTY_FACTS, null, 2) + "\n"`
/// writes it. Not built from a struct on purpose: the file a person edits has to be the file the
/// JavaScript writes, so `init` here and `node tools/facts.mjs init` produce identical bytes.
const EMPTY_FACTS: &str = "{\n  \"version\": 1,\n  \"about\": \"Every claim the film makes, on screen or narrated. Sourced: { claim, where, source: { sentence, url or file } }. Generated: { claim, where, generated: true, note }. Nothing invented.\",\n  \"claims\": []\n}\n";

/// Entry point from `main.rs`: `Some(exit code)` when the arguments name this module's subcommand,
/// `None` when the caller should go on to render.
pub fn dispatch(args: &[String]) -> Option<i32> {
    match args.first().map(|s| s.as_str()) {
        Some("ledger") => Some(run(&args[1..])),
        _ => None,
    }
}

pub fn run(argv: &[String]) -> i32 {
    if argv.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return 0;
    }
    // `ledger check <film>` is the subcommand form; `ledger <film>` is facts.mjs's shape.
    let argv: &[String] = match argv.first().map(|s| s.as_str()) {
        Some("check") => &argv[1..],
        _ => argv,
    };
    // facts.mjs: name = the first argument that is not a flag and not a flag's value.
    let name = argv
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || (argv[i - 1] != "--facts" && argv[i - 1] != "--claims")))
        .map(|(_, a)| a.clone());
    let facts_i = argv.iter().position(|a| a == "--facts");
    let claims_i = argv.iter().position(|a| a == "--claims");
    let Some(name) = name else {
        eprintln!("usage: {USAGE}");
        return 2;
    };
    let file = if let Some(i) = facts_i {
        match argv.get(i + 1) {
            Some(v) => resolve_path(v),
            None => {
                eprintln!("ledger: --facts needs a file\nusage: {USAGE}");
                return 2;
            }
        }
    } else if name == "init" {
        resolve_path("facts.json")
    } else {
        facts_file(&name)
    };

    if name == "init" {
        if file.exists() {
            println!("facts: {} already exists; left as it is", file.display());
            return 0;
        }
        return match std::fs::write(&file, EMPTY_FACTS) {
            Ok(()) => {
                println!("facts: wrote {}", file.display());
                0
            }
            Err(e) => {
                eprintln!("ledger: cannot write {}: {e}", file.display());
                2
            }
        };
    }

    // The claims the film declares. A .film states them on its own `claim` lines, so a film written
    // in that format needs nothing but this binary; any other name still needs --claims, because the
    // binary carries no TypeScript bundler. Without either the check cannot look, and says so.
    let claims_json = match claims_i {
        None if name.ends_with(".film") => match film_claims(&name) {
            Ok(v) => Some(v),
            Err(why) => {
                eprintln!("ledger: {why}");
                return 2;
            }
        },
        None => None,
        Some(i) => {
            let Some(path) = argv.get(i + 1) else {
                eprintln!("ledger: --claims needs a file\nusage: {USAGE}");
                return 2;
            };
            let text = match std::fs::read_to_string(path) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("ledger: cannot read {path}: {e}");
                    return 2;
                }
            };
            match serde_json::from_str::<Value>(&text) {
                Ok(v) => Some(v),
                Err(e) => {
                    eprintln!("ledger: {path} is not valid JSON: {e}");
                    return 2;
                }
            }
        }
    };

    println!("FACTS   {name}   {}", file.display());
    if claims_json.is_none() {
        println!(
            "  FAIL  \"(film.claims)\" the binary cannot read a TypeScript film's claims (tools/captions.mjs bundles src/canvas-core/<film>.ts with esbuild and imports it); pass them with --claims <file.json>: the claims array, or a film object with claims / meta.claims"
        );
        println!("FACTS: FAIL   1 problem(s) in 0 claim(s)");
        return 1;
    }

    let (facts, facts_error) = read_facts(&file);
    let outcome = match facts_error {
        Some(err) => Outcome {
            status: Status::Fail,
            checked: 0,
            problems: vec![Problem { claim: "(facts.json)".to_string(), why: err }],
            reason: String::new(),
        },
        None => check_facts(claims_json.as_ref().and_then(claims_of), facts.as_ref()),
    };
    for p in &outcome.problems {
        println!("  FAIL  \"{}\" {}", slice_utf16(&p.claim, 60), p.why);
    }
    match outcome.status {
        Status::Na => println!("FACTS: N/A   {}", outcome.reason),
        Status::Pass => println!(
            "FACTS: PASS   {} claim(s), each listed with its source or labelled generated",
            outcome.checked
        ),
        Status::Fail => println!(
            "FACTS: FAIL   {} problem(s) in {} claim(s)",
            outcome.problems.len(),
            outcome.checked
        ),
    }
    if matches!(outcome.status, Status::Fail) { 1 } else { 0 }
}

// ------------------------------------------------------------------------------------ the ledger

struct Problem {
    claim: String,
    why: String,
}

enum Status {
    Pass,
    Fail,
    Na,
}

struct Outcome {
    status: Status,
    checked: usize,
    problems: Vec<Problem>,
    reason: String,
}

/// `facts/<film>.json` when the film has a ledger of its own (the shipped examples do, so they
/// never seed a user's `facts.json`), else the project's `facts.json`.
/// The claims a `.film` declares: one per `claim` line, in film order, as the array of strings the
/// ledger consumes. Read through the same parser the renderer validates with, so a claim the render
/// accepts is the claim the ledger checks, and one it rejects is an error here too.
fn film_claims(path: &str) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let mut out: Vec<Value> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((head, rest)) = line.split_once(' ') else { continue };
        if head.trim_end_matches(':') == "claim" {
            out.push(Value::String(crate::parse_claim_line(rest, &format!("{path}:{}", n + 1))?));
        }
    }
    Ok(Value::Array(out))
}

fn facts_file(film: &str) -> PathBuf {
    let own = resolve_path(&format!("facts/{}.json", strip_shape(film)));
    if own.exists() { own } else { resolve_path("facts.json") }
}

/// `splitShape`: `<film>-<shape>` names the same film in another frame shape.
fn strip_shape(film: &str) -> String {
    for shape in ["16x9", "1x1", "4x5", "9x16"] {
        if let Some(base) = film.strip_suffix(&format!("-{shape}")) {
            return base.to_string();
        }
    }
    film.to_string()
}

/// `readFacts`: a missing file is `None` (the film has no ledger yet); a file that will not parse
/// is an error string, which fails the check rather than passing it.
fn read_facts(file: &Path) -> (Option<Value>, Option<String>) {
    if !file.exists() {
        return (None, None);
    }
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) => return (None, Some(format!("{} cannot be read: {e}", file.display()))),
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(v) if !v.is_null() => (Some(v), None),
        Ok(_) => (None, None),
        Err(e) => (None, Some(format!("{} is not valid JSON: {e}", file.display()))),
    }
}

/// `claimsOf`: `film.claims ?? film.meta.claims`. The `--claims` file may also be the claims array
/// itself, which is the shape the usage promises; a bare array read as a film object finds no
/// `claims` key and reports "the film declares no claims", a pass for a check that never looked.
fn claims_of(film: &Value) -> Option<&Value> {
    if matches!(film, Value::Array(_)) {
        return Some(film);
    }
    match field(film, "claims") {
        Some(c) if !c.is_null() => Some(c),
        _ => match field(film, "meta").and_then(|m| field(m, "claims")) {
            Some(c) if !c.is_null() => Some(c),
            _ => None,
        },
    }
}

/// `checkFacts`: the declared claims against the parsed ledger.
fn check_facts(claims: Option<&Value>, facts: Option<&Value>) -> Outcome {
    let mut raw: Vec<String> = Vec::new();
    if let Some(Value::Array(a)) = claims {
        for c in a {
            let t = js_trim(&js_to_string(c));
            if !t.is_empty() {
                raw.push(t);
            }
        }
    }
    let mut seen = HashSet::new();
    let mut declared: Vec<String> = Vec::new();
    for c in &raw {
        if seen.insert(c.clone()) {
            declared.push(c.clone());
        }
    }
    if declared.is_empty() {
        return Outcome {
            status: Status::Na,
            checked: 0,
            problems: Vec::new(),
            reason: "the film declares no claims (film.claims), so nothing was checked".to_string(),
        };
    }
    let Some(facts) = facts else {
        return Outcome {
            status: Status::Fail,
            checked: declared.len(),
            problems: declared
                .iter()
                .map(|c| Problem {
                    claim: c.clone(),
                    why: "has no facts.json to be listed in (node tools/facts.mjs init)".to_string(),
                })
                .collect(),
            reason: String::new(),
        };
    };
    let no_entries: Vec<Value> = Vec::new();
    let entries: &[Value] = match field(facts, "claims") {
        Some(Value::Array(a)) => a,
        _ => &no_entries,
    };
    let mut problems: Vec<Problem> = Vec::new();
    if !matches!(field(facts, "claims"), Some(Value::Array(_))) {
        problems.push(Problem { claim: "(facts.json)".to_string(), why: "has no claims array".to_string() });
    }
    // first entry per normalized claim wins, as the JavaScript's Map does
    let mut by: HashMap<String, usize> = HashMap::new();
    for (i, e) in entries.iter().enumerate() {
        let k = norm_claim(&js_str_or_empty(field(e, "claim")));
        if !k.is_empty() && !by.contains_key(&k) {
            by.insert(k, i);
        }
    }
    for c in &declared {
        if is_todo(c) {
            problems.push(Problem { claim: c.clone(), why: "is still a TODO in the film".to_string() });
            continue;
        }
        match by.get(&norm_claim(c)) {
            None => problems.push(Problem { claim: c.clone(), why: "is on screen but not listed in facts.json".to_string() }),
            Some(&i) => {
                for why in entry_problems(&entries[i]) {
                    problems.push(Problem { claim: c.clone(), why });
                }
            }
        }
    }
    problems.extend(dupes(&raw, entries));
    // narrated and other listed claims are held to the same shape
    let declared_keys: HashSet<String> = declared.iter().map(|c| norm_claim(c)).collect();
    for e in entries.iter() {
        if declared_keys.contains(&norm_claim(&js_str_or_empty(field(e, "claim")))) {
            continue;
        }
        let label = match field(e, "claim") {
            Some(v) if !v.is_null() => js_to_string(v),
            _ => "(no claim)".to_string(),
        };
        for why in entry_problems(e) {
            problems.push(Problem { claim: label.clone(), why });
        }
    }
    Outcome {
        status: if problems.is_empty() { Status::Pass } else { Status::Fail },
        checked: declared.len(),
        problems,
        reason: String::new(),
    }
}

/// `entryProblems`: one entry's own problems (shape only).
fn entry_problems(e: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let claim = js_trim(&js_str_or_empty(field(e, "claim")));
    if claim.is_empty() {
        return vec!["has no claim text".to_string()];
    }
    if is_todo(&claim) {
        out.push("is still a TODO".to_string());
    }
    if matches!(field(e, "generated"), Some(Value::Bool(true))) {
        if js_trim(&js_str_or_empty(field(e, "note"))).is_empty() {
            out.push("is generated but has no note saying what it is".to_string());
        }
        if !numbers(&claim).is_empty() {
            out.push("is generated but states a number (a number needs a source)".to_string());
        }
        return out;
    }
    let src = field(e, "source").unwrap_or(&Value::Null);
    let sentence = js_trim(&js_str_or_empty(field(src, "sentence")));
    // a live site changes: a site source carries the day it was read, so a viewer's "that's wrong
    // now" can be dated
    if matches!(field(src, "kind"), Some(Value::String(k)) if k == "site") {
        if !js_truthy(field(src, "url")) {
            out.push("is a site source with no url".to_string());
        }
        if !is_iso_date(&js_str_or_empty(field(src, "fetched"))) {
            out.push("is a site source with no fetched date (YYYY-MM-DD, the day the page was read)".to_string());
        }
    }
    if sentence.is_empty() {
        out.push("has no source.sentence (the exact sentence it comes from)".to_string());
    }
    let url = js_str_or_empty(field(src, "url"));
    let file = js_str_or_empty(field(src, "file"));
    if js_trim(&url).is_empty() && js_trim(&file).is_empty() {
        out.push("has no source.url or source.file".to_string());
    } else if js_truthy(field(src, "url")) && !is_http(&js_trim(&url)) {
        out.push(format!("source.url '{url}' is not an http(s) link"));
    }
    if !sentence.is_empty() {
        let have: HashSet<String> = numbers(&sentence).iter().map(|n| n.replace(',', "")).collect();
        for n in numbers(&claim) {
            if !have.contains(&n.replace(',', "")) {
                out.push(format!("states {n}, which the source sentence does not"));
            }
        }
    }
    out
}

/// `dupes`: a fact said twice. The same line declared twice, or the same number stated by two
/// entries; the later entry may carry `reuse: "<why the repeat earns its place>"`.
fn dupes(raw: &[String], entries: &[Value]) -> Vec<Problem> {
    let mut out: Vec<Problem> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for c in raw {
        let k = norm_claim(c);
        if seen.contains(&k) {
            let reuse = entries
                .iter()
                .find(|x| norm_claim(&js_str_or_empty(field(x, "claim"))) == k)
                .map(|x| js_trim(&js_str_or_empty(field(x, "reuse"))))
                .unwrap_or_default();
            if reuse.is_empty() {
                out.push(Problem {
                    claim: c.clone(),
                    why: "is on screen twice; cut one, or give its entry reuse: \"<why the repeat earns its place>\"".to_string(),
                });
            }
        }
        seen.insert(k);
    }
    // Numbers worth repeating are rare enough to ask for a reason. Entry identity is the array
    // position, exactly as the JavaScript's `first !== e` compares the objects JSON.parse made.
    let mut first_by: HashMap<String, usize> = HashMap::new();
    for (i, e) in entries.iter().enumerate() {
        let claim = js_to_string(field(e, "claim").unwrap_or(&Value::Null));
        for n in fact_numbers(&claim) {
            match first_by.get(&n) {
                None => {
                    first_by.insert(n, i);
                }
                Some(&first) => {
                    if first == i {
                        continue;
                    }
                    let reuse = js_trim(&js_str_or_empty(field(e, "reuse")));
                    if reuse.is_empty() {
                        let first_claim = js_to_string(field(&entries[first], "claim").unwrap_or(&Value::Null));
                        out.push(Problem {
                            claim: claim.clone(),
                            why: format!(
                                "states {n} again (first in \"{}\"); say a fact once, or give this entry reuse: \"<reason>\"",
                                slice_utf16(&first_claim, 40)
                            ),
                        });
                    }
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------- JavaScript compatibility layer

/// JS `\s`: the set `\s`, `.trim()` and `\S` use. Rust's `char::is_whitespace` is not the same set
/// (it counts U+0085, which JS does not, and misses U+FEFF, which JS does).
fn js_space(c: char) -> bool {
    matches!(c,
        '\u{0009}'..='\u{000d}'
        | '\u{0020}'
        | '\u{00a0}'
        | '\u{1680}'
        | '\u{2000}'..='\u{200a}'
        | '\u{2028}' | '\u{2029}'
        | '\u{202f}'
        | '\u{205f}'
        | '\u{3000}'
        | '\u{feff}')
}

fn js_trim(s: &str) -> String {
    s.trim_matches(js_space).to_string()
}

/// `\s+` -> `" "`, globally.
fn collapse_js_space(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_space = false;
    for c in s.chars() {
        if js_space(c) {
            if !in_space {
                out.push(' ');
                in_space = true;
            }
        } else {
            out.push(c);
            in_space = false;
        }
    }
    out
}

/// `normClaim`: matched ignoring case, spacing and end punctuation.
fn norm_claim(s: &str) -> String {
    let lower = s.to_lowercase();
    let collapsed = collapse_js_space(&lower);
    let lead = |c: char| js_space(c) || matches!(c, '"' | '\'' | '\u{201c}' | '\u{201d}');
    let trail = |c: char| js_space(c) || matches!(c, '.' | '!' | '?' | ':' | ';' | '"' | '\'' | '\u{201c}' | '\u{201d}');
    collapsed.trim_start_matches(lead).trim_end_matches(trail).to_string()
}

/// JS `String(value)`, for the values a ledger can carry. Numbers are the interesting case: JS
/// prints an integral double without a decimal point, which `{:.0}` matches.
fn js_to_string(v: &Value) -> String {
    match v {
        // JS `String(null)` is "null" (there is no `undefined` in a JSON document)
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else {
                let f = n.as_f64().unwrap_or(f64::NAN);
                if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e21 { format!("{f:.0}") } else { format!("{f}") }
            }
        }
        Value::String(s) => s.clone(),
        // Array.prototype.toString: elements joined with ",", null and undefined as ""
        Value::Array(a) => a.iter().map(|x| if x.is_null() { String::new() } else { js_to_string(x) }).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}

/// `String(v ?? "")`: the nullish value is already "" by the time String() sees it. The rules use
/// this shape wherever a missing field is meant to be empty, and `String(v)` wherever it is not
/// (a null claim in the film's list is the claim "null", exactly as the JavaScript checks it).
fn js_str_or_empty(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(other) => js_to_string(other),
    }
}

/// JS truthiness, which every `if (x)` in the rules relies on.
fn js_truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(true),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// Property access that behaves like `v?.key`: anything that is not an object has no keys.
fn field<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(m) => m.get(key),
        _ => None,
    }
}

/// `numbers`: `/\d[\d.,]*\d|\d/g`, each match with its trailing `.`/`,` removed.
fn numbers(s: &str) -> Vec<String> {
    let b = s.as_bytes();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < b.len() {
        if !b[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        // greedy [\d.,]*, then back to the last digit so the match ends on one (`\d[\d.,]*\d`);
        // when there is no second digit the single-digit alternative matches
        let mut j = i;
        while j < b.len() && (b[j].is_ascii_digit() || b[j] == b'.' || b[j] == b',') {
            j += 1;
        }
        let mut end = i + 1;
        let mut k = j;
        while k > i + 1 {
            if b[k - 1].is_ascii_digit() {
                end = k;
                break;
            }
            k -= 1;
        }
        out.push(s[i..end].trim_end_matches(|c| c == '.' || c == ',').to_string());
        i = end;
    }
    out
}

/// `factNumbers`: `/\d[\d.,]*\d[%+x]?|\d[%+x]|\d{2,}/g`, then `[.,]+$` and `[%+x]$` stripped,
/// commas removed, single-character numbers dropped unless they carry `%`, `+` or `x`, deduped.
fn fact_numbers(s: &str) -> Vec<String> {
    let b = s.as_bytes();
    let mut matches: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < b.len() {
        if !b[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < b.len() && (b[j].is_ascii_digit() || b[j] == b'.' || b[j] == b',') {
            j += 1;
        }
        // alternative 1: \d[\d.,]*\d[%+x]?
        let mut alt1: Option<usize> = None;
        let mut k = j;
        while k > i + 1 {
            if b[k - 1].is_ascii_digit() {
                let mut e = k;
                if e < b.len() && matches!(b[e], b'%' | b'+' | b'x') {
                    e += 1;
                }
                alt1 = Some(e);
                break;
            }
            k -= 1;
        }
        let end = match alt1 {
            Some(e) => e,
            None => {
                // alternative 2: \d[%+x]
                if i + 1 < b.len() && matches!(b[i + 1], b'%' | b'+' | b'x') {
                    i + 2
                } else {
                    // alternative 3: \d{2,}
                    let mut d = i;
                    while d < b.len() && b[d].is_ascii_digit() {
                        d += 1;
                    }
                    if d - i >= 2 {
                        d
                    } else {
                        i += 1;
                        continue;
                    }
                }
            }
        };
        matches.push(s[i..end].to_string());
        i = end;
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    for m in matches {
        let n = m.trim_end_matches(|c| c == '.' || c == ',').to_string();
        let n = match n.strip_suffix('%').or_else(|| n.strip_suffix('+')).or_else(|| n.strip_suffix('x')) {
            Some(stripped) => stripped.to_string(),
            None => n,
        };
        let n = n.replace(',', "");
        if n.chars().count() < 2 && !n.contains('%') && !n.contains('+') && !n.contains('x') {
            continue;
        }
        if seen.insert(n.clone()) {
            out.push(n);
        }
    }
    out
}

/// `/^todo\b/i`: a TODO is not a claim yet.
fn is_todo(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() < 4 || !b[..4].eq_ignore_ascii_case(b"todo") {
        return false;
    }
    match s[4..].chars().next() {
        None => true,
        Some(c) => !(c.is_ascii_alphanumeric() || c == '_'),
    }
}

/// `/^\d{4}-\d{2}-\d{2}$/`, on the string as it stands (no trimming, as the JavaScript does).
fn is_iso_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[7] == b'-'
        && b[8..].iter().all(u8::is_ascii_digit)
}

/// `/^https?:\/\/\S+$/i`.
fn is_http(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    let rest = match lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://")) {
        Some(r) => r,
        None => return false,
    };
    !rest.is_empty() && !rest.chars().any(js_space)
}

/// JS `String.prototype.slice(0, n)` counts UTF-16 code units, so a cut can split a surrogate
/// pair; the lossy decode prints the replacement character the terminal would show.
fn slice_utf16(s: &str, n: usize) -> String {
    let units: Vec<u16> = s.encode_utf16().collect();
    if units.len() <= n {
        return s.to_string();
    }
    String::from_utf16_lossy(&units[..n])
}

/// `path.resolve` for one path: absolute and lexically normalised, without touching the disk.
fn resolve_path(p: &str) -> PathBuf {
    let path = Path::new(p);
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")).join(path)
    };
    let mut out = PathBuf::new();
    for c in abs.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}
