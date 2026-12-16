//! Calls, imports and entries of Go files (D38), resolved here from what the code writes.
//!
//! `code2graph` gives the symbols and the scopes of a Go file, but it drops what Go needs to resolve a call: an
//! import keeps no path (`pay "example.com/shop/pkg/billing"` is just `pay`), a written type keeps no package
//! (`*audit.Log` is `Log`), and a call of a method with a short name (`c.Do()`) is not listed at all. Its call edges
//! match a package by the last name of a directory. So none of its Go edges or call sites is used; every call of
//! the syntax tree is resolved here, the way the compiler would:
//!
//! - **`f()`** is the function `f` of the same package (same directory, same `package` clause, so an external
//!   `_test` package is another one), unless a local or a parameter has that name.
//! - **`pkg.F()`** is the function `F` of the package the file imports under that name. The import path is turned
//!   into a directory through the `module` line of the repo's `go.mod` files; a path no module of the repo has is
//!   a vendor package. A local or parameter named like the package is a variable.
//! - **`x.M()`** is the method `M` of the type written for `x`: a parameter or receiver (`s *Service`), a `var`
//!   with a type, or a local bound to a composite literal (`&T{}`), to `new(T)`, to a conversion or assertion, or
//!   to a call whose result type is written. A field (`s.repo.Save()`) has the type written in the struct. A method
//!   the type doesn't declare is looked for in the types it embeds, nearest first, and only when one has it.
//!
//! A name with two definitions (the same function in `_linux.go` and `_windows.go`), a method of an interface, a
//! type parameter, a package-level variable and anything else not listed give no call; the checker then falls back
//! to the text the claim cites.

use std::collections::{HashMap, HashSet};

use code2graph::{Binding, BindingKind, Symbol, SymbolKind as GraphKind};
use nonio_facts::{CallConfidence, ImportFact};
use regex::Regex;
use std::sync::LazyLock;
use tree_sitter::{Node, Parser, Tree};

pub(crate) fn is_go_file(path: &str) -> bool {
    path.ends_with(".go")
}

/// A `go.mod`, which says what import path its directory has.
pub(crate) fn is_go_mod(path: &str) -> bool {
    path == "go.mod" || path.ends_with("/go.mod")
}

static MODULE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?m)^\s*module\s+"?([^\s"]+)"?"#).unwrap());

/// A named type: the directory and `package` name that declare it, and its name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Ty {
    dir: String,
    pkg: String,
    name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Import {
    /// A package of the repo, by its directory.
    Repo(String),
    Vendor(String),
}

struct GoFile<'g> {
    facts: &'g code2graph::FileFacts,
    text: &'g str,
    tree: Tree,
    dir: String,
    pkg: String,
    /// The name each import is used under.
    imports: HashMap<String, Import>,
    /// Every import, in the order written (also `_` and `.` ones).
    all_imports: Vec<Import>,
}

/// An import as written: the name it is given, if any, and the path.
type Spec = (Option<String>, String);

/// The fields of a struct: `(names, type)`, with no name for an embedded type.
type Fields<'t> = Vec<(Vec<String>, Node<'t>)>;

/// A definition: the file and the symbol.
type Def<'g> = (&'g str, &'g Symbol);

pub(crate) struct Go<'g> {
    files: HashMap<&'g str, GoFile<'g>>,
    funcs: HashMap<(String, String, String), Vec<Def<'g>>>,
    types: HashMap<Ty, Vec<Def<'g>>>,
    methods: HashMap<(Ty, String), Vec<Def<'g>>>,
    /// The non-test files of each directory.
    dir_files: HashMap<String, Vec<&'g str>>,
}

fn dir_of(path: &str) -> &str {
    path.rfind('/').map_or("", |i| &path[..i])
}

fn children<'t>(n: Node<'t>) -> Vec<Node<'t>> {
    let mut c = n.walk();
    n.named_children(&mut c).collect()
}

fn fields<'t>(n: Node<'t>, name: &str) -> Vec<Node<'t>> {
    let mut c = n.walk();
    n.children_by_field_name(name, &mut c).collect()
}

