//! In place of `turnstile.rs`: a phone has no hidden browser window for the check. No lyrics
//! are lost by it: Better Lyrics is asked through a proxy that needs no token.

use std::path::PathBuf;

pub fn obtain(_profile_dir: PathBuf) -> anyhow::Result<String> {
    anyhow::bail!("not on a phone")
}
