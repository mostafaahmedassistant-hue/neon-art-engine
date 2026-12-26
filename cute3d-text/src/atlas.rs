//! Glyph atlas: every (glyph id, size, subpixel phase) is rasterised once at
//! `sub` times the device resolution and cached. The cache is a BTreeMap so
//! iteration order (and therefore output) never depends on hashing.

use crate::font::Font;
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Key {
    pub gid: u16,
    /// font size in 1/100 px, so the key is exact
    pub size_q: u32,
    /// subpixel phase of the pen position, 0..sub-1
    pub subx: u8,
    pub suby: u8,
}

#[derive(Clone, Debug)]
pub struct Cell {
    /// bitmap left edge relative to the pen origin, in hi-res px
    pub xmin: i32,
    /// bitmap top edge above the baseline (positive = up), in hi-res px
    pub top: i32,
    pub w: usize,
    pub h: usize,
    /// coverage, row 0 = top
    pub cov: Vec<u8>,
}

pub struct Atlas {
    pub sub: i32,
    cells: BTreeMap<Key, Cell>,
    pub rasterised: usize,
    pub reused: usize,
}

impl Atlas {
    pub fn new(sub: i32) -> Atlas {
        assert!(sub >= 1, "supersample factor must be >= 1");
        Atlas { sub, cells: BTreeMap::new(), rasterised: 0, reused: 0 }
    }

    /// Cell for `gid` at `size` px with the pen at hi-res position `pen_hi`
    /// and the baseline at hi-res position `base_hi`.
    pub fn cell(&mut self, font: &Font, gid: u16, size: f32, pen_hi: i32, base_hi: i32) -> &Cell {
        let sub = self.sub;
        let key = Key {
            gid,
            size_q: (size * 100.0).round() as u32,
            subx: pen_hi.rem_euclid(sub) as u8,
            suby: base_hi.rem_euclid(sub) as u8,
        };
        if self.cells.contains_key(&key) {
            self.reused += 1;
        } else {
            let px = size * sub as f32;
            let (m, cov) = font.due().rasterize_indexed(gid, px);
            // fontdue reports ymin as the offset from the baseline up to the
            // top of the bitmap for this rasteriser; verified by
            // tests::cap_height_matches_font (see atlas tests).
            let cell = Cell {
                xmin: m.xmin,
                top: m.ymin + m.height as i32,
                w: m.width,
                h: m.height,
                cov,
            };
            self.cells.insert(key, cell);
            self.rasterised += 1;
        }
        self.cells.get(&key).unwrap()
    }
}
