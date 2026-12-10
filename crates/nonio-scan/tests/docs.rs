//! Markdown files as facts (D35): headings are symbols, links to files of the repo are imports.

use std::collections::HashSet;
use std::rc::Rc;

use nonio_facts::{Extractor, RepoView, SymbolKind};
use nonio_scan::{doc_facts, is_doc_file, OxcExtractor, Scanner};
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
            "README.md",
            "docs/guide.md",
            "docs/arch.md",
            "docs/img/flow.png",
            "docs/my file.md",
            "src/scan.ts",
            "LICENSE",
        ]
        .into(),
    )
}

fn imports(path: &str, source: &str) -> Vec<String> {
    doc_facts(&repo(), path, source).imports.into_iter().map(|i| i.to).collect()
}

fn sections(source: &str) -> Vec<(String, Option<String>)> {
    doc_facts(&repo(), "docs/arch.md", source).symbols.into_iter().map(|s| (s.name, s.parent)).collect()
}

#[test]
fn knows_markdown_files_by_extension() {
    assert!(is_doc_file("README.md") && is_doc_file("docs/a.markdown") && is_doc_file("NOTES.MD"));
    assert!(is_doc_file("page.mdx") && !is_doc_file("index.html") && !is_doc_file("md"));
}

#[test]
fn a_heading_is_a_section_named_by_its_github_anchor() {
    let src = "# The Facts contract\n\ntext\n\n## `SymbolFact` & friends!\n\nSetext heading\n--------------\n\n### Rotas não literais\n";
    let facts = doc_facts(&repo(), "docs/arch.md", src);
    let got: Vec<(&str, &str, SymbolKind)> =
        facts.symbols.iter().map(|s| (s.id.as_str(), s.name.as_str(), s.kind)).collect();
    assert_eq!(
        got,
        [
            ("docs/arch.md#the-facts-contract", "the-facts-contract", SymbolKind::Section),
            ("docs/arch.md#symbolfact--friends", "symbolfact--friends", SymbolKind::Section),
            ("docs/arch.md#setext-heading", "setext-heading", SymbolKind::Section),
            ("docs/arch.md#rotas-não-literais", "rotas-não-literais", SymbolKind::Section),
        ]
    );
    assert!(facts.symbols.iter().all(|s| s.exported && s.file == "docs/arch.md"));
}

#[test]
fn repeated_headings_are_numbered_as_github_numbers_them() {
    let src = "# Usage\n## Example\n# Other\n## Example\n## Example\n## Example-1\n";
    let names: Vec<String> = sections(src).into_iter().map(|s| s.0).collect();
    assert_eq!(names, ["usage", "example", "other", "example-1", "example-2", "example-1-1"]);
}

#[test]
fn a_section_s_parent_is_the_heading_above_it() {
    let src = "## Before any title\n# Title\n## A\n#### Deep\n### B\n## C\n";
    let at = |name: &str| Some(format!("docs/arch.md#{name}"));
    assert_eq!(
        sections(src),
        [
            ("before-any-title".to_string(), None),
            ("title".to_string(), None),
            ("a".to_string(), at("title")),
            ("deep".to_string(), at("a")),
            ("b".to_string(), at("a")),
            ("c".to_string(), at("title")),
        ]
    );
}

#[test]
fn a_section_runs_to_the_next_heading_of_its_level_or_above() {
    let src = "# Title\nintro\n## A\na text\n### A1\ndeep\n## B\nb text\n";
    let facts = doc_facts(&repo(), "docs/arch.md", src);
    let text = |name: &str| {
        let s = facts.symbols.iter().find(|s| s.name == name).unwrap();
        &src[s.span.start..s.span.end]
    };
    assert_eq!(text("title"), src);
    assert_eq!(text("a"), "## A\na text\n### A1\ndeep\n");
    assert_eq!(text("a1"), "### A1\ndeep\n");
    assert_eq!(text("b"), "## B\nb text\n");
}

