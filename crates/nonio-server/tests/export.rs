//! A saved container map as a C4 model: the page's download (`/api/maps/{id}/export`) and the `nonio_export` tool give
//! the same text `nonio export` prints.

mod common;

use std::collections::BTreeMap;

use common::web::*;
use common::*;
use nonio_core::export::ExportFormat;
use nonio_core::format::CodeMap;
use nonio_server::export::export_saved;
use nonio_server::server::{start_server, ServerOptions, TOKEN_HEADER};
use nonio_server::store::{MapMeta, Store, StoredMap};

fn save(root: &std::path::Path, id: &str, map: CodeMap) {
    let meta = MapMeta {
        id: id.into(),
        question: map.question.clone(),
        created_at: "2026-12-04T00:00:00Z".into(),
        updated_at: "2026-12-04T00:00:00Z".into(),
        commit: None,
        maker_session: None,
        explainer_session: None,
        cost: 0.0,
        parent: None,
    };
    Store::new(root).save(&StoredMap { meta, map, answers: vec![], fixes: BTreeMap::new() }).unwrap();
}

fn containers_map() -> CodeMap {
    serde_json::from_str(&std::fs::read_to_string(core_fixtures().join("shop.containers.map.json")).unwrap()).unwrap()
}

fn blessed(file: &str) -> String {
    std::fs::read_to_string(core_fixtures().join("export").join(file)).unwrap()
}

#[test]
fn exports_a_saved_container_map_and_says_why_it_cannot() {
    let dir = copy_shop();
    save(dir.path(), "shop-containers", containers_map());
    assert_eq!(export_saved(dir.path(), "shop-containers", ExportFormat::Structurizr).unwrap(), blessed("shop.dsl"));
    assert_eq!(export_saved(dir.path(), "shop-containers", ExportFormat::MermaidC4).unwrap(), blessed("shop.mmd"));
    assert_eq!(export_saved(dir.path(), "nope", ExportFormat::Structurizr).unwrap_err(), "No saved map nope.");
    let mut flow = containers_map();
    flow.view = None;
    save(dir.path(), "shop-flow", flow);
    let e = export_saved(dir.path(), "shop-flow", ExportFormat::Structurizr).unwrap_err();
    assert!(e.starts_with("Only a container or context map"), "{e}");
}

#[tokio::test]
async fn the_page_downloads_it_as_a_file() {
    let dir = copy_shop();
    save(dir.path(), "shop-containers", containers_map());
    let server = start_server(ServerOptions::new(dir.path(), ScriptedAgent::new(vec![]))).await.unwrap();
    let token = [(TOKEN_HEADER, server.token.as_str())];
    let r = raw(server.port, "GET", "/api/maps/shop-containers/export", &token, None).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.text, blessed("shop.dsl"));
    assert!(
        r.headers.to_ascii_lowercase().contains("content-disposition: attachment; filename=\"shop-containers.dsl\""),
        "{}",
        r.headers
    );
    let r = raw(server.port, "GET", "/api/maps/shop-containers/export?format=mermaid-c4", &token, None).await;
    assert_eq!((r.status, r.text), (200, blessed("shop.mmd")));
    assert_eq!(
        raw(server.port, "GET", "/api/maps/shop-containers/export?format=plantuml", &token, None).await.status,
        400
    );
    assert_eq!(raw(server.port, "GET", "/api/maps/nope/export", &token, None).await.status, 422);
    // Like every other API call, only with the token.
    assert_eq!(raw(server.port, "GET", "/api/maps/shop-containers/export", &[], None).await.status, 401);
}
