//! UI → API links: `fetch` call sites (direct, Nuxt's `$fetch`, `useFetch` and `useLazyFetch`, through a small
//! wrapper such as `request(path)`) with their URL literal, matched to route facts. Pure: it scans
//! source text, using the file's symbol spans only to name the enclosing symbol.
//!
//! Offsets are UTF-8 byte offsets, like [`crate::Span`].

use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;

use crate::contract::{CallFact, ClientFact, FileFacts, GatewayRoute, RouteFact, SymbolFact, SymbolKind, WrapperFact};

/// A call that sends an HTTP request to a URL known (at least in part) from the source text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchSite {
    pub file: String,
    /// Enclosing symbol id, or the file path for top-level code.
    pub from: String,
    /// Upper case: the method written as literal text, GET when the call sends no method at all, and
    /// [`UNKNOWN_METHOD`] when the options are not literal text (a variable, a call, a spread).
    pub method: String,
    /// Path only, query dropped, `${…}` → `{}`.
    pub url: String,
    /// `host[:port]` of an absolute URL, lower case; `None` for a path. A request to a host matches no route of
    /// this repo unless the host is loopback ([`site_route`]).
    pub host: Option<String>,
    /// The whole URL is literal text at the call (no template holes, no wrapper prefix).
    pub exact: bool,
    /// The URL starts with a base that is not literal text (`${API}/orders`, `API + "/orders"`); `url` is the
    /// literal path after it, behind the base's literal default when it has one. It counts only when one route of
    /// the whole repo matches ([`unique_route`], D37).
    pub loose: bool,
    /// Wrapper or client the call goes through (`request`, `vendor:axios`, `src/http.ts#api`), `None` for a direct
    /// fetch.
    pub via: Option<String>,
    /// For a call to a wrapper: the wrapper's symbol id. The call is found by its name in the text, so it counts
    /// only where a call fact (resolved by scope or import) shows the site calling that symbol ([`wrapper_called`]).
    pub wrapper: Option<String>,
}

/// The method of a request whose options are not literal text: `fetch(url, opts)`,
/// `request(url, jsonRequest('POST', body))`. Never read as GET (D37).
pub const UNKNOWN_METHOD: &str = "?";

/// What the options argument of a request says about its method.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Options {
    /// No options argument.
    Absent,
    /// An object literal with no `method` key and no spread.
    Plain,
    /// An object literal whose last word on the method is `method: "<literal>"` (upper case here).
    Literal(String),
    /// A name (`opts`, `init.x`), or an object literal that spreads names and sets no method: options handed on.
    Passed,
    /// Anything else: a call, a non-literal `method`, a spread of a call, a literal method a spread may override.
    Unknown,
}

impl Options {
    /// The method of a request sent with these options at the call itself.
    pub fn call_method(&self) -> String {
        match self {
            Self::Absent | Self::Plain => "GET".into(),
            Self::Literal(m) => m.clone(),
            Self::Passed | Self::Unknown => UNKNOWN_METHOD.into(),
        }
    }

    /// The method a wrapper fixes when these are the options of the request it sends: `None` when it hands the
    /// options of its own call on ([`Options::Passed`]), so the call decides.
    pub fn wrapper_method(&self) -> Option<String> {
        match self {
            Self::Passed => None,
            o => Some(o.call_method()),
        }
    }
}

/// Whether a `host[:port]` is this machine.
pub fn is_loopback(host: &str) -> bool {
    let name = if host.starts_with('[') {
        host.split(']').next().map(|h| format!("{h}]")).unwrap_or_default()
    } else {
        host.split(':').next().unwrap_or_default().to_string()
    };
    name == "localhost" || name.starts_with("127.") || name == "[::1]" || name == "0.0.0.0"
}

/// A source file with its symbols, as [`find_fetch_sites`] reads it.
#[derive(Debug, Clone, Copy)]
pub struct SourceFile<'a> {
    pub path: &'a str,
    pub source: &'a str,
    pub symbols: &'a [SymbolFact],
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid regex"))
}

fn client_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"(fetch|\$fetch|ofetch|useFetch|useLazyFetch)\s*(?:<[^()]*?>)?\s*\(")
}

const fn is_quote(b: u8) -> bool {
    matches!(b, b'"' | b'\'' | b'`')
}

/// Whether the byte before `at` is one the JavaScript lookbehind `(?<![chars])` rejects.
fn preceded_by(src: &[u8], at: usize, also_dot: bool) -> bool {
    if at == 0 {
        return false;
    }
    let b = src[at - 1];
    b.is_ascii_alphanumeric()
        || b == b'_'
        || b == b'$'
        || (also_dot && b == b'.')
        || (b >= 0x80 && word_char_before(src, at))
}

fn word_char_before(src: &[u8], at: usize) -> bool {
    let s = std::str::from_utf8(&src[..at]).ok();
    s.and_then(|s| s.chars().next_back()).is_some_and(char::is_alphanumeric)
}

struct Str {
    value: String,
    end: usize,
    holes: usize,
    tail: String,
    /// The expression of a `${…}` the template starts with.
    head: Option<String>,
}

/// Read a string or template literal starting at `i` (the quote). Template holes become `{}`; `holes` counts them.
fn read_string(src: &[u8], i: usize) -> Option<Str> {
    let q = *src.get(i)?;
    if !is_quote(q) {
        return None;
    }
    let mut value: Vec<u8> = Vec::new();
    let mut tail: Vec<u8> = Vec::new();
    let mut holes = 0;
    let mut head = None;
    let mut j = i + 1;
    while j < src.len() {
        let c = src[j];
        if c == b'\\' {
            if let Some(&n) = src.get(j + 1) {
                value.push(n);
                tail.push(n);
            }
            j += 2;
            continue;
        }
        if c == q {
            let value = String::from_utf8_lossy(&value).into_owned();
            let tail = if holes > 0 { String::from_utf8_lossy(&tail).into_owned() } else { value.clone() };
            return Some(Str { value, end: j + 1, holes, tail, head });
        }
        if q != b'`' && c == b'\n' {
            return None;
        }
        if q == b'`' && c == b'$' && src.get(j + 1) == Some(&b'{') {
            let mut depth = 1;
            j += 2;
            let inner = j;
            while j < src.len() && depth > 0 {
                let d = src[j];
                if d == b'{' {
                    depth += 1;
                } else if d == b'}' {
                    depth -= 1;
                } else if is_quote(d) {
                    if let Some(s) = read_string(src, j) {
                        j = s.end - 1;
                    }
                }
                j += 1;
            }
            if value.is_empty() {
                head = Some(String::from_utf8_lossy(&src[inner..j.saturating_sub(1).max(inner)]).trim().to_string());
            }
            value.extend_from_slice(b"{}");
            holes += 1;
            tail.clear();
            continue;
        }
        value.push(c);
        tail.push(c);
        j += 1;
    }
    None
}

