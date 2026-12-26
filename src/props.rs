// GLB prop loading for the cute3d port: the engine's extras.js `kenneyProp`.
//
// extras.js:
//   const g = await loadGLB(`assets/kenney/${name}.glb`);
//   return prep(g.scene.clone(true), {scale, shadow})   // root.scale.setScalar(scale)
// so a prop is the glTF scene graph with a uniform root scale, every mesh casting and
// receiving shadows, shaded by three's MeshStandardMaterial: baseColorFactor (linear),
// optional baseColorTexture (sRGB), metalness 0, roughness from the file.
//
// This module owns the whole path: a small JSON reader, the GLB container, accessors,
// the node tree, textures, and the draw calls. The fragment shader is the renderer's
// chibi/paper/blocky shading copied verbatim plus one `textureSample` on the base
// colour, so a prop is lit and shadowed exactly like the engine's own primitives; the
// renderer's shadow pipeline and object-uniform layout are reused as they are.
//
// Enable with CUTE3D_PROPS=1. Asset root: CUTE3D_ASSETS (defaults to the engine tree).

use glam::{Mat3, Mat4, Quat, Vec3};
use wgpu::util::DeviceExt;

// ---------------------------------------------------------------- tiny JSON
// The GLB's JSON chunk only needs a reader: one Value enum and a recursive-descent
// parser. These files are ASCII names and numbers; \u escapes are still handled.

#[derive(Debug, Clone)]
enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    fn get(&self, k: &str) -> Option<&J> {
        match self {
            J::Obj(m) => m.iter().find(|(key, _)| key == k).map(|(_, v)| v),
            _ => None,
        }
    }
    fn arr(&self) -> &[J] {
        match self {
            J::Arr(a) => a,
            _ => &[],
        }
    }
    fn num(&self) -> f64 {
        match self {
            J::Num(n) => *n,
            _ => 0.0,
        }
    }
    fn f(&self) -> f32 {
        self.num() as f32
    }
    fn at(&self, i: usize) -> &J {
        self.arr().get(i).unwrap_or(&J::Null)
    }
    fn a(&self, k: &str, i: usize) -> &J {
        self.get(k).map(|v| v.at(i)).unwrap_or(&J::Null)
    }
    fn as_str(&self) -> &str {
        match self {
            J::Str(s) => s,
            _ => "",
        }
    }
}

struct P<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> P<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() {
            let c = self.b[self.i];
            if c == b' ' || c == b'\t' || c == b'\n' || c == b'\r' {
                self.i += 1;
            } else {
                break;
            }
        }
    }
    fn eat(&mut self, c: u8) -> bool {
        self.ws();
        if self.i < self.b.len() && self.b[self.i] == c {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn hex4(&mut self) -> u32 {
        let mut cp = 0u32;
        for _ in 0..4 {
            if self.i >= self.b.len() {
                break;
            }
            let h = self.b[self.i];
            self.i += 1;
            let d = match h {
                b'0'..=b'9' => (h - b'0') as u32,
                b'a'..=b'f' => (h - b'a' + 10) as u32,
                b'A'..=b'F' => (h - b'A' + 10) as u32,
                _ => 0,
            };
            cp = cp * 16 + d;
        }
        cp
    }
    fn string(&mut self) -> String {
        self.eat(b'"');
        let mut out = String::new();
        while self.i < self.b.len() {
            let c = self.b[self.i];
            self.i += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    if self.i >= self.b.len() {
                        break;
                    }
                    let e = self.b[self.i];
                    self.i += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let mut cp = self.hex4();
                            if (0xD800..0xDC00).contains(&cp) && self.i + 1 < self.b.len() && self.b[self.i] == b'\\' && self.b[self.i + 1] == b'u' {
                                self.i += 2;
                                let lo = self.hex4();
                                cp = 0x10000 + ((cp - 0xD800) << 10) + (lo.wrapping_sub(0xDC00));
                            }
                            out.push(char::from_u32(cp).unwrap_or('?'));
                        }
                        other => out.push(other as char),
                    }
                }
                _ => out.push(c as char),
            }
        }
        out
    }
    fn value(&mut self) -> J {
        self.ws();
        if self.i >= self.b.len() {
            return J::Null;
        }
        match self.b[self.i] {
            b'{' => {
                self.i += 1;
                let mut m = Vec::new();
                loop {
                    self.ws();
                    if self.i < self.b.len() && self.b[self.i] == b'}' {
                        self.i += 1;
                        break;
                    }
                    if self.i >= self.b.len() {
                        break;
                    }
                    let k = self.string();
                    self.ws();
                    self.eat(b':');
                    let v = self.value();
                    m.push((k, v));
                    self.ws();
                    if self.i < self.b.len() && self.b[self.i] == b',' {
                        self.i += 1;
                    }
                }
                J::Obj(m)
            }
            b'[' => {
                self.i += 1;
                let mut a = Vec::new();
                loop {
                    self.ws();
                    if self.i < self.b.len() && self.b[self.i] == b']' {
                        self.i += 1;
                        break;
                    }
                    if self.i >= self.b.len() {
                        break;
                    }
                    a.push(self.value());
                    self.ws();
                    if self.i < self.b.len() && self.b[self.i] == b',' {
                        self.i += 1;
                    }
                }
                J::Arr(a)
            }
            b'"' => J::Str(self.string()),
            b't' => {
                self.i += 4;
                J::Bool(true)
            }
            b'f' => {
                self.i += 5;
                J::Bool(false)
            }
            b'n' => {
                self.i += 4;
                J::Null
            }
            _ => {
                let s = self.i;
                while self.i < self.b.len() {
                    let c = self.b[self.i];
                    if c == b',' || c == b'}' || c == b']' || c == b' ' || c == b'\n' || c == b'\r' || c == b'\t' {
                        break;
                    }
                    self.i += 1;
                }
                let t = std::str::from_utf8(&self.b[s..self.i]).unwrap_or("0");
                J::Num(t.parse().unwrap_or(0.0))
            }
        }
    }
}

fn parse_json(b: &[u8]) -> J {
    let mut p = P { b, i: 0 };
    p.value()
}

// ---------------------------------------------------------------- GLB container

pub struct Glb {
    json: J,
    bin: Vec<u8>,
}

