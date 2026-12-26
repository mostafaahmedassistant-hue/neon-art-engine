//! Font loading, metrics and shaping.
//!
//! Shaping goes through rustybuzz (a HarfBuzz port) so kerning, ligatures and
//! any GPOS/GSUB work in the face are applied exactly as a browser would apply
//! them. Rasterisation is fontdue, driven by glyph id, so shaped output is what
//! gets drawn (no re-mapping through characters).

use std::sync::Arc;

/// A loaded face plus the vertical metrics CSS needs to place a baseline.
pub struct Font {
    data: Arc<Vec<u8>>,
    due: fontdue::Font,
    upem: f32,
    ascender: f32,
    descender: f32,
    line_gap: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct ShapedGlyph {
    pub id: u16,
    pub advance: f32,
    pub x_offset: f32,
    pub y_offset: f32,
}

/// Where a browser's font stack for the engine's overlay lands on a machine.
///
/// The engine's CSS asks for `"Arial Rounded MT Bold","Helvetica Rounded",Arial,
/// sans-serif` at weights 700-900. On the render box (Debian + fonts-liberation)
/// fontconfig resolves that to Liberation Sans Bold, and that is what the JS
/// engine actually emits there; on macOS it is Arial Rounded MT Bold. The port
/// must render the same face the capture box's browser resolves, so this is a
/// runtime input with the same resolution order, not a baked-in guess.
pub const ENGINE_FACE_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
    "/usr/share/fonts/truetype/liberation2/LiberationSans-Bold.ttf",
    "/usr/share/fonts/truetype/msttcorefonts/Arial_Bold.ttf",
    "/usr/share/fonts/truetype/msttcorefonts/arialbd.ttf",
    "/Library/Fonts/Arial Rounded Bold.ttf",
    "/System/Library/Fonts/Supplemental/Arial Rounded Bold.ttf",
];

/// A resolved face plus where it came from, so the report can say which one the
/// frame was drawn with.
pub struct FaceChoice {
    pub font: Font,
    pub source: String,
    pub family: String,
}

impl Font {
    /// Resolve the engine's overlay face the way the browser does on this
    /// machine, falling back to the embedded Poppins when no bold sans from the
    /// stack is installed.
    pub fn engine_default() -> FaceChoice {
        for path in ENGINE_FACE_CANDIDATES {
            if let Ok(data) = std::fs::read(path) {
                if let Ok(font) = Font::from_bytes(data) {
                    let family = font.family_name().unwrap_or_else(|| (*path).to_string());
                    return FaceChoice { font, source: (*path).to_string(), family };
                }
            }
        }
        let font = Font::from_bytes(crate::POPPINS_800.to_vec())
            .expect("vendored Poppins must parse");
        FaceChoice {
            font,
            source: "embedded Poppins 800 (no face from the engine stack found on this machine)"
                .into(),
            family: "Poppins".into(),
        }
    }

    /// Family name from the face's `name` table, if it has one.
    pub fn family_name(&self) -> Option<String> {
        let face = rustybuzz::Face::from_slice(&self.data, 0)?;
        for name in face.names() {
            if name.name_id == 1 {
                if let Some(s) = name.to_string() {
                    return Some(s);
                }
            }
        }
        None
    }

    pub fn from_bytes(data: Vec<u8>) -> Result<Font, String> {
        let upem;
        let ascender;
        let descender;
        let line_gap;
        {
            let face = rustybuzz::Face::from_slice(&data, 0)
                .ok_or_else(|| "font: not a readable TrueType/OpenType face".to_string())?;
            upem = face.units_per_em() as f32;
            if upem <= 0.0 {
                return Err("font: units_per_em is zero".into());
            }
            ascender = face.ascender() as f32 / upem;
            descender = -(face.descender() as f32) / upem;
            line_gap = face.line_gap() as f32 / upem;
        }
        let due = fontdue::Font::from_bytes(data.as_slice(), fontdue::FontSettings::default())
            .map_err(|e| format!("font: fontdue could not parse: {e}"))?;
        Ok(Font { data: Arc::new(data), due, upem, ascender, descender, line_gap })
    }

    /// Ascent as a fraction of the font size (hhea/OS2, the metric browsers use).
    pub fn ascent_ratio(&self) -> f32 {
        self.ascender
    }
    /// Descent as a positive fraction of the font size.
    pub fn descent_ratio(&self) -> f32 {
        self.descender
    }
    /// `line-height: normal` as a multiple of the font size.
    pub fn normal_line_height(&self) -> f32 {
        self.ascender + self.descender + self.line_gap
    }
    pub fn line_gap_ratio(&self) -> f32 {
        self.line_gap
    }
    pub fn units_per_em(&self) -> f32 {
        self.upem
    }

    pub fn glyph_index(&self, c: char) -> Option<u16> {
        let face = rustybuzz::Face::from_slice(&self.data, 0)?;
        face.glyph_index(c).map(|g| g.0)
    }

    pub fn has_char(&self, c: char) -> bool {
        self.glyph_index(c).is_some()
    }

    /// Shape one run of text at `size` px, left-to-right.
    pub fn shape(&self, text: &str, size: f32) -> Vec<ShapedGlyph> {
        let face = match rustybuzz::Face::from_slice(&self.data, 0) {
            Some(f) => f,
            None => return Vec::new(),
        };
        let mut buf = rustybuzz::UnicodeBuffer::new();
        buf.push_str(text);
        buf.set_direction(rustybuzz::Direction::LeftToRight);
        buf.guess_segment_properties();
        let out = rustybuzz::shape(&face, &[], buf);
        let k = size / self.upem;
        out.glyph_infos()
            .iter()
            .zip(out.glyph_positions().iter())
            .map(|(info, pos)| ShapedGlyph {
                id: info.glyph_id as u16,
                advance: pos.x_advance as f32 * k,
                x_offset: pos.x_offset as f32 * k,
                y_offset: pos.y_offset as f32 * k,
            })
            .collect()
    }

    pub(crate) fn due(&self) -> &fontdue::Font {
        &self.due
    }
}
