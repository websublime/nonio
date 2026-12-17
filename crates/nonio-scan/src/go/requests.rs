//! Requests a Go file sends with `net/http` (D38), read like the routes in [`super::routes`].
//!
//! A call is a request only when it is `net/http`'s by what the code writes: a function of the package
//! (`http.Get`, `http.Head`, `http.Post`, `http.PostForm`, `http.NewRequest`, `http.NewRequestWithContext`), or one
//! of `Get`, `Head`, `Post`, `PostForm` on a client: `http.DefaultClient`, an `http.Client` literal, or a local,
//! parameter, package variable or struct field whose written type or value is one. Never by the name of the
//! variable (D16). In a `_test.go` file `http.NewRequest` is no request: a test hands what it builds to the handler
//! itself.
//!
//! The URL must be absolute with a literal host: a string literal, literals joined with `+`, a
//! `fmt.Sprintf("…%s…", …)` with a literal format, or a name with one literal value (a constant, or a local
//! assigned nowhere else). What is not literal in the path is `{}`. A URL whose host name is not literal text is no
//! request: the host is what tells which application it reaches. A port that is not literal is left out.

use nonio_facts::{RequestFact, UNKNOWN_METHOD};

use super::routes::{arguments, is_test, literal, method, package, selector_call, Fw};
use super::*;

const VENDOR: &str = "vendor:net/http";

/// A written type that is `http.Client` or a pointer to one.
fn client_type(f: &GoFile<'_>, t: Node<'_>) -> bool {
    let t = match t.kind() {
        "pointer_type" => match children(t).first() {
            Some(inner) => *inner,
            None => return false,
        },
        _ => t,
    };
    t.kind() == "qualified_type"
        && t.child_by_field_name("package").is_some_and(|p| package(f, p) == Some(Fw::Http))
        && t.child_by_field_name("name").is_some_and(|n| &f.text[n.byte_range()] == "Client")
}

/// Every `kind` spec (`const_spec`, `var_spec`) a declaration at the top of a file holds.
fn specs<'t>(root: Node<'t>, declaration: &str, kind: &str) -> Vec<Node<'t>> {
    let mut out = Vec::new();
    for d in children(root).into_iter().filter(|d| d.kind() == declaration) {
        let mut stack = vec![d];
        while let Some(n) = stack.pop() {
            if n.kind() == kind {
                out.push(n);
            } else {
                stack.extend(children(n));
            }
        }
    }
    out
}

/// The value a spec gives the name at `at`, and the type it writes.
fn spec_of<'t>(spec: Node<'t>, at: usize) -> Option<(Option<Node<'t>>, Option<Node<'t>>)> {
    let names = fields(spec, "name");
    let i = names.iter().position(|n| n.start_byte() == at)?;
    let values = spec.child_by_field_name("value").map(children).unwrap_or_default();
    let values: Vec<Node<'t>> = values.into_iter().filter(|v| v.is_named()).collect();
    let value = (values.len() == names.len()).then(|| values[i]);
    Some((value, spec.child_by_field_name("type")))
}

/// `%s`, `%d`, `%v`… of a format as `{}`, with their count. `%%` is a `%`.
fn verbs(format: &str) -> (String, usize) {
    let (mut out, mut holes) = (String::new(), 0);
    let mut chars = format.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        if chars.peek() == Some(&'%') {
            chars.next();
            out.push('%');
            continue;
        }
        for v in chars.by_ref() {
            if v.is_ascii_alphabetic() {
                break;
            }
        }
        out.push_str("{}");
        holes += 1;
    }
    (out, holes)
}