impl Glb {
    pub fn load(path: &str) -> Result<Glb, String> {
        let data = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
        if data.len() < 12 {
            return Err(format!("{path}: too short"));
        }
        let magic = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
        if magic != 0x4654_6C67 {
            return Err(format!("{path}: not a GLB (magic {magic:#x})"));
        }
        let mut off = 12usize;
        let mut json: Option<J> = None;
        let mut bin = Vec::new();
        while off + 8 <= data.len() {
            let clen = u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]]) as usize;
            let ctype = u32::from_le_bytes([data[off + 4], data[off + 5], data[off + 6], data[off + 7]]);
            off += 8;
            let end = (off + clen).min(data.len());
            match ctype {
                0x4E4F_534A => json = Some(parse_json(&data[off..end])), // "JSON"
                0x004E_4942 => bin = data[off..end].to_vec(),            // "BIN\0"
                _ => {}
            }
            off = end;
        }
        let json = json.ok_or_else(|| format!("{path}: no JSON chunk"))?;
        Ok(Glb { json, bin })
    }

    // an image referenced by a bufferView, as encoded file bytes (PNG/JPEG)
    fn image_bytes(&self, i: usize) -> Option<Vec<u8>> {
        let img = self.json.a("images", i);
        let bvi = img.get("bufferView")?.num() as usize;
        let bv = self.json.a("bufferViews", bvi);
        let off = bv.get("byteOffset").map(|v| v.num() as usize).unwrap_or(0);
        let len = bv.get("byteLength").map(|v| v.num() as usize).unwrap_or(0);
        let end = (off + len).min(self.bin.len());
        if off >= self.bin.len() {
            return None;
        }
        Some(self.bin[off..end].to_vec())
    }

    // accessor -> f32 components, honouring byteStride and normalisation
    fn acc_f32(&self, i: usize) -> Vec<f32> {
        let a = self.json.a("accessors", i);
        let count = a.get("count").map(|v| v.num() as usize).unwrap_or(0);
        let ctype = a.get("componentType").map(|v| v.num() as u32).unwrap_or(5126);
        let ty = a.get("type").map(|v| v.as_str()).unwrap_or("SCALAR");
        let comps = match ty {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            "MAT2" => 4,
            "MAT3" => 9,
            "MAT4" => 16,
            _ => 1,
        };
        let normalized = matches!(a.get("normalized"), Some(J::Bool(true)));
        let bvi = match a.get("bufferView") {
            Some(v) => v.num() as usize,
            None => return vec![0.0; count * comps],
        };
        let bv = self.json.a("bufferViews", bvi);
        let base = a.get("byteOffset").map(|v| v.num() as usize).unwrap_or(0)
            + bv.get("byteOffset").map(|v| v.num() as usize).unwrap_or(0);
        let csize = match ctype {
            5120 | 5121 => 1usize,
            5122 | 5123 => 2,
            _ => 4,
        };
        let stride = bv
            .get("byteStride")
            .map(|v| v.num() as usize)
            .filter(|s| *s > 0)
            .unwrap_or(comps * csize);
        let mut out = Vec::with_capacity(count * comps);
        for k in 0..count {
            let p = base + k * stride;
            for c in 0..comps {
                let q = p + c * csize;
                if q + csize > self.bin.len() {
                    out.push(0.0);
                    continue;
                }
                let v = match ctype {
                    5126 => f32::from_le_bytes([self.bin[q], self.bin[q + 1], self.bin[q + 2], self.bin[q + 3]]),
                    5125 => u32::from_le_bytes([self.bin[q], self.bin[q + 1], self.bin[q + 2], self.bin[q + 3]]) as f32,
                    5123 => u16::from_le_bytes([self.bin[q], self.bin[q + 1]]) as f32,
                    5121 => self.bin[q] as f32,
                    5122 => i16::from_le_bytes([self.bin[q], self.bin[q + 1]]) as f32,
                    5120 => self.bin[q] as i8 as f32,
                    _ => 0.0,
                };
                let v = if normalized {
                    match ctype {
                        5121 => v / 255.0,
                        5123 => v / 65535.0,
                        5120 => (v / 127.0).max(-1.0),
                        5122 => (v / 32767.0).max(-1.0),
                        _ => v,
                    }
                } else {
                    v
                };
                out.push(v);
            }
        }
        out
    }

    fn acc_u32(&self, i: usize) -> Vec<u32> {
        let a = self.json.a("accessors", i);
        let count = a.get("count").map(|v| v.num() as usize).unwrap_or(0);
        let ctype = a.get("componentType").map(|v| v.num() as u32).unwrap_or(5125);
        let bvi = match a.get("bufferView") {
            Some(v) => v.num() as usize,
            None => return Vec::new(),
        };
        let bv = self.json.a("bufferViews", bvi);
        let base = a.get("byteOffset").map(|v| v.num() as usize).unwrap_or(0)
            + bv.get("byteOffset").map(|v| v.num() as usize).unwrap_or(0);
        let csize = match ctype {
            5121 => 1usize,
            5123 => 2,
            _ => 4,
        };
        let stride = bv
            .get("byteStride")
            .map(|v| v.num() as usize)
            .filter(|s| *s > 0)
            .unwrap_or(csize);
        let mut out = Vec::with_capacity(count);
        for k in 0..count {
            let q = base + k * stride;
            if q + csize > self.bin.len() {
                out.push(0);
                continue;
            }
            let v = match ctype {
                5125 => u32::from_le_bytes([self.bin[q], self.bin[q + 1], self.bin[q + 2], self.bin[q + 3]]),
                5123 => u16::from_le_bytes([self.bin[q], self.bin[q + 1]]) as u32,
                _ => self.bin[q] as u32,
            };
            out.push(v);
        }
        out
    }

    fn node_local(&self, n: &J) -> Mat4 {
        if let Some(m) = n.get("matrix") {
            let v: Vec<f32> = (0..16).map(|i| m.at(i).f()).collect();
            if v.len() == 16 {
                return Mat4::from_cols_array(&[v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7], v[8], v[9], v[10], v[11], v[12], v[13], v[14], v[15]]);
            }
        }
        let t = n.get("translation");
        let r = n.get("rotation");
        let s = n.get("scale");
        let tv = Vec3::new(
            t.map(|v| v.at(0).f()).unwrap_or(0.0),
            t.map(|v| v.at(1).f()).unwrap_or(0.0),
            t.map(|v| v.at(2).f()).unwrap_or(0.0),
        );
        // glTF quaternions are (x, y, z, w), the same order glam's from_xyzw takes
        let q = Quat::from_xyzw(
            r.map(|v| v.at(0).f()).unwrap_or(0.0),
            r.map(|v| v.at(1).f()).unwrap_or(0.0),
            r.map(|v| v.at(2).f()).unwrap_or(0.0),
            r.map(|v| v.at(3).f()).unwrap_or(1.0),
        );
        let sv = Vec3::new(
            s.map(|v| v.at(0).f()).unwrap_or(1.0),
            s.map(|v| v.at(1).f()).unwrap_or(1.0),
            s.map(|v| v.at(2).f()).unwrap_or(1.0),
        );
        Mat4::from_scale_rotation_translation(sv, q, tv)
    }
}

// ---------------------------------------------------------------- vertex + uniform

#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct PVtx {
    pos: [f32; 3],
    nrm: [f32; 3],
}

