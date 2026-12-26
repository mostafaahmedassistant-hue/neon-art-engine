//! extras.js `texturedMat()` (ambientCG wood/stone PBR) and blocky.js `sign()`, in Rust.
//!
//! `texturedMat(kind, repeat)` is a three `MeshStandardMaterial`: albedo map (sRGB),
//! tangent-space normal map, roughness map (green channel) and `roughness: 1`,
//! metalness 0. `sign(text, w, h)` is a 1024-wide canvas texture (cream field, Poppins
//! 800 centred, shrinking to 92% of the width) on an unlit `MeshBasicMaterial` plane.
//!
//! Both are drawn by their own pipeline (like `props.rs`) so the shared scene graph and
//! shader in `main.rs` stay untouched: one `mod` line, one call site per pass.
//!
//!     CUTE3D_BLOCKY=1 CUTE3D_TEX=1  -> textured floor + stone panel + sign (one frame)
//!     CUTE3D_BLOCKY=1 CUTE3D_SIGN=1 -> the sign alone on the sky
use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Quat, Vec3};
use wgpu::util::DeviceExt;

const PI: f32 = 3.14159265;

/// The layouts this scene knows how to build. A film file selects one with `texture <name>`;
/// with no line the first entry (the full reference layout) is what renders.
pub const LAYOUTS: [&str; 4] = ["reference", "lambert", "nomip", "sign"];

/// The layout a film file asked for, set once after the file is read.
pub static LAYOUT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

fn layout() -> usize {
    *LAYOUT.get().unwrap_or(&0)
}

pub fn enabled() -> bool {
    std::env::var("CUTE3D_TEX").is_ok() || sign_only() || LAYOUT.get().is_some()
}

fn lambert_only() -> bool {
    layout() == 1 || std::env::var("CUTE3D_TEX_LAMBERT").is_ok()
}

fn no_mips() -> bool {
    layout() == 2 || std::env::var("CUTE3D_TEX_NOMIP").is_ok()
}

fn sign_only() -> bool {
    layout() == 3 || std::env::var("CUTE3D_SIGN").is_ok()
}