#[test]
fn the_hashes_follow_the_text_of_the_section_and_not_its_layout() {
    let symbol = |src: &str, name: &str| {
        doc_facts(&repo(), "docs/arch.md", src).symbols.into_iter().find(|s| s.name == name).unwrap()
    };
    let before = "# Title\n## A\none two\n## B\nthree\n";
    let a = symbol(before, "a");
    // Re-wrapped text and text added elsewhere leave the section as it was.
    let moved = symbol("# Title\nnew intro\n## A\n\none\ntwo\n\n## B\nthree four\n", "a");
    assert_eq!((&a.sig_hash, &a.body_hash), (&moved.sig_hash, &moved.body_hash));
    assert_ne!(a.span, moved.span);
    // New words under the heading change the body; a new level changes the signature.
    let edited = symbol("# Title\n## A\none two three\n## B\nthree\n", "a");
    assert_eq!(a.sig_hash, edited.sig_hash);
    assert_ne!(a.body_hash, edited.body_hash);
    assert_ne!(a.sig_hash, symbol("# Title\n### A\none two\n## B\nthree\n", "a").sig_hash);
    // A change in a subsection is a change in the section that holds it.
    assert_ne!(symbol(before, "title").body_hash, symbol("# Title\n## A\none 2\n## B\nthree\n", "title").body_hash);
}

#[test]
fn front_matter_code_and_html_make_no_headings() {
    let src = "---\ntitle: Guide\n---\n\n# Real\n\n```md\n# In a fence\n```\n\n    # Indented code\n\n<h2>Raw HTML</h2>\n\n<!-- # comment -->\n\n# 🎉\n";
    assert_eq!(sections(src), [("real".to_string(), None)]);
}

#[test]
fn a_link_to_a_file_of_the_repo_is_an_import() {
    let src = [
        "See the [guide](guide.md), the [scanner](../src/scan.ts#L10) and [the license](/LICENSE).",
        "![flow](./img/flow.png \"The flow\")",
        "A [reference link][arch] and a [file with a space](my%20file.md?plain=1).",
        "| table | [cell](../README.md) |",
        "|---|---|",
        "",
        "[arch]: ./arch.md#facts",
    ]
    .join("\n");
    assert_eq!(
        imports("docs/index.md", &src),
        [
            "docs/guide.md",
            "src/scan.ts",
            "LICENSE",
            "docs/img/flow.png",
            "docs/arch.md",
            "docs/my file.md",
            "README.md"
        ]
    );
    assert!(doc_facts(&repo(), "docs/index.md", &src).imports.iter().all(|i| !i.type_only));
}

#[test]
fn a_relative_link_without_its_extension_is_the_page_next_to_it_when_only_one_can_be_meant() {
    let repo = Files(
        [
            "docs/config/index.md",
            "docs/config/server-options.md",
            "docs/config/preview-options.md",
            "docs/guide.md",
            // Two pages with one name, a page and a folder with one name, and a file named as written.
            "docs/both.md",
            "docs/both.markdown",
            "docs/api.md",
            "docs/api/index.md",
            "docs/cli.md",
            "docs/cli/README.md",
            "docs/LICENSE",
            "docs/LICENSE.md",
            "team.md",
        ]
        .into(),
    );
    let imports = |path: &str, src: &str| -> Vec<String> {
        doc_facts(&repo, path, src).imports.into_iter().map(|i| i.to).collect()
    };
    let src = "[a](./server-options#server-host) [b](server-options) [c](../guide?x=1) [d](../LICENSE) [e]: ./x\n";
    assert_eq!(
        imports("docs/config/preview-options.md", src),
        ["docs/config/server-options.md", "docs/guide.md", "docs/LICENSE"]
    );
    // More than one page could be meant, or the site's root isn't known, or it is a folder: nothing.
    let none =
        "[a](both) [b](api) [c](cli) [d](/team) [e](/docs/guide) [f](config/) [g](./config) [h](missing) [i](guide.)";
    assert_eq!(imports("docs/index.md", none), Vec::<String>::new());
    // A page never imports itself this way either.
    assert_eq!(imports("docs/guide.md", "[me](./guide#top) [me](guide)"), Vec::<String>::new());
}

