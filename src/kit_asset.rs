// ASSET KIT. Art that lives on someone's page: a hero beside a headline, a feature tile, a row of
// spots, a social card. Ported from the engine's `assetKit.ts` (99 lines, 0.18.0). Three things change
// when a picture leaves its own card and sits on a site:
//   1. placement: the art has a region, and the headline has a zone the art must never enter;
//   2. ground: the paper IS the page colour, so every neutral moves to suit it, light or dark;
//   3. brand: one hex colours a whole part (solid) or just its strokes and dots (lines).
//
// Ported here: PLACEMENTS, fitBox, strongPoint, and the colour machinery the rest of the kits hang
// their palettes on - hexRgb, the OKLab conversions, fromLab (a colour outside sRGB keeps its
// lightness and hue and gives up chroma until it fits), isDark, rampFrom and pagePalette.
// The plate is a palette chart: the same four materials moved onto a light page and a dark one, with
// a brand colour put in twice, solid and lines. Any rounding difference in the OKLab maths shows up
// as a swatch of the wrong colour, so the number is the colour maths, not the drawing.
use crate::canvas::{Canvas, Paint, Path};
use crate::gallery;

pub const KIT: &str = "asset";

#[derive(Clone, Copy)]
pub struct Rect { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }

#[derive(Clone)]
pub struct Placement { pub w: f64, pub h: f64, pub art: Rect, pub safe: Option<Rect>, pub pad: f64, pub note: &'static str }

fn r(x: f64, y: f64, w: f64, h: f64) -> Rect { Rect { x, y, w, h } }

/// canvases by where the art sits, in logical units near CSS pixels at the size the art is shown
pub fn placements() -> Vec<(&'static str, Placement)> {
    vec![
        ("heroSide", Placement { w: 1600.0, h: 900.0, art: r(700.0, 60.0, 840.0, 780.0), safe: Some(r(0.0, 0.0, 640.0, 900.0)), pad: 32.0, note: "words on the left, the object on the right, its moment turned toward the words" }),
        ("heroSideLeft", Placement { w: 1600.0, h: 900.0, art: r(60.0, 60.0, 840.0, 780.0), safe: Some(r(960.0, 0.0, 640.0, 900.0)), pad: 32.0, note: "heroSide mirrored" }),
        ("heroStack", Placement { w: 1600.0, h: 900.0, art: r(200.0, 330.0, 1200.0, 540.0), safe: Some(r(0.0, 0.0, 1600.0, 300.0)), pad: 32.0, note: "words above, a long low object under them" }),
        ("art", Placement { w: 1200.0, h: 900.0, art: r(0.0, 0.0, 1200.0, 900.0), safe: None, pad: 36.0, note: "the page sets its own words" }),
        ("card", Placement { w: 800.0, h: 600.0, art: r(0.0, 0.0, 800.0, 600.0), safe: None, pad: 36.0, note: "a feature card" }),
        ("icon", Placement { w: 480.0, h: 480.0, art: r(0.0, 0.0, 480.0, 480.0), safe: None, pad: 28.0, note: "a small single object; simplify the parts rather than shrink them" }),
        ("strip", Placement { w: 1920.0, h: 480.0, art: r(0.0, 28.0, 1920.0, 424.0), safe: None, pad: 28.0, note: "a band between sections; the art may be cropped by a single side of the band, no more" }),
        ("social", Placement { w: 1200.0, h: 630.0, art: r(600.0, 45.0, 560.0, 540.0), safe: Some(r(0.0, 0.0, 560.0, 630.0)), pad: 28.0, note: "a link preview: words left, object right, its own ground" }),
        ("slide", Placement { w: 1920.0, h: 1080.0, art: r(860.0, 90.0, 1000.0, 900.0), safe: Some(r(0.0, 0.0, 800.0, 1080.0)), pad: 36.0, note: "a deck slide" }),
    ]
}

/// the art region shrunk by its pad, as the corner box [x0, y0, x1, y1] a camera fit takes
pub fn fit_box(p: &Placement) -> [f64; 4] {
    [p.art.x + p.pad, p.art.y + p.pad, p.art.x + p.art.w - p.pad, p.art.y + p.art.h - p.pad]
}

/// where the eye should land: a third of the way into the art region, on the side nearest the text
pub fn strong_point(p: &Placement) -> [f64; 2] {
    let above = match p.safe { Some(s) => s.w >= p.w, None => false };
    let cx = match p.safe { Some(s) => s.x + s.w / 2.0, None => 0.0 };
    let ax = p.art.x + p.art.w / 2.0;
    let fx = match p.safe { None => 1.0 / 2.0, Some(_) => if above { 1.0 / 2.0 } else if cx < ax { 1.0 / 3.0 } else { 2.0 / 3.0 } };
    [p.art.x + p.art.w * fx, p.art.y + p.art.h * if above { 1.0 / 3.0 } else { 0.45 }]
}

// ---------------------------------------------------------------- colour in a perceptual space (OKLab)
pub type Lab = [f64; 3];
fn to_lin(c: f64) -> f64 { if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } }
fn to_srgb(c: f64) -> f64 { if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 } }

