//! Line breaking and placement, following CSS inline layout:
//!  * a line's advance width includes letter-spacing after every character,
//!    including the last one (so centred text sits 1px left of true centre at
//!    2px letter-spacing, exactly as a browser does it);
//!  * the first baseline sits at half-leading below the line box top, where
//!    half-leading = (line-height - (ascent + descent)) / 2;
//!  * breaking is greedy at spaces and after a hyphen, like `white-space:
//!    normal`.

use crate::font::Font;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug)]
pub struct TextStyle {
    pub size: f32,
    pub letter_spacing: f32,
    /// line box height in px (CSS `line-height`)
    pub line_height: f32,
    pub align: Align,
}

impl TextStyle {
    /// CSS `line-height: normal` for this face, with the integer ascent,
    /// descent and gap a browser uses.
    pub fn normal_line_height(font: &Font, size: f32) -> f32 {
        let asc = (font.ascent_ratio() * size).round();
        let desc = (font.descent_ratio() * size).round();
        let gap = (font.line_gap_ratio() * size).round();
        asc + desc + gap
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PlacedGlyph {
    pub id: u16,
    /// pen origin x in frame px
    pub x: f32,
    /// baseline y in frame px
    pub y: f32,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub text: String,
    pub glyphs: Vec<PlacedGlyph>,
    /// advance width in px, trailing letter-spacing included
    pub width: f32,
    pub baseline: f32,
    pub x: f32,
    pub chars: usize,
}

/// Advance width of a single run, letter-spacing included.
pub fn measure(font: &Font, text: &str, style: &TextStyle) -> f32 {
    let glyphs = font.shape(text, style.size);
    let adv: f32 = glyphs.iter().map(|g| g.advance).sum();
    adv + style.letter_spacing * text.chars().count() as f32
}

fn can_break_after(c: char) -> bool {
    c == '-' || c == '/' || c == '\u{2013}' || c == '\u{2014}'
}

/// Greedy wrap to `max_width`. Explicit newlines are hard breaks. A word wider
/// than the box is left whole and reported by the caller as an overflow.
pub fn wrap(font: &Font, text: &str, style: &TextStyle, max_width: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for hard in text.split('\n') {
        let mut cur = String::new();
        let mut push = |line: &mut String, out: &mut Vec<String>| {
            out.push(line.trim_end().to_string());
            line.clear();
        };
        let mut word = String::new();
        let flush_word = |word: &mut String, cur: &mut String, out: &mut Vec<String>| {
            if word.is_empty() {
                return;
            }
            if cur.is_empty() {
                cur.push_str(word);
            } else {
                let mut cand = cur.clone();
                cand.push(' ');
                cand.push_str(word);
                if measure(font, &cand, style) <= max_width {
                    *cur = cand;
                } else {
                    out.push(std::mem::take(cur).trim_end().to_string());
                    *cur = word.clone();
                }
            }
            word.clear();
        };
        for c in hard.chars() {
            if c == ' ' {
                flush_word(&mut word, &mut cur, &mut lines);
                // a pending space becomes part of the next join
            } else {
                word.push(c);
                if can_break_after(c) {
                    flush_word(&mut word, &mut cur, &mut lines);
                }
            }
        }
        flush_word(&mut word, &mut cur, &mut lines);
        push(&mut cur, &mut lines);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// Lay a text block out inside a box starting at (box_x, box_top) with the
/// given content width. Returns one entry per visual line.
pub fn layout(
    font: &Font,
    text: &str,
    style: &TextStyle,
    box_x: f32,
    box_w: f32,
    box_top: f32,
    max_width: Option<f32>,
) -> Vec<Line> {
    let texts = match max_width {
        Some(w) => wrap(font, text, style, w),
        None => text.split('\n').map(|s| s.to_string()).collect(),
    };
    // Blink rounds the face's ascent/descent to whole pixels before using
    // them for the inline box, so a 74px Poppins line is 78 + 26 = 104 tall.
    let asc = (font.ascent_ratio() * style.size).round();
    let desc = (font.descent_ratio() * style.size).round();
    let half_leading = (style.line_height - (asc + desc)) / 2.0;
    let first_baseline = box_top + half_leading + asc;
    let mut out = Vec::new();
    for (i, t) in texts.iter().enumerate() {
        let glyphs = font.shape(t, style.size);
        let adv: f32 = glyphs.iter().map(|g| g.advance).sum();
        let nchars = t.chars().count() as f32;
        let width = adv + style.letter_spacing * nchars;
        let x = match style.align {
            Align::Left => box_x,
            Align::Center => box_x + (box_w - width) / 2.0,
            Align::Right => box_x + box_w - width,
        };
        let baseline = first_baseline + i as f32 * style.line_height;
        let mut pen = x;
        let mut placed = Vec::with_capacity(glyphs.len());
        for g in &glyphs {
            placed.push(PlacedGlyph { id: g.id, x: pen + g.x_offset, y: baseline - g.y_offset });
            pen += g.advance + style.letter_spacing;
        }
        out.push(Line { text: t.clone(), glyphs: placed, width, baseline, x, chars: t.chars().count() });
    }
    out
}
