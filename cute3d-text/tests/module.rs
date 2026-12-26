//! Behaviour the port depends on: deterministic pixels, CSS-faithful layout,
//! and gates that actually fire.

use cute3d_text::layout::{self, Align, TextStyle};
use cute3d_text::{
    cute3d_spec, evaluate, render, shorts_safe_zone, Font, Item, OverlaySpec, Rect, Rgba,
    Shadow, TextBlock, TextStyleFull, POPPINS_800,
};

fn font() -> Font {
    Font::from_bytes(POPPINS_800.to_vec()).expect("vendored Poppins parses")
}

fn caption_spec(font: &Font, text: &str) -> OverlaySpec {
    cute3d_spec(font, 720, 1280, &[], Some(text), None, None)
}

#[test]
fn same_input_same_pixels() {
    let f = font();
    let spec = cute3d_spec(
        &f,
        720,
        1280,
        &["FOURTH KNOCK".into(), "SHE LIVED".into()],
        Some("Tools proof: post + Kenney + KayKit"),
        Some("EverydayStory"),
        Some(2.244),
    );
    let a = render(&spec, &f).frame.to_rgba8();
    let b = render(&spec, &f).frame.to_rgba8();
    assert_eq!(a, b, "two renders of the same spec must be byte-identical");

    // and stable frame to frame while only `t` moves
    let mut hashes = Vec::new();
    for i in 0..24 {
        let t = 1.0 + i as f32 * 0.05;
        let spec = cute3d_spec(&f, 720, 1280, &["HOOK".into()], Some("caption"), None, Some(t));
        let px = render(&spec, &f).frame.to_rgba8();
        hashes.push(px.iter().map(|&v| v as u64).sum::<u64>());
    }
    let mut sorted = hashes.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert!(sorted.len() > 1, "the hook transform should change pixels over time");
}

#[test]
fn caption_geometry_matches_the_engine_css() {
    // index.html: width 632 + 26px padding each side, bottom 54, radius 34,
    // font 31px/1.25, padding 14px vertical.
    let f = font();
    let spec = caption_spec(&f, "Tools proof: post + Kenney + KayKit");
    let out = render(&spec, &f);
    let pill = out.items.iter().find(|i| i.kind == "pill").unwrap();
    let r = pill.rect.unwrap();
    assert_eq!(r.x0, 18.0);
    assert_eq!(r.x1, 702.0);
    assert_eq!(r.y1, 1280.0 - 54.0);
    assert!((r.y1 - r.y0 - (38.75 + 28.0)).abs() < 0.01, "one line pill height");
    let text = out.items.iter().find(|i| i.kind == "text").unwrap();
    // one line, 556.64px wide, starting at the pill's content edge
    assert_eq!(text.lines.len(), 1);
    assert!((text.lines[0].advance - 556.64).abs() < 0.05, "advance {}", text.lines[0].advance);
    assert!((text.lines[0].x - 81.671875).abs() < 0.05, "x = {}", text.lines[0].x);
    // pill top 1159.25 + 14 padding, line 38.75, ascent 33 (31px x 1.05 rounded)
    assert!((text.lines[0].baseline - 1203.625).abs() < 0.4, "baseline {}", text.lines[0].baseline);
}

#[test]
fn hook_advance_includes_trailing_letter_spacing() {
    // CSS letter-spacing adds 2px after every character, last one included:
    // "FOURTH KNOCK" (12 chars) = 593.55 + 24 = 617.55
    let f = font();
    let spec = cute3d_spec(&f, 720, 1280, &["FOURTH KNOCK".into()], None, None, None);
    let out = render(&spec, &f);
    assert!((out.items[0].lines[0].advance - 617.55).abs() < 0.05);
    // and the line box is centred on that width, so the pen starts at 51.22
    assert!((out.items[0].lines[0].x - 51.225).abs() < 0.02);
}

#[test]
fn caption_wraps_at_632px() {
    let f = font();
    let style = TextStyle { size: 31.0, letter_spacing: 0.0, line_height: 38.75, align: Align::Center };
    let long = "The tools proof rendered the whole scene without a browser and the caption still wraps";
    let lines = layout::wrap(&f, long, &style, 632.0);
    assert!(lines.len() >= 2, "long caption must wrap, got {lines:?}");
    for l in &lines {
        assert!(layout::measure(&f, l, &style) <= 632.0, "line over the box: {l:?}");
    }
    // the pill grows with the line count
    let spec = caption_spec(&f, long);
    let out = render(&spec, &f);
    let pill = out.items.iter().find(|i| i.kind == "pill").unwrap();
    let text = out.items.iter().find(|i| i.kind == "text").unwrap();
    let want = text.lines.len() as f32 * 38.75 + 28.0;
    assert!((pill.rect.unwrap().y1 - pill.rect.unwrap().y0 - want).abs() < 0.01);
}

