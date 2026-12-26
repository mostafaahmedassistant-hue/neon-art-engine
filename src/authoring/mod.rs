//! authoring tools, ported from the engine's Python: `ink2fountain.py` and `director.py`
//! (which brings its vendored `vendor/fountain.py` parser with it).
//!
//! This is a behaviour port, not a cleanup. Every quirk of the Python is kept on
//! purpose, because the films already on disk were produced through it. The helpers at
//! the bottom of this file exist for that reason: Python's whitespace, splitting,
//! rounding and float printing are not Rust's, and each difference changes an output.
//!
//! CLI (one subcommand per tool, same arguments as the scripts):
//!
//! ```text
//! cute3d-render ink2fountain <story.ink> [out.fountain]
//! cute3d-render director     [story.fountain] [--out DIR] [--template fictional]
//! ```

use std::path::{Path, PathBuf};

pub mod director;
pub mod fountain;
pub mod ink;

/// Entry point from `main.rs`: returns `Some(exit code)` when the arguments name one of
/// this module's subcommands, `None` when the caller should render a frame as before.
pub fn dispatch(args: &[String]) -> Option<i32> {
    match args.first().map(|s| s.as_str()) {
        Some("ink2fountain") => Some(ink::run(&args[1..])),
        Some("director") => Some(director::run(&args[1..])),
        _ => None,
    }
}

// ------------------------------------------------------- Python compatibility layer

/// Python `str.isspace()` / `\s` for `str` patterns: the Unicode whitespace set
/// *plus* U+001C..U+001F, which Python counts and Unicode does not.
pub fn py_is_space(c: char) -> bool {
    matches!(c,
        '\u{0009}'..='\u{000d}'   // \t \n \v \f \r
        | '\u{001c}'..='\u{001f}' // file/group/record/unit separator
        | '\u{0020}'
        | '\u{0085}'              // NEL
        | '\u{00a0}'              // NBSP
        | '\u{1680}'
        | '\u{2000}'..='\u{200a}'
        | '\u{2028}' | '\u{2029}'
        | '\u{202f}'
        | '\u{205f}'
        | '\u{3000}')
}

/// Python `str.isdecimal()`, which is what `\d` matches in a `str` pattern: Unicode
/// category Nd. Rust has no equivalent (`is_numeric` also takes in `No`/`Nl`, such as
/// U+00BD and U+2167), so the Nd ranges are spelled out.
pub fn py_is_decimal(c: char) -> bool {
    const ND: &[(u32, u32)] = &[
        (0x30, 0x39), (0x660, 0x669), (0x6f0, 0x6f9), (0x7c0, 0x7c9), (0x966, 0x96f),
        (0x9e6, 0x9ef), (0xa66, 0xa6f), (0xae6, 0xaef), (0xb66, 0xb6f), (0xbe6, 0xbef),
        (0xc66, 0xc6f), (0xce6, 0xcef), (0xd66, 0xd6f), (0xde6, 0xdef), (0xe50, 0xe59),
        (0xed0, 0xed9), (0xf20, 0xf29), (0x1040, 0x1049), (0x1090, 0x1099), (0x17e0, 0x17e9),
        (0x1810, 0x1819), (0x1946, 0x194f), (0x19d0, 0x19d9), (0x1a80, 0x1a89), (0x1a90, 0x1a99),
        (0x1b50, 0x1b59), (0x1bb0, 0x1bb9), (0x1c40, 0x1c49), (0x1c50, 0x1c59), (0xa620, 0xa629),
        (0xa8d0, 0xa8d9), (0xa900, 0xa909), (0xa9d0, 0xa9d9), (0xa9f0, 0xa9f9), (0xaa50, 0xaa59),
        (0xabf0, 0xabf9), (0xff10, 0xff19), (0x104a0, 0x104a9), (0x10d30, 0x10d39),
        (0x11066, 0x1106f), (0x110f0, 0x110f9), (0x11136, 0x1113f), (0x111d0, 0x111d9),
        (0x112f0, 0x112f9), (0x11450, 0x11459), (0x114d0, 0x114d9), (0x11650, 0x11659),
        (0x116c0, 0x116c9), (0x11730, 0x11739), (0x118e0, 0x118e9), (0x11950, 0x11959),
        (0x11c50, 0x11c59), (0x11d50, 0x11d59), (0x11da0, 0x11da9), (0x11f50, 0x11f59),
        (0x16a60, 0x16a69), (0x16ac0, 0x16ac9), (0x16b50, 0x16b59), (0x1d7ce, 0x1d7ff),
        (0x1e140, 0x1e149), (0x1e2f0, 0x1e2f9), (0x1e4f0, 0x1e4f9), (0x1e950, 0x1e959),
        (0x1fbf0, 0x1fbf9),
    ];
    let c = c as u32;
    ND.iter().any(|&(lo, hi)| c >= lo && c <= hi)
}

