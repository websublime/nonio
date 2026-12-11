//! Facts for one static HTML page (D35): its headings are symbols and its links to files of the repo are imports.
//!
//! A heading (`<h1>` to `<h6>`) is a [`SymbolKind::Section`], as in a Markdown file ([`crate::docs`]). Its name is
//! the heading's own `id` when it has one, since that is the anchor the page answers to, and else the anchor made
//! from its text the way GitHub makes one. A relative URL in `href` or `src` that names a file this version of the
//! repo has is an [`ImportFact`] to that file: a link, an image, a stylesheet, a script, a frame.
//!
//! Only a page whose text is what a browser gets is read. A file with template syntax in it (`{{ … }}`, `{% … %}`,
//! `<% … %>`, `<?php`) is a template some program fills in: where its links lead is decided when it is served, so
//! it gives nothing. Nor does a URL from the site's root (`/guide/`), since where the site's root is in the repo
//! isn't known, any URL of a page that sets `<base href>`, or a link to a folder.

use indexmap::IndexSet;
use nonio_facts::{FileFacts, ImportFact, RepoView};

use crate::docs::{link_target, sections, Heading};
use crate::hash::hash_text;

/// The extensions read as HTML pages.
pub const HTML_EXTENSIONS: [&str; 2] = [".html", ".htm"];

pub fn is_html_file(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    HTML_EXTENSIONS.iter().any(|e| lower.ends_with(e))
}

/// What marks a file as a template and not a page: Angular, Vue, Handlebars, Go and Jinja (`{{`), Jinja, Django and
/// Liquid (`{%`), ERB, EJS and JSP (`<%`), PHP (`<?php`, `<?=`).
const TEMPLATE_MARKS: [&str; 5] = ["{{", "{%", "<%", "<?php", "<?="];

/// The attribute that holds a URL, by element.
const URL_ATTRIBUTES: [(&str, &str); 9] = [
    ("a", "href"),
    ("area", "href"),
    ("link", "href"),
    ("img", "src"),
    ("script", "src"),
    ("iframe", "src"),
    ("source", "src"),
    ("video", "src"),
    ("audio", "src"),
];

/// Elements whose content is text up to their own end tag, whatever it looks like.
const RAW_TEXT: [&str; 8] = ["script", "style", "textarea", "title", "xmp", "iframe", "noembed", "noframes"];

/// Facts for the HTML file `path` with content `text`.
pub fn html_facts(repo: &dyn RepoView, path: &str, text: &str) -> FileFacts {
    let page = FileFacts { hash: hash_text(text), ..FileFacts::empty(path) };
    if TEMPLATE_MARKS.iter().any(|m| text.contains(m)) {
        return page;
    }
    let mut headings: Vec<Heading> = Vec::new();
    let mut open: Option<Heading> = None;
    let mut urls: Vec<String> = Vec::new();
    let mut based = false;
    for token in tokens(text) {
        match token {
            Token::Open(tag) => {
                if let Some(level) = heading_level(&tag.name) {
                    // A heading that never closed is dropped: where it ends isn't known.
                    let id = tag.attr("id").filter(|id| !id.is_empty() && !id.contains(char::is_whitespace));
                    open = Some(Heading { level, text: String::new(), start: tag.start, id });
                }
                based |= tag.name == "base" && tag.attr("href").is_some();
                let url = URL_ATTRIBUTES.iter().find(|(name, _)| *name == tag.name).and_then(|(_, a)| tag.attr(a));
                urls.extend(url);
            }
            Token::Close(name) => {
                if heading_level(&name).is_some() {
                    if let Some(mut h) = open.take() {
                        h.text = h.text.split_whitespace().collect::<Vec<_>>().join(" ");
                        headings.push(h);
                    }
                }
            }
            Token::Text(t) => {
                if let Some(h) = &mut open {
                    h.text.push_str(&decode(t));
                }
            }
        }
    }
    let mut imports: IndexSet<String> = IndexSet::new();
    if !based {
        for url in urls {
            // From the site's root: the folder of the repo that is the site's root isn't known.
            if url.trim_start().starts_with('/') {
                continue;
            }
            if let Some(to) = link_target(path, &url).filter(|to| to != path && repo.exists(to)) {
                imports.insert(to);
            }
        }
    }
    FileFacts {
        imports: imports.into_iter().map(|to| ImportFact { to, type_only: false }).collect(),
        symbols: sections(path, text, &headings),
        ..page
    }
}

fn heading_level(name: &str) -> Option<u8> {
    match name.as_bytes() {
        [b'h', n @ b'1'..=b'6'] => Some(n - b'0'),
        _ => None,
    }
}

struct Tag {
    /// In lower case.
    name: String,
    /// Names in lower case, values with their character references decoded.
    attrs: Vec<(String, String)>,
    /// Where its `<` is.
    start: usize,
}

impl Tag {
    /// The first attribute with this name, as a browser takes it.
    fn attr(&self, name: &str) -> Option<String> {
        self.attrs.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone())
    }
}

enum Token<'a> {
    Open(Tag),
    Close(String),
    Text(&'a str),
}

