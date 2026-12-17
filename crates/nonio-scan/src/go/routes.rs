//! Routes of Go HTTP routers (D38), read from the calls that register them.
//!
//! A route is a fact only when the whole path is written: a literal path, on a router whose own prefix is known.
//!
//! - **A router** is what a constructor of the framework returns (`http.NewServeMux()`, `gin.Default()`,
//!   `gin.New()`, `echo.New()`, `chi.NewRouter()`, `fiber.New()`, `mux.NewRouter()`), bound once to a local; a
//!   parameter or a struct field whose written type can only be the root (`*gin.Engine`, `*echo.Echo`,
//!   `*http.ServeMux`); `http.HandleFunc` and `http.Handle` themselves (the default mux).
//! - **A group** adds its literal prefix: `r.Group("/api")` (gin, echo, fiber), the router a chi or fiber
//!   `r.Route("/api", func(r chi.Router) { … })` hands to its function, chi's `r.Group(func(r chi.Router) { … })`
//!   and `r.With(…)`, gorilla's `r.PathPrefix("/api").Subrouter()`.
//! - **Nothing** for a router whose prefix is decided elsewhere: a parameter typed `chi.Router`,
//!   `*gin.RouterGroup`, `*mux.Router` (it may be a group), a local that is assigned again, and a chi, fiber or
//!   gorilla router that leaves the function (returned, or passed to anything but `net/http`: it may be mounted
//!   under a prefix). When the repo strips a prefix in front of a handler (`http.StripPrefix`, other than for a
//!   file server), that holds for every framework, and typed parameters and fields give nothing.
//!
//! A `_test.go` file registers nothing, and its calls are not callers: a test builds routers of its own.
//!
//! The handler is the function the registration names (`h`, `pkg.H`, `s.handle`, also inside
//! `http.HandlerFunc(…)` or one middleware call `auth(h)`, or the function called with no arguments to build it:
//! `s.handleOrders()`), resolved as a call would be; the
//! route is a fact of the handler's file. A function literal has no handler: the route stays in the file that
//! registers it.

use super::*;

/// A route as registered: where, and the function that handles it.
pub(crate) struct GoRoute<'g> {
    pub(crate) method: String,
    pub(crate) path: String,
    /// The file that registers it.
    pub(crate) file: &'g str,
    pub(crate) handler: Option<Def<'g>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fw {
    Http,
    Gin,
    Echo,
    Chi,
    Fiber,
    Gorilla,
}

struct Router {
    fw: Fw,
    prefix: String,
}

/// What the whole repo says: whether a prefix is stripped somewhere, and where each name is written.
struct Cx<'a, 'g> {
    strips: bool,
    names: HashMap<&'a str, Vec<(&'a GoFile<'g>, usize)>>,
}

const UPPER: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
const TITLE: [&str; 7] = ["Get", "Post", "Put", "Patch", "Delete", "Head", "Options"];

/// The framework an import path belongs to, whatever its major version (`…/echo/v4`).
fn framework(path: &str) -> Option<Fw> {
    let base = match path.rsplit_once('/') {
        Some((base, last))
            if last.len() > 1 && last.starts_with('v') && last[1..].chars().all(|c| c.is_ascii_digit()) =>
        {
            base
        }
        _ => path,
    };
    Some(match base {
        "net/http" => Fw::Http,
        "github.com/gin-gonic/gin" => Fw::Gin,
        "github.com/labstack/echo" => Fw::Echo,
        "github.com/go-chi/chi" => Fw::Chi,
        "github.com/gofiber/fiber" => Fw::Fiber,
        "github.com/gorilla/mux" => Fw::Gorilla,
        _ => return None,
    })
}

pub(super) fn is_test(f: &GoFile<'_>) -> bool {
    f.facts.file.ends_with("_test.go")
}

/// A string literal with nothing to interpret in it.
pub(super) fn literal<'a>(f: &'a GoFile<'_>, n: Node<'_>) -> Option<&'a str> {
    if !matches!(n.kind(), "interpreted_string_literal" | "raw_string_literal") {
        return None;
    }
    let text = &f.text[n.byte_range()];
    let inner = text.get(1..text.len().checked_sub(1)?)?;
    (!inner.contains('\\')).then_some(inner)
}

/// `(operand, method name)` of `x.M(…)`.
pub(super) fn selector_call<'t>(f: &GoFile<'_>, call: Node<'t>) -> Option<(Node<'t>, String)> {
    if call.kind() != "call_expression" {
        return None;
    }
    let function = call.child_by_field_name("function")?;
    if function.kind() != "selector_expression" {
        return None;
    }
    let field = function.child_by_field_name("field")?;
    Some((function.child_by_field_name("operand")?, f.text[field.byte_range()].to_string()))
}

pub(super) fn arguments<'t>(call: Node<'t>) -> Vec<Node<'t>> {
    call.child_by_field_name("arguments").map(children).unwrap_or_default()
}

/// The framework a package name stands for here: an import, not a local.
pub(super) fn package(f: &GoFile<'_>, operand: Node<'_>) -> Option<Fw> {
    let name = &f.text[operand.byte_range()];
    match operand.kind() {
        // The package of a written type.
        "package_identifier" => {}
        "identifier" if f.local(name, operand.start_byte()).is_none() => {}
        _ => return None,
    }
    match f.imports.get(name)? {
        Import::Vendor(path) => framework(path),
        Import::Repo(_) => None,
    }
}