fn skip_ws(src: &[u8], mut i: usize) -> usize {
    while i < src.len() && src[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

/// `host[:port]` of an absolute `http(s)` URL, lower case.
pub fn url_host(raw: &str) -> Option<String> {
    static HOST: OnceLock<Regex> = OnceLock::new();
    let c = re(&HOST, r"(?i)^https?://([^/?#]+)").captures(raw.trim())?;
    Some(c[1].to_lowercase())
}

/// Path part of a URL: origin, query and hash dropped, slashes collapsed. `None` unless it is a path (starts with `/`).
pub fn url_path(raw: &str) -> Option<String> {
    static ORIGIN: OnceLock<Regex> = OnceLock::new();
    static QUERY: OnceLock<Regex> = OnceLock::new();
    static SLASHES: OnceLock<Regex> = OnceLock::new();
    let u = re(&ORIGIN, r"^https?://[^/]+").replace(raw.trim(), "");
    let u = re(&QUERY, r"[?#].*$").replace(&u, "");
    let u = re(&SLASHES, r"/{2,}").replace_all(&u, "/").into_owned();
    if !u.starts_with('/') {
        return None;
    }
    Some(if u.len() > 1 { u.strip_suffix('/').map(str::to_string).unwrap_or(u) } else { u })
}

fn enclosing(file: &SourceFile<'_>, at: usize) -> String {
    let mut best: Option<&SymbolFact> = None;
    for s in file.symbols {
        if s.kind == SymbolKind::Type || s.span.end <= s.span.start || at < s.span.start || at >= s.span.end {
            continue;
        }
        if best.is_none_or(|b| s.span.end - s.span.start < b.span.end - b.span.start) {
            best = Some(s);
        }
    }
    best.map_or_else(|| file.path.to_string(), |s| s.id.clone())
}

fn short_name(id: &str) -> Option<String> {
    let hash = id.find('#')?;
    id[hash + 1..].split('.').next_back().map(str::to_string)
}

fn floor_char_boundary(s: &str, mut i: usize) -> usize {
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Without symbol spans: the name of the nearest function-like definition before `at`.
fn defined_before(src: &str, at: usize) -> Option<String> {
    static DEF: OnceLock<Regex> = OnceLock::new();
    let head = &src[floor_char_boundary(src, at.saturating_sub(2000))..at];
    let def = re(
        &DEF,
        r"\bfunction\s*\*?\s*([A-Za-z_$][\w$]*)|([A-Za-z_$][\w$]*)\s*[:=]\s*(?:async\s*)?(?:function\b|\([^()]*\)\s*(?::[^=]*?)?=>|[A-Za-z_$][\w$]*\s*=>)",
    );
    let mut name = None;
    for m in def.captures_iter(head) {
        if let Some(n) = m.get(1).or_else(|| m.get(2)) {
            name = Some(n.as_str().to_string());
        }
    }
    name
}

/// The index of the next `,` at depth 0 from `i`, or of the `)`/`}`/`]` that closes the enclosing bracket; strings
/// skipped.
fn next_comma(src: &[u8], i: usize) -> usize {
    next_stop(src, i, false)
}

/// [`next_comma`], also stopping at a `+` at depth 0 when `plus`.
fn next_stop(src: &[u8], mut i: usize, plus: bool) -> usize {
    let mut depth = 0usize;
    while i < src.len() {
        let c = src[i];
        if is_quote(c) {
            if let Some(s) = read_string(src, i) {
                i = s.end;
                continue;
            }
        }
        match c {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' if depth == 0 => return i,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => return i,
            b'+' if plus && depth == 0 => return i,
            _ => {}
        }
        i += 1;
    }
    src.len()
}

/// Whether `src[from..to]` is a name or a member chain (`opts`, `init.options`), maybe with `?.`.
fn is_name(src: &[u8], from: usize, to: usize) -> bool {
    static NAME: OnceLock<Regex> = OnceLock::new();
    let text = std::str::from_utf8(&src[from..to]).unwrap_or("").trim();
    re(&NAME, r"^[A-Za-z_$][\w$]*(?:\??\.[A-Za-z_$][\w$]*)*$").is_match(text)
}

/// What the argument after the URL says about the method. `after` is just past the URL argument (at the `,` or the
/// closing `)`).
fn options_at(src: &[u8], after: usize) -> Options {
    let mut i = skip_ws(src, after);
    if src.get(i) != Some(&b',') {
        return Options::Absent;
    }
    i = skip_ws(src, i + 1);
    match src.get(i) {
        None | Some(b')') => Options::Absent,
        Some(b'{') => object_options(src, i + 1),
        Some(_) => {
            let end = next_comma(src, i);
            if is_name(src, i, end) {
                Options::Passed
            } else {
                Options::Unknown
            }
        }
    }
}

/// [`options_at`] for an object literal whose `{` is just before `i`.
fn object_options(src: &[u8], mut i: usize) -> Options {
    static KEY: OnceLock<Regex> = OnceLock::new();
    let key = re(&KEY, r#"^(?:method|"method"|'method')\s*(:)?"#);
    let mut state = Options::Plain;
    loop {
        i = skip_ws(src, i);
        if i >= src.len() || src[i] == b'}' {
            return state;
        }
        let end = next_comma(src, i);
        let prop = std::str::from_utf8(&src[i..end]).unwrap_or("");
        if let Some(rest) = prop.strip_prefix("...") {
            let named = is_name(rest.as_bytes(), 0, rest.len());
            state = match state {
                Options::Plain | Options::Passed if named => Options::Passed,
                _ => Options::Unknown,
            };
        } else if let Some(k) = key.captures(prop) {
            let after = k.get(0).expect("match").end();
            let rest_starts_word = prop[after..].starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '$');
            if k.get(1).is_none() && rest_starts_word {
                // `methodName: …`, another key that starts with "method"
            } else if k.get(1).is_none() {
                state = Options::Unknown; // `{ method }`, or a method definition `method() {}`
            } else {
                let v = skip_ws(src, i + after);
                state = match read_string(src, v) {
                    Some(s)
                        if s.holes == 0
                            && skip_ws(src, s.end) == end
                            && s.value.chars().all(|c| c.is_ascii_alphabetic()) =>
                    {
                        Options::Literal(s.value.to_uppercase())
                    }
                    _ => Options::Unknown,
                };
            }
        }
        if end >= src.len() || src[end] != b',' {
            return state;
        }
        i = end + 1;
    }
}

struct Wrapper {
    prefix: String,
    method: Option<String>,
    symbol: String,
    /// The wrapper takes one object and fetches its `url` (`fetch(options.url, options)`).
    object: bool,
}

/// A URL argument: string or template literals joined with `+` to other expressions, maybe after a base.
struct UrlExpr {
    /// The literal parts, with `{}` for anything else; the base left out.
    value: String,
    holes: usize,
    /// Just past the argument.
    end: usize,
    /// The expression in front of the first `/` when it is not literal: `API` in `API + "/x"` or `` `${API}/x` ``.
    base: Option<String>,
    /// The argument is a single string or template literal.
    single: Option<Str>,
}

/// The end of a name or member chain (`API`, `config.api.base`) starting at `i`.
fn name_end(src: &[u8], i: usize) -> Option<usize> {
    static NAME: OnceLock<Regex> = OnceLock::new();
    let text = std::str::from_utf8(&src[i..]).ok()?;
    let m = re(&NAME, r"^[A-Za-z_$][\w$]*(?:\??\.[A-Za-z_$][\w$]*)*").find(text)?;
    Some(i + m.end())
}

/// Read the URL argument starting at `a`.
fn url_expr(src: &[u8], a: usize) -> Option<UrlExpr> {
    let (mut value, mut holes, mut i, base, mut single);
    if let Some(s) = read_string(src, a) {
        match &s.head {
            Some(h) if s.value[2..].starts_with('/') => {
                base = Some(h.clone());
                value = s.value[2..].to_string();
                holes = s.holes - 1;
            }
            _ => {
                base = None;
                value = s.value.clone();
                holes = s.holes;
            }
        }
        i = s.end;
        single = Some(s);
    } else {
        let end = name_end(src, a)?;
        let j = skip_ws(src, end);
        if src.get(j) != Some(&b'+') {
            return None;
        }
        let s = read_string(src, skip_ws(src, j + 1))?;
        if !s.value.starts_with('/') {
            return None;
        }
        base = Some(String::from_utf8_lossy(&src[a..end]).into_owned());
        value = s.value;
        holes = s.holes;
        i = s.end;
        single = None;
    }
    loop {
        let j = skip_ws(src, i);
        if src.get(j) != Some(&b'+') {
            break;
        }
        single = None;
        let k = skip_ws(src, j + 1);
        if let Some(s) = read_string(src, k) {
            value.push_str(&s.value);
            holes += s.holes;
            i = s.end;
        } else {
            value.push_str("{}");
            holes += 1;
            i = next_stop(src, k, true);
        }
    }
    Some(UrlExpr { value, holes, end: i, base, single })
}

/// The literal default of a base named `name`: the one `const|let|var name = …` in `files` whose value is a string
/// literal, or ends with `|| "…"` / `?? "…"`. `None` when the name is a member chain (`process.env.API`), is not
/// defined there, is defined more than once, or has no literal default.
fn base_default(files: &[SourceFile<'_>], name: &str) -> Option<String> {
    static LAST: OnceLock<Regex> = OnceLock::new();
    if !name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$') {
        return None;
    }
    let def = Regex::new(&format!(r"(?m)\b(?:const|let|var)\s+{}\s*=\s*([^;\n]+)", regex::escape(name))).ok()?;
    let mut found = files.iter().flat_map(|f| def.captures_iter(f.source).map(|c| c[1].trim().to_string()));
    let value = found.next()?;
    if found.next().is_some() {
        return None;
    }
    if let Some(s) = read_string(value.as_bytes(), 0) {
        if s.holes == 0 && s.end == value.len() {
            return Some(s.value);
        }
    }
    let last = re(&LAST, r#"(?:\|\||\?\?)\s*(["'`])([^"'`$]*)["'`]$"#).captures(&value)?;
    Some(last[2].to_string())
}

/// The start of the value of the `key` property of the object literal whose `{` is just before `i`.
fn object_value(src: &[u8], mut i: usize, key: &str) -> Option<usize> {
    let key = Regex::new(&format!(r#"^(?:{k}|"{k}"|'{k}')\s*:"#, k = regex::escape(key))).ok()?;
    loop {
        i = skip_ws(src, i);
        if i >= src.len() || src[i] == b'}' {
            return None;
        }
        let end = next_comma(src, i);
        let prop = std::str::from_utf8(&src[i..end]).unwrap_or("");
        if let Some(m) = key.find(prop) {
            return Some(skip_ws(src, i + m.end()));
        }
        if end >= src.len() || src[end] != b',' {
            return None;
        }
        i = end + 1;
    }
}

/// The site of a URL argument: path and host, behind the default of its base when it has one; `loose` when it has a
/// base. `prefix` is a wrapper's literal prefix, which never goes with a base.
fn site_url(files: &[SourceFile<'_>], u: &UrlExpr, prefix: &str) -> Option<(String, Option<String>, bool)> {
    match &u.base {
        Some(_) if !prefix.is_empty() => None,
        Some(b) => {
            let raw = format!("{}{}", base_default(files, b).unwrap_or_default(), u.value);
            let (path, host) = located(&raw)?;
            Some((path, host, true))
        }
        None => {
            let (path, host) = located(&format!("{prefix}{}", u.value))?;
            Some((path, host, false))
        }
    }
}

/// The site of a URL written as `raw` (with a wrapper's prefix in front, if any): its path and host.
fn located(raw: &str) -> Option<(String, Option<String>)> {
    Some((url_path(raw)?, url_host(raw)))
}

/// Every fetch site in `files`:
/// 1. direct calls (`fetch`, `$fetch`, `ofetch`, `useFetch`, `useLazyFetch`) whose first argument is a URL literal;
/// 2. wrappers: a function whose `fetch` takes a non-literal URL (`fetch(path)`, ``fetch(`/api${path}`)``) is a
///    wrapper with that prefix; calls to it by name, anywhere, with a URL literal first argument are sites.
///
/// The method comes from the options argument ([`Options`]): a literal `method`, GET when there are no options or they
/// say nothing of the method, [`UNKNOWN_METHOD`] when they are not literal text. Client libraries (axios, ky, got,
/// `ofetch.create`) and their instances are not read here: the extractor resolves those calls ([`RequestFact`],
/// [`client_sites`]).
/// Sorted by file, then position.
pub fn find_fetch_sites(files: &[SourceFile<'_>]) -> Vec<FetchSite> {
    static HINT: OnceLock<Regex> = OnceLock::new();
    static VAR_ARG: OnceLock<Regex> = OnceLock::new();
    static DEF_BEFORE: OnceLock<Regex> = OnceLock::new();
    let mut wrappers: Vec<(String, Wrapper)> = Vec::new();
    let set_wrapper = |name: String, w: Wrapper, wrappers: &mut Vec<(String, Wrapper)>| {
        if let Some(slot) = wrappers.iter_mut().find(|(n, _)| *n == name) {
            slot.1 = w;
        } else {
            wrappers.push((name, w));
        }
    };
    let mut sites: Vec<(FetchSite, usize)> = Vec::new();

    for f in files {
        let src = f.source;
        let bytes = src.as_bytes();
        if !re(&HINT, r"fetch|Fetch").is_match(src) {
            continue;
        }
        for m in client_re().captures_iter(src) {
            let whole = m.get(0).expect("match");
            if preceded_by(bytes, whole.start(), true) {
                continue;
            }
            let open = whole.end();
            let a = skip_ws(bytes, open);
            let client = m[1].to_string();
            let from = enclosing(f, whole.start());
            if let Some(u) = url_expr(bytes, a) {
                // `${…}` right after a literal prefix that doesn't end in `/` (e.g. `/api${path}`): a wrapper, not a site.
                if let Some(s) = u.single.as_ref().filter(|_| u.base.is_none()) {
                    let lead = s.value.find("{}").unwrap_or(s.value.len());
                    if s.holes == 1 && !s.value[..lead].ends_with('/') && s.tail.is_empty() {
                        if let Some(name) = short_name(&from).or_else(|| defined_before(src, whole.start())) {
                            let method = options_at(bytes, s.end).wrapper_method();
                            set_wrapper(
                                name,
                                Wrapper { prefix: s.value[..lead].to_string(), method, symbol: from, object: false },
                                &mut wrappers,
                            );
                        }
                        continue;
                    }
                }
                if let Some((url, host, loose)) = site_url(files, &u, "") {
                    let method = options_at(bytes, u.end).call_method();
                    let via = (client != "fetch").then_some(client);
                    sites.push((
                        FetchSite {
                            file: f.path.into(),
                            from,
                            method,
                            url,
                            host,
                            exact: u.holes == 0 && !loose,
                            loose,
                            via,
                            wrapper: None,
                        },
                        whole.start(),
                    ));
                }
            } else {
                let probe = &src[a..floor_char_boundary(src, (a + 80).min(src.len()))];
                if let Some(c) = re(&VAR_ARG, r"^[A-Za-z_$][\w$]*(\.url)?\s*[,)]").captures(probe) {
                    if let Some(name) = short_name(&from).or_else(|| defined_before(src, whole.start())) {
                        let method = options_at(bytes, next_comma(bytes, a)).wrapper_method();
                        let object = c.get(1).is_some();
                        set_wrapper(
                            name,
                            Wrapper { prefix: String::new(), method, symbol: from, object },
                            &mut wrappers,
                        );
                    }
                }
            }
        }
    }

    if !wrappers.is_empty() {
        let names = wrappers.iter().map(|(n, _)| regex::escape(n)).collect::<Vec<_>>().join("|");
        let call = Regex::new(&format!(r"({names})\s*(?:<[^()]*?>)?\s*\(")).expect("valid regex");
        let by_name: HashMap<&str, &Wrapper> = wrappers.iter().map(|(n, w)| (n.as_str(), w)).collect();
        for f in files {
            let src = f.source;
            let bytes = src.as_bytes();
            for m in call.captures_iter(src) {
                let whole = m.get(0).expect("match");
                if preceded_by(bytes, whole.start(), false) {
                    continue;
                }
                let before = &src[floor_char_boundary(src, whole.start().saturating_sub(12))..whole.start()];
                if re(&DEF_BEFORE, r"\bfunction\s*\*?\s*$").is_match(before) {
                    continue; // the definition
                }
                let w = by_name[&m[1]];
                let open = whole.end();
                let a = skip_ws(bytes, open);
                // An object wrapper takes `{ url, method, … }`; any other, the URL and then the options.
                let (at, options) = if w.object {
                    if bytes.get(a) != Some(&b'{') {
                        continue;
                    }
                    let Some(v) = object_value(bytes, a + 1, "url") else { continue };
                    (v, Some(object_options(bytes, a + 1)))
                } else {
                    (a, None)
                };
                let Some(u) = url_expr(bytes, at) else {
                    continue;
                };
                let Some((url, host, loose)) = site_url(files, &u, &w.prefix) else {
                    continue;
                };
                let from = enclosing(f, whole.start());
                if from == w.symbol && from.contains('#') {
                    continue; // a wrapper calling itself
                }
                let method = w
                    .method
                    .clone()
                    .unwrap_or_else(|| options.unwrap_or_else(|| options_at(bytes, u.end)).call_method());
                let exact = u.holes == 0 && w.prefix.is_empty() && !loose;
                sites.push((
                    FetchSite {
                        file: f.path.into(),
                        from,
                        method,
                        url,
                        host,
                        exact,
                        loose,
                        via: Some(m[1].to_string()),
                        wrapper: Some(w.symbol.clone()),
                    },
                    whole.start(),
                ));
            }
        }
    }
    sites.sort_by(|(x, xa), (y, ya)| x.file.cmp(&y.file).then(xa.cmp(ya)));
    sites.into_iter().map(|(s, _)| s).collect()
}

/// What a request's `via` names, besides a library: an instance or a wrapper (see [`client_sites`]).
#[derive(Debug, Clone)]
pub enum Through {
    Client(ClientFact),
    Wrapper(WrapperFact),
}

/// The requests a file's facts hold, as fetch sites: a call on a client library as written; a call through an
/// instance with the instance's prefix in front; a call through a wrapper with the wrapper's prefix in front, then
/// whatever the wrapper goes through, to a library. `through` finds an instance or wrapper by id (in whatever file
/// defines it). A request is left out when something on the way isn't found or has a prefix that isn't known.
pub fn client_sites(facts: &FileFacts, through: impl Fn(&str) -> Option<Through>) -> Vec<FetchSite> {
    let mut out = Vec::new();
    'requests: for r in &facts.requests {
        let mut url = r.url.clone();
        let mut host = r.host.clone();
        let mut method: Option<String> = None;
        let mut via = r.via.clone();
        let mut seen = std::collections::HashSet::new();
        while !via.starts_with("vendor:") {
            if !seen.insert(via.clone()) {
                continue 'requests;
            }
            let prefix = match through(&via) {
                Some(Through::Client(c)) => match c.prefix {
                    Some(p) => {
                        url = join_url(&p, &url);
                        break;
                    }
                    None => continue 'requests,
                },
                Some(Through::Wrapper(w)) => {
                    method = method.or(w.method.clone());
                    via = w.via.clone();
                    w.prefix
                }
                None => continue 'requests,
            };
            url = format!("{prefix}{url}");
        }
        let Some(path) = url_path(&url) else { continue };
        host = host.or_else(|| url_host(&url));
        out.push(FetchSite {
            file: facts.path.clone(),
            from: r.from.clone(),
            method: method.unwrap_or_else(|| r.method.clone()),
            url: path,
            host,
            exact: r.exact,
            loose: false,
            via: Some(r.via.clone()),
            wrapper: None,
        });
    }
    out
}

/// A base URL and a path, with one `/` between.
fn join_url(base: &str, path: &str) -> String {
    format!("{}/{}", base.trim_end_matches('/'), path.trim_start_matches('/'))
}

/// Whether a site holds by the facts: a direct call always; a call to a wrapper only when `calls` (the site file's
/// calls, settled) has one from the site's symbol (or code inside it) to the wrapper's symbol. A wrapper call is found
/// by name in the text, and a name match is never proof (D16).
pub fn wrapper_called(site: &FetchSite, calls: &[CallFact]) -> bool {
    let Some(w) = &site.wrapper else { return true };
    w.contains('#')
        && calls.iter().any(|c| {
            &c.to == w && (c.from == site.from || c.from.strip_prefix(&site.from).is_some_and(|r| r.starts_with('.')))
        })
}

/// How sure a route match is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchConfidence {
    /// The site's URL is exact and matched a route segment-for-segment with no wildcard on the site side.
    Syntactic,
    Inferred,
}

fn seg_re(s: &str) -> Regex {
    let body = s.split("{}").map(regex::escape).collect::<Vec<_>>().join("[^/]+");
    Regex::new(&format!("^{body}$")).expect("valid regex")
}

/// The route a loose site ([`FetchSite::loose`]) calls: `all` holds every route of the repo, and the site's path
/// (with its method, or any method when it is unknown) must match routes of one handler only. Never a site on
/// another host.
pub fn unique_route<'r>(site: &FetchSite, all: &'r [RouteFact]) -> Option<&'r RouteFact> {
    if site.host.as_deref().is_some_and(|h| !is_loopback(h)) {
        return None;
    }
    let mut hit: Option<&RouteFact> = None;
    for r in all {
        if route_fits(&site.method, &site.url, r).is_none() {
            continue;
        }
        match hit {
            Some(h) if (h.handler.as_deref(), h.file.as_str()) != (r.handler.as_deref(), r.file.as_str()) => {
                return None
            }
            Some(_) => {}
            None => hit = Some(r),
        }
    }
    hit
}

/// How a route fits a site's method and URL: the number of wildcards used, and whether one was on the site's side.
fn route_fits(method: &str, url: &str, r: &RouteFact) -> Option<(usize, bool)> {
    let segs = |p: &str| p.split('/').filter(|s| !s.is_empty()).map(str::to_string).collect::<Vec<_>>();
    if method != UNKNOWN_METHOD && r.method != method && r.method != "ANY" {
        return None;
    }
    let (want, have) = (segs(url), segs(&r.path));
    if have.len() != want.len() {
        return None;
    }
    let (mut wild, mut site_wild) = (0, false);
    for (h, w) in have.iter().zip(&want) {
        if h == w {
            continue;
        }
        if h == "{}" {
            wild += 1;
        } else if w.contains("{}") && seg_re(w).is_match(h) {
            wild += 1;
            site_wild = true;
        } else if h.contains("{}") && seg_re(h).is_match(w) {
            wild += 1;
        } else {
            return None;
        }
    }
    Some((wild, site_wild))
}

/// The route a site calls ([`match_route`]), for a site on this repo: a site with a host other than loopback calls
/// another system, never a route here with the same path (D37).
pub fn site_route<'r>(site: &FetchSite, routes: &'r [RouteFact]) -> Option<(&'r RouteFact, MatchConfidence)> {
    if site.loose || site.host.as_deref().is_some_and(|h| !is_loopback(h)) {
        return None;
    }
    match_route(&site.method, &site.url, site.exact, routes)
}

/// The route a site calls: same number of path segments, each equal or matched through a `{}` on either side, and
/// the same method (a route with method ANY matches any). Among matches the one with the fewest wildcards wins
/// (then id).
///
/// With [`UNKNOWN_METHOD`] the path decides, and only when every route it matches, of any method, has the same
/// handler: the arrow to that handler holds whatever the method is. The match is never syntactic.
pub fn match_route<'r>(
    method: &str,
    url: &str,
    exact: bool,
    routes: &'r [RouteFact],
) -> Option<(&'r RouteFact, MatchConfidence)> {
    let unknown = method == UNKNOWN_METHOD;
    let mut best: Option<(&RouteFact, usize, bool)> = None;
    let mut handlers: Vec<(Option<&str>, &str)> = Vec::new();
    for r in routes {
        let Some((wild, site_wild)) = route_fits(method, url, r) else { continue };
        let h = (r.handler.as_deref(), r.file.as_str());
        if !handlers.contains(&h) {
            handlers.push(h);
        }
        if best.is_none_or(|(b, bw, _)| wild < bw || (wild == bw && r.id < b.id)) {
            best = Some((r, wild, site_wild));
        }
    }
    let (route, _, site_wild) = best?;
    if unknown && (handlers.len() > 1 || route.handler.is_none()) {
        return None;
    }
    let sure = exact && !site_wild && route.method != "ANY" && !unknown;
    Some((route, if sure { MatchConfidence::Syntactic } else { MatchConfidence::Inferred }))
}

/// Where a gateway sends a request: the one route of `routes` whose `Path` (and `Method`) predicates take it, and
/// the path it goes on with after `StripPrefix`. `None` when no route takes it, when more than one might (the winner
/// then depends on `order`), or when a `Method` predicate can't be decided because the method is unknown.
pub fn gateway_target<'g>(routes: &'g [GatewayRoute], method: &str, url: &str) -> Option<(&'g GatewayRoute, String)> {
    let segs: Vec<&str> = url.split('/').filter(|s| !s.is_empty()).collect();
    let mut hit: Option<&GatewayRoute> = None;
    for r in routes {
        let takes: Vec<Option<bool>> = r.paths.iter().map(|p| pattern_takes(p, &segs)).collect();
        if takes.contains(&None) && !takes.contains(&Some(true)) {
            return None; // a value not known in the URL decides whether this route takes it
        }
        if !takes.contains(&Some(true)) {
            continue;
        }
        if !r.methods.is_empty() && !r.methods.iter().any(|m| m == method) {
            if method == UNKNOWN_METHOD {
                return None;
            }
            continue;
        }
        if hit.is_some() {
            return None;
        }
        hit = Some(r);
    }
    let r = hit?;
    if r.strip > segs.len() {
        return None;
    }
    Some((r, format!("/{}", segs[r.strip..].join("/"))))
}

/// Whether a gateway `Path` pattern (Spring's path patterns: `**` at the end, `*` and `{name}` for one segment) takes
/// a request path: `Some(true)` or `Some(false)`, and `None` when a `{}` in the request (a value not known) stands
/// where the pattern has literal text.
fn pattern_takes(pattern: &str, segs: &[&str]) -> Option<bool> {
    let pat: Vec<&str> = pattern.split('/').filter(|s| !s.is_empty()).collect();
    let (pat, rest) = match pat.split_last() {
        Some((&"**", head)) => (head, true),
        _ => (&pat[..], false),
    };
    if segs.len() < pat.len() || (!rest && segs.len() != pat.len()) {
        return Some(false);
    }
    let mut sure = true;
    for (p, s) in pat.iter().zip(segs) {
        let any = *p == "*" || (p.starts_with('{') && p.ends_with('}') && !p[1..].contains('{'));
        if any || p == s {
            continue;
        }
        if s.contains("{}") {
            sure = false;
        } else {
            return Some(false);
        }
    }
    sure.then_some(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::Span;

    fn sym(id: &str, start: usize, end: usize) -> SymbolFact {
        SymbolFact {
            id: id.into(),
            file: id[..id.find('#').unwrap()].into(),
            name: id[id.find('#').unwrap() + 1..].into(),
            kind: SymbolKind::Function,
            exported: true,
            parent: None,
            span: Span { start, end },
            sig_hash: String::new(),
            body_hash: String::new(),
        }
    }

    #[test]
    fn finds_a_direct_fetch_with_a_template_url() {
        let src =
            "export function H({ id }) {\n  const go = () => fetch(`/api/p/${id}/convert`, { method: 'POST' });\n}\n";
        let symbols = [sym("a.tsx#H", 0, src.len())];
        let sites = find_fetch_sites(&[SourceFile { path: "a.tsx", source: src, symbols: &symbols }]);
        assert_eq!(
            sites,
            vec![FetchSite {
                file: "a.tsx".into(),
                from: "a.tsx#H".into(),
                method: "POST".into(),
                url: "/api/p/{}/convert".into(),
                host: None,
                exact: false,
                loose: false,
                via: None,
                wrapper: None
            }]
        );
    }

    #[test]
    fn follows_a_wrapper_and_ignores_member_fetch() {
        let src = "function request(path) { return fetch(`/api${path}`); }\nfunction load() { return request('/users'); }\nthis.fetch('/x');\n";
        let sites = find_fetch_sites(&[SourceFile { path: "c.ts", source: src, symbols: &[] }]);
        assert_eq!(sites.len(), 1);
        assert_eq!(sites[0].url, "/api/users");
        assert_eq!(sites[0].via.as_deref(), Some("request"));
        assert!(!sites[0].exact);
    }

    #[test]
    fn finds_nuxt_use_fetch_in_a_vue_sfc() {
        let src = "<script setup lang=\"ts\">\nconst { data } = await useFetch('/api/orders');\nasync function add() {\n  await useLazyFetch(`/api/orders/${id}`, { method: 'post' });\n}\n</script>\n";
        let symbols = [sym("o.vue#add", src.find("async function").unwrap(), src.find("</script>").unwrap())];
        let sites = find_fetch_sites(&[SourceFile { path: "o.vue", source: src, symbols: &symbols }]);
        let got: Vec<(&str, &str, &str, Option<&str>)> =
            sites.iter().map(|s| (s.from.as_str(), s.method.as_str(), s.url.as_str(), s.via.as_deref())).collect();
        assert_eq!(
            got,
            [
                ("o.vue", "GET", "/api/orders", Some("useFetch")),
                ("o.vue#add", "POST", "/api/orders/{}", Some("useLazyFetch"))
            ]
        );
    }

    #[test]
    fn client_sites_put_the_instance_prefix_in_front() {
        use crate::contract::RequestFact;
        let mut f = FileFacts::empty("ui.ts");
        let req = |url: &str, via: &str| RequestFact {
            from: "ui.ts#load".into(),
            method: "GET".into(),
            url: url.into(),
            host: None,
            exact: true,
            via: via.into(),
        };
        f.requests = vec![
            req("/orders", "http.ts#api"),
            req("/x", "http.ts#env"),
            req("/a", "vendor:axios"),
            req("/b", "ui.ts#nope"),
            req("/stock", "http.ts#post"),
            req("/loop", "http.ts#loop"),
        ];
        let through = |id: &str| match id {
            "http.ts#api" => Some(Through::Client(ClientFact {
                id: id.into(),
                lib: "ky".into(),
                prefix: Some("https://shop.test/api/".into()),
            })),
            "http.ts#env" => Some(Through::Client(ClientFact { id: id.into(), lib: "axios".into(), prefix: None })),
            "http.ts#post" => Some(Through::Wrapper(WrapperFact {
                id: id.into(),
                via: "http.ts#api".into(),
                prefix: "/v1".into(),
                method: Some("POST".into()),
            })),
            "http.ts#loop" => Some(Through::Wrapper(WrapperFact {
                id: id.into(),
                via: id.into(),
                prefix: String::new(),
                method: None,
            })),
            _ => None,
        };
        let got: Vec<String> =
            client_sites(&f, through).into_iter().map(|s| format!("{} {}", s.method, s.url)).collect();
        assert_eq!(got, ["GET /api/orders", "GET /a", "POST /api/v1/stock"]);
    }

    fn route_by(m: &str, p: &str, handler: &str) -> RouteFact {
        RouteFact {
            id: format!("route:{m} {p}"),
            method: m.into(),
            path: p.into(),
            file: "r.java".into(),
            handler: Some(handler.into()),
        }
    }

    fn methods_of(src: &str) -> Vec<(String, String)> {
        find_fetch_sites(&[SourceFile { path: "c.js", source: src, symbols: &[] }])
            .into_iter()
            .map(|s| (s.method, s.url))
            .collect()
    }

    #[test]
    fn keeps_the_host_and_never_matches_another_host_to_a_local_route() {
        let src = "fetch('https://api.stripe.com/v1/charges');\nfetch('http://localhost:8080/v1/charges');\nfetch('/v1/charges');\n";
        let sites = find_fetch_sites(&[SourceFile { path: "p.js", source: src, symbols: &[] }]);
        let hosts: Vec<Option<&str>> = sites.iter().map(|s| s.host.as_deref()).collect();
        assert_eq!(hosts, [Some("api.stripe.com"), Some("localhost:8080"), None]);
        assert!(sites.iter().all(|s| s.url == "/v1/charges"));
        let routes = [route_by("GET", "/v1/charges", "r.java#Charges.list")];
        let matched: Vec<bool> = sites.iter().map(|s| site_route(s, &routes).is_some()).collect();
        // A request to another host is not a request to this repo's route with the same path; loopback is local.
        assert_eq!(matched, [false, true, true]);
        assert_eq!(url_host("HTTPS://Api.Example.com:443/x?q=1").as_deref(), Some("api.example.com:443"));
        assert_eq!(url_host("/x"), None);
    }

    #[test]
    fn a_method_not_written_as_literal_text_is_unknown() {
        let src = "fetch('/a');\nfetch('/b', { headers: h });\nfetch('/c', opts);\nfetch('/d', { ...base, signal });\nfetch('/e', { ...base, method: 'put' });\nfetch('/f', { method: 'POST', ...base });\nfetch('/g', { method });\nfetch('/h', jsonRequest('POST', body));\nfetch('/i', { method: m });\n";
        let got = methods_of(src);
        let want = [
            ("GET", "/a"),
            ("GET", "/b"),
            ("?", "/c"),
            ("?", "/d"),
            ("PUT", "/e"),
            ("?", "/f"),
            ("?", "/g"),
            ("?", "/h"),
            ("?", "/i"),
        ];
        assert_eq!(got, want.map(|(m, u)| (m.to_string(), u.to_string())));
    }

    #[test]
    fn a_wrapper_passes_the_call_options_on_or_fixes_the_method() {
        // `request` hands its options to fetch; `post` builds them itself; `get` sends none.
        let src = "export async function request(url, options = {}) {\n  const { signal, ...rest } = options;\n  return fetch(url, { ...rest, signal });\n}\nfunction post(path, body) { return fetch(path, build('POST', body)); }\nfunction get(path) { return fetch(`/api${path}`); }\nrequest('/owners', { signal });\nrequest('/owners/1', { ...jsonRequest('PUT', payload), signal });\nrequest('/owners', jsonRequest('POST', payload));\nrequest('/vets');\npost('/visits', v);\nget('/pets', { method: 'DELETE' });\n";
        let got = methods_of(src);
        let want = [
            ("GET", "/owners"),
            ("?", "/owners/1"),
            ("?", "/owners"),
            ("GET", "/vets"),
            ("?", "/visits"),
            ("GET", "/api/pets"),
        ];
        assert_eq!(got, want.map(|(m, u)| (m.to_string(), u.to_string())));
    }

    #[test]
    fn an_unknown_method_matches_only_when_every_route_on_the_path_has_one_handler() {
        let routes = [
            route_by("GET", "/owners/{}", "r.java#Owners.find"),
            route_by("PUT", "/owners/{}", "r.java#Owners.update"),
            route_by("GET", "/vets", "r.java#Vets.list"),
            route_by("HEAD", "/vets", "r.java#Vets.list"),
        ];
        // GET and PUT /owners/{} have different handlers: a PUT read as GET would confirm the wrong arrow.
        assert!(match_route(UNKNOWN_METHOD, "/owners/{}", false, &routes).is_none());
        let (r, c) = match_route(UNKNOWN_METHOD, "/vets", true, &routes).unwrap();
        assert_eq!(r.handler.as_deref(), Some("r.java#Vets.list"));
        assert_eq!(c, MatchConfidence::Inferred);
        assert!(match_route(UNKNOWN_METHOD, "/nope", true, &routes).is_none());
    }

    fn sites_of(files: &[(&str, &str)]) -> Vec<String> {
        let files: Vec<SourceFile<'_>> =
            files.iter().map(|(path, source)| SourceFile { path, source, symbols: &[] }).collect();
        find_fetch_sites(&files)
            .into_iter()
            .map(|s| format!("{} {} {:?} loose={} exact={}", s.method, s.url, s.host.as_deref(), s.loose, s.exact))
            .collect()
    }

    #[test]
    fn a_base_from_a_variable_keeps_the_literal_path_and_its_literal_default() {
        // dockerized-spring-react-mysql: the default of the base is literal text.
        let app = "const BACKEND_HOST = import.meta.env.VITE_BACKEND_HOST || \"http://localhost:8080\";\nconst load = async () => {\n  await fetch(`${BACKEND_HOST}/api/user`);\n  await fetch(`${BACKEND_HOST}/api/user`, { method: 'POST' });\n};\n";
        assert_eq!(
            sites_of(&[("App.jsx", app)]),
            [
                "GET /api/user Some(\"localhost:8080\") loose=true exact=false",
                "POST /api/user Some(\"localhost:8080\") loose=true exact=false",
            ]
        );
        // No default: the path as written. A default on another host is that host.
        let env = "fetch(`${process.env.API}/x`);\nconst OUT = process.env.OUT ?? 'https://api.other.com/v2';\nfetch(OUT + '/y');\n";
        assert_eq!(
            sites_of(&[("e.js", env)]),
            ["GET /x None loose=true exact=false", "GET /v2/y Some(\"api.other.com\") loose=true exact=false"]
        );
    }

    #[test]
    fn a_wrapper_that_takes_an_object_reads_its_url_and_method() {
        // spring-security-react-ant-design-polls-app: `request({ url: API_BASE_URL + "/polls", method: 'POST' })`.
        let constants =
            "export const API_BASE_URL = process.env.REACT_APP_API_BASE_URL || 'http://localhost:8080/api';\n";
        let api = "import { API_BASE_URL } from '../constants';\nconst request = (options) => {\n    options = Object.assign({}, defaults, options);\n    return fetch(options.url, options);\n};\nexport function getAllPolls(page, size) {\n    return request({\n        url: API_BASE_URL + \"/polls?page=\" + page + \"&size=\" + size,\n        method: 'GET'\n    });\n}\nexport function castVote(voteData) {\n    return request({\n        url: API_BASE_URL + \"/polls/\" + voteData.pollId + \"/votes\",\n        method: 'POST',\n        body: JSON.stringify(voteData)\n    });\n}\nexport function getCurrentUser() {\n    return request({ url: API_BASE_URL + \"/user/me\" });\n}\n";
        assert_eq!(
            sites_of(&[("src/constants/index.js", constants), ("src/util/APIUtils.js", api)]),
            [
                "GET /api/polls Some(\"localhost:8080\") loose=true exact=false",
                "POST /api/polls/{}/votes Some(\"localhost:8080\") loose=true exact=false",
                "GET /api/user/me Some(\"localhost:8080\") loose=true exact=false",
            ]
        );
    }

    #[test]
    fn literals_joined_with_plus_keep_every_part() {
        // `'/api/orders/' + id` is `/api/orders/{}`, never `/api/orders`.
        let src = "fetch('/api/orders/' + id);\nfetch('/api/orders/' + id + '/lines', { method: 'POST' });\nfetch('/api/orders');\n";
        assert_eq!(
            sites_of(&[("o.js", src)]),
            [
                "GET /api/orders/{} None loose=false exact=false",
                "POST /api/orders/{}/lines None loose=false exact=false",
                "GET /api/orders None loose=false exact=true",
            ]
        );
    }

    #[test]
    fn a_base_defined_twice_gives_no_default() {
        let whole = "function get(path) { return fetch(`${path}`); }\nget('/a');\n";
        assert_eq!(
            sites_of(&[("w.js", whole)]),
            ["GET /a None loose=false exact=true"],
            "a template that is only the parameter"
        );
        let a = "export const BASE = process.env.A || '/api';\n";
        let b = "export const BASE = process.env.B || '/other';\nfetch(`${BASE}/x`);\n";
        assert_eq!(sites_of(&[("a.js", a), ("b.js", b)]), ["GET /x None loose=true exact=false"]);
    }

    #[test]
    fn a_loose_site_matches_only_the_one_route_of_the_repo_on_its_path() {
        let site = |m: &str, u: &str| FetchSite {
            file: "a.js".into(),
            from: "a.js".into(),
            method: m.into(),
            url: u.into(),
            host: None,
            exact: false,
            loose: true,
            via: None,
            wrapper: None,
        };
        let user = route_by("GET", "/api/user", "u.java#Users.list");
        let any = route_by("GET", "/api/{}", "x.java#Any.get");
        let both = [user.clone(), any];
        assert!(unique_route(&site("GET", "/api/user"), &both).is_none(), "two routes of the repo match");
        let one = [user, route_by("POST", "/api/user", "u.java#Users.add")];
        assert_eq!(
            unique_route(&site("GET", "/api/user"), &one).unwrap().handler.as_deref(),
            Some("u.java#Users.list")
        );
        assert!(unique_route(&site(UNKNOWN_METHOD, "/api/user"), &one).is_none());
        let mut far = site("GET", "/api/user");
        far.host = Some("api.other.com".into());
        assert!(unique_route(&far, &one).is_none());
    }

    fn gw(id: &str, paths: &[&str], methods: &[&str], strip: usize, service: &str) -> GatewayRoute {
        GatewayRoute {
            id: id.into(),
            paths: paths.iter().map(|p| p.to_string()).collect(),
            methods: methods.iter().map(|m| m.to_string()).collect(),
            strip,
            service: service.into(),
        }
    }

    #[test]
    fn a_gateway_route_sends_the_path_on_without_its_stripped_prefix() {
        let routes = [
            gw("customers", &["/api/customer/**"], &[], 2, "customers-service"),
            gw("vets", &["/api/vet/**"], &[], 2, "vets-service"),
            gw("visits", &["/api/visit/owners/{ownerId}/pets/**"], &["GET"], 2, "visits-service"),
        ];
        let go = |m: &str, u: &str| gateway_target(&routes, m, u).map(|(r, down)| format!("{} {down}", r.service));
        assert_eq!(go("GET", "/api/customer/owners/{}").as_deref(), Some("customers-service /owners/{}"));
        assert_eq!(go("PUT", "/api/customer/owners/{}").as_deref(), Some("customers-service /owners/{}"));
        assert_eq!(go("GET", "/api/vet/vets").as_deref(), Some("vets-service /vets"));
        assert_eq!(
            go("GET", "/api/visit/owners/{}/pets/7/visits").as_deref(),
            Some("visits-service /owners/{}/pets/7/visits")
        );
        // The `Method` predicate: another method, or one not known, doesn't take the route.
        assert_eq!(go("POST", "/api/visit/owners/1/pets/7/visits"), None);
        assert_eq!(go(UNKNOWN_METHOD, "/api/visit/owners/1/pets/7/visits"), None);
        assert_eq!(go("GET", "/api/gateway/owners/1"), None);
        assert_eq!(go("GET", "/api/customers"), None, "a prefix is whole segments");
        assert_eq!(go("GET", "/api/{}/vets"), None, "the unknown segment decides the route");
        // Two routes that take the same request: which one wins depends on `order`, so neither is proof.
        let twice = [gw("a", &["/api/**"], &[], 1, "a"), gw("b", &["/api/x/**"], &[], 2, "b")];
        assert!(gateway_target(&twice, "GET", "/api/x/1").is_none());
        // StripPrefix beyond the path: nothing left to route.
        assert!(gateway_target(&[gw("s", &["/a/**"], &[], 3, "s")], "GET", "/a/b").is_none());
    }

    #[test]
    fn matches_routes_by_segments_and_method() {
        let route = |m: &str, p: &str| RouteFact {
            id: format!("route:{m} {p}"),
            method: m.into(),
            path: p.into(),
            file: "r.ts".into(),
            handler: None,
        };
        let routes = [route("POST", "/api/p/{}/convert"), route("GET", "/api/p/{}")];
        let (r, c) = match_route("POST", "/api/p/{}/convert", false, &routes).unwrap();
        assert_eq!(r.id, "route:POST /api/p/{}/convert");
        assert_eq!(c, MatchConfidence::Inferred);
        assert!(match_route("DELETE", "/api/p/1", true, &routes).is_none());
        assert_eq!(match_route("GET", "/api/p/1", true, &routes).unwrap().1, MatchConfidence::Syntactic);
        assert_eq!(url_path("https://x.io//api/a/?q=1").as_deref(), Some("/api/a"));
    }
}
