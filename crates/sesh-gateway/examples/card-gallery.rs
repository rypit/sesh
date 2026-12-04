//! Writes every card fixture as one self-contained HTML file, for the
//! screenshots (specs/035 contracts/screenshots.md, specs/037):
//!
//!     cargo run -p sesh-gateway --example card-gallery -- <dir>
//!
//! gives `<dir>/<feature>/<card>[-<state>].html`, one a fixture of every
//! card a feature in `REGISTRY` declares, then the core's own cards under
//! `core/`, which `scripts/card-gallery/shoot.mjs` screenshots (`make
//! screenshots`). The fixtures and the pages are the gateway's
//! (`core::cards::gallery`, `gallery_page`); this only writes them, with
//! the repository's DejaVu Sans as the cards' text font.

#![forbid(unsafe_code)]

use sesh_gateway::core::cards::{gallery, gallery_page};
use sesh_gateway::features::REGISTRY;
use std::path::PathBuf;

const FONT: &[u8] = include_bytes!("../assets/DejaVuSans.ttf");

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let (Some(dir), None) = (args.next(), args.next()) else {
        anyhow::bail!("usage: card-gallery <dir>");
    };
    let dir = PathBuf::from(dir);
    let cards = gallery(REGISTRY);
    for (stem, card) in &cards {
        let path = dir.join(format!("{stem}.html"));
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, gallery_page(stem, card, FONT))?;
    }
    println!("card-gallery: {} pages in {}", cards.len(), dir.display());
    Ok(())
}
