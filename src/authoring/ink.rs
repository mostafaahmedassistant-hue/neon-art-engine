//! `ink2fountain.py`, ported: ink beats -> director Fountain.
//!
//! The beats are found with `^(RULE|PROOF|ESCALATION|CHOICE|TWIST|LOOP):\s*(.+)$` under
//! `re.M`, and that pattern has a quirk worth naming: `\s*` is greedy and crosses
//! newlines, so `RULE:` on a line of its own takes the *next* line as its text and
//! consumes it. If that next line is `PROOF: x`, the PROOF beat is gone and the gate
//! fails with "missing beat PROOF". `scan_beats` reproduces it, and the tests below pin
//! it down.

use super::{
    py_is_space, py_repr_str_list, py_round, py_split_ws, py_stem, py_strip, py_with_suffix,
    read_text,
};
use std::path::PathBuf;

pub const BEATS: [&str; 6] = ["RULE", "PROOF", "ESCALATION", "CHOICE", "TWIST", "LOOP"];
const CAMS: [&str; 6] = [
    "STAGELY-STYLE dutch push-in, lens 24->35mm",
    "STAGELY-STYLE dolly-in arc, lens 28->40mm",
    "STAGELY-STYLE orbit crane, lens 24->32mm",
    "STAGELY-STYLE tracking, lens 35->50mm",
    "STAGELY-STYLE dolly-zoom, lens 38->58mm",
    "STAGELY-STYLE crane pull-back, lens 32->24mm",
];
const SIZES: [&str; 6] = ["WS", "MS", "CU", "MS", "CU", "WS"];

/// One beat as `re.finditer` sees it: the beat name and its stripped text.
#[derive(Debug, Clone, PartialEq)]
pub struct Beat {
    pub name: &'static str,
    pub text: String,
}

/// End index (exclusive) of the line that starts at `from`: the next `\n`, or the end of
/// the text.
fn line_end(text: &str, from: usize) -> usize {
    match text[from..].find('\n') {
        Some(i) => from + i,
        None => text.len(),
    }
}

/// The whole `^(RULE|PROOF|...):\s*(.+)$` scan, semantics included.
///
/// At each line start the engine tries each name followed by `:`. Then `\s*` runs
/// greedily, crossing newlines; `.+` takes the rest of whatever line it landed on and
/// `$` closes it. The only way that fails is landing on end-of-text, and then `\s*`
/// gives characters back one at a time until `.+` has something to match: the largest
/// index still holding a non-newline character. A line holding nothing but whitespace
/// after the colon therefore still matches, with empty text, as long as the colon is
/// not the last thing in the file. That is the Python's behaviour and it is kept.
pub fn scan_beats(text: &str) -> Vec<Beat> {
    let mut found = Vec::new();
    let mut pos = 0usize;
    'scan: while pos <= text.len() {
        for name in BEATS {
            if !text[pos..].starts_with(name) {
                continue;
            }
            let q = pos + name.len();
            if text[q..].chars().next() != Some(':') {
                continue;
            }
            // greedy \s*, crossing newlines
            let mut p = q + 1;
            for c in text[p..].chars() {
                if py_is_space(c) {
                    p += c.len_utf8();
                } else {
                    break;
                }
            }
            let (start, end) = if p < text.len() {
                // landed on a non-whitespace character, which cannot be '\n'
                (p, line_end(text, p))
            } else {
                // landed on end-of-text: give whitespace back, largest non-'\n' first
                let mut k = None;
                for (i, c) in text[q + 1..].char_indices().rev() {
                    if c != '\n' {
                        k = Some(q + 1 + i);
                        break;
                    }
                }
                match k {
                    Some(k) => (k, line_end(text, k)),
                    None => continue,
                }
            };
            found.push(Beat { name, text: py_strip(&text[start..end]).to_string() });
            // finditer resumes at the end of the match, which is the line break, so the
            // next candidate line start is one past it, where the outer loop lands.
            pos = end;
            continue 'scan;
        }
        match text[pos..].find('\n') {
            Some(i) => pos = pos + i + 1,
            None => break,
        }
    }
    found
}

