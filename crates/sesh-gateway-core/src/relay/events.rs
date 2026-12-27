//! The person's events (contracts/app-api.md §6): what changed in their
//! chats, as it happens, for their own signed-in page only.

use super::{Relay, refused, who};
use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use std::sync::Arc;
use std::time::Duration;

/// How often a quiet stream says it is still there.
pub const KEEP_ALIVE: Duration = Duration::from_secs(25);

/// `GET /api/events`.
pub(super) async fn events(State(r): State<Arc<Relay>>, req: Request) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    let mut rx = r.kernel.chat_events.listen(&s.owner);
    let stream = async_stream(move |tx| async move {
        loop {
            let ev = tokio::select! {
                e = rx.recv() => e,
                () = tokio::time::sleep(KEEP_ALIVE) => {
                    if tx.send(Ok(Bytes::from_static(b": keep-alive\n\n"))).await.is_err() {
                        return;
                    }
                    continue;
                }
            };
            let b = match ev {
                Ok(e) => Bytes::from(format!("event: {}\ndata: {}\n\n", e.name, e.data)),
                // Behind: the page reloads what it shows.
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    Bytes::from_static(b"event: reload\ndata: {}\n\n")
                }
                Err(_) => return,
            };
            if tx.send(Ok(b)).await.is_err() {
                return;
            }
        }
    });
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header(header::CACHE_CONTROL, "no-cache")
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
}

type Tx = tokio::sync::mpsc::Sender<Result<Bytes, std::io::Error>>;

/// A stream fed by `f` in a task of its own, which ends when nobody
/// reads.
fn async_stream<F, Fut>(f: F) -> impl futures_util::Stream<Item = Result<Bytes, std::io::Error>>
where
    F: FnOnce(Tx) -> Fut,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    let (tx, rx) = tokio::sync::mpsc::channel(16);
    tokio::spawn(f(tx));
    futures_util::stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|item| (item, rx))
    })
}
