//! Facts for Rust files (D38): symbols, imports, calls and entries, read from the syntax tree.
//!
//! `code2graph` is not used for Rust: it gives no symbol for a method of `impl Trait for T` or for an item of an
//! inline module, and few calls. Everything here is resolved the way the compiler would, from what the code writes:
//!
//! - **Modules.** Each crate of the repo (a `Cargo.toml` with `[package]`) has its roots (`src/lib.rs`,
//!   `src/main.rs`, `src/bin/*`, `tests/*`, `examples/*`, `benches/*`, `build.rs`); `mod x;` leads to `x.rs` or
//!   `x/mod.rs`, a `#[path]` module is not followed.
//! - **Paths.** `f()`, `a::b::f()`, `crate::…`, `self::…`, `super::…` and names brought by `use` (aliases, lists,
//!   `pub use` re-exports, and `use m::*` of a module of the repo) are followed to the one item they name. A crate
//!   of the repo is reached by its name. A local, a parameter or any other pattern binding of that name hides the
//!   path, and so does a `use *` inside a function.
//! - **Associated functions.** `T::f()` and `Self::f()` are the `f` of an `impl T` block, or else of the one
//!   `impl Trait for T` of the repo that has it.
//! - **Methods.** `x.m()` is the method `m` of the type written for `x`: `self`, a parameter or `let` with a type,
//!   a `let` bound to `T { … }`, to a call whose return type is written, or to a field whose type is written; also
//!   through `&`, `Box`, `Rc`, `Arc`, `?`, `.await` and `.unwrap()`/`.expect()` on an `Option` or `Result`. The
//!   method is the one `impl T` gives, or else the one of the only `impl Trait for T` of the repo that has it.
//!
//! Nothing is given for: a call inside a macro (`assert!(f())`), a method of a trait object or of a generic
//! parameter, a default method of a trait, a variable bound by a pattern (`if let Some(x) = …`), a closure, a name
//! with two definitions (`#[cfg(unix)]` and `#[cfg(windows)]`). The checker then falls back to the text.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::LazyLock;

use nonio_facts::{
    CallConfidence, CallFact, EntryFact, EntryKind, FileFacts, ImportFact, Span, SymbolFact, SymbolKind,
};
use regex::Regex;
use tree_sitter::{Node, Parser, Tree};

use crate::hash::{hash_text, squash};

mod requests;
mod routes;

pub(crate) fn is_rust_file(path: &str) -> bool {
    path.ends_with(".rs")
}

/// A `Cargo.toml`, which names a crate and where its code starts.
pub(crate) fn is_cargo_toml(path: &str) -> bool {
    path == "Cargo.toml" || path.ends_with("/Cargo.toml")
}

type ModId = usize;
type TypeId = usize;
type FnId = usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Item {
    Mod(ModId),
    Fn(FnId),
    Type(TypeId),
    /// Something that is not called as a function of the repo: a trait, a constant, a constructor.
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ns {
    Type,
    Value,
}

struct Use {
    segs: Vec<String>,
    public: bool,
}

#[derive(Default)]
struct Module {
    file: String,
    parent: Option<ModId>,
    /// The module `crate` stands for here.
    root: ModId,
    types: HashMap<String, Vec<(Item, bool)>>,
    values: HashMap<String, Vec<(Item, bool)>>,
    uses: HashMap<String, Vec<Use>>,
    globs: Vec<Use>,
    /// Inline modules: where the body is in the file.
    span: Option<(usize, usize)>,
}

struct FnDef {
    file: String,
    /// The symbol id.
    id: String,
    /// Where the `function_item` starts.
    at: usize,
    module: ModId,
    /// The type of the `impl` block around it.
    owner: Option<TypeId>,
}

struct TypeDef {
    file: String,
    at: usize,
    module: ModId,
    /// A `type A = B;`.
    alias: bool,
    inherent: HashMap<String, Vec<FnId>>,
    by_trait: HashMap<String, Vec<FnId>>,
    name: String,
    /// Method names an `impl` of a trait with type arguments gives (`impl From<A> for T`): the type may implement
    /// the trait again for other arguments, in a macro or in the standard library (`impl<T> From<T> for T`), so
    /// the arguments of the call choose and the name alone settles nothing.
    by_argument: HashSet<String>,
    /// A macro that writes an `impl` names the type: it may have methods this file does not show.
    by_macro: bool,
}

struct Source {
    text: Rc<str>,
    tree: Tree,
    symbols: Vec<SymbolFact>,
    /// The module of the file under each root that reaches it.
    modules: Vec<ModId>,
}

/// A type as far as a method call needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ty {
    Named(TypeId),
    /// `Box<T>`, `Rc<T>`, `Arc<T>`.
    Smart(Box<Ty>),
    /// `Option<T>`, `Result<T, _>`.
    Fallible(Box<Ty>),
}

/// Methods the traits of the prelude give to `Box`, `Rc` and `Arc` themselves, before the type inside is asked.
const ON_THE_POINTER: [&str; 24] = [
    "clone",
    "clone_from",
    "borrow",
    "borrow_mut",
    "as_ref",
    "as_mut",
    "into",
    "try_into",
    "to_owned",
    "to_string",
    "eq",
    "ne",
    "cmp",
    "partial_cmp",
    "lt",
    "le",
    "gt",
    "ge",
    "max",
    "min",
    "hash",
    "fmt",
    "deref",
    "deref_mut",
];

fn children<'t>(n: Node<'t>) -> Vec<Node<'t>> {
    let mut c = n.walk();
    n.named_children(&mut c).collect()
}

fn dir_of(path: &str) -> &str {
    path.rfind('/').map_or("", |i| &path[..i])
}

fn join(dir: &str, rest: &str) -> String {
    if dir.is_empty() {
        rest.to_string()
    } else {
        format!("{dir}/{rest}")
    }
}

fn parse(text: &str) -> Option<Tree> {
    let mut parser = Parser::new();
    parser.set_language(&tree_sitter_rust::LANGUAGE.into()).ok()?;
    parser.parse(text, None)
}

fn has_child(n: Node<'_>, kind: &str) -> bool {
    let mut c = n.walk();
    let found = n.children(&mut c).any(|x| x.kind() == kind);
    found
}

/// The attributes written just before an item.
fn attributes<'a>(n: Node<'_>, text: &'a str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut p = n.prev_sibling();
    while let Some(a) = p {
        match a.kind() {
            "attribute_item" => out.push(&text[a.byte_range()]),
            "line_comment" | "block_comment" => {}
            _ => break,
        }
        p = a.prev_sibling();
    }
    out
}

/// The paths of a `use`: `(segments, name it gives, glob)`.
fn use_paths(n: Node<'_>, text: &str, prefix: &[String], out: &mut Vec<(Vec<String>, String, bool)>) {
    let segs = |p: Node<'_>| -> Vec<String> {
        let mut all = prefix.to_vec();
        path_segments(p, text, &mut all);
        all
    };
    match n.kind() {
        "identifier" | "crate" | "self" | "super" | "scoped_identifier" => {
            let all = segs(n);
            // `use a::b::{self}` names `b`.
            let all = if all.len() > 1 && all.last().is_some_and(|s| s == "self") && n.kind() == "self" {
                all[..all.len() - 1].to_vec()
            } else {
                all
            };
            if let Some(name) = all.last().cloned() {
                out.push((all, name, false));
            }
        }
        "use_as_clause" => {
            if let (Some(p), Some(a)) = (n.child_by_field_name("path"), n.child_by_field_name("alias")) {
                let mut all = segs(p);
                if all.len() > 1 && all.last().is_some_and(|s| s == "self") {
                    all.pop();
                }
                out.push((all, text[a.byte_range()].to_string(), false));
            }
        }
        "use_wildcard" => {
            let all = children(n).first().map_or(prefix.to_vec(), |p| segs(*p));
            out.push((all, String::new(), true));
        }
        "use_list" => {
            for c in children(n) {
                use_paths(c, text, prefix, out);
            }
        }
        "scoped_use_list" => {
            let base = n.child_by_field_name("path").map_or(prefix.to_vec(), segs);
            if let Some(list) = n.child_by_field_name("list") {
                use_paths(list, text, &base, out);
            }
        }
        _ => {}
    }
}

