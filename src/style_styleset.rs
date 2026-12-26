//! The adapter that puts the style engine's 36 styles on the contract's dispatch path.
//!
//! The engine is a library plus a proof binary: it has no dispatch of its own. This file is the one
//! place that connects it to the contract - wants() answers by the style id the film or the CLI named
//! (that is what ctx.style_id is for), and run_ctx() draws the same plate the proof binary draws.

/// True when the id asked for on this run is one of the engine's styles.
pub fn wants(ctx: &crate::StyleCtx) -> bool {
    match ctx.style_id {
        Some(id) => crate::style_data::by_id(id).is_some(),
        None => false,
    }
}

/// Not a film pass: the engine styles are drawn as plates, one frame, from the CLI.
pub fn is_pass(_film: &[crate::FilmShot]) -> bool { false }

pub fn run_ctx(ctx: &crate::StyleCtx) -> i32 {
    let id = match ctx.style_id {
        Some(i) => i,
        None => { eprintln!("styleset: no style id on this run (name one with --style <id>)"); return 2; }
    };
    let style = match crate::style_data::by_id(id) {
        Some(s) => s,
        None => { eprintln!("styleset: no style {id}"); return 2; }
    };
    let c = crate::style_engineplate::plate(style, ctx.w, ctx.h);
    let rgb = crate::style_engineplate::rgb_of(&c);
    let out = ctx.args.first().cloned().unwrap_or_else(|| format!("{id}.png"));
    crate::write_png(&out, &rgb, ctx.w as u32, ctx.h as u32).expect("write style plate");
    println!("STYLE {id} {}x{} -> {out}", ctx.w, ctx.h);
    0
}
