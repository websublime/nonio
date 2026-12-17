//! Requests a Rust file sends with `reqwest` or `ureq` (D38).
//!
//! A call is a request only when it is the library's by what the code writes:
//!
//! - **reqwest.** `reqwest::get(url)` and `reqwest::blocking::get(url)`; `get`, `post`, `put`, `patch`, `delete`,
//!   `head` and `request(Method::X, url)` on a client: `Client::new()`, `Client::default()`, a
//!   `Client::builder()…build()` chain, or a parameter, `let`, struct field or function of the repo whose written
//!   type is `reqwest::Client` or `reqwest::blocking::Client` (also behind `&`, `Arc`, `Rc`, `Box`, actix's `Data`).
//! - **ureq.** `ureq::get(url)` and the other verbs, also on a `ureq::Agent` (`ureq::agent()`,
//!   `ureq::builder()…build()`, or a written type).
//!
//! The path must lead out of the repo: `use` lines are followed, and a module, a crate or a local of that name in
//! the way gives nothing. Never by the name of the variable (D16).
//!
//! The URL must be absolute with a literal host: a string literal, a `format!("…{}…", …)`, literals joined with
//! `+`, or a name with one value (a `const`, or a `let` nothing assigns to again). What is not literal in the path
//! is `{}`. A URL whose host name is not literal text is no request: the host is what tells which application it
//! reaches. A port that is not literal is left out. Calls inside a macro are not read.

use nonio_facts::{RequestFact, UNKNOWN_METHOD};

use super::routes::{literal, method_call, path_call, unwrapped};
use super::*;

const VERBS: [&str; 6] = ["get", "post", "put", "patch", "delete", "head"];

fn strs(segs: &[String]) -> Vec<&str> {
    segs.iter().map(String::as_str).collect()
}

const REQWEST: &str = "vendor:reqwest";
const UREQ: &str = "vendor:ureq";

/// The library whose client type a path names (`reqwest::Client`, `reqwest::blocking::Client`, `ureq::Agent`),
/// with `rest` after it.
fn client_path(segs: &[String], rest: &[&str]) -> Option<&'static str> {
    let segs = strs(segs);
    let (head, tail) = segs.split_at_checked(segs.len().checked_sub(rest.len())?)?;
    if tail != rest {
        return None;
    }
    match head {
        ["reqwest", "Client"] | ["reqwest", "blocking", "Client"] => Some(REQWEST),
        ["ureq", "Agent"] => Some(UREQ),
        _ => None,
    }
}

/// The library a path that makes a client belongs to: `Client::new()`, `ureq::agent()`.
fn made_by(path: &[String]) -> Option<&'static str> {
    ["new", "default", "new_with_defaults"]
        .iter()
        .find_map(|c| client_path(path, &[c]))
        .or_else(|| (strs(path) == ["ureq", "agent"]).then_some(UREQ))
}

/// The library a path that starts a builder belongs to: `Client::builder()`, `ureq::builder()`.
fn built_by(path: &[String]) -> Option<&'static str> {
    client_path(path, &["builder"]).or_else(|| match strs(path).as_slice() {
        ["reqwest", "ClientBuilder", "new"] | ["reqwest", "blocking", "ClientBuilder", "new"] => Some(REQWEST),
        ["ureq", "builder"] | ["ureq", "AgentBuilder", "new"] => Some(UREQ),
        _ => None,
    })
}

/// The holes of a format string as `{}`, with their count. `None` when it writes a brace (`{{`).
fn format_holes(format: &str) -> Option<(String, usize)> {
    let (mut out, mut holes) = (String::new(), 0);
    let mut rest = format;
    while let Some(i) = rest.find(['{', '}']) {
        out.push_str(&rest[..i]);
        if !rest[i..].starts_with('{') || rest[i..].starts_with("{{") {
            return None;
        }
        let end = rest[i..].find('}')?;
        out.push_str("{}");
        holes += 1;
        rest = &rest[i + end + 1..];
    }
    out.push_str(rest);
    Some((out, holes))
}