/// The names of a path expression or type, left to right; empty when it is not a plain path.
fn path_segments(n: Node<'_>, text: &str, out: &mut Vec<String>) -> bool {
    match n.kind() {
        "identifier" | "type_identifier" | "crate" | "self" | "super" | "metavariable" => {
            out.push(text[n.byte_range()].to_string());
            true
        }
        "scoped_identifier" | "scoped_type_identifier" => {
            let ok = match n.child_by_field_name("path") {
                Some(p) => path_segments(p, text, out),
                None => false, // `::a` names an external crate
            };
            match n.child_by_field_name("name") {
                Some(name) if ok => {
                    out.push(text[name.byte_range()].to_string());
                    true
                }
                _ => false,
            }
        }
        // `Vec::<u8>::new`, `Foo<T>`: the type without its arguments.
        "generic_type" | "generic_type_with_turbofish" => {
            n.child_by_field_name("type").is_some_and(|t| path_segments(t, text, out))
        }
        _ => false,
    }
}

/// A crate of the repo: its directory, the name others use it by, and the files its code starts at.
struct Krate {
    name: Option<String>,
    lib: Option<String>,
    roots: Vec<String>,
    /// `(name, file)` of each program.
    bins: Vec<(String, String)>,
}

/// A module kept in another file: `mod x;`.
static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z_]\w*").unwrap());
static MOD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*(?:pub(?:\([a-z: ]+\))?\s+)?mod\s+([A-Za-z_]\w*)\s*;").unwrap());

fn crates(texts: &[(String, Rc<str>)], files: &HashSet<&str>) -> Vec<Krate> {
    let text_of: HashMap<&str, &str> = texts.iter().map(|(p, t)| (p.as_str(), &**t)).collect();
    let mut out = Vec::new();
    for (path, text) in texts.iter().filter(|(p, _)| is_cargo_toml(p)) {
        let dir = dir_of(path);
        let (mut package, mut lib_name, mut lib_path) = (None, None, None);
        let mut bins: Vec<(Option<String>, Option<String>)> = Vec::new();
        let mut section = String::new();
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                section = line.to_string();
                if section == "[[bin]]" {
                    bins.push((None, None));
                }
                continue;
            }
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim().trim_matches('"').to_string();
            match (section.as_str(), key.trim()) {
                ("[package]", "name") => package = Some(value),
                ("[lib]", "name") => lib_name = Some(value),
                ("[lib]", "path") => lib_path = Some(value),
                ("[[bin]]", "name") => bins.last_mut().unwrap().0 = Some(value),
                ("[[bin]]", "path") => bins.last_mut().unwrap().1 = Some(value),
                _ => {}
            }
        }
        let Some(package) = package else { continue };
        let lib = Some(join(dir, lib_path.as_deref().unwrap_or("src/lib.rs"))).filter(|p| files.contains(p.as_str()));
        let mut roots: Vec<String> = lib.iter().cloned().collect();
        let mut programs = Vec::new();
        let main = join(dir, "src/main.rs");
        if files.contains(main.as_str()) {
            programs.push((package.clone(), main));
        }
        for (name, path) in bins {
            if let Some(p) = path.map(|p| join(dir, &p)).filter(|p| files.contains(p.as_str())) {
                programs.retain(|(_, f)| *f != p);
                programs.push((name.unwrap_or_else(|| package.clone()), p));
            }
        }
        for folder in ["src/bin", "tests", "examples", "benches"] {
            let prefix = format!("{}/", join(dir, folder));
            let mut found: Vec<(&str, &str)> = Vec::new();
            for f in files.iter().filter(|f| f.starts_with(&prefix)) {
                let rest = &f[prefix.len()..];
                let name = match rest.split_once('/') {
                    None => rest.strip_suffix(".rs"),
                    Some((d, "main.rs")) => Some(d),
                    _ => None,
                };
                if let Some(name) = name {
                    found.push((name, f));
                }
            }
            // A file another one of the folder names with `mod x;` is its module, not a start.
            let modules: HashSet<&str> = found
                .iter()
                .filter(|(_, f)| !f[prefix.len()..].contains('/'))
                .filter_map(|(_, f)| text_of.get(*f))
                .flat_map(|t| MOD.captures_iter(t).map(|c| c.get(1).unwrap().as_str()))
                .collect();
            for (name, f) in found {
                if modules.contains(name) && !f[prefix.len()..].contains('/') {
                    continue;
                }
                if folder == "src/bin" {
                    programs.push((name.to_string(), f.to_string()));
                } else {
                    roots.push(f.to_string());
                }
            }
        }
        let build = join(dir, "build.rs");
        if files.contains(build.as_str()) {
            roots.push(build);
        }
        roots.extend(programs.iter().map(|(_, f)| f.clone()));
        roots.sort();
        roots.dedup();
        out.push(Krate { name: Some(lib_name.unwrap_or(package).replace('-', "_")), lib, roots, bins: programs });
    }
    out
}

struct World {
    sources: HashMap<String, Source>,
    modules: Vec<Module>,
    fns: Vec<FnDef>,
    types: Vec<TypeDef>,
    /// The library root of each crate of the repo, by the name it is used under.
    crates: HashMap<String, Vec<ModId>>,
    bins: Vec<(String, String)>,
    /// The inline modules of each file: `(start, end, module)`.
    inline: HashMap<String, Vec<(usize, usize, ModId)>>,
}

/// An `impl` block waiting for its type to be resolved.
struct Impl {
    file: String,
    module: ModId,
    /// Where the `impl_item` starts.
    at: usize,
    methods: Vec<(String, FnId)>,
}

struct Builder<'a> {
    world: World,
    texts: HashMap<&'a str, &'a Rc<str>>,
    impls: Vec<Impl>,
    /// Module files already read under a root.
    seen: HashSet<(ModId, String)>,
}

