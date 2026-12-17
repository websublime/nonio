//! Spike Q18 harness: parse + check a map against REPO and print the report; SERVE=1 serves it in the viewer.
use std::path::Path;
use std::sync::Arc;
use nonio_core::parse_map;
use nonio_server::bridge::{Agent, AgentRequest, AgentResult, BoxFuture};
use nonio_server::maker::check_map;
use nonio_server::server::{start_server, ServerOptions, Viewer};
use nonio_server::store::{MapMeta, Store, StoredMap};
struct Nobody;
impl Agent for Nobody {
    fn ask(&self, _: AgentRequest) -> BoxFuture<AgentResult> { Box::pin(std::future::pending()) }
}
#[tokio::main]
async fn main() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = std::path::PathBuf::from(std::env::var("REPO").unwrap());
    let raw = std::fs::read_to_string(std::env::var("MAP").unwrap()).unwrap();
    let map = match parse_map(&serde_json::from_str(&raw).unwrap()) {
        Ok(m) => m,
        Err(p) => { println!("REFUSED\n{p:#?}"); return; }
    };
    let report = check_map(&map, &root).unwrap();
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    if std::env::var("SERVE").is_err() { return; }
    let now = "2026-12-17T10:00:00.000Z".to_string();
    let meta = MapMeta { id: "issues".into(), question: map.question.clone(), created_at: now.clone(), updated_at: now,
        commit: None, maker_session: None, explainer_session: None, cost: 0.0, parent: None };
    Store::new(&root).save(&StoredMap { meta, map, answers: Vec::new(), fixes: Default::default() }).unwrap();
    let mut o = ServerOptions::new(&root, Arc::new(Nobody));
    o.port = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(0);
    o.viewer = Some(Viewer::Dir(here.join("../../viewer/dist")));
    let server = start_server(o).await.unwrap();
    println!("{}", server.page_url(Some("issues")));
    let _keep = server;
    std::future::pending::<()>().await;
}
