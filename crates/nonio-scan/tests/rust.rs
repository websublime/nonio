//! Rust (D38): a shop in two crates, with the names Rust lets a reader confuse. Every call the scanner gives must
//! be one rust-analyzer also resolves (the list below was checked against its index of the fixture), and the
//! decoys must give nothing:
//!
//! - functions of the same name in other modules and in the other crate (`validate`, `record`, `save`, `charge`);
//! - a parameter named like the alias of a crate (`pay.charge` on a `&Gateway`);
//! - a local and a struct field named like functions (`validate`, `hook`);
//! - functions named like methods of other types (`exec`, `len` next to `self.seen.len()`);
//! - a trait object (`self.mailer.send`), with two types that implement the trait;
//! - a type parameter named like a type of the crate, on a function and on a struct (`Repo`);
//! - a variable bound by a pattern (`if let Some(repo) = …`);
//! - a function with one definition per operating system (`open_status`);
//! - an inherent method taking `&self` next to a trait method of the same name taking `self` (`r.take()`).

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use nonio_facts::{settle_calls, symbol_names, EntryKind, Extractor, FileFacts, RepoView, SymbolKind};
use nonio_scan::{graph_facts, Scanner};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rust-shop")
}

struct Disk(PathBuf);

impl RepoView for Disk {
    fn exists(&self, path: &str) -> bool {
        self.0.join(path).is_file()
    }
    fn text(&self, path: &str) -> Option<Rc<str>> {
        fs::read_to_string(self.0.join(path)).ok().map(Rc::from)
    }
}