impl Builder<'_> {
    fn new_module(&mut self, file: &str, parent: Option<ModId>, root: Option<ModId>) -> ModId {
        let id = self.world.modules.len();
        self.world.modules.push(Module {
            file: file.to_string(),
            parent,
            root: root.unwrap_or(id),
            ..Module::default()
        });
        id
    }

    /// Reads `file` as the module `m` (once per root).
    fn read_file(&mut self, file: &str, m: ModId, mod_dir: String) {
        let root = self.world.modules[m].root;
        if !self.seen.insert((root, file.to_string())) {
            return;
        }
        if !self.world.sources.contains_key(file) {
            let Some(text) = self.texts.get(file).map(|t| Rc::clone(t)) else { return };
            let Some(tree) = parse(&text) else { return };
            self.world
                .sources
                .insert(file.to_string(), Source { text, tree, symbols: Vec::new(), modules: Vec::new() });
        }
        let first = self.world.sources[file].modules.is_empty();
        self.world.sources.get_mut(file).unwrap().modules.push(m);
        let text = Rc::clone(&self.world.sources[file].text);
        let tree = self.world.sources[file].tree.clone();
        let mut symbols = Vec::new();
        let mut taken = HashMap::new();
        let mut cx = Reading { file, text: &text, symbols: &mut symbols, taken: &mut taken, first };
        self.items(&mut cx, tree.root_node(), m, &mod_dir, "", None);
        if first {
            self.world.sources.get_mut(file).unwrap().symbols = symbols;
        }
    }

    fn add(&mut self, m: ModId, ns: Ns, name: &str, item: Item, public: bool) {
        let module = &mut self.world.modules[m];
        let map = if ns == Ns::Type { &mut module.types } else { &mut module.values };
        map.entry(name.to_string()).or_default().push((item, public));
    }

    /// The items of a module body. `prefix` is the symbol name of the inline modules around (`inner.`).
    fn items(
        &mut self,
        cx: &mut Reading<'_>,
        body: Node<'_>,
        m: ModId,
        mod_dir: &str,
        prefix: &str,
        parent: Option<&str>,
    ) {
        for n in children(body) {
            let text = cx.text;
            let public = has_child(n, "visibility_modifier");
            let name = n.child_by_field_name("name").map(|x| &text[x.byte_range()]);
            match (n.kind(), name) {
                ("mod_item", Some(name)) => {
                    let attrs = attributes(n, text);
                    if attrs.iter().any(|a| a.contains("path")) {
                        continue;
                    }
                    let root = self.world.modules[m].root;
                    match n.child_by_field_name("body") {
                        Some(inner) => {
                            let child = self.new_module(cx.file, Some(m), Some(root));
                            self.world.modules[child].span = Some((inner.start_byte(), inner.end_byte()));
                            let place = (inner.start_byte(), inner.end_byte(), child);
                            self.world.inline.entry(cx.file.to_string()).or_default().push(place);
                            self.add(m, Ns::Type, name, Item::Mod(child), public);
                            let id = cx.symbol(n, &format!("{prefix}{name}"), SymbolKind::Type, public, parent, None);
                            let dir = join(mod_dir, name);
                            self.items(cx, inner, child, &dir, &format!("{prefix}{name}."), id.as_deref().or(parent));
                        }
                        None => {
                            let flat = join(mod_dir, &format!("{name}.rs"));
                            let nested = join(mod_dir, &format!("{name}/mod.rs"));
                            let file = [flat, nested].into_iter().find(|f| self.texts.contains_key(f.as_str()));
                            if let Some(file) = file {
                                let child = self.new_module(&file, Some(m), Some(root));
                                self.add(m, Ns::Type, name, Item::Mod(child), public);
                                self.read_file(&file, child, join(mod_dir, name));
                            }
                        }
                    }
                }
                ("function_item", Some(name)) => {
                    let id = cx.symbol(
                        n,
                        &format!("{prefix}{name}"),
                        SymbolKind::Function,
                        public,
                        parent,
                        n.child_by_field_name("body"),
                    );
                    let f = self.new_fn(cx, id, n, m, None);
                    self.add(m, Ns::Value, name, Item::Fn(f), public);
                }
                ("struct_item" | "enum_item" | "union_item" | "type_item", Some(name)) => {
                    let kind = if n.kind() == "type_item" { SymbolKind::Type } else { SymbolKind::Class };
                    let id = cx.symbol(n, &format!("{prefix}{name}"), kind, public, parent, None);
                    let t = self.world.types.len();
                    self.world.types.push(TypeDef {
                        file: cx.file.to_string(),
                        at: n.start_byte(),
                        module: m,
                        alias: n.kind() == "type_item",
                        inherent: HashMap::new(),
                        by_trait: HashMap::new(),
                        name: name.to_string(),
                        by_argument: HashSet::new(),
                        by_macro: false,
                    });
                    self.add(m, Ns::Type, name, Item::Type(t), public);
                    // A tuple or unit struct is also a value (its constructor).
                    if n.kind() == "struct_item" {
                        self.add(m, Ns::Value, name, Item::Other, public);
                    }
                    if let Some(body) = n.child_by_field_name("body") {
                        for member in children(body) {
                            let member_name = member.child_by_field_name("name").map(|x| &text[x.byte_range()]);
                            if let (true, Some(member_name)) =
                                (matches!(member.kind(), "field_declaration" | "enum_variant"), member_name)
                            {
                                let exported = if member.kind() == "enum_variant" {
                                    public
                                } else {
                                    has_child(member, "visibility_modifier")
                                };
                                cx.symbol(
                                    member,
                                    &format!("{prefix}{name}.{member_name}"),
                                    SymbolKind::Property,
                                    exported,
                                    id.as_deref(),
                                    None,
                                );
                            }
                        }
                    }
                }
                ("trait_item", Some(name)) => {
                    let id = cx.symbol(n, &format!("{prefix}{name}"), SymbolKind::Class, public, parent, None);
                    self.add(m, Ns::Type, name, Item::Other, public);
                    if let Some(body) = n.child_by_field_name("body") {
                        for member in children(body) {
                            let member_name = member.child_by_field_name("name").map(|x| &text[x.byte_range()]);
                            if let (true, Some(member_name)) =
                                (matches!(member.kind(), "function_item" | "function_signature_item"), member_name)
                            {
                                cx.symbol(
                                    member,
                                    &format!("{prefix}{name}.{member_name}"),
                                    SymbolKind::Method,
                                    public,
                                    id.as_deref(),
                                    member.child_by_field_name("body"),
                                );
                            }
                        }
                    }
                }
                ("const_item" | "static_item", Some(name)) => {
                    cx.symbol(n, &format!("{prefix}{name}"), SymbolKind::Const, public, parent, None);
                    self.add(m, Ns::Value, name, Item::Other, public);
                }
                ("impl_item", _) => {
                    let Some(ty) = n.child_by_field_name("type") else { continue };
                    let mut segs = Vec::new();
                    let owner = if path_segments(ty, text, &mut segs) { segs.last().cloned() } else { None };
                    let Some(owner) = owner else { continue };
                    let of_trait = n.child_by_field_name("trait").is_some();
                    let owner_id = format!("{}#{prefix}{owner}", cx.file);
                    let owner_id = cx.symbols.iter().any(|s| s.id == owner_id).then_some(owner_id);
                    let mut methods = Vec::new();
                    if let Some(body) = n.child_by_field_name("body") {
                        for member in children(body) {
                            let member_name = member.child_by_field_name("name").map(|x| &text[x.byte_range()]);
                            if let ("function_item", Some(member_name)) = (member.kind(), member_name) {
                                let exported = of_trait || has_child(member, "visibility_modifier");
                                let id = cx.symbol(
                                    member,
                                    &format!("{prefix}{owner}.{member_name}"),
                                    SymbolKind::Method,
                                    exported,
                                    owner_id.as_deref(),
                                    member.child_by_field_name("body"),
                                );
                                let f = self.new_fn(cx, id, member, m, None);
                                methods.push((member_name.to_string(), f));
                            }
                        }
                    }
                    self.impls.push(Impl { file: cx.file.to_string(), module: m, at: n.start_byte(), methods });
                }
                ("use_declaration", _) => {
                    let Some(arg) = n.child_by_field_name("argument") else { continue };
                    let mut paths = Vec::new();
                    use_paths(arg, text, &[], &mut paths);
                    for (segs, name, glob) in paths {
                        let module = &mut self.world.modules[m];
                        if glob {
                            module.globs.push(Use { segs, public });
                        } else {
                            module.uses.entry(name).or_default().push(Use { segs, public });
                        }
                    }
                }
                ("macro_definition", Some(name)) => {
                    // Not a symbol; a call of a function of that name can't be meant.
                    let _ = name;
                }
                _ => {}
            }
        }
    }

    fn new_fn(&mut self, cx: &Reading<'_>, id: Option<String>, n: Node<'_>, m: ModId, owner: Option<TypeId>) -> FnId {
        // Under a second root the file gives no new symbols: the function keeps the id it has.
        let id = id.unwrap_or_else(|| {
            self.world.sources[cx.file]
                .symbols
                .iter()
                .find(|s| s.span.start == n.start_byte())
                .map_or(String::new(), |s| s.id.clone())
        });
        self.world.fns.push(FnDef { file: cx.file.to_string(), id, at: n.start_byte(), module: m, owner });
        self.world.fns.len() - 1
    }
}

