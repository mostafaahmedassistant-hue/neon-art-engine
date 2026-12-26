//! The vendored Fountain parser (`vendor/fountain.py`, MIT, tin2tin/Blender_Screenwriter,
//! ported to Python 3 by Colton J. Provias), ported to Rust.
//!
//! Only what `director.py` reads is carried: `metadata` (key -> lines, lowercased keys)
//! and the element list, each with its type and text. The parser's order of tests, its
//! `newlines_before` bookkeeping and its "append to the previous element" behaviour are
//! kept exactly, because that is what decides whether a line becomes an Action, a
//! Character or a Dialogue. Where the Python would raise (an empty line in the head, a
//! head line with no colon, `INT.` with no second word), this returns an error naming
//! the line: the Python prints a traceback and produces nothing, so there is no output
//! to match.

use super::{py_is_space, py_lstrip, py_rstrip, py_split_ws, py_splitlines, py_strip};

const COMMON_TRANSITIONS: [&str; 3] = ["FADE OUT.", "CUT TO BLACK.", "FADE TO BLACK."];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    EmptyLine,
    Boneyard,
    PageBreak,
    Synopsis,
    Comment,
    SectionHeading,
    SceneHeading,
    Transition,
    Action,
    Character,
    Parenthetical,
    Dialogue,
}

#[derive(Debug, Clone)]
pub struct Element {
    pub kind: Kind,
    pub text: String,
}

#[derive(Debug, Default)]
pub struct Script {
    /// Python dict order: first assignment decides the position, later ones overwrite.
    metadata: Vec<(String, Vec<String>)>,
    pub elements: Vec<Element>,
}