/// The tags and the text of a page, in order. Comments, the doctype and the content of [`RAW_TEXT`] elements give
/// nothing, and neither does a tag the text ends in the middle of.
fn tokens(text: &str) -> Vec<Token<'_>> {
    let bytes = text.as_bytes();
    // Same length as `text`, so an offset in one is the same place in the other.
    let lower = text.to_ascii_lowercase();
    let mut out: Vec<Token<'_>> = Vec::new();
    let mut from = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        let next = bytes.get(i + 1).copied().unwrap_or(b' ');
        let closing = next == b'/' && bytes.get(i + 2).is_some_and(u8::is_ascii_alphabetic);
        if !(closing || next.is_ascii_alphabetic() || next == b'!' || next == b'?') {
            // A `<` that opens nothing is text.
            i += 1;
            continue;
        }
        if from < i {
            out.push(Token::Text(&text[from..i]));
        }
        let end = |found: Option<usize>, len: usize| found.map_or(bytes.len(), |at| at + len);
        if text[i..].starts_with("<!--") {
            // `<!-->` and `<!--->` are whole comments.
            i = end(text[i + 2..].find("-->").map(|at| i + 2 + at), 3);
        } else if next == b'!' || next == b'?' {
            i = end(text[i..].find('>').map(|at| i + at), 1);
        } else if closing {
            let name_end = name_end(bytes, i + 2);
            out.push(Token::Close(lower[i + 2..name_end].to_string()));
            i = end(text[name_end..].find('>').map(|at| name_end + at), 1);
        } else {
            let Some((tag, after)) = tag(text, &lower, i) else { break };
            i = after;
            if tag.name == "plaintext" {
                i = bytes.len();
            } else if RAW_TEXT.contains(&tag.name.as_str()) {
                // Up to its end tag, which is read as a tag on the next turn.
                i = raw_end(&lower, i, &tag.name);
            }
            out.push(Token::Open(tag));
        }
        from = i;
    }
    if from < bytes.len() && i >= bytes.len() {
        out.push(Token::Text(&text[from..]));
    }
    out
}

fn name_end(bytes: &[u8], from: usize) -> usize {
    let stop = |b: &u8| b.is_ascii_whitespace() || matches!(b, b'/' | b'>');
    bytes[from..].iter().position(stop).map_or(bytes.len(), |n| from + n)
}

/// Where the end tag of the raw text element `name` starts, at or after `from`; the end of the text without one.
fn raw_end(lower: &str, from: usize, name: &str) -> usize {
    let close = format!("</{name}");
    let mut at = from;
    while let Some(found) = lower[at..].find(&close) {
        let start = at + found;
        let after = lower.as_bytes().get(start + close.len());
        if after.is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'/' | b'>')) {
            return start;
        }
        at = start + close.len();
    }
    lower.len()
}

/// The start tag at `start` and where the text goes on after it. `None` when the text ends inside the tag.
fn tag(text: &str, lower: &str, start: usize) -> Option<(Tag, usize)> {
    let bytes = text.as_bytes();
    let mut i = name_end(bytes, start + 1);
    let name = lower[start + 1..i].to_string();
    let mut attrs: Vec<(String, String)> = Vec::new();
    loop {
        while bytes.get(i).is_some_and(|b| b.is_ascii_whitespace() || *b == b'/') {
            i += 1;
        }
        match bytes.get(i)? {
            b'>' => return Some((Tag { name, attrs, start }, i + 1)),
            _ => {
                let from = i;
                // A `=` that starts a name is part of it.
                i += 1;
                while !(bytes.get(i)?.is_ascii_whitespace() || matches!(bytes[i], b'=' | b'/' | b'>')) {
                    i += 1;
                }
                let attr = lower[from..i].to_string();
                while bytes.get(i)?.is_ascii_whitespace() {
                    i += 1;
                }
                let mut value = String::new();
                if bytes[i] == b'=' {
                    i += 1;
                    while bytes.get(i)?.is_ascii_whitespace() {
                        i += 1;
                    }
                    let from = i;
                    if let quote @ (b'"' | b'\'') = bytes[i] {
                        let close = text[from + 1..].find(quote as char)?;
                        value = decode(&text[from + 1..from + 1 + close]);
                        i = from + close + 2;
                    } else {
                        while !(bytes.get(i)?.is_ascii_whitespace() || bytes[i] == b'>') {
                            i += 1;
                        }
                        value = decode(&text[from..i]);
                    }
                }
                attrs.push((attr, value));
            }
        }
    }
}

/// The character references a link or a heading is written with, decoded: `&amp;`, `&lt;`, `&gt;`, `&quot;`,
/// `&apos;`, `&nbsp;` (as a space) and the numeric ones. Any other is left as it is written.
fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.find(';').filter(|end| *end <= 10);
        let decoded = end.and_then(|end| {
            let name = &rest[1..end];
            match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ => {
                    let digits = name.strip_prefix('#')?;
                    let code = match digits.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => digits.parse().ok()?,
                    };
                    char::from_u32(code).filter(|c| *c != '\0')
                }
            }
        });
        match (decoded, end) {
            (Some(c), Some(end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}
