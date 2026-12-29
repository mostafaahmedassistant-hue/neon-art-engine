// Neon effects from assets2d/effects/neon: grey sprite sheets (OpenFX, MIT) coloured here.
// Each sheet is 6x4 frames of 384px; brightness is the strength of the light.
const FX_CELL: usize = 384;
pub struct Sheet { core: image::GrayImage, bloom: image::GrayImage }

fn load_sheet(name: &str) -> Result<std::sync::Arc<Sheet>, String> {
    thread_local! { static CACHE: std::cell::RefCell<std::collections::HashMap<String, std::sync::Arc<Sheet>>> = Default::default(); }
    if let Some(s) = CACHE.with(|c| c.borrow().get(name).cloned()) { return Ok(s); }
    let path = format!("assets2d/effects/neon/{name}.png");
    let core = image::open(&path).map_err(|e| format!("effect {name:?}: {path}: {e}"))?.to_luma8();
    if core.dimensions() != (6 * FX_CELL as u32, 4 * FX_CELL as u32) { return Err(format!("{path}: not a 6x4 sheet of {FX_CELL}px")); }
    let small = image::imageops::resize(&core, core.width() / 4, core.height() / 4, image::imageops::FilterType::Triangle);
    let bloom = image::imageops::blur(&small, 3.5);
    let s = std::sync::Arc::new(Sheet { core, bloom });
    CACHE.with(|c| c.borrow_mut().insert(name.to_string(), s.clone()));
    Ok(s)
}

/// Bilinear sample of one cell; u and v run 0..1 inside the cell.
fn cell_at(im: &image::GrayImage, side: usize, n: usize, u: f32, v: f32) -> f32 {
    let (ox, oy) = ((n % 6) * side, (n / 6) * side);
    let (x, y) = ((u * side as f32 - 0.5).clamp(0.0, side as f32 - 1.001), (v * side as f32 - 0.5).clamp(0.0, side as f32 - 1.001));
    let (x0, y0, fx, fy) = (x as usize, y as usize, x.fract(), y.fract());
    let p = |dx: usize, dy: usize| im.get_pixel((ox + x0 + dx) as u32, (oy + y0 + dy) as u32).0[0] as f32 / 255.0;
    (p(0, 0) * (1.0 - fx) + p(1, 0) * fx) * (1.0 - fy) + (p(0, 1) * (1.0 - fx) + p(1, 1) * fx) * fy
}

/// Add the effect as light: coloured body, white-hot centre, soft coloured halo.
fn draw_sheet(px: &mut [[f32; 3]], w: usize, h: usize, s: &Sheet, u: f32, centre: (f32, f32), size: f32, col: C, flip: bool) {
    let n = ((u * 24.0) as usize).min(23);
    let (x0, y0) = (centre.0 - size / 2.0, centre.1 - size / 2.0);
    for y in (y0.max(0.0) as usize)..((y0 + size).max(0.0) as usize).min(h) {
        for x in (x0.max(0.0) as usize)..((x0 + size).max(0.0) as usize).min(w) {
            let (mut a, b) = ((x as f32 + 0.5 - x0) / size, (y as f32 + 0.5 - y0) / size);
            if flip { a = 1.0 - a; }
            let i = cell_at(&s.core, FX_CELL, n, a, b);
            let g = cell_at(&s.bloom, FX_CELL / 4, n, a, b);
            if i < 0.004 && g < 0.004 { continue; }
            let white = i * i * i * i * 0.85;
            for k in 0..3 { px[y * w + x][k] += col[k] * (i.powf(1.15) * 1.15 + g * 0.9) + white; }
        }
    }
}