fn parse(text: &str) -> Option<Tree> {
    let mut parser = Parser::new();
    parser.set_language(&tree_sitter_go::LANGUAGE.into()).ok()?;
    parser.parse(text, None)
}

/// The names of a symbol after its namespaces: `[f]`, `[T]` or `[T, m]`.
fn local_names(s: &Symbol) -> Vec<String> {
    let ns = s.id.namespaces_iter().count();
    s.id.descriptor_names_iter().skip(ns).map(str::to_string).collect()
}

fn is_type(kind: GraphKind) -> bool {
    matches!(kind, GraphKind::Struct | GraphKind::Interface | GraphKind::TypeAlias | GraphKind::Class | GraphKind::Enum)
}

impl<'g> Go<'g> {
    /// `parsed` are the files code2graph read, `texts` every file given (the `go.mod` files among them).
    pub(crate) fn new(parsed: &'g [code2graph::FileFacts], texts: &'g [(String, std::rc::Rc<str>)]) -> Self {
        let text_of: HashMap<&str, &str> = texts.iter().map(|(p, t)| (p.as_str(), &**t)).collect();
        let mut modules: Vec<(&str, String)> = texts
            .iter()
            .filter(|(p, _)| is_go_mod(p))
            .filter_map(|(p, t)| Some((dir_of(p), MODULE.captures(t)?[1].to_string())))
            .collect();
        modules.sort_by_key(|(_, m)| std::cmp::Reverse(m.len()));

        // Each file's tree, package and imports as written.
        let mut raw: Vec<(GoFile<'g>, Vec<Spec>)> = Vec::new();
        for f in parsed.iter().filter(|f| is_go_file(&f.file)) {
            let Some(text) = text_of.get(f.file.as_str()).copied() else { continue };
            let Some(tree) = parse(text) else { continue };
            let root = tree.root_node();
            let mut pkg = String::new();
            let mut specs = Vec::new();
            for n in children(root) {
                match n.kind() {
                    "package_clause" => {
                        if let Some(id) = children(n).first() {
                            pkg = text[id.byte_range()].to_string();
                        }
                    }
                    "import_declaration" => import_specs(n, text, &mut specs),
                    _ => {}
                }
            }
            if pkg.is_empty() {
                continue;
            }
            let file = GoFile {
                facts: f,
                text,
                tree,
                dir: dir_of(&f.file).to_string(),
                pkg,
                imports: HashMap::new(),
                all_imports: Vec::new(),
            };
            raw.push((file, specs));
        }

        // The one package a directory gives to those that import it.
        let mut names: HashMap<&str, HashSet<&str>> = HashMap::new();
        let mut dir_files: HashMap<String, Vec<&'g str>> = HashMap::new();
        for (f, _) in &raw {
            if !f.facts.file.ends_with("_test.go") && !f.pkg.ends_with("_test") {
                names.entry(f.dir.as_str()).or_default().insert(f.pkg.as_str());
                dir_files.entry(f.dir.clone()).or_default().push(f.facts.file.as_str());
            }
        }
        let package_of: HashMap<String, String> = names
            .iter()
            .filter(|(_, n)| n.len() == 1)
            .map(|(d, n)| (d.to_string(), n.iter().next().unwrap().to_string()))
            .collect();
        for list in dir_files.values_mut() {
            list.sort_unstable();
        }

        let target = |path: &str| -> Import {
            for (dir, module) in &modules {
                let rest = match path.strip_prefix(module.as_str()) {
                    Some("") => "",
                    Some(r) if r.starts_with('/') => &r[1..],
                    _ => continue,
                };
                let at = match (dir.is_empty(), rest.is_empty()) {
                    (true, _) => rest.to_string(),
                    (false, true) => dir.to_string(),
                    (false, false) => format!("{dir}/{rest}"),
                };
                // The longest module that has the path decides, as in Go.
                return if package_of.contains_key(&at) { Import::Repo(at) } else { Import::Vendor(path.to_string()) };
            }
            Import::Vendor(path.to_string())
        };

        let mut go = Go {
            files: HashMap::new(),
            funcs: HashMap::new(),
            types: HashMap::new(),
            methods: HashMap::new(),
            dir_files,
        };
        for (mut f, specs) in raw {
            for (alias, path) in specs {
                let to = target(&path);
                let name = match (&alias, &to) {
                    (Some(a), _) => a.clone(),
                    (None, Import::Repo(dir)) => package_of[dir].clone(),
                    (None, Import::Vendor(p)) => default_name(p).to_string(),
                };
                f.all_imports.push(to.clone());
                if name != "_" && name != "." {
                    f.imports.insert(name, to);
                }
            }
            for s in &f.facts.symbols {
                let names = local_names(s);
                let ty = |name: &str| Ty { dir: f.dir.clone(), pkg: f.pkg.clone(), name: name.to_string() };
                let def = (f.facts.file.as_str(), s);
                match (s.kind, names.as_slice()) {
                    (GraphKind::Function | GraphKind::Method, [name]) => {
                        go.funcs.entry((f.dir.clone(), f.pkg.clone(), name.clone())).or_default().push(def)
                    }
                    (GraphKind::Function | GraphKind::Method, [owner, name]) => {
                        go.methods.entry((ty(owner), name.clone())).or_default().push(def)
                    }
                    (k, [name]) if is_type(k) => go.types.entry(ty(name)).or_default().push(def),
                    _ => {}
                }
            }
            go.files.insert(f.facts.file.as_str(), f);
        }
        go
    }

    /// The files a Go file imports: every non-test file of a package of the repo, `vendor:<path>` otherwise.
    pub(crate) fn imports(&self, file: &str) -> Vec<ImportFact> {
        let Some(f) = self.files.get(file) else { return Vec::new() };
        let mut out: Vec<ImportFact> = Vec::new();
        let mut add = |to: String| {
            if to != file && !out.iter().any(|i| i.to == to) {
                out.push(ImportFact { to, type_only: false });
            }
        };
        for i in &f.all_imports {
            match i {
                Import::Repo(dir) => {
                    for p in self.dir_files.get(dir).into_iter().flatten() {
                        add(p.to_string());
                    }
                }
                Import::Vendor(path) => add(format!("vendor:{path}")),
            }
        }
        out
    }

    /// Whether `file` is of a `package main` (its `main` function is where a program starts).
    pub(crate) fn is_main_package(&self, file: &str) -> bool {
        self.files.get(file).is_some_and(|f| f.pkg == "main")
    }

    /// The calls of one file: `(byte of the call's name, the file and symbol called, confidence)`.
    pub(crate) fn calls(&self, file: &str) -> Vec<(usize, Def<'g>, CallConfidence)> {
        let Some(f) = self.files.get(file) else { return Vec::new() };
        let mut out = Vec::new();
        let mut stack = vec![f.tree.root_node()];
        while let Some(n) = stack.pop() {
            let mut c = n.walk();
            stack.extend(n.children(&mut c));
            if n.kind() != "call_expression" {
                continue;
            }
            let name = match n.child_by_field_name("function") {
                Some(function) if function.kind() == "identifier" => function,
                Some(function) if function.kind() == "selector_expression" => {
                    match function.child_by_field_name("field") {
                        Some(field) => field,
                        None => continue,
                    }
                }
                _ => continue,
            };
            let at = name.start_byte();
            if let Some((def, confidence)) = self.callee(f, name, scope_at(f.facts, at), 0) {
                out.push((at, def, confidence));
            }
        }
        out.sort_by_key(|(at, _, _)| *at);
        out
    }

    /// What the call whose name is `name` calls (`name` is the `f` of `f()` or the `M` of `x.M()`).
    fn callee(
        &self,
        f: &GoFile<'g>,
        name: Node<'_>,
        scope: Option<usize>,
        depth: usize,
    ) -> Option<(Def<'g>, CallConfidence)> {
        if depth > 8 {
            return None;
        }
        let text = &f.text[name.byte_range()];
        let parent = name.parent()?;
        match name.kind() {
            "identifier" => {
                if parent.kind() != "call_expression" || parent.child_by_field_name("function") != Some(name) {
                    return None;
                }
                if binding(f.facts, text, name.start_byte(), scope).is_some_and(is_variable) {
                    return None;
                }
                let def = one(self.funcs.get(&(f.dir.clone(), f.pkg.clone(), text.to_string())))?;
                Some((def, CallConfidence::Syntactic))
            }
            "field_identifier" => {
                if parent.kind() != "selector_expression" || parent.child_by_field_name("field") != Some(name) {
                    return None;
                }
                let call = parent.parent()?;
                if call.kind() != "call_expression" || call.child_by_field_name("function") != Some(parent) {
                    return None;
                }
                let operand = parent.child_by_field_name("operand")?;
                if operand.kind() == "identifier" {
                    let q = &f.text[operand.byte_range()];
                    let bound = binding(f.facts, q, operand.start_byte(), scope);
                    if !bound.is_some_and(is_variable) {
                        // A package, or a package-level name (which gives nothing).
                        if bound.is_some_and(|b| b.kind == BindingKind::Definition) {
                            return None;
                        }
                        let Import::Repo(dir) = f.imports.get(q)? else { return None };
                        let pkg = self.package_of(dir)?;
                        let def = one(self.funcs.get(&(dir.clone(), pkg, text.to_string())))?;
                        return Some((def, CallConfidence::Syntactic));
                    }
                }
                let ty = self.expr_type(f, operand, scope, depth + 1)?;
                Some((self.method_of(&ty, text)?, CallConfidence::Typed))
            }
            _ => None,
        }
    }

    /// The `package` name of the non-test files of `dir`.
    fn package_of(&self, dir: &str) -> Option<String> {
        let first = self.dir_files.get(dir)?.first()?;
        Some(self.files.get(first)?.pkg.clone())
    }

    /// The named type an expression has, when the code writes it.
    fn expr_type(&self, f: &GoFile<'g>, e: Node<'_>, scope: Option<usize>, depth: usize) -> Option<Ty> {
        if depth > 8 {
            return None;
        }
        match e.kind() {
            "identifier" => {
                let b = binding(f.facts, &f.text[e.byte_range()], e.start_byte(), scope).filter(|b| is_variable(b))?;
                self.declared_type(f, b, depth + 1)
            }
            "selector_expression" => {
                let owner = self.expr_type(f, e.child_by_field_name("operand")?, scope, depth + 1)?;
                let field = e.child_by_field_name("field")?;
                self.field_type(&owner, &f.text[field.byte_range()])
            }
            "call_expression" => self.result_type(f, e, scope, 0, 1, depth + 1),
            "composite_literal" | "type_assertion_expression" | "type_conversion_expression" => {
                self.type_at(f, e.child_by_field_name("type")?)
            }
            "unary_expression" => {
                let op = e.child_by_field_name("operator")?;
                matches!(&f.text[op.byte_range()], "&" | "*")
                    .then(|| self.expr_type(f, e.child_by_field_name("operand")?, scope, depth + 1))?
            }
            "parenthesized_expression" => self.expr_type(f, *children(e).first()?, scope, depth + 1),
            _ => None,
        }
    }

    /// The type of result `i` of a call that gives `n` results.
    fn result_type(
        &self,
        f: &GoFile<'g>,
        call: Node<'_>,
        scope: Option<usize>,
        i: usize,
        n: usize,
        depth: usize,
    ) -> Option<Ty> {
        let function = call.child_by_field_name("function")?;
        if function.kind() == "identifier" && &f.text[function.byte_range()] == "new" && n == 1 {
            if binding(f.facts, "new", function.start_byte(), scope).is_some() {
                return None;
            }
            let args = children(call.child_by_field_name("arguments")?);
            return match args.as_slice() {
                [one] => self.type_at(f, *one),
                _ => None,
            };
        }
        let name = match function.kind() {
            "identifier" => function,
            "selector_expression" => function.child_by_field_name("field")?,
            _ => return None,
        };
        let ((file, sym), _) = self.callee(f, name, scope, depth)?;
        let g = self.files.get(file)?;
        let decl = declaration(g, sym.span.start, &["function_declaration", "method_declaration"])?;
        let result = decl.child_by_field_name("result")?;
        let mut results: Vec<Node<'_>> = Vec::new();
        if result.kind() == "parameter_list" {
            for p in children(result) {
                let ty = p.child_by_field_name("type")?;
                results.extend(std::iter::repeat_n(ty, fields(p, "name").len().max(1)));
            }
        } else {
            results.push(result);
        }
        (results.len() == n).then(|| self.type_at(g, *results.get(i)?))?
    }

    /// The type written where a parameter, a receiver or a local is declared.
    fn declared_type(&self, f: &GoFile<'g>, b: &Binding, depth: usize) -> Option<Ty> {
        let id = f.tree.root_node().descendant_for_byte_range(b.intro, b.intro)?;
        if id.kind() != "identifier" || f.text[id.byte_range()] != b.name {
            return None;
        }
        let parent = id.parent()?;
        // What a name of the right-hand side stood for just before this declaration.
        let before = b.intro.checked_sub(1)?;
        let value = |names: Vec<Node<'_>>, values: Vec<Node<'_>>| -> Option<Ty> {
            let i = names.iter().position(|n| *n == id)?;
            match values.as_slice() {
                [call] if names.len() > 1 && call.kind() == "call_expression" => {
                    (Shadow { before }.check(f, *call, Some(b.scope)))
                        .then(|| self.result_type(f, *call, Some(b.scope), i, names.len(), depth))?
                }
                [assertion] if names.len() == 2 && i == 0 && assertion.kind() == "type_assertion_expression" => {
                    self.type_at(f, assertion.child_by_field_name("type")?)
                }
                all if all.len() == names.len() => self.expr_type_at(f, all[i], Some(b.scope), before, depth),
                _ => None,
            }
        };
        match parent.kind() {
            "parameter_declaration" => self.type_at(f, parent.child_by_field_name("type")?),
            "var_spec" => match parent.child_by_field_name("type") {
                Some(ty) => self.type_at(f, ty),
                None => value(fields(parent, "name"), children(parent.child_by_field_name("value")?)),
            },
            "expression_list" => {
                let decl = parent.parent()?;
                if decl.kind() != "short_var_declaration" || decl.child_by_field_name("left") != Some(parent) {
                    return None;
                }
                value(children(parent), children(decl.child_by_field_name("right")?))
            }
            _ => None,
        }
    }

    /// [`Self::expr_type`] for the value of a declaration: a name in it is read as it was before `before`, so
    /// `x := x.Next()` reads the earlier `x`.
    fn expr_type_at(
        &self,
        f: &GoFile<'g>,
        e: Node<'_>,
        scope: Option<usize>,
        before: usize,
        depth: usize,
    ) -> Option<Ty> {
        if e.start_byte() <= before {
            return None; // not after the names it declares: not a shape read here
        }
        let shadowed = Shadow { before };
        shadowed.check(f, e, scope).then(|| self.expr_type(f, e, scope, depth))?
    }

    /// The named type a type expression stands for: `T`, `*T`, `pkg.T`, `T[K]`.
    fn type_at(&self, f: &GoFile<'g>, t: Node<'_>) -> Option<Ty> {
        match t.kind() {
            "type_identifier" | "identifier" => {
                let name = &f.text[t.byte_range()];
                if is_type_parameter(f, t, name) {
                    return None;
                }
                let ty = Ty { dir: f.dir.clone(), pkg: f.pkg.clone(), name: name.to_string() };
                self.types.contains_key(&ty).then_some(ty)
            }
            "pointer_type" | "parenthesized_type" => self.type_at(f, *children(t).first()?),
            "generic_type" => self.type_at(f, t.child_by_field_name("type")?),
            "qualified_type" => {
                let pkg = t.child_by_field_name("package")?;
                let name = t.child_by_field_name("name")?;
                let Import::Repo(dir) = f.imports.get(&f.text[pkg.byte_range()])? else { return None };
                let ty =
                    Ty { dir: dir.clone(), pkg: self.package_of(dir)?, name: f.text[name.byte_range()].to_string() };
                self.types.contains_key(&ty).then_some(ty)
            }
            _ => None,
        }
    }

    /// The struct a type declares: its fields `(names, type)` (no name: embedded), read in the file that has it.
    fn struct_fields(&self, ty: &Ty) -> Option<(&GoFile<'g>, Fields<'_>)> {
        let (file, sym) = one(self.types.get(ty))?;
        let f = self.files.get(file)?;
        let spec = declaration(f, sym.span.start, &["type_spec"])?;
        let body = spec.child_by_field_name("type")?;
        if body.kind() != "struct_type" {
            return None;
        }
        let list = children(body).into_iter().find(|n| n.kind() == "field_declaration_list")?;
        let mut out = Vec::new();
        for d in children(list).into_iter().filter(|n| n.kind() == "field_declaration") {
            let names = fields(d, "name").iter().map(|n| f.text[n.byte_range()].to_string()).collect();
            out.push((names, d.child_by_field_name("type")?));
        }
        Some((f, out))
    }

    fn field_type(&self, owner: &Ty, name: &str) -> Option<Ty> {
        let (f, fields) = self.struct_fields(owner)?;
        let (_, ty) = fields.iter().find(|(names, _)| names.iter().any(|n| n == name))?;
        self.type_at(f, *ty)
    }

    /// The one method `name` of `ty`, or of the nearest types it embeds that declare one.
    fn method_of(&self, ty: &Ty, name: &str) -> Option<Def<'g>> {
        let mut level = vec![ty.clone()];
        let mut seen: HashSet<Ty> = HashSet::new();
        for _ in 0..6 {
            let mut found: Vec<Def<'g>> = Vec::new();
            let mut next = Vec::new();
            // An embedded type that can't be named here (a vendor one) may have the method too.
            let mut unknown = false;
            for t in level {
                if !seen.insert(t.clone()) {
                    continue;
                }
                match self.methods.get(&(t.clone(), name.to_string())).map(Vec::as_slice) {
                    Some([one]) => found.push(*one),
                    Some([]) | None => {}
                    Some(_) => return None,
                }
                if let Some((f, fields)) = self.struct_fields(&t) {
                    for (names, node) in fields {
                        if names.iter().any(|n| n == name) {
                            return None; // a field of that name, not a method
                        }
                        if names.is_empty() {
                            match self.type_at(f, node) {
                                Some(embedded) => next.push(embedded),
                                None => unknown = true,
                            }
                        }
                    }
                }
            }
            // The methods a type declares come before those of the types it embeds.
            match found.as_slice() {
                [one] => return Some(*one),
                [] if unknown || next.is_empty() => return None,
                [] => level = next,
                _ => return None,
            }
        }
        None
    }
}