// The renderer's object uniform, byte for byte (WGSL Obj: mat4, mat4, vec4, f32, vec3).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct PObj {
    model: [[f32; 4]; 4],
    normal_mat: [[f32; 4]; 4],
    albedo: [f32; 4],
    rough: f32,
    _gap: [f32; 3], // vec3<f32> in the shader is 16-byte aligned: it starts at 160
    emissive: [f32; 3],
    metal: f32,
}

struct Item {
    vbuf: wgpu::Buffer,
    uvbuf: wgpu::Buffer,
    jvbuf: wgpu::Buffer,
    wvbuf: wgpu::Buffer,
    ibuf: wgpu::Buffer,
    count: u32,
    bg_shadow: wgpu::BindGroup, // object uniform only, for the renderer's shadow pipeline
    bg_tex: wgpu::BindGroup,    // object uniform + base colour texture + sampler
    casts: bool,
}

pub struct Props {
    items: Vec<Item>,
    pipe: wgpu::RenderPipeline,
    names: Vec<String>,
    /// Per item: the frames it is on screen for. A prop can appear or go inside a shot.
    windows: Vec<Option<(usize, usize)>>,
    frame: usize,
}

impl Props {
    /// The frame being drawn, so an item with a window can be skipped outside it.
    pub fn set_frame(&mut self, f: usize) { self.frame = f; }
}

