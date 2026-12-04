//! Phase 10 step 4 (D36): a checked container map as Structurizr DSL and Mermaid C4, with only what the check
//! confirmed and each part tagged with its proof. Compared with fixed output (`fixtures/export`).

mod common;

use common::*;
use nonio_core::export::{export, ExportError, ExportFormat};

fn files(root: &std::path::Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out
}

fn checked() -> (nonio_core::CodeMap, nonio_core::CheckReport) {
    checked_map("shop.containers.map.json")
}

fn checked_map(name: &str) -> (nonio_core::CodeMap, nonio_core::CheckReport) {
    let root = fixtures().join("shop");
    let scanner = nonio_scan::Scanner::new(&root, files(&root));
    let map = load(&json(name));
    let report = nonio_core::check(&map, &root, &scanner, &nonio_core::CheckOptions::default()).unwrap();
    (map, report)
}

fn expected(name: &str, got: &str) {
    let path = fixtures().join("export").join(name);
    if std::env::var_os("NONIO_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, got).unwrap();
    }
    pretty_assertions::assert_eq!(std::fs::read_to_string(&path).unwrap(), got);
}

#[test]
fn exports_the_confirmed_containers_as_structurizr_dsl() {
    let (map, report) = checked();
    let dsl = export(&map, &report, ExportFormat::Structurizr).unwrap();
    expected("shop.dsl", &dsl);
    // Confirmed by the code facts, tagged so; refused arrows are left out.
    assert!(dsl.contains("k_web -> k_api \"JSON/HTTP\" {\n            tags \"nonio:fact\""), "{dsl}");
    assert!(!dsl.contains("k_api -> k_web"));
    assert!(!dsl.contains("k_web -> k_nuxt"));
    // An arrow only its cited lines show is `text`.
    assert!(dsl.contains("shopper -> k_web \"browses orders\" {\n            tags \"nonio:text\""));
}

#[test]
fn exports_the_confirmed_containers_as_mermaid_c4() {
    let (map, report) = checked();
    let mermaid = export(&map, &report, ExportFormat::MermaidC4).unwrap();
    expected("shop.mmd", &mermaid);
    assert!(mermaid.contains("Rel(k_stock, k_db, \"SQL\", \"fact\")"), "{mermaid}");
    assert!(mermaid.contains("ContainerDb(k_db, \"Database\", \"Postgres\""));
}

#[test]
fn only_a_container_map_is_a_c4_model() {
    let (mut map, report) = checked();
    map.view = None;
    assert_eq!(export(&map, &report, ExportFormat::Structurizr), Err(ExportError::NotContainers));
}

#[test]
fn exports_a_context_map_as_a_system_context_view() {
    let (map, report) = checked_map("shop.context.map.json");
    // The system is the whole repo (the compose file's `services:` line), and both outside systems are facts.
    assert!(report.nodes.values().all(|n| n.status == nonio_core::Status::Confirmed), "{:?}", report.nodes);
    for id in ["shop-stripe", "shop-resend"] {
        assert_eq!(report.edges[id].proof, Some(nonio_core::Proof::Fact), "{id}: {:?}", report.edges[id].reasons);
    }
    let dsl = export(&map, &report, ExportFormat::Structurizr).unwrap();
    expected("shop.context.dsl", &dsl);
    assert!(dsl.contains("shop = softwareSystem \"Shop\""), "{dsl}");
    assert!(dsl.contains("systemContext shop \"shop_context\""), "{dsl}");
    assert!(!dsl.contains(" container "), "{dsl}");
    let mermaid = export(&map, &report, ExportFormat::MermaidC4).unwrap();
    expected("shop.context.mmd", &mermaid);
    assert!(mermaid.starts_with("C4Context\n"), "{mermaid}");
    assert!(mermaid.contains("Person(shopper,") && mermaid.contains("System(shop, \"Shop\""), "{mermaid}");
    assert!(mermaid.contains("Rel(shop, stripe, \"takes payments\", \"fact\")"), "{mermaid}");
}