/// Checks that every name an expression reads was bound before a declaration began.
struct Shadow {
    before: usize,
}

impl Shadow {
    fn check(&self, f: &GoFile<'_>, e: Node<'_>, scope: Option<usize>) -> bool {
        if e.kind() == "identifier" {
            let name = &f.text[e.byte_range()];
            // The binding the name has at its own place must be one made before the declaration.
            return binding(f.facts, name, e.start_byte(), scope).is_none_or(|b| b.intro <= self.before);
        }
        if e.kind() == "func_literal" {
            return false;
        }
        children(e).into_iter().all(|c| self.check(f, c, scope))
    }
}

/// The innermost scope around `at`.
fn scope_at(f: &code2graph::FileFacts, at: usize) -> Option<usize> {
    f.scopes
        .iter()
        .enumerate()
        .filter(|(_, s)| s.span.start <= at && at < s.span.end)
        .min_by_key(|(_, s)| s.span.end - s.span.start)
        .map(|(i, _)| i)
}

fn is_variable(b: &Binding) -> bool {
    matches!(b.kind, BindingKind::Local | BindingKind::Param)
}

/// The binding a name has at `at`, walking out from `scope`.
pub(crate) fn binding<'f>(
    f: &'f code2graph::FileFacts,
    name: &str,
    at: usize,
    scope: Option<usize>,
) -> Option<&'f Binding> {
    let mut scope = scope;
    while let Some(s) = scope {
        let best = f
            .bindings
            .iter()
            .filter(|b| b.scope == s && b.name == name && (b.kind != BindingKind::Local || b.intro <= at))
            .max_by_key(|b| b.intro);
        if best.is_some() {
            return best;
        }
        scope = f.scopes.get(s).and_then(|x| x.parent);
    }
    None
}