fn srgb_to_linear(c: u32) -> Vec3 {
    let f = |v: u8| {
        let s = v as f32 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    Vec3::new(
        f(((c >> 16) & 0xff) as u8),
        f(((c >> 8) & 0xff) as u8),
        f((c & 0xff) as u8),
    )
}

fn assets_root() -> String {
    std::env::var("CUTE3D_ASSETS").unwrap_or_else(|_| "/workspace/cute3d/engine/assets".to_string())
}

// One drawable chunk of a model: a primitive with a single material.
struct Part {
    v: Vec<PVtx>,
    uv: Vec<[f32; 2]>,
    js: Vec<[f32; 4]>,
    ws: Vec<[f32; 4]>,
    i: Vec<u32>,
    color: Vec3,
    rough: f32,
    tex: Option<Vec<u8>>, // encoded PNG/JPEG from the GLB
    emissive: Vec3,
    metal: f32,
    node: usize,
    skinned: bool,
}

fn material_of(g: &Glb, idx: Option<usize>) -> (Vec3, f32, Option<Vec<u8>>, Vec3, f32) {
    let m = match idx {
        Some(i) => g.json.a("materials", i),
        None => return (Vec3::new(1.0, 1.0, 1.0), 1.0, None, Vec3::ZERO, 0.0),
    };
    let pbr = m.get("pbrMetallicRoughness");
    // baseColorFactor is used as authored (linear). Tried linearising it as if the file
    // held sRGB numbers: dark channels collapse (tree-oak R went to 0.05x of the engine's)
    // and the mean diff rose to 7.79, so the engine reads these as linear too.
    let color = match pbr.and_then(|p| p.get("baseColorFactor")) {
        Some(c) => Vec3::new(c.at(0).f(), c.at(1).f(), c.at(2).f()),
        None => Vec3::new(1.0, 1.0, 1.0),
    };
    let rough = pbr
        .and_then(|p| p.get("roughnessFactor"))
        .map(|v| v.f())
        .unwrap_or(1.0);
    let tex = pbr
        .and_then(|p| p.get("baseColorTexture"))
        .and_then(|t| t.get("index"))
        .map(|i| i.num() as usize)
        .and_then(|ti| g.json.a("textures", ti).get("source").map(|s| s.num() as usize))
        .and_then(|ii| g.image_bytes(ii));
    // glTF defaults metallicFactor to 1: a metal has no diffuse lobe and its specular
    // F0 is the base colour. The eye material ("Glow") is the case that needs it.
    let metal = pbr
        .and_then(|p| p.get("metallicFactor"))
        .map(|v| v.f())
        .unwrap_or(1.0);

    // MeshStandardMaterial.emissive: added after lighting, before tone mapping
    let emissive = match m.get("emissiveFactor") {
        Some(c) => Vec3::new(c.at(0).f(), c.at(1).f(), c.at(2).f()),
        None => Vec3::ZERO,
    };
    (color, rough, tex, emissive, metal)
}

// Walk the glTF scene graph, baking every node transform into vertex positions and
// normals, split by primitive so each material keeps its own albedo and texture.
fn collect(g: &Glb, node: usize, parent: Mat4, bake: bool, out: &mut Vec<Part>) {
    let n = g.json.a("nodes", node);
    let world = parent * g.node_local(n);
    let nrm_mat = Mat3::from_mat4(world).inverse().transpose();
    if let Some(mi) = n.get("mesh") {
        let mesh = g.json.a("meshes", mi.num() as usize);
        for prim in mesh.get("primitives").map(|p| p.arr()).unwrap_or(&[]) {
            let attrs = prim.get("attributes");
            let pos_i = match attrs.and_then(|a| a.get("POSITION")) {
                Some(v) => v.num() as usize,
                None => continue,
            };
            let pos = g.acc_f32(pos_i);
            let nrm = attrs
                .and_then(|a| a.get("NORMAL"))
                .map(|v| g.acc_f32(v.num() as usize))
                .unwrap_or_default();
            let uv = attrs
                .and_then(|a| a.get("TEXCOORD_0"))
                .map(|v| g.acc_f32(v.num() as usize))
                .unwrap_or_default();
            // a skinned primitive keeps its vertices in the skin's bind space; the joint
            // matrices pose them, so the node transform is not baked in here
            let joints = attrs.and_then(|a| a.get("JOINTS_0")).map(|v| g.acc_f32(v.num() as usize)).unwrap_or_default();
            let weights = attrs.and_then(|a| a.get("WEIGHTS_0")).map(|v| g.acc_f32(v.num() as usize)).unwrap_or_default();
            let skinned = !joints.is_empty() && !weights.is_empty();
            let bake = bake && !skinned;
            let idx = prim
                .get("indices")
                .map(|v| g.acc_u32(v.num() as usize))
                .unwrap_or_else(|| (0..(pos.len() / 3) as u32).collect());
            let (color, rough, tex, emissive, metal) = material_of(g, prim.get("material").map(|v| v.num() as usize));
            let nv = pos.len() / 3;
            if nv == 0 || idx.is_empty() {
                continue;
            }
            let mut v = Vec::with_capacity(nv);
            let mut uvs = Vec::with_capacity(nv);
            let mut js = Vec::with_capacity(nv);
            let mut ws = Vec::with_capacity(nv);
            for k in 0..nv {
                let p = Vec3::new(pos[k * 3], pos[k * 3 + 1], pos[k * 3 + 2]);
                let (wp, wn) = if !bake {
                    (p, Vec3::new(nrm[k * 3], nrm[k * 3 + 1], nrm[k * 3 + 2]))
                } else {
                    let wp = world.transform_point3(p);
                    let wn = if nrm.len() >= (k * 3 + 3) {
                        (nrm_mat * Vec3::new(nrm[k * 3], nrm[k * 3 + 1], nrm[k * 3 + 2])).normalize_or_zero()
                    } else {
                        Vec3::ZERO
                    };
                    (wp, wn)
                };
                v.push(PVtx { pos: [wp.x, wp.y, wp.z], nrm: [wn.x, wn.y, wn.z] });
                uvs.push(if uv.len() >= (k * 2 + 2) { [uv[k * 2], uv[k * 2 + 1]] } else { [0.0, 0.0] });
                js.push(if joints.len() >= (k * 4 + 4) { [joints[k * 4], joints[k * 4 + 1], joints[k * 4 + 2], joints[k * 4 + 3]] } else { [0.0; 4] });
                ws.push(if weights.len() >= (k * 4 + 4) { [weights[k * 4], weights[k * 4 + 1], weights[k * 4 + 2], weights[k * 4 + 3]] } else { [0.0; 4] });
            }
            // glTF without normals: flat normals from the triangles
            if nrm.is_empty() {
                let mut acc = vec![Vec3::ZERO; nv];
                for t in idx.chunks(3) {
                    if t.len() < 3 {
                        continue;
                    }
                    let a = Vec3::from(v[t[0] as usize].pos);
                    let b = Vec3::from(v[t[1] as usize].pos);
                    let c = Vec3::from(v[t[2] as usize].pos);
                    let fnm = (b - a).cross(c - a);
                    for &k in t {
                        acc[k as usize] += fnm;
                    }
                }
                for (k, a) in acc.iter().enumerate() {
                    let nn = a.normalize_or_zero();
                    v[k].nrm = [nn.x, nn.y, nn.z];
                }
            }
            out.push(Part { v, uv: uvs, js, ws, i: idx, color, rough, tex, emissive, metal, node, skinned });
        }
    }
    for c in n.get("children").map(|v| v.arr()).unwrap_or(&[]) {
        collect(g, c.num() as usize, world, bake, out);
    }
}

// ---------------------------------------------------------------- skinning

fn parents_of(g: &Glb) -> Vec<Option<usize>> {
    let nodes = g.json.get("nodes").map(|v| v.arr()).unwrap_or(&[]);
    let mut p = vec![None; nodes.len()];
    for (i, nd) in nodes.iter().enumerate() {
        for c in nd.get("children").map(|v| v.arr()).unwrap_or(&[]) {
            let ci = c.num() as usize;
            if ci < p.len() {
                p[ci] = Some(i);
            }
        }
    }
    p
}

fn world_of(parents: &[Option<usize>], local: &[Mat4], i: usize) -> Mat4 {
    match parents.get(i).copied().flatten() {
        Some(pi) if pi != i => world_of(parents, local, pi) * local[i],
        _ => local[i],
    }
}

// extras.js kaykitCharacter().update(t): mixer.setTime(t % clip.duration). The pose is the
// clip's channels sampled at t on top of each node's own TRS for channels it does not
// touch. Joint matrices are world(joint) * inverseBind, the standard glTF skin.
pub fn skin_joint_matrices(g: &Glb, clip: Option<&str>, t: f32) -> (Vec<Mat4>, Vec<Mat4>) {
    let nodes = g.json.get("nodes").map(|v| v.arr()).unwrap_or(&[]);
    let n = nodes.len();
    let mut local: Vec<Mat4> = (0..n).map(|i| g.node_local(&nodes[i])).collect();

    if let Some(name) = clip {
        let anims = g.json.get("animations").map(|v| v.arr()).unwrap_or(&[]);
        let anim = anims
            .iter()
            .find(|a| a.get("name").map(|v| v.as_str()) == Some(name))
            .or_else(|| anims.first());
        if let Some(a) = anim {
            let mut trs: Vec<(Vec3, Quat, Vec3)> = nodes
                .iter()
                .map(|nd| {
                    let gv = |k: &str, i: usize, d: f32| nd.get(k).map(|v| v.at(i).f()).unwrap_or(d);
                    (
                        Vec3::new(gv("translation", 0, 0.0), gv("translation", 1, 0.0), gv("translation", 2, 0.0)),
                        Quat::from_xyzw(gv("rotation", 0, 0.0), gv("rotation", 1, 0.0), gv("rotation", 2, 0.0), gv("rotation", 3, 1.0)),
                        Vec3::new(gv("scale", 0, 1.0), gv("scale", 1, 1.0), gv("scale", 2, 1.0)),
                    )
                })
                .collect();
            for ch in a.get("channels").map(|v| v.arr()).unwrap_or(&[]) {
                let tnode = ch.get("target").and_then(|t| t.get("node")).map(|v| v.num() as usize);
                let path = ch.get("target").and_then(|t| t.get("path")).map(|v| v.as_str()).unwrap_or("");
                let si = ch.get("sampler").map(|v| v.num() as usize).unwrap_or(0);
                let smp = a.a("samplers", si);
                let inp = smp.get("input").map(|v| g.acc_f32(v.num() as usize)).unwrap_or_default();
                let outp = smp.get("output").map(|v| g.acc_f32(v.num() as usize)).unwrap_or_default();
                if inp.is_empty() || outp.is_empty() {
                    continue;
                }
                let comps = if path == "rotation" { 4 } else { 3 };
                let tt = t.clamp(inp[0], *inp.last().unwrap());
                let mut k = 0usize;
                while k + 2 < inp.len() && inp[k + 1] <= tt {
                    k += 1;
                }
                let t0 = inp[k];
                let t1 = *inp.get(k + 1).unwrap_or(&t0);
                let u = if t1 > t0 { ((tt - t0) / (t1 - t0)).clamp(0.0, 1.0) } else { 0.0 };
                let o0 = k * comps;
                let o1 = (k + 1).min(inp.len() - 1) * comps;
                let idx = match tnode {
                    Some(x) if x < n => x,
                    _ => continue,
                };
                if outp.len() < o1 + comps || outp.len() < o0 + comps {
                    continue;
                }
                match path {
                    "translation" => {
                        let a0 = Vec3::new(outp[o0], outp[o0 + 1], outp[o0 + 2]);
                        let a1 = Vec3::new(outp[o1], outp[o1 + 1], outp[o1 + 2]);
                        trs[idx].0 = a0.lerp(a1, u);
                    }
                    "scale" => {
                        let a0 = Vec3::new(outp[o0], outp[o0 + 1], outp[o0 + 2]);
                        let a1 = Vec3::new(outp[o1], outp[o1 + 1], outp[o1 + 2]);
                        trs[idx].2 = a0.lerp(a1, u);
                    }
                    "rotation" => {
                        let q0 = Quat::from_xyzw(outp[o0], outp[o0 + 1], outp[o0 + 2], outp[o0 + 3]);
                        let q1 = Quat::from_xyzw(outp[o1], outp[o1 + 1], outp[o1 + 2], outp[o1 + 3]);
                        trs[idx].1 = q0.slerp(q1, u);
                    }
                    _ => {}
                }
            }
            for i in 0..n {
                local[i] = Mat4::from_scale_rotation_translation(trs[i].2, trs[i].1, trs[i].0);
            }
        }
    }

    let parents = parents_of(g);
    let world: Vec<Mat4> = (0..n).map(|i| world_of(&parents, &local, i)).collect();
    let skin = g.json.a("skins", 0);
    let joints: Vec<usize> = skin
        .get("joints")
        .map(|v| v.arr())
        .unwrap_or(&[])
        .iter()
        .map(|v| v.num() as usize)
        .collect();
    let ibm = skin
        .get("inverseBindMatrices")
        .map(|v| g.acc_f32(v.num() as usize))
        .unwrap_or_default();
    let mut out = Vec::with_capacity(joints.len());
    for (k, j) in joints.iter().enumerate() {
        let m = if ibm.len() >= k * 16 + 16 {
            let mut a = [0.0f32; 16];
            a.copy_from_slice(&ibm[k * 16..k * 16 + 16]);
            Mat4::from_cols_array(&a)
        } else {
            Mat4::IDENTITY
        };
        out.push(world.get(*j).copied().unwrap_or(Mat4::IDENTITY) * m);
    }
    (out, world)
}

fn box_mesh(w: f32, h: f32, d: f32) -> (Vec<PVtx>, Vec<[f32; 2]>, Vec<u32>) {
    // three's BoxGeometry: faces +x, -x, +y, -y, +z, -z
    let (hw, hh, hd) = (w * 0.5, h * 0.5, d * 0.5);
    let mut v = Vec::with_capacity(24);
    let mut uvs = Vec::with_capacity(24);
    let mut i = Vec::with_capacity(36);
    let faces: [(Vec3, Vec3, Vec3); 6] = [
        (Vec3::X, Vec3::NEG_Z, Vec3::Y),
        (Vec3::NEG_X, Vec3::Z, Vec3::Y),
        (Vec3::Y, Vec3::X, Vec3::NEG_Z),
        (Vec3::NEG_Y, Vec3::X, Vec3::Z),
        (Vec3::Z, Vec3::X, Vec3::Y),
        (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y),
    ];
    for (n, u, vv) in faces {
        let c = n * Vec3::new(hw, hh, hd);
        let u = u * Vec3::new(hw, hh, hd);
        let vv = vv * Vec3::new(hw, hh, hd);
        let base = v.len() as u32;
        for (su, sv) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = c + u * su + vv * sv;
            v.push(PVtx { pos: [p.x, p.y, p.z], nrm: [n.x, n.y, n.z] });
            uvs.push([0.0, 0.0]);
        }
        i.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (v, uvs, i)
}

// ---------------------------------------------------------------- shader
// The renderer's WGSL with a base-colour texture added. The lighting, tone mapping and
// shadow code is copied from src/main.rs unchanged so a prop shades like the engine's
// own meshes; only `albedo` gains the sampled texel.

const WGSL_PROPS: &str = r#"
struct Globals {
  view_proj: mat4x4<f32>,
  light_view_proj: mat4x4<f32>,
  cam_pos: vec4<f32>,
  sun_dir: vec4<f32>,
  sun_col: vec4<f32>,
  fill_dir: vec4<f32>,
  fill_col: vec4<f32>,
  sky: vec4<f32>,
  ground: vec4<f32>,
  exposure: f32,
  mode: f32,
  pad: vec4<f32>,
};
@group(0) @binding(0) var<uniform> G: Globals;
@group(0) @binding(1) var shadow_tex: texture_depth_2d;
@group(0) @binding(2) var shadow_smp: sampler_comparison;

struct Obj { model: mat4x4<f32>, nrm: mat4x4<f32>, albedo: vec4<f32>, rough: f32, pad: vec3<f32>, metal: f32 };
@group(1) @binding(0) var<uniform> O: Obj;
@group(1) @binding(1) var base_tex: texture_2d<f32>;
@group(1) @binding(2) var base_smp: sampler;
// skin: one matrix per joint (world * inverse bind), 41 for the KayKit rig
@group(1) @binding(3) var<uniform> J: array<mat4x4<f32>, 41>;

struct VOut {
  @builtin(position) clip: vec4<f32>,
  @location(0) world: vec3<f32>,
  @location(1) nrm: vec3<f32>,
  @location(2) light_clip: vec4<f32>,
  @location(3) uv: vec2<f32>,
};

@vertex
fn vs(@location(0) pos: vec3<f32>, @location(1) nrm: vec3<f32>, @location(2) uv: vec2<f32>,
      @location(3) jts: vec4<f32>, @location(4) wts: vec4<f32>) -> VOut {
  var o: VOut;
  var p = pos;
  var n = nrm;
  let sw = wts.x + wts.y + wts.z + wts.w;
  if (sw > 0.5) {
    // linear blend skinning, four influences per vertex
    let m = J[u32(jts.x)] * wts.x + J[u32(jts.y)] * wts.y + J[u32(jts.z)] * wts.z + J[u32(jts.w)] * wts.w;
    p = (m * vec4<f32>(pos, 1.0)).xyz;
    n = (m * vec4<f32>(nrm, 0.0)).xyz;
  }
  let wp = O.model * vec4<f32>(p, 1.0);
  o.world = wp.xyz;
  o.clip = G.view_proj * wp;
  o.nrm = normalize((O.nrm * vec4<f32>(n, 0.0)).xyz);
  o.light_clip = G.light_view_proj * wp;
  o.uv = uv;
  return o;
}

const PI: f32 = 3.14159265;

// three's ACESFilmicToneMapping, Narkowicz fit. The Stephen Hill fit with the ACES
// input/output matrices was tried too: it lands ~30% darker than the engine at
// mid-tones (measured), Narkowicz ~20% brighter, so the residual brightness on prop
// faces is not the tone-map curve alone.
fn aces(x: vec3<f32>) -> vec3<f32> {
  let a = 2.51; let b = 0.03; let c = 2.43; let d = 0.59; let e = 0.14;
  return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn srgb(x: vec3<f32>) -> vec3<f32> {
  return select(1.055 * pow(x, vec3<f32>(1.0/2.4)) - 0.055, x * 12.92, x <= vec3<f32>(0.0031308));
}

fn distribution_ggx(n_dot_h: f32, rough: f32) -> f32 {
  let a = rough * rough;
  let a2 = a * a;
  let d = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
  return a2 / (PI * d * d + 1e-7);
}

fn shadow_factor(world: vec3<f32>, n_dot_l: f32) -> f32 {
  let lc = G.light_view_proj * vec4<f32>(world + max(n_dot_l, 0.02) * 0.02 * vec3<f32>(0.0, 1.0, 0.0), 1.0);
  let ndc = lc.xyz / lc.w;
  if (ndc.x < -1.0 || ndc.x > 1.0 || ndc.y < -1.0 || ndc.y > 1.0 || ndc.z < 0.0 || ndc.z > 1.0) { return 1.0; }
  let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
  let bias = 0.0004;
  var sum = 0.0;
  let texel = 1.0 / 2048.0;
  for (var y = -1; y <= 1; y = y + 1) {
    for (var x = -1; x <= 1; x = x + 1) {
      let off = vec2<f32>(f32(x), f32(y)) * texel * 3.2;
      sum = sum + textureSampleCompareLevel(shadow_tex, shadow_smp, uv + off, ndc.z - bias);
    }
  }
  return sum / 9.0;
}

fn neutral(c_in: vec3<f32>) -> vec3<f32> {
  var c = c_in;
  let start_comp = 0.8 - 0.04;
  let desat = 0.15;
  let x = min(c.r, min(c.g, c.b));
  var offset = 0.0;
  if (x < 0.08) { offset = x - 6.25 * x * x; } else { offset = 0.04; }
  c = c - vec3<f32>(offset);
  let peak = max(c.r, max(c.g, c.b));
  if (peak < start_comp) { return max(c, vec3<f32>(0.0)); }
  let d = 1.0 - start_comp;
  let new_peak = 1.0 - d * d / (peak + d - start_comp);
  c = c * (new_peak / peak);
  let g = 1.0 - 1.0 / (desat * (peak - new_peak) + 1.0);
  return max(c * (1.0 - g) + new_peak * g, vec3<f32>(0.0));
}

@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
  var n = normalize(i.nrm);
  let v = normalize(G.cam_pos.xyz - i.world);
  if (dot(n, v) < -0.35) { n = -n; }
  // glTF base colour: texture (already sRGB-decoded by the texture format) times factor
  let texel = textureSample(base_tex, base_smp, i.uv);
  let albedo = O.albedo.rgb * mix(texel.rgb, vec3<f32>(1.0), G.pad.x);
  let rough = clamp(O.rough, 0.05, 1.0);
  // a metal has no diffuse lobe and its specular F0 is the base colour
  let metal = clamp(O.metal, 0.0, 1.0);
  let diffuse = albedo * (1.0 - metal);
  let f0 = mix(vec3<f32>(0.04), albedo, metal);

  if (G.mode > 1.5) {
    let ht = 0.5 * n.y + 0.5;
    let hemi = mix(G.ground.rgb, G.sky.rgb, ht) * G.sky.a;
    let l0 = normalize(-G.sun_dir.xyz);
    let ndl0 = max(dot(n, l0), 0.0);
    var sh = 1.0;
    if (G.pad.z < 0.5) { sh = shadow_factor(i.world, ndl0); }
    let l1 = normalize(-G.fill_dir.xyz);
    let ndl1 = max(dot(n, l1), 0.0);
    var c = albedo * (hemi + G.sun_col.rgb * G.sun_col.a * ndl0 * sh + G.fill_col.rgb * G.fill_col.a * ndl1) / PI;
    c = neutral(c * G.exposure);
    return vec4<f32>(srgb(c), 1.0);
  }

  if (G.mode > 0.5) {
    let l0 = normalize(-G.sun_dir.xyz);
    let ndl = max(dot(n, l0), 0.0);
    let sh = shadow_factor(i.world, ndl);
    let c = albedo * (G.sky.rgb + G.sun_col.rgb * G.sun_col.a * ndl * sh) / PI;
    return vec4<f32>(srgb(c), 1.0);
  }

  let hemi_t = 0.5 * n.y + 0.5;
  var col = diffuse * mix(G.ground.rgb, G.sky.rgb, hemi_t) * 1.05 / PI;

  let l0 = normalize(-G.sun_dir.xyz);
  let ndl0 = max(dot(n, l0), 0.0);
  let sh0 = shadow_factor(i.world, ndl0);
  let h0 = normalize(l0 + v);
  let ndh0 = max(dot(n, h0), 0.0);
  let spec0 = distribution_ggx(ndh0, rough) * 0.25 * (1.0 - rough) * (1.0 - rough);
  let r0 = G.sun_col.rgb * G.sun_col.a;
  col = col + (diffuse / PI * ndl0 + spec0 * ndl0 * f0) * r0 * sh0;

  let l1 = normalize(-G.fill_dir.xyz);
  let ndl1 = max(dot(n, l1), 0.0);
  let h1 = normalize(l1 + v);
  let ndh1 = max(dot(n, h1), 0.0);
  let spec1 = distribution_ggx(ndh1, rough) * 0.25 * (1.0 - rough) * (1.0 - rough);
  let r1 = G.fill_col.rgb * G.fill_col.a;
  col = col + (diffuse / PI * ndl1 + spec1 * ndl1 * f0) * r1;

  // MeshStandardMaterial.emissive (glTF emissiveFactor): added after lighting
  col = col + O.pad;

  col = aces(col * G.exposure);
  return vec4<f32>(srgb(col), 1.0);
}
"#;

// ---------------------------------------------------------------- public API

pub fn enabled() -> bool {
    std::env::var("CUTE3D_PROPS").is_ok() || char_mode()
}

fn char_mode() -> bool {
    std::env::var("CUTE3D_CHAR").is_ok()
}

// The props scene: no engine geometry, the camera the reference frame uses.
// A zero-radius circle keeps the renderer's shared vertex buffer non-empty (an empty
// scene would create a 0-byte buffer and wgpu refuses to bind it); it draws nothing.
pub fn scene() -> crate::Scene {
    let mut b = crate::Builder::new();
    b.circle(0.0, 0x000000, Vec3::ZERO, Vec3::ZERO);
    let (cam_pos, cam_look) = if char_mode() {
        (Vec3::new(0.0, 1.7, 4.6), Vec3::new(0.0, 0.95, 0.0))
    } else {
        (Vec3::new(0.0, 9.5, 17.0), Vec3::new(0.0, 0.2, 0.0))
    };
    crate::Scene { nodes: b.nodes, cam_pos, cam_look, fov_deg: 40.0, roll: 0.0, actor_map: Vec::new(), walk_limbs: Vec::new() }
}

// extras.js KENNEY, in order
pub const KENNEY: [&str; 15] = [
    "gravestone-decorative",
    "fence",
    "candle-multiple",
    "crypt",
    "lantern-candle",
    "coffin-old",
    "tree-oak",
    "tree-pine",
    "rock-large",
    "campfire-logs",
    "mushroom-red",
    "table",
    "chair",
    "bookcaseopen",
    "lamp",
];

impl Props {
    pub fn load(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        globals_layout: &wgpu::BindGroupLayout,
        obj_layout: &wgpu::BindGroupLayout,
    ) -> Props {
        let root = assets_root();
        let tex_layout = tex_bind_layout(device);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("prop-smp"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        // one white texel stands in for materials with no base-colour texture
        let white = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("white"),
                size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &[255u8, 255, 255, 255],
        );
        let white_view = white.create_view(&wgpu::TextureViewDescriptor::default());

        let mut items = Vec::new();
        let mut windows: Vec<Option<(usize, usize)>> = Vec::new();
        let mut names = Vec::new();
        let ctx = Ctx { device, queue, obj_layout, tex_layout: &tex_layout, sampler: &sampler, white: &white_view };

        // the engine's floor slab: box(30, 0.2, 30, 0xf3e5c8) at y = -0.1
        {
            let (v, uvs, i) = box_mesh(30.0, 0.2, 30.0);
            let m = Mat4::from_translation(Vec3::new(0.0, -0.1, 0.0));
            items.push(ctx.item(&v, &uvs, &[], &[], &[], &i, m, srgb_to_linear(0xf3e5c8), 0.85, true, None, Vec3::ZERO, 0.0));
            names.push("floor".to_string());
        }

        // The props to build: the film file's list when it names any, otherwise the reference
        // scene's grid of all fifteen (5 columns x 3 rows, spacing 1.95). Naming props in the file
        // means exactly those, so a film gets the props it asked for rather than the whole set.
        let dx: f32 = std::env::var("CUTE3D_PROP_DX").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let wanted: Vec<(String, f32, f32, f32, Option<(usize, usize)>)> = if char_mode() {
            Vec::new()
        } else if let Some(list) = crate::FILM_PROPS.get() {
            list.clone()
        } else {
            KENNEY.iter().enumerate().map(|(k, name)| {
                let col = (k % 5) as f32;
                let row = (k / 5) as f32;
                (name.to_string(), (col - 2.0) * 1.95 + dx, (row - 1.0) * 1.95, 0.0, None)
            }).collect()
        };
        for (name, px, pz, rot, window) in wanted.iter() {
            let name = name.as_str();
            let path = format!("{root}/kenney/{name}.glb");
            let g = match Glb::load(&path) {
                Ok(g) => g,
                Err(e) => {
                    eprintln!("props: {e}");
                    continue;
                }
            };
            let mut parts = Vec::new();
            for n in g.json.a("scenes", 0).get("nodes").map(|v| v.arr()).unwrap_or(&[]) {
                collect(&g, n.num() as usize, Mat4::IDENTITY, true, &mut parts);
            }
            let at = Vec3::new(*px, 0.0, *pz);
            let q = Quat::from_rotation_y(*rot);
            let m = Mat4::from_scale_rotation_translation(Vec3::ONE, q, at);
            for p in &parts {
                items.push(ctx.item(&p.v, &p.uv, &p.js, &p.ws, &[], &p.i, m, p.color, p.rough, true, p.tex.as_deref(), p.emissive, p.metal));
                names.push(format!("{name}#{}", names.len()));
                windows.push(*window);
            }
        }

        // kaykitCharacter: the rigged character, bind pose for now (vertices as authored);
        // skinning and the 95 clips come next.
        if char_mode() {
            let path = format!("{root}/kaykit/Skeleton_Warrior.glb");
            match Glb::load(&path) {
                Ok(g) => {
                    let mut parts = Vec::new();
                    for n in g.json.a("scenes", 0).get("nodes").map(|v| v.arr()).unwrap_or(&[]) {
                        collect(&g, n.num() as usize, Mat4::IDENTITY, false, &mut parts);
                    }
                    let clip = std::env::var("CUTE3D_CLIP").ok();
                    let t: f32 = std::env::var("CUTE3D_CLIP_T").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
                    let (jm, world) = skin_joint_matrices(&g, clip.as_deref(), t);
                    eprintln!("props: kaykit {} parts ({} skinned), {} joints, clip {:?} at t={}",
                        parts.len(), parts.iter().filter(|p| p.skinned).count(), jm.len(), clip, t);
                    for p in &parts {
                        // a skinned part is posed by the joint matrices; an unskinned part
                        // inside the rig (the helmet) rides its own node's animated world matrix
                        let (model, jms) = if p.skinned {
                            (Mat4::IDENTITY, &jm[..])
                        } else {
                            (world.get(p.node).copied().unwrap_or(Mat4::IDENTITY), &[][..])
                        };
                        items.push(ctx.item(&p.v, &p.uv, &p.js, &p.ws, jms, &p.i, model, p.color, p.rough, true, p.tex.as_deref(), p.emissive, p.metal));
                        names.push(format!("kaykit#{}{}", names.len(), if p.skinned { "" } else { " static" }));
                    }
                }
                Err(e) => eprintln!("props: {e}"),
            }
        }
        let pipe = make_pipeline(device, globals_layout, &tex_layout);
        eprintln!("props: {} items, {} names", items.len(), names.len());
        Props { items, pipe, names, windows, frame: 0 }
    }

    pub fn names(&self) -> &[String] {
        &self.names
    }

    pub fn draw<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, globals: &'a wgpu::BindGroup) {
        for (i, it) in self.items.iter().enumerate() {
            if let Some(Some((a, b))) = self.windows.get(i) {
                if self.frame < *a || self.frame >= *b { continue; }
            }
            pass.set_pipeline(&self.pipe);
            pass.set_bind_group(0, globals, &[]);
            pass.set_vertex_buffer(0, it.vbuf.slice(..));
            pass.set_vertex_buffer(1, it.uvbuf.slice(..));
            pass.set_vertex_buffer(2, it.jvbuf.slice(..));
            pass.set_vertex_buffer(3, it.wvbuf.slice(..));
            pass.set_index_buffer(it.ibuf.slice(..), wgpu::IndexFormat::Uint32);
            pass.set_bind_group(1, &it.bg_tex, &[]);
            pass.draw_indexed(0..it.count, 0, 0..1);
        }
    }

    pub fn draw_shadow<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, pipe: &'a wgpu::RenderPipeline, globals: &'a wgpu::BindGroup) {
        for (i, it) in self.items.iter().enumerate() {
            if !it.casts || std::env::var("CUTE3D_PROP_NOCAST").is_ok() {
                continue;
            }
            if let Some(Some((a, b))) = self.windows.get(i) {
                if self.frame < *a || self.frame >= *b { continue; }
            }
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, globals, &[]);
            pass.set_vertex_buffer(0, it.vbuf.slice(..));
            pass.set_index_buffer(it.ibuf.slice(..), wgpu::IndexFormat::Uint32);
            pass.set_bind_group(1, &it.bg_shadow, &[]);
            pass.draw_indexed(0..it.count, 0, 0..1);
        }
    }
}