/// One file being read: its symbols as they are found.
struct Reading<'a> {
    file: &'a str,
    text: &'a str,
    symbols: &'a mut Vec<SymbolFact>,
    taken: &'a mut HashMap<String, usize>,
    /// Whether this is the first root that reaches the file (the one that names its symbols).
    first: bool,
}

impl Reading<'_> {
    fn symbol(
        &mut self,
        n: Node<'_>,
        qualified: &str,
        kind: SymbolKind,
        exported: bool,
        parent: Option<&str>,
        body: Option<Node<'_>>,
    ) -> Option<String> {
        if !self.first {
            return None;
        }
        let count = self.taken.entry(qualified.to_string()).or_insert(0);
        *count += 1;
        let name = if *count == 1 { qualified.to_string() } else { format!("{qualified}~{count}") };
        let id = format!("{}#{name}", self.file);
        let signature = match body {
            Some(b) => &self.text[n.start_byte()..b.start_byte()],
            None => "",
        };
        self.symbols.push(SymbolFact {
            id: id.clone(),
            file: self.file.to_string(),
            name,
            kind,
            exported,
            parent: parent.map(str::to_string),
            span: Span { start: n.start_byte(), end: n.end_byte() },
            sig_hash: hash_text(&format!("{}|{}", squash(signature), if exported { "export" } else { "" })),
            body_hash: hash_text(&squash(&self.text[n.byte_range()])),
        });
        Some(id)
    }
}

/// What a name stands for inside a function, before the module is asked.
enum Local<'t> {
    /// A parameter or a `let` whose name is the whole pattern: its type may be written.
    Variable(Node<'t>),
    /// Bound some other way (a pattern, a closure parameter, an item or a `use *` of the function).
    Opaque,
    /// A `use` inside the function.
    Path(Vec<String>),
}

/// Whether a pattern binds `name` (any name in it counts: a wider answer only gives fewer calls).
fn binds<'t>(pattern: Node<'t>, text: &str, name: &str) -> Option<Node<'t>> {
    if matches!(pattern.kind(), "identifier" | "shorthand_field_identifier") && &text[pattern.byte_range()] == name {
        return Some(pattern);
    }
    children(pattern).into_iter().find_map(|c| binds(c, text, name))
}

fn let_conditions<'t>(n: Node<'t>, out: &mut Vec<Node<'t>>) {
    if n.kind() == "let_condition" {
        out.push(n);
    }
    if matches!(n.kind(), "let_condition" | "let_chain" | "binary_expression" | "parenthesized_expression") {
        for c in children(n) {
            let_conditions(c, out);
        }
    }
}

