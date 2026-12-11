//! Docs as facts (D35): with the scanner's Markdown facts, a box can name a section of a doc as its `symbol`, and an
//! `imports` arrow from a doc is a fact when the doc links to the other box's file. The checker itself has no rule
//! for docs: these are the rules for symbols and imports, on the facts a Markdown file gives.

mod common;

use common::*;
use nonio_core::check::ChangeKind;
use nonio_core::{CheckReport, Proof, Status};
use serde_json::{json, Value};

const GUIDE: &str = "# Guide\n\nStart with the [architecture](arch.md#facts-contract).\n\n## Scanning\n\nThe [scanner](../src/scan.ts) reads each file. See also `src/check.ts` and check().\n";
const ARCH: &str = "# Architecture\n\n## Facts contract\n\nEvery extractor gives the same facts.\n\n## Checker\n\nRe-reads the code.\n";

fn repo() -> tempfile::TempDir {
    let dir = tempfile::Builder::new().prefix("nonio-docs-").tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    write(dir.path(), "docs/guide.md", GUIDE);
    write(dir.path(), "docs/arch.md", ARCH);
    write(dir.path(), "src/scan.ts", "export function scan(file: string) {\n  return file.length;\n}\n");
    write(dir.path(), "src/check.ts", "export function check() {\n  return true;\n}\n");
    dir
}

fn node(id: &str, symbol: Option<&str>, file: &str, line: u32, text: &str) -> Value {
    let mut n = json!({
        "id": id, "area": "a", "name": id, "kind": "step",
        "evidence": [{ "file": file, "line": line, "text": text }],
    });
    if let Some(s) = symbol {
        n["symbol"] = json!(s);
    }
    n
}

fn edge(id: &str, from: &str, to: &str, file: &str, line: u32, text: &str) -> Value {
    json!({
        "id": id, "from": from, "to": to, "kind": "imports", "label": "links to",
        "evidence": [{ "file": file, "line": line, "text": text }],
    })
}

fn map(extra: impl FnOnce(&mut Value)) -> Value {
    let mut m = json!({
        "version": 1,
        "question": "How do the docs relate to the code?",
        "title": "Docs",
        "areas": [{ "id": "a", "label": "Docs and code" }],
        "nodes": [
            node("guide", Some("docs/guide.md#scanning"), "docs/guide.md", 5, "## Scanning"),
            node("contract", Some("docs/arch.md#facts-contract"), "docs/arch.md", 3, "## Facts contract"),
            node("scan", Some("src/scan.ts#scan"), "src/scan.ts", 1, "export function scan(file: string) {"),
            node("check", Some("src/check.ts#check"), "src/check.ts", 1, "export function check() {"),
        ],
        "edges": [
            edge("guide-contract", "guide", "contract", "docs/guide.md", 3, "[architecture](arch.md#facts-contract)"),
            edge("guide-scan", "guide", "scan", "docs/guide.md", 7, "[scanner](../src/scan.ts)"),
            edge("guide-check", "guide", "check", "docs/guide.md", 7, "`src/check.ts`"),
            edge("contract-guide", "contract", "guide", "docs/arch.md", 5, "Every extractor gives the same facts."),
        ],
        "absences": [],
        "tour": [],
    });
    extra(&mut m);
    m
}

fn check(root: &std::path::Path, m: &Value) -> CheckReport {
    let scanner = nonio_scan::Scanner::new(root, ["docs/guide.md", "docs/arch.md", "src/scan.ts", "src/check.ts"]);
    nonio_core::check(&load(m), root, &scanner, &nonio_core::CheckOptions::default()).unwrap()
}

#[test]
fn a_box_can_name_a_section_of_a_doc() {
    let dir = repo();
    let r = check(dir.path(), &map(|_| {}));
    for id in ["guide", "contract", "scan", "check"] {
        assert_eq!(r.nodes[id].status, Status::Confirmed, "{id}: {:?}", r.nodes[id].reasons);
    }
}

#[test]
fn a_box_naming_a_heading_the_doc_does_not_have_is_unconfirmed() {
    let dir = repo();
    let r = check(dir.path(), &map(|m| m["nodes"][1]["symbol"] = json!("docs/arch.md#the-contract")));
    assert_eq!(r.nodes["contract"].status, Status::Unconfirmed);
    assert_eq!(r.nodes["contract"].reasons, ["the code has no symbol docs/arch.md#the-contract"]);
}

#[test]
fn a_link_from_a_doc_to_a_doc_or_to_code_is_a_fact() {
    let dir = repo();
    let r = check(dir.path(), &map(|_| {}));
    for id in ["guide-contract", "guide-scan"] {
        assert_eq!((r.edges[id].status, r.edges[id].proof), (Status::Confirmed, Some(Proof::Fact)), "{id}");
    }
}

