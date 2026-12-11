//! Facts for one Markdown file (D35): its headings are symbols and its links to files of the repo are imports.
//!
//! A heading is a [`SymbolKind::Section`] named by its anchor as GitHub writes it (`## Facts contract` in
//! `docs/arch.md` is `docs/arch.md#facts-contract`); its span is the section, up to the next heading of the same
//! level or above, so a change to the text under it shows as a change to the section. A link or image whose
//! target is a file this version of the repo has is an [`ImportFact`] to that file; so is a relative link to a page
//! written without its extension, when only one page can be meant, and a link from the root of a VitePress site. Everything else gives nothing:
//! a link to a site, to a folder, to a file that isn't there, a path or a name written in code, raw HTML.
//!
//! An `.mdx` file is read the same way, with two differences: what is inside an MDX comment (`{/* … */}`) is not
//! read, and its `import` lines are imports of the repo files they resolve to by relative path.

use indexmap::IndexSet;
use nonio_facts::{FileFacts, ImportFact, RepoView, Span, SymbolFact, SymbolKind};
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::hash::{hash_text, squash};
use crate::html::is_html_file;
use crate::resolve::{dirname, is_relative, normalize_path, resolve_specifier};

/// The extensions read as Markdown; `.mdx` is Markdown with imports and JSX.
pub const DOC_EXTENSIONS: [&str; 3] = [".md", ".markdown", ".mdx"];

/// A file read for its sections and links: Markdown, or a static HTML page ([`crate::html`]).
pub fn is_doc_file(path: &str) -> bool {
    is_markdown(path) || is_html_file(path)
}

fn is_markdown(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    DOC_EXTENSIONS.iter().any(|e| lower.ends_with(e))
}

/// A heading as it was read: where it starts, its level (1 to 6) and its text.
pub(crate) struct Heading {
    pub level: u8,
    pub text: String,
    pub start: usize,
    /// The anchor the page itself gives the heading (an HTML `id`); without one, the anchor is made from the text.
    pub id: Option<String>,
}

fn is_mdx(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".mdx")
}

/// Resolves an import specifier written in a file to a repo path (or `vendor:<pkg>`).
pub type Resolve<'r> = &'r dyn Fn(&str, &str) -> Option<String>;

/// Facts for the Markdown file `path` with content `source`. The imports of an `.mdx` file resolve by relative
/// path only; [`doc_facts_with`] takes the repo's resolver.
pub fn doc_facts(repo: &dyn RepoView, path: &str, source: &str) -> FileFacts {
    let exists = |p: &str| repo.exists(p);
    doc_facts_with(repo, path, source, &|from, spec| resolve_specifier(from, spec, &exists, None))
}

/// [`doc_facts`], with `resolve` for the `import` lines of an `.mdx` file.
pub fn doc_facts_with(repo: &dyn RepoView, path: &str, text: &str, resolve: Resolve<'_>) -> FileFacts {
    // An MDX comment is not text of the page: a link inside one links nothing. Blanked in place, so offsets hold.
    let masked = is_mdx(path).then(|| mask_mdx_comments(text));
    let source = masked.as_deref().unwrap_or(text);
    // GitHub's Markdown, plus front matter (so a `---` block at the top isn't read as a heading).
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
        | Options::ENABLE_PLUSES_DELIMITED_METADATA_BLOCKS;
    let mut headings: Vec<Heading> = Vec::new();
    let mut open: Option<Heading> = None;
    let mut imports: IndexSet<String> = IndexSet::new();
    // How many block quotes and lists the parser is inside: an `import` is one only at the top level.
    let mut nested = 0usize;
    for (event, range) in Parser::new_ext(source, options).into_offset_iter() {
        match event {
            Event::Start(Tag::BlockQuote(_) | Tag::List(_)) => nested += 1,
            Event::End(TagEnd::BlockQuote(_) | TagEnd::List(_)) => nested = nested.saturating_sub(1),
            Event::Start(Tag::Paragraph) if nested == 0 && masked.is_some() => {
                for to in esm_imports(repo, path, source, range, resolve) {
                    imports.insert(to);
                }
            }
            Event::Start(Tag::Heading { level, .. }) => {
                open = Some(Heading { level: depth(level), text: String::new(), start: range.start, id: None });
            }
            Event::End(TagEnd::Heading(_)) => headings.extend(open.take()),
            Event::Text(t) | Event::Code(t) => {
                if let Some(h) = &mut open {
                    h.text.push_str(&t);
                }
            }
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => {
                if let Some(to) = linked_file(repo, path, &dest_url).filter(|to| to != path) {
                    imports.insert(to);
                }
            }
            _ => {}
        }
    }

    FileFacts {
        hash: hash_text(text),
        imports: imports.into_iter().map(|to| ImportFact { to, type_only: false }).collect(),
        symbols: sections(path, text, &headings),
        ..FileFacts::empty(path)
    }
}

