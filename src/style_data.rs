//! style_data.rs - a visual style authored as a data file the binary reads.
//!
//! WHY THIS EXISTS. Every one of the 36 styles in `style_facets.rs` was generated from the TypeScript
//! STYLES table, which needs node, esbuild and tsc to touch. That is the last place in the pipeline
//! where authoring a look requires the old toolchain. This module makes a style a FILE:
//!
//!     { "format": "cute3d-style/1", "id": "gouache", ... "overlay": "none", "cost": "cheap" }
//!
//! loaded at run time by the shipped binary, so a new look needs a text editor and nothing else.
//!
//! WHAT A DATA FILE CAN AND CANNOT SAY. A style's facets are data: palette, ground, tonal ramp and its
//! levels, the edge rule, the shade rule, the type rule, the texture rule (grain, paper, halftone,
//! misprint, sheen), the overlay, the cost and the credit. Twenty-five of the thirty-six rows are
//! exactly that and nothing else; they are expressible here and are proved pixel-identical.
//!
//! Eleven rows carry a `pass`: a function that replaces the generic pipeline with code (per-pixel
//! composites, a previous-frame read for videoFeedback). A pass is a program, not a description, so a
//! data file that declares `"custom": true` is REFUSED with that reason rather than half-honoured.
//!
//! VALIDATION IS STRICT ON PURPOSE. An unknown key is an error, not a shrug: a style is looked at, not
//! run in a test suite, so a typo that silently keeps a default is a look that is subtly not the one
//! asked for. Every refusal names the file, the path inside it and what was expected.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::style_facets::{
    by_id as builtin_by_id, EdgeMode, EdgeRule, Family, Halftone, Misprint, OverlayId, ShadeMode,
    ShadeRule, Sheen, Style, TextureRule, Tonal, TypeRule, STYLES,
};

/// The one format string this loader accepts. Bump it if the shape ever changes incompatibly.
pub const FORMAT: &str = "cute3d-style/1";

// ---------------------------------------------------------------- the runtime registry
//
// A loaded style is handed out as `&'static Style`, the same type the generated table holds, so the
// render path cannot tell a data style from a coded one - there is no second code path to keep in step
// with the first, which is what makes pixel parity a property rather than a coincidence.

fn registry() -> &'static Mutex<Vec<&'static Style>> {
    static R: OnceLock<Mutex<Vec<&'static Style>>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(Vec::new()))
}

/// Register a parsed style for this process and hand it back as a `&'static Style`.
pub fn register(style: Style) -> &'static Style {
    let leaked: &'static Style = Box::leak(Box::new(style));
    registry().lock().unwrap().push(leaked);
    leaked
}

/// Every style loaded from a data file this run, in load order.
pub fn loaded() -> Vec<&'static Style> {
    registry().lock().unwrap().clone()
}

/// Look a style up by id: a loaded data style shadows a built-in of the same id, so a data file can be
/// compared against the row it was written from without renaming anything.
pub fn by_id(id: &str) -> Option<&'static Style> {
    if let Some(s) = loaded().into_iter().find(|s| s.id == id) {
        return Some(s);
    }
    builtin_by_id(id)
}

/// Every style this run can draw: the data styles first, then the built-ins.
pub fn all() -> Vec<&'static Style> {
    let mut v = loaded();
    v.extend(STYLES.iter());
    v
}

/// True when the id came from a data file rather than the generated table.
pub fn is_data_style(id: &str) -> bool {
    loaded().iter().any(|s| s.id == id)
}

// ---------------------------------------------------------------- loading

/// Load one data file and register it. The file name is not the id: the id inside the file is.
pub fn load_file(path: &Path) -> Result<&'static Style, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("{}: cannot read: {e}", path.display()))?;
    let style = parse(&text, &path.display().to_string())?;
    if builtin_by_id(style.id).is_some() {
        eprintln!(
            "[style_data] {}: id \"{}\" shadows the built-in row of the same id for this run",
            path.display(),
            style.id
        );
    }
    eprintln!(
        "[style_data] loaded {} (\"{}\", {}) from {}",
        style.id, style.name, style.slug, path.display()
    );
    Ok(register(style))
}

