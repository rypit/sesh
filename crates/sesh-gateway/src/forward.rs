//! `sesh-gateway forward <port> <host:port>` (specs/054, ADR 0052): the
//! port of a service with no way out.
//!
//! Docker publishes a container's port only through a non-internal
//! network, and a non-internal network is a route to the internet.
//! Infisical, the model router and ntfy need a port on the host's
//! loopback but nothing outside (`sesh_core::layout::FORWARDERS`), so
//! each sits on internal networks only, and a forwarder
//! holds its port: it listens on `port` and joins every connection to
//! the one `host:port` it was started with, byte for byte. It reads no
//! setting, holds no secret and speaks no protocol; it is the gateway's
//! binary only so that it is one more image to build and pin.

use std::time::Duration;

use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;

/// At most this many connections at once; one more is closed at once.
pub const MAX_CONNECTIONS: usize = 256;

/// How long a connection waits for the service to answer.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// What a forwarder was started with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    /// The port it listens on, on every address of its container.
    pub port: u16,
    /// The one place it forwards to: a Compose service's name and port.
    pub target: String,
}

/// The arguments after `forward`: exactly a port and a `host:port`.
pub fn parse(args: &[String]) -> Result<Route, String> {
    let [port, target] = args else {
        return Err("usage: sesh-gateway forward <port> <host:port>".into());
    };
    let port = port
        .parse::<u16>()
        .ok()
        .filter(|p| *p != 0)
        .ok_or_else(|| format!("{port:?} isn't a port"))?;
    let (host, to) = target
        .rsplit_once(':')
        .ok_or_else(|| format!("{target:?} isn't host:port"))?;
    let host_ok = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    if !host_ok || to.parse::<u16>().ok().filter(|p| *p != 0).is_none() {
        return Err(format!("{target:?} isn't host:port"));
    }
    Ok(Route {
        port,
        target: target.clone(),
    })
}

/// Listens on `route.port` (IPv4: sesh's networks have no IPv6) and
/// forwards until the process ends.
pub async fn run(route: Route) -> std::io::Result<()> {
    let listener = TcpListener::bind(("0.0.0.0", route.port)).await?;
    eprintln!("sesh-gateway forward: :{} to {}", route.port, route.target);
    serve(listener, route.target).await
}

/// Joins each connection `listener` accepts to a new connection to
/// `target`. The name is looked up for each connection, so a restarted
/// service is found again.
pub async fn serve(listener: TcpListener, target: String) -> std::io::Result<()> {
    let slots = std::sync::Arc::new(Semaphore::new(MAX_CONNECTIONS));
    loop {
        let (mut inbound, _) = listener.accept().await?;
        let Ok(slot) = slots.clone().try_acquire_owned() else {
            drop(inbound);
            continue;
        };
        let target = target.clone();
        tokio::spawn(async move {
            let _slot = slot;
            let Ok(Ok(mut outbound)) =
                tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(&target)).await
            else {
                return;
            };
            let _ = inbound.set_nodelay(true);
            let _ = outbound.set_nodelay(true);
            let _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn it_takes_exactly_a_port_and_one_place() {
        assert_eq!(
            parse(&args(&["8080", "infisical:8080"])),
            Ok(Route {
                port: 8080,
                target: "infisical:8080".into()
            })
        );
        for bad in [
            &[][..],
            &["8080"][..],
            &["8080", "infisical:8080", "litellm:4000"][..],
            &["0", "infisical:8080"][..],
            &["http", "infisical:8080"][..],
            &["8080", "infisical"][..],
            &["8080", "infisical:0"][..],
            &["8080", ":8080"][..],
            &["8080", "http://infisical:8080"][..],
            &["8080", "secret store:8080"][..],
        ] {
            assert!(parse(&args(bad)).is_err(), "{bad:?}");
        }
    }

    #[tokio::test]
    async fn bytes_go_both_ways_to_the_one_place() {
        let service = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = service.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let (mut s, _) = service.accept().await.unwrap();
                tokio::spawn(async move {
                    let mut buf = [0u8; 5];
                    s.read_exact(&mut buf).await.unwrap();
                    s.write_all(&[b"got ", &buf[..]].concat()).await.unwrap();
                });
            }
        });
        let front = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let door = front.local_addr().unwrap();
        tokio::spawn(serve(front, at.to_string()));
        for _ in 0..3 {
            let mut c = TcpStream::connect(door).await.unwrap();
            c.write_all(b"hello").await.unwrap();
            let mut back = vec![];
            c.read_to_end(&mut back).await.unwrap();
            assert_eq!(back, b"got hello");
        }
    }

    #[tokio::test]
    async fn a_service_that_is_down_closes_the_connection() {
        let gone = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = gone.local_addr().unwrap();
        drop(gone);
        let front = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let door = front.local_addr().unwrap();
        tokio::spawn(serve(front, at.to_string()));
        let mut c = TcpStream::connect(door).await.unwrap();
        let mut back = vec![];
        let n = tokio::time::timeout(Duration::from_secs(5), c.read_to_end(&mut back))
            .await
            .expect("closed, not left open")
            .unwrap_or(0);
        assert_eq!(n, 0);
    }
}