fn one<'g>(defs: Option<&Vec<Def<'g>>>) -> Option<Def<'g>> {
    match defs?.as_slice() {
        [one] => Some(*one),
        _ => None,
    }
}

/// The declaration of one of `kinds` that starts at (or holds the token at) `at`.
fn declaration<'t>(f: &'t GoFile<'_>, at: usize, kinds: &[&str]) -> Option<Node<'t>> {
    let mut n = f.tree.root_node().descendant_for_byte_range(at, at)?;
    loop {
        if kinds.contains(&n.kind()) {
            return Some(n);
        }
        if n.kind() == "type_declaration" {
            // The span began at `type`: the one spec it holds.
            let specs = children(n);
            return match specs.as_slice() {
                [one] if kinds.contains(&one.kind()) => Some(*one),
                _ => None,
            };
        }
        n = n.parent()?;
    }
}

/// Whether `name`, written at `t`, is a type parameter of the function or type around it.
fn is_type_parameter(f: &GoFile<'_>, t: Node<'_>, name: &str) -> bool {
    let mut n = t;
    while let Some(p) = n.parent() {
        if let Some(params) = p.child_by_field_name("type_parameters") {
            if declares(f, params, name) {
                return true;
            }
        }
        if p.kind() == "method_declaration" {
            // `func (s *Stack[T]) Push(v T)`: the receiver names the parameters again.
            if p.child_by_field_name("receiver").is_some_and(|r| mentions(f, r, name, false)) {
                return true;
            }
        }
        n = p;
    }
    false
}