/// The local `name` stands for where it is used (`at`), walking out of the blocks around.
fn local<'t>(at: Node<'t>, text: &str, name: &str) -> Option<Local<'t>> {
    let variable = |id: Node<'t>, whole: Option<Node<'t>>| {
        if whole == Some(id) && id.kind() == "identifier" {
            Local::Variable(id)
        } else {
            Local::Opaque
        }
    };
    let pos = at.start_byte();
    let mut inner = at;
    // Past the function that holds the use, the variables around are out of reach; its items are not.
    let mut outside = false;
    while let Some(n) = inner.parent() {
        match n.kind() {
            "block" => {
                if !outside {
                    let mut found = None;
                    for s in children(n).into_iter().filter(|s| s.kind() == "let_declaration" && s.end_byte() <= pos) {
                        if let Some(p) = s.child_by_field_name("pattern") {
                            if let Some(id) = binds(p, text, name) {
                                found = Some(variable(id, Some(p)));
                            }
                        }
                    }
                    if found.is_some() {
                        return found;
                    }
                }
                for s in children(n) {
                    match s.kind() {
                        "function_item" | "struct_item" | "enum_item" | "union_item" | "const_item" | "static_item"
                        | "mod_item" | "type_item" | "trait_item" | "macro_definition" => {
                            if s.child_by_field_name("name").is_some_and(|x| &text[x.byte_range()] == name) {
                                return Some(Local::Opaque);
                            }
                        }
                        "use_declaration" => {
                            let mut paths = Vec::new();
                            if let Some(arg) = s.child_by_field_name("argument") {
                                use_paths(arg, text, &[], &mut paths);
                            }
                            for (segs, given, glob) in paths {
                                if glob {
                                    return Some(Local::Opaque);
                                }
                                if given == name {
                                    return Some(Local::Path(segs));
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            "function_item" | "closure_expression" => {
                if !outside {
                    if let Some(params) = n.child_by_field_name("parameters") {
                        for p in children(params) {
                            let pattern =
                                if p.kind() == "parameter" { p.child_by_field_name("pattern") } else { Some(p) };
                            if let Some(id) = pattern.and_then(|pt| binds(pt, text, name)) {
                                return Some(if p.kind() == "parameter" {
                                    variable(id, pattern)
                                } else {
                                    Local::Opaque
                                });
                            }
                        }
                    }
                }
                if let Some(generics) = n.child_by_field_name("type_parameters") {
                    if binds_generic(generics, text, name) {
                        return Some(Local::Opaque);
                    }
                }
                if n.kind() == "function_item" {
                    outside = true;
                }
            }
            "match_arm" if !outside => {
                if n.child_by_field_name("pattern").and_then(|p| binds(p, text, name)).is_some() {
                    return Some(Local::Opaque);
                }
            }
            "if_expression" | "while_expression" if !outside => {
                let mut lets = Vec::new();
                if let Some(c) = n.child_by_field_name("condition") {
                    let_conditions(c, &mut lets);
                }
                let bound =
                    lets.iter().any(|l| l.child_by_field_name("pattern").and_then(|p| binds(p, text, name)).is_some());
                if bound {
                    return Some(Local::Opaque);
                }
            }
            "for_expression" if !outside => {
                if n.child_by_field_name("pattern").and_then(|p| binds(p, text, name)).is_some() {
                    return Some(Local::Opaque);
                }
            }
            "impl_item"
            | "trait_item"
            | "struct_item"
            | "enum_item"
            | "union_item"
            | "type_item"
            | "function_signature_item" => {
                if n.child_by_field_name("type_parameters").is_some_and(|g| binds_generic(g, text, name)) {
                    return Some(Local::Opaque);
                }
            }
            "macro_definition" | "macro_invocation" => return Some(Local::Opaque),
            _ => {}
        }
        inner = n;
    }
    None
}

fn binds_generic(generics: Node<'_>, text: &str, name: &str) -> bool {
    children(generics).into_iter().any(|g| {
        let id = g.child_by_field_name("name").unwrap_or(g);
        binds_type_name(id, text, name)
    })
}

fn binds_type_name(n: Node<'_>, text: &str, name: &str) -> bool {
    if matches!(n.kind(), "type_identifier" | "identifier") && &text[n.byte_range()] == name {
        return true;
    }
    // `T: Bound`: only the name before the bound.
    n.kind() != "trait_bounds" && children(n).into_iter().take(1).any(|c| binds_type_name(c, text, name))
}

/// Where a resolution happens: the file, its module, and the type `Self` stands for.
#[derive(Clone)]
struct Scope<'w> {
    file: &'w str,
    module: ModId,
    self_ty: Option<TypeId>,
}

impl World {
    fn src(&self, file: &str) -> &Source {
        &self.sources[file]
    }

    fn is_ancestor(&self, ancestor: ModId, of: ModId) -> bool {
        let mut m = Some(of);
        while let Some(x) = m {
            if x == ancestor {
                return true;
            }
            m = self.modules[x].parent;
        }
        false
    }

    /// The one item `name` is in module `m`, as seen from module `from`.
    fn member(&self, m: ModId, name: &str, ns: Ns, from: ModId, depth: usize) -> Option<Item> {
        if depth > 12 {
            return None;
        }
        let module = &self.modules[m];
        let open = m == from || self.is_ancestor(m, from);
        let map = if ns == Ns::Type { &module.types } else { &module.values };
        let mut found: Vec<Item> = Vec::new();
        let mut declared = false;
        if let Some(items) = map.get(name) {
            declared = true;
            found.extend(items.iter().filter(|(_, public)| *public || open).map(|(i, _)| *i));
        }
        if let Some(uses) = module.uses.get(name) {
            for u in uses.iter().filter(|u| u.public || open) {
                declared = true;
                if let Some(item) = self.path(m, &u.segs, ns, depth + 1) {
                    found.push(item);
                }
            }
        }
        if !declared {
            // Names brought whole: only modules of the repo can be asked.
            for g in module.globs.iter().filter(|g| g.public || open) {
                if let Some(Item::Mod(target)) = self.path(m, &g.segs, Ns::Type, depth + 1) {
                    if target != m {
                        found.extend(self.member(target, name, ns, m, depth + 1));
                    }
                }
            }
        }
        found.dedup();
        match found.as_slice() {
            [one] => Some(*one),
            _ => None,
        }
    }

    /// The item a path names from module `m`.
    fn path(&self, m: ModId, segs: &[String], ns: Ns, depth: usize) -> Option<Item> {
        if depth > 12 {
            return None;
        }
        let (first, rest) = segs.split_first()?;
        let last = rest.is_empty();
        let mut item = match first.as_str() {
            "crate" => Item::Mod(self.modules[m].root),
            "self" => Item::Mod(m),
            "super" => Item::Mod(self.modules[m].parent?),
            name => match self.member(m, name, if last { ns } else { Ns::Type }, m, depth + 1) {
                Some(item) => item,
                None => {
                    // Not a name of the module: a crate of the repo, when one alone has that name.
                    let declared = self.modules[m].types.contains_key(name) || self.modules[m].uses.contains_key(name);
                    match self.crates.get(name).map(Vec::as_slice) {
                        Some([lib]) if !declared && !(last && ns == Ns::Value) => Item::Mod(*lib),
                        _ => return None,
                    }
                }
            },
        };
        for (i, seg) in rest.iter().enumerate() {
            let last = i + 1 == rest.len();
            item = match item {
                Item::Mod(g) if seg == "super" => Item::Mod(self.modules[g].parent?),
                Item::Mod(g) if seg == "self" => Item::Mod(g),
                Item::Mod(g) => self.member(g, seg, if last { ns } else { Ns::Type }, m, depth + 1)?,
                Item::Type(t) if last && ns == Ns::Value => Item::Fn(self.associated(self.target(t, depth + 1)?, seg)?),
                _ => return None,
            };
        }
        Some(item)
    }

    /// The type behind a `type A = B;` (itself otherwise).
    fn target(&self, t: TypeId, depth: usize) -> Option<TypeId> {
        let def = &self.types[t];
        if !def.alias {
            return Some(t);
        }
        if depth > 12 {
            return None;
        }
        let src = self.src(&def.file);
        let item = src.tree.root_node().descendant_for_byte_range(def.at, def.at)?;
        let item = ancestor(item, "type_item")?;
        let scope = Scope { file: &def.file, module: def.module, self_ty: None };
        match self.type_of(&scope, item.child_by_field_name("type")?, depth + 1)? {
            Ty::Named(t) => Some(t),
            _ => None,
        }
    }

    /// The function `T::name` or the method `x.name()` of a type: the one its `impl` blocks give, or else the one
    /// of the only `impl Trait for T` that has it.
    fn associated(&self, t: TypeId, name: &str) -> Option<FnId> {
        let def = &self.types[t];
        let of_trait = def.by_trait.get(name).map_or(&[][..], Vec::as_slice);
        match def.inherent.get(name).map_or(&[][..], Vec::as_slice) {
            // A trait method that takes `self` by value is tried before an inherent one that takes `&self`: with
            // both, the call is not settled here.
            [one] if of_trait.is_empty() => Some(*one),
            [] => match of_trait {
                [one] if !def.by_macro && !def.by_argument.contains(name) => Some(*one),
                _ => None,
            },
            _ => None,
        }
    }

    /// The type a type expression stands for.
    fn type_of(&self, scope: &Scope<'_>, t: Node<'_>, depth: usize) -> Option<Ty> {
        if depth > 12 {
            return None;
        }
        let text: &str = &self.src(scope.file).text;
        match t.kind() {
            "reference_type" => self.type_of(scope, t.child_by_field_name("type")?, depth + 1),
            "generic_type" => {
                let base = t.child_by_field_name("type")?;
                let mut segs = Vec::new();
                if !path_segments(base, text, &mut segs) {
                    return None;
                }
                let name = segs.last()?.as_str();
                let wrapper = matches!(name, "Box" | "Rc" | "Arc" | "Option" | "Result");
                // A type of the repo named like one of these is itself.
                if wrapper && self.named(scope, base, &segs, depth).is_none() {
                    let args = children(t.child_by_field_name("type_arguments")?);
                    let inner = Box::new(self.type_of(scope, *args.first()?, depth + 1)?);
                    return Some(if matches!(name, "Option" | "Result") {
                        Ty::Fallible(inner)
                    } else {
                        Ty::Smart(inner)
                    });
                }
                self.named(scope, base, &segs, depth).map(Ty::Named)
            }
            "type_identifier" | "scoped_type_identifier" => {
                let mut segs = Vec::new();
                if !path_segments(t, text, &mut segs) {
                    return None;
                }
                self.named(scope, t, &segs, depth).map(Ty::Named)
            }
            _ => None,
        }
    }

    /// The type of the repo a type path names where it is written.
    fn named(&self, scope: &Scope<'_>, at: Node<'_>, segs: &[String], depth: usize) -> Option<TypeId> {
        let text: &str = &self.src(scope.file).text;
        if segs.len() == 1 {
            if segs[0] == "Self" {
                return scope.self_ty;
            }
            match local(at, text, &segs[0]) {
                Some(Local::Path(path)) => return self.type_item(scope.module, &path, depth),
                Some(_) => return None,
                None => {}
            }
        }
        self.type_item(scope.module, segs, depth)
    }

    fn type_item(&self, m: ModId, segs: &[String], depth: usize) -> Option<TypeId> {
        match self.path(m, segs, Ns::Type, depth + 1)? {
            Item::Type(t) => self.target(t, depth + 1),
            _ => None,
        }
    }

    /// The scope of the code at `n`: its module (inline ones too) and the type of the `impl` around.
    fn scope_at<'w>(&'w self, file: &'w str, file_module: ModId, n: Node<'_>) -> Scope<'w> {
        let at = n.start_byte();
        // The innermost inline module of this root around the place.
        let root = self.modules[file_module].root;
        let module = self
            .inline
            .get(file)
            .into_iter()
            .flatten()
            .filter(|(s, e, m)| *s <= at && at < *e && self.modules[*m].root == root)
            .min_by_key(|(s, e, _)| e - s)
            .map_or(file_module, |(_, _, m)| *m);
        let mut scope = Scope { file, module, self_ty: None };
        let mut p = n.parent();
        while let Some(x) = p {
            if x.kind() == "impl_item" {
                let bare = scope.clone();
                scope.self_ty = x.child_by_field_name("type").and_then(|t| match self.type_of(&bare, t, 0)? {
                    Ty::Named(t) => Some(t),
                    _ => None,
                });
                break;
            }
            if matches!(x.kind(), "trait_item" | "mod_item") {
                break;
            }
            p = x.parent();
        }
        scope
    }

    /// The function a call expression calls, and how it was found.
    fn callee(&self, scope: &Scope<'_>, call: Node<'_>, depth: usize) -> Option<(FnId, CallConfidence)> {
        if depth > 12 {
            return None;
        }
        let text: &str = &self.src(scope.file).text;
        let mut function = call.child_by_field_name("function")?;
        if function.kind() == "generic_function" {
            function = function.child_by_field_name("function")?;
        }
        match function.kind() {
            "identifier" | "scoped_identifier" => {
                let mut segs = Vec::new();
                if !path_segments(function, text, &mut segs) {
                    return None;
                }
                Some((self.function(scope, function, &segs, depth)?, CallConfidence::Syntactic))
            }
            "field_expression" => {
                let field = function.child_by_field_name("field")?;
                if field.kind() != "field_identifier" {
                    return None;
                }
                let receiver = self.expr_type(scope, function.child_by_field_name("value")?, depth + 1)?;
                Some((self.method(&receiver, &text[field.byte_range()])?, CallConfidence::Typed))
            }
            _ => None,
        }
    }

    /// The function a path expression names where it is written.
    fn function(&self, scope: &Scope<'_>, at: Node<'_>, segs: &[String], depth: usize) -> Option<FnId> {
        let text: &str = &self.src(scope.file).text;
        let mut segs = segs.to_vec();
        if segs.len() == 1 || segs[0] != "Self" {
            match local(at, text, &segs[0]) {
                Some(Local::Path(path)) => {
                    segs.splice(0..1, path);
                }
                Some(_) => return None,
                None => {}
            }
        }
        if segs[0] == "Self" {
            return match segs.as_slice() {
                [_, name] => self.associated(scope.self_ty?, name),
                _ => None,
            };
        }
        match self.path(scope.module, &segs, Ns::Value, depth + 1)? {
            Item::Fn(f) => Some(f),
            _ => None,
        }
    }

    /// The method `name` called on a value of type `ty`.
    fn method(&self, ty: &Ty, name: &str) -> Option<FnId> {
        match ty {
            Ty::Named(t) => self.associated(*t, name),
            Ty::Smart(inner) if !ON_THE_POINTER.contains(&name) => self.method(inner, name),
            _ => None,
        }
    }

    /// The type an expression has, when the code writes it.
    fn expr_type(&self, scope: &Scope<'_>, e: Node<'_>, depth: usize) -> Option<Ty> {
        if depth > 12 {
            return None;
        }
        let text: &str = &self.src(scope.file).text;
        match e.kind() {
            "self" => {
                // `self` of a method; a closure or nested function can't rebind it.
                scope.self_ty.map(Ty::Named)
            }
            "identifier" => match local(e, text, &text[e.byte_range()])? {
                Local::Variable(id) => self.declared_type(scope, id, depth + 1),
                _ => None,
            },
            "field_expression" => {
                let field = e.child_by_field_name("field")?;
                let owner = self.expr_type(scope, e.child_by_field_name("value")?, depth + 1)?;
                self.field_type(&owner, &text[field.byte_range()], depth + 1)
            }
            "call_expression" => {
                let function = e.child_by_field_name("function")?;
                // What `.unwrap()` and `.expect()` give of an `Option` or a `Result`; `.clone()` gives the same type.
                if function.kind() == "field_expression" {
                    let name = function.child_by_field_name("field").map(|f| &text[f.byte_range()]);
                    let receiver = self.expr_type(scope, function.child_by_field_name("value")?, depth + 1);
                    match (receiver, name) {
                        (Some(Ty::Fallible(inner)), Some("unwrap" | "expect" | "unwrap_or_default")) => {
                            return Some(*inner);
                        }
                        (Some(Ty::Fallible(_)), _) => return None,
                        (Some(ty), Some("clone")) if self.method(&ty, "clone").is_none() => return Some(ty),
                        _ => {}
                    }
                }
                let (f, _) = self.callee(scope, e, depth + 1)?;
                self.return_type(f, depth + 1)
            }
            "struct_expression" => {
                let name = e.child_by_field_name("name")?;
                let mut segs = Vec::new();
                if !path_segments(name, text, &mut segs) {
                    return None;
                }
                self.named(scope, name, &segs, depth).map(Ty::Named)
            }
            "try_expression" | "await_expression" | "reference_expression" | "parenthesized_expression" => {
                let inner = e.child_by_field_name("value").or_else(|| children(e).into_iter().next())?;
                let ty = self.expr_type(scope, inner, depth + 1)?;
                match (e.kind(), ty) {
                    ("try_expression", Ty::Fallible(inner)) => Some(*inner),
                    ("try_expression", _) => None,
                    (_, ty) => Some(ty),
                }
            }
            _ => None,
        }
    }

    /// The type written for a parameter or a `let` (`id` is its name where it is declared).
    fn declared_type(&self, scope: &Scope<'_>, id: Node<'_>, depth: usize) -> Option<Ty> {
        let decl = id.parent()?;
        match decl.kind() {
            "parameter" => self.type_of(scope, decl.child_by_field_name("type")?, depth),
            "let_declaration" => {
                if decl.child_by_field_name("alternative").is_some() {
                    return None;
                }
                match decl.child_by_field_name("type") {
                    Some(t) => self.type_of(scope, t, depth),
                    None => self.expr_type(scope, decl.child_by_field_name("value")?, depth),
                }
            }
            _ => None,
        }
    }

    /// The type a function says it returns, read where the function is written.
    fn return_type(&self, f: FnId, depth: usize) -> Option<Ty> {
        let def = &self.fns[f];
        let src = self.src(&def.file);
        let n = src.tree.root_node().descendant_for_byte_range(def.at, def.at)?;
        let item = ancestor(n, "function_item")?;
        let scope = Scope { file: &def.file, module: def.module, self_ty: def.owner };
        self.type_of(&scope, item.child_by_field_name("return_type")?, depth)
    }

    /// The type written for a field of a struct.
    fn field_type(&self, owner: &Ty, name: &str, depth: usize) -> Option<Ty> {
        let t = match owner {
            Ty::Named(t) => *t,
            Ty::Smart(inner) => return self.field_type(inner, name, depth),
            Ty::Fallible(_) => return None,
        };
        let def = &self.types[t];
        let src = self.src(&def.file);
        let n = src.tree.root_node().descendant_for_byte_range(def.at, def.at)?;
        let item = ancestor(n, "struct_item")?;
        let body = item.child_by_field_name("body")?;
        let field = children(body).into_iter().find(|f| {
            f.kind() == "field_declaration"
                && f.child_by_field_name("name").is_some_and(|x| &src.text[x.byte_range()] == name)
        })?;
        let scope = Scope { file: &def.file, module: def.module, self_ty: Some(t) };
        // A type parameter of the struct is not a type of the repo.
        let ty = field.child_by_field_name("type")?;
        self.type_of(&scope, ty, depth)
    }

    /// Every call expression of one file: `(byte of the called name, function called and confidence, if resolved)`.
    fn calls(&self, file: &str) -> Vec<(usize, Option<(FnId, CallConfidence)>)> {
        let Some(src) = self.sources.get(file) else { return Vec::new() };
        let mut out = Vec::new();
        let mut stack = vec![src.tree.root_node()];
        while let Some(n) = stack.pop() {
            if matches!(n.kind(), "macro_definition" | "macro_invocation" | "attribute_item") {
                continue;
            }
            let mut c = n.walk();
            stack.extend(n.children(&mut c));
            if n.kind() != "call_expression" {
                continue;
            }
            let Some(name) = called_name(n) else { continue };
            // Under every root that reaches the file, the call must be the same one.
            let mut found: Vec<Option<(FnId, CallConfidence)>> = Vec::new();
            for m in &src.modules {
                let scope = self.scope_at(file, *m, n);
                found.push(self.callee(&scope, n, 0));
            }
            let ids: HashSet<Option<&str>> = found.iter().map(|f| f.map(|(f, _)| self.fns[f].id.as_str())).collect();
            let one = if ids.len() == 1 { found.first().copied().flatten() } else { None };
            out.push((name.start_byte(), one.filter(|(f, _)| !self.fns[*f].id.is_empty())));
        }
        out.sort_by_key(|(at, _)| *at);
        out
    }

    /// The files a file's `mod` and `use` lines name, and the crates outside the repo.
    fn imports(&self, file: &str) -> Vec<ImportFact> {
        let Some(src) = self.sources.get(file) else { return Vec::new() };
        let mut out: Vec<ImportFact> = Vec::new();
        let mut add = |to: String| {
            if to != file && !out.iter().any(|i| i.to == to) {
                out.push(ImportFact { to, type_only: false });
            }
        };
        let Some(first) = src.modules.first() else { return out };
        let root = self.modules[*first].root;
        for (i, m) in self.modules.iter().enumerate().filter(|(_, m)| m.file == file && m.root == root) {
            // Child modules kept in other files.
            let mut kept: Vec<&str> = Vec::new();
            for (item, _) in m.types.values().flatten() {
                if let Item::Mod(child) = item {
                    kept.push(self.modules[*child].file.as_str());
                }
            }
            kept.sort_unstable();
            for child in kept {
                add(child.to_string());
            }
            let all = m.uses.values().flatten().map(|u| (u, false)).chain(m.globs.iter().map(|g| (g, true)));
            let mut named: Vec<(&Use, bool)> = all.collect();
            named.sort_by(|a, b| a.0.segs.cmp(&b.0.segs));
            for (u, glob) in named {
                let found = if glob {
                    self.path(i, &u.segs, Ns::Type, 0)
                } else {
                    self.path(i, &u.segs, Ns::Type, 0).or_else(|| self.path(i, &u.segs, Ns::Value, 0))
                };
                match found {
                    Some(Item::Mod(g)) => add(self.modules[g].file.clone()),
                    Some(Item::Fn(f)) => add(self.fns[f].file.clone()),
                    Some(Item::Type(t)) => add(self.types[t].file.clone()),
                    Some(Item::Other) => {
                        // A trait or a constant: the file of the module that has it.
                        if let Some(Item::Mod(g)) = self.path(i, &u.segs[..u.segs.len() - 1], Ns::Type, 0) {
                            add(self.modules[g].file.clone());
                        }
                    }
                    None => {
                        // `use ::krate::*` leaves no path to name.
                        let Some(first) = u.segs.first().map(String::as_str) else { continue };
                        let inside = matches!(first, "crate" | "self" | "super")
                            || m.types.contains_key(first)
                            || m.uses.contains_key(first)
                            || self.crates.contains_key(first);
                        if !inside {
                            add(format!("vendor:{first}"));
                        }
                    }
                }
            }
        }
        out
    }
}

/// The name a call expression calls by: the last name of a path, or the method.
fn called_name<'t>(call: Node<'t>) -> Option<Node<'t>> {
    let mut function = call.child_by_field_name("function")?;
    if function.kind() == "generic_function" {
        function = function.child_by_field_name("function")?;
    }
    match function.kind() {
        "identifier" => Some(function),
        "scoped_identifier" => function.child_by_field_name("name"),
        "field_expression" => function.child_by_field_name("field").filter(|f| f.kind() == "field_identifier"),
        _ => None,
    }
}