/// The headings of `text` as sections: each runs to the next heading of its level or above, and its parent is the
/// heading above it.
pub(crate) fn sections(path: &str, text: &str, headings: &[Heading]) -> Vec<SymbolFact> {
    let mut symbols: Vec<SymbolFact> = Vec::new();
    let mut taken: IndexSet<String> = IndexSet::new();
    // The headings above the current one, as (level, id).
    let mut above: Vec<(u8, String)> = Vec::new();
    for (i, h) in headings.iter().enumerate() {
        above.retain(|(level, _)| *level < h.level);
        let base = match &h.id {
            Some(id) => id.clone(),
            None => slug(&h.text),
        };
        let Some(name) = unique(base, &mut taken) else { continue };
        let end = headings[i + 1..].iter().find(|n| n.level <= h.level).map_or(text.len(), |n| n.start);
        let id = format!("{path}#{name}");
        symbols.push(SymbolFact {
            id: id.clone(),
            file: path.to_string(),
            name,
            kind: SymbolKind::Section,
            exported: true,
            parent: above.last().map(|(_, id)| id.clone()),
            span: Span { start: h.start, end },
            sig_hash: hash_text(&format!("{}|{}", h.level, squash(&h.text))),
            body_hash: hash_text(&squash(&text[h.start..end])),
        });
        above.push((h.level, id));
    }
    symbols
}

/// `{/* … */}` blanked, byte for byte (line breaks kept). An unclosed one is left as it is.
fn mask_mdx_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{/*") {
        let Some(len) = rest[start..].find("*/}").map(|i| i + 3) else { break };
        out.push_str(&rest[..start]);
        out.extend(rest[start..start + len].chars().flat_map(|c| {
            let fill = if c == '\n' { '\n' } else { ' ' };
            std::iter::repeat_n(fill, c.len_utf8())
        }));
        rest = &rest[start + len..];
    }
    out.push_str(rest);
    out
}

/// The repo files an MDX file imports in the block at `range`, when that block is ESM: a top-level paragraph that
/// starts a line with `import` or `export`, as MDX reads it. Only what resolves to a file of the repo counts: a
/// relative path, or `@site/…` in a Docusaurus site. A package or another alias (`@theme/…`) gives nothing.
fn esm_imports(
    repo: &dyn RepoView,
    path: &str,
    source: &str,
    range: std::ops::Range<usize>,
    resolve: Resolve<'_>,
) -> Vec<String> {
    let at_line_start = range.start == 0 || source.as_bytes()[range.start - 1] == b'\n';
    let block = &source[range];
    if !at_line_start || !(block.starts_with("import ") || block.starts_with("import{") || block.starts_with("export "))
    {
        return Vec::new();
    }
    crate::record::module_record("esm.tsx", block)
        .specs
        .iter()
        .filter_map(|s| {
            if is_relative(&s.spec) {
                return resolve(path, &s.spec);
            }
            // `@site/x` is `x` in the folder of the Docusaurus site: resolved as if imported from a file there.
            let rest = s.spec.strip_prefix("@site/").filter(|r| !r.split('/').any(|seg| seg == ".."))?;
            let site = docusaurus_site(repo, path)?;
            let inside = if site.dir.is_empty() { "site.mdx".to_string() } else { format!("{}/site.mdx", site.dir) };
            resolve(&inside, &format!("./{rest}"))
        })
        .filter(|to| !to.starts_with("vendor:") && to != path)
        .collect()
}

fn depth(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

/// The anchor GitHub gives a heading: lower case, letters, digits, `-` and `_` kept, spaces to `-`, the rest
/// dropped. Empty for a heading with nothing left (only punctuation or emoji).
fn slug(text: &str) -> String {
    text.trim()
        .chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| match c {
            ' ' => Some('-'),
            '-' | '_' => Some(c),
            c if c.is_alphanumeric() => Some(c),
            _ => None,
        })
        .collect()
}

/// `base` as a name no earlier heading of the file has: a repeated one gets `-1`, `-2`, …. `None` when it is empty.
fn unique(base: String, taken: &mut IndexSet<String>) -> Option<String> {
    if base.is_empty() {
        return None;
    }
    let mut name = base.clone();
    let mut n = 0;
    while !taken.insert(name.clone()) {
        n += 1;
        name = format!("{base}-{n}");
    }
    Some(name)
}