fn assets_root() -> String {
    std::env::var("CUTE3D_ASSETS").unwrap_or_else(|_| "/workspace/engine/cute3d-engine/assets".into())
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct TVtx {
    pos: [f32; 3],
    nrm: [f32; 3],
}

// three's PlaneGeometry(w, h): four corners in the XY plane facing +z, uv (0,1)..(1,0),
// indices [0,2,1, 2,3,1]. Copied so a textured quad lands on the same pixels as the
// engine's, not merely on the same surface.
fn plane_mesh(w: f32, h: f32) -> (Vec<TVtx>, Vec<[f32; 2]>, Vec<u32>) {
    let (x, y) = (w * 0.5, h * 0.5);
    let n = [0.0, 0.0, 1.0];
    let v = vec![
        TVtx { pos: [-x, y, 0.0], nrm: n },
        TVtx { pos: [x, y, 0.0], nrm: n },
        TVtx { pos: [-x, -y, 0.0], nrm: n },
        TVtx { pos: [x, -y, 0.0], nrm: n },
    ];
    let uv = vec![[0.0, 1.0], [1.0, 1.0], [0.0, 0.0], [1.0, 0.0]];
    (v, uv, vec![0, 2, 1, 2, 3, 1])
}

// The renderer's Globals block, byte for byte, so `globals_layout` from main.rs binds here.
// `kind` in Obj selects the material: 0 = texturedMat (MeshStandardMaterial),
// 1 = sign (MeshBasicMaterial, unlit).
const WGSL_TEX: &str = r#"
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

struct Obj { model: mat4x4<f32>, nrm: mat4x4<f32>, albedo: vec4<f32>, rough: vec4<f32> };
@group(1) @binding(0) var<uniform> O: Obj;
@group(1) @binding(1) var map_tex: texture_2d<f32>;
@group(1) @binding(2) var nrm_tex: texture_2d<f32>;
@group(1) @binding(3) var rgh_tex: texture_2d<f32>;
@group(1) @binding(4) var tex_smp: sampler;

struct VOut {
  @builtin(position) clip: vec4<f32>,
  @location(0) world: vec3<f32>,
  @location(1) nrm: vec3<f32>,
  @location(2) light_clip: vec4<f32>,
  @location(3) uv: vec2<f32>,
};

@vertex
fn vs(@location(0) pos: vec3<f32>, @location(1) nrm: vec3<f32>, @location(2) uv: vec2<f32>) -> VOut {
  var o: VOut;
  let wp = O.model * vec4<f32>(pos, 1.0);
  o.world = wp.xyz;
  o.clip = G.view_proj * wp;
  o.nrm = normalize((O.nrm * vec4<f32>(nrm, 0.0)).xyz);
  o.light_clip = G.light_view_proj * wp;
  o.uv = uv;
  return o;
}

const PI: f32 = 3.14159265;
const MIN_ROUGH: f32 = 0.0525;

fn srgb(x: vec3<f32>) -> vec3<f32> {
  return select(1.055 * pow(x, vec3<f32>(1.0/2.4)) - 0.055, x * 12.92, x <= vec3<f32>(0.0031308));
}

// three's NeutralToneMapping, line for line (the mix weight belongs on the second term).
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

// three's BRDF_GGX as the engine's own three defines it (D_GGX / V_GGX_SmithCorrelated /
// F_Schlick with f90 = 1): alpha = roughness^2, a2 = alpha^2, and the Smith term under a
// square root. Getting the squaring or the sqrt wrong reads as a few units of missing
// specular on every lit textured surface.
fn brdf_ggx(l: vec3<f32>, v: vec3<f32>, n: vec3<f32>, f0: vec3<f32>, rough: f32) -> vec3<f32> {
  let alpha = rough * rough;
  let a2 = alpha * alpha;
  let h = normalize(l + v);
  let dot_nl = saturate(dot(n, l));
  let dot_nv = saturate(dot(n, v));
  let dot_nh = saturate(dot(n, h));
  let dot_vh = saturate(dot(v, h));
  let denom = dot_nh * dot_nh * (a2 - 1.0) + 1.0;
  let d = (1.0 / PI) * a2 / (denom * denom + 1e-7);
  let gv = dot_nl * sqrt(a2 + (1.0 - a2) * dot_nv * dot_nv);
  let gl = dot_nv * sqrt(a2 + (1.0 - a2) * dot_nl * dot_nl);
  let vis = 0.5 / max(gv + gl, 1e-7);
  let fresnel = exp2((-5.55473 * dot_vh - 6.98316) * dot_vh);
  let f = f0 * (1.0 - fresnel) + vec3<f32>(fresnel);
  return f * (d * vis);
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

// three's getTangentFrame: the tangent frame from screen-space UV and position
// derivatives, because PlaneGeometry carries no tangent attribute.
fn tangent_frame(world: vec3<f32>, uv: vec2<f32>, n: vec3<f32>) -> mat3x3<f32> {
  let q0 = dpdx(world);
  let q1 = dpdy(world);
  let st0 = dpdx(uv);
  let st1 = dpdy(uv);
  let q1perp = cross(q1, n);
  let q0perp = cross(n, q0);
  let t = q1perp * st0.x + q0perp * st1.x;
  let b = q1perp * st0.y + q0perp * st1.y;
  let det = max(dot(t, t), dot(b, b));
  var scale = 0.0;
  if (det > 0.0) { scale = inverseSqrt(det); }
  return mat3x3<f32>(t * scale, b * scale, n);
}

@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
  let map = textureSample(map_tex, tex_smp, i.uv).rgb * O.albedo.rgb;
  // MeshBasicMaterial: the map straight out, then the renderer's tone map and encode.
  if (O.rough.y > 0.5) {
    return vec4<f32>(srgb(neutral(map * G.exposure)), 1.0);
  }
  var n = normalize(i.nrm);
  let v = normalize(G.cam_pos.xyz - i.world);
  if (dot(n, v) < -0.35) { n = -n; }
  let nt = textureSample(nrm_tex, tex_smp, i.uv).xyz * 2.0 - 1.0;
  let tbn = tangent_frame(i.world, i.uv, n);
  let nt2 = vec2<f32>(nt.x, nt.y);
  n = normalize(tbn * vec3<f32>(nt2, sqrt(max(0.0, 1.0 - dot(nt2, nt2)))));
  let rough = clamp(textureSample(rgh_tex, tex_smp, i.uv).g * O.rough.x, MIN_ROUGH, 1.0);
  let f0 = vec3<f32>(0.04);
  // diagnostic: CUTE3D_TEX_LAMBERT clears the specular lobes so a Lambert frame from
  // the engine can be compared term for term
  let spec = select(1.0, 0.0, O.rough.z > 0.5);
  // hemisphere irradiance -> BRDF_Lambert, exactly as blocky's Lambert path does it
  let ht = 0.5 * n.y + 0.5;
  let hemi = mix(G.ground.rgb, G.sky.rgb, ht) * G.sky.a;
  var c = map * hemi / PI;

  let l0 = normalize(-G.sun_dir.xyz);
  let ndl0 = max(dot(n, l0), 0.0);
  var sh = 1.0;
  if (G.pad.z < 0.5) { sh = shadow_factor(i.world, ndl0); }
  let irr0 = G.sun_col.rgb * G.sun_col.a * ndl0 * sh;
  c = c + irr0 * (map / PI + spec * brdf_ggx(l0, v, n, f0, rough));

  let l1 = normalize(-G.fill_dir.xyz);
  let ndl1 = max(dot(n, l1), 0.0);
  let irr1 = G.fill_col.rgb * G.fill_col.a * ndl1;
  c = c + irr1 * (map / PI + spec * brdf_ggx(l1, v, n, f0, rough));

  return vec4<f32>(srgb(neutral(c * G.exposure)), 1.0);
}
"#;

// ---------------------------------------------------------------- the sign canvas

/// blocky.js `sign()` draws into a 1024-wide canvas. Chrome's `textBaseline='middle'`
/// puts the baseline `0.25em` below the requested y (measured in this box's Chrome with
/// Poppins 800: ink rows 158..299 alphabetic vs 208..349 middle at 200px, i.e. 50px =
/// 0.25em), and the text shrinks to 92% of the canvas width before it clips.
const MIDDLE_BASELINE_EM: f32 = 0.25;
const CANVAS_W: usize = 1024;

struct Canvas {
    w: usize,
    h: usize,
    px: Vec<u8>, // RGBA8, sRGB bytes, row 0 = top
}

impl Canvas {
    fn fill(&mut self, c: [u8; 3]) {
        for p in self.px.chunks_mut(4) {
            p[0] = c[0];
            p[1] = c[1];
            p[2] = c[2];
            p[3] = 255;
        }
    }
    fn blend(&mut self, x: i32, y: i32, c: [u8; 3], a: f32) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 || a <= 0.0 {
            return;
        }
        let i = (y as usize * self.w + x as usize) * 4;
        for k in 0..3 {
            let d = self.px[i + k] as f32;
            self.px[i + k] = (c[k] as f32 * a + d * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// The engine's sign texture, pixel for pixel: cream field, Poppins 800, centred on
/// (512, h/2), shrinking to fit 92% of the width.
fn sign_canvas(text: &str, w: f32, h: f32) -> Canvas {
    let ch = ((CANVAS_W as f32 * h / w).round() as usize).max(8);
    let mut cv = Canvas { w: CANVAS_W, h: ch, px: vec![0; CANVAS_W * ch * 4] };
    cv.fill([0xef, 0xe4, 0xc8]);

    let shaped = cute3d_text::Font::from_bytes(cute3d_text::POPPINS_800.to_vec())
        .expect("vendored Poppins must parse");
    let due = fontdue::Font::from_bytes(
        cute3d_text::POPPINS_800,
        fontdue::FontSettings::default(),
    )
    .expect("vendored Poppins must parse");

    // measureText: the shaped advance width, which is what the browser measures
    let measure = |size: f32| -> f32 { shaped.shape(text, size).iter().map(|g| g.advance).sum() };
    let mut px = ch as f32 * 0.68;
    let m = measure(px);
    if m > CANVAS_W as f32 * 0.92 {
        px *= (CANVAS_W as f32 * 0.92) / m;
    }

    let glyphs = shaped.shape(text, px);
    let total: f32 = glyphs.iter().map(|g| g.advance).sum();
    let mut pen = CANVAS_W as f32 * 0.5 - total * 0.5;
    let baseline = ch as f32 * 0.5 + MIDDLE_BASELINE_EM * px;
    let ink = [0x3b, 0x2f, 0x22];
    for g in &glyphs {
        let (met, bitmap) = due.rasterize_indexed(g.id, px);
        let gx = pen + g.x_offset + met.xmin as f32;
        // fontdue's ymin is the bottom of the bitmap above the baseline, positive up
        let gy = baseline - g.y_offset - (met.ymin + met.height as i32) as f32;
        for row in 0..met.height {
            for col in 0..met.width {
                let a = bitmap[row * met.width + col] as f32 / 255.0;
                cv.blend(gx as i32 + col as i32, gy as i32 + row as i32, ink, a);
            }
        }
        pen += g.advance;
    }
    cv
}

// ---------------------------------------------------------------- GPU side

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ObjU {
    model: [[f32; 4]; 4],
    normal_mat: [[f32; 4]; 4],
    albedo: [f32; 4],
    /// x = roughness factor (three's `roughness: 1`), y = material kind (0 standard, 1 unlit)
    rough: [f32; 4],
    /// main.rs's Obj is 176 bytes (its `pad: vec3` is 16-aligned); the shadow pipeline's
    /// group 1 is that layout, so this buffer carries the same size for both pipelines.
    _tail: [f32; 4],
}

struct Item {
    vbuf: wgpu::Buffer,
    uvbuf: wgpu::Buffer,
    ibuf: wgpu::Buffer,
    count: u32,
    bg: wgpu::BindGroup,
    bg_shadow: wgpu::BindGroup,
    casts: bool,
}

pub struct Textures {
    items: Vec<Item>,
    pipe: wgpu::RenderPipeline,
}

/// Box-filtered mip chain: three generates mipmaps for a TextureLoader texture and
/// samples LINEAR_MIPMAP_LINEAR, so the minified floor reads the average, not one level.
fn mip_chain(w: u32, h: u32, px: &[u8]) -> (Vec<u8>, u32) {
    let mut all: Vec<u8> = px.to_vec();
    let (mut cw, mut ch) = (w, h);
    let mut levels = 1u32;
    while cw > 1 || ch > 1 {
        let nw = (cw / 2).max(1);
        let nh = (ch / 2).max(1);
        let off = all.len() - (cw * ch * 4) as usize;
        let mut dst = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let mut acc = 0u32;
                    let mut n = 0u32;
                    for dy in 0..2u32 {
                        for dx in 0..2u32 {
                            let sx = (x * 2 + dx).min(cw - 1);
                            let sy = (y * 2 + dy).min(ch - 1);
                            acc += all[off + ((sy * cw + sx) * 4 + c) as usize] as u32;
                            n += 1;
                        }
                    }
                    dst[((y * nw + x) * 4 + c) as usize] = (acc / n) as u8;
                }
            }
        }
        all.extend_from_slice(&dst);
        cw = nw;
        ch = nh;
        levels += 1;
    }
    (all, levels)
}

fn decode(path: &str) -> Option<(u32, u32, Vec<u8>)> {
    let bytes = std::fs::read(path).ok()?;
    let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some((w, h, img.into_raw()))
}

/// three uploads every texture with `flipY: true` by default, so v = 0 is the image's
/// bottom row. Reverse the rows here and both the canvas sign and the JPGs land the way
/// the engine's do.
fn flip_rows(w: u32, h: u32, px: &[u8]) -> Vec<u8> {
    let stride = (w * 4) as usize;
    let mut out = vec![0u8; px.len()];
    for y in 0..h as usize {
        let src = y * stride;
        let dst = ((h as usize - 1 - y)) * stride;
        out[dst..dst + stride].copy_from_slice(&px[src..src + stride]);
    }
    out
}

fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    path: Option<&str>,
    srgb: bool,
    fallback: [u8; 4],
) -> wgpu::TextureView {
    let fmt = if srgb { wgpu::TextureFormat::Rgba8UnormSrgb } else { wgpu::TextureFormat::Rgba8Unorm };
    let (w, h, px, levels) = match path.and_then(decode) {
        Some((w, h, px)) => {
            let flipped = flip_rows(w, h, &px);
            if label == "tex-map" {
                if let Ok(dest) = std::env::var("CUTE3D_TEX_DUMP") {
                    let _ = std::fs::write(&dest, &flipped);
                    eprintln!("textures: dumped decoded albedo {w}x{h} to {dest}");
                }
            }
            if no_mips() {
                (w, h, flipped, 1u32)
            } else {
                let (data, levels) = mip_chain(w, h, &flipped);
                (w, h, data, levels)
            }
        }
        None => (1u32, 1u32, fallback.to_vec(), 1u32),
    };
    let t = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: fmt,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &px,
    );
    t.create_view(&wgpu::TextureViewDescriptor::default())
}