fn ancestor<'t>(n: Node<'t>, kind: &str) -> Option<Node<'t>> {
    let mut n = Some(n);
    while let Some(x) = n {
        if x.kind() == kind {
            return Some(x);
        }
        n = x.parent();
    }
    None
}

/// Every module, type and function of the Rust files in `texts`.
fn world(texts: &[(String, Rc<str>)]) -> World {
    let rust: Vec<&(String, Rc<str>)> = texts.iter().filter(|(p, _)| is_rust_file(p)).collect();
    let files: HashSet<&str> = rust.iter().map(|(p, _)| p.as_str()).collect();
    let world = World {
        sources: HashMap::new(),
        modules: Vec::new(),
        fns: Vec::new(),
        types: Vec::new(),
        crates: HashMap::new(),
        bins: Vec::new(),
        inline: HashMap::new(),
    };
    let mut b = Builder {
        world,
        texts: rust.iter().map(|(p, t)| (p.as_str(), t)).collect(),
        impls: Vec::new(),
        seen: HashSet::new(),
    };
    for krate in crates(texts, &files) {
        for root in &krate.roots {
            let m = b.new_module(root, None, None);
            if krate.lib.as_ref() == Some(root) {
                if let Some(name) = &krate.name {
                    b.world.crates.entry(name.clone()).or_default().push(m);
                }
            }
            b.read_file(root, m, dir_of(root).to_string());
        }
        b.world.bins.extend(krate.bins);
    }
    // Files no crate reaches: each starts a tree of its own, the ones that look like a root first.
    let mut rest: Vec<&str> = files.iter().copied().collect();
    rest.sort_by_key(|f| {
        let name = f.rsplit('/').next().unwrap_or(f);
        (!matches!(name, "lib.rs" | "main.rs" | "mod.rs"), f.matches('/').count(), *f)
    });
    for file in rest {
        if !b.world.sources.contains_key(file) {
            let m = b.new_module(file, None, None);
            let name = file.rsplit('/').next().unwrap_or(file);
            let dir = if matches!(name, "lib.rs" | "main.rs" | "mod.rs") {
                dir_of(file).to_string()
            } else {
                join(dir_of(file), name.trim_end_matches(".rs"))
            };
            b.read_file(file, m, dir);
        }
    }
    let Builder { mut world, impls, .. } = b;

    // Each `impl` gives its methods to the type it names, now that every module is known.
    let mut owned: Vec<(TypeId, Option<bool>, &Impl)> = Vec::new();
    for i in &impls {
        let Some(src) = world.sources.get(&i.file) else { continue };
        let found = src.tree.root_node().descendant_for_byte_range(i.at, i.at).and_then(|n| ancestor(n, "impl_item"));
        let Some(n) = found else { continue };
        let scope = Scope { file: &i.file, module: i.module, self_ty: None };
        let ty = n.child_by_field_name("type").and_then(|t| world.type_of(&scope, t, 0));
        if let Some(Ty::Named(t)) = ty {
            owned.push((t, n.child_by_field_name("trait").map(|tr| tr.kind() == "generic_type"), i));
        }
    }
    for (t, of, i) in owned {
        let of_trait = of.is_some();
        for (name, f) in &i.methods {
            if of == Some(true) {
                world.types[t].by_argument.insert(name.clone());
            }
            world.fns[*f].owner = Some(t);
            let id = world.fns[*f].id.clone();
            let def = &world.types[t];
            let list = if of_trait { def.by_trait.get(name) } else { def.inherent.get(name) };
            // The same block read under a second root is the same method.
            if list.is_some_and(|l| l.iter().any(|g| world.fns[*g].id == id)) {
                continue;
            }
            let def = &mut world.types[t];
            let map = if of_trait { &mut def.by_trait } else { &mut def.inherent };
            map.entry(name.clone()).or_default().push(*f);
        }
    }
    // Macros that write an `impl`, then the words they are given.
    let (mut writers, mut named) = (HashSet::new(), HashSet::new());
    for src in world.sources.values() {
        macros(src.tree.root_node(), &src.text, &mut |kind, name, words| {
            if kind == "macro_definition" && words.contains(&"impl") {
                writers.insert(name.to_string());
            }
        });
    }
    for src in world.sources.values() {
        macros(src.tree.root_node(), &src.text, &mut |_, name, words| {
            if words.contains(&"impl") || writers.contains(name) {
                named.extend(words.iter().map(|w| w.to_string()));
            }
        });
    }
    for t in &mut world.types {
        t.by_macro = named.contains(t.name.as_str());
    }
    world
}