fn files(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                if e.file_name() != "target" {
                    stack.push(p);
                }
            } else {
                out.push(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}

fn scan() -> HashMap<String, FileFacts> {
    let root = root();
    let all = files(&root);
    let scanner = Scanner::new(&root, all.iter().cloned());
    let repo = Disk(root.clone());
    all.iter()
        .filter(|f| f.ends_with(".rs"))
        .filter_map(|f| {
            let text = fs::read_to_string(root.join(f)).ok()?;
            Some((f.clone(), scanner.extract(&repo, f, &text)?))
        })
        .collect()
}

const EXPECTED: [(&str, &str); 22] = [
    ("pay/src/lib.rs#charge", "pay/src/lib.rs#validate"),
    ("pay/src/lib.rs#Gateway.charge", "pay/src/lib.rs#charge"),
    ("shop/src/audit.rs#Log.record", "shop/src/audit.rs#save"),
    // Through `use super::*` of the test module.
    ("shop/src/audit.rs#tests.records", "shop/src/audit.rs#save"),
    // `Repo` and `Service` come through `pub use` of `orders`.
    ("shop/src/main.rs#main", "shop/src/orders/repo.rs#Repo.new"),
    ("shop/src/main.rs#main", "shop/src/orders/service.rs#Service.new"),
    ("shop/src/main.rs#main", "shop/src/notify.rs#Smtp.new"),
    ("shop/src/main.rs#main", "shop/src/main.rs#run"),
    ("shop/src/main.rs#main", "shop/src/status.rs#current"),
    ("shop/src/main.rs#run", "shop/src/orders/service.rs#Service.create"),
    ("shop/src/notify.rs#Smtp.send", "shop/src/notify.rs#dial"),
    ("shop/src/orders/repo.rs#Repo.save", "shop/src/orders/repo.rs#Db.exec"),
    ("shop/src/orders/service.rs#Service.create", "shop/src/orders/validate.rs#validate"),
    ("shop/src/orders/service.rs#Service.create", "shop/src/orders/repo.rs#Repo.save"),
    ("shop/src/orders/service.rs#Service.create", "shop/src/orders/service.rs#Service.record"),
    // The other crate, under its alias.
    ("shop/src/orders/service.rs#Service.create", "pay/src/lib.rs#charge"),
    // A field of a concrete type: the method of its one `impl Mailer for Smtp`.
    ("shop/src/orders/service.rs#Service.create", "shop/src/notify.rs#Smtp.send"),
    // Through `Arc<Log>`.
    ("shop/src/orders/service.rs#Service.record", "shop/src/audit.rs#Log.record"),
    ("shop/src/orders/service.rs#Service.refund", "pay/src/lib.rs#Gateway.charge"),
    ("shop/src/orders/service.rs#Service.reload", "shop/src/orders/repo.rs#Repo.new"),
    ("shop/src/orders/service.rs#Service.reload", "shop/src/orders/repo.rs#Repo.find"),
    ("shop/src/orders/validate.rs#validate", "shop/src/orders/mod.rs#Order.valid"),
];

#[test]
fn every_call_is_one_rust_analyzer_makes() {
    let facts = scan();
    let names = symbol_names(&facts);
    let got: BTreeSet<(String, String)> =
        facts.values().flat_map(|f| settle_calls(&f.calls, |p| names.get(p))).map(|c| (c.from, c.to)).collect();
    let expected: BTreeSet<(String, String)> = EXPECTED.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    let wrong: Vec<_> = got.difference(&expected).collect();
    let missing: Vec<_> = expected.difference(&got).collect();
    assert!(wrong.is_empty(), "wrong: {wrong:#?}");
    assert!(missing.is_empty(), "missing: {missing:#?}");
}

#[test]
fn imports_follow_mod_and_use_to_the_file() {
    let facts = scan();
    let imports = |f: &str| -> Vec<String> { facts[f].imports.iter().map(|i| i.to.clone()).collect() };
    assert_eq!(
        imports("shop/src/orders/service.rs"),
        [
            "shop/src/audit.rs",
            "shop/src/notify.rs",
            "pay/src/lib.rs",
            "vendor:std",
            "shop/src/orders/mod.rs",
            "shop/src/orders/repo.rs",
            "shop/src/orders/validate.rs"
        ]
    );
    // `mod x;` names the file of the module; `use orders::{Repo, Service}` the files that define them.
    assert_eq!(
        imports("shop/src/main.rs"),
        [
            "shop/src/audit.rs",
            "shop/src/notify.rs",
            "shop/src/orders/mod.rs",
            "shop/src/status.rs",
            "shop/src/orders/repo.rs",
            "shop/src/orders/service.rs"
        ]
    );
}

#[test]
fn symbols_and_the_entry() {
    let facts = scan();
    let names: Vec<(&str, SymbolKind, bool)> =
        facts["shop/src/notify.rs"].symbols.iter().map(|s| (s.name.as_str(), s.kind, s.exported)).collect();
    assert_eq!(
        names,
        vec![
            ("Mailer", SymbolKind::Class, true),
            ("Mailer.send", SymbolKind::Method, true),
            ("Smtp", SymbolKind::Class, true),
            ("Smtp.host", SymbolKind::Property, false),
            ("Smtp.new", SymbolKind::Method, true),
            // The method of `impl Mailer for Smtp`.
            ("Smtp.send", SymbolKind::Method, true),
            ("Sms", SymbolKind::Class, true),
            ("Sms.send", SymbolKind::Method, true),
            ("dial", SymbolKind::Function, false),
        ]
    );
    let audit = &facts["shop/src/audit.rs"];
    let test = audit.symbols.iter().find(|s| s.name == "tests.records").unwrap();
    assert_eq!(test.parent.as_deref(), Some("shop/src/audit.rs#tests"));
    for s in &audit.symbols {
        let text = fs::read_to_string(root().join("shop/src/audit.rs")).unwrap();
        assert!(text[s.span.start..s.span.end].contains(s.name.rsplit('.').next().unwrap()), "{}", s.name);
    }
    let main = &facts["shop/src/main.rs"];
    assert_eq!(main.entries.len(), 1);
    assert_eq!(main.entries[0].id, "entry:main:shop");
    assert_eq!(main.entries[0].kind, EntryKind::Main);
    assert_eq!(main.entries[0].symbol.as_deref(), Some("shop/src/main.rs#main"));
    assert!(facts["pay/src/lib.rs"].entries.is_empty());
}

fn texts(files: &[(&str, &str)]) -> Vec<(String, Rc<str>)> {
    files.iter().map(|(p, t)| (p.to_string(), Rc::from(*t))).collect()
}

fn calls(files: &[(&str, &str)], of: &str) -> Vec<(String, String)> {
    let facts = graph_facts(&texts(files));
    facts[of].calls.iter().map(|c| (c.from.clone(), c.to.clone())).collect()
}

const CRATE: (&str, &str) = ("Cargo.toml", "[package]\nname = \"m\"\n");

#[test]
fn every_kind_of_local_hides_a_path() {
    // `check` is a function of the module and `b` a module; each function below binds one of the two names in
    // another way, and calls through it.
    let main = r#"
mod b;
use b::R;

fn check() {}

fn plain() { check(); b::run(); }
fn let_closure() { let check = || {}; check(); }
fn param(check: fn(), b: R) { check(); b.run(); }
fn closure_param() { let _ = |check: fn()| { check(); }; let _ = |b| { let b: Vec<u8> = b; b.run(); }; }
fn if_let(x: Option<fn()>, y: Option<Q>) { if let Some(check) = x { check(); } if let Some(b) = y { b.run(); } }
fn while_let(mut x: Option<fn()>) { while let Some(check) = x.take() { check(); } }
fn matched(x: Option<fn()>, y: Result<Q, Q>) { match x { Some(check) => check(), None => {} } match y { Ok(b) | Err(b) => b.run() } }
fn for_loop(fs: Vec<fn()>, qs: Vec<Q>) { for check in fs { check(); } for b in qs { b.run(); } }
fn tuple(t: (fn(), Q)) { let (check, b) = t; check(); b.run(); }
fn fields(s: S) { let S { check, b } = s; check(); b.run(); }
fn let_else(x: Option<fn()>) { let Some(check) = x else { return; }; check(); }
fn inner_fn() { fn check() {} check(); }
fn inner_use() { use b::other as check; check(); }
fn inner_glob() { use b::hidden::*; check(); }
fn generic<R: Runs>(r: R) { r.run(); }
struct Q;
impl Q { fn run(&self) {} }
trait Runs { fn run(&self); }
struct S { check: fn(), b: Q }
impl S { fn call(&self) { (self.check)(); } }
fn main() { plain(); }
"#;
    let b = "pub fn run() {}\npub fn other() {}\npub struct R;\nimpl R { pub fn run(&self) {} }\npub mod hidden { pub fn check() {} }\n";
    let got = calls(&[CRATE, ("src/main.rs", main), ("src/b.rs", b)], "src/main.rs");
    let named: Vec<(&str, &str)> = got.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    assert_eq!(
        named,
        [
            ("src/main.rs#plain", "src/main.rs#check"),
            ("src/main.rs#plain", "src/b.rs#run"),
            // The parameter `b` has the type `R` written.
            ("src/main.rs#param", "src/b.rs#R.run"),
            // Bound by patterns: the types are `Q`, which the code doesn't write there.
            ("src/main.rs#inner_use", "src/b.rs#other"),
            ("src/main.rs#main", "src/main.rs#plain"),
        ]
    );
}

#[test]
fn paths_follow_uses_reexports_and_globs() {
    let files = [
        CRATE,
        (
            "src/lib.rs",
            "pub mod a;\npub mod b;\npub use a::deep::f as g;\nuse b::*;\n\n\
             pub fn top() { g(); a::f(); self::a::deep::f(); from_b(); crate::b::from_b(); }\n",
        ),
        ("src/a/mod.rs", "pub mod deep;\npub fn f() {}\npub fn up() { super::top(); deep::f(); }\n"),
        ("src/a/deep.rs", "pub fn f() {}\npub fn back() { super::f(); super::super::top(); crate::g(); }\n"),
        ("src/b.rs", "pub fn from_b() {}\nfn private() {}\npub fn own() { private(); }\n"),
        ("tests/it.rs", "use m::a::deep;\nuse m::g;\n\n#[test]\nfn t() { deep::f(); g(); m::top(); }\n"),
    ];
    let named =
        |of: &str| -> Vec<String> { calls(&files, of).into_iter().map(|(a, b)| format!("{a} -> {b}")).collect() };
    assert_eq!(
        named("src/lib.rs"),
        ["src/lib.rs#top -> src/a/deep.rs#f", "src/lib.rs#top -> src/a/mod.rs#f", "src/lib.rs#top -> src/b.rs#from_b",]
    );
    assert_eq!(named("src/a/mod.rs"), ["src/a/mod.rs#up -> src/lib.rs#top", "src/a/mod.rs#up -> src/a/deep.rs#f"]);
    assert_eq!(
        named("src/a/deep.rs"),
        [
            "src/a/deep.rs#back -> src/a/mod.rs#f",
            "src/a/deep.rs#back -> src/lib.rs#top",
            "src/a/deep.rs#back -> src/a/deep.rs#f"
        ]
    );
    // An integration test reaches the crate by its name.
    assert_eq!(named("tests/it.rs"), ["tests/it.rs#t -> src/a/deep.rs#f", "tests/it.rs#t -> src/lib.rs#top"]);
}

#[test]
fn values_take_the_type_the_code_writes() {
    let lib = r#"
use std::rc::Rc;
use std::sync::Arc;

pub struct T { next: Option<Box<T>>, shared: Arc<T>, own: Rc<U> }
pub struct U;
impl U { pub fn go(&self) {} }
impl T {
    pub fn new() -> Self { todo!() }
    pub fn make() -> Result<T, String> { todo!() }
    pub fn maybe() -> Option<T> { None }
    pub fn go(&self) {}
    pub fn clone(&self) -> U { U }
    pub fn me(&self) -> &T { self }
}
pub async fn fetch() -> T { T::new() }

pub async fn all() -> Result<(), String> {
    let a = T::new();
    a.go();
    let b: T = T::new();
    b.go();
    let c = T::make()?;
    c.go();
    let d = T::maybe().unwrap();
    d.go();
    let e = fetch().await;
    e.go();
    let f = &a;
    f.go();
    a.me().go();
    a.shared.go();
    a.own.go();
    // `Arc::clone`, not `T::clone`: still an `Arc<T>`.
    let g = a.shared.clone();
    g.go();
    // `T::clone` gives a `U`.
    let h = a.clone();
    h.go();
    // An `Option` has no `go`.
    let i = T::maybe();
    i.go();
    Ok(())
}
"#;
    let facts = graph_facts(&texts(&[CRATE, ("src/lib.rs", lib)]));
    let count =
        |to: &str| facts["src/lib.rs"].calls.iter().find(|c| c.from == "src/lib.rs#all" && c.to == to).map(|c| c.count);
    // `a`, `b`, `c`, `d`, `e`, `f`, `a.me()`, `a.shared` and `g`.
    assert_eq!(count("src/lib.rs#T.go"), Some(9));
    // `a.own` and `h`.
    assert_eq!(count("src/lib.rs#U.go"), Some(2));
}

#[test]
fn a_trait_method_links_only_when_no_other_impl_can_be_meant() {
    let lib = r#"
pub trait Area { fn area(&self) -> u32; }
pub trait Scale { fn scale(&self) -> u32; }

pub struct Square;
impl Area for Square { fn area(&self) -> u32 { 1 } }

// `From` takes a type argument: `Body` may implement it again (the macro below does), and the standard library
// implements `From<T> for T`, so the argument of the call chooses.
pub struct Body;
impl From<()> for Body { fn from(_: ()) -> Self { Body } }
macro_rules! body_from {
    ($ty:ty) => { impl From<$ty> for Body { fn from(_: $ty) -> Self { Body } } };
}
body_from!(String);

// A macro writes impls for `Circle`: there may be more than the file shows.
pub struct Circle;
impl Scale for Circle { fn scale(&self) -> u32 { 2 } }
macro_rules! shapes {
    ($($t:ty),*) => { $(impl Area for $t { fn area(&self) -> u32 { 0 } })* };
}
shapes!(Circle);

pub fn all(s: Square, c: Circle) {
    s.area();
    Square::area(&s);
    let _ = Body::from(String::new());
    let _ = Body::from(());
    c.scale();
    c.area();
}
"#;
    let got: Vec<_> =
        calls(&[CRATE, ("src/lib.rs", lib)], "src/lib.rs").into_iter().filter(|c| c.0 == "src/lib.rs#all").collect();
    assert_eq!(got, vec![("src/lib.rs#all".to_string(), "src/lib.rs#Square.area".to_string())]);
}

#[test]
fn a_glob_of_an_external_crate_written_from_the_root() {
    // `use ::krate::*` has no first name to look up.
    let texts: Vec<(String, std::rc::Rc<str>)> = [
        ("Cargo.toml", "[package]\nname = \"shop\"\n"),
        ("src/lib.rs", "pub use ::insta::*;\nuse ::serde::Serialize;\n\npub fn f() {}\n"),
    ]
    .iter()
    .map(|(p, t)| (p.to_string(), std::rc::Rc::from(*t)))
    .collect();
    let facts = nonio_scan::graph_facts(&texts);
    assert!(facts["src/lib.rs"].symbols.iter().any(|s| s.name == "f"));
}
