import json, re
d = json.load(open('/tmp/styles.json'))
SANS = "sans"; MONO = "mono"; SERIF = "serif"
def fam(f):
    if 'Mono' in f: return 'Mono'
    if 'Serif' in f: return 'Serif'
    return 'Sans'
def fv(v):
    s = str(v)
    return s if ('.' in s or 'e' in s.lower()) else s + '.0'

def rs(s):
    return s.replace('\\', '\\\\').replace('"', '\\"')
def opt(v):
    return 'None' if v is None else 'Some(%s)' % v
out = []
out.append('''//! style_facets.rs - the 36 styles as data, and the types they are written in.
//!
//! Generated from src/canvas-core/episode-style.ts at engine 0.18.0 (the STYLES table) so no value here
//! was retyped by hand. One row per style; a row is what the five-stage engine in style_engine.rs reads.
//!
//! The 25 DECLARATIVE rows run the generic pipeline (ramp, edge, texture, overlay). The 11 CUSTOM rows
//! carry `custom: true` and name a pass in style_passes.rs that replaces the generic pipeline for them;
//! their facets are still declared and still checked, because the pass reads them.
//!
//! Divergences from the TypeScript, deliberate and documented:
//! - `Family` is the port's four baked faces, not a CSS font stack. The engine sets text in
//!   "DejaVu Sans"/"DejaVu Sans Mono"/"DejaVu Serif"; the port has SansRegular, SansBold, MonoMedium and
//!   SerifBoldItalic. A style asking for Sans 700 gets SansBold, Sans 400/500 gets SansRegular, Mono gets
//!   MonoMedium, Serif gets SerifBoldItalic whatever its weight. Type is therefore not pixel-comparable
//!   and no plate in this crate draws text; the mapping is here so style_type is still usable.
//! - `weight` is kept as the number the sheet declares, for the record.

/// Which baked face a style's type rule asks for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family { Sans, Mono, Serif }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EdgeMode { None, Ink, White, Chalk, Paper }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShadeMode { Flat, Soft, Posterize }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OverlayId { None, IsoGrid, Blueprint, Bauhaus, Panel, Board, SwissGrid, Ruled, Dossier, Bento, Contour, Sunburst }

pub struct Tonal { pub stops: &'static [(f32, &'static str)], pub levels: i32, pub invert: bool }
pub struct EdgeRule { pub mode: EdgeMode, pub w: f32, pub color: &'static str, pub at: f32 }
pub struct ShadeRule { pub mode: ShadeMode, pub light: &'static str, pub shadow: &'static str, pub softness: f32 }
pub struct TypeRule { pub family: Family, pub weight: u16, pub track: f32, pub ink: &'static str, pub plate: Option<&'static str>, pub upper: bool }
pub struct Halftone { pub pitch: f32, pub color: &'static str, pub angle: f32, pub jitter: f32 }
pub struct Misprint { pub dx: f32, pub dy: f32, pub color: &'static str, pub op: f32 }
pub struct Sheen { pub x: f32, pub y: f32, pub r: f32, pub color: &'static str, pub alpha: f32, pub soft_light: bool }
pub struct TextureRule {
    pub grain: f32, pub paper: f32, pub speckle: f32, pub dust: f32, pub vignette: f32,
    pub halftone: Option<Halftone>, pub misprint: Option<Misprint>, pub sheen: Option<Sheen>,
}

pub struct Style {
    pub id: &'static str,
    pub n: u8,
    pub name: &'static str,
    pub slug: &'static str,
    pub use_: &'static str,
    pub palette: &'static [(&'static str, &'static str)],
    pub bg: &'static str,
    pub tonal: Tonal,
    pub edges: EdgeRule,
    pub shade: ShadeRule,
    pub type_: TypeRule,
    pub texture: TextureRule,
    pub overlay: OverlayId,
    pub cost: &'static str,
    /// the TypeScript declares a `pass`: style_engine skips the generic pipeline and calls style_passes
    pub custom: bool,
    /// needs an earlier frame of the same film (videoFeedback only)
    pub stateful: bool,
    pub credit: &'static str,
}

impl Style {
    pub fn colour(&self, key: &str) -> Option<&'static str> {
        self.palette.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
    }
    /// palette.ink, falling back the way the TypeScript's `style.palette.ink ?? fallback` does
    pub fn ink_or(&self, fallback: &'static str) -> &'static str {
        self.colour("ink").unwrap_or(fallback)
    }
}

/// A style with no custom pass, for the tests: the twelve's cheapest.
pub const FLAT_VECTOR: usize = 0;

pub static STYLES: &[Style] = &[
''')
for k, s in d.items():
    pal = ', '.join('("%s", "%s")' % (rs(a), rs(b)) for a, b in s['palette'].items())
    stops = ', '.join('(%s, "%s")' % (fv(v), c) for v, c in s['tonal']['stops'])
    t = s['texture']
    ht = t.get('halftone')
    mp = t.get('misprint')
    sh = t.get('sheen')
    ht_s = 'None' if not ht else 'Some(Halftone { pitch: %s, color: "%s", angle: %s, jitter: %s })' % (fv(ht['pitch']), ht['color'], fv(ht['angle']), fv(ht['jitter']))
    mp_s = 'None' if not mp else 'Some(Misprint { dx: %s, dy: %s, color: "%s", op: %s })' % (fv(mp['dx']), fv(mp['dy']), mp['color'], fv(mp['op']))
    sh_s = 'None'
    if sh:
        mode = sh.get('mode', 'soft-light')
        sh_s = 'Some(Sheen { x: %s, y: %s, r: %s, color: "%s", alpha: %s, soft_light: %s })' % (
            fv(sh['x']), fv(sh['y']), fv(sh['r']), sh['color'], fv(sh['alpha']), 'true' if mode == 'soft-light' else 'false')
    ty = s['type']
    out.append('''    Style {
        id: "%s", n: %d, name: "%s", slug: "%s",
        use_: "%s",
        palette: &[%s],
        bg: "%s",
        tonal: Tonal { stops: &[%s], levels: %d, invert: %s },
        edges: EdgeRule { mode: EdgeMode::%s, w: %s, color: "%s", at: %s },
        shade: ShadeRule { mode: ShadeMode::%s, light: "%s", shadow: "%s", softness: %s },
        type_: TypeRule { family: Family::%s, weight: %d, track: %s, ink: "%s", plate: %s, upper: %s },
        texture: TextureRule { grain: %s, paper: %s, speckle: %s, dust: %s, vignette: %s, halftone: %s, misprint: %s, sheen: %s },
        overlay: OverlayId::%s, cost: "%s",
        custom: %s, stateful: %s,
        credit: "%s",
    },
''' % (
        s['id'], s['n'], rs(s['name']), s['slug'], rs(s['use_'] if 'use_' in s else s['use']), pal, s['bg'], stops,
        s['tonal']['levels'], 'true' if s['tonal']['invert'] else 'false',
        s['edges']['mode'].capitalize() if s['edges']['mode'] != 'none' else 'None',
        fv(s['edges']['w']), s['edges']['color'], fv(s['edges']['at']),
        s['shade']['mode'].capitalize(), s['shade']['light'], s['shade']['shadow'], fv(s['shade']['softness']),
        fam(ty['family']), int(ty['weight']), fv(ty['track']), ty['ink'],
        'Some("%s")' % ty['plate'] if ty.get('plate') else 'None', 'true' if ty.get('upper') else 'false',
        fv(t.get('grain', 0)), fv(t.get('paper', 0)), fv(t.get('speckle', 0)), fv(t.get('dust', 0)), fv(t.get('vignette', 0)),
        ht_s, mp_s, sh_s,
        s['overlay'][:1].upper() + s['overlay'][1:], s['cost'],
        'true' if s.get('pipeline') == 'custom' else 'false', 'true' if s.get('stateful') else 'false',
        rs(s.get('credit', ''))))
out.append('''];

/// A style by id, the way the TypeScript indexes STYLES.
pub fn by_id(id: &str) -> Option<&'static Style> { STYLES.iter().find(|s| s.id == id) }

/// The ids in sheet order, for --list-styles.
pub fn ids() -> Vec<&'static str> { STYLES.iter().map(|s| s.id).collect() }
''')
open('/tmp/w/tree/art-engine-kits-2026-12-24/cute3d-render/src/style_facets.rs','w').write(''.join(out))
print('rows', len(d))