/// Every `*.json` in a directory, sorted, loaded and registered. A directory is how a styles folder
/// works: drop a file in, the binary sees the style.
pub fn load_dir(dir: &Path) -> Result<Vec<&'static Style>, String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: cannot read directory: {e}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().map(|x| x == "json").unwrap_or(false))
        .collect();
    files.sort();
    let mut out = Vec::new();
    for f in files {
        out.push(load_file(&f)?);
    }
    Ok(out)
}

/// Read the style flags off a command line and a process environment, in that order:
///
///   --style-file <path>     one data file (repeatable)
///   --styles-dir <path>     every *.json in a directory (repeatable)
///   CUTE3D_STYLE_FILE       same as --style-file
///   CUTE3D_STYLES_DIR       same as --styles-dir, colon separated
///
/// Doing it here rather than in each binary keeps the shipped renderer and the proof binary on one
/// contract: a style given to either of them is loaded the same way.
pub fn bootstrap(args: &[String]) -> Result<(), String> {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--style-file" => {
                let p = args.get(i + 1).ok_or("--style-file needs a path")?;
                files.push(PathBuf::from(p));
                i += 2;
            }
            "--styles-dir" => {
                let p = args.get(i + 1).ok_or("--styles-dir needs a path")?;
                dirs.push(PathBuf::from(p));
                i += 2;
            }
            _ => i += 1,
        }
    }
    if let Ok(v) = std::env::var("CUTE3D_STYLE_FILE") {
        for p in v.split(':').filter(|s| !s.is_empty()) {
            files.push(PathBuf::from(p));
        }
    }
    if let Ok(v) = std::env::var("CUTE3D_STYLES_DIR") {
        for p in v.split(':').filter(|s| !s.is_empty()) {
            dirs.push(PathBuf::from(p));
        }
    }
    for f in &files {
        load_file(f)?;
    }
    for d in &dirs {
        load_dir(d)?;
    }
    Ok(())
}

// ---------------------------------------------------------------- parsing

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

struct Ctx<'a> {
    origin: &'a str,
}

impl<'a> Ctx<'a> {
    fn err(&self, at: &str, msg: impl std::fmt::Display) -> String {
        format!("{}: {at}: {msg}", self.origin)
    }
}

fn object<'a>(
    c: &Ctx,
    v: &'a serde_json::Value,
    at: &str,
) -> Result<&'a serde_json::Map<String, serde_json::Value>, String> {
    v.as_object()
        .ok_or_else(|| c.err(at, format!("expected an object, found {}", kind_of(v))))
}

fn kind_of(v: &serde_json::Value) -> &'static str {
    match v {
        serde_json::Value::Null => "null",
        serde_json::Value::Bool(_) => "a boolean",
        serde_json::Value::Number(_) => "a number",
        serde_json::Value::String(_) => "a string",
        serde_json::Value::Array(_) => "an array",
        serde_json::Value::Object(_) => "an object",
    }
}

/// No unknown keys, ever: a style is judged by eye, so a key that is silently ignored is a look that is
/// quietly not the one asked for.
fn only(c: &Ctx, m: &serde_json::Map<String, serde_json::Value>, at: &str, allowed: &[&str]) -> Result<(), String> {
    for k in m.keys() {
        if !allowed.contains(&k.as_str()) {
            return Err(c.err(
                &format!("{at}.{k}"),
                format!("unknown key (this format has: {})", allowed.join(", ")),
            ));
        }
    }
    Ok(())
}

fn str_at(c: &Ctx, m: &serde_json::Map<String, serde_json::Value>, at: &str, key: &str) -> Result<String, String> {
    match m.get(key) {
        Some(serde_json::Value::String(s)) => Ok(s.clone()),
        Some(v) => Err(c.err(&format!("{at}.{key}"), format!("expected a string, found {}", kind_of(v)))),
        None => Err(c.err(&format!("{at}.{key}"), "required")),
    }
}

