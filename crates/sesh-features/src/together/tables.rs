//! Every registered feature's tables (moved from the core's
//! `testing/mod.rs`, `data.rs` and `declare.rs`, specs/116).

use sesh_gateway_core::declare::schema_json;

/// `sesh up` records each schema step under its part's name: `core`
/// or a feature's id, which may hold underscores. The record's table,
/// as `gateway.sql` makes it, takes every part the registry declares.
#[tokio::test]
async fn every_schema_part_can_be_recorded() {
    let sql = include_str!("../../../../deploy/postgres/gateway.sql");
    let start = sql
        .find("CREATE TABLE IF NOT EXISTS schema_steps")
        .expect("gateway.sql makes schema_steps");
    let end = start + sql[start..].find(");").expect("its end") + 2;
    let (db, _) = sesh_gateway_core::testing::fresh().await;
    db.batch_execute(&sql[start..end]).await.unwrap();
    let parts = std::iter::once("core").chain(
        crate::REGISTRY
            .iter()
            .chain(crate::TESTS)
            .filter(|f| !f.keeps.schema.steps.is_empty())
            .map(|f| f.id),
    );
    for part in parts {
        db.execute(
            "INSERT INTO schema_steps (part, n, sesh) VALUES ($1, 1, 'test')",
            &[&part],
        )
        .await
        .unwrap_or_else(|e| panic!("recording a step of {part}: {e:?}"));
    }
}

#[tokio::test]
async fn every_agent_column_of_the_core_and_the_features_is_a_uuid() {
    // ADR 0073 d6: a column named agent holds an agent's id and nothing
    // else, so Postgres refuses anything that isn't a UUID.
    let mut schemas = vec![&sesh_gateway_core::tables::SCHEMA];
    schemas.extend(crate::REGISTRY.iter().map(|f| &f.keeps.schema));
    let db = sesh_gateway_core::testing::with_schemas(&schemas).await;
    let cols = db
        .admin_rows(
            "SELECT table_name::text, data_type::text FROM information_schema.columns \
             WHERE table_schema = 'public' AND column_name = 'agent' ORDER BY 1",
        )
        .await;
    let tables: Vec<String> = cols.iter().map(|r| r.get(0)).collect();
    for t in [
        "audit",
        "asks",
        "runs",
        "schedules",
        "jobs",
        "browser_downloads",
    ] {
        assert!(tables.iter().any(|x| x == t), "{t} in {tables:?}");
    }
    for r in &cols {
        assert_eq!(r.get::<_, String>(1), "uuid", "{}", r.get::<_, String>(0));
    }
}

#[test]
fn the_schema_json_lists_every_registered_features_part() {
    // The real registry's half of the core's
    // `the_schema_json_lists_each_features_steps_and_tables`.
    let all = schema_json(&sesh_gateway_core::tables::SCHEMA, crate::REGISTRY, "gw").unwrap();
    let ids: Vec<&str> = all["features"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f["id"].as_str())
        .collect();
    assert_eq!(
        ids,
        crate::REGISTRY.iter().map(|f| f.id).collect::<Vec<_>>()
    );
}