/// A written type that can only be the root router of its framework.
fn root_type(f: &GoFile<'_>, t: Node<'_>) -> Option<Fw> {
    let t = if t.kind() == "pointer_type" { *children(t).first()? } else { t };
    if t.kind() != "qualified_type" {
        return None;
    }
    let fw = package(f, t.child_by_field_name("package")?)?;
    let name = &f.text[t.child_by_field_name("name")?.byte_range()];
    matches!((fw, name), (Fw::Gin, "Engine") | (Fw::Echo, "Echo") | (Fw::Http, "ServeMux")).then_some(fw)
}

/// An HTTP method written as a literal or as `http.MethodGet`.
pub(super) fn method(f: &GoFile<'_>, n: Node<'_>) -> Option<String> {
    let m = match literal(f, n) {
        Some(m) => m.to_string(),
        None => {
            if n.kind() != "selector_expression" || package(f, n.child_by_field_name("operand")?) != Some(Fw::Http) {
                return None;
            }
            let field = &f.text[n.child_by_field_name("field")?.byte_range()];
            field.strip_prefix("Method")?.to_uppercase()
        }
    };
    UPPER.contains(&m.as_str()).then_some(m)
}

fn join(prefix: &str, path: &str) -> String {
    format!("{prefix}/{path}")
}

/// A path with each `{name}` or `{name:regex}` (the regex may have braces of its own) as `{x}`.
fn plain_params(path: &str) -> String {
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
    out
}

/// Whether a file strips a prefix in front of a handler that is not a file server.
pub(super) fn strips(f: &GoFile<'_>) -> bool {
    let mut stack = vec![f.tree.root_node()];
    while let Some(n) = stack.pop() {
        stack.extend(children(n));
        let Some((operand, name)) = selector_call(f, n) else { continue };
        if name != "StripPrefix" || package(f, operand) != Some(Fw::Http) {
            continue;
        }
        let served = arguments(n).get(1).and_then(|a| selector_call(f, *a)).is_some_and(|(operand, name)| {
            matches!(name.as_str(), "FileServer" | "FileServerFS") && package(f, operand) == Some(Fw::Http)
        });
        if !served {
            return true;
        }
    }
    false
}