/// The file of the repo a link leads to: the path it names when that is a file, else the page a relative link names
/// without its extension, as doc sites write them (`./server-options` for `server-options.md` next to the file).
/// That reading is taken only when it can mean one page: no file has the name as written, exactly one of
/// `<path>.md` and `<path>.markdown` exists, and no `<path>/index.md` or `<path>/README.md` could be meant instead.
/// A link from the site's root (`/guide/x`) is read from the root of the VitePress site the file is in
/// ([`site_page`]); in any other doc site it gives nothing, since where the site's root is isn't known.
fn linked_file(repo: &dyn RepoView, from: &str, dest: &str) -> Option<String> {
    let path = dest.split(['#', '?']).next().unwrap_or("").trim();
    // In a doc site, a link from `/` is from the site's root, not the repo's.
    if path.starts_with('/') && !path.starts_with("//") {
        if let Some(site) = vitepress_site(repo, from) {
            return site_page(repo, &site?, path);
        }
        if let Some(site) = docusaurus_site(repo, from) {
            return docusaurus_file(repo, &site, from, path);
        }
    }
    // `@site/…` is Docusaurus's name for the site's folder.
    if let Some(rest) = path.strip_prefix("@site/") {
        let site = docusaurus_site(repo, from)?;
        return in_folder(&site.dir, &percent_decode(rest)?).filter(|to| repo.exists(to));
    }
    let to = link_target(from, dest)?;
    if repo.exists(&to) {
        return Some(to);
    }
    if path.starts_with('/') || path.ends_with('/') || path.ends_with('.') {
        return None;
    }
    let pages: Vec<String> = DOC_EXTENSIONS.iter().map(|e| format!("{to}{e}")).filter(|p| repo.exists(p)).collect();
    let folder =
        ["index.md", "README.md", "index.markdown", "index.mdx"].iter().any(|i| repo.exists(&format!("{to}/{i}")));
    match (pages.as_slice(), folder) {
        ([page], false) => Some(page.clone()),
        _ => None,
    }
}

/// The config files Docusaurus reads, in the site's folder.
const DOCUSAURUS_CONFIGS: [&str; 6] = [
    "docusaurus.config.ts",
    "docusaurus.config.mts",
    "docusaurus.config.cts",
    "docusaurus.config.js",
    "docusaurus.config.mjs",
    "docusaurus.config.cjs",
];

/// A Docusaurus site: the folder of its `docusaurus.config.*` (`""` for the repo root).
struct Docusaurus {
    dir: String,
    /// Its static files are in `static/`: the config can be read and doesn't name `staticDirectories`.
    static_folder: bool,
}

/// The Docusaurus site the file is in: the nearest folder above it with a `docusaurus.config.*`.
fn docusaurus_site(repo: &dyn RepoView, from: &str) -> Option<Docusaurus> {
    let mut dir = dirname(from);
    loop {
        let at = |name: &str| if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") };
        if let Some(config) = DOCUSAURUS_CONFIGS.iter().map(|c| at(c)).find(|c| repo.exists(c)) {
            let static_folder = repo.text(&config).is_some_and(|text| !names(&text, "staticDirectories"));
            return Some(Docusaurus { dir: dir.to_string(), static_folder });
        }
        if dir.is_empty() {
            return None;
        }
        dir = dirname(dir);
    }
}

/// `rest` inside `folder`, as a repo path; `None` when it would leave the folder.
fn in_folder(folder: &str, rest: &str) -> Option<String> {
    if rest.contains('\\') || rest.split('/').any(|seg| seg == "..") {
        return None;
    }
    normalize_path(&format!("{folder}/{rest}")).filter(|p| !p.is_empty())
}

/// The file a link that starts with `/` leads to in a Docusaurus site, where the files alone can say:
///
/// - a path to a Markdown file (`/guide/intro.mdx`) is read from the content root or the site's folder. The content
///   root is some folder between the file and the site's folder, so the link is a fact when exactly one of those
///   folders has the file;
/// - any other path to a file (`/img/logo.png`) is in the site's `static` folder, unless the config names other
///   static folders.
///
/// A URL path (`/docs/intro`) is a route, which depends on the site's config and each page's front matter: nothing.
fn docusaurus_file(repo: &dyn RepoView, site: &Docusaurus, from: &str, path: &str) -> Option<String> {
    let rest = percent_decode(path)?;
    let rest = rest.trim_start_matches('/');
    let mut found: IndexSet<String> = IndexSet::new();
    if is_markdown(rest) {
        let mut dir = dirname(from);
        loop {
            found.extend(in_folder(dir, rest).filter(|p| repo.exists(p)));
            if dir == site.dir || dir.is_empty() {
                break;
            }
            dir = dirname(dir);
        }
    } else {
        if site.static_folder {
            found.extend(in_folder(&site.dir, &format!("static/{rest}")).filter(|p| repo.exists(p)));
        }
        // A site at the repo's root: GitHub reads the same link from that root.
        if site.dir.is_empty() {
            found.extend(in_folder("", rest).filter(|p| repo.exists(p)));
        }
    }
    (found.len() == 1).then(|| found.swap_remove_index(0)).flatten()
}