#[test]
fn a_path_or_a_name_in_the_text_is_not_a_link() {
    let dir = repo();
    let r = check(dir.path(), &map(|_| {}));
    // The guide writes `src/check.ts` and check() in its text, and links to neither (D16: never by name).
    assert_eq!(r.edges["guide-check"].status, Status::Unconfirmed);
    assert_eq!(r.edges["guide-check"].reasons, ["docs/guide.md doesn't import src/check.ts"]);
    // A link goes one way: the architecture page doesn't link back.
    assert_eq!(r.edges["contract-guide"].status, Status::Unconfirmed);
    assert_eq!(r.edges["contract-guide"].reasons, ["docs/arch.md doesn't import docs/guide.md"]);
}

#[test]
fn a_link_to_a_file_that_is_gone_stops_being_a_fact() {
    let dir = repo();
    std::fs::remove_file(dir.path().join("src/scan.ts")).unwrap();
    let r = check(dir.path(), &map(|_| {}));
    assert_eq!(r.nodes["scan"].status, Status::Unconfirmed);
    assert_eq!(r.edges["guide-scan"].status, Status::Unconfirmed);
}

#[test]
fn on_a_map_of_a_change_a_section_is_changed_when_its_text_is() {
    let dir = repo();
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-q", "-m", "docs"]);
    let now = ARCH.replace("Re-reads the code.", "Re-reads the code and the docs.") + "\n## Viewer\n\nDraws the map.\n";
    write(dir.path(), "docs/arch.md", &now);
    let m = map(|m| {
        m["since"] = json!("HEAD");
        let nodes = m["nodes"].as_array_mut().unwrap();
        nodes.push(node("checker", Some("docs/arch.md#checker"), "docs/arch.md", 7, "## Checker"));
        nodes.push(node("viewer", Some("docs/arch.md#viewer"), "docs/arch.md", 11, "## Viewer"));
        nodes.push(node("arch", Some("docs/arch.md#architecture"), "docs/arch.md", 1, "# Architecture"));
    });
    let r = check(dir.path(), &m);
    let kind = |id: &str| r.nodes[id].change.as_ref().map(|c| c.kind);
    assert_eq!(kind("contract"), None, "a section whose text is the same is not a change");
    assert_eq!(kind("checker"), Some(ChangeKind::Changed));
    assert_eq!(kind("viewer"), Some(ChangeKind::Added));
    assert_eq!(kind("arch"), Some(ChangeKind::Changed), "a section changes with the sections under it");
    assert_eq!(kind("guide"), None);
}

#[test]
fn a_static_html_page_is_a_doc_and_a_template_is_not() {
    let dir = repo();
    std::fs::create_dir_all(dir.path().join("site")).unwrap();
    write(
        dir.path(),
        "site/index.html",
        "<h1 id=\"start\">Start</h1>\n<p>Read the <a href=\"../docs/arch.md\">architecture</a>.</p>\n<script src=\"../src/scan.ts\"></script>\n",
    );
    write(dir.path(), "site/list.html", "<h1>{{ title }}</h1>\n<a href=\"../docs/arch.md\">architecture</a>\n");
    let m = map(|m| {
        let nodes = m["nodes"].as_array_mut().unwrap();
        nodes.push(node("start", Some("site/index.html#start"), "site/index.html", 1, "<h1 id=\"start\">Start</h1>"));
        nodes.push(node("list", None, "site/list.html", 1, "<h1>{{ title }}</h1>"));
        let edges = m["edges"].as_array_mut().unwrap();
        edges.push(edge("start-contract", "start", "contract", "site/index.html", 2, "<a href=\"../docs/arch.md\">"));
        edges.push(edge("start-scan", "start", "scan", "site/index.html", 3, "<script src=\"../src/scan.ts\">"));
        edges.push(edge("list-contract", "list", "contract", "site/list.html", 2, "<a href=\"../docs/arch.md\">"));
    });
    let files = ["docs/guide.md", "docs/arch.md", "src/scan.ts", "src/check.ts", "site/index.html", "site/list.html"];
    let scanner = nonio_scan::Scanner::new(dir.path(), files);
    let r = nonio_core::check(&load(&m), dir.path(), &scanner, &nonio_core::CheckOptions::default()).unwrap();
    assert_eq!(r.nodes["start"].status, Status::Confirmed, "{:?}", r.nodes["start"].reasons);
    for id in ["start-contract", "start-scan"] {
        assert_eq!((r.edges[id].status, r.edges[id].proof), (Status::Confirmed, Some(Proof::Fact)), "{id}");
    }
    // The template's link is written in it, but where it leads is decided when the page is served.
    assert_eq!(r.edges["list-contract"].status, Status::Unconfirmed);
    assert_eq!(r.edges["list-contract"].reasons, ["site/list.html doesn't import docs/arch.md"]);
}