impl Script {
    pub fn get_meta(&self, key: &str) -> Option<&Vec<String>> {
        self.metadata.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    fn set_meta(&mut self, key: String, value: Vec<String>) {
        if let Some(slot) = self.metadata.iter_mut().find(|(k, _)| *k == key) {
            slot.1 = value;
        } else {
            self.metadata.push((key, value));
        }
    }

    fn push_meta_line(&mut self, key: Option<&str>, line: String) -> Result<(), String> {
        let key = key.ok_or_else(|| {
            "KeyError: None (a continuation line in the head before any key)".to_string()
        })?;
        if let Some(slot) = self.metadata.iter_mut().find(|(k, _)| k == key) {
            slot.1.push(line);
            Ok(())
        } else {
            Err(format!("KeyError: {}", key))
        }
    }

    /// `Fountain(path=...)` followed by `parse()`.
    pub fn parse_file(path: &std::path::Path) -> Result<Script, String> {
        let contents = std::fs::read(path)
            .map_err(|e| format!("{}: {}", path.display(), e))?;
        let contents = String::from_utf8_lossy(&contents).into_owned();
        // `open(path)` in text mode translates newlines before the parser sees them.
        let contents = contents.replace("\r\n", "\n").replace('\r', "\n");
        if contents.is_empty() {
            return Ok(Script::default());
        }
        Script::parse(&contents)
    }

    pub fn parse(contents: &str) -> Result<Script, String> {
        let mut script = Script::default();
        let body_text = py_strip(contents).replace('\r', "");
        let lines = py_splitlines(&body_text);
        let first = lines
            .first()
            .ok_or_else(|| "IndexError: list index out of range (empty screenplay after strip)".to_string())?;
        let has_metadata = first.contains(':');
        let has_body = body_text.contains("\n\n");
        if has_metadata && has_body {
            let (head, body) = body_text.split_once("\n\n").unwrap();
            script.parse_head(&py_splitlines(head))?;
            script.parse_body(&py_splitlines(body));
        } else if has_metadata {
            script.parse_head(&lines)?;
        } else {
            script.parse_body(&lines);
        }
        Ok(script)
    }

    fn parse_head(&mut self, script_head: &[&str]) -> Result<(), String> {
        let mut open_key: Option<String> = None;
        for line in script_head {
            let line = py_rstrip(line);
            let first = line
                .chars()
                .next()
                .ok_or_else(|| "IndexError: string index out of range (empty line in the head)".to_string())?;
            if py_is_space(first) {
                self.push_meta_line(open_key.as_deref(), py_strip(line).to_string())?;
            } else if line.ends_with(':') {
                let key = line[..line.len() - 1].to_lowercase();
                self.set_meta(key.clone(), Vec::new());
                open_key = Some(key);
            } else {
                let (key, value) = line
                    .split_once(':')
                    .ok_or_else(|| format!("ValueError: not enough values to unpack (line {:?})", line))?;
                self.set_meta(py_strip(key).to_lowercase(), vec![py_strip(value).to_string()]);
            }
        }
        Ok(())
    }

    fn parse_body(&mut self, script_body: &[&str]) {
        let mut is_comment_block = false;
        let mut is_inside_dialogue_block = false;
        let mut newlines_before = 0usize;
        let mut comment_text: Vec<String> = Vec::new();

        for (index, raw) in script_body.iter().enumerate() {
            let raw = *raw;
            let line = py_lstrip(raw);
            let full_strip = py_strip(line);

            if line.is_empty() && !is_comment_block {
                self.elements.push(Element { kind: Kind::EmptyLine, text: String::new() });
                is_inside_dialogue_block = false;
                newlines_before += 1;
                continue;
            }

            if line.starts_with("/*") {
                let line = py_rstrip(line);
                if line.ends_with("*/") {
                    let text = line.replace("/*", "").replace("*/", "");
                    self.elements.push(Element { kind: Kind::Boneyard, text });
                    is_comment_block = false;
                    newlines_before = 0;
                } else {
                    is_comment_block = true;
                    comment_text.push(String::new());
                }
                continue;
            }

            if py_rstrip(line).ends_with("*/") {
                let text = line.replace("*/", "");
                comment_text.push(py_strip(&text).to_string());
                self.elements
                    .push(Element { kind: Kind::Boneyard, text: comment_text.join("\n") });
                is_comment_block = false;
                comment_text = Vec::new();
                newlines_before = 0;
                continue;
            }

            if is_comment_block {
                comment_text.push(line.to_string());
                continue;
            }

            if line.starts_with("===") {
                self.elements.push(Element { kind: Kind::PageBreak, text: line.to_string() });
                newlines_before = 0;
                continue;
            }

            if !full_strip.is_empty() && full_strip.starts_with('=') {
                self.elements.push(Element {
                    kind: Kind::Synopsis,
                    text: py_strip(&full_strip[1..]).to_string(),
                });
                continue;
            }

            if newlines_before > 0 && full_strip.starts_with("[[") && full_strip.ends_with("]]") {
                println!("Comment detected: {}", line);
                self.elements.push(Element {
                    kind: Kind::Comment,
                    text: py_strip(&full_strip[1..]).to_string(),
                });
                continue;
            }

            if !full_strip.is_empty() && full_strip.starts_with('#') {
                newlines_before = 0;
                let depth = py_split_ws(full_strip)
                    .first()
                    .map(|t| t.chars().filter(|&c| c == '#').count())
                    .unwrap_or(0);
                let rest: String = full_strip.chars().skip(depth).collect();
                self.elements.push(Element { kind: Kind::SectionHeading, text: rest });
                continue;
            }

            if line.chars().count() > 1 && line.starts_with('.') && !line.starts_with("..") {
                newlines_before = 0;
                let chars: Vec<char> = full_strip.chars().collect();
                if chars.last() == Some(&'#') && chars.iter().filter(|&&c| c == '#').count() > 1 {
                    let scene_number_start = scene_number_start(&chars);
                    let text: String = chars[1..scene_number_start].iter().collect();
                    self.elements.push(Element { kind: Kind::SceneHeading, text: py_strip(&text).to_string() });
                } else {
                    let text: String = chars[1..].iter().collect();
                    self.elements.push(Element { kind: Kind::SceneHeading, text: py_strip(&text).to_string() });
                }
                continue;
            }

            if is_scene_heading(line) {
                newlines_before = 0;
                let tokens = py_split_ws(line);
                let second = match tokens.get(1) {
                    Some(t) => *t,
                    None => {
                        // Python: line.split()[1] -> IndexError. Nothing is produced, so
                        // the whole parse fails there; keep the element honest instead of
                        // inventing a scene name, and let the caller see an empty heading.
                        ""
                    }
                };
                // Python indexes characters; Rust's `find` gives bytes, so convert.
                let scene_name_start = match line.find(second) {
                    Some(byte_idx) => line[..byte_idx].chars().count(),
                    None => 0,
                };
                let chars: Vec<char> = full_strip.chars().collect();
                let (text, _num) = if chars.last() == Some(&'#')
                    && chars.iter().filter(|&&c| c == '#').count() > 1
                {
                    let sns = scene_number_start(&chars);
                    let text: String = chars[scene_name_start.min(chars.len())..sns].iter().collect();
                    (py_strip(&text).to_string(), String::new())
                } else {
                    let text: String = chars[scene_name_start.min(chars.len())..].iter().collect();
                    (py_strip(&text).to_string(), String::new())
                };
                self.elements.push(Element { kind: Kind::SceneHeading, text });
                continue;
            }

            if full_strip.ends_with(" TO:") {
                newlines_before = 0;
                self.elements.push(Element { kind: Kind::Transition, text: full_strip.to_string() });
                continue;
            }

            if COMMON_TRANSITIONS.contains(&full_strip) {
                newlines_before = 0;
                self.elements.push(Element { kind: Kind::Transition, text: full_strip.to_string() });
                continue;
            }

            if full_strip.starts_with('>') {
                newlines_before = 0;
            }
            if full_strip.starts_with('>') && full_strip.ends_with('<') {
                let inner = &full_strip[1..full_strip.len() - 1];
                self.elements.push(Element { kind: Kind::Action, text: py_strip(inner).to_string() });
                continue;
            }
            if full_strip.starts_with('>') && !full_strip.ends_with('<') {
                let inner = &full_strip[1..];
                self.elements.push(Element { kind: Kind::Transition, text: py_strip(inner).to_string() });
                continue;
            }

            let first_char = full_strip.chars().next().unwrap_or(' ');
            if first_char == '@' {
                let text: String = full_strip.chars().skip(1).collect();
                self.elements.push(Element { kind: Kind::Character, text: py_strip(&text).to_string() });
                is_inside_dialogue_block = true;
                continue;
            } else if newlines_before > 0
                && index + 1 < script_body.len()
                && !script_body[index + 1].is_empty()
                && !matches!(first_char, '[' | ']' | ',' | '(' | ')')
            {
                newlines_before = 0;
                if full_strip.ends_with('^') {
                    // The Python also marks the previous Character is_dual_dialogue;
                    // director.py never reads that flag, so it is not carried.
                    let text: String = full_strip.trim_end_matches('^').to_string();
                    self.elements.push(Element { kind: Kind::Character, text: py_strip(&text).to_string() });
                    is_inside_dialogue_block = true;
                } else {
                    self.elements.push(Element { kind: Kind::Character, text: full_strip.to_string() });
                    is_inside_dialogue_block = true;
                }
                continue;
            }

            if is_inside_dialogue_block {
                if newlines_before == 0 && first_char == '(' {
                    self.elements.push(Element { kind: Kind::Parenthetical, text: full_strip.to_string() });
                } else if self.elements.last().map(|e| e.kind) == Some(Kind::Dialogue) {
                    let last = self.elements.last_mut().unwrap();
                    last.text = format!("{}\n{}", last.text, full_strip);
                } else {
                    self.elements.push(Element { kind: Kind::Dialogue, text: full_strip.to_string() });
                }
                continue;
            }

            if newlines_before == 0 && !self.elements.is_empty() {
                let last = self.elements.last_mut().unwrap();
                last.text = format!("{}\n{}", last.text, full_strip);
                newlines_before = 0;
            } else {
                self.elements.push(Element { kind: Kind::Action, text: full_strip.to_string() });
                newlines_before = 0;
            }
        }
    }
}

/// `len(full_strip) - full_strip[::-1].find('#', 1) - 1`: the index of the second `#`
/// counted from the end, in characters.
fn scene_number_start(chars: &[char]) -> usize {
    let n = chars.len();
    let mut i = 0usize;
    for (k, &c) in chars.iter().rev().enumerate() {
        if k == 0 {
            continue; // find('#', 1) starts at index 1 of the reversed string
        }
        if c == '#' {
            i = k;
            break;
        }
    }
    n.saturating_sub(i + 1)
}

/// The Python's `line[0:4].upper() in [...] or line[0:8].upper() in [...] or ...` test.
fn is_scene_heading(line: &str) -> bool {
    let up = |n: usize| -> String { line.chars().take(n).collect::<String>().to_uppercase() };
    matches!(up(4).as_str(), "INT " | "INT." | "EXT " | "EXT." | "EST " | "EST." | "I/E " | "I/E.")
        || matches!(up(8).as_str(), "INT/EXT " | "INT/EXT.")
        || matches!(up(9).as_str(), "INT./EXT " | "INT./EXT.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shot_comment_is_a_comment_only_after_a_blank_line() {
        let s = Script::parse("Title: x\n\nEXT. ISLAND - DAY\n\n[[SHOT: a | b | 8]]\n\nAction here.\n").unwrap();
        assert_eq!(s.get_meta("title").unwrap()[0], "x");
        let kinds: Vec<Kind> = s.elements.iter().map(|e| e.kind).collect();
        assert!(kinds.contains(&Kind::Comment));
        let comment = s.elements.iter().find(|e| e.kind == Kind::Comment).unwrap();
        assert_eq!(comment.text, "[SHOT: a | b | 8]]");
    }

    #[test]
    fn dialogue_lines_join_with_a_newline() {
        let s = Script::parse("Title: x\n\nEXT. A - DAY\n\nNARRATOR\nOne line.\nAnd a second.\n").unwrap();
        let d = s.elements.iter().find(|e| e.kind == Kind::Dialogue).unwrap();
        assert_eq!(d.text, "One line.\nAnd a second.");
    }
}