/// A repo whose files have text, for the configs a doc site is read from.
struct Texts(Vec<(&'static str, &'static str)>);

impl RepoView for Texts {
    fn exists(&self, path: &str) -> bool {
        self.0.iter().any(|(p, _)| *p == path)
    }
    fn text(&self, path: &str) -> Option<Rc<str>> {
        self.0.iter().find(|(p, _)| *p == path).map(|(_, t)| Rc::from(*t))
    }
}

fn vitepress(config: &'static str) -> Texts {
    let files = [
        "docs/index.md",
        "docs/team.md",
        "docs/guide/index.md",
        "docs/guide/features.md",
        "docs/guide/api.md",
        "docs/guide/api/index.md",
        "docs/public/logo.svg",
        "docs/images/flow.png",
        "docs/LICENSE.md",
        // Outside the site, at the repo's root.
        "README.md",
        "LICENSE",
        "team.md",
        "guide/features.md",
    ];
    let mut all = vec![("docs/.vitepress/config.ts", config)];
    all.extend(files.map(|f| (f, "")));
    Texts(all)
}

fn site_imports(repo: &Texts, path: &str, src: &str) -> Vec<String> {
    doc_facts(repo, path, src).imports.into_iter().map(|i| i.to).collect()
}

#[test]
fn a_link_from_the_root_of_a_vitepress_site_is_read_as_its_routing_reads_it() {
    let repo = vitepress("export default defineConfig({ cleanUrls: true, base: '/docs/' })");
    let src = [
        "[team](/team) [home](/) [guide](/guide/#intro) [features](/guide/features.html) [md](/guide/features.md?x)",
        "![logo](/logo.svg) ![flow](/images/flow.png) [license](/LICENSE)",
    ]
    .join("\n");
    assert_eq!(
        site_imports(&repo, "docs/blog/post.md", &src),
        [
            "docs/team.md",
            "docs/index.md",
            "docs/guide/index.md",
            "docs/guide/features.md",
            "docs/public/logo.svg",
            "docs/images/flow.png",
            "docs/LICENSE.md",
        ]
    );
    // A page and a folder's index with one name, a page that isn't there, a way out of the site: nothing.
    let none = "[a](/guide/api) [b](/missing) [c](/guide/missing/) [d](/../README.md) [e](/docs/team) [f](//team)";
    assert_eq!(site_imports(&repo, "docs/blog/post.md", none), Vec::<String>::new());
    // Relative links are read as anywhere else.
    assert_eq!(
        site_imports(&repo, "docs/guide/features.md", "[a](../team) [b](./index.md)"),
        ["docs/team.md", "docs/guide/index.md"]
    );
}

#[test]
fn outside_a_vitepress_site_a_link_from_the_root_is_from_the_repo_s_root() {
    let repo = vitepress("export default {}");
    // The README is above the site: `/team` is no file of the repo as written, `/LICENSE` is.
    assert_eq!(
        site_imports(&repo, "README.md", "[a](/team) [b](/LICENSE) [c](/guide/features.md)"),
        ["LICENSE", "guide/features.md"]
    );
}

#[test]
fn a_vitepress_config_that_moves_pages_proves_no_link_from_the_root() {
    for config in [
        "export default defineConfig({ srcDir: 'src' })",
        "export default { rewrites: { 'en/:rest*': ':rest*' } }",
        "export default { extends: base }",
    ] {
        let repo = vitepress(config);
        assert_eq!(
            site_imports(&repo, "docs/blog/post.md", "[team](/team) [f](/guide/features.md) [l](/LICENSE)"),
            Vec::<String>::new(),
            "{config}"
        );
        // Relative links don't depend on the config.
        assert_eq!(site_imports(&repo, "docs/blog/post.md", "[team](../team)"), ["docs/team.md"]);
    }
    // A name that only contains one of those words changes nothing.
    let repo = vitepress("export default extendConfig({ title: 'x', rewritesOff: 1 })");
    assert_eq!(site_imports(&repo, "docs/blog/post.md", "[team](/team)"), ["docs/team.md"]);
}

