//! OpenFX attack effects (MIT, selimagirel/openfx, code-drawn presets).
//! Assets: assets2d/effects/openfx/ (sprite sheet + JSON frame map + LICENSE).
//! CLI: openfx-slash <bg.png> <out.png> [frame 0-11] [colour #rrggbb] [anchor_x anchor_y scale]
//! Anchor is the hand point in normalized bg coords; the slash arc is centred
//! on it (hand-anchored), additive-blended, recolored to the neon colour.
use image::{Rgba, RgbaImage};

pub struct Slash { pub sheet: RgbaImage, pub frames: usize, pub fw: u32, pub fh: u32 }

pub fn load(dir: &str) -> Result<Slash, String> {
    let sheet = image::open(format!("{dir}/sword-slash-sheet.png")).map_err(|e| e.to_string())?.to_rgba8();
    let meta: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(format!("{dir}/sword-slash.json")).map_err(|e| e.to_string())?,
    ).map_err(|e| e.to_string())?;
    let fw = meta["frame_width"].as_u64().unwrap_or(512) as u32;
    let fh = meta["frame_height"].as_u64().unwrap_or(512) as u32;
    let frames = meta["frames"].as_array().map(|a| a.len()).unwrap_or(12);
    Ok(Slash { sheet, frames, fw, fh })
}

fn hx(s: &str) -> [f32; 3] {
    let s = s.trim_start_matches('#');
    let v = u32::from_str_radix(s, 16).unwrap_or(0x35c8ff);
    [((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0]
}

/// Composite one slash frame onto bg, centred on the hand anchor (normalized),
/// recolored: luminance of the source drives the neon colour, core clips white.
pub fn composite(bg: &mut RgbaImage, s: &Slash, frame: usize, colour: [f32; 3], ax: f32, ay: f32, scale: f32) {
    let (bw, bh) = (bg.width() as f32, bg.height() as f32);
    let size = bh * 0.55 * scale;
    let (cx, cy) = (ax * bw, ay * bh);
    let fx = (frame % s.frames) as u32 * s.fw;
    for y in 0..bg.height() {
        for x in 0..bg.width() {
            let u = (x as f32 - (cx - size / 2.0)) / size;
            let v = (y as f32 - (cy - size / 2.0)) / size;
            if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) { continue; }
            let sx = fx + (u * s.fw as f32) as u32;
            let sy = (v * s.fh as f32) as u32;
            if sx >= s.sheet.width() || sy >= s.sheet.height() { continue; }
            let p = s.sheet.get_pixel(sx, sy).0;
            let a = p[3] as f32 / 255.0;
            if a < 0.01 { continue; }
            let lum = (p[0] as f32 * 0.3 + p[1] as f32 * 0.59 + p[2] as f32 * 0.11) / 255.0;
            let d = bg.get_pixel_mut(x, y);
            for i in 0..3 {
                let add = (colour[i] * lum + lum * lum * 0.6) * a * 255.0;
                d.0[i] = (d.0[i] as f32 + add).min(255.0) as u8;
            }
            d.0[3] = 255;
        }
    }
}

pub fn run(args: &[String]) -> i32 {
    if args.len() < 2 {
        eprintln!("usage: openfx-slash <bg.png> <out.png> [frame] [#rrggbb] [anchor_x anchor_y scale]");
        return 2;
    }
    let dir = std::env::var("OPENFX_DIR").unwrap_or_else(|_| "assets2d/effects/openfx".into());
    let slash = match load(&dir) { Ok(s) => s, Err(e) => { eprintln!("openfx load: {e}"); return 1; } };
    let mut bg = match image::open(&args[0]) { Ok(i) => i.to_rgba8(), Err(e) => { eprintln!("{e}"); return 1; } };
    let frame: usize = args.get(2).and_then(|v| v.parse().ok()).unwrap_or(6);
    let colour = hx(args.get(3).map(|s| s.as_str()).unwrap_or("#35c8ff"));
    let ax: f32 = args.get(4).and_then(|v| v.parse().ok()).unwrap_or(0.5);
    let ay: f32 = args.get(5).and_then(|v| v.parse().ok()).unwrap_or(0.5);
    let scale: f32 = args.get(6).and_then(|v| v.parse().ok()).unwrap_or(1.0);
    composite(&mut bg, &slash, frame, colour, ax, ay, scale);
    match bg.save(&args[1]) {
        Ok(()) => { println!("openfx-slash frame {frame} -> {}", args[1]); 0 }
        Err(e) => { eprintln!("{e}"); 1 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn composite_brightens_anchor() {
        let mut bg = RgbaImage::from_pixel(200, 200, Rgba([10, 10, 20, 255]));
        let mut sheet = RgbaImage::new(512, 512);
        for y in 200..312 { for x in 200..312 { sheet.put_pixel(x, y, Rgba([255, 255, 255, 255])); } }
        let s = Slash { sheet, frames: 1, fw: 512, fh: 512 };
        composite(&mut bg, &s, 0, [0.2, 0.8, 1.0], 0.5, 0.5, 1.0);
        assert!(bg.get_pixel(100, 100).0[2] > 100);
        assert_eq!(bg.get_pixel(2, 2).0, [10, 10, 20, 255]);
    }
}
