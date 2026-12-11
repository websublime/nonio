//! Static HTML pages as facts (D35): headings are symbols, relative URLs to files of the repo are imports.

use std::collections::HashSet;
use std::rc::Rc;

use nonio_facts::{Extractor, RepoView, SymbolKind};
use nonio_scan::{html_facts, is_doc_file, is_html_file, Scanner};
use pretty_assertions::assert_eq;

struct Files(HashSet<&'static str>);

impl RepoView for Files {
    fn exists(&self, path: &str) -> bool {
        self.0.contains(path)
    }
    fn text(&self, _path: &str) -> Option<Rc<str>> {
        None
    }
}

fn repo() -> Files {
    Files(
        [
            "index.html",
            "site/index.html",
            "site/guide.html",
            "site/api/index.html",
            "site/css/site.css",
            "site/js/app.js",
            "site/img/flow.png",
            "site/my page.html",
            "site/a&b.html",
            "src/scan.ts",
        ]
        .into(),
    )
}

fn imports(source: &str) -> Vec<String> {
    html_facts(&repo(), "site/index.html", source).imports.into_iter().map(|i| i.to).collect()
}

fn sections(source: &str) -> Vec<(String, Option<String>)> {
    html_facts(&repo(), "site/index.html", source).symbols.into_iter().map(|s| (s.name, s.parent)).collect()
}

fn none() -> Vec<String> {
    Vec::new()
}

#[test]
fn knows_html_files_by_extension() {
    assert!(is_html_file("index.html") && is_html_file("docs/a.htm") && is_html_file("PAGE.HTML"));
    assert!(!is_html_file("page.xhtml.txt") && !is_html_file("html") && !is_html_file("README.md"));
    assert!(is_doc_file("index.html") && is_doc_file("README.md"));
}

#[test]
fn a_heading_is_a_section_named_by_its_id_or_by_its_text() {
    let src = "<!doctype html>\n<html><body>\n<h1 id=\"top\">The <code>Facts</code> contract</h1>\n<p>text</p>\n\
               <H2>Getting &amp; started</H2>\n<h3 class=x>Rotas\n   não literais</h3>\n</body></html>\n";
    let facts = html_facts(&repo(), "site/index.html", src);
    let got: Vec<(&str, &str, SymbolKind)> =
        facts.symbols.iter().map(|s| (s.id.as_str(), s.name.as_str(), s.kind)).collect();
    assert_eq!(
        got,
        [
            ("site/index.html#top", "top", SymbolKind::Section),
            ("site/index.html#getting--started", "getting--started", SymbolKind::Section),
            ("site/index.html#rotas-não-literais", "rotas-não-literais", SymbolKind::Section),
        ]
    );
    assert!(facts.symbols.iter().all(|s| s.exported && s.file == "site/index.html"));
}

#[test]
fn a_section_runs_to_the_next_heading_of_its_level_and_has_the_one_above_as_parent() {
    let src = "<h1>A</h1>\n<p>a</p>\n<h2>B</h2>\n<p>b</p>\n<h3>C</h3>\n<h2>D</h2>\n<h1>E</h1>\n";
    assert_eq!(
        sections(src),
        [
            ("a".to_string(), None),
            ("b".to_string(), Some("site/index.html#a".to_string())),
            ("c".to_string(), Some("site/index.html#b".to_string())),
            ("d".to_string(), Some("site/index.html#a".to_string())),
            ("e".to_string(), None),
        ]
    );
    let facts = html_facts(&repo(), "site/index.html", src);
    let text = |name: &str| {
        let s = facts.symbols.iter().find(|s| s.name == name).unwrap();
        &src[s.span.start..s.span.end]
    };
    assert_eq!(text("b"), "<h2>B</h2>\n<p>b</p>\n<h3>C</h3>\n");
    assert_eq!(text("c"), "<h3>C</h3>\n");
    assert_eq!(text("e"), "<h1>E</h1>\n");
}

#[test]
fn repeated_names_are_numbered_and_empty_ones_dropped() {
    let src = "<h2>Usage</h2><h2>Usage</h2><h2 id=\"usage\">Other</h2><h2>!!!</h2><h2 id=\"\">Kept by text</h2>";
    let names: Vec<String> = sections(src).into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["usage", "usage-1", "usage-2", "kept-by-text"]);
}

#[test]
fn a_change_under_a_heading_changes_its_body_hash_only() {
    let before = html_facts(&repo(), "site/index.html", "<h1>A</h1><p>one</p><h1>B</h1><p>two</p>");
    let after = html_facts(&repo(), "site/index.html", "<h1>A</h1><p>one</p><h1>B</h1><p>three</p>");
    assert_eq!(before.symbols[0].body_hash, after.symbols[0].body_hash);
    assert_ne!(before.symbols[1].body_hash, after.symbols[1].body_hash);
    assert_eq!(before.symbols[1].sig_hash, after.symbols[1].sig_hash);
    assert_ne!(before.hash, after.hash);
}