#[test]
fn each_file_is_imported_once_and_a_file_never_imports_itself() {
    let src = "[a](guide.md) [b](./guide.md#x) [self](arch.md#top) [anchor](#top) [again](../docs/guide.md)";
    assert_eq!(imports("docs/arch.md", src), ["docs/guide.md"]);
}

#[test]
fn what_is_not_a_path_to_a_file_that_exists_is_no_import() {
    let src = [
        "[gone](missing.md) [folder](../src) [folder](../src/) [out](../../etc/passwd) [root](/)",
        "[site](https://example.com/docs/guide.md) [mail](mailto:a@example.com) [host](//example.com/guide.md)",
        "[win](..\\src\\scan.ts) [bad escape](%ff.md) [empty]()",
        "Inline code `guide.md` and `src/scan.ts`, a bare path src/scan.ts, <a href=\"guide.md\">raw HTML</a>.",
        "",
        "```md",
        "[in a fence](guide.md)",
        "```",
        "",
        "    [indented code](guide.md)",
        "",
        "[unused]: guide.md",
    ]
    .join("\n");
    assert_eq!(imports("docs/arch.md", &src), Vec::<String>::new());
}

#[test]
fn code_samples_in_a_doc_are_not_read_as_code() {
    // Before D35 a Markdown file was read as TS/JS, so an import in a code sample became an import of the doc.
    let src = "# Use\n\n```ts\nimport { scan } from '../src/scan';\nexport function f() {}\n```\n";
    let root = tempfile::tempdir().unwrap();
    let scanner = Scanner::new(root.path(), ["docs/arch.md", "src/scan.ts"]);
    let facts = scanner.extract(&repo(), "docs/arch.md", src).unwrap();
    assert_eq!(facts.imports, []);
    assert_eq!(facts.symbols.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["docs/arch.md#use"]);
    assert!(facts.calls.is_empty() && facts.routes.is_empty() && facts.entries.is_empty());
    assert!(!facts.hash.is_empty());
    // The oxc backend on its own leaves Markdown to the scanner.
    assert!(OxcExtractor::new(root.path()).extract(&repo(), "docs/arch.md", src).is_none());
}

fn mdx_repo() -> Files {
    Files(
        [
            "docs/intro.mdx",
            "docs/guide.mdx",
            "docs/api.md",
            "docs/_partial.mdx",
            "src/components/Chart.tsx",
            "src/components/index.ts",
            "src/theme.ts",
        ]
        .into(),
    )
}

#[test]
fn an_mdx_file_gives_its_headings_and_links_like_any_markdown_file() {
    let src = [
        "---",
        "title: Intro",
        "---",
        "",
        "import Chart from '../src/components/Chart';",
        "",
        "# Intro",
        "",
        "<Chart data={[1, 2]} />",
        "",
        "<Tabs>",
        "  <TabItem value=\"a\">",
        "",
        "## Inside a component",
        "",
        "See the [guide](./guide.mdx#start), the [API](api.md) and the [guide again](guide).",
        "",
        "  </TabItem>",
        "</Tabs>",
        "",
        "export const meta = { level: 1 };",
        "",
        "## After {meta.level}",
    ]
    .join("\n");
    let facts = doc_facts(&mdx_repo(), "docs/intro.mdx", &src);
    let names: Vec<&str> = facts.symbols.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["intro", "inside-a-component", "after-metalevel"]);
    let imports: Vec<&str> = facts.imports.iter().map(|i| i.to.as_str()).collect();
    assert_eq!(imports, ["src/components/Chart.tsx", "docs/guide.mdx", "docs/api.md"]);
}

