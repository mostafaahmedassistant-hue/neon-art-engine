//! The measurement rules the engine's own gates apply to text:
//!   * nothing clips (ink inside the frame, no line wider than its box),
//!   * blocks do not overlap each other,
//!   * blocks stay inside the Shorts safe area,
//!   * no block covers the face zone.
//! The face-zone rule matches check.py: a caption covering more than 25% of
//! the face rect fails.

use crate::overlay::{ItemMetrics, Rect};

#[derive(Clone, Debug)]
pub struct RuleResult {
    pub rule: String,
    pub subject: String,
    pub pass: bool,
    /// "error" fails the gate, "warn" is measured and reported only
    pub severity: &'static str,
    pub detail: String,
}

#[derive(Clone, Debug)]
pub struct GateReport {
    pub rules: Vec<RuleResult>,
    pub pass: bool,
}

impl GateReport {
    pub fn failures(&self) -> Vec<&RuleResult> {
        self.rules.iter().filter(|r| !r.pass && r.severity == "error").collect()
    }
    pub fn warnings(&self) -> Vec<&RuleResult> {
        self.rules.iter().filter(|r| !r.pass && r.severity == "warn").collect()
    }
}

/// Default Shorts safe area: the platform UI strips over a 9:16 frame.
/// Left/right 5% and 12% (the right one is the action rail), top 6%, bottom 16%.
pub fn shorts_safe_zone(w: usize, h: usize) -> Rect {
    let (fw, fh) = (w as f32, h as f32);
    Rect::new(0.05 * fw, 0.06 * fh, fw - 0.12 * fw, fh - 0.16 * fh)
}

pub fn evaluate(
    items: &[ItemMetrics],
    frame: (usize, usize),
    safe: Option<Rect>,
    face: Option<Rect>,
    unsupported: &[char],
) -> GateReport {
    let mut rules = Vec::new();
    let (fw, fh) = (frame.0 as f32, frame.1 as f32);
    let frame_rect = Rect::new(0.0, 0.0, fw, fh);

    for it in items {
        let Some(r) = it.rect else {
            continue;
        };
        // clip
        let inside = frame_rect.contains(&r);
        rules.push(RuleResult {
            rule: "clip".into(),
            subject: it.name.clone(),
            pass: inside,
            severity: "error",
            detail: if inside {
                format!("ink [{:.0},{:.0},{:.0},{:.0}] inside {}x{}", r.x0, r.y0, r.x1, r.y1, frame.0, frame.1)
            } else {
                format!(
                    "ink [{:.0},{:.0},{:.0},{:.0}] leaves {}x{} frame",
                    r.x0, r.y0, r.x1, r.y1, frame.0, frame.1
                )
            },
        });
        if !it.overflow.is_empty() {
            rules.push(RuleResult {
                rule: "clip".into(),
                subject: it.name.clone(),
                pass: false,
                severity: "error",
                detail: format!("line wider than its box: {:?}", it.overflow),
            });
        }
        // safe zone
        let Some(safe) = safe else {
            continue;
        };
        let in_safe = safe.contains(&r);
        rules.push(RuleResult {
            rule: "safe_zone".into(),
            subject: it.name.clone(),
            pass: in_safe,
            severity: "warn",
            detail: if in_safe {
                format!(
                    "margins l{:.0} t{:.0} r{:.0} b{:.0} px inside safe area",
                    r.x0 - safe.x0,
                    r.y0 - safe.y0,
                    safe.x1 - r.x1,
                    safe.y1 - r.y1
                )
            } else {
                format!(
                    "outside safe area by l{:.0} t{:.0} r{:.0} b{:.0} px",
                    (safe.x0 - r.x0).max(0.0),
                    (safe.y0 - r.y0).max(0.0),
                    (r.x1 - safe.x1).max(0.0),
                    (r.y1 - safe.y1).max(0.0)
                )
            },
        });
        // face zone
        if let Some(f) = face {
            let cov = if f.area() > 0.0 { f.intersect(&r).area() / f.area() } else { 0.0 };
            rules.push(RuleResult {
                rule: "face_zone".into(),
                subject: it.name.clone(),
                pass: cov <= 0.25,
                severity: "error",
                detail: format!("covers {:.0}% of the face rect (max 25%)", cov * 100.0),
            });
        }
    }

    // overlap between blocks (pill counts as a block)
    for i in 0..items.len() {
        for j in (i + 1)..items.len() {
            let (a, b) = (items[i].rect, items[j].rect);
            if let (Some(a), Some(b)) = (a, b) {
                // a pill and the text inside it are one block, not a collision
                let contained = (items[i].container && a.contains(&b))
                    || (items[j].container && b.contains(&a));
                if contained {
                    continue;
                }
                let r = a.overlap_ratio(&b);
                if r > 0.0 {
                    rules.push(RuleResult {
                        rule: "overlap".into(),
                        subject: format!("{} / {}", items[i].name, items[j].name),
                        pass: r <= 0.02,
                        severity: "error",
                        detail: format!("{:.1}% of the smaller block", r * 100.0),
                    });
                }
            }
        }
    }

    if !unsupported.is_empty() {
        let list: Vec<String> = unsupported.iter().map(|c| format!("U+{:04X}", *c as u32)).collect();
        rules.push(RuleResult {
            rule: "glyphs".into(),
            subject: "font".into(),
            pass: false,
            severity: "error",
            detail: format!("no glyph in the face for {}", list.join(", ")),
        });
    }

    let pass = rules.iter().all(|r| r.pass || r.severity == "warn");
    GateReport { rules, pass }
}
