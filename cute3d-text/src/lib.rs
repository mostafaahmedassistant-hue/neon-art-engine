//! cute3d-text: the text overlay of the cute3d story engine, in Rust.
//!
//! The JS engine draws the hook, caption and tag as DOM text over a WebGL
//! canvas. This crate draws the same strings, in the same face at the same
//! sizes and positions, with the same stroke and shadow stack, straight into a
//! pixel buffer, so an offscreen renderer needs no browser.
//!
//! ```no_run
//! use cute3d_text::{Font, cute3d_spec, render, gates, save_png};
//! let font = Font::from_bytes(cute3d_text::POPPINS_800.to_vec()).unwrap();
//! let spec = cute3d_spec(&font, 720, 1280, &["FOURTH KNOCK".into(), "SHE LIVED".into()],
//!                        Some("Tools proof"), Some("EverydayStory"), Some(2.244));
//! let out = render(&spec, &font);
//! save_png(&out.frame, "/tmp/overlay.png").unwrap();
//! ```

pub mod atlas;
pub mod font;
pub mod gates;
pub mod layout;
pub mod overlay;
pub mod raster;

pub use font::{FaceChoice, Font, ENGINE_FACE_CANDIDATES};
pub use gates::{evaluate, shorts_safe_zone, GateReport, RuleResult};
pub use overlay::{
    cute3d_spec, hook_transform, render, Item, ItemMetrics, OverlaySpec, Pill, Rect, Render,
    Renderer, Shadow, TextBlock, TextStyleFull, Transform,
};
pub use raster::{Frame, Rgba};

/// Poppins ExtraBold (SIL OFL 1.1), the face the engine vendors for blocky-mode
/// captions and signs. Also the fallback when no face from the engine's overlay
/// stack is installed (see `Font::engine_default`).
pub const POPPINS_800: &[u8] = include_bytes!("../fonts/poppins-800.ttf");

pub fn save_png(frame: &Frame, path: &str) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{path}: {e}"))?;
    let w = std::io::BufWriter::new(file);
    let mut enc = png::Encoder::new(w, frame.w as u32, frame.h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&frame.to_rgba8())
        .map_err(|e| e.to_string())?;
    Ok(())
}