/// The config files VitePress reads, in the `.vitepress` folder of the site's root.
const VITEPRESS_CONFIGS: [&str; 4] = ["config.js", "config.ts", "config.mjs", "config.mts"];

/// The VitePress site the file is a page of: the nearest folder above it with a `.vitepress/config.*` (`""` for the
/// repo root). `None` when the file is in no site. `Some(None)` when it is in one whose pages can't be placed from
/// the files alone: its config names `srcDir`, `rewrites` or `extends`, or can't be read.
fn vitepress_site(repo: &dyn RepoView, from: &str) -> Option<Option<String>> {
    let mut dir = dirname(from);
    loop {
        let at =
            |name: &str| if dir.is_empty() { format!(".vitepress/{name}") } else { format!("{dir}/.vitepress/{name}") };
        if let Some(config) = VITEPRESS_CONFIGS.iter().map(|c| at(c)).find(|c| repo.exists(c)) {
            let plain = repo.text(&config).is_some_and(|text| !moves_pages(&text));
            return Some(plain.then(|| dir.to_string()));
        }
        if dir.is_empty() {
            return None;
        }
        dir = dirname(dir);
    }
}

/// Whether a VitePress config names an option that puts pages somewhere other than where their files are.
fn moves_pages(config: &str) -> bool {
    ["srcDir", "rewrites", "extends"].iter().any(|word| names(config, word))
}

/// Whether `config` has `word` as a whole name.
fn names(config: &str, word: &str) -> bool {
    config.match_indices(word).any(|(i, _)| {
        let ident = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
        !config[..i].ends_with(ident) && !config[i + word.len()..].starts_with(ident)
    })
}

/// The file a link from the root of a VitePress site leads to (`path` starts with `/`), as its routing reads it:
/// `/guide/` is `guide/index.md`, `/guide/api.md` and `/guide/api.html` are `guide/api.md`, `/guide/api` is
/// `guide/api.md` or `guide/api/index.md` (nothing when both exist), and what is no page is a file of the site
/// as written or in its `public` folder (`/logo.svg`).
fn site_page(repo: &dyn RepoView, site: &str, path: &str) -> Option<String> {
    let path = percent_decode(path)?;
    if path.contains('\\') || path.split('/').any(|seg| seg == "..") {
        return None;
    }
    let inside = |rest: &str| normalize_path(&format!("{site}/{rest}")).filter(|p| !p.is_empty());
    let rest = path.trim_start_matches('/');
    let found = |candidate: String| inside(&candidate).filter(|p| repo.exists(p));
    if rest.is_empty() || rest.ends_with('/') {
        return found(format!("{rest}index.md"));
    }
    if is_markdown(rest) {
        return found(rest.to_string());
    }
    if let Some(page) = rest.strip_suffix(".html") {
        return found(format!("{page}.md"));
    }
    match (found(format!("{rest}.md")), found(format!("{rest}/index.md"))) {
        (Some(_), Some(_)) => None,
        (Some(page), None) | (None, Some(page)) => Some(page),
        (None, None) => found(rest.to_string()).or_else(|| found(format!("public/{rest}"))),
    }
}

/// The repo path a link destination names, when it is written as a path: relative to the file's folder, or from the
/// repo root when it starts with `/` (as GitHub and GitLab read it). The `#anchor` and `?query` are dropped. `None`
/// for a URL with a scheme or a host, an anchor of the same page, or a path that leaves the repo.
pub(crate) fn link_target(from: &str, dest: &str) -> Option<String> {
    let dest = dest.split(['#', '?']).next().unwrap_or("").trim();
    if dest.is_empty() || dest.starts_with("//") || dest.contains('\\') || has_scheme(dest) {
        return None;
    }
    let decoded = percent_decode(dest)?;
    let joined = match decoded.strip_prefix('/') {
        Some(rest) => rest.to_string(),
        None => format!("{}/{decoded}", dirname(from)),
    };
    normalize_path(&joined).filter(|p| !p.is_empty())
}

/// `mailto:`, `https:`, `vscode:` and the like: letters, digits, `+`, `-` and `.` up to a `:` before any `/`.
fn has_scheme(dest: &str) -> bool {
    let Some(i) = dest.find(':') else { return false };
    let scheme = &dest[..i];
    scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

/// `%20` and the like decoded; `None` when the escapes aren't valid UTF-8 or decode to a NUL.
fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%').then(|| text.get(i + 1..i + 3)).flatten();
        match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(b) => {
                out.push(b);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok().filter(|s| !s.contains('\0'))
}