pub fn hex_rgb(h: &str) -> [f64; 3] {
    let s = h.trim_start_matches('#');
    let n = u32::from_str_radix(s.get(0..6).unwrap_or("000000"), 16).unwrap_or(0);
    [((n >> 16) & 255) as f64 / 255.0, ((n >> 8) & 255) as f64 / 255.0, (n & 255) as f64 / 255.0]
}

pub fn to_lab(hex: &str) -> Lab {
    let c = hex_rgb(hex);
    let (r, g, b) = (to_lin(c[0]), to_lin(c[1]), to_lin(c[2]));
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    [
        0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
    ]
}

fn lab_rgb(lab: Lab) -> [f64; 3] {
    let [l0, a, b] = lab;
    let l = (l0 + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m = (l0 - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s = (l0 - 0.0894841775 * a - 1.291485548 * b).powi(3);
    [
        to_srgb(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
        to_srgb(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
        to_srgb(-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s),
    ]
}

/// back to hex; a colour outside sRGB keeps its lightness and hue and gives up chroma until it fits
pub fn from_lab(lab: Lab) -> String {
    let l = lab[0].clamp(0.0, 1.0);
    let (mut a, mut b) = (lab[1], lab[2]);
    for _ in 0..24 {
        let rgb = lab_rgb([l, a, b]);
        if rgb.iter().all(|v| *v >= -1e-4 && *v <= 1.0 + 1e-4) { break; }
        a *= 0.88;
        b *= 0.88;
    }
    let rgb = lab_rgb([l, a, b]);
    let mut s = String::from("#");
    for v in rgb { s.push_str(&format!("{:02x}", (v.clamp(0.0, 1.0) * 255.0).round() as u8)); }
    s
}

/// a page is dark when white text would read better on it than black
pub fn is_dark(paper: &str) -> bool {
    let c = hex_rgb(paper);
    let (r, g, b) = (to_lin(c[0]), to_lin(c[1]), to_lin(c[2]));
    0.2126 * r + 0.7152 * g + 0.0722 * b < 0.18
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mode { Solid, Lines }

#[derive(Clone)]
pub enum Colour { Hex(String), Part { hex: String, mode: Mode } }

impl Colour {
    fn hex(&self) -> &str { match self { Colour::Hex(h) => h, Colour::Part { hex, .. } => hex } }
    fn mode(&self) -> Mode { match self { Colour::Hex(_) => Mode::Solid, Colour::Part { mode, .. } => *mode } }
}

#[derive(Clone)]
pub struct Material { pub name: String, pub ramp: [String; 5], pub seam: String, pub ink: String, pub pigment: Option<String>, pub accent: bool }

impl Material {
    pub fn new(name: &str, ramp: [&str; 5], seam: &str, ink: &str, accent: bool) -> Material {
        Material { name: name.into(), ramp: ramp.map(|s| s.to_string()), seam: seam.into(), ink: ink.into(), pigment: None, accent }
    }
}

pub struct RampOut { pub ramp: [String; 5], pub seam: String, pub pigment: String }

/// one hex as a five-step material ramp in a theme: the hue and chroma stay, and the lightness sits
/// where every step stays distinct from its neighbour
pub fn ramp_from(hex: &str, dark: bool) -> RampOut {
    let l0 = to_lab(hex);
    let c = if dark { (l0[0] * 0.78).clamp(0.32, 0.64) } else { l0[0].clamp(0.36, 0.8) };
    let at = |l: f64| from_lab([l, l0[1], l0[2]]);
    RampOut {
        ramp: [at(c - 0.17), at(c - 0.09), at(c - 0.02), at(c + 0.06), at((c + 0.15).min(0.97))],
        seam: at(c - if dark { -0.12 } else { 0.26 }),
        pigment: at(c),
    }
}

pub struct PageOpts { pub paper: String, pub kit_paper: String, pub tint: f64, pub accent: Option<Colour>, pub colours: Vec<(String, Colour)> }

impl PageOpts {
    pub fn new(paper: &str) -> PageOpts {
        PageOpts { paper: paper.into(), kit_paper: "#f3f0e8".into(), tint: 0.5, accent: None, colours: Vec::new() }
    }
}

/// a palette for the kits: every material moved onto the page, brand colours put in, light or dark
pub struct Palette { dark: bool, p: Lab, k: Lab, da: f64, db: f64, accent: Option<Colour>, colours: Vec<(String, Colour)> }

impl Palette {
    pub fn new(o: &PageOpts) -> Palette {
        let dark = is_dark(&o.paper);
        let p = to_lab(&o.paper);
        let k = to_lab(&o.kit_paper);
        Palette { dark, p, k, da: (p[1] - k[1]) * o.tint, db: (p[2] - k[2]) * o.tint, accent: o.accent.clone(), colours: o.colours.clone() }
    }

    fn mv(&self, hex: &str, base: f64) -> String {
        let [l, a, b] = to_lab(hex);
        if !self.dark { return from_lab([l + (self.p[0] - self.k[0]), a + self.da, b + self.db]); }
        from_lab([self.p[0] + 0.07 + (l - base).max(0.0) * 0.85, a * 0.85 + self.da, b * 0.85 + self.db])
    }

    pub fn apply(&self, m: &Material) -> Material {
        let base = to_lab(&m.ramp[0])[0] - 0.02;
        let mut out = Material {
            name: m.name.clone(),
            ramp: m.ramp.clone().map(|c| self.mv(&c, base)),
            seam: if self.dark { from_lab([self.p[0] + 0.2, self.da, self.db]) } else { self.mv(&m.seam, base) },
            ink: if self.dark { from_lab([(self.p[0] + 0.62).min(0.93), self.da, self.db]) } else { self.mv(&m.ink, base) },
            pigment: m.pigment.as_ref().map(|q| self.mv(q, base - 0.25)),
            accent: m.accent,
        };
        let want: Option<&Colour> = if m.accent { self.accent.as_ref() } else { self.colours.iter().find(|(n, _)| *n == m.name).map(|(_, c)| c) };
        if let Some(w) = want {
            let rr = ramp_from(w.hex(), self.dark);
            // solid: the whole part takes the colour. lines: the faces keep their greys and only
            // strokes and dots change.
            if w.mode() == Mode::Solid {
                out.ramp = rr.ramp;
                out.seam = rr.seam;
                out.pigment = Some(rr.pigment);
            } else {
                out.ink = rr.pigment.clone();
                out.seam = rr.pigment;
            }
        }
        out
    }
}

// ---------------------------------------------------------------- the plate
fn swatch(c: &mut Canvas, x: f64, y: f64, w: f64, h: f64, col: &str) {
    c.fill(&Path::rect(x as f32, y as f32, w as f32, h as f32), &Paint::solid(gallery::rgba(col, 1.0)));
}

fn materials() -> Vec<Material> {
    vec![
        Material::new("brass", ["#8a6a24", "#a8842c", "#c69f3c", "#dcbb60", "#f0d99a"], "#6b5018", "#3a2c10", true),
        Material::new("walnut", ["#4a2f1c", "#5d3c24", "#734c2e", "#8a5f3b", "#a2764c"], "#38230f", "#20140a", false),
        Material::new("ebony", ["#1b1a19", "#2a2826", "#3a3733", "#4b4742", "#5d5852"], "#141312", "#0a0a09", false),
        Material::new("chalk", ["#d8d2c4", "#e4dfd2", "#eeeae0", "#f6f3ec", "#fdfcf8"], "#bdb6a6", "#8c8676", false),
    ]
}

fn band(c: &mut Canvas, y0: f64, paper: &str, lines: bool) {
    let mut o = PageOpts::new(paper);
    o.accent = Some(Colour::Part { hex: "#c0392b".into(), mode: if lines { Mode::Lines } else { Mode::Solid } });
    let pal = Palette::new(&o);
    let (w, h) = c.size();
    swatch(c, 0.0, y0, w as f64, h as f64 - y0, paper);
    for (r, m) in materials().iter().enumerate() {
        let p = pal.apply(m);
        let yy = y0 + 40.0 + r as f64 * 100.0;
        for (i, col) in p.ramp.iter().enumerate() { swatch(c, 40.0 + i as f64 * 92.0, yy, 88.0, 84.0, col); }
        swatch(c, 40.0 + 5.0 * 92.0 + 12.0, yy, 60.0, 84.0, &p.seam);
        swatch(c, 40.0 + 5.0 * 92.0 + 84.0, yy, 60.0, 84.0, &p.ink);
        if let Some(pig) = &p.pigment { swatch(c, 40.0 + 5.0 * 92.0 + 156.0, yy, 60.0, 84.0, pig); }
    }
}

fn draw(c: &mut Canvas) {
    band(c, 0.0, "#f7f4ec", false);
    band(c, 540.0, "#171a20", true);
    // the placement guides are numbers, not paint: the plate proves the palette, and the geometry
    // (fit_box, strong_point) is exercised by the placements table itself.
    let _ = placements().len();
}

pub fn plates() -> usize { 1 }

pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[("asset", "the page palette: four materials moved onto a light page and a dark one (five-step ramps, seam, ink), with a brand colour put in solid on the light page and lines on the dark one")]
}

/// One RGB frame. The design is 1080x1080 (the size its reference still was rendered at); any other
/// size is the same picture resampled, so a check at 1080x1080 compares pixel for pixel.
pub fn plate(w: usize, h: usize, _t: f32, _probe: bool) -> Vec<u8> {
    const S: usize = 1080;
    let mut c = Canvas::new(S, S);
    draw(&mut c);
    let mut rgb = vec![0u8; S * S * 3];
    crate::canvas::snap_plate(&c);
    c.compose_into(&mut rgb);
    if (w, h) == (S, S) { return rgb; }
    resample_rgb(&rgb, S, S, w, h)
}

/// Bilinear resample of an RGB buffer, appended so this file stands alone: the same function lives in
/// kit_folktale.rs, and a kit that reaches into a sibling kit only builds when that sibling is in the
/// crate too. One kit, one file.
fn resample_rgb(src: &[u8], sw: usize, sh: usize, w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 3];
    for y in 0..h {
        let sy = (y as f64 + 0.5) * sh as f64 / h as f64 - 0.5;
        let y0 = sy.floor().max(0.0) as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let fy = (sy - y0 as f64).clamp(0.0, 1.0);
        for x in 0..w {
            let sx = (x as f64 + 0.5) * sw as f64 / w as f64 - 0.5;
            let x0 = sx.floor().max(0.0) as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let fx = (sx - x0 as f64).clamp(0.0, 1.0);
            for ch in 0..3 {
                let p = |xx: usize, yy: usize| src[(yy * sw + xx) * 3 + ch] as f64;
                let top = p(x0, y0) + (p(x1, y0) - p(x0, y0)) * fx;
                let bot = p(x0, y1) + (p(x1, y1) - p(x0, y1)) * fx;
                out[(y * w + x) * 3 + ch] = (top + (bot - top) * fy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}