#[test]
fn an_mdx_import_is_an_import_only_at_the_top_level_and_only_of_a_file_of_the_repo() {
    let src = [
        "import Chart from '../src/components/Chart'",
        "import { a } from '../src/components'",
        "import Partial from './_partial.mdx'",
        "import Tabs from '@theme/Tabs'",
        "import Logo from '@site/src/theme'",
        "import React from 'react'",
        "import Gone from './gone'",
        "",
        "export { theme } from '../src/theme'",
        "",
        "# Title",
        "",
        "To use it, write this in your page:",
        "",
        "```mdx",
        "import Api from './api.md'",
        "```",
        "",
        "> import Quoted from './guide.mdx'",
        "",
        "- import Listed from './guide.mdx'",
        "",
        "A sentence that says import Text from './guide.mdx' in its middle.",
        "",
        "<Partial />",
    ]
    .join("\n");
    let facts = doc_facts(&mdx_repo(), "docs/intro.mdx", &src);
    let imports: Vec<&str> = facts.imports.iter().map(|i| i.to.as_str()).collect();
    assert_eq!(imports, ["src/components/Chart.tsx", "src/components/index.ts", "docs/_partial.mdx", "src/theme.ts"]);
    // The same lines in a plain Markdown file are text.
    assert_eq!(doc_facts(&mdx_repo(), "docs/intro.md", &src).imports, []);
}

#[test]
fn what_is_inside_an_mdx_comment_is_not_read() {
    let src = "# Title\n\n{/* [hidden](api.md) */}\n\n{/*\n## Not a heading\n\n[also hidden](guide.mdx)\n*/}\n\n## Real\n\n[shown](guide.mdx)\n";
    let facts = doc_facts(&mdx_repo(), "docs/intro.mdx", src);
    assert_eq!(facts.symbols.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["title", "real"]);
    assert_eq!(facts.imports.iter().map(|i| i.to.as_str()).collect::<Vec<_>>(), ["docs/guide.mdx"]);
    // Spans still point into the file as it is written.
    let real = facts.symbols.iter().find(|s| s.name == "real").unwrap();
    assert!(src[real.span.start..real.span.end].starts_with("## Real"));
    // In a plain Markdown file `{/* … */}` is text, so its link is a link.
    let md: Vec<String> = doc_facts(&mdx_repo(), "docs/x.md", src).imports.into_iter().map(|i| i.to).collect();
    assert_eq!(md, ["docs/api.md", "docs/guide.mdx"]);
}

#[test]
fn the_scanner_reads_mdx_as_a_doc_and_resolves_its_imports_like_code() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("docs")).unwrap();
    std::fs::create_dir_all(root.path().join("src")).unwrap();
    std::fs::write(root.path().join("src/Chart.jsx"), "export default function Chart() { return null }\n").unwrap();
    let src = "import Chart from '../src/Chart'\n\n# Use\n\n```js\nimport x from 'left-pad'\n```\n";
    std::fs::write(root.path().join("docs/use.mdx"), src).unwrap();
    struct Disk(std::path::PathBuf);
    impl RepoView for Disk {
        fn exists(&self, path: &str) -> bool {
            self.0.join(path).is_file()
        }
        fn text(&self, path: &str) -> Option<Rc<str>> {
            std::fs::read_to_string(self.0.join(path)).ok().map(Rc::from)
        }
    }
    let scanner = Scanner::new(root.path(), ["docs/use.mdx", "src/Chart.jsx"]);
    let facts = scanner.extract(&Disk(root.path().to_path_buf()), "docs/use.mdx", src).unwrap();
    // `.jsx` resolves through the repo's resolver; the package in the code sample is no import of the page.
    assert_eq!(facts.imports.iter().map(|i| i.to.as_str()).collect::<Vec<_>>(), ["src/Chart.jsx"]);
    assert_eq!(facts.symbols.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["docs/use.mdx#use"]);
    assert!(OxcExtractor::new(root.path()).extract(&Disk(root.path().to_path_buf()), "docs/use.mdx", src).is_none());
}