#[test]
fn gates_fire_on_clipping_and_face_zone() {
    let f = font();
    // a hook line far wider than the frame must fail the clip rule
    let long = "SUPERCALIFRAGILISTICEXPIALIDOCIOUS AND THEN SOME MORE";
    let spec = cute3d_spec(&f, 720, 1280, &[long.into()], Some("caption"), None, None);
    let out = render(&spec, &f);
    let report = evaluate(&out.items, (720, 1280), Some(shorts_safe_zone(720, 1280)), None, &out.unsupported);
    assert!(!report.pass, "overflowing hook must not pass");
    assert!(report.rules.iter().any(|r| r.rule == "clip" && !r.pass));

    // a face zone under the caption must fail the face rule
    let spec = caption_spec(&f, "caption");
    let out = render(&spec, &f);
    let face = Rect::new(200.0, 1170.0, 400.0, 1220.0);
    let report = evaluate(&out.items, (720, 1280), Some(shorts_safe_zone(720, 1280)), Some(face), &[]);
    assert!(report.rules.iter().any(|r| r.rule == "face_zone" && !r.pass));
    assert!(!report.pass);

    // the shipped layout stays clear of a face in the middle of the frame
    let face = Rect::new(240.0, 400.0, 480.0, 520.0);
    let report = evaluate(&out.items, (720, 1280), Some(shorts_safe_zone(720, 1280)), Some(face), &[]);
    assert!(report.pass, "clean caption should pass: {:?}", report.failures());
}

#[test]
fn safe_zone_is_a_warning_not_a_blocker() {
    // the engine's own tag sits 14px from the bottom, inside the Shorts UI
    // strip; that is reported, and does not stop a render.
    let f = font();
    let spec = cute3d_spec(&f, 720, 1280, &[], None, Some("EverydayStory"), None);
    let out = render(&spec, &f);
    let report = evaluate(&out.items, (720, 1280), Some(shorts_safe_zone(720, 1280)), None, &[]);
    assert!(report.rules.iter().any(|r| r.rule == "safe_zone" && !r.pass));
    assert!(report.pass, "safe-zone misses are warnings");
}

#[test]
fn glyphs_sit_on_the_baseline() {
    // Poppins 800 cap height is 709/1000: a capital at 100px is 70.9px tall
    // above its baseline. This pins the atlas' vertical placement.
    let f = font();
    let block = TextBlock {
        name: "probe".into(),
        text: "H".into(),
        style: TextStyleFull {
            size: 100.0,
            letter_spacing: 0.0,
            line_height: 140.0,
            align: Align::Left,
            color: Rgba::rgb(0, 0, 0),
            stroke: None,
            shadows: Vec::new(),
        },
        x: 100.0,
        y: 100.0,
        w: 400.0,
        wrap: None,
        transform: None,
    };
    let spec = OverlaySpec {
        width: 720,
        height: 1280,
        items: vec![Item::Text(block)],
        face_zone: None,
        safe_zone: None,
    };
    let out = render(&spec, &f);
    let r = out.items[0].rect.expect("ink");
    // baseline = 100 (box top) + half-leading 0 + ascent 105 = 205
    let cap_h = 205.0 - r.y0;
    assert!((cap_h - 70.9).abs() < 1.5, "cap height {cap_h}");
}

#[test]
fn unsupported_characters_are_reported() {
    let f = font();
    let spec = caption_spec(&f, "arrow \u{2192} missing");
    let out = render(&spec, &f);
    assert_eq!(out.unsupported, vec!['\u{2192}']);
}

#[test]
fn shadows_and_stroke_are_configurable() {
    // a shadow with no blur is a hard offset copy; it must show up below the text
    let f = font();
    let block = TextBlock {
        name: "probe".into(),
        text: "H".into(),
        style: TextStyleFull {
            size: 100.0,
            letter_spacing: 0.0,
            line_height: 140.0,
            align: Align::Left,
            color: Rgba::rgb(0, 0, 0),
            stroke: None,
            shadows: vec![Shadow { dx: 0.0, dy: 20.0, blur: 0.0, color: Rgba::rgb(255, 0, 0) }],
        },
        x: 100.0,
        y: 100.0,
        w: 400.0,
        wrap: None,
        transform: None,
    };
    let spec = OverlaySpec {
        width: 720,
        height: 1280,
        items: vec![Item::Text(block)],
        face_zone: None,
        safe_zone: None,
    };
    let out = render(&spec, &f);
    // the reported rect is the type; the shadow lives in the pixels
    let ink = out.frame.ink_bbox(0.0).expect("ink");
    assert!(ink.3 > 205.0 + 15.0, "shadow should reach 20px below the baseline, ink ends at {}", ink.3);
}