/// `ink2fountain.convert`: the fountain text, or the gate errors.
pub fn convert(text: &str, title: &str) -> Result<String, Vec<String>> {
    let found = scan_beats(text);
    let names: Vec<&'static str> = found.iter().map(|b| b.name).collect();
    let mut errs: Vec<String> = Vec::new();
    for b in BEATS {
        if !names.contains(&b) {
            errs.push(format!("missing beat {}", b));
        }
    }
    let expected: Vec<&'static str> =
        BEATS.iter().copied().filter(|b| names.contains(b)).collect();
    if names != expected {
        errs.push(format!("beats out of order: {}", py_repr_str_list(&names)));
    }
    if !errs.is_empty() {
        return Err(errs);
    }
    let mut out: Vec<String> = vec![
        format!("Title: {}", title),
        "Genre: fictional".to_string(),
        String::new(),
        "INT. STORY - NIGHT".to_string(),
        String::new(),
    ];
    for (i, beat) in found.iter().enumerate().take(6) {
        let words = py_split_ws(&beat.text).len();
        let secs = (py_round(words as f64 / 2.6) + 2).clamp(4, 9);
        out.push(format!(
            "[[SHOT: {} [{}] {} | {}, thirds | {}]]",
            beat.name.to_lowercase(),
            beat.name,
            SIZES[i],
            CAMS[i],
            secs
        ));
        out.push(format!("Beat {}: {}", beat.name, beat.text));
        out.push(String::new());
        out.push("NARRATOR".to_string());
        out.push(beat.text.clone());
        out.push(String::new());
    }
    Ok(out.join("\n"))
}

/// `ink2fountain.py story.ink [out.fountain]`. Returns the process exit code.
pub fn run(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("usage: cute3d-render ink2fountain <story.ink> [out.fountain]");
        return 2;
    }
    let src = PathBuf::from(&args[0]);
    let text = match read_text(&src) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("ink2fountain: {}: {}", src.display(), e);
            return 2;
        }
    };
    match convert(&text, &py_stem(&src)) {
        Err(errs) => {
            println!("INK GATE FAIL: {}", errs.join("; "));
            1
        }
        Ok(fountain) => {
            let dst = if args.len() > 1 {
                PathBuf::from(&args[1])
            } else {
                py_with_suffix(&src, ".fountain")
            };
            if let Err(e) = std::fs::write(&dst, fountain) {
                eprintln!("ink2fountain: {}: {}", dst.display(), e);
                return 2;
            }
            println!("INK GATE PASS -> {}", dst.display());
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_rest_takes_next_line() {
        let beats = scan_beats("RULE:\nThe rule text lives on the next line.\nPROOF: p\n");
        assert_eq!(beats[0].name, "RULE");
        assert_eq!(beats[0].text, "The rule text lives on the next line.");
        assert_eq!(beats[1].name, "PROOF");
    }

    #[test]
    fn cross_newline_swallows_the_next_beat() {
        let beats = scan_beats("RULE:\nPROOF: x\n");
        assert_eq!(beats.len(), 1);
        assert_eq!(beats[0].name, "RULE");
        assert_eq!(beats[0].text, "PROOF: x");
    }

    #[test]
    fn colon_at_end_of_file_does_not_match() {
        assert!(scan_beats("RULE:").is_empty());
        assert!(scan_beats("RULE:\n").is_empty());
        // but a trailing space gives \s* something to hand back
        assert_eq!(scan_beats("RULE: ").len(), 1);
        assert_eq!(scan_beats("RULE: ")[0].text, "");
        assert_eq!(scan_beats("RULE: \n")[0].text, "");
    }

    #[test]
    fn six_beats_in_order_pass() {
        let src = BEATS.map(|b| format!("{}: two words\n", b)).join("");
        let out = convert(&src, "t").unwrap();
        assert!(out.starts_with("Title: t\nGenre: fictional\n\nINT. STORY - NIGHT\n\n[[SHOT: rule [RULE] WS |"));
        assert!(out.ends_with("two words\n"));
    }
}