fn opt_str(c: &Ctx, m: &serde_json::Map<String, serde_json::Value>, at: &str, key: &str) -> Result<Option<String>, String> {
    match m.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(s)) => Ok(Some(s.clone())),
        Some(v) => Err(c.err(&format!("{at}.{key}"), format!("expected a string or null, found {}", kind_of(v)))),
    }
}

fn num_at(c: &Ctx, m: &serde_json::Map<String, serde_json::Value>, at: &str, key: &str, default: Option<f32>) -> Result<f32, String> {
    match m.get(key) {
        Some(serde_json::Value::Number(n)) => n
            .as_f64()
            .map(|f| f as f32)
            .ok_or_else(|| c.err(&format!("{at}.{key}"), "not a number")),
        Some(serde_json::Value::Null) | None => default.ok_or_else(|| c.err(&format!("{at}.{key}"), "required")),
        Some(v) => Err(c.err(&format!("{at}.{key}"), format!("expected a number, found {}", kind_of(v)))),
    }
}

fn bool_at(c: &Ctx, m: &serde_json::Map<String, serde_json::Value>, at: &str, key: &str, default: Option<bool>) -> Result<bool, String> {
    match m.get(key) {
        Some(serde_json::Value::Bool(b)) => Ok(*b),
        Some(serde_json::Value::Null) | None => default.ok_or_else(|| c.err(&format!("{at}.{key}"), "required")),
        Some(v) => Err(c.err(&format!("{at}.{key}"), format!("expected true or false, found {}", kind_of(v)))),
    }
}

/// A colour as the engine writes them: #rrggbb, #rrggbbaa, rgb(r,g,b) or rgba(r,g,b,a).
fn colour_at(c: &Ctx, m: &serde_json::Map<String, serde_json::Value>, at: &str, key: &str) -> Result<String, String> {
    let s = str_at(c, m, at, key)?;
    check_colour(c, &format!("{at}.{key}"), &s)?;
    Ok(s)
}

fn check_colour(c: &Ctx, at: &str, s: &str) -> Result<(), String> {
    let t = s.trim();
    let ok = if let Some(h) = t.strip_prefix('#') {
        (h.len() == 6 || h.len() == 8) && h.chars().all(|ch| ch.is_ascii_hexdigit())
    } else if let Some(inner) = t.strip_prefix("rgba(").and_then(|r| r.strip_suffix(')')) {
        inner.split(',').count() == 4 && inner.split(',').all(|p| p.trim().parse::<f32>().is_ok())
    } else if let Some(inner) = t.strip_prefix("rgb(").and_then(|r| r.strip_suffix(')')) {
        inner.split(',').count() == 3 && inner.split(',').all(|p| p.trim().parse::<f32>().is_ok())
    } else {
        false
    };
    if ok { Ok(()) } else { Err(c.err(at, format!("\"{s}\" is not a colour (#rrggbb, #rrggbbaa, rgb(...) or rgba(...))"))) }
}

fn overlay_at(c: &Ctx, s: &str) -> Result<OverlayId, String> {
    Ok(match s {
        "none" => OverlayId::None,
        "isoGrid" => OverlayId::IsoGrid,
        "blueprint" => OverlayId::Blueprint,
        "bauhaus" => OverlayId::Bauhaus,
        "panel" => OverlayId::Panel,
        "board" => OverlayId::Board,
        "swissGrid" => OverlayId::SwissGrid,
        "ruled" => OverlayId::Ruled,
        "dossier" => OverlayId::Dossier,
        "bento" => OverlayId::Bento,
        "contour" => OverlayId::Contour,
        "sunburst" => OverlayId::Sunburst,
        other => {
            return Err(c.err(
                "overlay",
                format!("unknown overlay \"{other}\" (none, isoGrid, blueprint, bauhaus, panel, board, swissGrid, ruled, dossier, bento, contour, sunburst)"),
            ))
        }
    })
}