fn tex_bind_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("prop-obj-tex"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
        ],
    })
}

// Everything one draw needs at build time.
struct Ctx<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    obj_layout: &'a wgpu::BindGroupLayout,
    tex_layout: &'a wgpu::BindGroupLayout,
    sampler: &'a wgpu::Sampler,
    white: &'a wgpu::TextureView,
}

impl<'a> Ctx<'a> {
    fn item(
        &self,
        v: &[PVtx],
        uv: &[[f32; 2]],
        js: &[[f32; 4]],
        ws: &[[f32; 4]],
        joint_mats: &[Mat4],
        i: &[u32],
        model: Mat4,
        color: Vec3,
        rough: f32,
        casts: bool,
        tex: Option<&[u8]>,
        emissive: Vec3,
        metal: f32,
    ) -> Item {
        let vbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("prop-verts"),
            contents: bytemuck::cast_slice(v),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let ibuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("prop-idx"),
            contents: bytemuck::cast_slice(i),
            usage: wgpu::BufferUsages::INDEX,
        });
        let uvbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("prop-uv"),
            contents: bytemuck::cast_slice(uv),
            usage: wgpu::BufferUsages::VERTEX,
        });
        // skin attributes: zero weights mean "draw as authored", which is what every
        // unskinned prop gets
        let nv = v.len();
        let zj = vec![[0.0f32; 4]; nv];
        let zw = vec![[0.0f32; 4]; nv];
        let jvbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("prop-joints"),
            contents: bytemuck::cast_slice(if js.len() == nv { js } else { &zj }),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let wvbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("prop-weights"),
            contents: bytemuck::cast_slice(if ws.len() == nv { ws } else { &zw }),
            usage: wgpu::BufferUsages::VERTEX,
        });
        // joint matrices: 41 slots, padded with identity
        const JOINTS: usize = 41;
        let mut jm = vec![Mat4::IDENTITY; JOINTS];
        for (k, m) in joint_mats.iter().take(JOINTS).enumerate() {
            jm[k] = *m;
        }
        let mut jdata = [0u8; JOINTS * 64];
        for (k, m) in jm.iter().enumerate() {
            jdata[k * 64..k * 64 + 64].copy_from_slice(bytemuck::cast_slice(&m.to_cols_array()));
        }
        let jbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("prop-jointmats"),
            contents: &jdata,
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let nm = Mat3::from_mat4(model).inverse().transpose();
        let u = PObj {
            model: model.to_cols_array_2d(),
            normal_mat: Mat4::from_mat3(nm).to_cols_array_2d(),
            albedo: [color.x, color.y, color.z, 1.0],
            rough,
            _gap: [0.0; 3],
            // the WGSL Obj's pad vec3 carries emissive, at offset 160
            emissive: [emissive.x, emissive.y, emissive.z],
            metal,
        };
        let ob = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("prop-obj"),
            contents: bytemuck::bytes_of(&u),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bg_shadow = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("prop-obj-bg"),
            layout: self.obj_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: ob.as_entire_binding() }],
        });

        // base colour texture: the file's own pixels, sRGB format so the sampler
        // decodes exactly as three's SRGBColorSpace does
        let owned;
        let view = match tex.and_then(decode_rgba) {
            Some((w, h, px)) => {
                let (data, levels) = mip_chain(w, h, &px);
                let t = self.device.create_texture_with_data(
                    self.queue,
                    &wgpu::TextureDescriptor {
                        label: Some("prop-tex"),
                        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                        mip_level_count: levels,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Rgba8UnormSrgb,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                        view_formats: &[],
                    },
                    wgpu::util::TextureDataOrder::LayerMajor,
                    &data,
                );
                owned = t;
                owned.create_view(&wgpu::TextureViewDescriptor::default())
            }
            None => self.white.clone(),
        };
        let bg_tex = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("prop-tex-bg"),
            layout: self.tex_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ob.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(self.sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: jbuf.as_entire_binding() },
            ],
        });
        Item { vbuf, uvbuf, jvbuf, wvbuf, ibuf, count: i.len() as u32, bg_shadow, bg_tex, casts }
    }
}

