//! The operator's side of the index (specs/027 contracts/index-and-cli.md):
//! its status, a rebuild, and the fixed question set. Counts and times
//! only: no title, passage or query leaves through here.

use super::*;

/// `GET /admin/search/status`.
pub(super) async fn search_status(State(gw): State<Arc<Gateway>>, headers: HeaderMap) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let s = &gw.settings.search;
    let served = |alias: &str| gw.channel.serves(alias);
    let embed = json!({
        "configured": served(crate::model::EMBED.alias),
        "dimensions": s.dimensions,
        "model": s.embed_model,
    });
    let rerank = json!({"configured": served(crate::model::RERANK.alias)});
    let tag = s.embed_tag().unwrap_or_default();
    let counts = match gw.index.status(&tag).await {
        Ok(c) => c,
        Err(e) => {
            return Json(
                json!({"state": "unavailable", "message": e, "embed": embed, "rerank": rerank}),
            )
            .into_response();
        }
    };
    let counts: Vec<Value> = counts
        .iter()
        // Passages wait only when there is a model to embed them.
        .map(|c| {
            json!({"owner": c.owner, "kind": c.kind, "items": c.items, "passages": c.passages,
            "waiting": if s.dimensions.is_some() { c.waiting } else { 0 }, "expiring": c.expiring})
        })
        .collect();
    use std::sync::atomic::Ordering::Relaxed;
    Json(json!({
        "state": "ok",
        "counts": counts,
        "pruned": gw.index.pruned.load(Relaxed),
        "rerank_skipped": gw.index.rerank_skipped.load(Relaxed),
        "embed": embed,
        "rerank": rerank,
        // The vector column's size in the database, to compare with the setting.
        "column": gw.index.vector_size().await.ok().flatten(),
    }))
    .into_response()
}

/// `POST /admin/search/rebuild` `{owner?}`: marks passages to be embedded
/// again. Search keeps answering meanwhile.
pub(super) async fn search_rebuild(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let owner = b["owner"].as_str();
    if owner.is_some_and(|o| !owners(&gw).iter().any(|x| x == o)) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match gw.index.rebuild(owner).await {
        Ok(n) => {
            gw.index.changed.notify_one();
            audit(
                &gw,
                "operator",
                Some("search"),
                Some("rebuild"),
                "allowed",
                format!("{n} passages, {}", owner.unwrap_or("everyone")),
            )
            .await;
            Json(json!({"marked": n})).into_response()
        }
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

/// `POST /admin/search/check`: the fixed question set against the
/// configured models, in a scratch owner removed afterwards.
pub(super) async fn search_check(State(gw): State<Arc<Gateway>>, headers: HeaderMap) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match crate::index::check::run(&gw).await {
        Ok(report) => Json(report.to_json()).into_response(),
        Err(e) => (StatusCode::SERVICE_UNAVAILABLE, Json(json!({"message": e}))).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Audit;
    use crate::calls::tests::gateway;
    use crate::index::Put;
    use sesh_core::GatewaySettings;

    async fn serve(gw: Arc<Gateway>) -> String {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, admin_router(gw)).await });
        url
    }

    #[tokio::test]
    async fn the_operator_sees_counts_runs_the_check_and_marks_a_rebuild() {
        let mut gw = gateway(Audit::memory(), GatewaySettings::default());
        gw.admin_token = Some("admin-token".into());
        let gw = Arc::new(gw);
        let p = Put {
            owner: "ana",
            kind: "memory",
            r#ref: "f1",
            title: "",
            fields: json!({}),
            body: "A private fact about marmalade.",
            ttl: Some(60),
        };
        gw.index
            .put(&gw.settings.search, p, crate::approvals::now())
            .await
            .unwrap();
        let url = serve(gw.clone()).await;
        let http = reqwest::Client::new();
        for (method, path) in [
            ("GET", "/admin/search/status"),
            ("POST", "/admin/search/rebuild"),
            ("POST", "/admin/search/check"),
        ] {
            let r = if method == "GET" {
                http.get(format!("{url}{path}"))
            } else {
                http.post(format!("{url}{path}")).json(&json!({}))
            };
            assert_eq!(r.send().await.unwrap().status(), 401, "{path}");
        }
        let get = async |path: &str| -> Value {
            let r = http
                .get(format!("{url}{path}"))
                .bearer_auth("admin-token")
                .send()
                .await
                .unwrap();
            r.json().await.unwrap()
        };
        let post = async |path: &str, body: Value| {
            http.post(format!("{url}{path}"))
                .bearer_auth("admin-token")
                .json(&body)
                .send()
                .await
                .unwrap()
        };
        let s = get("/admin/search/status").await;
        assert_eq!(s["state"], "ok");
        assert_eq!(
            s["counts"],
            json!([{"owner": "ana", "kind": "memory", "items": 1, "passages": 1, "waiting": 0, "expiring": 1}])
        );
        // No models here: the status says so, and nothing waits for one.
        assert_eq!(
            s["embed"],
            json!({"configured": false, "dimensions": null, "model": ""})
        );
        assert_eq!(s["rerank"]["configured"], false);
        assert!(!s.to_string().contains("marmalade"), "{s}");
        // The check answers with numbers, and leaves nothing behind.
        let r: Value = post("/admin/search/check", json!({}))
            .await
            .json()
            .await
            .unwrap();
        assert_eq!(r["questions"], 40);
        assert_eq!(r["phrase"], json!({"asked": 10, "found": 10}));
        assert_eq!(r["meaning"], false);
        let s = get("/admin/search/status").await;
        assert_eq!(
            s["counts"].as_array().unwrap().len(),
            1,
            "the scratch owner is gone: {s}"
        );
        // A rebuild is for a person there is, or for everyone.
        assert_eq!(
            post("/admin/search/rebuild", json!({"owner": "zed"}))
                .await
                .status(),
            404
        );
        let r: Value = post("/admin/search/rebuild", json!({"owner": "ana"}))
            .await
            .json()
            .await
            .unwrap();
        assert_eq!(r["marked"], 1);
        let r: Value = post("/admin/search/rebuild", json!({}))
            .await
            .json()
            .await
            .unwrap();
        assert_eq!(r["marked"], 1);
        let e = gw.audit.entries();
        assert_eq!(
            e.iter()
                .filter(|x| x.method.as_deref() == Some("rebuild"))
                .count(),
            2
        );
        assert!(!format!("{e:?}").contains("marmalade"));
    }
}