impl<'g> Go<'g> {
    /// Every route the repo's Go files register.
    pub(crate) fn routes(&self) -> Vec<GoRoute<'g>> {
        let mut files: Vec<&GoFile<'g>> = self.files.values().collect();
        files.sort_by_key(|f| f.facts.file.as_str());
        // Only a file that imports one of the frameworks registers routes.
        let uses_one =
            |f: &GoFile<'g>| f.imports.values().any(|i| matches!(i, Import::Vendor(p) if framework(p).is_some()));
        if !files.iter().any(|f| uses_one(f)) {
            return Vec::new();
        }
        let mut cx = Cx { strips: files.iter().any(|f| strips(f)), names: HashMap::new() };
        for f in &files {
            let mut stack = vec![f.tree.root_node()];
            while let Some(n) = stack.pop() {
                stack.extend(children(n));
                if matches!(n.kind(), "identifier" | "field_identifier") {
                    cx.names.entry(&f.text[n.byte_range()]).or_default().push((*f, n.start_byte()));
                }
            }
        }
        let mut out = Vec::new();
        // A `_test.go` file is not part of the program: what it registers, and what it calls, is not the app's.
        for f in files.into_iter().filter(|f| uses_one(f) && !is_test(f)) {
            let mut found = Vec::new();
            let mut stack = vec![f.tree.root_node()];
            while let Some(n) = stack.pop() {
                stack.extend(children(n));
                if n.kind() == "call_expression" {
                    self.registered(&cx, f, n, &mut found);
                }
            }
            found.sort_by_key(|(at, _)| *at);
            out.extend(found.into_iter().map(|(_, r)| r));
        }
        out
    }

    /// The routes the call `call` registers, if it is a registration.
    fn registered(&self, cx: &Cx<'_, 'g>, f: &GoFile<'g>, call: Node<'_>, out: &mut Vec<(usize, GoRoute<'g>)>) {
        let Some((operand, name)) = selector_call(f, call) else { return };
        let args = arguments(call);
        // A registration has a literal path first or second: look no further for any other call.
        if !args.iter().take(2).any(|a| literal(f, *a).is_some()) {
            return;
        }
        let routers = if package(f, operand) == Some(Fw::Http) {
            // The default mux.
            vec![Router { fw: Fw::Http, prefix: String::new() }]
        } else {
            self.routers(cx, f, operand, 0)
        };
        for router in routers {
            self.register(f, call, &name, &args, router, out);
        }
    }

    fn register(
        &self,
        f: &GoFile<'g>,
        call: Node<'_>,
        name: &str,
        args: &[Node<'_>],
        router: Router,
        out: &mut Vec<(usize, GoRoute<'g>)>,
    ) {
        // `(methods, the argument with the path, the argument with the handler)`.
        let (methods, path, handler): (Vec<String>, usize, Option<usize>) = match router.fw {
            Fw::Http if matches!(name, "HandleFunc" | "Handle") => (Vec::new(), 0, Some(1)),
            Fw::Gin | Fw::Echo if UPPER.contains(&name) => (vec![name.to_string()], 0, args.len().checked_sub(1)),
            Fw::Gin | Fw::Echo if name == "Any" => (vec!["ANY".to_string()], 0, args.len().checked_sub(1)),
            Fw::Gin if name == "Handle" => match args.first().and_then(|a| method(f, *a)) {
                Some(m) => (vec![m], 1, args.len().checked_sub(1)),
                None => return,
            },
            Fw::Echo if name == "Add" => match args.first().and_then(|a| method(f, *a)) {
                Some(m) => (vec![m], 1, Some(2)),
                None => return,
            },
            Fw::Chi | Fw::Fiber if TITLE.contains(&name) => {
                let last = if router.fw == Fw::Fiber { args.len().checked_sub(1) } else { Some(1) };
                (vec![name.to_uppercase()], 0, last)
            }
            Fw::Fiber if name == "All" => (vec!["ANY".to_string()], 0, args.len().checked_sub(1)),
            Fw::Chi if matches!(name, "Handle" | "HandleFunc") => (vec!["ANY".to_string()], 0, Some(1)),
            Fw::Chi if matches!(name, "Method" | "MethodFunc") => match args.first().and_then(|a| method(f, *a)) {
                Some(m) => (vec![m], 1, Some(2)),
                None => return,
            },
            Fw::Gorilla if matches!(name, "HandleFunc" | "Handle") => match gorilla_methods(f, call) {
                Some(methods) => (methods, 0, Some(1)),
                None => return,
            },
            _ => return,
        };
        let Some(raw) = args.get(path).and_then(|a| literal(f, *a)) else { return };
        let (methods, raw) = if router.fw == Fw::Http {
            // `[METHOD ][host]/path`, with `{$}` for "this path only".
            let (m, p) = match raw.split_once(' ') {
                Some((m, p)) if UPPER.contains(&m) => (m.to_string(), p.trim_start()),
                Some(_) => return,
                None => ("ANY".to_string(), raw),
            };
            if !p.starts_with('/') {
                return;
            }
            (vec![m], p.strip_suffix("{$}").unwrap_or(p))
        } else {
            (methods, raw)
        };
        if handler.is_some_and(|h| h <= path) {
            return;
        }
        let handler = handler.and_then(|h| args.get(h)).and_then(|h| self.handler(f, *h, 0));
        // `{name}` is a parameter in net/http, chi and gorilla; elsewhere it is text, which a route id can't keep.
        let braces = matches!(router.fw, Fw::Http | Fw::Chi | Fw::Gorilla);
        let whole = join(&router.prefix, raw);
        if !braces && whole.contains('{') {
            return;
        }
        for m in methods {
            // `*name` takes the rest of the path in gin, echo and fiber.
            let path = if braces {
                plain_params(&whole)
            } else {
                whole.split('/').map(|seg| if seg.starts_with('*') { "*" } else { seg }).collect::<Vec<_>>().join("/")
            };
            let route = GoRoute { method: m, path, file: f.facts.file.as_str(), handler };
            out.push((call.start_byte(), route));
        }
    }

    /// The function an expression given as a handler names.
    fn handler(&self, f: &GoFile<'g>, e: Node<'_>, depth: usize) -> Option<Def<'g>> {
        if depth > 4 {
            return None;
        }
        match e.kind() {
            "identifier" => {
                let name = &f.text[e.byte_range()];
                if f.local(name, e.start_byte()).is_some() {
                    return None;
                }
                one(self.funcs.get(&(f.dir.clone(), f.pkg.clone(), name.to_string())))
            }
            "selector_expression" => {
                let operand = e.child_by_field_name("operand")?;
                let name = &f.text[e.child_by_field_name("field")?.byte_range()];
                if operand.kind() == "identifier" {
                    let q = &f.text[operand.byte_range()];
                    if f.local(q, operand.start_byte()).is_none() {
                        let Import::Repo(dir) = f.imports.get(q)? else { return None };
                        let pkg = self.package_of(dir)?;
                        return one(self.funcs.get(&(dir.clone(), pkg, name.to_string())));
                    }
                }
                let ty = self.expr_type(f, operand, 0)?;
                self.method_of(&ty, name)
            }
            "call_expression" => {
                // `http.HandlerFunc(h)` is `h`; a call with no arguments builds the handler, and is where to look.
                if let Some((operand, name)) = selector_call(f, e) {
                    if name == "HandlerFunc" && package(f, operand) == Some(Fw::Http) {
                        return self.handler(f, *arguments(e).first()?, depth + 1);
                    }
                }
                // Around one function (`auth(h)`), it is a middleware and `h` handles; with more arguments, which
                // one handles is not written.
                match arguments(e).as_slice() {
                    [] => {}
                    [one] if matches!(one.kind(), "identifier" | "selector_expression") => {
                        return self.handler(f, *one, depth + 1);
                    }
                    // `auth(http.HandlerFunc(h))`; any other call makes a value the wrapper is given, not a handler.
                    [one]
                        if selector_call(f, *one).is_some_and(|(operand, name)| {
                            name == "HandlerFunc" && package(f, operand) == Some(Fw::Http)
                        }) =>
                    {
                        return self.handler(f, *one, depth + 1);
                    }
                    _ => return None,
                }
                let function = e.child_by_field_name("function")?;
                let name = match function.kind() {
                    "identifier" => function,
                    "selector_expression" => function.child_by_field_name("field")?,
                    _ => return None,
                };
                self.callee(f, name, 0).map(|(def, _)| def)
            }
            "parenthesized_expression" => self.handler(f, *children(e).first()?, depth + 1),
            _ => None,
        }
    }

    /// The routers an expression stands for, each with the prefix its routes get: more than one when the function
    /// around it is called with several. None when the prefix is not written.
    fn routers(&self, cx: &Cx<'_, 'g>, f: &GoFile<'g>, e: Node<'_>, depth: usize) -> Vec<Router> {
        self.routers_of(cx, f, e, depth).unwrap_or_default()
    }

    fn routers_of(&self, cx: &Cx<'_, 'g>, f: &GoFile<'g>, e: Node<'_>, depth: usize) -> Option<Vec<Router>> {
        if depth > 24 {
            return None;
        }
        let root = |fw| vec![Router { fw, prefix: String::new() }];
        let under = |base: Vec<Router>, lit: &str| -> Vec<Router> {
            base.into_iter().map(|b| Router { fw: b.fw, prefix: join(&b.prefix, lit) }).collect()
        };
        let all = |base: &[Router], fws: &[Fw]| !base.is_empty() && base.iter().all(|b| fws.contains(&b.fw));
        match e.kind() {
            "parenthesized_expression" => self.routers_of(cx, f, *children(e).first()?, depth + 1),
            "call_expression" => {
                let (operand, name) = selector_call(f, e)?;
                let args = arguments(e);
                if let Some(fw) = package(f, operand) {
                    let made = matches!(
                        (fw, name.as_str()),
                        (Fw::Http, "NewServeMux")
                            | (Fw::Gin, "Default" | "New")
                            | (Fw::Echo, "New")
                            | (Fw::Chi, "NewRouter" | "NewMux")
                            | (Fw::Fiber, "New")
                            | (Fw::Gorilla, "NewRouter")
                    );
                    return made.then(|| root(fw));
                }
                if name == "Subrouter" && args.is_empty() {
                    // `r.PathPrefix("/api").Subrouter()`.
                    let (base, prefix) = selector_call(f, operand)?;
                    let base = self.routers_of(cx, f, base, depth + 1)?;
                    let lit = literal(f, *arguments(operand).first()?)?;
                    return (all(&base, &[Fw::Gorilla]) && prefix == "PathPrefix").then(|| under(base, lit));
                }
                let base = self.routers_of(cx, f, operand, depth + 1)?;
                match name.as_str() {
                    "Group" if all(&base, &[Fw::Gin, Fw::Echo, Fw::Fiber]) => {
                        Some(under(base, literal(f, *args.first()?)?))
                    }
                    "With" if all(&base, &[Fw::Chi]) => Some(base),
                    // `v1.Group("/x").Use(auth)` is still that group.
                    "Use" if all(&base, &[Fw::Gin]) => Some(base),
                    _ => None,
                }
            }
            "identifier" => {
                let name = &f.text[e.byte_range()];
                let at = f.local(name, e.start_byte())?;
                if assigned_again(f, name, at) {
                    return None;
                }
                let decl = f.tree.root_node().descendant_for_byte_range(at, at)?;
                let parent = decl.parent()?;
                match parent.kind() {
                    "expression_list" | "var_spec" => {
                        let (names, values, typed) = match parent.kind() {
                            "var_spec" => (
                                fields(parent, "name"),
                                parent.child_by_field_name("value").map(children).unwrap_or_default(),
                                parent.child_by_field_name("type"),
                            ),
                            _ => {
                                let d = parent.parent()?;
                                if d.kind() != "short_var_declaration" || d.child_by_field_name("left") != Some(parent)
                                {
                                    return None;
                                }
                                (children(parent), children(d.child_by_field_name("right")?), None)
                            }
                        };
                        let i = names.iter().position(|n| n.start_byte() == at)?;
                        if values.is_empty() {
                            let fw = root_type(f, typed?)?;
                            return (!cx.strips).then(|| root(fw));
                        }
                        let value = if values.len() == names.len() {
                            values[i]
                        } else if values.len() == 1 && i == 0 {
                            // `r, err := newRouter()`.
                            values[0]
                        } else {
                            return None;
                        };
                        match self.made(f, value, depth + 1) {
                            // A router of its own: under each prefix it ends up mounted at.
                            Some(fws) => {
                                let mountable = fws.iter().any(|fw| matches!(fw, Fw::Chi | Fw::Fiber | Fw::Gorilla));
                                let mut at_prefixes = if mountable || cx.strips {
                                    self.served(cx, f, name, at, depth + 1)?
                                } else {
                                    Vec::new()
                                };
                                if at_prefixes.is_empty() {
                                    at_prefixes.push(String::new());
                                }
                                Some(
                                    at_prefixes
                                        .iter()
                                        .flat_map(|p| fws.iter().map(move |fw| Router { fw: *fw, prefix: p.clone() }))
                                        .collect(),
                                )
                            }
                            None if values.len() == names.len() => self.routers_of(cx, f, value, depth + 1),
                            None => None,
                        }
                    }
                    "parameter_declaration" => {
                        let list = parent.parent()?;
                        let function = list.parent()?;
                        if function.child_by_field_name("parameters") != Some(list) {
                            return None;
                        }
                        if function.kind() == "func_literal" {
                            // The router a group hands to its function.
                            let args = function.parent()?;
                            let call = args.parent()?;
                            if args.kind() != "argument_list" {
                                return None;
                            }
                            let (operand, method) = selector_call(f, call)?;
                            let base = self.routers_of(cx, f, operand, depth + 1)?;
                            return match (method.as_str(), arguments(call).as_slice()) {
                                ("Route", [path, last]) if *last == function && all(&base, &[Fw::Chi, Fw::Fiber]) => {
                                    Some(under(base, literal(f, *path)?))
                                }
                                ("Group", [last]) if *last == function && all(&base, &[Fw::Chi]) => Some(base),
                                _ => None,
                            };
                        }
                        // A type that is always the root, or else what every caller passes.
                        if let Some(fw) = parent.child_by_field_name("type").and_then(|t| root_type(f, t)) {
                            if !cx.strips {
                                return Some(root(fw));
                            }
                        }
                        let index = children(list)
                            .into_iter()
                            .flat_map(|d| fields(d, "name"))
                            .position(|n| n.start_byte() == at)?;
                        self.passed(cx, f, function, index, depth + 1)
                    }
                    _ => None,
                }
            }
            "selector_expression" => {
                // A field: a type that is always the root, or else what the code stores in it.
                let owner = self.expr_type(f, e.child_by_field_name("operand")?, 0)?;
                let name = &f.text[e.child_by_field_name("field")?.byte_range()];
                let (g, fields) = self.struct_fields(&owner)?;
                let (_, ty) = fields.iter().find(|(names, _)| names.iter().any(|n| n == name))?;
                if let Some(fw) = root_type(g, *ty) {
                    return (!cx.strips).then(|| root(fw));
                }
                let mut out = Vec::new();
                let mut placed: Option<Vec<String>> = None;
                for (g, value) in self.field_writes(cx, &owner, name)? {
                    match self.made(g, value, depth + 1) {
                        Some(fws) => {
                            if placed.is_none() {
                                let mut p = self.field_placements(cx, &owner, name, depth + 1)?;
                                if p.is_empty() {
                                    p.push(String::new());
                                }
                                placed = Some(p);
                            }
                            for p in placed.iter().flatten() {
                                out.extend(fws.iter().map(|fw| Router { fw: *fw, prefix: p.clone() }));
                            }
                        }
                        None => out.extend(self.routers_of(cx, g, value, depth + 1)?),
                    }
                }
                (!out.is_empty()).then_some(out)
            }
            _ => None,
        }
    }

    /// The frameworks of the router a constructor call makes: the framework's own, or a function of the repo that
    /// returns one it made. None for anything else (a group, a router that already has a place).
    fn made(&self, f: &GoFile<'g>, value: Node<'_>, depth: usize) -> Option<Vec<Fw>> {
        if depth > 24 || value.kind() != "call_expression" {
            return None;
        }
        if let Some((operand, name)) = selector_call(f, value) {
            if let Some(fw) = package(f, operand) {
                return matches!(
                    (fw, name.as_str()),
                    (Fw::Http, "NewServeMux")
                        | (Fw::Gin, "Default" | "New")
                        | (Fw::Echo, "New")
                        | (Fw::Chi, "NewRouter" | "NewMux")
                        | (Fw::Fiber, "New")
                        | (Fw::Gorilla, "NewRouter")
                )
                .then(|| vec![fw]);
            }
        }
        let function = value.child_by_field_name("function")?;
        let name = match function.kind() {
            "identifier" => function,
            "selector_expression" => function.child_by_field_name("field")?,
            _ => return None,
        };
        let ((file, sym), _) = self.callee(f, name, 0)?;
        let g = self.files.get(file)?;
        let decl = declaration(g, sym.span.start, &["function_declaration", "method_declaration"])?;
        let mut out = Vec::new();
        let mut stack = children(decl.child_by_field_name("body")?);
        let mut returns = 0;
        while let Some(n) = stack.pop() {
            if n.kind() == "func_literal" {
                continue;
            }
            stack.extend(children(n));
            if n.kind() != "return_statement" {
                continue;
            }
            returns += 1;
            let list = *children(n).first()?;
            let first = if list.kind() == "expression_list" { *children(list).first()? } else { list };
            if first.kind() != "identifier" {
                return None;
            }
            let local = &g.text[first.byte_range()];
            let at = g.local(local, first.start_byte())?;
            if assigned_again(g, local, at) {
                return None;
            }
            let d = g.tree.root_node().descendant_for_byte_range(at, at)?.parent()?;
            let (names, values) = match d.kind() {
                "var_spec" => (fields(d, "name"), d.child_by_field_name("value").map(children).unwrap_or_default()),
                "expression_list" => {
                    let s = d.parent()?;
                    if s.kind() != "short_var_declaration" || s.child_by_field_name("left") != Some(d) {
                        return None;
                    }
                    (children(d), children(s.child_by_field_name("right")?))
                }
                _ => return None,
            };
            let i = names.iter().position(|n| n.start_byte() == at)?;
            let v = if values.len() == names.len() { values[i] } else { return None };
            out.extend(self.made(g, v, depth + 1)?);
        }
        (returns > 0).then_some(out)
    }

    /// The values the code stores in the field `name` of `owner`, with the file of each. None when a field of
    /// that name is written on a value whose type is not known.
    fn field_writes<'a>(&self, cx: &Cx<'a, 'g>, owner: &Ty, name: &str) -> Option<Vec<(&'a GoFile<'g>, Node<'a>)>> {
        let mut out = Vec::new();
        for (g, at) in cx.names.get(name).map_or(&[][..], Vec::as_slice) {
            let g: &'a GoFile<'g> = g;
            if is_test(g) {
                continue;
            }
            let n = g.tree.root_node().descendant_for_byte_range(*at, *at)?;
            let parent = n.parent()?;
            match (n.kind(), parent.kind()) {
                // `T{name: value}`.
                (_, "literal_element") => {
                    let Some(keyed) = parent.parent().filter(|k| k.kind() == "keyed_element") else { continue };
                    if keyed.child_by_field_name("key") != Some(parent) {
                        continue;
                    }
                    let lit = keyed.parent()?.parent()?;
                    let Some(t) = lit.child_by_field_name("type") else { continue };
                    if self.type_at(g, t).as_ref() != Some(owner) {
                        continue;
                    }
                    out.push((g, *children(keyed.child_by_field_name("value")?).first()?));
                }
                // `x.name = value`.
                ("field_identifier", "selector_expression") => {
                    let list = parent.parent()?;
                    let Some(stmt) = list.parent().filter(|s| s.kind() == "assignment_statement") else { continue };
                    if list.kind() != "expression_list" || stmt.child_by_field_name("left") != Some(list) {
                        continue;
                    }
                    if &self.expr_type(g, parent.child_by_field_name("operand")?, 0)? != owner {
                        continue;
                    }
                    let (left, right) = (children(list), children(stmt.child_by_field_name("right")?));
                    if left.len() != right.len() {
                        return None;
                    }
                    out.push((g, right[left.iter().position(|l| l.id() == parent.id())?]));
                }
                _ => {}
            }
        }
        Some(out)
    }

    /// Where the router kept in the field `name` of `owner` is served, from every place the field is read.
    fn field_placements(&self, cx: &Cx<'_, 'g>, owner: &Ty, name: &str, depth: usize) -> Option<Vec<String>> {
        if depth > 24 {
            return None;
        }
        let (mut out, mut unknown) = (Vec::new(), false);
        for (g, at) in cx.names.get(name).map_or(&[][..], Vec::as_slice) {
            if is_test(g) {
                continue;
            }
            let n = g.tree.root_node().descendant_for_byte_range(*at, *at)?;
            let parent = n.parent()?;
            if n.kind() != "field_identifier" || parent.kind() != "selector_expression" {
                continue;
            }
            let operand = parent.child_by_field_name("operand")?;
            // `pkg.Name` is not a field.
            let q = &g.text[operand.byte_range()];
            if operand.kind() == "identifier" && g.local(q, operand.start_byte()).is_none() && g.imports.contains_key(q)
            {
                continue;
            }
            match self.expr_type(g, operand, 0) {
                Some(ty) if &ty == owner => {}
                Some(_) => continue,
                None => {
                    unknown = true;
                    continue;
                }
            }
            let written = parent.parent().is_some_and(|list| {
                list.kind() == "expression_list"
                    && list.parent().is_some_and(|s| {
                        s.kind() == "assignment_statement" && s.child_by_field_name("left") == Some(list)
                    })
            });
            if !written {
                match self.placement(cx, g, parent, depth + 1) {
                    Some(p) => out.extend(p),
                    None => unknown = true,
                }
            }
        }
        (!out.is_empty() || !unknown).then_some(out)
    }

    /// Every expression that names `function` outside tests, where the code says so.
    fn refs<'a>(&self, cx: &Cx<'a, 'g>, f: &GoFile<'g>, function: Node<'_>) -> Option<Vec<(&'a GoFile<'g>, Node<'a>)>> {
        let ((file, sym), is_method) = self.def_of(f, function)?;
        let name = &f.text[function.child_by_field_name("name")?.byte_range()];
        let is = |def: Option<Def<'g>>| def.is_some_and(|(df, ds)| df == file && std::ptr::eq(ds, sym));
        let mut out = Vec::new();
        for (g, at) in cx.names.get(name).map_or(&[][..], Vec::as_slice) {
            let g: &'a GoFile<'g> = g;
            if is_test(g) {
                continue;
            }
            let n = g.tree.root_node().descendant_for_byte_range(*at, *at)?;
            let parent = n.parent()?;
            if matches!(parent.kind(), "function_declaration" | "method_declaration" | "method_elem") {
                continue;
            }
            match n.kind() {
                "identifier" => {
                    if g.local(name, *at).is_some() {
                        continue;
                    }
                    match self.funcs.get(&(g.dir.clone(), g.pkg.clone(), name.to_string())).map(Vec::as_slice) {
                        Some([def]) if is(Some(*def)) => out.push((g, n)),
                        Some([_]) | None => {}
                        // Two definitions (build tags): which one runs is not written.
                        Some(_) => return None,
                    }
                }
                "field_identifier" if parent.kind() == "selector_expression" => {
                    let operand = parent.child_by_field_name("operand")?;
                    let q = &g.text[operand.byte_range()];
                    if operand.kind() == "identifier" && g.local(q, operand.start_byte()).is_none() {
                        let Some(Import::Repo(dir)) = g.imports.get(q) else { continue };
                        let Some(pkg) = self.package_of(dir) else { continue };
                        if is(one(self.funcs.get(&(dir.clone(), pkg, name.to_string())))) {
                            out.push((g, parent));
                        }
                    } else if is_method {
                        // A method of this name on a value whose type is not written may be this one.
                        let Some(ty) = self.expr_type(g, operand, 0) else { continue };
                        if is(self.method_of(&ty, name)) {
                            out.push((g, parent));
                        }
                    }
                }
                _ => {}
            }
        }
        Some(out)
    }

    /// The function a declaration node is, as the index knows it.
    fn def_of(&self, f: &GoFile<'g>, function: Node<'_>) -> Option<(Def<'g>, bool)> {
        let name = &f.text[function.child_by_field_name("name")?.byte_range()];
        let same = |def: Def<'g>| {
            def.0 == f.facts.file.as_str()
                && declaration(f, def.1.span.start, &["function_declaration", "method_declaration"])
                    .is_some_and(|d| d.id() == function.id())
        };
        match function.kind() {
            "function_declaration" => {
                let def = one(self.funcs.get(&(f.dir.clone(), f.pkg.clone(), name.to_string())))?;
                same(def).then_some((def, false))
            }
            "method_declaration" => {
                let receiver = *children(function.child_by_field_name("receiver")?).first()?;
                let ty = self.type_at(f, receiver.child_by_field_name("type")?)?;
                let def = one(self.methods.get(&(ty, name.to_string())))?;
                same(def).then_some((def, true))
            }
            _ => None,
        }
    }

    /// The routers the callers of `function` pass as its parameter `index`, where they are written.
    fn passed(
        &self,
        cx: &Cx<'_, 'g>,
        f: &GoFile<'g>,
        function: Node<'_>,
        index: usize,
        depth: usize,
    ) -> Option<Vec<Router>> {
        if depth > 24 {
            return None;
        }
        // Each caller whose router is written registers these routes there, whatever the others pass.
        let mut out = Vec::new();
        for (g, e) in self.refs(cx, f, function)? {
            let from = || -> Option<Vec<Router>> {
                let user = e.parent()?;
                if user.kind() == "call_expression" && user.child_by_field_name("function") == Some(e) {
                    return self.routers_of(cx, g, *arguments(user).get(index)?, depth + 1);
                }
                // `r.Route("/orders", orders)`: the function is called with the group's router.
                let call = user.parent()?;
                let (operand, method) = selector_call(g, call)?;
                if user.kind() != "argument_list" || index != 0 {
                    return None;
                }
                let base = self.routers_of(cx, g, operand, depth + 1)?;
                let chi = base.iter().all(|b| b.fw == Fw::Chi);
                let grouped = base.iter().all(|b| matches!(b.fw, Fw::Chi | Fw::Fiber));
                match (method.as_str(), arguments(call).as_slice()) {
                    ("Route", [path, last]) if *last == e && grouped => {
                        let lit = literal(g, *path)?;
                        Some(base.into_iter().map(|b| Router { fw: b.fw, prefix: join(&b.prefix, lit) }).collect())
                    }
                    ("Group", [last]) if *last == e && chi => Some(base),
                    _ => None,
                }
            };
            out.extend(from().unwrap_or_default());
        }
        (!out.is_empty()).then_some(out)
    }

    /// Where the local router `name` ends up served, from every use of it: the prefixes it is mounted under (`""`
    /// for the root), none when routes are only added to it. None when it goes somewhere this can't follow.
    fn served(&self, cx: &Cx<'_, 'g>, f: &GoFile<'g>, name: &str, decl: usize, depth: usize) -> Option<Vec<String>> {
        if depth > 24 {
            return None;
        }
        // A place that is written holds whatever else happens to the router; with none written, a use this can't
        // follow may be the one that mounts it.
        let (mut out, mut unknown) = (Vec::new(), false);
        for n in uses(f, name, decl) {
            match self.placement(cx, f, n, depth + 1) {
                Some(p) => out.extend(p),
                None => unknown = true,
            }
        }
        (!out.is_empty() || !unknown).then_some(out)
    }

    /// Where the router written at `e` goes.
    fn placement(&self, cx: &Cx<'_, 'g>, f: &GoFile<'g>, e: Node<'_>, depth: usize) -> Option<Vec<String>> {
        if depth > 24 {
            return None;
        }
        let p = e.parent()?;
        match p.kind() {
            "parenthesized_expression" => self.placement(cx, f, p, depth + 1),
            // `r.Get(…)`.
            "selector_expression" => (p.child_by_field_name("operand") == Some(e)).then(Vec::new),
            "argument_list" => {
                let call = p.parent()?;
                let args = arguments(call);
                if let Some((operand, name)) = selector_call(f, call) {
                    // `http.ListenAndServe(addr, r)`.
                    if package(f, operand) == Some(Fw::Http) {
                        return (name != "StripPrefix").then(|| vec![String::new()]);
                    }
                    // `root.Mount("/api", r)`.
                    if let ("Mount", [path, last]) = (name.as_str(), args.as_slice()) {
                        if *last == e {
                            let lit = literal(f, *path)?;
                            let base = self.routers_of(cx, f, operand, depth + 1)?;
                            return Some(base.into_iter().map(|b| join(&b.prefix, lit)).collect());
                        }
                    }
                }
                // `register(r)`: where the function's parameter goes.
                let function = call.child_by_field_name("function")?;
                let name = match function.kind() {
                    "identifier" => function,
                    "selector_expression" => function.child_by_field_name("field")?,
                    _ => return None,
                };
                let ((file, sym), _) = self.callee(f, name, 0)?;
                let g = self.files.get(file)?;
                let decl = declaration(g, sym.span.start, &["function_declaration", "method_declaration"])?;
                let index = args.iter().position(|a| a.id() == e.id())?;
                let params: Vec<Node<'_>> = children(decl.child_by_field_name("parameters")?)
                    .into_iter()
                    .flat_map(|d| fields(d, "name"))
                    .collect();
                let param = params.get(index)?;
                if param.parent()?.kind() != "parameter_declaration" {
                    return None;
                }
                let pname = &g.text[param.byte_range()];
                if pname == "_" {
                    return Some(Vec::new());
                }
                self.served(cx, g, pname, param.start_byte(), depth + 1)
            }
            "literal_element" => {
                let keyed = p.parent().filter(|k| k.kind() == "keyed_element")?;
                if keyed.child_by_field_name("value") != Some(p) {
                    return None;
                }
                let lit = keyed.parent()?.parent().filter(|l| l.kind() == "composite_literal")?;
                let t = lit.child_by_field_name("type")?;
                if t.kind() == "qualified_type" {
                    // `http.Server{Handler: r}`.
                    let server = package(f, t.child_by_field_name("package")?) == Some(Fw::Http)
                        && &f.text[t.child_by_field_name("name")?.byte_range()] == "Server";
                    return server.then(|| vec![String::new()]);
                }
                // `&Server{router: r}`: where that field is read.
                let owner = self.type_at(f, t)?;
                let key = f.text[keyed.child_by_field_name("key")?.byte_range()].trim();
                self.field_placements(cx, &owner, key, depth + 1)
            }
            "expression_list" => {
                let stmt = p.parent()?;
                let i = children(p).iter().position(|x| x.id() == e.id())?;
                match stmt.kind() {
                    "return_statement" => {
                        if i != 0 {
                            return None;
                        }
                        // Returned: where each caller puts it.
                        let mut n = stmt.parent();
                        let function = loop {
                            let x = n?;
                            match x.kind() {
                                "function_declaration" | "method_declaration" => break x,
                                "func_literal" => return None,
                                _ => n = x.parent(),
                            }
                        };
                        let refs = self.refs(cx, f, function)?;
                        if refs.is_empty() {
                            return None;
                        }
                        let (mut out, mut unknown) = (Vec::new(), false);
                        for (g, r) in refs {
                            let call = r.parent().filter(|c| {
                                c.kind() == "call_expression" && c.child_by_field_name("function") == Some(r)
                            });
                            match call.and_then(|c| self.placement(cx, g, c, depth + 1)) {
                                Some(p) => out.extend(p),
                                None => unknown = true,
                            }
                        }
                        (!out.is_empty() || !unknown).then_some(out)
                    }
                    "short_var_declaration" | "assignment_statement" | "var_spec" => {
                        let (left, declares) = match stmt.kind() {
                            "var_spec" => (fields(stmt, "name"), true),
                            kind => {
                                if stmt.child_by_field_name("right") != Some(p) {
                                    return None;
                                }
                                (children(stmt.child_by_field_name("left")?), kind == "short_var_declaration")
                            }
                        };
                        let right = children(p).len();
                        let target = if left.len() == right {
                            left[i]
                        } else if right == 1 {
                            *left.first()?
                        } else {
                            return None;
                        };
                        match target.kind() {
                            "identifier" => {
                                let name = &f.text[target.byte_range()];
                                if name == "_" {
                                    return Some(Vec::new());
                                }
                                let at = if declares {
                                    target.start_byte()
                                } else {
                                    return None;
                                };
                                if assigned_again(f, name, at) {
                                    return None;
                                }
                                self.served(cx, f, name, at, depth + 1)
                            }
                            "selector_expression" if !declares => {
                                let owner = self.expr_type(f, target.child_by_field_name("operand")?, 0)?;
                                let field = &f.text[target.child_by_field_name("field")?.byte_range()];
                                self.field_placements(cx, &owner, field, depth + 1)
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

/// The methods of a gorilla registration: those a `.Methods(…)` after it lists, or any.
fn gorilla_methods(f: &GoFile<'_>, call: Node<'_>) -> Option<Vec<String>> {
    let mut n = call;
    // Walk up the chain `r.HandleFunc(…).Name(…).Methods(…)`.
    while let Some(sel) = n.parent().filter(|p| p.kind() == "selector_expression") {
        let outer = sel.parent().filter(|c| c.kind() == "call_expression")?;
        let name = &f.text[sel.child_by_field_name("field")?.byte_range()];
        match name {
            "Methods" => {
                let args = arguments(outer);
                let methods: Option<Vec<String>> = args.iter().map(|a| method(f, *a)).collect();
                return methods.filter(|m| !m.is_empty());
            }
            "Name" => n = outer,
            // A host, a header, a query, a scheme: more than a path decides.
            _ => return None,
        }
    }
    Some(vec!["ANY".to_string()])
}

/// Every use of the local `name` declared at `decl`.
fn uses<'t>(f: &'t GoFile<'_>, name: &str, decl: usize) -> Vec<Node<'t>> {
    let mut out = Vec::new();
    // A local is used inside the function that declares it.
    let mut top = f.tree.root_node();
    let mut n = top.descendant_for_byte_range(decl, decl);
    while let Some(x) = n {
        if matches!(x.kind(), "function_declaration" | "method_declaration") {
            top = x;
            break;
        }
        n = x.parent();
    }
    let mut stack = vec![top];
    while let Some(n) = stack.pop() {
        stack.extend(children(n));
        if n.kind() == "identifier"
            && n.start_byte() != decl
            && &f.text[n.byte_range()] == name
            && f.local(name, n.start_byte()) == Some(decl)
        {
            out.push(n);
        }
    }
    out
}

/// Whether the local is given another value after its declaration (or its address is taken).
fn assigned_again(f: &GoFile<'_>, name: &str, decl: usize) -> bool {
    uses(f, name, decl).into_iter().any(|n| {
        let Some(p) = n.parent() else { return false };
        match p.kind() {
            "expression_list" => p.parent().is_some_and(|a| {
                matches!(a.kind(), "assignment_statement" | "range_clause" | "receive_statement")
                    && a.child_by_field_name("left") == Some(p)
            }),
            "unary_expression" => true,
            "inc_statement" | "dec_statement" => true,
            _ => false,
        }
    })
}