/// Python `\w` for a `str` pattern, used by `\b` in the beat and shot-size checks:
/// alphanumeric or underscore.
pub fn py_is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Python `str.strip()` with no argument.
pub fn py_strip(s: &str) -> &str {
    s.trim_matches(py_is_space)
}

pub fn py_lstrip(s: &str) -> &str {
    s.trim_start_matches(py_is_space)
}

pub fn py_rstrip(s: &str) -> &str {
    s.trim_end_matches(py_is_space)
}

/// Python `str.split()` with no argument: split on runs of `py_is_space`, no empties.
pub fn py_split_ws(s: &str) -> Vec<&str> {
    s.split(py_is_space).filter(|t| !t.is_empty()).collect()
}

/// Python `str.splitlines()`: breaks on `\n`, `\r`, `\r\n`, `\v`, `\f`, `\x1c`, `\x1d`,
/// `\x1e`, `\x85`, `\u2028`, `\u2029`, and a trailing break does not add an empty line.
pub fn py_splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut iter = s.char_indices().peekable();
    while let Some((i, c)) = iter.next() {
        let is_break = matches!(
            c,
            '\n' | '\r'
                | '\u{000b}'
                | '\u{000c}'
                | '\u{001c}'
                | '\u{001d}'
                | '\u{001e}'
                | '\u{0085}'
                | '\u{2028}'
                | '\u{2029}'
        );
        if is_break {
            out.push(&s[start..i]);
            if c == '\r' {
                if let Some(&(j, '\n')) = iter.peek() {
                    iter.next();
                    start = j + 1;
                } else {
                    start = i + 1;
                }
            } else {
                start = i + c.len_utf8();
            }
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

/// Python `round(x)` for a float with no ndigits: half-to-even, returns an integer.
pub fn py_round(x: f64) -> i64 {
    let f = x.floor();
    let frac = x - f;
    let r = if frac > 0.5 {
        f + 1.0
    } else if frac < 0.5 {
        f
    } else if (f as i64) % 2 == 0 {
        f
    } else {
        f + 1.0
    };
    r as i64
}

/// Python `round(x, 1)`: the nearest one-decimal float, halves to even. Rust's
/// `{:.1}` formats the exact binary value with the same rounding, so parse it back.
pub fn py_round_1(x: f64) -> f64 {
    format!("{:.1}", x).parse::<f64>().unwrap_or(x)
}

/// Python `repr()` of a float, which is what `str(float)` and `json.dump` print:
/// shortest round-tripping form, and always with a decimal point or exponent.
pub fn py_float_repr(x: f64) -> String {
    if x.is_nan() {
        return "NaN".to_string();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity".to_string() } else { "-Infinity".to_string() };
    }
    if x == x.trunc() && x.abs() < 1e16 {
        return format!("{:.1}", x);
    }
    format!("{}", x)
}

/// Python `repr()` of a list of strings, for the gate messages that print one.
pub fn py_repr_str_list(items: &[&str]) -> String {
    let q: Vec<String> = items
        .iter()
        .map(|s| {
            let escaped = s.replace('\\', "\\\\").replace('\'', "\\'");
            format!("'{}'", escaped)
        })
        .collect();
    format!("[{}]", q.join(", "))
}

/// `Path.read_text()`: UTF-8, universal newlines (`\r\n` and lone `\r` -> `\n`).
pub fn read_text(path: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

/// `PurePath.stem`: the file name with its last suffix removed. A leading dot is not
/// a suffix separator, and a trailing dot is not a suffix (`a.` -> stem `a.`).
pub fn py_stem(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => name[..i].to_string(),
        _ => name,
    }
}

/// `PurePath.with_suffix(suf)`: replace the last suffix, or append when there is none.
pub fn py_with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let new_name = match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => format!("{}{}", &name[..i], suffix),
        _ => format!("{}{}", name, suffix),
    };
    match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.join(new_name),
        _ => PathBuf::from(new_name),
    }
}