/// The JSON name of an overlay, for `dump`.
pub fn overlay_name(o: OverlayId) -> &'static str {
    match o {
        OverlayId::None => "none",
        OverlayId::IsoGrid => "isoGrid",
        OverlayId::Blueprint => "blueprint",
        OverlayId::Bauhaus => "bauhaus",
        OverlayId::Panel => "panel",
        OverlayId::Board => "board",
        OverlayId::SwissGrid => "swissGrid",
        OverlayId::Ruled => "ruled",
        OverlayId::Dossier => "dossier",
        OverlayId::Bento => "bento",
        OverlayId::Contour => "contour",
        OverlayId::Sunburst => "sunburst",
    }
}

pub fn edge_name(m: EdgeMode) -> &'static str {
    match m {
        EdgeMode::None => "none",
        EdgeMode::Ink => "ink",
        EdgeMode::White => "white",
        EdgeMode::Chalk => "chalk",
        EdgeMode::Paper => "paper",
    }
}

pub fn shade_name(m: ShadeMode) -> &'static str {
    match m {
        ShadeMode::Flat => "flat",
        ShadeMode::Soft => "soft",
        ShadeMode::Posterize => "posterize",
    }
}

pub fn family_name(f: Family) -> &'static str {
    match f {
        Family::Sans => "sans",
        Family::Mono => "mono",
        Family::Serif => "serif",
    }
}

