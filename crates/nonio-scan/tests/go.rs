//! Go (D38): a small shop in four packages, with the names Go lets a reader confuse. Every call the scanner
//! gives must be one the Go type checker also resolves (the list below is its output for the fixture, without the
//! one call the scanner leaves out on purpose), and the decoys must give nothing:
//!
//! - two packages named `billing` (`internal/billing` and `pkg/billing`, the second imported as `pay`);
//! - a vendor package named like a directory of the repo (`github.com/acme/orders`);
//! - a parameter named like an imported package (`billing.Charge` on a `Gateway`);
//! - a local and a struct field named like package functions (`validate`, `hook`);
//! - package functions named like methods of a vendor type (`Exec`, `Close` next to `r.db.Exec`);
//! - methods and functions of the same name in other packages (`Save`, `Find`, `Record`, `validate`);
//! - a method of an interface (`s.mailer.Send`), with two types that implement it;
//! - a function with one definition per operating system (`openStatus`);
//! - an external test package with its own `validate`;
//! - a type parameter named like a type of the package.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use nonio_facts::{settle_calls, symbol_names, EntryKind, Extractor, FileFacts, RepoView, SymbolKind};
use nonio_scan::{graph_facts, Scanner};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go-shop")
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
                stack.push(p);
            } else {
                out.push(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}

fn scan() -> std::collections::HashMap<String, FileFacts> {
    let root = root();
    let all = files(&root);
    let scanner = Scanner::new(&root, all.iter().cloned());
    let repo = Disk(root.clone());
    all.iter()
        .filter_map(|f| {
            let text = fs::read_to_string(root.join(f)).ok()?;
            Some((f.clone(), scanner.extract(&repo, f, &text)?))
        })
        .collect()
}

/// What `go/types` resolves in the fixture, less `Handler.Post -> openStatus` (two definitions, one per
/// operating system).
const EXPECTED: [(&str, &str); 24] = [
    ("cmd/server/main.go#main", "cmd/server/main.go#banner"),
    ("cmd/server/main.go#main", "cmd/server/main.go#run"),
    ("cmd/server/main.go#main", "internal/notify/mailer.go#NewSMTP"),
    ("cmd/server/main.go#main", "internal/orders/repo.go#NewRepo"),
    ("cmd/server/main.go#main", "internal/orders/service.go#NewService"),
    ("cmd/server/main.go#run", "internal/orders/service.go#Service.Create"),
    ("internal/audit/log.go#Log.Record", "internal/audit/log.go#Save"),
    ("internal/billing/billing.go#Charge", "internal/billing/billing.go#validate"),
    // `n := n.Next()`: the `n` it reads is the parameter.
    ("internal/billing/generic.go#walk", "internal/billing/generic.go#node.Next"),
    ("internal/notify/mailer.go#SMTP.Send", "internal/notify/mailer.go#dial"),
    ("internal/orders/handler.go#Handler.Post", "internal/orders/service.go#Service.Create"),
    ("internal/orders/handler.go#Handler.Post", "pkg/billing/billing.go#Charge"),
    ("internal/orders/orders_test.go#TestCreate", "internal/orders/orders_test.go#validate"),
    ("internal/orders/orders_test.go#TestCreate", "internal/orders/repo.go#NewRepo"),
    ("internal/orders/orders_test.go#validate", "internal/orders/order.go#Order.Valid"),
    ("internal/orders/service.go#Service.Audit", "internal/audit/log.go#Log.Record"),
    ("internal/orders/service.go#Service.Create", "internal/billing/billing.go#Charge"),
    ("internal/orders/service.go#Service.Create", "internal/orders/repo.go#Repo.Save"),
    ("internal/orders/service.go#Service.Create", "internal/orders/service.go#Service.record"),
    ("internal/orders/service.go#Service.Create", "internal/orders/validate.go#validate"),
    ("internal/orders/service.go#Service.Reload", "internal/orders/repo.go#NewRepo"),
    ("internal/orders/service.go#Service.Reload", "internal/orders/repo.go#Repo.Find"),
    ("internal/orders/service.go#Service.record", "internal/audit/log.go#Log.Record"),
    ("internal/orders/validate.go#validate", "internal/orders/order.go#Order.Valid"),
];

#[test]
fn every_call_is_one_the_type_checker_makes() {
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
fn imports_are_the_files_of_the_package_the_path_names() {
    let facts = scan();
    let imports = |f: &str| -> Vec<String> { facts[f].imports.iter().map(|i| i.to.clone()).collect() };
    // The alias `pay` is pkg/billing, not internal/billing; a test file is not part of what an import gives.
    assert_eq!(imports("internal/orders/handler.go"), ["vendor:net/http", "pkg/billing/billing.go"]);
    assert_eq!(
        imports("internal/orders/service.go"),
        [
            "internal/audit/log.go",
            "internal/billing/billing.go",
            "internal/billing/generic.go",
            "internal/notify/mailer.go"
        ]
    );
    // A path no module of the repo has is a vendor package, whatever its last name.
    assert_eq!(imports("internal/billing/generic.go"), ["vendor:github.com/acme/orders"]);
    let main = imports("cmd/server/main.go");
    assert!(main.contains(&"internal/orders/service.go".to_string()), "{main:?}");
    assert!(!main.iter().any(|i| i.ends_with("_test.go")), "{main:?}");
}

#[test]
fn symbols_and_the_entry() {
    let facts = scan();
    let f = &facts["internal/orders/repo.go"];
    let names: Vec<(&str, SymbolKind, bool)> =
        f.symbols.iter().map(|s| (s.name.as_str(), s.kind, s.exported)).collect();
    assert_eq!(
        names,
        vec![
            ("Repo", SymbolKind::Class, true),
            ("NewRepo", SymbolKind::Function, true),
            ("Repo.Save", SymbolKind::Method, true),
            ("Repo.Find", SymbolKind::Method, true),
            ("Exec", SymbolKind::Function, true),
            ("Close", SymbolKind::Function, true),
        ]
    );
    let unexported = facts["internal/orders/validate.go"].symbols.iter().find(|s| s.name == "validate").unwrap();
    assert!(!unexported.exported);

    let main = &facts["cmd/server/main.go"];
    assert_eq!(main.entries.len(), 1);
    assert_eq!(main.entries[0].id, "entry:main:cmd/server");
    assert_eq!(main.entries[0].kind, EntryKind::Main);
    assert_eq!(main.entries[0].symbol.as_deref(), Some("cmd/server/main.go#main"));
    // `main` of another package is not where a program starts.
    assert!(facts["internal/orders/service.go"].entries.is_empty());
}

fn texts(files: &[(&str, &str)]) -> Vec<(String, Rc<str>)> {
    files.iter().map(|(p, t)| (p.to_string(), Rc::from(*t))).collect()
}

fn calls(files: &[(&str, &str)], of: &str) -> Vec<(String, String)> {
    let facts = graph_facts(&texts(files));
    facts[of].calls.iter().map(|c| (c.from.clone(), c.to.clone())).collect()
}

#[test]
fn without_a_go_mod_only_the_package_itself_resolves() {
    let got = calls(
        &[
            ("a/a.go", "package a\n\nimport \"example.com/x/b\"\n\nfunc A() { b.B(); local() }\n\nfunc local() {}\n"),
            ("b/b.go", "package b\n\nfunc B() {}\n"),
        ],
        "a/a.go",
    );
    assert_eq!(got, [("a/a.go#A".to_string(), "a/a.go#local".to_string())]);
}

#[test]
fn the_longest_module_owns_a_path() {
    let files = [
        ("go.mod", "module example.com/mono\n"),
        ("tools/go.mod", "module example.com/mono/tools\n"),
        ("tools/gen/gen.go", "package gen\n\nfunc Run() {}\n"),
        ("gen/gen.go", "package gen\n\nfunc Run() {}\n"),
        (
            "main.go",
            "package main\n\nimport (\n\t\"example.com/mono/gen\"\n\ttool \"example.com/mono/tools/gen\"\n)\n\nfunc main() { gen.Run(); tool.Run() }\n",
        ),
    ];
    let got = calls(&files, "main.go");
    assert_eq!(
        got,
        [
            ("main.go#main".to_string(), "gen/gen.go#Run".to_string()),
            ("main.go#main".to_string(), "tools/gen/gen.go#Run".to_string())
        ]
    );
}

#[test]
fn a_method_of_the_type_comes_before_one_it_embeds() {
    let files = [
        ("go.mod", "module example.com/m\n"),
        (
            "m.go",
            "package m\n\nimport \"context\"\n\ntype Base struct{}\n\nfunc (Base) Run() {}\n\nfunc (Base) Stop() {}\n\n\
             type Ctx struct {\n\tcontext.Context\n\tBase\n}\n\nfunc (c Ctx) Run() {}\n\n\
             func use(c Ctx) {\n\tc.Run()\n\tc.Stop()\n\tc.Done()\n}\n",
        ),
    ];
    // `Run` is Ctx's own. `Stop` could also come from the vendor type embedded beside Base, so it gives nothing.
    assert_eq!(calls(&files, "m.go"), [("m.go#use".to_string(), "m.go#Ctx.Run".to_string())]);
}

#[test]
fn locals_take_the_type_the_code_writes() {
    let files = [
        ("go.mod", "module example.com/m\n"),
        (
            "m.go",
            "package m\n\ntype T struct{ next *T }\n\nfunc (t *T) Do() {}\n\nfunc New() (*T, error) { return &T{}, nil }\n\n\
             func one() *T { return nil }\n\n\
             func use(x interface{}) {\n\ta := &T{}\n\ta.Do()\n\tvar b T\n\tb.Do()\n\tc, err := New()\n\t_ = err\n\tc.Do()\n\
             \td := new(T)\n\td.Do()\n\te, ok := x.(*T)\n\t_ = ok\n\te.Do()\n\tone().Do()\n\ta.next.Do()\n\
             \tfor _, f := range []*T{} {\n\t\tf.Do()\n\t}\n}\n",
        ),
    ];
    let got = calls(&files, "m.go");
    // `a`, `b`, `c`, `d`, `e`, `one()` and `a.next`: seven calls of `Do`; the range variable gives none.
    assert_eq!(got.iter().filter(|(_, to)| to == "m.go#T.Do").count(), 1, "{got:?}");
    let facts = graph_facts(&texts(&files));
    let count = facts["m.go"].calls.iter().find(|c| c.to == "m.go#T.Do").map(|c| c.count);
    assert_eq!(count, Some(7));
}

#[test]
fn every_kind_of_local_hides_a_package_name() {
    // `check` is a function of the package and `b` an imported package; each function below binds one of the two
    // names in another way, and calls through it.
    let files = [
        ("go.mod", "module example.com/m\n"),
        ("b/b.go", "package b\n\nfunc Run() {}\n"),
        (
            "m.go",
            "package m\n\nimport \"example.com/m/b\"\n\ntype R struct{}\n\nfunc (R) Run() {}\n\nfunc check() {}\n\n\
             func short() {\n\tcheck := func() {}\n\tcheck()\n\tb := R{}\n\tb.Run()\n}\n\n\
             func declared() {\n\tvar check = func() {}\n\tcheck()\n\tvar b R\n\tb.Run()\n}\n\n\
             func ranged(fs []func(), rs []R) {\n\tfor _, check := range fs {\n\t\tcheck()\n\t}\n\tfor _, b := range rs {\n\t\tb.Run()\n\t}\n}\n\n\
             func named() (check func(), b R) {\n\tcheck()\n\tb.Run()\n\treturn\n}\n\n\
             func literal() {\n\t_ = func(check func(), b R) {\n\t\tcheck()\n\t\tb.Run()\n\t}\n}\n\n\
             func switched(x interface{}) {\n\tswitch b := x.(type) {\n\tcase R:\n\t\tb.Run()\n\t}\n}\n\n\
             func received(ch chan R, fs chan func()) {\n\tselect {\n\tcase b := <-ch:\n\t\tb.Run()\n\tcase check := <-fs:\n\t\tcheck()\n\t}\n}\n\n\
             func guarded(x interface{}) {\n\tif b, ok := x.(R); ok {\n\t\tb.Run()\n\t}\n\tif check, ok := x.(func()); ok {\n\t\tcheck()\n\t}\n}\n\n\
             func plain() {\n\tcheck()\n\tb.Run()\n}\n",
        ),
    ];
    let got = calls(&files, "m.go");
    let to_package: Vec<&(String, String)> =
        got.iter().filter(|(_, to)| to == "m.go#check" || to == "b/b.go#Run").collect();
    assert_eq!(
        to_package,
        [&("m.go#plain".to_string(), "m.go#check".to_string()), &("m.go#plain".to_string(), "b/b.go#Run".to_string())],
        "{got:#?}"
    );
}
