//! CLI: render the cute3d text overlay, or one piece of it, to a PNG.
//!
//!   cute3d-text --text "Tools proof: post + Kenney + KayKit" --out caption.png
//!   cute3d-text --hook "FOURTH KNOCK|SHE LIVED" --caption "Tools proof" \
//!               --tag EverydayStory --t 2.244 --out overlay.png --json

use cute3d_text::{
    cute3d_spec, evaluate, render, save_png, shorts_safe_zone, Font, OverlaySpec, Rect, POPPINS_800,
};

fn parse_rect(s: &str) -> Option<Rect> {
    let v: Vec<f32> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if v.len() == 4 {
        Some(Rect::new(v[0], v[1], v[2], v[3]))
    } else {
        None
    }
}

fn jstr(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn main() {
    let mut out = String::from("out.png");
    let mut text: Option<String> = None;
    let mut mode = String::new();
    let mut hook: Vec<String> = Vec::new();
    let mut caption: Option<String> = None;
    let mut tag: Option<String> = None;
    let mut t: Option<f32> = None;
    let mut font_path: Option<String> = None;
    let mut frame = (720usize, 1280usize);
    let mut face: Option<Rect> = None;
    let mut safe: Option<Rect> = None;
    let mut no_safe = false;
    let mut json = false;
    let mut bench = 0usize;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let mut next = |i: &mut usize| -> String {
            *i += 1;
            args.get(*i).cloned().unwrap_or_default()
        };
        match a {
            "--out" | "-o" => out = next(&mut i),
            "--text" => text = Some(next(&mut i)),
            "--mode" => mode = next(&mut i),
            "--hook" => hook = next(&mut i).split('|').map(|s| s.to_string()).collect(),
            "--caption" => caption = Some(next(&mut i)),
            "--tag" => tag = Some(next(&mut i)),
            "--t" => t = next(&mut i).parse().ok(),
            "--font" => font_path = Some(next(&mut i)),
            "--frame" => {
                let v = next(&mut i);
                let p: Vec<usize> = v.split(['x', ',']).filter_map(|x| x.parse().ok()).collect();
                if p.len() == 2 {
                    frame = (p[0], p[1]);
                }
            }
            "--face" => face = parse_rect(&next(&mut i)),
            "--safe" => {
                let v = next(&mut i);
                if v == "none" {
                    no_safe = true;
                } else {
                    safe = parse_rect(&v);
                }
            }
            "--json" => json = true,
            "--bench" => bench = next(&mut i).parse().unwrap_or(0),
            "--help" | "-h" => {
                println!(
                    "cute3d-text — text overlay for the cute3d Rust port\n\n\
                     --text STR            one string to render\n\
                     --mode caption|hook|tag|overlay   what --text is (default caption)\n\
                     --hook \"LINE1|LINE2\"  hook lines\n\
                     --caption STR         caption pill text\n\
                     --tag STR             bottom-right tag\n\
                     --t SECONDS           hook pop-in transform at this time\n\
                     --font PATH|poppins   face to draw with (default: the face a browser
                                           resolves for the engine's CSS stack on this box,
                                           see README; 'poppins' = embedded Poppins 800)\n\
                     --frame WxH           frame size (default 720x1280)\n\
                     --face x0,y0,x1,y1    face zone to check against\n\
                     --safe x0,y0,x1,y1    Shorts safe area (or 'none')\n\
                     --out PATH            output PNG\n\
                     --json                print the measurement report
\
                     --bench N             time N overlay frames, no PNG"
                );
                return;
            }
            other => {
                eprintln!("unknown argument: {other} (try --help)");
                std::process::exit(2);
            }
        }
        i += 1;
    }

    // The face is a runtime input. With no --font, resolve the engine's own
    // CSS stack the way the browser on this machine does (see
    // Font::engine_default), so the port emits what the capture box emits.
    let (font, face_source, face_family) = match font_path.as_deref() {
        Some("poppins") | Some("embedded") => {
            let f = Font::from_bytes(POPPINS_800.to_vec()).expect("vendored Poppins parses");
            let fam = f.family_name().unwrap_or_else(|| "Poppins".to_string());
            (f, "embedded Poppins 800".to_string(), fam)
        }
        Some(p) => match std::fs::read(p) {
            Ok(d) => match Font::from_bytes(d) {
                Ok(f) => {
                    let fam = f.family_name().unwrap_or_else(|| p.to_string());
                    (f, p.to_string(), fam)
                }
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(2);
                }
            },
            Err(e) => {
                eprintln!("{p}: {e}");
                std::process::exit(2);
            }
        },
        None => {
            let c = cute3d_text::Font::engine_default();
            (c.font, c.source, c.family)
        }
    };

    // Resolve what to draw: explicit pieces win, otherwise --text + --mode.
    let mode = if mode.is_empty() {
        if hook.is_empty() && caption.is_none() && tag.is_none() {
            "caption".to_string()
        } else {
            "overlay".to_string()
        }
    } else {
        mode
    };
    if let Some(s) = &text {
        match mode.as_str() {
            "caption" => {
                if caption.is_none() {
                    caption = Some(s.clone());
                }
            }
            "hook" => {
                if hook.is_empty() {
                    hook = s.split('|').map(|x| x.to_string()).collect();
                }
            }
            "tag" => {
                if tag.is_none() {
                    tag = Some(s.clone());
                }
            }
            _ => {}
        }
    }

    let mut spec: OverlaySpec = cute3d_spec(
        &font,
        frame.0,
        frame.1,
        &hook,
        caption.as_deref(),
        tag.as_deref(),
        t,
    );
    spec.face_zone = face;
    spec.safe_zone = safe;
    if spec.items.is_empty() {
        eprintln!("nothing to draw: pass --text, --hook, --caption or --tag");
        std::process::exit(2);
    }

    if bench > 0 {
        let mut r = cute3d_text::Renderer::new(&font);
        // per-frame cost without process start-up: the port renders every
        // frame of a film, so this is the number that matters
        let t0 = std::time::Instant::now();
        let mut acc = 0u64;
        for i in 0..bench {
            let mut s2 = spec.clone();
            if t.is_some() {
                s2 = cute3d_spec(&font, frame.0, frame.1, &hook, caption.as_deref(), tag.as_deref(),
                                 Some(i as f32 * 0.04));
            }
            let out = r.render(&s2);
            acc += out.frame.px.len() as u64;
        }
        let dt = t0.elapsed().as_secs_f64();
        println!(
            "{bench} frames in {dt:.2}s = {:.1} ms/frame, atlas rasterised {} / reused {}",
            dt * 1000.0 / bench as f64,
            r.atlas_stats().0,
            r.atlas_stats().1
        );
        return;
    }

    let out_render = render(&spec, &font);
    if let Err(e) = save_png(&out_render.frame, &out) {
        eprintln!("{e}");
        std::process::exit(1);
    }

    let safe_rect = if no_safe { None } else { Some(safe.unwrap_or_else(|| shorts_safe_zone(frame.0, frame.1))) };
    let report = evaluate(&out_render.items, frame, safe_rect, face, &out_render.unsupported);

    if json {
        let mut s = String::from("{\n");
        s.push_str(&format!("  \"out\": {},\n", jstr(&out)));
        s.push_str(&format!(
            "  \"font\": {{\"family\": {}, \"source\": {}}},\n",
            jstr(&face_family),
            jstr(&face_source)
        ));
        s.push_str(&format!("  \"frame\": [{}, {}],\n", frame.0, frame.1));
        match safe_rect {
            Some(z) => s.push_str(&format!(
                "  \"safe_zone\": [{:.0},{:.0},{:.0},{:.0}],\n",
                z.x0, z.y0, z.x1, z.y1
            )),
            None => s.push_str("  \"safe_zone\": null,\n"),
        }
        s.push_str(&format!(
            "  \"atlas\": {{\"rasterised\": {}, \"reused\": {}}},\n",
            out_render.atlas_stats.0, out_render.atlas_stats.1
        ));
        s.push_str("  \"items\": [\n");
        for (k, it) in out_render.items.iter().enumerate() {
            s.push_str("    {");
            s.push_str(&format!("\"name\": {}, \"kind\": {}", jstr(&it.name), jstr(it.kind)));
            if let Some(r) = it.rect {
                s.push_str(&format!(
                    ", \"rect\": [{:.2},{:.2},{:.2},{:.2}]",
                    r.x0, r.y0, r.x1, r.y1
                ));
            } else {
                s.push_str(", \"rect\": null");
            }
            s.push_str(", \"lines\": [");
            for (n, l) in it.lines.iter().enumerate() {
                if n > 0 {
                    s.push(',');
                }
                s.push_str(&format!(
                    "{{\"text\": {}, \"advance\": {:.2}, \"x\": {:.2}, \"baseline\": {:.2}}}",
                    jstr(&l.text),
                    l.advance,
                    l.x,
                    l.baseline
                ));
            }
            s.push_str("]}");
            if k + 1 < out_render.items.len() {
                s.push(',');
            }
            s.push('\n');
        }
        s.push_str("  ],\n");
        s.push_str(&format!("  \"gate_pass\": {},\n", report.pass));
        s.push_str("  \"rules\": [\n");
        for (k, r) in report.rules.iter().enumerate() {
            s.push_str(&format!(
                "    {{\"rule\": {}, \"subject\": {}, \"pass\": {}, \"severity\": {}, \"detail\": {}}}",
                jstr(&r.rule),
                jstr(&r.subject),
                r.pass,
                jstr(r.severity),
                jstr(&r.detail)
            ));
            if k + 1 < report.rules.len() {
                s.push(',');
            }
            s.push('\n');
        }
        s.push_str("  ]\n}\n");
        print!("{s}");
    } else {
        println!("wrote {out} ({}x{})", frame.0, frame.1);
        println!("face: {face_family}  [{}]", face_source);
        for it in &out_render.items {
            match it.rect {
                Some(r) => println!(
                    "  {:<14} [{:>4.0},{:>4.0} - {:>4.0},{:>4.0}]  {:>3} lines",
                    it.name,
                    r.x0,
                    r.y0,
                    r.x1,
                    r.y1,
                    it.lines.len().max(1)
                ),
                None => println!("  {:<14} (no ink)", it.name),
            }
        }
        for r in &report.rules {
            println!(
                "  {} {:<10} {:<26} {}",
                if r.pass { "PASS" } else if r.severity == "warn" { "WARN" } else { "FAIL" },
                r.rule,
                r.subject,
                r.detail
            );
        }
        println!("gate: {}", if report.pass { "PASS" } else { "FAIL" });
    }

    if !report.pass {
        std::process::exit(1);
    }
}
