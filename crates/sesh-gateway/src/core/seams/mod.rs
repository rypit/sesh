//! The seams the core owns (ADR 0043 d9; constitution VIII): one module
//! for each outside service the core, or several features, use
//! (`geocode`: Nominatim, for `places` and `weather`; ADR 0051;
//! `google_drive`: Drive's MCP server, for the Google features; ADR 0083). Each is
//! the only module that knows its service's protocol; the rest of the
//! core holds a trait or a client from here.

pub mod converter;
pub mod executor;
pub mod geocode;
pub mod google_drive;
pub mod keys;
pub mod model;
pub mod ntfy;
pub mod oauth;
pub mod runtime;
pub mod secrets;
pub mod webui;

use crate::core::declare::{Hosts, Outside};

/// The outside services the core reaches for several features (ADR
/// 0051): a feature that uses one declares this very `Outside`, so the
/// operator's address for it and the handle's checks are the same for
/// every feature, and no feature declares it otherwise.
pub const SHARED: &[Outside] = &[geocode::NOMINATIM, google_drive::DRIVE];

/// The shared service `o` names, if it names one; whether it is declared
/// as the core declares it.
pub fn shared(o: &Outside) -> Option<bool> {
    let core = SHARED.iter().find(|s| s.component == o.component)?;
    let same_hosts = match (core.hosts, o.hosts) {
        (Hosts::At(a), Hosts::At(b)) => a == b,
        (Hosts::Public, Hosts::Public) => true,
        _ => false,
    };
    Some(same_hosts && core.reply_max == o.reply_max && core.secs == o.secs)
}
