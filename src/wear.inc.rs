// ------------------------------------------------------------------ clothes: `<model>+hoodie:blue+pants:black`
// The garment is painted onto the model's own picture, region by region from its joints,
// so it has the body's shape, the drawing's shading and neon lines, and moves with it.

const GARMENTS: [&str; 8] = ["coat", "hoodie", "jacket", "suit", "armor", "dress", "robe", "pants"];

#[derive(Clone, Copy)]
struct Wear { kind: &'static str, col: [f32; 3] }

fn wear_colour(s: &str) -> Option<[f32; 3]> {
    if let Some(x) = s.strip_prefix('#') {
        if x.len() != 6 { return None; }
        let v = u32::from_str_radix(x, 16).ok()?;
        return Some([(v >> 16) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0]);
    }
    Some(match s { "blue" => [0.13, 0.34, 0.85], "red" => [0.75, 0.08, 0.14], "gold" => [0.85, 0.6, 0.08], "green" => [0.08, 0.6, 0.3], "purple" => [0.45, 0.16, 0.75], "teal" => [0.05, 0.55, 0.62], "pink" => [0.85, 0.22, 0.52], "white" => [0.82, 0.86, 0.95], "black" => [0.09, 0.09, 0.14], _ => return None })
}

fn parse_wear(list: &[&str]) -> Result<Vec<Wear>, String> {
    let mut out = Vec::new();
    for item in list {
        let (k, c) = item.split_once(':').unwrap_or((item, "blue"));
        let kind = GARMENTS.iter().find(|g| **g == k).ok_or(format!("garment {k:?} is not one of {GARMENTS:?}"))?;
        out.push(Wear { kind, col: wear_colour(c).ok_or(format!("colour {c:?}: blue red gold green purple teal pink white black or #rrggbb"))? });
    }
    if let Some(c) = out.iter().find(|w| w.kind == "coat").map(|w| w.col) {
        if !out.iter().any(|w| w.kind == "pants") { out.push(Wear { kind: "pants", col: c }); }
    }
    // trousers go on first so a coat hangs over them
    out.sort_by_key(|w| w.kind != "pants");
    Ok(out)
}

#[derive(Clone, Copy, PartialEq)]
enum Zone { None, Torso, Upper, Fore, Thigh, Shin, Foot }

/// Put the clothes on one picture. `part` is the part's name when the model is made of parts.
fn dress(img: &mut Spr, v: &serde_json::Value, w: f32, h: f32, body: &str, part: Option<&str>, wear: &[Wear]) {
    let piv = |n: &str| -> Option<(f32, f32)> {
        v["parts"].as_array()?.iter().find(|p| p["name"] == n).map(|p| (p["pivot"][0].as_f64().unwrap_or(0.5) as f32 * w, p["pivot"][1].as_f64().unwrap_or(0.5) as f32 * h))
    };
    let neck = piv("head").unwrap_or((w / 2.0, h * 0.18));
    let hips = piv("hips").unwrap_or((w / 2.0, h * 0.52));
    let shoulders = match (piv("upper_arm_left"), piv("upper_arm_right")) { (Some(a), Some(b)) => (b.0 - a.0).abs().max(w * 0.2), _ => w * 0.4 };
    let knee = match (piv("shin_left"), piv("shin_right")) { (Some(a), Some(b)) => (a.1 + b.1) / 2.0, _ => h * 0.73 }.max(hips.1 + h * 0.1);
    let ankle = match (piv("foot_left"), piv("foot_right")) { (Some(a), Some(b)) => (a.1 + b.1) / 2.0, _ => h * 0.93 }.max(knee + h * 0.1);

    // (zone, from, to, thickness), for a picture of the whole body
    let mut bones: Vec<(Zone, (f32, f32), (f32, f32), f32)> = vec![(Zone::Torso, neck, (hips.0, hips.1), (shoulders * 0.45).max(h * 0.05))];
    let mut hands = Vec::new();
    for side in ["left", "right"] {
        if let (Some(s), Some(e), Some(wr)) = (piv(&format!("upper_arm_{side}")), piv(&format!("forearm_{side}")), piv(&format!("hand_{side}"))) {
            bones.push((Zone::Upper, s, e, h * 0.026));
            bones.push((Zone::Fore, e, wr, h * 0.024));
            hands.push((e, wr));
        }
        if let (Some(hp), Some(k), Some(a)) = (piv(&format!("thigh_{side}")), piv(&format!("shin_{side}")), piv(&format!("foot_{side}"))) {
            bones.push((Zone::Thigh, hp, k, h * 0.036));
            bones.push((Zone::Shin, k, a, h * 0.032));
        }
    }
    let fixed = part.map(|n| if n == "torso" || n == "hips" || n == "cloth" { Zone::Torso }
        else if n.starts_with("upper_arm") { Zone::Upper } else if n.starts_with("forearm") { Zone::Fore }
        else if n.starts_with("thigh") { Zone::Thigh } else if n.starts_with("shin") { Zone::Shin } else { Zone::None });
    if fixed == Some(Zone::None) { return; }

    let (iw, ih) = (img.w, img.h);
    let (ox, oy) = (img.off.0 as f32, img.off.1 as f32);
    let zone: Vec<Zone> = (0..iw * ih).map(|i| {
        if img.px[i][3] <= 20 { return Zone::None; }
        let p = (ox + (i % iw) as f32, oy + (i / iw) as f32);
        // the head, the hands and the feet stay bare
        if p.1 < neck.1 + h * 0.004 { return Zone::None; }
        if p.1 > ankle + h * 0.004 { return if wear.iter().any(|w| w.kind == "coat") { Zone::Foot } else { Zone::None }; }
        if hands.iter().any(|&(e, wr)| (p.0 - wr.0).powi(2) + (p.1 - wr.1).powi(2) < (h * 0.04).powi(2) && (p.0 - wr.0) * (wr.0 - e.0) + (p.1 - wr.1) * (wr.1 - e.1) > -h * h * 0.0015) { return Zone::None; }
        if let Some(z) = fixed { return z; }
        bones.iter().map(|b| (b.0, seg_dist(p, b.1, b.2) / b.3)).min_by(|a, b| a.1.total_cmp(&b.1)).map(|b| b.0).unwrap_or(Zone::Torso)
    }).collect();

    // brightness of the drawing, to keep its light and shade under the new colour
    let lum = |p: [u8; 4]| (0.3 * p[0] as f32 + 0.59 * p[1] as f32 + 0.11 * p[2] as f32) / (p[3].max(1) as f32);
    let (mut sum, mut n) = (0.0f32, 0.0f32);
    for (i, z) in zone.iter().enumerate() { if *z != Zone::None { sum += lum(img.px[i]); n += 1.0; } }
    let mean = (sum / n.max(1.0)).max(0.05);

    for wr in wear {
        let k = wr.kind;
        let hem = match k { "coat" => hips.1 + h * 0.04, "hoodie" => hips.1 + h * 0.03, "jacket" => hips.1 + h * 0.055, "suit" => hips.1 + h * 0.07, "armor" => hips.1,
            "dress" => knee, "robe" => ankle - h * 0.04, _ => ankle - h * 0.008 };
        let long = matches!(k, "dress" | "robe") && !matches!(body, "seated" | "crawl" | "support" | "twins") && part.is_none();
        let waist = hips.1 - h * 0.045;
        let mut on: Vec<bool> = (0..iw * ih).map(|i| {
            let y = oy + (i / iw) as f32;
            match (k, zone[i]) {
                (_, Zone::None) => false,
                (_, Zone::Foot) => k == "pants",
                ("pants", Zone::Thigh | Zone::Shin) => y <= hem,
                ("pants", Zone::Torso) => y >= waist,
                ("pants", _) => false,
                (_, Zone::Torso | Zone::Thigh | Zone::Shin) => y <= hem,
                ("armor" | "dress", Zone::Fore) => false,
                _ => true,
            }
        }).collect();

        // a skirt: widen below the hips and close the gap between the legs
        let mut added = vec![false; iw * ih];
        if long {
            let row = (hips.1 - oy).clamp(0.0, ih as f32 - 1.0) as usize;
            let half = (0..iw).filter(|&x| matches!(zone[row * iw + x], Zone::Torso | Zone::Thigh)).map(|x| (ox + x as f32 - hips.0).abs()).fold(shoulders * 0.3, f32::max).min(shoulders * 0.62);
            let flare = if k == "dress" { 0.55 } else { 0.35 };
            for y in row..ih {
                let gy = oy + y as f32;
                if gy > hem { break; }
                let u = (gy - hips.1).max(0.0) / (hem - hips.1).max(1.0);
                let r = half * (1.0 + flare * u);
                for x in 0..iw {
                    let i = y * iw + x;
                    if (ox + x as f32 - hips.0).abs() > r || matches!(zone[i], Zone::Upper | Zone::Fore) || on[i] { continue; }
                    on[i] = true;
                    added[i] = img.px[i][3] <= 200;
                }
            }
        }

        let line = (h * 0.0035).max(1.5) as i32;
        let edge = |x: usize, y: usize| [(line, 0), (-line, 0), (0, line), (0, -line)].iter().any(|&(dx, dy)| {
            let (a, b) = (x as i32 + dx, y as i32 + dy);
            a < 0 || b < 0 || a >= iw as i32 || b >= ih as i32 || !on[b as usize * iw + a as usize]
        });
        let bright = wr.col.map(|c| (c * 1.15 + 0.22).min(1.0));
        let mid = wr.col.map(|c| c * 0.55 + 0.015);
        let dark = wr.col.map(|c| c * 0.1 + 0.012);
        let lw = h * 0.0045;
        // how far each pixel is from the left and right edge of the cloth
        let (mut from_l, mut from_r) = (vec![0u16; iw * ih], vec![0u16; iw * ih]);
        for y in 0..ih {
            let (mut a, mut b) = (0u16, 0u16);
            for x in 0..iw {
                a = if on[y * iw + x] { a.saturating_add(1) } else { 0 }; from_l[y * iw + x] = a;
                let x2 = iw - 1 - x;
                b = if on[y * iw + x2] { b.saturating_add(1) } else { 0 }; from_r[y * iw + x2] = b;
            }
        }
        // a zigzag between 0 and 1, so the light planes end in points
        let zig = |v: f32| (v.rem_euclid(1.0) * 2.0 - 1.0).abs();
        let out: Vec<Option<[u8; 4]>> = (0..iw * ih).map(|i| {
            if !on[i] { return None; }
            let (x, y) = (i % iw, i / iw);
            let (gx, gy) = (ox + x as f32, oy + y as f32);
            let (dx, down) = (gx - hips.0, gy - neck.1);
            let torso = added[i] || matches!(zone[i], Zone::Torso | Zone::Thigh | Zone::Shin);
            let drawn = if added[i] { 0.9 } else { (lum(img.px[i]) / mean).clamp(0.6, 2.2) };
            let (l, r) = (from_l[i] as f32, from_r[i] as f32);
            let mut c = dark.map(|v| v * (0.8 + 0.25 * drawn.min(1.3)));
            // planes of light beside the rim, and the drawing's own lines
            let slant = gy / (h * 0.16) + gx / (h * 0.3);
            if r < h * (0.012 + 0.04 * zig(slant)) || (torso && zig(slant * 0.7 + 0.3) > 0.94 && dx < 0.0) { c = mid; }
            if drawn > 1.75 { c = mid; }
            if r < h * (0.006 + 0.008 * zig(slant * 1.7)) || l < h * 0.0028 { c = bright; }
            // collar, zip, belt and the rest
            if torso {
                let chest = down / (hips.1 - neck.1).max(1.0);
                let v_half = shoulders * 0.2 * (1.0 - chest / 0.38);
                match k {
                    "coat" | "jacket" | "suit" | "robe" if chest < 0.38 && dx.abs() < v_half => c = dark,
                    "coat" | "jacket" | "suit" | "robe" if chest < 0.38 && dx.abs() < v_half + lw * 1.6 => c = mid,
                    _ => {}
                }
                if k == "jacket" && chest >= 0.38 && dx.abs() < lw * 0.6 { c = bright; }
                if k == "coat" && (gy - waist).abs() < h * 0.011 { c = if dx.abs() < h * 0.012 { bright } else { mid }; }
                if k == "suit" && dx.abs() < lw * 1.3 && [0.5, 0.67, 0.84].iter().any(|s| (chest - s).abs() < 0.025) { c = bright; }
                if k == "hoodie" { if (chest - 0.82).abs() < 0.14 && dx.abs() < shoulders * 0.24 { c = if (chest - 0.82).abs() > 0.115 || dx.abs() > shoulders * 0.24 - lw { bright } else { dark }; }
                    if chest < 0.3 && (dx.abs() - shoulders * 0.07).abs() < lw * 0.5 { c = bright; } }
                if matches!(k, "robe" | "dress") && (gy - waist).abs() < h * 0.013 { c = if dx.abs() < h * 0.012 { bright } else { dark }; }
                if k == "armor" && [0.3, 0.56, 0.82].iter().any(|s| (chest - s).abs() * (hips.1 - neck.1) < lw) { c = bright; }
                if k == "pants" && gy < waist + h * 0.018 { c = dark; }
            }
            if edge(x, y) { c = if r < l { bright } else { mid }; }
            let a = if added[i] { 1.0 } else { img.px[i][3] as f32 / 255.0 };
            // pictures are stored premultiplied
            Some([(c[0] * a * 255.0) as u8, (c[1] * a * 255.0) as u8, (c[2] * a * 255.0) as u8, (a * 255.0) as u8])
        }).collect();
        for (i, p) in out.into_iter().enumerate() { if let Some(p) = p { img.px[i] = p; } }
        if k == "coat" {
            // the neon on the bare head and hands takes the coat's colour
            for (i, z) in zone.iter().enumerate() {
                let px = img.px[i];
                if *z != Zone::None || on[i] || px[3] <= 20 || lum(px) < mean * 1.5 { continue; }
                let power = (px[0].max(px[1]).max(px[2])) as f32;
                for n in 0..3 { img.px[i][n] = (bright[n] * power).min(px[3] as f32) as u8; }
            }
            // the tall pointed collar
            if body != "twins" && part.is_none() {
                for side in [-1.0f32, 1.0] {
                    let tri = [(neck.0 + side * h * 0.008, neck.1 + h * 0.035), (neck.0 + side * h * 0.050, neck.1 - h * 0.028), (neck.0 + side * h * 0.052, neck.1 + h * 0.022)];
                    let cross = |a: (f32, f32), b: (f32, f32), q: (f32, f32)| (b.0 - a.0) * (q.1 - a.1) - (b.1 - a.1) * (q.0 - a.0);
                    for i in 0..iw * ih {
                        let q = (ox + (i % iw) as f32, oy + (i / iw) as f32);
                        let d = [cross(tri[0], tri[1], q), cross(tri[1], tri[2], q), cross(tri[2], tri[0], q)];
                        if !(d.iter().all(|&v| v >= 0.0) || d.iter().all(|&v| v <= 0.0)) { continue; }
                        let near = (0..3).map(|n| seg_dist(q, tri[n], tri[(n + 1) % 3])).fold(f32::MAX, f32::min);
                        let c = if near < h * 0.004 { bright } else { dark };
                        img.px[i] = [(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, 255];
                    }
                }
            }
        }
    }
}

/// Transparent room at the sides, so a skirt wider than the drawing is not cut off.
fn widen(img: Spr, by: usize) -> Spr {
    let (left, right) = (by.min(img.off.0), by);
    let nw = img.w + left + right;
    let mut px = vec![[0u8; 4]; nw * img.h];
    for y in 0..img.h { px[y * nw + left..y * nw + left + img.w].copy_from_slice(&img.px[y * img.w..(y + 1) * img.w]); }
    Spr { px, w: nw, h: img.h, off: (img.off.0 - left, img.off.1), bbox: img.bbox }
}

/// The long pointed coat tails, a layer of their own behind the body.
fn coat_tails(v: &serde_json::Value, w: f32, h: f32, col: [f32; 3]) -> Option<Spr> {
    let piv = |n: &str| v["parts"].as_array()?.iter().find(|p| p["name"] == n).map(|p| (p["pivot"][0].as_f64().unwrap_or(0.5) as f32 * w, p["pivot"][1].as_f64().unwrap_or(0.5) as f32 * h));
    let hips = piv("hips")?;
    let half = match (piv("upper_arm_left"), piv("upper_arm_right")) { (Some(a), Some(b)) => (b.0 - a.0).abs().max(w * 0.25) * 0.42, _ => w * 0.17 };
    let top = hips.1 - h * 0.04;
    let low = match (piv("shin_left"), piv("shin_right")) { (Some(a), Some(b)) => (a.1 + b.1) / 2.0, _ => h * 0.74 } + h * 0.07;
    let len = (low - top).max(h * 0.15);
    // one side as (across in half-widths, down in lengths); the other is its mirror, a little shorter
    const SHAPE: [(f32, f32); 9] = [(0.05, 0.0), (1.0, 0.0), (1.5, 0.42), (2.35, 0.8), (1.6, 0.74), (1.75, 1.04), (0.95, 0.72), (0.7, 0.93), (0.25, 0.45)];
    let polys: Vec<Vec<(f32, f32)>> = [(1.0f32, 1.0f32), (-1.0, 0.86)].iter().map(|&(side, long)| SHAPE.iter().map(|&(a, d)| ((hips.0 + side * a * half).clamp(1.0, w * 1.3), (top + d * len * long).min(h - 2.0))).collect()).collect();
    let inside = |p: &[(f32, f32)], q: (f32, f32)| (0..p.len()).fold(false, |c, i| {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        if (a.1 > q.1) != (b.1 > q.1) && q.0 < (b.0 - a.0) * (q.1 - a.1) / (b.1 - a.1) + a.0 { !c } else { c }
    });
    let x0 = polys.iter().flatten().map(|p| p.0).fold(f32::MAX, f32::min).floor() as usize - 1;
    let x1 = polys.iter().flatten().map(|p| p.0).fold(0.0, f32::max) as usize + 2;
    let (y0, y1) = (top as usize - 1, (low + h * 0.02).min(h - 1.0) as usize);
    let (cw, ch) = (x1 - x0, y1 - y0);
    let mut px = vec![[0u8; 4]; cw * ch];
    let bright = col.map(|c| (c * 1.15 + 0.22).min(1.0));
    for y in 0..ch { for x in 0..cw {
        let q = ((x0 + x) as f32, (y0 + y) as f32);
        for p in &polys {
            if !inside(p, q) { continue; }
            let near = (0..p.len()).map(|i| seg_dist(q, p[i], p[(i + 1) % p.len()])).fold(f32::MAX, f32::min);
            let u = (q.1 - top) / len;
            let ax = (q.0 - hips.0).abs();
            let mut c = col.map(|v| v * (0.1 + 0.3 * u) + 0.012);
            // folds running down the cloth, and the thin lit lines near the points
            if seg_dist((hips.0 + ax, q.1), (hips.0 + half * 0.6, top), (hips.0 + half * 1.9, top + len * 0.85)) < h * 0.006 { c = col.map(|v| v * 0.6); }
            if u > 0.55 && ((ax + q.1 * 0.8).rem_euclid(h * 0.055) < h * 0.0022 || (ax * 1.4 - q.1 * 0.5).rem_euclid(h * 0.085) < h * 0.0022) { c = col.map(|v| (v * 0.85 + 0.1).min(1.0)); }
            if near < h * 0.006 { c = bright; }
            px[y * cw + x] = [(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, 255];
        }
    } }
    Some(Spr { px, w: cw, h: ch, off: (x0, y0), bbox: (x0, y0, x0 + cw, y0 + ch) })
}
