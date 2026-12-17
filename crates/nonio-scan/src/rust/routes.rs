//! Routes of Rust HTTP services (D38): axum and actix-web, read from the expressions that build the app.
//!
//! Both frameworks build an app as one value, so a route is read from the top down: from the place the app is
//! served, through each method of the chain, into the functions and `let`s the chain names. Only what that walk
//! reaches is a route, with every prefix on the way written as a literal.
//!
//! - **axum.** The app is what `axum::serve(listener, app)` is given, what `.into_make_service()` (or
//!   `…_with_connect_info`) is called on, or what a function returning `ShuttleAxum` ends with. `.route("/p",
//!   get(h).post(g))` gives a route per method, `.nest("/p", router)` puts a router under a prefix, `.merge(router)`
//!   adds one as it is. `on(MethodFilter::GET, h)` and `any(h)` are read too.
//! - **actix-web.** The app is a chain that starts at `App::new()`. `.service(x)` takes a handler with a route
//!   attribute (`#[get("/p")]`, `#[route("/p", method = "GET")]`), a `web::scope("/p")` or a `web::resource("/p")`,
//!   or a tuple of them; `.route("/p", web::get().to(h))` gives one route; `.configure(f)` reads what `f` adds to
//!   its `ServiceConfig`.
//!
//! A router is followed into a `let` (not one that is assigned again), into a function of the repo (what its body
//! ends with) and through any method that doesn't add routes (`layer`, `with_state`, `wrap`, `app_data`…). A
//! prefix or path that is not a string literal, and a router that comes from anything else, give nothing. Apps
//! built in tests (`#[cfg(test)]`, `#[test]`, a `tests/` directory) are not the service.
//!
//! The handler is the function the route names; the route is a fact of the handler's file, or of the file that
//! registers it when the handler is a closure.

use std::collections::BTreeSet;

use super::*;

/// A route as registered: `(file that registers it, method, path, handler)`.
pub(super) type Route = (String, String, String, Option<FnId>);

const METHODS: [&str; 7] = ["get", "post", "put", "patch", "delete", "head", "options"];

static ATTRIBUTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"^#\[\s*(?:[\w:]*::)?(get|post|put|patch|delete|head|options|route)\s*\(\s*"([^"\\]*)"([^\]]*)\)\s*\]"#,
    )
    .unwrap()
});
static ATTRIBUTE_METHOD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"method\s*=\s*"([A-Za-z]+)""#).unwrap());

#[derive(Debug, Clone)]
struct Rel {
    method: String,
    path: String,
    handler: Option<FnId>,
    file: String,
}

fn under(prefix: &str, routes: Vec<Rel>) -> Vec<Rel> {
    routes.into_iter().map(|r| Rel { path: format!("{prefix}/{}", r.path), ..r }).collect()
}

/// A string literal with nothing to interpret in it.
pub(super) fn literal<'a>(text: &'a str, n: Node<'_>) -> Option<&'a str> {
    if n.kind() != "string_literal" {
        return None;
    }
    let t = &text[n.byte_range()];
    let inner = t.strip_prefix('"')?.strip_suffix('"')?;
    (!inner.contains('\\')).then_some(inner)
}

/// The arguments of a call, without the comments between them.
pub(super) fn arguments<'t>(call: Node<'t>) -> Vec<Node<'t>> {
    let args = call.child_by_field_name("arguments").map(children).unwrap_or_default();
    args.into_iter().filter(|a| !matches!(a.kind(), "line_comment" | "block_comment")).collect()
}

/// `(receiver, method name, arguments)` of `x.m(…)`.
pub(super) fn method_call<'t>(text: &str, e: Node<'t>) -> Option<(Node<'t>, String, Vec<Node<'t>>)> {
    if e.kind() != "call_expression" {
        return None;
    }
    let mut function = e.child_by_field_name("function")?;
    if function.kind() == "generic_function" {
        function = function.child_by_field_name("function")?;
    }
    if function.kind() != "field_expression" {
        return None;
    }
    let field = function.child_by_field_name("field")?;
    let args = arguments(e);
    Some((function.child_by_field_name("value")?, text[field.byte_range()].to_string(), args))
}

