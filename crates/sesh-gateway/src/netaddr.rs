//! The one rule for what is on the public internet (specs/010 R4,
//! specs/020 R2): the browser's egress proxy and the feed check both use
//! it, so the home network means the same thing everywhere.

use std::net::{IpAddr, Ipv4Addr};

/// Whether `ip` is on the public internet: never a private, shared
/// (CGNAT, which includes Tailscale), loopback, link-local, unique-local,
/// multicast, unspecified, documentation or metadata address.
pub fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => public_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return public_v4(v4);
            }
            // IPv4-compatible (::a.b.c.d, deprecated): judged as IPv4.
            if v6.segments()[..6].iter().all(|x| *x == 0) && !v6.is_loopback() {
                return !v6.is_unspecified() && public_v4(v6.to_ipv4().expect("compatible"));
            }
            let s = v6.segments();
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00 // unique local fc00::/7
                || (s[0] & 0xffc0) == 0xfe80 // link-local fe80::/10
                || (s[0] & 0xffc0) == 0xfec0 // site-local (deprecated)
                || (s[0] == 0x2001 && s[1] == 0x0db8) // documentation
                || (s[0] == 0x0064 && s[1] == 0xff9b) // NAT64 (could map to private v4)
                || s[0] == 0x2002) // 6to4 (embeds a v4 address)
        }
    }
}

fn public_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local() // 169.254/16, including cloud metadata
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || o[0] == 0 // 0.0.0.0/8
        || (o[0] == 100 && (o[1] & 0xc0) == 64) // 100.64/10: CGNAT, Tailscale
        || (o[0] == 192 && o[1] == 0 && o[2] == 0) // 192.0.0/24
        || (o[0] == 198 && (o[1] & 0xfe) == 18) // 198.18/15 benchmarking
        || o[0] >= 240) // reserved
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v4(a: u8, b: u8, c: u8, d: u8) -> IpAddr {
        IpAddr::V4(Ipv4Addr::new(a, b, c, d))
    }

    #[test]
    fn home_network_addresses_are_refused() {
        for ip in [
            v4(10, 0, 0, 1),
            v4(172, 16, 5, 4),
            v4(192, 168, 1, 1),
            v4(127, 0, 0, 1),
            v4(169, 254, 169, 254),
            v4(100, 100, 100, 100), // Tailscale
            v4(100, 64, 0, 1),
            v4(0, 0, 0, 0),
            v4(0, 1, 2, 3),
            v4(255, 255, 255, 255),
            v4(224, 0, 0, 1),
            v4(192, 0, 2, 1),
            v4(198, 18, 0, 1),
            v4(240, 0, 0, 1),
        ] {
            assert!(!public(ip), "{ip} must be refused");
        }
        for s in [
            "::1",
            "::",
            "fc00::1",
            "fd7a:115c:a1e0::1", // Tailscale's IPv6
            "fe80::1",
            "::ffff:192.168.1.1",
            "::ffff:127.0.0.1",
            "2001:db8::1",
            "64:ff9b::a00:1",
            "2002:a00:1::1",
            "ff02::1",
            "::127.0.0.1", // IPv4-compatible
            "::10.0.0.1",
        ] {
            let ip: IpAddr = s.parse().unwrap();
            assert!(!public(ip), "{s} must be refused");
        }
    }

    #[test]
    fn public_addresses_are_allowed() {
        for s in [
            "93.184.216.34",
            "1.1.1.1",
            "100.128.0.1",
            "2606:4700::1111",
            "::ffff:8.8.8.8",
        ] {
            assert!(public(s.parse().unwrap()), "{s}");
        }
    }
}