impl<'g> Go<'g> {
    /// The requests one file sends: `(byte of the call, request)`, with `from` left empty.
    pub(crate) fn requests(&self, file: &str) -> Vec<(usize, RequestFact)> {
        let Some(f) = self.files.get(file) else { return Vec::new() };
        if !f.all_imports.iter().any(|i| matches!(i, Import::Vendor(p) if p == "net/http")) {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut stack = vec![f.tree.root_node()];
        while let Some(n) = stack.pop() {
            stack.extend(children(n));
            let Some((operand, name)) = selector_call(f, n) else { continue };
            let args = arguments(n);
            let args: Vec<Node<'_>> = args.into_iter().filter(|a| a.is_named() && a.kind() != "comment").collect();
            let of_package = package(f, operand) == Some(Fw::Http);
            let (verb, url) = match (name.as_str(), args.as_slice()) {
                ("Get", [url]) => ("GET".to_string(), *url),
                ("Head", [url]) => ("HEAD".to_string(), *url),
                ("Post", [url, _, _]) | ("PostForm", [url, _]) => ("POST".to_string(), *url),
                // A test hands the request it builds to the handler itself: nothing is sent.
                ("NewRequest", [m, url, _]) | ("NewRequestWithContext", [_, m, url, _])
                    if of_package && !is_test(f) =>
                {
                    (method(f, *m).unwrap_or_else(|| UNKNOWN_METHOD.to_string()), *url)
                }
                _ => continue,
            };
            if !of_package && !self.is_client(f, operand, 0) {
                continue;
            }
            let Some((raw, holes)) = self.text_of(f, url, 0) else { continue };
            let Some((host, path)) = crate::routes::request_target(&raw) else { continue };
            out.push((
                n.start_byte(),
                RequestFact {
                    from: String::new(),
                    method: verb,
                    url: path,
                    host: Some(host),
                    exact: holes == 0,
                    via: VENDOR.into(),
                },
            ));
        }
        out.sort_by_key(|(at, _)| *at);
        out
    }

    /// Whether an expression is an `http.Client` by what the code writes.
    fn is_client(&self, f: &GoFile<'g>, e: Node<'_>, depth: usize) -> bool {
        if depth > 8 {
            return false;
        }
        match e.kind() {
            "selector_expression" => {
                let (Some(operand), Some(field)) = (e.child_by_field_name("operand"), e.child_by_field_name("field"))
                else {
                    return false;
                };
                let name = &f.text[field.byte_range()];
                if package(f, operand) == Some(Fw::Http) {
                    return name == "DefaultClient";
                }
                let Some(owner) = self.expr_type(f, operand, 0) else { return false };
                let Some((g, fields)) = self.struct_fields(&owner) else { return false };
                fields.iter().any(|(names, ty)| names.iter().any(|n| n == name) && client_type(g, *ty))
            }
            "identifier" => {
                let name = &f.text[e.byte_range()];
                match f.local(name, e.start_byte()) {
                    Some(at) => self.declared_client(f, at, depth),
                    None => self.package_variable(f, name).is_some_and(|(g, value, ty)| match (ty, value) {
                        (Some(ty), _) => client_type(g, ty),
                        (None, Some(value)) => self.is_client(g, value, depth + 1),
                        _ => false,
                    }),
                }
            }
            "unary_expression" => {
                let amp = e.child_by_field_name("operator").is_some_and(|op| &f.text[op.byte_range()] == "&");
                amp && e.child_by_field_name("operand").is_some_and(|x| self.is_client(f, x, depth + 1))
            }
            "parenthesized_expression" => {
                children(e).into_iter().find(|c| c.is_named()).is_some_and(|x| self.is_client(f, x, depth + 1))
            }
            "composite_literal" => e.child_by_field_name("type").is_some_and(|t| client_type(f, t)),
            _ => false,
        }
    }

    /// Whether the local declared at `at` is an `http.Client`: by its written type, or by the value it starts with
    /// (a Go variable keeps its type).
    fn declared_client(&self, f: &GoFile<'g>, at: usize, depth: usize) -> bool {
        let Some(id) = f.tree.root_node().descendant_for_byte_range(at, at) else { return false };
        let Some(parent) = id.parent() else { return false };
        match parent.kind() {
            "parameter_declaration" => parent.child_by_field_name("type").is_some_and(|t| client_type(f, t)),
            "var_spec" => match spec_of(parent, at) {
                Some((_, Some(ty))) => client_type(f, ty),
                Some((Some(value), None)) => self.is_client(f, value, depth + 1),
                _ => false,
            },
            "expression_list" => self.short_value(f, id).is_some_and(|v| self.is_client(f, v, depth + 1)),
            _ => false,
        }
    }

    /// The value `name := value` gives the name at `id`, when each name has a value of its own.
    fn short_value<'t>(&self, _f: &GoFile<'g>, id: Node<'t>) -> Option<Node<'t>> {
        let left = id.parent()?;
        let decl = left.parent()?;
        if decl.kind() != "short_var_declaration" || decl.child_by_field_name("left") != Some(left) {
            return None;
        }
        let names: Vec<Node<'t>> = children(left).into_iter().filter(|n| n.is_named()).collect();
        let values: Vec<Node<'t>> =
            children(decl.child_by_field_name("right")?).into_iter().filter(|n| n.is_named()).collect();
        let i = names.iter().position(|n| *n == id)?;
        (names.len() == values.len()).then(|| values[i])
    }

    /// A variable of the package: the file that declares it, its value and its written type.
    fn package_variable<'a>(
        &'a self,
        f: &GoFile<'g>,
        name: &str,
    ) -> Option<(&'a GoFile<'g>, Option<Node<'a>>, Option<Node<'a>>)> {
        self.package_spec(f, name, "var_declaration", "var_spec")
    }

