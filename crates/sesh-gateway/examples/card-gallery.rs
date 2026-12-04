//! Writes every card fixture as one self-contained HTML file, for the
//! screenshots (specs/035 research.md R11, contracts/screenshots.md):
//!
//!     cargo run -p sesh-gateway --example card-gallery -- <dir>
//!
//! gives `<dir>/<connector>/<card>[-<state>].html`, one a fixture, which
//! `scripts/card-gallery/shoot.mjs` screenshots (`make screenshots`).
//! The fixtures and the pages are the gateway's
//! (`sesh_gateway::pages::card_gallery`); this only writes them.

#![forbid(unsafe_code)]

use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let (Some(dir), None) = (args.next(), args.next()) else {
        anyhow::bail!("usage: card-gallery <dir>");
    };
    let dir = PathBuf::from(dir);
    let pages = sesh_gateway::pages::card_gallery();
    for (stem, html) in &pages {
        let path = dir.join(format!("{stem}.html"));
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, html)?;
    }
    println!("card-gallery: {} pages in {}", pages.len(), dir.display());
    Ok(())
}
