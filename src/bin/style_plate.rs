//! style_plate.rs - the style proof plate: one style-free drawing, run through the style engine.
//!
//! This is a local proof binary, not part of the shipped dispatch: it needs no per-kit match arm, so it
//! cannot collide with a kit agent's work. It exists so the style engine can be proved end to end before
//! the merged tree's generated KITS/STYLES tables exist.
//!
//!   cargo run --release --bin style_plate -- --list
//!   cargo run --release --bin style_plate -- --style flatVector --out /tmp/flat.png
//!   cargo run --release --bin style_plate -- --style flatVector --compare harness/flatVector/engine-reference.png
//!
//! THE BASE DRAWING is deliberately style-free and identical on both sides (harness/flatVector/plate.ts
//! draws it with the engine's own modules): a five-stop gradient panel, three flat shapes, three stroke
//! weights, a hatch block, a radial glow and a dot row. No text, because the engine sets type in DejaVu
//! and the port has four baked faces, so text would measure the font rather than the style.

#[path = "../canvas.rs"] mod canvas;
#[path = "../style_edges.rs"] mod style_edges;
#[path = "../style_engine.rs"] mod style_engine;
#[path = "../style_facets.rs"] mod style_facets;
#[path = "../style_overlays.rs"] mod style_overlays;
#[path = "../style_passes.rs"] mod style_passes;
#[path = "../texpass.rs"] mod texpass;
#[path = "../style_helpers.rs"] mod style_helpers;
// STYLES AS DATA: the loader, so a style can come from a file instead of the generated table.
#[path = "../style_data.rs"] mod style_data;

use canvas::{Canvas, Paint, Path};
use style_engine::{apply, colour, read_frame, write_frame, Frame, PassOpts, PLATE_PROBE, PLATE_T};
use style_facets::STYLES;

const W: usize = 720;
const H: usize = 1280;

#[path = "../style_engineplate.rs"]
mod platebase;
use platebase::rgb_of;