#[test]
fn stroke_paints_over_the_fill_on_a_yellow_line() {
    // The engine's second hook line is #ffe066 under a 3px #2b6cb0 stroke, and
    // Blink paints the stroke over the fill. That means, across a stem:
    // blue (stroke, outside) -> blend -> yellow (fill) -> blend -> blue (stroke,
    // inside the outline). If the stroke were composited under the fill, the
    // inner half of the ring would be painted over and the yellow would run
    // straight into the outer blue with no blue band inside the glyph.
    let f = font();
    let yellow = Rgba::rgb(255, 224, 102);
    let blue = Rgba::rgb(43, 108, 176);
    let block = TextBlock {
        name: "line2".into(),
        text: "H".into(),
        style: TextStyleFull {
            size: 100.0,
            letter_spacing: 2.0,
            line_height: 98.0,
            align: Align::Left,
            color: yellow,
            stroke: Some((3.0, blue)),
            shadows: Vec::new(),
        },
        x: 100.0,
        y: 100.0,
        w: 400.0,
        wrap: None,
        transform: None,
    };
    let spec = OverlaySpec {
        width: 720,
        height: 1280,
        items: vec![Item::Text(block)],
        face_zone: None,
        safe_zone: None,
    };
    let out = render(&spec, &f);
    let px = out.frame.to_rgba8();
    let row = 175usize; // through the middle of the cap
    let at = |x: usize| {
        let i = (row * 720 + x) * 4;
        (px[i] as i32, px[i + 1] as i32, px[i + 2] as i32, px[i + 3] as i32)
    };
    // the H stem, left to right
    let mut runs: Vec<char> = Vec::new();
    let mut blends = 0;
    for x in 90..260 {
        let (r, g, b, a) = at(x);
        if a < 200 {
            continue;
        }
        let blueish = b > 120 && r < 90;
        let yellowish = r > 200 && g > 180 && b < 150;
        let blend = r > 90 && r < 200 && g > 100 && b < 160;
        if blend {
            blends += 1;
        }
        let c = if blueish {
            'B'
        } else if yellowish {
            'Y'
        } else if blend {
            'm'
        } else {
            '?'
        };
        if runs.last() != Some(&c) {
            runs.push(c);
        }
    }
    let pattern: String = runs.iter().collect();
    // first stem: blue band, yellow fill, blue band. If the stroke were painted
    // under the fill the inner blue would be hidden and this would read "BY..."
    assert!(
        pattern.starts_with("BYB"),
        "stroke must cover the fill on both sides of the stem; got {pattern}"
    );
    assert!(pattern.contains('Y'), "fill must stay yellow, got {pattern}");
    // count blended edge pixels over the whole glyph: a hard cut would have none
    let mut total_blends = 0;
    for row in 130..180usize {
        for x in 90..260usize {
            let i = (row * 720 + x) * 4;
            let (r, g, b, a) = (px[i] as i32, px[i + 1] as i32, px[i + 2] as i32, px[i + 3] as i32);
            if a > 200 && r > 90 && r < 200 && g > 100 && b < 160 {
                total_blends += 1;
            }
        }
    }
    assert!(
        total_blends >= 20,
        "stroke edges need antialiasing, found {total_blends} blended pixels"
    );
}

#[test]
fn caption_pill_rows_land_on_the_browser_rect() {
    // The pill's height is fractional by construction (2*14 + 31*1.25*lines, so
    // 66.75 and 105.5), so the box is painted the way a browser paints a
    // fractional border box: the row the top edge cuts is antialiased over its
    // fractional coverage and the rows past the bottom edge get nothing. Ink
    // measured off the frame at alpha > 0.5 lands on the rects the engine's own
    // frames measure: (18,1159,702,1226) for one line, (18,1121,702,1226) for
    // two. Rounding the box to whole pixels can only match one of them.
    let f = font();
    for (text, lines, top) in [
        ("Tools proof: post + Kenney + KayKit", 1usize, 1159.0f32),
        ("One build, one command, no browser: the caption wraps onto two lines here", 2, 1121.0),
    ] {
        let out = render(&caption_spec(&f, text), &f);
        let n = out.items.iter().find(|i| i.kind == "text").unwrap().lines.len();
        assert_eq!(n, lines, "caption must wrap to {lines} line(s): {text:?}");
        let ink = out.frame.ink_bbox(0.5).expect("pill ink");
        assert_eq!(ink, (18.0, top, 702.0, 1226.0), "pill rect for {text:?}");
    }
}
