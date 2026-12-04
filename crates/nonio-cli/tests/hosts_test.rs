//! The repo `tools/hosts-test/setup.sh` makes for the check in each host (docs/hosts-test.md): two commits, the HTML
//! page for screens, and a container map exported from it the way the guide says. What the host's model draws is not
//! tested here (no model in CI); this keeps the repo and the export step the guide relies on working.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git").current_dir(dir).args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn setup_makes_the_shop_repo_and_a_container_map_from_it_exports() {
    let tmp = tempfile::tempdir().unwrap();
    let dest = tmp.path().join("nonio-shop");
    let out = Command::new("sh").arg(workspace().join("tools/hosts-test/setup.sh")).arg(&dest).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));

    // Two commits; the last one adds the cancel endpoint (question 2) and nothing is left uncommitted.
    let log = git(&dest, &["log", "--format=%s"]);
    assert_eq!(log.lines().collect::<Vec<_>>(), ["Let an order be cancelled", "Shop as it was"]);
    let changed = git(&dest, &["show", "--name-only", "--format=", "HEAD"]);
    assert!(changed.contains("OrderController.java") && changed.contains("OrderService.java"), "{changed}");
    assert!(git(&dest, &["status", "--porcelain"]).is_empty());
    assert!(dest.join("web/index.html").is_file());

    // A second run refuses to overwrite it.
    let again = Command::new("sh").arg(workspace().join("tools/hosts-test/setup.sh")).arg(&dest).output().unwrap();
    assert!(!again.status.success());

    // `nonio export <id>` in the repo, as the guide's export step runs it on the container map the host saved.
    let fixtures = workspace().join("crates/nonio-core/tests/fixtures");
    std::fs::create_dir_all(dest.join(".nonio/maps")).unwrap();
    std::fs::copy(fixtures.join("shop.containers.map.json"), dest.join(".nonio/maps/containers.json")).unwrap();
    let out =
        Command::new(env!("CARGO_BIN_EXE_nonio")).current_dir(&dest).args(["export", "containers"]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let dsl = String::from_utf8(out.stdout).unwrap();
    assert_eq!(dsl, std::fs::read_to_string(fixtures.join("export/shop.dsl")).unwrap());
    let out = Command::new(env!("CARGO_BIN_EXE_nonio"))
        .current_dir(&dest)
        .args(["export", "containers", "--format", "mermaid-c4"])
        .output()
        .unwrap();
    assert!(out.status.success() && out.stdout.starts_with(b"C4Container\n"));
}