/// The 720x1280 plate at the suite point, kept as the binary always drew it.
fn plate(style: &style_facets::Style) -> Canvas { platebase::plate(style, W, H) }
/// The box a picture's subject occupies, ignoring the ground it sits on. Printed for both images before
/// any diff is read: a scale or offset mistake shows up here in one line instead of as a mystery mean.
fn subject_box(rgb: &[u8], w: usize, h: usize) -> (usize, usize, usize, usize, [u8; 3]) {
    // the ground is the modal colour, counted on a coarse grid so the count is cheap
    let mut counts = std::collections::HashMap::new();
    for y in (0..h).step_by(4) {
        for x in (0..w).step_by(4) {
            let i = (y * w + x) * 3;
            *counts.entry([rgb[i], rgb[i + 1], rgb[i + 2]]).or_insert(0usize) += 1;
        }
    }
    let ground = *counts.iter().max_by_key(|(_, n)| **n).map(|(c, _)| c).unwrap_or(&[0, 0, 0]);
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) * 3;
            let d = (rgb[i] as i32 - ground[0] as i32).abs()
                + (rgb[i + 1] as i32 - ground[1] as i32).abs()
                + (rgb[i + 2] as i32 - ground[2] as i32).abs();
            if d > 24 {
                if x < x0 { x0 = x; }
                if y < y0 { y0 = y; }
                if x > x1 { x1 = x; }
                if y > y1 { y1 = y; }
            }
        }
    }
    (x0, y0, x1, y1, ground)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| -> Option<String> {
        args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
    };
    // A style given as a file (or a folder of them) is loaded before anything is looked up, so every
    // path below - plate, lens, list, dump - sees the same set.
    if let Err(e) = style_data::bootstrap(&args) {
        eprintln!("style file: {e}");
        std::process::exit(2);
    }
    if args.iter().any(|a| a == "--list") {
        println!("{:<18} {:>3}  {:<12} {:<9} {:<7} {}", "style", "n", "kind", "overlay", "source", "ported");
        for s in style_data::all() {
            println!(
                "{:<18} {:>3}  {:<12} {:<9} {:<7} {}",
                s.id, s.n,
                if s.custom { "custom pass" } else { "declarative" },
                format!("{:?}", s.overlay),
                if style_data::is_data_style(s.id) { "data" } else { "table" },
                if s.custom { if style_passes::ported(s.id) { "yes" } else { "NO" } } else { "-" }
            );
        }
        return;
    }
    // --dump-json DIR: write every DATA-DESCRIBABLE row of the generated table out as a style file, and
    // name every row it refused with the reason. This is what the parity kit runs first, so the
    // format's coverage is measured against the table rather than claimed.
    if let Some(dir) = flag("--dump-json") {
        let dir = std::path::PathBuf::from(dir);
        let (mut wrote, mut skipped) = (0usize, 0usize);
        for s in STYLES {
            if s.custom || s.stateful {
                skipped += 1;
                println!("SKIP {:<16} {}", s.id, if s.stateful { "needs the previous frame (a pass)" } else { "carries a custom pass (code)" });
                continue;
            }
            match style_data::dump_to(&dir, s) {
                Ok(p) => { wrote += 1; println!("WROTE {}", p.display()); }
                Err(e) => { eprintln!("could not write {}: {e}", s.id); std::process::exit(1); }
            }
        }
        println!("{} written to {}, {} not data-describable", wrote, dir.display(), skipped);
        return;
    }
    // Which style: --style-file names one, --style names one, and a data style shadows a built-in row.
    let style = if let Some(p) = flag("--style-file") {
        let text = std::fs::read_to_string(&p).unwrap_or_else(|e| { eprintln!("could not read {p}: {e}"); std::process::exit(2); });
        let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|e| { eprintln!("{p}: {e}"); std::process::exit(2); });
        let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
        match style_data::by_id(&id) { Some(s) => s, None => { eprintln!("{p}: no style {id} loaded"); std::process::exit(2); } }
    } else {
        let id = flag("--style").unwrap_or_else(|| "flatVector".into());
        match style_data::by_id(&id) { Some(s) => s, None => { eprintln!("no style {id}"); std::process::exit(2); } }
    };
    let out = flag("--out");
    let cmp = flag("--compare");

    // --lens IN.png --out OUT.png: run a style over a frame that already exists, which is how a film
    // rendered by the shipped binary is given a data-authored look (one command per frame, or a loop).
    if let Some(src) = flag("--lens") {
        let dst = match &out { Some(o) => o.clone(), None => { eprintln!("--lens needs --out"); std::process::exit(2); } };
        let img = match image::open(&src) { Ok(i) => i.to_rgba8(), Err(e) => { eprintln!("could not read {src}: {e}"); std::process::exit(1); } };
        let (w, h) = (img.width() as usize, img.height() as usize);
        let f = Frame { w, h, d: img.into_raw() };
        let mut c = Canvas::new(w, h);
        write_frame(&mut c, &f);
        let o = PassOpts { detail: 1.0, draw_inner: None };
        let s = apply(&mut c, style, 0, &o);
        let rgb = rgb_of(&c);
        match image::save_buffer(&dst, &rgb, w as u32, h as u32, image::ColorType::Rgb8) {
            Ok(()) => println!("LENS {} {w}x{h} {} edge px -> {dst}", style.id, s.edge_px),
            Err(e) => { eprintln!("could not write {dst}: {e}"); std::process::exit(1); }
        }
        return;
    }

    let c = plate(style);
    let rgb = rgb_of(&c);
    if let Some(path) = &out {
        match image::save_buffer(path, &rgb, W as u32, H as u32, image::ColorType::Rgb8) {
            Ok(()) => println!("wrote {path}"),
            Err(e) => { eprintln!("could not write {path}: {e}"); std::process::exit(1); }
        }
    }
    if let Some(path) = &cmp {
        let refimg = match image::open(path) { Ok(i) => i.to_rgb8(), Err(e) => { eprintln!("could not read {path}: {e}"); std::process::exit(1); } };
        let (rw, rh) = (refimg.width() as usize, refimg.height() as usize);
        if rw != W || rh != H {
            eprintln!("size mismatch: reference {rw}x{rh}, plate {W}x{H}");
            std::process::exit(1);
        }
        let r = refimg.as_raw();
        let mut sum = 0f64;
        let mut max = 0u32;
        let mut over2 = 0usize;
        for i in 0..W * H {
            for ch in 0..3 {
                let d = (rgb[i * 3 + ch] as i32 - r[i * 3 + ch] as i32).unsigned_abs();
                sum += d as f64;
                if d > max { max = d; }
                if d > 2 { over2 += 1; }
            }
        }
        let mean = sum / (W * H * 3) as f64;
        let (px0, py0, px1, py1, pg) = subject_box(&rgb, W, H);
        let (rx0, ry0, rx1, ry1, rg) = subject_box(r, W, H);
        println!("reference {}", path);
        println!("plate  subject box  x {}..{}  y {}..{}   ground #{:02x}{:02x}{:02x}", px0, px1, py0, py1, pg[0], pg[1], pg[2]);
        println!("ref    subject box  x {}..{}  y {}..{}   ground #{:02x}{:02x}{:02x}", rx0, rx1, ry0, ry1, rg[0], rg[1], rg[2]);
        let box_off = (px0 as i32 - rx0 as i32).abs() + (py0 as i32 - ry0 as i32).abs()
            + (px1 as i32 - rx1 as i32).abs() + (py1 as i32 - ry1 as i32).abs();
        if box_off > 6 {
            println!("BOX MISMATCH: the two pictures are not the same drawing - fix the plate before reading the diff");
        }
        // ink coverage: the share of the frame that is not the ground. A mean is only as good as how
        // much of the frame the plate actually inks - a nearly empty frame scores beautifully, so the
        // coverage is printed with every number and a plate under its reference's coverage is suspect.
        let ink = |b: &[u8]| -> f64 {
            let (_, _, _, _, ground) = subject_box(b, W, H);
            let mut n = 0usize;
            for i in 0..W * H {
                let d = (b[i * 3] as i32 - ground[0] as i32).abs()
                    + (b[i * 3 + 1] as i32 - ground[1] as i32).abs()
                    + (b[i * 3 + 2] as i32 - ground[2] as i32).abs();
                if d > 24 { n += 1; }
            }
            n as f64 / (W * H) as f64
        };
        let (ink_plate, ink_ref) = (ink(&rgb), ink(r));
        println!("MEAN {:.4} of 255   MAX {}   px over 2 levels {} ({:.3}%)   ink {:.3} vs reference {:.3}",
            mean, max, over2, 100.0 * over2 as f64 / (W * H * 3) as f64, ink_plate, ink_ref);
        if let Some(dir) = std::path::Path::new(path).parent() {
            let line = format!("MEAN {:.4} MAX {} over2 {} ({:.3}%) ink {:.3} (reference {:.3}) vs {}\n", mean, max, over2, 100.0 * over2 as f64 / (W * H * 3) as f64, ink_plate, ink_ref, path);
            let _ = std::fs::write(dir.join("last-compare.txt"), line);
        }
    }
    if out.is_none() && cmp.is_none() { println!("{} rendered, nothing written (pass --out or --compare)", style.id); }
}
