//! LOCK. Approved shots stay approved - in the engine. This binary refuses the job and says why.
//!
//! `tools/lock.mjs` hashes every frame of a shot as the PAGE draws it, so that a shot the director
//! approved cannot be "improved" afterwards without someone being asked. The hash is over pixels the
//! page produced.
//!
//! This renderer draws its own frames. They are close to the page's but they are not the same
//! picture - the port's own measurements are 5.47 mean absolute difference out of 255 on the chibi
//! scene and 0.33 on paper - so a hash computed here would agree only with itself. Every approval
//! already recorded by the engine would read as changed, and the tool would cry wolf on exactly the
//! films that are already published. That is worse than not having the tool: it would teach whoever
//! runs it to ignore it.
//!
//! So this is a refusal, in the same voice as the ledger's "the binary cannot read a film's claims":
//! the command stops, says what it cannot do and where the record actually lives. It is not a pass,
//! and it never reports a shot as unchanged when it did not look.

const WHY: &str = "lock: APPROVED SHOTS ARE NOT CHECKED BY THIS BINARY.\n  \
`tools/lock.mjs` hashes every frame of an approved shot as the PAGE draws it; this renderer draws its\n  \
own frames, and they are close to the page's but not the same picture (5.47 mean abs difference out\n  \
of 255 on the chibi scene, 0.33 on paper - the port's own measurements). A sha computed here would\n  \
agree only with itself, so every approval recorded by the engine would read as changed and this tool\n  \
would cry wolf on the films already published. Nothing was checked: this is a refusal, not a pass.\n  \
The record stays in the engine: node tools/lock.mjs <film> --shot <id> | node tools/lock.mjs <film>";

pub fn dispatch(args: &[String]) -> Option<i32> {
    match args.first().map(|s| s.as_str()) {
        Some("lock") => Some(run(&args[1..])),
        _ => None,
    }
}

pub fn run(_argv: &[String]) -> i32 {
    eprintln!("{WHY}");
    1
}