// Box-filtered mip chain. glTF's sampler asks for LINEAR_MIPMAP_LINEAR; without mips the
// minified texels sample a single level and read brighter and noisier than the engine's.
fn mip_chain(w: u32, h: u32, px: &[u8]) -> (Vec<u8>, u32) {
    let mut all: Vec<u8> = px.to_vec();
    let (mut cw, mut ch) = (w, h);
    let mut count = 1u32;
    while cw > 1 || ch > 1 {
        let nw = (cw / 2).max(1);
        let nh = (ch / 2).max(1);
        let src_off = all.len() - (cw * ch * 4) as usize;
        let mut dst = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            for x in 0..nw {
                let mut acc = [0u32; 4];
                let mut n = 0u32;
                for dy in 0..2 {
                    for dx in 0..2 {
                        let sx = (x * 2 + dx).min(cw - 1);
                        let sy = (y * 2 + dy).min(ch - 1);
                        let i = src_off + ((sy * cw + sx) * 4) as usize;
                        for c in 0..4 {
                            acc[c] += all[i + c] as u32;
                        }
                        n += 1;
                    }
                }
                let o = ((y * nw + x) * 4) as usize;
                for c in 0..4 {
                    dst[o + c] = (acc[c] / n) as u8;
                }
            }
        }
        all.extend_from_slice(&dst);
        cw = nw;
        ch = nh;
        count += 1;
    }
    (all, count)
}

