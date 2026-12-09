//! The seam to ntfy (ADR 0043 d9; constitution VIII): the only module
//! that knows how a notification is published. It sends what the core
//! wrote (`core/notify.rs`) to one person's topic, with at most one `view`
//! action carrying the link; the link's secret, if any, is in its
//! fragment. A failure names no address, topic or content.

use crate::core::effects::NotifyDown;
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use std::time::Duration;

/// One notification as ntfy publishes it: every word the core's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    /// The person's own topic (`users.toml`).
    pub topic: String,
    pub title: String,
    pub message: String,
    /// Where the `view` action goes; empty: no action.
    pub link: String,
}

/// Publishing one message.
pub trait Publish: Send + Sync {
    fn publish<'a>(&'a self, m: &'a Message) -> BoxFuture<'a, Result<(), NotifyDown>>;
}

/// ntfy, with the gateway's own login (it may only write the topics).
pub struct Ntfy {
    base: String,
    user: String,
    password: String,
    http: reqwest::Client,
}

impl Ntfy {
    pub fn new(base: &str, user: &str, password: &str) -> Ntfy {
        Ntfy {
            base: base.trim_end_matches('/').to_string(),
            user: user.to_string(),
            password: password.to_string(),
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(10))
                .no_proxy()
                .build()
                .unwrap_or_default(),
        }
    }

    /// The publish body: exactly one `view` action carrying the link, or
    /// none without a link (L-OTH-026).
    pub fn body(m: &Message) -> Value {
        let mut b = json!({
            "topic": m.topic,
            "title": m.title,
            "message": m.message,
            "priority": 4,
        });
        if !m.link.is_empty() {
            b["actions"] =
                json!([{"action": "view", "label": "Open", "url": m.link, "clear": true}]);
        }
        b
    }
}

impl Publish for Ntfy {
    fn publish<'a>(&'a self, m: &'a Message) -> BoxFuture<'a, Result<(), NotifyDown>> {
        Box::pin(async move {
            if self.base.is_empty() || m.topic.is_empty() {
                return Err(NotifyDown);
            }
            let r = self
                .http
                .post(format!("{}/", self.base))
                .basic_auth(&self.user, Some(&self.password))
                .json(&Self::body(m))
                .send()
                .await
                .map_err(|_| NotifyDown)?;
            // The reply is ntfy's echo of the message: never read.
            if r.status().is_success() {
                Ok(())
            } else {
                Err(NotifyDown)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::extract::State;
    use axum::http::HeaderMap;
    use axum::routing::post;
    use std::sync::{Arc, Mutex};

    type Seen = Arc<Mutex<Vec<(Option<String>, Value)>>>;

    async fn fake() -> (String, Seen) {
        let seen: Seen = Arc::default();
        let app = Router::new()
            .route(
                "/",
                post(
                    |State(s): State<Seen>, h: HeaderMap, axum::Json(b): axum::Json<Value>| async move {
                        let auth = h
                            .get("authorization")
                            .and_then(|v| v.to_str().ok())
                            .map(str::to_string);
                        s.lock().unwrap().push((auth, b));
                        "{}"
                    },
                ),
            )
            .with_state(seen.clone());
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await });
        (base, seen)
    }

    #[tokio::test]
    async fn a_message_goes_to_its_topic_with_one_view_action_or_none() {
        // L-OTH-026
        let (base, seen) = fake().await;
        let n = Ntfy::new(&base, "gateway", "pw");
        let m = Message {
            topic: "topic-ana".into(),
            title: "t".into(),
            message: "m".into(),
            link: "http://cards/c/core/ask/1#s".into(),
        };
        n.publish(&m).await.unwrap();
        n.publish(&Message {
            link: String::new(),
            ..m.clone()
        })
        .await
        .unwrap();
        let got = seen.lock().unwrap().clone();
        assert_eq!(got.len(), 2);
        assert!(got[0].0.as_deref().unwrap().starts_with("Basic "));
        assert_eq!(got[0].1["topic"], "topic-ana");
        assert_eq!(got[0].1["actions"].as_array().unwrap().len(), 1);
        assert_eq!(got[0].1["actions"][0]["action"], "view");
        assert_eq!(got[0].1["actions"][0]["url"], m.link);
        assert!(got[1].1.get("actions").is_none());
        // No topic, or no ntfy: down, nothing sent.
        assert!(
            n.publish(&Message {
                topic: String::new(),
                ..m.clone()
            })
            .await
            .is_err()
        );
        assert!(
            Ntfy::new("http://127.0.0.1:9", "u", "p")
                .publish(&m)
                .await
                .is_err()
        );
    }
}