// ------------------------------------------------------------------- JSON writer
//
// `json.dump(obj, fh, indent=1, ensure_ascii=False)`, reproduced exactly: one space per
// level, `", "` between items becomes `,` plus a newline, `": "` after keys, and floats
// printed the way Python prints them.

pub enum Json {
    Int(i64),
    Float(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub fn dump(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, 0);
        out
    }

    fn write(&self, out: &mut String, level: usize) {
        match self {
            Json::Int(i) => out.push_str(&i.to_string()),
            Json::Float(f) => out.push_str(&py_float_repr(*f)),
            Json::Str(s) => write_json_str(out, s),
            Json::Arr(items) => {
                if items.is_empty() {
                    out.push_str("[]");
                    return;
                }
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push('\n');
                    out.push_str(&" ".repeat(level + 1));
                    item.write(out, level + 1);
                }
                out.push('\n');
                out.push_str(&" ".repeat(level));
                out.push(']');
            }
            Json::Obj(fields) => {
                if fields.is_empty() {
                    out.push_str("{}");
                    return;
                }
                out.push('{');
                for (i, (k, v)) in fields.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push('\n');
                    out.push_str(&" ".repeat(level + 1));
                    write_json_str(out, k);
                    out.push_str(": ");
                    v.write(out, level + 1);
                }
                out.push('\n');
                out.push_str(&" ".repeat(level));
                out.push('}');
            }
        }
    }
}

fn write_json_str(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitespace_is_pythons() {
        assert!(py_is_space('\u{00a0}'));
        assert!(py_is_space('\u{001c}'));
        assert!(!py_is_space('\u{180e}'));
        assert_eq!(py_split_ws("a\u{00a0}b  c"), vec!["a", "b", "c"]);
    }

    #[test]
    fn round_is_half_to_even() {
        assert_eq!(py_round(0.5), 0);
        assert_eq!(py_round(1.5), 2);
        assert_eq!(py_round(2.5), 2);
        assert_eq!(py_round(4.230769), 4);
        assert_eq!(py_round_1(9.230769230769232), 9.2);
    }

    #[test]
    fn splitlines_is_pythons() {
        assert_eq!(py_splitlines("a\nb"), vec!["a", "b"]);
        assert_eq!(py_splitlines("a\n"), vec!["a"]);
        assert_eq!(py_splitlines("\n"), vec![""]);
        assert_eq!(py_splitlines(""), Vec::<&str>::new());
        assert_eq!(py_splitlines("a\r\nb\u{000b}c"), vec!["a", "b", "c"]);
    }

    #[test]
    fn float_repr_keeps_the_point() {
        assert_eq!(py_float_repr(36.0), "36.0");
        assert_eq!(py_float_repr(9.2), "9.2");
        assert_eq!(py_float_repr(0.0), "0.0");
    }

    #[test]
    fn json_matches_python_indent_one() {
        let v = Json::Obj(vec![
            ("title".into(), Json::Str("x".into())),
            ("fps".into(), Json::Int(24)),
            ("shots".into(), Json::Arr(vec![])),
            ("list".into(), Json::Arr(vec![Json::Int(1), Json::Int(2)])),
        ]);
        assert_eq!(
            v.dump(),
            "{\n \"title\": \"x\",\n \"fps\": 24,\n \"shots\": [],\n \"list\": [\n  1,\n  2\n ]\n}"
        );
    }
}