/// Every macro definition and macro call under `n`: its kind, the macro's name and the words in it.
fn macros(n: Node<'_>, text: &str, f: &mut impl FnMut(&str, &str, &[&str])) {
    if matches!(n.kind(), "macro_definition" | "macro_invocation") {
        let field = if n.kind() == "macro_definition" { "name" } else { "macro" };
        let name = n.child_by_field_name(field).map_or("", |m| &text[m.byte_range()]);
        let words: Vec<&str> = WORD.find_iter(&text[n.byte_range()]).map(|m| m.as_str()).collect();
        f(n.kind(), name.rsplit("::").next().unwrap_or(name), &words);
        return;
    }
    let mut cursor = n.walk();
    for child in n.children(&mut cursor) {
        macros(child, text, f);
    }
}

/// The facts of every Rust file in `texts` (which also has the `Cargo.toml` files), resolved together.
pub(crate) fn rust_facts(texts: &[(String, Rc<str>)]) -> HashMap<String, FileFacts> {
    let rust: Vec<&(String, Rc<str>)> = texts.iter().filter(|(p, _)| is_rust_file(p)).collect();
    if rust.is_empty() {
        return HashMap::new();
    }
    let world = world(texts);
    let mut out = HashMap::new();
    for (path, text) in rust {
        let Some(src) = world.sources.get(path.as_str()) else {
            out.insert(path.clone(), FileFacts { hash: hash_text(text), ..FileFacts::empty(path) });
            continue;
        };
        let mut facts = FileFacts { hash: hash_text(text), ..FileFacts::empty(path) };
        facts.symbols = src.symbols.clone();
        facts.imports = world.imports(path);
        for (at, found) in world.calls(path) {
            let Some((f, confidence)) = found else { continue };
            let to = world.fns[f].id.clone();
            let from = facts
                .symbols
                .iter()
                .filter(|s| s.span.start <= at && at < s.span.end && s.kind != SymbolKind::Type)
                .min_by_key(|s| s.span.end - s.span.start)
                .map_or(path.clone(), |s| s.id.clone());
            if from == to {
                continue;
            }
            match facts.calls.iter_mut().find(|c| c.from == from && c.to == to) {
                Some(c) => c.count += 1,
                None => facts.calls.push(CallFact { from, to, confidence, count: 1 }),
            }
        }
        // Requests sent with reqwest or ureq, each from the innermost function around.
        for (at, mut request) in world.requests(path) {
            request.from = facts
                .symbols
                .iter()
                .filter(|s| s.span.start <= at && at < s.span.end && s.kind != SymbolKind::Type)
                .min_by_key(|s| s.span.end - s.span.start)
                .map_or(path.clone(), |s| s.id.clone());
            if !facts.requests.contains(&request) {
                facts.requests.push(request);
            }
        }
        for (name, file) in world.bins.iter().filter(|(_, f)| f == path) {
            if let Some(main) = facts.symbols.iter().find(|s| s.name == "main" && s.kind == SymbolKind::Function) {
                facts.entries.push(EntryFact {
                    id: format!("entry:main:{name}"),
                    kind: EntryKind::Main,
                    file: file.clone(),
                    symbol: Some(main.id.clone()),
                    label: name.clone(),
                });
            }
        }
        out.insert(path.clone(), facts);
    }
    // A route is a fact of its handler's file (of the file that registers it when no function is named).
    for (file, method, path, handler) in world.routes() {
        let handler = handler.map(|f| (world.fns[f].file.clone(), world.fns[f].id.clone()));
        let (file, handler) = match handler {
            Some((file, id)) => (file, Some(id)),
            None => (file, None),
        };
        let Some(facts) = out.get_mut(&file) else { continue };
        let route = crate::routes::route_fact(&method, &path, &file, handler);
        if facts.routes.iter().any(|r| r.id == route.id && r.handler == route.handler) {
            continue;
        }
        let label = format!("{} {}", route.method, route.path);
        facts.entries.push(EntryFact {
            id: format!("entry:route:{label}"),
            kind: EntryKind::Route,
            file: file.clone(),
            symbol: route.handler.clone(),
            label,
        });
        facts.routes.push(route);
    }
    out
}