fn upload_canvas(device: &wgpu::Device, queue: &wgpu::Queue, c: &Canvas) -> wgpu::TextureView {
    let (data, levels) = mip_chain(c.w as u32, c.h as u32, &flip_rows(c.w as u32, c.h as u32, &c.px));
    let t = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("sign-canvas"),
            size: wgpu::Extent3d { width: c.w as u32, height: c.h as u32, depth_or_array_layers: 1 },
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
    t.create_view(&wgpu::TextureViewDescriptor::default())
}

fn tex_obj_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let tex = |b: u32| wgpu::BindGroupLayoutEntry {
        binding: b,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("tex-obj"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            tex(1),
            tex(2),
            tex(3),
            wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

fn pipeline(device: &wgpu::Device, globals_layout: &wgpu::BindGroupLayout, lay: &wgpu::BindGroupLayout) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("textures"),
        source: wgpu::ShaderSource::Wgsl(WGSL_TEX.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("tex-layout"),
        bind_group_layouts: &[globals_layout, lay],
        push_constant_ranges: &[],
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("tex-pipe"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs"),
            buffers: &[
                wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<TVtx>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
                    ],
                },
                // UVs ride in their own buffer, so the renderer's shadow pipeline (buffer 0
                // only) can draw the same vertices.
                wgpu::VertexBufferLayout {
                    array_stride: 8,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 0, shader_location: 2 }],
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
        // a sign is a plane seen from one side; the panel and floor are single-sided too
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

struct Mats {
    map: Option<String>,
    nrm: Option<String>,
    rgh: Option<String>,
    rough: f32,
    kind: f32,
}

impl Textures {
    pub fn load(device: &wgpu::Device, queue: &wgpu::Queue, globals_layout: &wgpu::BindGroupLayout, obj_layout: &wgpu::BindGroupLayout) -> Textures {
        let root = assets_root();
        let lay = tex_obj_layout(device);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("tex-smp"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: if no_mips() { wgpu::FilterMode::Nearest } else { wgpu::FilterMode::Linear },
            ..Default::default()
        });
        let white = upload(device, queue, "tex-white", None, true, [255, 255, 255, 255]);
        let flat_n = upload(device, queue, "tex-flat-n", None, false, [128, 128, 255, 255]);
        let flat_r = upload(device, queue, "tex-flat-r", None, false, [255, 255, 255, 255]);

        let mut items = Vec::new();
        let mut push = |w: f32, h: f32, model: Mat4, repeat: f32, m: Mats, casts: bool, canvas: Option<&Canvas>| {
            let (v, mut uv, i) = plane_mesh(w, h);
            for t in uv.iter_mut() {
                t[0] *= repeat;
                t[1] *= repeat;
            }
            let map_view = match canvas {
                Some(c) => upload_canvas(device, queue, c),
                None => match &m.map {
                    Some(p) => upload(device, queue, "tex-map", Some(&format!("{root}/textures/{p}")), true, [255, 255, 255, 255]),
                    None => white.clone(),
                },
            };
            let nrm_view = match &m.nrm {
                Some(p) => upload(device, queue, "tex-nrm", Some(&format!("{root}/textures/{p}")), false, [128, 128, 255, 255]),
                None => flat_n.clone(),
            };
            let rgh_view = match &m.rgh {
                Some(p) => upload(device, queue, "tex-rgh", Some(&format!("{root}/textures/{p}")), false, [255, 255, 255, 255]),
                None => flat_r.clone(),
            };
            let nm = Mat3::from_mat4(model).inverse().transpose();
            let u = ObjU {
                model: model.to_cols_array_2d(),
                normal_mat: Mat4::from_mat3(nm).to_cols_array_2d(),
                albedo: [1.0, 1.0, 1.0, 1.0],
                rough: [m.rough, m.kind, if lambert_only() { 1.0 } else { 0.0 }, 0.0],
                _tail: [0.0; 4],
            };
            let ob = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("tex-obj"),
                contents: bytemuck::bytes_of(&u),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            // the shadow pipeline's group 1 is main.rs's uniform-only object layout
            let bg_shadow = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("tex-bg-shadow"),
                layout: obj_layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: ob.as_entire_binding() }],
            });
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("tex-bg"),
                layout: &lay,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ob.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&map_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&nrm_view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&rgh_view) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&sampler) },
                ],
            });
            items.push(Item {
                vbuf: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("tex-verts"),
                    contents: bytemuck::cast_slice(&v),
                    usage: wgpu::BufferUsages::VERTEX,
                }),
                uvbuf: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("tex-uv"),
                    contents: bytemuck::cast_slice(&uv),
                    usage: wgpu::BufferUsages::VERTEX,
                }),
                ibuf: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("tex-idx"),
                    contents: bytemuck::cast_slice(&i),
                    usage: wgpu::BufferUsages::INDEX,
                }),
                count: i.len() as u32,
                bg,
                bg_shadow,
                casts,
            });
        };

        if !sign_only() {
            push(
                30.0,
                30.0,
                Mat4::from_rotation_x(-PI * 0.5),
                4.0,
                Mats { map: Some("wood-color.jpg".into()), nrm: Some("wood-normal.jpg".into()), rgh: Some("wood-rough.jpg".into()), rough: 1.0, kind: 0.0 },
                false,
                None,
            );
            push(
                2.6,
                2.6,
                Mat4::from_translation(Vec3::new(0.0, 1.3, 0.0)) * Mat4::from_rotation_x(-0.35),
                1.0,
                Mats { map: Some("stone-color.jpg".into()), nrm: Some("stone-normal.jpg".into()), rgh: Some("stone-rough.jpg".into()), rough: 1.0, kind: 0.0 },
                true,
                None,
            );
        }
        let sg = sign_canvas("WELCOME HOME", 2.4, 0.8);
        push(
            2.4,
            0.8,
            Mat4::from_translation(Vec3::new(0.0, 2.75, 0.35)),
            1.0,
            Mats { map: None, nrm: None, rgh: None, rough: 1.0, kind: 1.0 },
            false,
            Some(&sg),
        );

        let pipe = pipeline(device, globals_layout, &lay);
        eprintln!("textures: {} items (sign canvas {}x{})", items.len(), sg.w, sg.h);
        Textures { items, pipe }
    }

    pub fn draw<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, globals: &'a wgpu::BindGroup) {
        for it in &self.items {
            pass.set_pipeline(&self.pipe);
            pass.set_bind_group(0, globals, &[]);
            pass.set_vertex_buffer(0, it.vbuf.slice(..));
            pass.set_vertex_buffer(1, it.uvbuf.slice(..));
            pass.set_index_buffer(it.ibuf.slice(..), wgpu::IndexFormat::Uint32);
            pass.set_bind_group(1, &it.bg, &[]);
            pass.draw_indexed(0..it.count, 0, 0..1);
        }
    }

    pub fn draw_shadow<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, pipe: &'a wgpu::RenderPipeline, globals: &'a wgpu::BindGroup) {
        for it in &self.items {
            if !it.casts {
                continue;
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

pub fn scene() -> crate::Scene {
    let mut b = crate::Builder::new();
    // a zero-radius circle keeps the renderer's shared vertex buffer non-empty
    b.circle(0.0, 0x000000, Vec3::ZERO, Vec3::ZERO);
    crate::Scene {
        nodes: b.nodes,
        cam_pos: Vec3::new(0.0, 2.2, 6.4),
        cam_look: Vec3::new(0.0, 1.4, 0.0),
        fov_deg: 40.0,
        roll: 0.0,
        actor_map: Vec::new(),
        walk_limbs: Vec::new(),
    }
}