/// `(path segments, arguments, the path node)` of `a::b(…)`.
pub(super) fn path_call<'t>(text: &str, e: Node<'t>) -> Option<(Vec<String>, Vec<Node<'t>>, Node<'t>)> {
    if e.kind() != "call_expression" {
        return None;
    }
    let mut function = e.child_by_field_name("function")?;
    if function.kind() == "generic_function" {
        function = function.child_by_field_name("function")?;
    }
    let mut segs = Vec::new();
    if !matches!(function.kind(), "identifier" | "scoped_identifier") || !path_segments(function, text, &mut segs) {
        return None;
    }
    Some((segs, arguments(e), function))
}

/// A method chain from its base: the base, then `(method name, arguments, the call)` in the order written.
fn chain<'t>(text: &str, e: Node<'t>) -> (Node<'t>, Vec<(String, Vec<Node<'t>>, Node<'t>)>) {
    let mut links = Vec::new();
    let mut e = unwrapped(e);
    while let Some((receiver, name, args)) = method_call(text, e) {
        links.push((name, args, e));
        e = unwrapped(receiver);
    }
    links.reverse();
    (e, links)
}

/// What a wrapper around a value holds: `x.await`, `x?`, `(x)`, `&x`.
pub(super) fn unwrapped(e: Node<'_>) -> Node<'_> {
    let mut e = e;
    while matches!(
        e.kind(),
        "await_expression" | "try_expression" | "parenthesized_expression" | "reference_expression"
    ) {
        match children(e).into_iter().next_back() {
            Some(inner) => e = inner,
            None => break,
        }
    }
    e
}

/// A path as a route id keeps it: `{name}`, `{name:regex}`, `{*rest}`, `:name` and `*rest` are parameters.
fn plain(path: &str) -> String {
    let (mut out, mut depth) = (String::new(), 0usize);
    for c in path.chars() {
        match c {
            '{' => {
                if depth == 0 {
                    out.push_str("{x}");
                }
                depth += 1;
            }
            '}' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.split('/').map(|seg| if seg.starts_with('*') { "*" } else { seg }).collect::<Vec<_>>().join("/")
}

/// Whether the code at `n` only runs in tests.
fn in_test(file: &str, text: &str, n: Node<'_>) -> bool {
    if file.starts_with("tests/") || file.contains("/tests/") {
        return true;
    }
    let mut p = Some(n);
    while let Some(x) = p {
        if matches!(x.kind(), "function_item" | "mod_item") && attributes(x, text).iter().any(|a| a.contains("test")) {
            return true;
        }
        p = x.parent();
    }
    false
}

impl World {
    /// Every route the repo's Rust services register.
    pub(super) fn routes(&self) -> Vec<Route> {
        let mut out: BTreeSet<Route> = BTreeSet::new();
        let mut files: Vec<&String> = self.sources.keys().collect();
        files.sort();
        for file in files {
            let src = &self.sources[file];
            let Some(module) = src.modules.first().copied() else { continue };
            if !src.text.contains("axum") && !src.text.contains("actix") && !src.text.contains("App::new") {
                continue;
            }
            let text: &str = &src.text;
            let mut stack = vec![src.tree.root_node()];
            while let Some(n) = stack.pop() {
                if matches!(n.kind(), "macro_definition" | "macro_invocation" | "attribute_item") {
                    continue;
                }
                stack.extend(children(n));
                let found = match n.kind() {
                    "call_expression" => {
                        let scope = self.scope_at(file, module, n);
                        self.served(&scope, n)
                    }
                    "function_item" => {
                        // `async fn main() -> shuttle_axum::ShuttleAxum { … Ok(router.into()) }`.
                        let shuttle = n
                            .child_by_field_name("return_type")
                            .is_some_and(|t| text[t.byte_range()].contains("ShuttleAxum"));
                        match n.child_by_field_name("body").and_then(tail).filter(|_| shuttle) {
                            Some(end) => {
                                let scope = self.scope_at(file, module, end);
                                self.router(&scope, end, 0)
                            }
                            None => Vec::new(),
                        }
                    }
                    _ => Vec::new(),
                };
                if found.is_empty() || in_test(file, text, n) {
                    continue;
                }
                for r in found {
                    let path = plain(&r.path);
                    out.insert((r.file, r.method, path, r.handler));
                }
            }
        }
        out.into_iter().collect()
    }

    /// The routes of the app a call serves, if it serves one.
    fn served(&self, scope: &Scope<'_>, call: Node<'_>) -> Vec<Rel> {
        let text: &str = &self.src(scope.file).text;
        if let Some((receiver, name, _)) = method_call(text, call) {
            if name.starts_with("into_make_service") {
                return self.router(scope, receiver, 0);
            }
            // The whole of a chain on an actix `App`.
            let top = !call.parent().is_some_and(|p| p.kind() == "field_expression");
            if top && self.on_app(scope, call, 0) {
                return self.services(scope, call, 0);
            }
            return Vec::new();
        }
        let Some((segs, args, _)) = path_call(text, call) else { return Vec::new() };
        let segs: Vec<&str> = segs.iter().map(String::as_str).collect();
        match (segs.as_slice(), args.as_slice()) {
            (["axum", "serve"], [_, app]) => self.router(scope, *app, 0),
            _ => Vec::new(),
        }
    }

    /// Whether a chain starts at `App::new()`, directly or through `let`s.
    fn on_app(&self, scope: &Scope<'_>, e: Node<'_>, depth: usize) -> bool {
        if depth > 24 {
            return false;
        }
        let text: &str = &self.src(scope.file).text;
        let mut e = unwrapped(e);
        while let Some((receiver, _, _)) = method_call(text, e) {
            e = unwrapped(receiver);
        }
        if e.kind() == "identifier" {
            return self.bound(scope, e).is_some_and(|value| self.on_app(scope, value, depth + 1));
        }
        path_call(text, e).is_some_and(|(segs, args, function)| {
            args.is_empty()
                && segs.ends_with(&["App".to_string(), "new".to_string()])
                && self.function(scope, function, &segs, 0).is_none()
        })
    }

    /// The function a path given as a handler names.
    fn handler(&self, scope: &Scope<'_>, e: Node<'_>) -> Option<FnId> {
        let text: &str = &self.src(scope.file).text;
        let e = if e.kind() == "generic_function" { e.child_by_field_name("function")? } else { e };
        let mut segs = Vec::new();
        if !matches!(e.kind(), "identifier" | "scoped_identifier") || !path_segments(e, text, &mut segs) {
            return None;
        }
        self.function(scope, e, &segs, 0).filter(|f| !self.fns[*f].id.is_empty())
    }

    /// The value a local stands for: the `let` that binds it, when nothing assigns to it later.
    pub(super) fn bound<'t>(&self, scope: &Scope<'_>, id: Node<'t>) -> Option<Node<'t>> {
        let text: &str = &self.src(scope.file).text;
        let name = &text[id.byte_range()];
        let Some(Local::Variable(decl)) = local(id, text, name) else { return None };
        let stmt = decl.parent().filter(|p| p.kind() == "let_declaration")?;
        if stmt.child_by_field_name("alternative").is_some() {
            return None;
        }
        if has_child(stmt, "mutable_specifier") {
            let function = ancestor(stmt, "function_item")?;
            let mut stack = vec![function];
            while let Some(n) = stack.pop() {
                stack.extend(children(n));
                let assigned = matches!(n.kind(), "assignment_expression" | "compound_assignment_expr")
                    && n.child_by_field_name("left").is_some_and(|l| &text[l.byte_range()] == name);
                if assigned {
                    return None;
                }
            }
        }
        stmt.child_by_field_name("value")
    }

    /// What the function `f` returns: the expression its body ends with, and the scope to read it in.
    fn returned(&self, f: FnId) -> Option<(Scope<'_>, Node<'_>)> {
        let def = &self.fns[f];
        let src = self.sources.get(&def.file)?;
        let n = src.tree.root_node().descendant_for_byte_range(def.at, def.at)?;
        let item = ancestor(n, "function_item")?;
        let end = tail(item.child_by_field_name("body")?)?;
        Some((Scope { file: &def.file, module: def.module, self_ty: def.owner }, end))
    }

    /// The routes of an axum router expression, relative to the router.
    fn router(&self, scope: &Scope<'_>, e: Node<'_>, depth: usize) -> Vec<Rel> {
        if depth > 24 {
            return Vec::new();
        }
        let text: &str = &self.src(scope.file).text;
        let e = unwrapped(e);
        match e.kind() {
            "identifier" => match self.bound(scope, e) {
                Some(value) => self.router(scope, value, depth + 1),
                None => Vec::new(),
            },
            "call_expression" => {
                let (base, links) = chain(text, e);
                let mut out = if links.is_empty() {
                    let Some((segs, args, _)) = path_call(text, e) else { return Vec::new() };
                    // `Ok(router)`, `Some(router)`.
                    let segs: Vec<&str> = segs.iter().map(String::as_str).collect();
                    if let (["Ok" | "Some"], [inner]) = (segs.as_slice(), args.as_slice()) {
                        return self.router(scope, *inner, depth + 1);
                    }
                    return match self.callee(scope, e, 0).and_then(|(f, _)| self.returned(f)) {
                        Some((inner, end)) => self.router(&inner, end, depth + 1),
                        None => Vec::new(),
                    };
                } else {
                    self.router(scope, base, depth + 1)
                };
                for (i, (name, args, call)) in links.iter().enumerate() {
                    match (name.as_str(), args.as_slice()) {
                        ("route", [path, methods]) => {
                            if let Some(path) = literal(text, *path) {
                                for (method, handler) in self.method_router(scope, *methods, depth + 1) {
                                    out.push(Rel { method, path: path.to_string(), handler, file: scope.file.into() });
                                }
                            }
                        }
                        ("nest", [path, inner]) => {
                            if let Some(path) = literal(text, *path) {
                                out.extend(under(path, self.router(scope, *inner, depth + 1)));
                            }
                        }
                        ("merge", [inner]) => out.extend(self.router(scope, *inner, depth + 1)),
                        // A method of the repo that returns a router (`self.routes()`), first in the chain.
                        _ if i == 0 && out.is_empty() => {
                            if let Some((inner, end)) = self.callee(scope, *call, 0).and_then(|(f, _)| self.returned(f))
                            {
                                out = self.router(&inner, end, depth + 1);
                            }
                        }
                        _ => {}
                    }
                }
                out
            }
            _ => Vec::new(),
        }
    }

    /// `(method, handler)` for each method of `get(h).post(g)`.
    fn method_router(&self, scope: &Scope<'_>, e: Node<'_>, depth: usize) -> Vec<(String, Option<FnId>)> {
        if depth > 24 {
            return Vec::new();
        }
        let text: &str = &self.src(scope.file).text;
        let e = unwrapped(e);
        let (e, links) = chain(text, e);
        let Some((segs, args, function)) = path_call(text, e) else { return Vec::new() };
        // A function of the repo named `get` is not axum's.
        if self.function(scope, function, &segs, 0).is_some() {
            return Vec::new();
        }
        let name = segs.last().map_or("", String::as_str);
        let mut out = match (name, args.as_slice()) {
            (m, [h]) if METHODS.contains(&m) => vec![(m.to_uppercase(), self.handler(scope, *h))],
            ("any", [h]) => vec![("ANY".to_string(), self.handler(scope, *h))],
            ("on", [filter, h]) => {
                let filter = &text[filter.byte_range()];
                let m = filter.rsplit("::").next().unwrap_or("").to_lowercase();
                if filter.contains("MethodFilter") && METHODS.contains(&m.as_str()) {
                    vec![(m.to_uppercase(), self.handler(scope, *h))]
                } else {
                    Vec::new()
                }
            }
            _ => Vec::new(),
        };
        // Only on a method router: `.get(h)` on anything else is not a route.
        if !out.is_empty() {
            for (name, args, _) in links {
                if let (true, [h]) = (METHODS.contains(&name.as_str()), args.as_slice()) {
                    out.push((name.to_uppercase(), self.handler(scope, *h)));
                }
            }
        }
        out
    }

    /// The routes of an actix expression given to `.service(…)`, or of an `App`, scope or resource chain.
    fn services(&self, scope: &Scope<'_>, e: Node<'_>, depth: usize) -> Vec<Rel> {
        if depth > 24 {
            return Vec::new();
        }
        let text: &str = &self.src(scope.file).text;
        let e = unwrapped(e);
        let here = |method: String, path: &str, handler| Rel {
            method,
            path: path.to_string(),
            handler,
            file: scope.file.to_string(),
        };
        match e.kind() {
            "tuple_expression" => children(e).into_iter().flat_map(|x| self.services(scope, x, depth + 1)).collect(),
            // A handler with a route attribute.
            "identifier" | "scoped_identifier" => {
                if e.kind() == "identifier" {
                    if let Some(value) = self.bound(scope, e) {
                        return self.services(scope, value, depth + 1);
                    }
                }
                let Some(f) = self.handler(scope, e) else { return Vec::new() };
                self.attribute_routes(f).into_iter().map(|(m, p)| here(m, &p, Some(f))).collect()
            }
            "call_expression" => {
                let (base, links) = chain(text, e);
                if links.is_empty() {
                    // A function of the repo that returns a scope.
                    return match self.callee(scope, e, 0).and_then(|(f, _)| self.returned(f)) {
                        Some((inner, end)) => self.services(&inner, end, depth + 1),
                        None => Vec::new(),
                    };
                }
                let Some((prefix, resource)) = self.holder(scope, base, depth + 1) else { return Vec::new() };
                // A chain continued from a `let` keeps what the `let` already added.
                let mut out = match (base.kind(), self.bound(scope, base)) {
                    ("identifier", Some(value)) if method_call(text, unwrapped(value)).is_some() => {
                        self.services(scope, value, depth + 1)
                    }
                    _ => Vec::new(),
                };
                for (name, args, _) in &links {
                    match (resource, name.as_str(), args.as_slice()) {
                        (false, "service", [x]) => out.extend(under(&prefix, self.services(scope, *x, depth + 1))),
                        (false, "route", [path, route]) => {
                            if let (Some(path), Some((m, h))) = (literal(text, *path), self.actix_route(scope, *route))
                            {
                                out.push(here(m, &format!("{prefix}/{path}"), h));
                            }
                        }
                        (false, "configure", [f]) => {
                            if let Some(f) = self.handler(scope, *f) {
                                out.extend(under(&prefix, self.configured(f, depth + 1)));
                            } else if f.kind() == "closure_expression" {
                                // `.configure(|cfg| api::config(cfg, &limits))`.
                                let params = f.child_by_field_name("parameters").map(children).unwrap_or_default();
                                if let ([param], Some(body)) = (params.as_slice(), f.child_by_field_name("body")) {
                                    let name = &text[param.byte_range()];
                                    out.extend(under(&prefix, self.handed_on(scope, body, name, depth + 1)));
                                }
                            }
                        }
                        (true, "route", [route]) => {
                            if let Some((m, h)) = self.actix_route(scope, *route) {
                                out.push(here(m, &prefix, h));
                            }
                        }
                        (true, "to", [h]) => out.push(here("ANY".to_string(), &prefix, self.handler(scope, *h))),
                        (true, m, [h]) if METHODS.contains(&m) => {
                            out.push(here(m.to_uppercase(), &prefix, self.handler(scope, *h)));
                        }
                        _ => {}
                    }
                }
                out
            }
            _ => Vec::new(),
        }
    }

    /// What a chain is built on: `(prefix, whether it is a resource)` for `App::new()`, `web::scope("/p")`,
    /// `web::resource("/p")` and a `ServiceConfig` parameter. None for anything else.
    fn holder(&self, scope: &Scope<'_>, e: Node<'_>, depth: usize) -> Option<(String, bool)> {
        if depth > 24 {
            return None;
        }
        let text: &str = &self.src(scope.file).text;
        let (e, _) = chain(text, e);
        if e.kind() == "identifier" {
            // `cfg: &mut web::ServiceConfig`.
            let name = &text[e.byte_range()];
            let Some(Local::Variable(decl)) = local(e, text, name) else { return None };
            let Some(param) = decl.parent().filter(|p| p.kind() == "parameter") else {
                // `let app = App::new()…;`.
                return self.holder(scope, self.bound(scope, e)?, depth + 1);
            };
            let ty = &text[param.child_by_field_name("type")?.byte_range()];
            return ty.contains("ServiceConfig").then(|| (String::new(), false));
        }
        let (segs, args, function) = path_call(text, e)?;
        if self.function(scope, function, &segs, 0).is_some() {
            return None;
        }
        let segs: Vec<&str> = segs.iter().map(String::as_str).collect();
        match (segs.as_slice(), args.as_slice()) {
            ([.., "App", "new"], []) => Some((String::new(), false)),
            (["web", "scope"] | ["scope"] | [.., "Scope", "new"], [path]) => {
                Some((literal(text, *path)?.to_string(), false))
            }
            (["web", "resource"] | ["resource"] | [.., "Resource", "new"], [path]) => {
                Some((literal(text, *path)?.to_string(), true))
            }
            _ => None,
        }
    }

    /// `(method, handler)` of `web::get().to(h)`.
    fn actix_route(&self, scope: &Scope<'_>, e: Node<'_>) -> Option<(String, Option<FnId>)> {
        let text: &str = &self.src(scope.file).text;
        let (mut method, mut handler, mut seen) = (None, None, false);
        let mut e = unwrapped(e);
        while let Some((receiver, name, args)) = method_call(text, e) {
            match (name.as_str(), args.as_slice()) {
                ("to", [h]) => {
                    handler = self.handler(scope, *h);
                    seen = true;
                }
                ("method", [m]) => {
                    let m = text[m.byte_range()].rsplit("::").next().unwrap_or("").to_lowercase();
                    method = METHODS.contains(&m.as_str()).then(|| m.to_uppercase());
                    method.as_ref()?;
                }
                _ => {}
            }
            e = unwrapped(receiver);
        }
        let (segs, args, function) = path_call(text, e)?;
        if !seen || !args.is_empty() || self.function(scope, function, &segs, 0).is_some() {
            return None;
        }
        let segs: Vec<&str> = segs.iter().map(String::as_str).collect();
        let method = match segs.as_slice() {
            ["web", m] | [m] if METHODS.contains(m) => m.to_uppercase(),
            ["web", "route"] | ["route"] | [.., "Route", "new"] => method.unwrap_or_else(|| "ANY".to_string()),
            _ => return None,
        };
        Some((method, handler))
    }

    /// The routes a `fn config(cfg: &mut web::ServiceConfig)` adds.
    fn configured(&self, f: FnId, depth: usize) -> Vec<Rel> {
        let def = &self.fns[f];
        let Some(src) = self.sources.get(&def.file) else { return Vec::new() };
        let text: &str = &src.text;
        let item =
            src.tree.root_node().descendant_for_byte_range(def.at, def.at).and_then(|n| ancestor(n, "function_item"));
        let Some(body) = item.and_then(|i| i.child_by_field_name("body")) else { return Vec::new() };
        let scope = Scope { file: &def.file, module: def.module, self_ty: def.owner };
        let mut out = Vec::new();
        let mut stack = children(body);
        while let Some(n) = stack.pop() {
            if matches!(n.kind(), "macro_invocation" | "closure_expression" | "function_item") {
                continue;
            }
            // The whole of each chain on the config, once.
            let chain = method_call(text, n).is_some()
                && !n.parent().is_some_and(|p| p.kind() == "field_expression")
                && self.holder(&scope, n, 0).is_some_and(|(prefix, resource)| prefix.is_empty() && !resource)
                && self.chain_base_is_local(&scope, n);
            if chain {
                out.extend(self.services(&scope, n, depth + 1));
            } else {
                stack.extend(children(n));
            }
        }
        // `other::config(cfg)`: the config handed on to another function.
        let params = item.and_then(|i| i.child_by_field_name("parameters")).map(children).unwrap_or_default();
        for p in params {
            let typed = p.child_by_field_name("type").is_some_and(|t| text[t.byte_range()].contains("ServiceConfig"));
            if let (true, Some(pattern)) = (typed, p.child_by_field_name("pattern")) {
                out.extend(self.handed_on(&scope, body, &text[pattern.byte_range()], depth + 1));
            }
        }
        out
    }

    /// The routes of the config functions of the repo that `body` calls with the config `name`.
    fn handed_on(&self, scope: &Scope<'_>, body: Node<'_>, name: &str, depth: usize) -> Vec<Rel> {
        if depth > 24 {
            return Vec::new();
        }
        let text: &str = &self.src(scope.file).text;
        let mut out = Vec::new();
        let mut stack = vec![body];
        while let Some(n) = stack.pop() {
            if matches!(n.kind(), "macro_invocation" | "function_item") {
                continue;
            }
            stack.extend(children(n));
            let Some((_, args, _)) = path_call(text, n) else { continue };
            if !args.iter().any(|a| a.kind() == "identifier" && &text[a.byte_range()] == name) {
                continue;
            }
            if let Some((f, _)) = self.callee(scope, n, 0) {
                out.extend(self.configured(f, depth + 1));
            }
        }
        out
    }

    /// Whether a chain starts at a local (the config parameter), not at `App::new()`.
    fn chain_base_is_local(&self, scope: &Scope<'_>, e: Node<'_>) -> bool {
        let text: &str = &self.src(scope.file).text;
        let mut e = unwrapped(e);
        while let Some((receiver, _, _)) = method_call(text, e) {
            e = unwrapped(receiver);
        }
        e.kind() == "identifier"
    }

    /// The routes the attributes of a handler give: `#[get("/p")]`, `#[route("/p", method = "GET")]`.
    fn attribute_routes(&self, f: FnId) -> Vec<(String, String)> {
        let def = &self.fns[f];
        let Some(src) = self.sources.get(&def.file) else { return Vec::new() };
        let item =
            src.tree.root_node().descendant_for_byte_range(def.at, def.at).and_then(|n| ancestor(n, "function_item"));
        let Some(item) = item else { return Vec::new() };
        let mut out = Vec::new();
        for a in attributes(item, &src.text) {
            let Some(c) = ATTRIBUTE.captures(a) else { continue };
            match &c[1] {
                "route" => {
                    for m in ATTRIBUTE_METHOD.captures_iter(&c[3]) {
                        let m = m[1].to_lowercase();
                        if METHODS.contains(&m.as_str()) {
                            out.push((m.to_uppercase(), c[2].to_string()));
                        }
                    }
                }
                m => out.push((m.to_uppercase(), c[2].to_string())),
            }
        }
        out
    }
}

/// The expression a block ends with (its value).
fn tail(block: Node<'_>) -> Option<Node<'_>> {
    let last = children(block).into_iter().rfind(|c| !matches!(c.kind(), "line_comment" | "block_comment"))?;
    let statement = last.kind().ends_with("_statement")
        || last.kind().ends_with("_declaration")
        || last.kind().ends_with("_item")
        || last.kind() == "macro_definition";
    (!statement).then_some(last)
}
