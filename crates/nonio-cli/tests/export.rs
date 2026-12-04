//! `nonio export`: a container map, checked against the repo, printed as a C4 model.

use std::path::PathBuf;
use std::process::Command;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../nonio-core/tests/fixtures")
}

fn nonio(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_nonio")).args(args).output().unwrap();
    (out.status.success(), String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap())
}

#[test]
fn prints_a_checked_container_map_as_structurizr_or_mermaid() {
    let map = fixtures().join("shop.containers.map.json");
    let repo = fixtures().join("shop");
    let (map, repo) = (map.to_str().unwrap(), repo.to_str().unwrap());
    let (ok, dsl, err) = nonio(&["export", map, "--repo", repo]);
    assert!(ok, "{err}");
    assert_eq!(dsl, std::fs::read_to_string(fixtures().join("export/shop.dsl")).unwrap());
    let (ok, mermaid, err) = nonio(&["export", map, "--repo", repo, "--format", "mermaid-c4"]);
    assert!(ok, "{err}");
    assert!(mermaid.starts_with("C4Container\n"));
}

#[test]
fn says_what_is_wrong() {
    let (ok, _, err) = nonio(&["export"]);
    assert!(!ok && err.contains("name the map"), "{err}");
    let map = fixtures().join("shop.containers.map.json");
    let (ok, _, err) = nonio(&["export", map.to_str().unwrap(), "--format", "plantuml"]);
    assert!(!ok && err.contains("structurizr or mermaid-c4"), "{err}");
    let (ok, _, err) = nonio(&["export", "no-such-map", "--repo", fixtures().join("shop").to_str().unwrap()]);
    assert!(!ok && err.contains("can't read"), "{err}");
}
