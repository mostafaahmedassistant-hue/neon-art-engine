//! The frame rules, in one place, so every film pass is held to them and not only the board.
//!
//! Two rules, both from the owner, both hard failures rather than printed lines:
//!   1. no text may touch or cross the edge of the picture at any frame of any shot;
//!   2. frame 0 must carry ink, because the first second has to read without sound.
//!
//! A letterboxed frame has two edges: the frame's and the drawing panel's. Text cut by the panel is
//! as broken as text cut by the frame, so the caller passes the panel rectangle when it has one.

/// The frame's own ground brightness: the median luma of a coarse sample of the whole frame. Median,
/// not mean, so a large block of text or a bright panel cannot move it.
fn ground_luma(rgb: &[u8], w: usize, h: usize) -> i32 {
    let mut v: Vec<u8> = Vec::new();
    let step = 16usize;
    let mut y = step / 2;
    while y < h {
        let mut x = step / 2;
        while x < w {
            let i = (y * w + x) * 3;
            v.push(((rgb[i] as u32 + rgb[i + 1] as u32 + rgb[i + 2] as u32) / 3) as u8);
            x += step;
        }
        y += step;
    }
    if v.is_empty() { return 0; }
    v.sort_unstable();
    v[v.len() / 2] as i32
}

pub struct Gate {
    pass: &'static str,
    failures: Vec<(usize, u32)>,
    first_ink: Option<u32>,
}

impl Gate {
    pub fn new(pass: &'static str) -> Self {
        Gate { pass, failures: Vec::new(), first_ink: None }
    }

    /// Check one composed frame. `panel` is the drawing's rectangle inside a letterboxed frame.
    ///
    /// "Ink" is measured against the frame's own ground, not against a fixed brightness: the board is
    /// drawn on a dark ground and the cutaway on a light one, and a gate that assumes a dark ground
    /// calls every cutaway frame a violation (it did, on its first universal run).
    pub fn check(&mut self, rgb: &[u8], w: usize, h: usize, f: usize, panel: Option<(usize, usize, usize, usize)>) {
        let band = 4usize;
        let ground = ground_luma(rgb, w, h);
        let mut n = 0u32;
        for y in 0..h {
            let edge_row = y < band || y + band >= h;
            for x in 0..w {
                let mut hit = edge_row || x < band || x + band >= w;
                if let Some((px0, py0, pw, ph)) = panel {
                    if x >= px0 && x < px0 + pw && y >= py0 && y < py0 + ph
                        && (x < px0 + band || x + band >= px0 + pw || y < py0 + band || y + band >= py0 + ph)
                    {
                        hit = true;
                    }
                }
                if !hit { continue; }
                let i = (y * w + x) * 3;
                let l = ((rgb[i] as u32 + rgb[i + 1] as u32 + rgb[i + 2] as u32) / 3) as i32;
                if (l - ground).abs() > 55 { n += 1; }
            }
        }
        if n > 0 { self.failures.push((f, n)); }
        if f == 0 {
            let mut ink = 0u32;
            for i in (0..w * h * 3).step_by(3 * 7) {
                let l = ((rgb[i] as u32 + rgb[i + 1] as u32 + rgb[i + 2] as u32) / 3) as i32;
                if (l - ground).abs() > 55 { ink += 1; }
            }
            self.first_ink = Some(ink);
        }
    }


    /// Record a frame measured on the text overlay layer itself. A full-bleed 3D world
    /// legitimately touches every edge; only TEXT may not, so the 3D pass measures the
    /// overlay's own alpha in the border instead of the composited scene.
    pub fn record(&mut self, f: usize, edge_ink: u32, first_ink: Option<u32>) {
        if edge_ink > 0 { self.failures.push((f, edge_ink)); }
        if f == 0 { self.first_ink = first_ink; }
    }

    /// Fail the pass if either rule broke, naming the pass, the frame and what broke.
    pub fn finish(&self) {
        if !self.failures.is_empty() {
            for (f, n) in self.failures.iter().take(20) {
                eprintln!("GATE edge [{}]: frame {f} has {n} px of ink in the 4 px border", self.pass);
            }
            panic!("{} frame gate failed: text at the frame edge on {} frame(s), first at {}",
                   self.pass, self.failures.len(), self.failures[0].0);
        }
        if let Some(ink) = self.first_ink {
            if ink < 40 {
                panic!("{} frame gate failed: frame 0 carries almost no ink ({ink} sampled px) - the first second must read without sound", self.pass);
            }
        }
    }
}
