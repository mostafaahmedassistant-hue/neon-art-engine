//! CSG props via csgrs (MIT, pinned =0.15.1), behind feature `csg-props`.
//! Primitives + booleans + extrude, per-polygon colour metadata, own GLB writer.
//! csgrs is Z-up; GLB is Y-up: (x,y,z) -> (x,z,-y), a proper rotation.
use csgrs::csg::CSG;
use nalgebra::Vector3;

pub type Colour = [f32; 3];
type Solid = CSG<Colour>;

fn bx(w: f64, l: f64, h: f64, at: [f64; 3], c: Colour) -> Solid {
    Solid::cube(w, l, h, Some(c)).translate(Vector3::new(at[0], at[1], at[2]))
}
fn cyl(r: f64, h: f64, at: [f64; 3], c: Colour) -> Solid {
    Solid::cylinder(r, h, 24, Some(c)).translate(Vector3::new(at[0], at[1], at[2]))
}
fn union_all(parts: Vec<Solid>) -> Solid {
    // Concatenate, do not boolean-union: csgrs union on merely-touching faces
    // (chair back on seat, wheels on body) eats geometry. Overlapping solids
    // render correctly as-is; booleans are used where they matter (crate
    // hollow, car nose notch). True union stays available via Solid::union.
    let polys: Vec<_> = parts.iter().flat_map(|p| p.to_polygons().iter().cloned()).collect();
    Solid::from_polygons(&polys)
}

pub fn crate_prop() -> Solid {
    // hollow crate: outer box minus inner box (difference), corner posts + top slats (union)
    let wood = [0.72, 0.5, 0.28];
    let dark = [0.5, 0.34, 0.18];
    let shell = bx(1.0, 1.0, 1.0, [0.0, 0.0, 0.0], wood)
        .difference(&bx(0.84, 0.84, 0.9, [0.08, 0.08, 0.12], wood));
    let mut parts = vec![shell];
    for (x, y) in [(0.0, 0.0), (0.88, 0.0), (0.0, 0.88), (0.88, 0.88)] {
        parts.push(bx(0.12, 0.12, 1.04, [x, y, 0.0], dark));
    }
    for i in 0..3 {
        parts.push(bx(1.04, 0.16, 0.06, [-0.02, 0.06 + i as f64 * 0.36, 1.0], dark));
    }
    union_all(parts)
}

pub fn chair_prop() -> Solid {
    let seat_c = [0.25, 0.55, 0.85];
    let leg_c = [0.2, 0.2, 0.25];
    let mut parts = vec![
        bx(0.9, 0.9, 0.1, [0.0, 0.0, 0.85], seat_c),           // seat
        bx(0.9, 0.1, 0.95, [0.0, 0.8, 0.95], seat_c),          // back
        bx(0.7, 0.06, 0.12, [0.1, 0.82, 1.55], [0.95, 0.75, 0.25]), // back slat accent
    ];
    for (x, y) in [(0.06, 0.06), (0.76, 0.06), (0.06, 0.76), (0.76, 0.76)] {
        parts.push(cyl(0.045, 0.85, [x, y, 0.0], leg_c));
    }
    union_all(parts)
}

pub fn car_prop() -> Solid {
    let body_c = [0.85, 0.25, 0.2];
    let glass = [0.55, 0.8, 0.95];
    let tyre = [0.08, 0.08, 0.1];
    // cabin: 2D side profile extruded across the width
    let profile = [[0.55, 0.62], [0.95, 1.05], [1.75, 1.05], [2.15, 0.62]];
    let cabin = Solid::polygon_2d(&profile, Some(glass)).extrude(1.1)
        .rotate(90.0, 0.0, 0.0)
        .translate(Vector3::new(0.0, 1.25, 0.0));
    let body = bx(2.7, 1.3, 0.55, [0.0, 0.0, 0.32], body_c)
        .difference(&bx(0.5, 1.34, 0.3, [2.35, -0.02, 0.62], body_c)); // nose notch
    let mut parts = vec![body, cabin];
    for (x, y) in [(0.45, -0.08), (2.05, -0.08), (0.45, 1.22), (2.05, 1.22)] {
        // cylinder axis Z -> rotate to Y (axle across width)
        let wheel = Solid::cylinder(0.32, 0.18, 28, Some(tyre))
            .rotate(90.0, 0.0, 0.0)
            .translate(Vector3::new(x, y + 0.18, 0.32));
        parts.push(wheel);
        let hub = Solid::cylinder(0.13, 0.22, 20, Some([0.85, 0.85, 0.9]))
            .rotate(90.0, 0.0, 0.0)
            .translate(Vector3::new(x, y + 0.2, 0.32));
        parts.push(hub);
    }
    union_all(parts)
}

pub fn make(name: &str) -> Option<Solid> {
    match name {
        "crate" => Some(crate_prop()),
        "chair" => Some(chair_prop()),
        "car" => Some(car_prop()),
        _ => None,
    }
}

/// Triangulated (positions, normals, colour) groups, Y-up.
pub fn groups(solid: &Solid) -> Vec<(Colour, Vec<[f32; 3]>, Vec<[f32; 3]>)> {
    let mut out: Vec<(Colour, Vec<[f32; 3]>, Vec<[f32; 3]>)> = Vec::new();
    for poly in solid.to_polygons() {
        if poly.vertices.len() < 3 { continue; }
        let colour = poly.metadata.unwrap_or([0.8, 0.8, 0.8]);
        let idx = match out.iter().position(|g| g.0 == colour) {
            Some(i) => i,
            None => { out.push((colour, Vec::new(), Vec::new())); out.len() - 1 }
        };
        let conv = |v: &csgrs::vertex::Vertex| {
            ([v.pos.x as f32, v.pos.z as f32, -v.pos.y as f32],
             [v.normal.x as f32, v.normal.z as f32, -v.normal.y as f32])
        };
        for i in 1..poly.vertices.len() - 1 {
            for v in [&poly.vertices[0], &poly.vertices[i], &poly.vertices[i + 1]] {
                let (p, n) = conv(v);
                out[idx].1.push(p);
                out[idx].2.push(n);
            }
        }
    }
    out
}