impl World {
    /// The requests one file sends: `(byte of the call, request)`, with `from` left empty.
    pub(super) fn requests(&self, file: &str) -> Vec<(usize, RequestFact)> {
        let Some(src) = self.sources.get(file) else { return Vec::new() };
        if !src.text.contains("reqwest") && !src.text.contains("ureq") {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut stack = vec![src.tree.root_node()];
        while let Some(n) = stack.pop() {
            if matches!(n.kind(), "macro_definition" | "macro_invocation" | "attribute_item") {
                continue;
            }
            stack.extend(children(n));
            if n.kind() != "call_expression" {
                continue;
            }
            // Under every root that reaches the file, the request must be the same one.
            let mut found: Vec<Option<RequestFact>> =
                src.modules.iter().map(|m| self.request(&self.scope_at(file, *m, n), n)).collect();
            found.dedup();
            if let [Some(request)] = found.as_slice() {
                out.push((n.start_byte(), request.clone()));
            }
        }
        out.sort_by_key(|(at, _)| *at);
        out
    }

    fn request(&self, scope: &Scope<'_>, call: Node<'_>) -> Option<RequestFact> {
        let text: &str = &self.src(scope.file).text;
        let (via, method, url) = if let Some((receiver, name, args)) = method_call(text, call) {
            let (method, url) = match (name.as_str(), args.as_slice()) {
                (verb, [url]) if VERBS.contains(&verb) => (verb.to_uppercase(), *url),
                ("request", [method, url]) => {
                    let written = &text[method.byte_range()];
                    let m = written.rsplit("::").next().unwrap_or("").to_lowercase();
                    let known = written.contains("Method::") && VERBS.contains(&m.as_str());
                    (if known { m.to_uppercase() } else { UNKNOWN_METHOD.to_string() }, *url)
                }
                _ => return None,
            };
            (self.client(scope, receiver, 0)?, method, url)
        } else {
            let (segs, args, function) = path_call(text, call)?;
            let [url] = args.as_slice() else { return None };
            let path = self.foreign(scope, function, &segs)?;
            match strs(&path).as_slice() {
                ["reqwest", "get"] | ["reqwest", "blocking", "get"] => (REQWEST, "GET".to_string(), *url),
                ["ureq", verb] if VERBS.contains(verb) => (UREQ, verb.to_uppercase(), *url),
                _ => return None,
            }
        };
        let (raw, holes) = self.url_text(scope, url, 0)?;
        let (host, path) = crate::routes::request_target(&raw)?;
        Some(RequestFact {
            from: String::new(),
            method,
            url: path,
            host: Some(host),
            exact: holes == 0,
            via: via.into(),
        })
    }

    /// The path outside the repo a written path names: `use` lines followed, and nothing of the repo (a module, a
    /// crate, a local) under its first name.
    fn foreign(&self, scope: &Scope<'_>, at: Node<'_>, segs: &[String]) -> Option<Vec<String>> {
        let text: &str = &self.src(scope.file).text;
        let mut segs = segs.to_vec();
        match local(at, text, segs.first()?) {
            Some(Local::Path(path)) => {
                segs.splice(0..1, path);
            }
            Some(_) => return None,
            None => {}
        }
        let module = &self.modules[scope.module];
        for _ in 0..8 {
            let first = segs.first()?.as_str();
            if matches!(first, "crate" | "self" | "super" | "Self") {
                return None;
            }
            // `use reqwest;` names the crate itself.
            let uses = module.uses.get(first).filter(|uses| !uses.iter().all(|u| strs(&u.segs) == [first]));
            if let Some(uses) = uses {
                let [one] = uses.as_slice() else { return None };
                let path = one.segs.clone();
                segs.splice(0..1, path);
                continue;
            }
            let of_repo = module.types.contains_key(first)
                || module.values.contains_key(first)
                || self.crates.contains_key(first);
            return (!of_repo).then_some(segs);
        }
        None
    }

    /// The library a written type is the client of, also behind `&`, `Arc`, `Rc`, `Box` or actix's `Data`.
    fn client_type(&self, scope: &Scope<'_>, t: Node<'_>, depth: usize) -> Option<&'static str> {
        if depth > 8 {
            return None;
        }
        let text: &str = &self.src(scope.file).text;
        match t.kind() {
            "reference_type" => self.client_type(scope, t.child_by_field_name("type")?, depth + 1),
            "generic_type" => {
                let base = t.child_by_field_name("type")?;
                let mut segs = Vec::new();
                if !path_segments(base, text, &mut segs) {
                    return None;
                }
                let wrapper = matches!(segs.last().map(String::as_str), Some("Arc" | "Rc" | "Box" | "Data"));
                if !wrapper || self.named(scope, base, &segs, 0).is_some() {
                    return None;
                }
                let inner = children(t.child_by_field_name("type_arguments")?).into_iter().find(|a| a.is_named())?;
                self.client_type(scope, inner, depth + 1)
            }
            "type_identifier" | "scoped_type_identifier" => {
                let mut segs = Vec::new();
                if !path_segments(t, text, &mut segs) {
                    return None;
                }
                client_path(&self.foreign(scope, t, &segs)?, &[])
            }
            _ => None,
        }
    }

