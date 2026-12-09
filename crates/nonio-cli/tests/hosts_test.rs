//! The repo `tools/hosts-test/setup.sh` makes for the check in each host (docs/hosts-test.md): two commits, the HTML
//! page for screens, the Markdown pages for the docs map, and a container map exported from it the way the guide says. What the host's model draws is not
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
    // The docs of the docs map (step 6b) link to files that are there, and to one page that isn't.
    let orders = std::fs::read_to_string(dest.join("docs/orders.md")).unwrap();
    assert!(orders.contains("(../backend/src/main/java/com/shop/orders/OrderController.java)"));
    assert!(dest.join("docs/../backend/src/main/java/com/shop/orders/OrderController.java").is_file());
    assert!(dest.join("docs/payments.md").is_file() && dest.join("web/src/components/PayButton.tsx").is_file());
    assert!(orders.contains("(refunds.md)") && !dest.join("docs/refunds.md").exists());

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

/// Step 6b of the guide: what the checker decides about a docs map of the shop, as the guide's table says it.
#[test]
fn the_docs_map_of_the_shop_checks_as_the_guide_says() {
    use nonio_core::{Proof, Status};
    use serde_json::json;

    let tmp = tempfile::tempdir().unwrap();
    let dest = tmp.path().join("nonio-shop");
    let out = Command::new("sh").arg(workspace().join("tools/hosts-test/setup.sh")).arg(&dest).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));

    let ctl = "backend/src/main/java/com/shop/orders/OrderController.java";
    let invoices = "backend/src/main/kotlin/com/shop/billing/InvoiceController.kt";
    let line_of = |file: &str, text: &str| {
        let src = std::fs::read_to_string(dest.join(file)).unwrap();
        let at = src.lines().position(|l| l.contains(text)).unwrap_or_else(|| panic!("{text} not in {file}"));
        (at + 1, src.lines().nth(at).unwrap().trim().to_string())
    };
    let cite = |file: &str, text: &str| {
        let (line, text) = line_of(file, text);
        json!([{ "file": file, "line": line, "text": text }])
    };
    let node = |id: &str, symbol: Option<&str>, file: &str, text: &str| {
        let mut n = json!({ "id": id, "area": "a", "name": id, "kind": "step", "evidence": cite(file, text) });
        if let Some(s) = symbol {
            n["symbol"] = json!(s);
        }
        n
    };
    let edge = |id: &str, from: &str, to: &str, file: &str, text: &str| json!({ "id": id, "from": from, "to": to, "kind": "imports", "label": "links to", "evidence": cite(file, text) });
    let map = json!({
        "version": 1,
        "question": "What do the docs say about orders and payments, and which code do they point to?",
        "title": "Docs",
        "areas": [{ "id": "a", "label": "Docs and code" }],
        "nodes": [
            node("listing", Some("docs/orders.md#listing-orders"), "docs/orders.md", "## Listing orders"),
            node("paying", Some("docs/orders.md#paying-an-invoice"), "docs/orders.md", "## Paying an invoice"),
            node("button-doc", Some("docs/payments.md#the-pay-button"), "docs/payments.md", "## The pay button"),
            node("refunds", Some("docs/refunds.md#refunds"), "docs/orders.md", "[Refunds](refunds.md)"),
            node("orders", None, ctl, "class OrderController"),
            node("button", None, "web/src/components/PayButton.tsx", "PayButton"),
            node("invoices", None, invoices, "class InvoiceController"),
        ],
        "edges": [
            edge("listing-orders", "listing", "orders", "docs/orders.md", "[order controller]"),
            edge("paying-button-doc", "paying", "button-doc", "docs/orders.md", "[Payments]"),
            edge("button-doc-button", "button-doc", "button", "docs/payments.md", "[PayButton]"),
            edge("button-doc-invoices", "button-doc", "invoices", "docs/payments.md", "InvoiceController.pay"),
            edge("paying-refunds", "paying", "refunds", "docs/orders.md", "[Refunds](refunds.md)"),
            edge("orders-listing", "orders", "listing", ctl, "class OrderController"),
        ],
        "absences": [],
        "tour": [],
    });
    let map = nonio_core::parse_map(&map).unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let r = nonio_server::maker::check_map(&map, &dest).unwrap();

    for id in ["listing", "paying", "button-doc", "orders", "button", "invoices"] {
        assert_eq!(r.nodes[id].status, Status::Confirmed, "{id}: {:?}", r.nodes[id].reasons);
    }
    assert_eq!(r.nodes["refunds"].status, Status::Unconfirmed);
    for id in ["listing-orders", "paying-button-doc", "button-doc-button"] {
        assert_eq!((r.edges[id].status, r.edges[id].proof), (Status::Confirmed, Some(Proof::Fact)), "{id}");
    }
    for id in ["button-doc-invoices", "paying-refunds", "orders-listing"] {
        assert_eq!(r.edges[id].status, Status::Unconfirmed, "{id}");
    }
}