/// Parse one style file. Pure: nothing is registered here, so a caller can parse a file, look at it and
/// throw it away (which is what the parity kit does for the refused rows).
pub fn parse(text: &str, origin: &str) -> Result<Style, String> {
    let c = Ctx { origin };
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| c.err("(file)", e))?;
    let m = object(&c, &v, "(root)")?;
    only(
        &c,
        m,
        "(root)",
        &[
            "format", "id", "n", "name", "slug", "use", "credit", "bg", "palette", "tonal", "edges",
            "shade", "type", "texture", "overlay", "cost", "custom", "stateful",
        ],
    )?;

    let format = str_at(&c, m, "(root)", "format")?;
    if format != FORMAT {
        return Err(c.err(
            "format",
            format!("\"{format}\" is not a format this build reads (it reads \"{FORMAT}\")"),
        ));
    }

    // A pass is code. Refusing it here is the honest half of the scope: a style that needs one is not
    // expressible as data, and pretending otherwise would ship a look that renders differently.
    if bool_at(&c, m, "(root)", "custom", Some(false))? {
        return Err(c.err(
            "custom",
            "this style declares a custom pass; a pass is code (src/style_passes.rs), not data - \
             a data file cannot express it, so this style is not data-describable",
        ));
    }
    let stateful = bool_at(&c, m, "(root)", "stateful", Some(false))?;
    if stateful {
        return Err(c.err(
            "stateful",
            "this style needs an earlier frame of the same film (a previous-frame pass); that is code, \
             not data - not data-describable",
        ));
    }

    let id = str_at(&c, m, "(root)", "id")?;
    if id.trim().is_empty() || id.chars().any(|ch| !(ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')) {
        return Err(c.err("id", format!("\"{id}\" must be letters, digits, - or _")));
    }
    let n = num_at(&c, m, "(root)", "n", Some(0.0))?;
    if n < 0.0 || n > 255.0 || n.fract() != 0.0 {
        return Err(c.err("n", format!("{n} must be a whole number 0..255")));
    }

    // palette: an ordered list of [key, colour] pairs, because the order is part of the style (the
    // overlays and passes read the palette in its declared order).
    let pv = m.get("palette").ok_or_else(|| c.err("palette", "required"))?;
    let pa = pv.as_array().ok_or_else(|| c.err("palette", format!("expected an array, found {}", kind_of(pv))))?;
    let mut palette: Vec<(&'static str, &'static str)> = Vec::new();
    for (i, item) in pa.iter().enumerate() {
        let at = format!("palette[{i}]");
        let pair = item.as_array().ok_or_else(|| c.err(&at, format!("expected [key, colour], found {}", kind_of(item))))?;
        if pair.len() != 2 {
            return Err(c.err(&at, format!("expected [key, colour], found {} entries", pair.len())));
        }
        let k = pair[0].as_str().ok_or_else(|| c.err(&format!("{at}[0]"), "expected the palette key as a string"))?;
        let cv = pair[1].as_str().ok_or_else(|| c.err(&format!("{at}[1]"), "expected a colour string"))?;
        check_colour(&c, &format!("{at}[1]"), cv)?;
        if palette.iter().any(|(kk, _)| *kk == k) {
            return Err(c.err(&at, format!("palette key \"{k}\" appears twice")));
        }
        palette.push((leak(k.to_string()), leak(cv.to_string())));
    }
    if palette.is_empty() {
        return Err(c.err("palette", "at least one colour"));
    }

    // tonal
    let tv = m.get("tonal").ok_or_else(|| c.err("tonal", "required"))?;
    let tm = object(&c, tv, "tonal")?;
    only(&c, tm, "tonal", &["stops", "levels", "invert"])?;
    let sv = tm.get("stops").ok_or_else(|| c.err("tonal.stops", "required"))?;
    let sa = sv.as_array().ok_or_else(|| c.err("tonal.stops", format!("expected an array, found {}", kind_of(sv))))?;
    if sa.len() < 2 {
        return Err(c.err("tonal.stops", "at least two stops"));
    }
    let mut stops: Vec<(f32, &'static str)> = Vec::new();
    for (i, item) in sa.iter().enumerate() {
        let at = format!("tonal.stops[{i}]");
        let pair = item.as_array().ok_or_else(|| c.err(&at, format!("expected [position, colour], found {}", kind_of(item))))?;
        if pair.len() != 2 {
            return Err(c.err(&at, format!("expected [position, colour], found {} entries", pair.len())));
        }
        let p = pair[0].as_f64().ok_or_else(|| c.err(&format!("{at}[0]"), "expected a number 0..1"))? as f32;
        if !(0.0..=1.0).contains(&p) {
            return Err(c.err(&format!("{at}[0]"), format!("{p} is outside 0..1")));
        }
        let cv = pair[1].as_str().ok_or_else(|| c.err(&format!("{at}[1]"), "expected a colour string"))?;
        check_colour(&c, &format!("{at}[1]"), cv)?;
        stops.push((p, leak(cv.to_string())));
    }
    for w in stops.windows(2) {
        if w[1].0 < w[0].0 {
            return Err(c.err("tonal.stops", "positions must not go backwards"));
        }
    }
    let levels = num_at(&c, tm, "tonal", "levels", Some(0.0))?;
    if levels < 0.0 || levels > 64.0 || levels.fract() != 0.0 {
        return Err(c.err("tonal.levels", format!("{levels} must be a whole number 0..64 (0 = no quantising)")));
    }
    let invert = bool_at(&c, tm, "tonal", "invert", Some(false))?;
    let tonal = Tonal { stops: Box::leak(stops.into_boxed_slice()), levels: levels as i32, invert };

    // edges
    let ev = m.get("edges").ok_or_else(|| c.err("edges", "required"))?;
    let em = object(&c, ev, "edges")?;
    only(&c, em, "edges", &["mode", "width", "color", "at"])?;
    let mode = match str_at(&c, em, "edges", "mode")?.as_str() {
        "none" => EdgeMode::None,
        "ink" => EdgeMode::Ink,
        "white" => EdgeMode::White,
        "chalk" => EdgeMode::Chalk,
        "paper" => EdgeMode::Paper,
        other => return Err(c.err("edges.mode", format!("unknown edge mode \"{other}\" (none, ink, white, chalk, paper)"))),
    };
    let edges = EdgeRule {
        mode,
        w: num_at(&c, em, "edges", "width", Some(0.0))?,
        color: leak(colour_at(&c, em, "edges", "color")?),
        at: num_at(&c, em, "edges", "at", Some(0.5))?,
    };

    // shade
    let shv = m.get("shade").ok_or_else(|| c.err("shade", "required"))?;
    let shm = object(&c, shv, "shade")?;
    only(&c, shm, "shade", &["mode", "light", "shadow", "softness"])?;
    let smode = match str_at(&c, shm, "shade", "mode")?.as_str() {
        "flat" => ShadeMode::Flat,
        "soft" => ShadeMode::Soft,
        "posterize" => ShadeMode::Posterize,
        other => return Err(c.err("shade.mode", format!("unknown shade mode \"{other}\" (flat, soft, posterize)"))),
    };
    let shade = ShadeRule {
        mode: smode,
        light: leak(colour_at(&c, shm, "shade", "light")?),
        shadow: leak(colour_at(&c, shm, "shade", "shadow")?),
        softness: num_at(&c, shm, "shade", "softness", Some(0.0))?,
    };

    // type
    let tyv = m.get("type").ok_or_else(|| c.err("type", "required"))?;
    let tym = object(&c, tyv, "type")?;
    only(&c, tym, "type", &["family", "weight", "track", "ink", "plate", "upper"])?;
    let family = match str_at(&c, tym, "type", "family")?.as_str() {
        "sans" => Family::Sans,
        "mono" => Family::Mono,
        "serif" => Family::Serif,
        other => return Err(c.err("type.family", format!("unknown family \"{other}\" (sans, mono, serif)"))),
    };
    let weight = num_at(&c, tym, "type", "weight", Some(400.0))?;
    if !(1.0..=1000.0).contains(&weight) || weight.fract() != 0.0 {
        return Err(c.err("type.weight", format!("{weight} must be a whole number 1..1000")));
    }
    let plate = match opt_str(&c, tym, "type", "plate")? {
        Some(p) => {
            check_colour(&c, "type.plate", &p)?;
            Some(leak(p))
        }
        None => None,
    };
    let type_ = TypeRule {
        family,
        weight: weight as u16,
        track: num_at(&c, tym, "type", "track", Some(0.0))?,
        ink: leak(colour_at(&c, tym, "type", "ink")?),
        plate,
        upper: bool_at(&c, tym, "type", "upper", Some(false))?,
    };

    // texture
    let txv = m.get("texture").ok_or_else(|| c.err("texture", "required"))?;
    let txm = object(&c, txv, "texture")?;
    only(&c, txm, "texture", &["grain", "paper", "speckle", "dust", "vignette", "halftone", "misprint", "sheen"])?;
    let halftone = match txm.get("halftone") {
        None | Some(serde_json::Value::Null) => None,
        Some(hv) => {
            let hm = object(&c, hv, "texture.halftone")?;
            only(&c, hm, "texture.halftone", &["pitch", "color", "angle", "jitter"])?;
            Some(Halftone {
                pitch: num_at(&c, hm, "texture.halftone", "pitch", Some(0.0))?,
                color: leak(colour_at(&c, hm, "texture.halftone", "color")?),
                angle: num_at(&c, hm, "texture.halftone", "angle", Some(0.0))?,
                jitter: num_at(&c, hm, "texture.halftone", "jitter", Some(0.0))?,
            })
        }
    };
    let misprint = match txm.get("misprint") {
        None | Some(serde_json::Value::Null) => None,
        Some(mv) => {
            let mm = object(&c, mv, "texture.misprint")?;
            only(&c, mm, "texture.misprint", &["dx", "dy", "color", "opacity"])?;
            Some(Misprint {
                dx: num_at(&c, mm, "texture.misprint", "dx", Some(0.0))?,
                dy: num_at(&c, mm, "texture.misprint", "dy", Some(0.0))?,
                color: leak(colour_at(&c, mm, "texture.misprint", "color")?),
                op: num_at(&c, mm, "texture.misprint", "opacity", Some(0.0))?,
            })
        }
    };
    let sheen = match txm.get("sheen") {
        None | Some(serde_json::Value::Null) => None,
        Some(sv) => {
            let sm = object(&c, sv, "texture.sheen")?;
            only(&c, sm, "texture.sheen", &["x", "y", "radius", "color", "alpha", "softLight"])?;
            Some(Sheen {
                x: num_at(&c, sm, "texture.sheen", "x", Some(0.0))?,
                y: num_at(&c, sm, "texture.sheen", "y", Some(0.0))?,
                r: num_at(&c, sm, "texture.sheen", "radius", Some(0.0))?,
                color: leak(colour_at(&c, sm, "texture.sheen", "color")?),
                alpha: num_at(&c, sm, "texture.sheen", "alpha", Some(0.0))?,
                soft_light: bool_at(&c, sm, "texture.sheen", "softLight", Some(false))?,
            })
        }
    };
    let texture = TextureRule {
        grain: num_at(&c, txm, "texture", "grain", Some(0.0))?,
        paper: num_at(&c, txm, "texture", "paper", Some(0.0))?,
        speckle: num_at(&c, txm, "texture", "speckle", Some(0.0))?,
        dust: num_at(&c, txm, "texture", "dust", Some(0.0))?,
        vignette: num_at(&c, txm, "texture", "vignette", Some(0.0))?,
        halftone,
        misprint,
        sheen,
    };

    let overlay = overlay_at(&c, &str_at(&c, m, "(root)", "overlay")?)?;
    let style = Style {
        id: leak(id),
        n: n as u8,
        name: leak(str_at(&c, m, "(root)", "name")?),
        slug: leak(str_at(&c, m, "(root)", "slug")?),
        use_: leak(str_at(&c, m, "(root)", "use")?),
        palette: Box::leak(palette.into_boxed_slice()),
        bg: leak(colour_at(&c, m, "(root)", "bg")?),
        tonal,
        edges,
        shade,
        type_,
        texture,
        overlay,
        cost: leak(str_at(&c, m, "(root)", "cost")?),
        custom: false,
        stateful: false,
        credit: leak(opt_str(&c, m, "(root)", "credit")?.unwrap_or_default()),
    };
    Ok(style)
}

// ---------------------------------------------------------------- writing one back out
//
// `dump` is what makes the format provable: every built-in declarative row is written out as a data
// file and read back, so the format's coverage is measured against the table it must express rather
// than argued for.

pub fn dump(style: &Style) -> String {
    use serde_json::json;
    let palette: Vec<serde_json::Value> = style.palette.iter().map(|(k, v)| json!([k, v])).collect();
    let stops: Vec<serde_json::Value> = style.tonal.stops.iter().map(|(p, c)| json!([p, c])).collect();
    let v = json!({
        "format": FORMAT,
        "id": style.id,
        "n": style.n,
        "name": style.name,
        "slug": style.slug,
        "use": style.use_,
        "credit": style.credit,
        "bg": style.bg,
        "palette": palette,
        "tonal": { "stops": stops, "levels": style.tonal.levels, "invert": style.tonal.invert },
        "edges": { "mode": edge_name(style.edges.mode), "width": style.edges.w, "color": style.edges.color, "at": style.edges.at },
        "shade": { "mode": shade_name(style.shade.mode), "light": style.shade.light, "shadow": style.shade.shadow, "softness": style.shade.softness },
        "type": { "family": family_name(style.type_.family), "weight": style.type_.weight, "track": style.type_.track, "ink": style.type_.ink, "plate": style.type_.plate, "upper": style.type_.upper },
        "texture": {
            "grain": style.texture.grain, "paper": style.texture.paper, "speckle": style.texture.speckle,
            "dust": style.texture.dust, "vignette": style.texture.vignette,
            "halftone": style.texture.halftone.as_ref().map(|h| json!({"pitch": h.pitch, "color": h.color, "angle": h.angle, "jitter": h.jitter})),
            "misprint": style.texture.misprint.as_ref().map(|m| json!({"dx": m.dx, "dy": m.dy, "color": m.color, "opacity": m.op})),
            "sheen": style.texture.sheen.as_ref().map(|s| json!({"x": s.x, "y": s.y, "radius": s.r, "color": s.color, "alpha": s.alpha, "softLight": s.soft_light})),
        },
        "overlay": overlay_name(style.overlay),
        "cost": style.cost,
    });
    serde_json::to_string_pretty(&v).unwrap_or_default() + "\n"
}

/// Write one style out as a data file at `dir/<id>.style.json`. Returns the path written.
pub fn dump_to(dir: &Path, style: &Style) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let p = dir.join(format!("{}.style.json", style.id));
    std::fs::write(&p, dump(style)).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(p)
}