    /// The library an expression is a client of, by what the code writes.
    fn client(&self, scope: &Scope<'_>, e: Node<'_>, depth: usize) -> Option<&'static str> {
        if depth > 12 {
            return None;
        }
        let text: &str = &self.src(scope.file).text;
        let e = unwrapped(e);
        match e.kind() {
            "identifier" => {
                let Local::Variable(id) = local(e, text, &text[e.byte_range()])? else { return None };
                let decl = id.parent()?;
                match decl.kind() {
                    "parameter" => self.client_type(scope, decl.child_by_field_name("type")?, 0),
                    "let_declaration" if decl.child_by_field_name("alternative").is_none() => {
                        match decl.child_by_field_name("type") {
                            Some(t) => self.client_type(scope, t, 0),
                            None => self.client(scope, decl.child_by_field_name("value")?, depth + 1),
                        }
                    }
                    _ => None,
                }
            }
            "field_expression" => {
                let field = e.child_by_field_name("field")?;
                let owner = self.expr_type(scope, e.child_by_field_name("value")?, 0)?;
                self.field_client(&owner, &text[field.byte_range()])
            }
            "call_expression" => {
                if let Some((receiver, name, args)) = method_call(text, e) {
                    return match name.as_str() {
                        "clone" | "unwrap" | "expect" | "unwrap_or_default" => self.client(scope, receiver, depth + 1),
                        "build" if args.is_empty() => {
                            // `Client::builder()…build()`.
                            let mut base = unwrapped(receiver);
                            while let Some((inner, _, _)) = method_call(text, base) {
                                base = unwrapped(inner);
                            }
                            let (segs, _, function) = path_call(text, base)?;
                            built_by(&self.foreign(scope, function, &segs)?)
                        }
                        _ => None,
                    };
                }
                let (segs, _, function) = path_call(text, e)?;
                if let Some(lib) = self.foreign(scope, function, &segs).and_then(|path| made_by(&path)) {
                    return Some(lib);
                }
                // A function of the repo that says it returns a client.
                let (f, _) = self.callee(scope, e, 0)?;
                let def = &self.fns[f];
                let at = self.src(&def.file).tree.root_node().descendant_for_byte_range(def.at, def.at)?;
                let inside = Scope { file: &def.file, module: def.module, self_ty: def.owner };
                self.client_type(&inside, ancestor(at, "function_item")?.child_by_field_name("return_type")?, 0)
            }
            _ => None,
        }
    }

    /// The library the field `name` of a struct of the repo is written as a client of.
    fn field_client(&self, owner: &Ty, name: &str) -> Option<&'static str> {
        let t = match owner {
            Ty::Named(t) => *t,
            Ty::Smart(inner) => return self.field_client(inner, name),
            Ty::Fallible(_) => return None,
        };
        let def = &self.types[t];
        let src = self.src(&def.file);
        let scope = Scope { file: &def.file, module: def.module, self_ty: Some(t) };
        let at = src.tree.root_node().descendant_for_byte_range(def.at, def.at)?;
        let body = ancestor(at, "struct_item")?.child_by_field_name("body")?;
        let field = children(body).into_iter().find(|f| {
            f.kind() == "field_declaration"
                && f.child_by_field_name("name").is_some_and(|x| &src.text[x.byte_range()] == name)
        })?;
        self.client_type(&scope, field.child_by_field_name("type")?, 0)
    }

    /// The text a URL expression always has, with `{}` for what isn't literal, and how many `{}` it has. `None`
    /// when a literal can't be read as written (an escape, a written brace).
    fn url_text(&self, scope: &Scope<'_>, e: Node<'_>, depth: usize) -> Option<(String, usize)> {
        let hole = || Some(("{}".to_string(), 1));
        if depth > 8 {
            return hole();
        }
        let text: &str = &self.src(scope.file).text;
        let e = unwrapped(e);
        match e.kind() {
            "string_literal" => Some((literal(text, e)?.to_string(), 0)),
            "macro_invocation" => {
                let name = e.child_by_field_name("macro").map(|m| &text[m.byte_range()]);
                if !matches!(name, Some("format" | "std::format")) {
                    return hole();
                }
                let tokens = children(e).into_iter().find(|c| c.kind() == "token_tree")?;
                let first = children(tokens).into_iter().find(|c| c.is_named())?;
                format_holes(literal(text, first)?)
            }
            "identifier" => {
                let name = &text[e.byte_range()];
                match local(e, text, name) {
                    Some(_) => match self.bound(scope, e) {
                        Some(value) => self.url_text(scope, value, depth + 1),
                        None => hole(),
                    },
                    None => match self.constant(scope, name) {
                        Some(value) => self.url_text(scope, value, depth + 1),
                        None => hole(),
                    },
                }
            }
            "binary_expression" => {
                if e.child_by_field_name("operator").map(|op| &text[op.byte_range()]) != Some("+") {
                    return hole();
                }
                let (l, lh) = self.url_text(scope, e.child_by_field_name("left")?, depth + 1)?;
                let (r, rh) = self.url_text(scope, e.child_by_field_name("right")?, depth + 1)?;
                Some((l + &r, lh + rh))
            }
            "call_expression" => {
                if let Some((receiver, name, args)) = method_call(text, e) {
                    let same = matches!(name.as_str(), "to_string" | "to_owned" | "as_str" | "clone" | "into");
                    return if same && args.is_empty() { self.url_text(scope, receiver, depth + 1) } else { hole() };
                }
                match path_call(text, e) {
                    Some((segs, args, function)) if strs(&segs) == ["String", "from"] && args.len() == 1 => {
                        if self.named(scope, function, &segs[..1], 0).is_some() {
                            return hole();
                        }
                        self.url_text(scope, args[0], depth + 1)
                    }
                    _ => hole(),
                }
            }
            _ => hole(),
        }
    }

    /// The value of the one `const` or immutable `static` of this name the file writes outside its functions, when
    /// the module has the name as its own.
    fn constant<'w>(&'w self, scope: &Scope<'w>, name: &str) -> Option<Node<'w>> {
        let module = &self.modules[scope.module];
        if module.uses.contains_key(name) {
            return None;
        }
        let src = self.src(scope.file);
        let mut found = Vec::new();
        let mut stack = vec![src.tree.root_node()];
        while let Some(n) = stack.pop() {
            if matches!(n.kind(), "function_item" | "macro_invocation" | "macro_definition") {
                continue;
            }
            stack.extend(children(n));
            let named = matches!(n.kind(), "const_item" | "static_item")
                && n.child_by_field_name("name").is_some_and(|x| &src.text[x.byte_range()] == name);
            if named {
                found.push(n);
            }
        }
        let [one] = found.as_slice() else { return None };
        if has_child(*one, "mutable_specifier") {
            return None;
        }
        one.child_by_field_name("value")
    }
}

#[cfg(test)]
mod tests {
    use super::format_holes;

    #[test]
    fn format_strings() {
        assert_eq!(format_holes("http://o:1/a/{}/b/{id}/{0:?}"), Some(("http://o:1/a/{}/b/{}/{}".into(), 3)));
        assert_eq!(format_holes("/a/{{x}}"), None);
        assert_eq!(format_holes("/plain"), Some(("/plain".into(), 0)));
    }
}
