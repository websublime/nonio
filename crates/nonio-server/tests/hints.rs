//! The head start, and compared with the recorded one on the care
//! app (`tests/fixtures/prompts/head-start.txt`).

mod common;

use std::fs;

use common::*;
use nonio_server::hints::{head_start, head_start_for, symbols_by_file};
use nonio_server::prompts::Scope;
use pretty_assertions::assert_eq;

#[test]
fn is_the_recorded_one_on_the_care_app() {
    let root = copy_care_app();
    assert_eq!(head_start(root.path()).text, fs::read_to_string(fixtures().join("prompts/head-start.txt")).unwrap());
}

#[test]
fn leaves_tests_and_fixtures_out_of_every_section() {
    let root = copy_care_app();
    fs::create_dir_all(root.path().join("test/fixtures/copy")).unwrap();
    fs::copy(root.path().join("src/server/routes.ts"), root.path().join("test/fixtures/copy/routes.ts")).unwrap();
    let text = head_start(root.path()).text;
    assert!(text.contains("src/server/routes.ts#convertPatient"));
    assert!(!text.contains("test/fixtures"));
}

#[test]
fn lists_function_names_in_a_small_repo_and_says_why_it_does_not_in_a_big_one() {
    let root = copy_care_app();
    assert!(head_start(root.path()).text.contains("Functions by file (use these exact names"));
    fs::create_dir_all(root.path().join("src/many")).unwrap();
    for i in 0..160 {
        fs::write(root.path().join(format!("src/many/f{i}.ts")), format!("export function f{i}() {{ return {i}; }}\n"))
            .unwrap();
    }
    let text = head_start(root.path()).text;
    assert!(text.contains("Functions by file: not listed"));
    assert!(!text.contains("src/many/f1.ts"));
    assert!(text.contains("src/server/routes.ts#convertPatient"));
}

fn with_docs() -> tempfile::TempDir {
    let root = copy_care_app();
    fs::create_dir_all(root.path().join("docs")).unwrap();
    fs::write(
        root.path().join("docs/guide.md"),
        "# Guide\n\n## Converting a patient\n\nSee [the routes](../src/server/routes.ts) and the [design](design.md#why).\n",
    )
    .unwrap();
    fs::write(root.path().join("docs/design.md"), "# Design\n\n## Why\n\nBecause.\n").unwrap();
    root
}

#[test]
fn docs_change_nothing_in_the_head_start_unless_the_map_draws_them() {
    let root = with_docs();
    let text = head_start(root.path()).text;
    let recorded = fs::read_to_string(fixtures().join("prompts/head-start.txt")).unwrap();
    // Only the folder count knows the docs are there.
    let differs: Vec<(&str, &str)> = text.lines().zip(recorded.lines()).filter(|(a, b)| a != b).collect();
    assert_eq!(text.lines().count(), recorded.lines().count() + 1, "{text}");
    assert!(differs.iter().all(|(a, _)| !a.contains(".md")), "{differs:?}");
    assert!(!text.contains("Docs (sections by file") && !text.contains("guide.md"));
}

#[test]
fn a_map_that_draws_the_docs_gets_their_sections_and_links() {
    let root = with_docs();
    let text = head_start_for(root.path(), Scope::Docs).text;
    let from = text.find("Docs (sections by file").unwrap_or_else(|| panic!("{text}"));
    let lines: Vec<&str> = text[from..].lines().skip(1).take_while(|l| !l.is_empty()).collect();
    assert_eq!(
        lines,
        [
            "  - docs/design.md: design, why",
            "  - docs/guide.md: guide, converting-a-patient",
            "      links to: src/server/routes.ts, docs/design.md",
        ]
    );
    // The rest is the head start any map gets.
    assert!(text.starts_with(&head_start(root.path()).text.lines().next().unwrap().to_string()));
    assert!(text.contains("Functions by file (use these exact names"));
}

#[test]
fn a_static_html_page_is_listed_with_the_docs_and_a_template_is_not() {
    let root = with_docs();
    fs::create_dir_all(root.path().join("site")).unwrap();
    fs::write(
        root.path().join("site/index.html"),
        "<h1 id=\"home\">Home</h1>\n<a href=\"../docs/guide.md\">guide</a>\n<h2>Getting started</h2>\n",
    )
    .unwrap();
    fs::write(root.path().join("site/list.html"), "<h1>{{ title }}</h1>\n<a href=\"../docs/guide.md\">guide</a>\n")
        .unwrap();
    let text = head_start_for(root.path(), Scope::Docs).text;
    assert!(text.contains("  - site/index.html: home, getting-started\n      links to: docs/guide.md"), "{text}");
    assert!(!text.contains("site/list.html"));
    // Without the flag, the head start is the one any map gets.
    assert!(!head_start(root.path()).text.contains("site/index.html"));
}

#[test]
fn a_section_the_doc_does_not_have_is_answered_with_the_ones_it_has() {
    let root = with_docs();
    let h = head_start(root.path());
    let names = symbols_by_file(h.scan.as_ref());
    assert_eq!(names["docs/guide.md"], ["guide", "converting-a-patient"]);
    assert!(names["src/server/routes.ts"].iter().any(|n| n == "convertPatient"));
}