    fn package_spec<'a>(
        &'a self,
        f: &GoFile<'g>,
        name: &str,
        declaration: &str,
        kind: &str,
    ) -> Option<(&'a GoFile<'g>, Option<Node<'a>>, Option<Node<'a>>)> {
        if f.imports.contains_key(name) {
            return None;
        }
        let mut found = Vec::new();
        for file in self.dir_files.get(&f.dir)? {
            let g = self.files.get(file)?;
            if g.pkg != f.pkg {
                continue;
            }
            for spec in specs(g.tree.root_node(), declaration, kind) {
                for n in fields(spec, "name") {
                    if &g.text[n.byte_range()] == name {
                        let (value, ty) = spec_of(spec, n.start_byte())?;
                        found.push((g, value, ty));
                    }
                }
            }
        }
        (found.len() == 1).then(|| found.remove(0))
    }

    /// The text a URL expression always has, with `{}` for what isn't literal, and how many `{}` it has. `None`
    /// when a literal can't be read as written (an escape).
    fn text_of(&self, f: &GoFile<'g>, e: Node<'_>, depth: usize) -> Option<(String, usize)> {
        let hole = || Some(("{}".to_string(), 1));
        if depth > 8 {
            return hole();
        }
        match e.kind() {
            "interpreted_string_literal" | "raw_string_literal" => Some((literal(f, e)?.to_string(), 0)),
            "binary_expression" => {
                if e.child_by_field_name("operator").map(|op| &f.text[op.byte_range()]) != Some("+") {
                    return hole();
                }
                let (l, lh) = self.text_of(f, e.child_by_field_name("left")?, depth + 1)?;
                let (r, rh) = self.text_of(f, e.child_by_field_name("right")?, depth + 1)?;
                Some((l + &r, lh + rh))
            }
            "parenthesized_expression" => self.text_of(f, children(e).into_iter().find(|c| c.is_named())?, depth + 1),
            "call_expression" => {
                let Some((operand, name)) = selector_call(f, e) else { return hole() };
                let pkg = &f.text[operand.byte_range()];
                let is_fmt = operand.kind() == "identifier"
                    && f.local(pkg, operand.start_byte()).is_none()
                    && matches!(f.imports.get(pkg), Some(Import::Vendor(p)) if p == "fmt");
                if !is_fmt || name != "Sprintf" {
                    return hole();
                }
                let args = arguments(e);
                let format = args.iter().find(|a| a.is_named())?;
                match self.text_of(f, *format, depth + 1)? {
                    (text, 0) => Some(verbs(&text)),
                    _ => hole(),
                }
            }
            "identifier" => {
                let name = &f.text[e.byte_range()];
                let value = match f.local(name, e.start_byte()) {
                    Some(at) => self.local_value(f, at, name),
                    None => self
                        .package_spec(f, name, "const_declaration", "const_spec")
                        .and_then(|(g, value, _)| Some((g, value?))),
                };
                match value {
                    // The value is read in the file that writes it.
                    Some((g, value)) => self.text_of(g, value, depth + 1),
                    None => hole(),
                }
            }
            _ => hole(),
        }
    }

    /// The one value a local has: a constant's, or that of a variable nothing assigns to after its declaration.
    fn local_value<'a>(&'a self, f: &GoFile<'g>, at: usize, name: &str) -> Option<(&'a GoFile<'g>, Node<'a>)> {
        let g = self.files.get(f.facts.file.as_str())?;
        let id = g.tree.root_node().descendant_for_byte_range(at, at)?;
        let parent = id.parent()?;
        let value = match parent.kind() {
            "const_spec" => return Some((g, spec_of(parent, at)?.0?)),
            "var_spec" => spec_of(parent, at)?.0?,
            "expression_list" => self.short_value(g, id)?,
            _ => return None,
        };
        // The function around: nothing in it may assign to the name or take its address.
        let mut function = parent;
        while let Some(p) = function.parent() {
            function = p;
            if matches!(p.kind(), "function_declaration" | "method_declaration") {
                break;
            }
        }
        let mut stack = vec![function];
        while let Some(n) = stack.pop() {
            stack.extend(children(n));
            let target = match n.kind() {
                "assignment_statement" => n.child_by_field_name("left"),
                "inc_statement" | "dec_statement" => Some(n),
                "unary_expression"
                    if n.child_by_field_name("operator").is_some_and(|op| &g.text[op.byte_range()] == "&") =>
                {
                    n.child_by_field_name("operand")
                }
                "range_clause" => n.child_by_field_name("left"),
                _ => None,
            };
            let Some(target) = target else { continue };
            let mut inner = vec![target];
            while let Some(x) = inner.pop() {
                if x.kind() == "identifier" && &g.text[x.byte_range()] == name {
                    if g.local(name, x.start_byte()) == Some(at) {
                        return None;
                    }
                } else if matches!(
                    x.kind(),
                    "expression_list" | "parenthesized_expression" | "inc_statement" | "dec_statement"
                ) {
                    inner.extend(children(x));
                }
            }
        }
        Some((g, value))
    }
}

#[cfg(test)]
mod tests {
    use super::verbs;

    #[test]
    fn format_verbs_are_holes() {
        assert_eq!(verbs("http://orders:8080/orders/%s/items/%d"), ("http://orders:8080/orders/{}/items/{}".into(), 2));
        assert_eq!(verbs("/a%%b/%-5.2f"), ("/a%b/{}".into(), 1));
    }
}
