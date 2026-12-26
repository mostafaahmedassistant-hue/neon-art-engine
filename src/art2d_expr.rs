//! ART 2D, the expression library: one table, shared by every character.
//!
//! An expression here is numbers, not drawing. It says how far the brows tilt and lift, how far the
//! upper lid comes down, how flat the lower lid sits, how big the iris is, which mouth shape the face
//! wants, whether the teeth show, and which way the mouth's corners turn. It says nothing about any
//! particular face.
//!
//! A character's art module supplies the parts - a brow shape, an eye, a lid, a mouth, teeth - and
//! reads these numbers to place and deform them. So a new character inherits the whole set by
//! existing, and adding a character never adds an expression. That is the point of the split: the
//! eight below were measured off the sheet and are the engine's now, not one character's.

/// The mouth shapes a face can ask for. A character draws each of these once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouthShape {
    /// a line with a slight downward ease: resting, speaking, and the base of most expressions
    Line,
    /// corners down, the middle raised a little
    Frown,
    /// corners up
    Smile,
    /// a wide flat opening with a row of teeth and their separations
    Gritted,
    /// an open mouth, taller than it is wide, no teeth: surprise, a shout
    Open,
    /// wide open with the teeth at the top and the tongue low: laughing
    Grin,
}

/// One expression, as numbers. `key` is its name in the table, so a character can log or name what it
/// drew without a second lookup.
#[derive(Clone, Copy, Debug)]
pub struct Face {
    pub key: &'static str,
    /// how far the brow's inner end sits below its outer end: + angry, - worried
    pub brow_angle: f32,
    /// the whole brow lifted (+) or dropped (-)
    pub brow_lift: f32,
    /// the arch between the ends: negative arches up
    pub brow_arch: f32,
    /// the upper lid's opening: 1.0 is the eye's resting height, 0.0 is shut, above 1.0 is wide
    pub lid_upper: f32,
    /// the outer corner against the inner: + outer down (sad), - outer up (sharp, sly)
    pub lid_tilt: f32,
    /// the lower lid: 0.0 round, 1.0 flat, which is what makes an eye read as narrow rather than big
    pub lid_lower: f32,
    /// the iris against its resting size: smaller reads as shock, larger as a soft look
    pub pupil: f32,
    pub mouth: MouthShape,
    pub mouth_w: f32,
    pub mouth_h: f32,
    /// the teeth show
    pub teeth: bool,
    /// the mouth's corners: + up, - down
    pub corner: f32,
    pub tears: bool,
    pub blush: f32,
}

const BASE: Face = Face {
    key: "neutral",
    brow_angle: 0.0,
    brow_lift: 0.0,
    brow_arch: -0.018,
    lid_upper: 1.0,
    lid_tilt: 0.0,
    lid_lower: 0.80,
    pupil: 1.0,
    mouth: MouthShape::Line,
    mouth_w: 0.096,
    mouth_h: 0.024,
    teeth: false,
    corner: 0.0,
    tears: false,
    blush: 0.0,
};

/// The expression set. The eight named on the character sheet come first, one for one, and the rest
/// are the names the trunk's films already use, so a film written before the split still renders.
pub fn get(name: &str) -> Face {
    let f = match name {
        // ---- the sheet's eight, measured off its portraits
        "serious" => Face { brow_angle: 0.010, brow_arch: -0.014, lid_lower: 0.88, corner: 0.0, ..BASE },
        "smile" => Face { brow_lift: 0.006, brow_arch: -0.028, mouth: MouthShape::Smile, mouth_w: 0.108, corner: 0.7, blush: 0.12, ..BASE },
        "sad" => Face { brow_angle: -0.028, brow_lift: 0.010, brow_arch: -0.004, lid_tilt: 0.012, mouth: MouthShape::Frown, mouth_w: 0.104, corner: -0.8, blush: 0.10, ..BASE },
        "annoyed" => Face { brow_angle: 0.026, brow_lift: -0.008, brow_arch: -0.002, lid_upper: 0.70, lid_tilt: -0.010, lid_lower: 0.92, mouth: MouthShape::Frown, mouth_w: 0.092, corner: -0.5, ..BASE },
        "surprised" => Face { brow_lift: 0.030, brow_arch: -0.032, lid_upper: 1.16, pupil: 0.82, mouth: MouthShape::Open, mouth_w: 0.092, mouth_h: 0.124, blush: 0.05, ..BASE },
        "gritted" => Face { brow_angle: 0.034, brow_lift: -0.010, brow_arch: -0.002, lid_upper: 0.88, lid_lower: 0.92, mouth: MouthShape::Gritted, mouth_w: 0.140, mouth_h: 0.048, teeth: true, corner: -0.3, blush: 0.05, ..BASE },
        "determined" => Face { brow_angle: 0.022, brow_lift: -0.004, brow_arch: -0.010, lid_upper: 0.94, mouth: MouthShape::Line, mouth_w: 0.100, corner: -0.2, ..BASE },
        "laugh" => Face { brow_lift: 0.014, brow_arch: -0.026, lid_upper: 0.62, lid_lower: 0.90, mouth: MouthShape::Grin, mouth_w: 0.116, mouth_h: 0.092, teeth: true, corner: 0.8, blush: 0.22, ..BASE },
        "neutral" => BASE,
        // ---- the trunk's older names, kept so existing films render unchanged
        "worried" => Face { brow_angle: -0.020, brow_lift: 0.008, mouth: MouthShape::Line, blush: 0.15, ..BASE },
        "cry" => Face { brow_angle: -0.030, brow_lift: 0.012, lid_upper: 0.66, mouth: MouthShape::Frown, tears: true, blush: 0.45, ..BASE },
        "angry" => Face { brow_angle: 0.030, brow_lift: -0.010, mouth: MouthShape::Line, corner: -0.3, blush: 0.10, ..BASE },
        "calm" => Face { lid_upper: 0.68, mouth: MouthShape::Smile, mouth_w: 0.100, corner: 0.4, ..BASE },
        "scream" => Face { brow_lift: 0.026, lid_upper: 1.10, pupil: 0.78, mouth: MouthShape::Open, mouth_h: 0.130, ..BASE },
        _ => BASE,
    };
    Face { key: if name.is_empty() { "neutral" } else { leak(name) }, ..f }
}

/// The name a film asked for, so a character can report which expression it drew. Films name a small
/// closed set, so the leak is bounded by the number of distinct names in the project.
fn leak(name: &str) -> &'static str {
    match name {
        "serious" => "serious", "smile" => "smile", "sad" => "sad", "annoyed" => "annoyed",
        "surprised" => "surprised", "gritted" => "gritted", "determined" => "determined",
        "laugh" => "laugh", "neutral" => "neutral", "worried" => "worried", "cry" => "cry",
        "angry" => "angry", "calm" => "calm", "scream" => "scream",
        _ => "neutral",
    }
}

/// Every name the table defines, for the gate that checks a film's expressions exist.
pub const NAMES: [&str; 14] = [
    "serious", "smile", "sad", "annoyed", "surprised", "gritted", "determined", "laugh",
    "neutral", "worried", "cry", "angry", "calm", "scream",
];