fn declares(f: &GoFile<'_>, params: Node<'_>, name: &str) -> bool {
    children(params).into_iter().any(|d| fields(d, "name").iter().any(|n| &f.text[n.byte_range()] == name))
}

/// Whether a type argument under `n` is `name`.
fn mentions(f: &GoFile<'_>, n: Node<'_>, name: &str, inside: bool) -> bool {
    if inside && n.kind() == "type_identifier" && &f.text[n.byte_range()] == name {
        return true;
    }
    let inside = inside || n.kind() == "type_arguments";
    children(n).into_iter().any(|c| mentions(f, c, name, inside))
}

fn import_specs(n: Node<'_>, text: &str, out: &mut Vec<Spec>) {
    for c in children(n) {
        match c.kind() {
            "import_spec_list" => import_specs(c, text, out),
            "import_spec" => {
                let Some(path) = c.child_by_field_name("path") else { continue };
                let path = text[path.byte_range()].trim_matches(['"', '`']).to_string();
                let alias = c.child_by_field_name("name").map(|a| text[a.byte_range()].to_string());
                out.push((alias, path));
            }
            _ => {}
        }
    }
}

/// The name a vendor package is most likely used under: the last element of its path, or the one before a major
/// version (`.../v2`). Only used to know which names are packages; nothing is resolved through it.
fn default_name(path: &str) -> &str {
    let mut parts = path.rsplit('/');
    let last = parts.next().unwrap_or(path);
    let is_version = last.len() > 1 && last.starts_with('v') && last[1..].bytes().all(|b| b.is_ascii_digit());
    if is_version {
        parts.next().unwrap_or(last)
    } else {
        last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_modules() {
        assert_eq!(default_name("github.com/go-chi/chi/v5"), "chi");
        assert_eq!(default_name("fmt"), "fmt");
        assert_eq!(default_name("example.com/vault"), "vault");
        assert_eq!(&MODULE.captures("// x\nmodule example.com/shop\n\ngo 1.23\n").unwrap()[1], "example.com/shop");
        assert_eq!(dir_of("a/b/c.go"), "a/b");
        assert_eq!(dir_of("c.go"), "");
        assert!(is_go_mod("svc/go.mod") && is_go_mod("go.mod") && !is_go_mod("go.mod.bak"));
    }
}
