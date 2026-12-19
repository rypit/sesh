//! The map on a route card (specs/098, ADR 0095): the one module that
//! holds MapLibre GL JS, which it serves, and OpenFreeMap's address, which
//! a map card's policy names and its script reads (constitution VIII).
//!
//! - MapLibre is vendored at a pinned version
//!   (`assets/maplibre/`, by `scripts/vendor-maplibre.sh`, each file's
//!   SHA-256 in its SOURCE) and served under [`FILES`], whose path holds
//!   the version, so a page never runs an old one from its cache.
//! - A card declared to draw a map (`CardDecl::map`) carries
//!   [`HEAD`], the route's rules and, after `card.js`, [`script`]: a
//!   module with the shell's nonce that imports MapLibre from the
//!   gateway (its imports carry the nonce) and runs `map.js`.
//! - Its policy adds [`CONNECT`], [`WORKER`] and [`IMAGES`]: the tiles'
//!   host, MapLibre's worker (from a `data:` address in a frame whose
//!   origin is opaque) and the pictures it decodes. Nothing else.
//! - `map.js` reads the card's numbers and nothing else; the home server
//!   fetches no tile: the person's browser does, when the card is seen.

/// MapLibre GL JS's version, as `assets/maplibre/SOURCE` says.
pub const VERSION: &str = "6.23.0";
/// Where the gateway serves it: a version's own path.
pub const FILES: &str = "/card-map/6.23.0";
/// OpenFreeMap: its style, tiles, glyphs and sprites (no key).
pub const TILES: &str = "https://tiles.openfreemap.org";
/// Its styles: Positron in the light theme, Dark in the dark.
const LIGHT: &str = "https://tiles.openfreemap.org/styles/positron";
const DARK: &str = "https://tiles.openfreemap.org/styles/dark";

/// The core's map script: draws the map over a route's plain line.
pub const MAP_JS: &str = include_str!("map.js");

/// What a map card's policy adds: the tiles' host, a worker, pictures.
pub const CONNECT: &str = " https://tiles.openfreemap.org";
pub const WORKER: &str = " worker-src 'self' data:;";
pub const IMAGES: &str = " img-src data: blob:;";

/// MapLibre's stylesheet, before the route's rules.
pub const HEAD: &str = "<link rel=stylesheet href=/card-map/6.23.0/maplibre-gl.css>";

const MJS: &[u8] = include_bytes!("../../../assets/maplibre/maplibre-gl.mjs");
const WORKER_MJS: &[u8] = include_bytes!("../../../assets/maplibre/maplibre-gl-worker.mjs");
const CSS: &[u8] = include_bytes!("../../../assets/maplibre/maplibre-gl.css");

/// A served file by its name under [`FILES`]: its type and bytes.
pub fn file(name: &str) -> Option<(&'static str, &'static [u8])> {
    match name {
        "maplibre-gl.mjs" => Some(("text/javascript", MJS)),
        "maplibre-gl-worker.mjs" => Some(("text/javascript", WORKER_MJS)),
        "maplibre-gl.css" => Some(("text/css", CSS)),
        _ => None,
    }
}

/// The map's script, for a shell whose nonce is `nonce`.
pub fn script(nonce: &str) -> String {
    format!(
        "<script type=module nonce={nonce}>import * as maplibregl from \"{FILES}/maplibre-gl.mjs\";\
const STYLES={{light:\"{LIGHT}\",dark:\"{DARK}\"}};\n{MAP_JS}</script>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    const SOURCE: &str = include_str!("../../../assets/maplibre/SOURCE");

    #[test]
    fn the_served_files_are_the_ones_the_source_describes() {
        // ADR 0095 d3: each file byte for byte as vendored, at the
        // version the path names, with its licence beside it.
        assert!(SOURCE.contains(&format!("Version: {VERSION}\n")));
        assert_eq!(FILES, format!("/card-map/{VERSION}"));
        for name in [
            "maplibre-gl.mjs",
            "maplibre-gl-worker.mjs",
            "maplibre-gl.css",
        ] {
            let (_, bytes) = file(name).unwrap();
            let sum: String = Sha256::digest(bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            assert!(
                SOURCE.contains(&format!("{name} {sum}\n")),
                "{name} isn't what SOURCE says: run scripts/vendor-maplibre.sh"
            );
        }
        let licence = include_str!("../../../assets/maplibre/LICENSE.txt");
        assert!(licence.contains("BSD") && licence.contains("MapLibre"));
        assert!(file("SOURCE").is_none() && file("../maplibre-gl.mjs").is_none());
    }

    #[test]
    fn the_map_script_reads_the_cards_numbers_and_names_no_address() {
        // ADR 0095 d5: the script holds no address of its own (the shell
        // gives it the styles), writes no markup from a card's text, and
        // takes no scroll-wheel zoom or rotation. Nor does MapLibre write
        // the style's attribution, HTML from outside: the credit is the
        // script's own fixed text.
        for no in [
            "http",
            "innerHTML",
            "eval(",
            "Function(",
            "fetch(",
            "postMessage",
        ] {
            assert!(!MAP_JS.contains(no), "{no}");
        }
        for yes in [
            "data-line",
            "scrollZoom: false",
            "dragRotate: false",
            "prefers-color-scheme: dark",
            "STYLES.dark",
            "STYLES.light",
            "NavigationControl",
            "attributionControl: false",
            "textContent = '© OpenFreeMap © OpenMapTiles © OpenStreetMap'",
        ] {
            assert!(MAP_JS.contains(yes), "{yes}");
        }
    }
}