/// Every call expression of the Rust files in `texts`, for measuring: `(file, byte of the called name, symbol id
/// called if resolved)`.
pub fn rust_call_sites(texts: &[(String, Rc<str>)]) -> Vec<(String, usize, Option<String>)> {
    let world = world(texts);
    let mut files: Vec<&String> = world.sources.keys().collect();
    files.sort();
    let mut out = Vec::new();
    for file in files {
        for (at, found) in world.calls(file) {
            out.push((file.clone(), at, found.map(|(f, _)| world.fns[f].id.clone())));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn use_trees() {
        let text = "use a::b::{c, d as e, f::*, self};\nuse crate::x;\nuse super::*;\n";
        let tree = parse(text).unwrap();
        let mut out = Vec::new();
        for n in children(tree.root_node()) {
            use_paths(n.child_by_field_name("argument").unwrap(), text, &[], &mut out);
        }
        let got: Vec<(String, &str, bool)> = out.iter().map(|(s, n, g)| (s.join("::"), n.as_str(), *g)).collect();
        assert_eq!(
            got,
            [
                ("a::b::c".to_string(), "c", false),
                ("a::b::d".to_string(), "e", false),
                ("a::b::f".to_string(), "", true),
                ("a::b".to_string(), "b", false),
                ("crate::x".to_string(), "x", false),
                ("super".to_string(), "", true),
            ]
        );
    }
}