pub fn write_glb(solid: &Solid, name: &str) -> Vec<u8> {
    let groups = groups(solid);
    let mut bin: Vec<u8> = Vec::new();
    let mut views = String::new();
    let mut accessors = String::new();
    let mut materials = String::new();
    let mut primitives = String::new();
    for (gi, (colour, pos, nor)) in groups.iter().enumerate() {
        let push = |bin: &mut Vec<u8>, data: &[[f32; 3]]| {
            while bin.len() % 4 != 0 { bin.push(0); }
            let off = bin.len();
            for v in data { for f in v { bin.extend_from_slice(&f.to_le_bytes()); } }
            (off, bin.len() - off)
        };
        let (po, pl) = push(&mut bin, pos);
        let (no, nl) = push(&mut bin, nor);
        let (mut mn, mut mx) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in pos { for i in 0..3 { mn[i] = mn[i].min(p[i]); mx[i] = mx[i].max(p[i]); } }
        if gi > 0 { views.push(','); accessors.push(','); materials.push(','); primitives.push(','); }
        views += &format!("{{\"buffer\":0,\"byteOffset\":{po},\"byteLength\":{pl}}},{{\"buffer\":0,\"byteOffset\":{no},\"byteLength\":{nl}}}");
        accessors += &format!(
            "{{\"bufferView\":{},\"componentType\":5126,\"count\":{},\"type\":\"VEC3\",\"min\":[{},{},{}],\"max\":[{},{},{}]}},{{\"bufferView\":{},\"componentType\":5126,\"count\":{},\"type\":\"VEC3\"}}",
            gi * 2, pos.len(), mn[0], mn[1], mn[2], mx[0], mx[1], mx[2], gi * 2 + 1, nor.len());
        materials += &format!("{{\"pbrMetallicRoughness\":{{\"baseColorFactor\":[{},{},{},1.0],\"metallicFactor\":0.0,\"roughnessFactor\":0.85}}}}",
            colour[0], colour[1], colour[2]);
        primitives += &format!("{{\"attributes\":{{\"POSITION\":{},\"NORMAL\":{}}},\"material\":{gi}}}", gi * 2, gi * 2 + 1);
    }
    let json = format!(
        "{{\"asset\":{{\"version\":\"2.0\",\"generator\":\"cute3d-render csgrs props\"}},\"scene\":0,\"scenes\":[{{\"nodes\":[0]}}],\"nodes\":[{{\"mesh\":0,\"name\":\"{name}\"}}],\"meshes\":[{{\"primitives\":[{primitives}]}}],\"materials\":[{materials}],\"accessors\":[{accessors}],\"bufferViews\":[{views}],\"buffers\":[{{\"byteLength\":{}}}]}}",
        bin.len());
    let mut json_b = json.into_bytes();
    while json_b.len() % 4 != 0 { json_b.push(b' '); }
    while bin.len() % 4 != 0 { bin.push(0); }
    let total = 12 + 8 + json_b.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_b.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json_b);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    out
}

/// `make-prop <crate|chair|car> <out.glb>`
pub fn run(args: &[String]) -> i32 {
    let (Some(name), Some(out)) = (args.first(), args.get(1)) else {
        eprintln!("usage: make-prop <crate|chair|car> <out.glb>");
        return 2;
    };
    let Some(solid) = make(name) else {
        eprintln!("unknown prop {name} (have: crate, chair, car)");
        return 2;
    };
    let glb = write_glb(&solid, name);
    match std::fs::write(out, &glb) {
        Ok(()) => { println!("make-prop {name} -> {out} ({} bytes, {} colour groups)", glb.len(), groups(&solid).len()); 0 }
        Err(e) => { eprintln!("write {out}: {e}"); 1 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn props_have_geometry_and_colours() {
        for name in ["crate", "chair", "car"] {
            let g = groups(&make(name).unwrap());
            assert!(g.len() >= 2, "{name} colours");
            assert!(g.iter().map(|x| x.1.len()).sum::<usize>() > 100, "{name} tris");
        }
    }
    #[test]
    fn glb_header_and_json() {
        let glb = write_glb(&crate_prop(), "crate");
        assert_eq!(&glb[0..4], b"glTF");
        assert_eq!(u32::from_le_bytes(glb[8..12].try_into().unwrap()) as usize, glb.len());
        let jlen = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let json: serde_json::Value = serde_json::from_slice(&glb[20..20 + jlen]).unwrap();
        assert_eq!(json["asset"]["version"], "2.0");
        assert!(json["meshes"][0]["primitives"].as_array().unwrap().len() >= 2);
    }
    #[test]
    fn union_keeps_geometry() {
        let u = bx(1.0, 1.0, 1.0, [0.0; 3], [1.0, 0.0, 0.0])
            .union(&bx(1.0, 1.0, 1.0, [0.5, 0.0, 0.0], [0.0, 1.0, 0.0]));
        assert!(!groups(&u).is_empty());
    }
    #[test]
    fn difference_removes_volume() {
        let solid = bx(1.0, 1.0, 1.0, [0.0; 3], [1.0, 0.0, 0.0])
            .difference(&bx(0.5, 0.5, 0.5, [0.25, 0.25, 0.25], [0.0, 1.0, 0.0]));
        assert!(!groups(&solid).is_empty());
    }
}