fn decode_rgba(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some((w, h, img.into_raw()))
}

fn make_pipeline(device: &wgpu::Device, globals_layout: &wgpu::BindGroupLayout, tex_layout: &wgpu::BindGroupLayout) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("props"),
        source: wgpu::ShaderSource::Wgsl(WGSL_PROPS.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("props-layout"),
        bind_group_layouts: &[globals_layout, tex_layout],
        push_constant_ranges: &[],
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("props-pipe"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs"),
            buffers: &[
                wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<PVtx>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
                    ],
                },
                // UVs ride in their own buffer so the renderer's shadow pipeline, which
                // declares only buffer 0, reads the same 24-byte vertex layout it does
                // for its own meshes.
                wgpu::VertexBufferLayout {
                    array_stride: 8,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 0, shader_location: 2 }],
                },
                wgpu::VertexBufferLayout {
                    array_stride: 16,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 0, shader_location: 3 }],
                },
                wgpu::VertexBufferLayout {
                    array_stride: 16,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 0, shader_location: 4 }],
                },
            ],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba8Unorm, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState { cull_mode: Some(wgpu::Face::Back), front_face: wgpu::FrontFace::Ccw, ..Default::default() },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState { count: crate::msaa_count(), mask: !0, alpha_to_coverage_enabled: false },
        multiview: None,
        cache: None,
    })
}
