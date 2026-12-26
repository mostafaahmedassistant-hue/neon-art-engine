//! The layout probe, ported from the engine's `core.ts` (`probeRect` / `setZone`).
//!
//! The JS kit records where every element was drawn so a gate can ask where things landed. Without
//! it a style can be drawn but not checked, which is the state the board was in this morning. The
//! minimum here is the same shape: a zone label in scope, a rectangle recorded against it, and an
//! assertion that nothing left the frame.

use std::sync::Mutex;

#[derive(Clone, Debug)]
pub struct Rec {
    pub label: String,
    pub kind: &'static str,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

static REC: Mutex<Vec<Rec>> = Mutex::new(Vec::new());
static ZONE: Mutex<Option<String>> = Mutex::new(None);

/// Set the zone a following `probe_rect` belongs to; returns the zone it replaced, as the JS does.
pub fn set_zone(label: Option<&str>) -> Option<String> {
    let mut z = ZONE.lock().unwrap();
    let prev = z.clone();
    *z = label.map(|s| s.to_string());
    prev
}

/// Record where an element was drawn. The zone in scope is attached when there is one.
pub fn probe_rect(x: f64, y: f64, w: f64, h: f64, label: &str, kind: &'static str) {
    let zone = ZONE.lock().unwrap().clone();
    let full = match zone { Some(z) => format!("{z}/{label}"), None => label.to_string() };
    REC.lock().unwrap().push(Rec { label: full, kind, x0: x, y0: y, x1: x + w, y1: y + h });
}

pub fn reset() { REC.lock().unwrap().clear(); *ZONE.lock().unwrap() = None; }

pub fn take() -> Vec<Rec> { std::mem::take(&mut *REC.lock().unwrap()) }

pub fn all() -> Vec<Rec> { REC.lock().unwrap().clone() }

/// The layout gate: nothing a style drew may sit outside the frame. Fails the pass and names the
/// element, the way the frame gates name the frame.
pub fn assert_inside_frame(w: usize, h: usize, pass: &str) {
    let recs = all();
    let bad: Vec<&Rec> = recs.iter().filter(|r| r.x0 < 0.0 || r.y0 < 0.0 || r.x1 > w as f64 || r.y1 > h as f64).collect();
    if !bad.is_empty() {
        for r in bad.iter().take(20) {
            eprintln!("GATE layout [{pass}]: {} {} [{:.1},{:.1}]-[{:.1},{:.1}] leaves the {w}x{h} frame",
                      r.kind, r.label, r.x0, r.y0, r.x1, r.y1);
        }
        panic!("{pass} layout gate failed: {} element(s) outside the frame, first {}", bad.len(), bad[0].label);
    }
}

/// One line per recorded element, for a report.
pub fn report() -> String {
    all().iter().map(|r| format!("{} {} [{:.1},{:.1}]-[{:.1},{:.1}]", r.kind, r.label, r.x0, r.y0, r.x1, r.y1)).collect::<Vec<_>>().join("\n")
}
