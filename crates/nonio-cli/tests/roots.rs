//! `nonio roots`: list the other repos a map can read, and clone or fetch them.

use std::fs;
use std::process::Command;

fn nonio(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_nonio")).args(args).output().unwrap();
    (out.status.success(), String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap())
}

fn git(dir: &std::path::Path, args: &[&str]) {
    let ok = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?}");
}

#[test]
fn lists_clones_and_says_what_is_wrong() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path().to_str().unwrap();
    let (ok, out, _) = nonio(&["roots", "--repo", h]);
    assert!(ok && out.starts_with("No other roots"), "{out}");

    let theirs = tempfile::tempdir().unwrap();
    git(theirs.path(), &["init", "--quiet"]);
    fs::write(theirs.path().join("a.ts"), "x\n").unwrap();
    git(theirs.path(), &["add", "a.ts"]);
    git(theirs.path(), &["commit", "--quiet", "-m", "one"]);
    fs::create_dir_all(home.path().join(".nonio")).unwrap();
    let roots = format!(
        r#"{{ "roots": [ {{ "id": "api", "remote": "file://{0}" }}, {{ "id": "web", "path": "{0}" }} ] }}"#,
        theirs.path().display()
    );
    fs::write(home.path().join(".nonio/roots.json"), roots).unwrap();

    let (ok, out, _) = nonio(&["roots", "--repo", h]);
    assert!(!ok, "a root not cloned yet fails the list");
    assert!(out.contains("api") && out.contains("not cloned yet"), "{out}");
    assert!(out.contains("web") && out.contains("(your clone)  at "), "{out}");

    let (ok, out, err) = nonio(&["roots", "update", "api", "--repo", h]);
    assert!(ok, "{err}");
    assert!(out.starts_with("api: at ") && !out.contains("web"), "{out}");
    let (ok, out, err) = nonio(&["roots", "--repo", h]);
    assert!(ok, "{err}");
    assert!(out.contains("(cloned by nonio)  at "), "{out}");

    let (ok, _, err) = nonio(&["roots", "update", "nope", "--repo", h]);
    assert!(!ok && err.contains("has no root \"nope\""), "{err}");
    fs::write(home.path().join(".nonio/roots.json"), r#"{ "roots": [ { "id": "x" } ] }"#).unwrap();
    let (ok, _, err) = nonio(&["roots", "--repo", h]);
    assert!(!ok && err.contains("isn't a root id"), "{err}");
}
