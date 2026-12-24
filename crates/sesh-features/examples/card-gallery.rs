//! Writes every card fixture as one self-contained HTML file, for the
//! screenshots (specs/035 contracts/screenshots.md, specs/037):
//!
//!     cargo run -p sesh-features --example card-gallery -- <dir>
//!
//! gives `<dir>/<feature>/<card>[-<state>].html`: for each feature in
//! `REGISTRY`, a fixture of every card it declares, each sample of each
//! ask (`ask-<action>-<sample>`) and its session's live view (`live`);
//! then the core's own cards under `core/`. `scripts/card-gallery/shoot.mjs`
//! screenshots them (`make screenshots`). The fixtures and the pages are
//! the gateway's (`core::cards::gallery`, `gallery_page`); this only
//! writes them, with the repository's DejaVu Sans as the cards' text font.

#![forbid(unsafe_code)]

use sesh_features::REGISTRY;
use sesh_gateway_core::cards::{gallery, gallery_page};
use std::path::PathBuf;

const FONT: &[u8] = include_bytes!("../../features/files/assets/DejaVuSans.ttf");

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let (Some(dir), None) = (args.next(), args.next()) else {
        anyhow::bail!("usage: card-gallery <dir>");
    };
    let dir = PathBuf::from(dir);
    let shots = gallery(REGISTRY);
    for shot in &shots {
        let path = dir.join(format!("{}.html", shot.stem));
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, gallery_page(shot, FONT))?;
    }
    println!("card-gallery: {} pages in {}", shots.len(), dir.display());
    Ok(())
}
