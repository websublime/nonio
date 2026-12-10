//! Facts for one Markdown file (D35): its headings are symbols and its links to files of the repo are imports.
//!
//! A heading is a [`SymbolKind::Section`] named by its anchor as GitHub writes it (`## Facts contract` in
//! `docs/arch.md` is `docs/arch.md#facts-contract`); its span is the section, up to the next heading of the same
//! level or above, so a change to the text under it shows as a change to the section. A link or image whose
//! target is a file this version of the repo has is an [`ImportFact`] to that file; so is a relative link to a page
//! written without its extension, when only one page can be meant, and a link from the root of a VitePress site. Everything else gives nothing:
//! a link to a site, to a folder, to a file that isn't there, a path or a name written in code, raw HTML.

use indexmap::IndexSet;
use nonio_facts::{FileFacts, ImportFact, RepoView, Span, SymbolFact, SymbolKind};
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::hash::{hash_text, squash};
use crate::resolve::{dirname, normalize_path};

/// The extensions read as Markdown.
pub const DOC_EXTENSIONS: [&str; 2] = [".md", ".markdown"];

pub fn is_doc_file(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    DOC_EXTENSIONS.iter().any(|e| lower.ends_with(e))
}

struct Heading {
    level: u8,
    text: String,
    start: usize,
}

/// Facts for the Markdown file `path` with content `source`.
pub fn doc_facts(repo: &dyn RepoView, path: &str, source: &str) -> FileFacts {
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
    for (event, range) in Parser::new_ext(source, options).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                open = Some(Heading { level: depth(level), text: String::new(), start: range.start });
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

    let mut symbols: Vec<SymbolFact> = Vec::new();
    let mut taken: IndexSet<String> = IndexSet::new();
    // The headings above the current one, as (level, id).
    let mut above: Vec<(u8, String)> = Vec::new();
    for (i, h) in headings.iter().enumerate() {
        above.retain(|(level, _)| *level < h.level);
        let Some(name) = anchor(&h.text, &mut taken) else { continue };
        let end = headings[i + 1..].iter().find(|n| n.level <= h.level).map_or(source.len(), |n| n.start);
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
            body_hash: hash_text(&squash(&source[h.start..end])),
        });
        above.push((h.level, id));
    }

    FileFacts {
        hash: hash_text(source),
        imports: imports.into_iter().map(|to| ImportFact { to, type_only: false }).collect(),
        symbols,
        ..FileFacts::empty(path)
    }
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
/// dropped; a repeated anchor gets `-1`, `-2`, …. `None` for a heading with nothing left (only punctuation or emoji).
fn anchor(text: &str, taken: &mut IndexSet<String>) -> Option<String> {
    let base: String = text
        .trim()
        .chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| match c {
            ' ' => Some('-'),
            '-' | '_' => Some(c),
            c if c.is_alphanumeric() => Some(c),
            _ => None,
        })
        .collect();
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
    ["srcDir", "rewrites", "extends"].iter().any(|word| {
        config.match_indices(word).any(|(i, _)| {
            let ident = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
            !config[..i].ends_with(ident) && !config[i + word.len()..].starts_with(ident)
        })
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
    if is_doc_file(rest) {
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
fn link_target(from: &str, dest: &str) -> Option<String> {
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