#[test]
fn a_relative_url_to_a_file_of_the_repo_is_an_import() {
    let src = r#"<head><link rel="stylesheet" href="css/site.css"><script src='./js/app.js'></script></head>
<body><a href="guide.html#install">guide</a> <A HREF=api/index.html?x=1>api</A>
<img alt="flow" src="img/flow.png"> <a href="../src/scan.ts">the scanner</a>
<a href="my%20page.html">spaces</a> <a href="a&amp;b.html">entity</a> <a href="guide.html">again</a></body>"#;
    assert_eq!(
        imports(src),
        [
            "site/css/site.css",
            "site/js/app.js",
            "site/guide.html",
            "site/api/index.html",
            "site/img/flow.png",
            "src/scan.ts",
            "site/my page.html",
            "site/a&b.html",
        ]
    );
}

#[test]
fn what_is_not_a_file_of_the_repo_gives_nothing() {
    let src = r##"<a href="https://example.com/guide.html">site</a> <a href="//cdn.example.com/app.js">cdn</a>
<a href="mailto:a@example.com">mail</a> <a href="#top">same page</a> <a href="index.html">itself</a>
<a href="missing.html">gone</a> <a href="api/">a folder</a> <a href="api">a folder</a>
<a href="../../outside.html">outside</a> <a href="/site/guide.html">from the root</a> <a>no href</a>
<a data-href="guide.html">another attribute</a> <p>guide.html and <code>src/scan.ts</code> in text</p>"##;
    assert_eq!(imports(src), none());
}

#[test]
fn comments_scripts_and_styles_are_not_read() {
    let src = r#"<!-- <a href="guide.html">old</a> <h1>Old</h1> -->
<script>document.write('<a href="guide.html">x</a><h2>From script</h2>');</script>
<style>a::after { content: '<a href="guide.html">'; }</style>
<textarea><a href="guide.html">typed</a></textarea><title><h1>Not a heading</h1></title>
<h1>Real</h1>"#;
    assert_eq!(imports(src), none());
    assert_eq!(sections(src), [("real".to_string(), None)]);
}

#[test]
fn a_tag_inside_an_attribute_value_is_not_a_tag() {
    let src = r#"<p title="<a href='guide.html'>" data-x='<h1>no</h1>'>text</p><h1 title="a > b">Yes</h1>"#;
    assert_eq!(imports(src), none());
    assert_eq!(sections(src), [("yes".to_string(), None)]);
}

#[test]
fn a_template_is_not_a_page() {
    for src in [
        "<h1>{{ title }}</h1><a href=\"guide.html\">guide</a>",
        "{% extends 'base.html' %}<h1>Title</h1><a href=\"guide.html\">guide</a>",
        "<h1>Title</h1><% if (user) { %><a href=\"guide.html\">guide</a><% } %>",
        "<?php include 'head.php'; ?><h1>Title</h1><a href=\"guide.html\">guide</a>",
    ] {
        let facts = html_facts(&repo(), "site/index.html", src);
        assert!(facts.symbols.is_empty() && facts.imports.is_empty(), "{src}");
        assert!(!facts.hash.is_empty());
    }
}

#[test]
fn a_page_with_a_base_url_has_no_imports() {
    let src = "<head><base href=\"https://example.com/docs/\"></head><h1>Title</h1><a href=\"guide.html\">guide</a>";
    assert_eq!(imports(src), none());
    assert_eq!(sections(src), [("title".to_string(), None)]);
    // `<base target>` alone moves nothing.
    assert_eq!(imports("<base target=\"_blank\"><a href=\"guide.html\">guide</a>"), ["site/guide.html"]);
}

#[test]
fn broken_markup_gives_no_more_than_was_read() {
    // A heading that never closes is not a section; the text ending inside a tag ends the reading.
    assert_eq!(sections("<h1>Open<p>text"), []);
    assert_eq!(sections("<h1>One</h1><h2>Two"), [("one".to_string(), None)]);
    assert_eq!(imports("<a href=\"guide.html\">ok</a><a href=\"api/index.html"), ["site/guide.html"]);
    assert_eq!(
        imports("<a href=\"guide.html\">ok</a> 1 < 2 <a href=api/index.html>x</a>"),
        ["site/guide.html", "site/api/index.html"]
    );
    assert_eq!(imports("<!-- never closed <a href=\"guide.html\">x</a>"), none());
    assert_eq!(imports(""), none());
}

#[test]
fn the_scanner_reads_html_pages_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("site")).unwrap();
    std::fs::write(dir.path().join("site/index.html"), "<h1>Home</h1><a href=\"guide.html\">guide</a>").unwrap();
    std::fs::write(dir.path().join("site/guide.html"), "<h1 id=\"g\">Guide</h1>").unwrap();
    let files = vec!["site/index.html".to_string(), "site/guide.html".to_string()];
    let scanner = Scanner::new(dir.path(), files);
    let view = Files(["site/index.html", "site/guide.html"].into());
    let facts = scanner.extract(&view, "site/index.html", "<h1>Home</h1><a href=\"guide.html\">guide</a>").unwrap();
    assert_eq!(facts.symbols[0].id, "site/index.html#home");
    assert_eq!(facts.imports[0].to, "site/guide.html");
}