fn docusaurus(config: &'static str) -> Texts {
    let files = [
        "website/docs/intro.mdx",
        "website/docs/guides/links.mdx",
        "website/docs/guides/target.mdx",
        "website/docs/index.mdx",
        "website/blog/post.md",
        "website/index.mdx",
        "website/static/img/logo.png",
        "website/src/components/Chart.tsx",
        "website/src/data.json",
        "website/img/logo.png",
        // Outside the site.
        "README.md",
        "LICENSE",
        "docs/intro.mdx",
    ];
    let mut all = vec![("website/docusaurus.config.ts", config)];
    all.extend(files.map(|f| (f, "")));
    Texts(all)
}

#[test]
fn in_a_docusaurus_site_site_paths_are_read_from_the_site_s_folder() {
    let repo = docusaurus("export default { title: 'x' }");
    let src = [
        "import Chart from '@site/src/components/Chart';",
        "import data from '@site/src/data.json';",
        "import Tabs from '@theme/Tabs';",
        "import Gone from '@site/src/gone';",
        "import Out from '@site/../README.md';",
        "",
        "[a](@site/docs/intro.mdx#x) [b](@site/blog/post.md) [gone](@site/docs/gone.mdx) [out](@site/../LICENSE)",
    ]
    .join("\n");
    assert_eq!(
        site_imports(&repo, "website/docs/guides/links.mdx", &src),
        ["website/src/components/Chart.tsx", "website/src/data.json", "website/docs/intro.mdx", "website/blog/post.md"]
    );
    // Outside a Docusaurus site `@site` names nothing.
    assert_eq!(site_imports(&repo, "docs/intro.mdx", &src), Vec::<String>::new());
}

#[test]
fn a_docusaurus_link_from_the_root_to_a_markdown_file_needs_one_folder_that_has_it() {
    let repo = docusaurus("export default {}");
    // `/guides/target.mdx` is only under `website/docs` (the content root); `/docs/intro.mdx` only under `website`.
    let src = "[a](/guides/target.mdx) [b](/docs/intro.mdx#top) [c](/blog/post.md)";
    assert_eq!(
        site_imports(&repo, "website/docs/guides/links.mdx", src),
        ["website/docs/guides/target.mdx", "website/docs/intro.mdx", "website/blog/post.md"]
    );
    // `/index.mdx` is in `website/docs` and in `website`: which one depends on the content root. A page that is in
    // neither, a route (`/docs/intro`) and a path out of the site: nothing. Not from the repo's root either.
    let none = "[a](/index.mdx) [b](/gone.mdx) [c](/docs/intro) [d](/docs/) [e](/../docs/intro.mdx) [f](/README.md)";
    assert_eq!(site_imports(&repo, "website/docs/guides/links.mdx", none), Vec::<String>::new());
}

#[test]
fn a_docusaurus_link_from_the_root_to_another_file_is_in_the_static_folder() {
    let repo = docusaurus("export default {}");
    let src = "![logo](/img/logo.png) [license](/LICENSE) [gone](/img/gone.png)";
    assert_eq!(site_imports(&repo, "website/docs/intro.mdx", src), ["website/static/img/logo.png"]);
    // A config that names its static folders: the files don't say where `/img/logo.png` is.
    let repo = docusaurus("export default { staticDirectories: ['public', dir] }");
    assert_eq!(site_imports(&repo, "website/docs/intro.mdx", src), Vec::<String>::new());
    assert_eq!(site_imports(&repo, "website/docs/intro.mdx", "[a](/docs/index.mdx)"), ["website/docs/index.mdx"]);
}

#[test]
fn a_docusaurus_site_at_the_repo_s_root_still_reads_root_files_as_github_does() {
    let repo = Texts(vec![
        ("docusaurus.config.js", "module.exports = {}"),
        ("README.md", ""),
        ("LICENSE", ""),
        ("docs/intro.md", ""),
        ("static/img/logo.png", ""),
        ("static/both.txt", ""),
        ("both.txt", ""),
    ]);
    let src = "[l](/LICENSE) ![i](/img/logo.png) [d](/docs/intro.md) [x](/both.txt)";
    assert_eq!(site_imports(&repo, "README.md", src), ["LICENSE", "static/img/logo.png", "docs/intro.md"]);
}
