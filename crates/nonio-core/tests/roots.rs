//! `.nonio/roots.json`: the other repos a map can read (D20), and the shallow clones nonio makes of them.

use std::fs;
use std::path::Path;
use std::process::Command;

use nonio_core::roots::{load_roots, parse_roots, root_states, update_root, RootDecl, Updated};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// A repo with two commits on `main`, the first tagged `v1`: (folder, first commit, second commit).
fn remote() -> (tempfile::TempDir, String, String) {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    git(p, &["init", "--quiet", "--initial-branch=main"]);
    fs::write(p.join("api.ts"), "export const v = 1;\n").unwrap();
    git(p, &["add", "api.ts"]);
    git(p, &["commit", "--quiet", "-m", "one"]);
    git(p, &["tag", "v1"]);
    let one = git(p, &["rev-parse", "HEAD"]);
    fs::write(p.join("api.ts"), "export const v = 2;\n").unwrap();
    git(p, &["commit", "--quiet", "-am", "two"]);
    let two = git(p, &["rev-parse", "HEAD"]);
    (dir, one, two)
}

fn decl(id: &str, remote: Option<&str>, path: Option<&str>, reference: Option<&str>) -> RootDecl {
    RootDecl {
        id: id.into(),
        remote: remote.map(Into::into),
        path: path.map(Into::into),
        reference: reference.map(Into::into),
    }
}

#[test]
fn no_roots_file_means_maps_read_only_this_repo() {
    let home = tempfile::tempdir().unwrap();
    assert_eq!(load_roots(home.path()), Ok(vec![]));
}

#[test]
fn reads_roots_with_a_remote_a_path_or_both() {
    let text = r#"{ "roots": [
        { "id": "web", "remote": "git@github.com:acme/shop-web.git", "path": "../shop-web" },
        { "id": "api", "remote": "https://github.com/acme/shop-api.git", "ref": "main" }
    ] }"#;
    let roots = parse_roots(text).unwrap();
    assert_eq!(
        roots,
        vec![
            decl("web", Some("git@github.com:acme/shop-web.git"), Some("../shop-web"), None),
            decl("api", Some("https://github.com/acme/shop-api.git"), None, Some("main")),
        ]
    );
}

#[test]
fn says_what_is_wrong_with_each_root() {
    let text = r#"{ "roots": [
        { "id": "a", "path": "../a" },
        { "id": "Api", "path": "../b" },
        { "id": "web:x", "path": "../c" },
        { "id": "web" },
        { "id": "web", "path": "../d" },
        { "id": "ext", "remote": "ext::sh -c touch% /tmp/pwned" },
        { "id": "opt", "remote": "--upload-pack=touch /tmp/pwned" },
        { "id": "ref", "remote": "https://x/y.git", "ref": "-q" },
        { "id": "mine", "path": "../e", "ref": "main" }
    ] }"#;
    let problems = parse_roots(text).unwrap_err();
    assert_eq!(
        problems,
        vec![
            "a map reads at most 8 roots: .nonio/roots.json names at most 7 besides this repo",
            "roots.0.id: \"a\" isn't a root id (2 to 40 lowercase letters, digits and `-`)",
            "roots.1.id: \"Api\" isn't a root id (2 to 40 lowercase letters, digits and `-`)",
            "roots.2.id: \"web:x\" isn't a root id (2 to 40 lowercase letters, digits and `-`)",
            "roots.3: needs a `remote` to clone or a `path` to a clone you have",
            "roots.4.id: \"web\" is used twice",
            "roots.5.remote: \"ext::sh -c touch% /tmp/pwned\" isn't a git remote nonio will clone",
            "roots.6.remote: \"--upload-pack=touch /tmp/pwned\" isn't a git remote nonio will clone",
            "roots.7.ref: \"-q\" isn't a branch, tag or commit",
            "roots.8.ref: a root with `path` is read as it is checked out, so it takes no `ref`",
        ]
    );
    assert!(parse_roots(r#"{ "roots": [ { "id": "web", "path": "x", "branch": "main" } ] }"#).is_err());
}

#[test]
fn a_root_with_a_path_is_read_as_it_is_and_never_fetched() {
    let (theirs, _, two) = remote();
    let home = tempfile::tempdir().unwrap();
    let path = theirs.path().to_str().unwrap();
    let r = decl("api", Some("https://example.invalid/api.git"), Some(path), None);
    assert_eq!(update_root(home.path(), &r), Ok(Updated::ReadAsIs));
    let s = &root_states(home.path(), &[r])[0];
    let real = fs::canonicalize(theirs.path()).unwrap();
    assert_eq!(
        (s.dir.as_path(), s.cloned_by_nonio, s.commit.as_deref(), &s.problem),
        (real.as_path(), false, Some(two.as_str()), &None)
    );
    // Nothing was cloned and nothing was written in the home repo.
    assert!(!home.path().join(".nonio").exists());
}

#[test]
fn clones_a_root_with_only_a_remote_one_commit_deep_and_fetches_it_again() {
    let (theirs, one, _) = remote();
    let home = tempfile::tempdir().unwrap();
    let url = format!("file://{}", theirs.path().display());
    let r = decl("api", Some(&url), None, None);
    let s = &root_states(home.path(), std::slice::from_ref(&r))[0];
    assert_eq!(s.problem.as_deref(), Some("not cloned yet: run `nonio roots update`"));

    let Ok(Updated::Fetched(at)) = update_root(home.path(), &r) else { panic!("not cloned") };
    let clone = home.path().join(".nonio/repos/api");
    assert_eq!(fs::read_to_string(clone.join("api.ts")).unwrap(), "export const v = 2;\n");
    assert_eq!(git(&clone, &["rev-list", "--count", "HEAD"]), "1");
    let s = &root_states(home.path(), std::slice::from_ref(&r))[0];
    assert_eq!((s.cloned_by_nonio, s.commit.as_deref(), &s.problem), (true, Some(at.as_str()), &None));
    // The clones stay out of the home repo.
    assert_eq!(fs::read_to_string(home.path().join(".nonio/.gitignore")).unwrap(), "repos/\n");

    // A ref of a tag, then of a commit, moves the clone there; the gitignore line isn't written twice.
    let tagged = decl("api", Some(&url), None, Some("v1"));
    assert_eq!(update_root(home.path(), &tagged), Ok(Updated::Fetched(one.clone())));
    let pinned = decl("api", Some(&url), None, Some(&one));
    assert_eq!(update_root(home.path(), &pinned), Ok(Updated::Fetched(one)));
    assert_eq!(fs::read_to_string(clone.join("api.ts")).unwrap(), "export const v = 1;\n");
    assert_eq!(fs::read_to_string(home.path().join(".nonio/.gitignore")).unwrap(), "repos/\n");
}

#[test]
fn keeps_the_gitignore_nonio_already_wrote() {
    let (theirs, _, _) = remote();
    let home = tempfile::tempdir().unwrap();
    fs::create_dir_all(home.path().join(".nonio")).unwrap();
    fs::write(home.path().join(".nonio/.gitignore"), "fixes/\nws-modules/").unwrap();
    let r = decl("api", Some(&format!("file://{}", theirs.path().display())), None, None);
    assert!(update_root(home.path(), &r).is_ok());
    assert_eq!(fs::read_to_string(home.path().join(".nonio/.gitignore")).unwrap(), "fixes/\nws-modules/\nrepos/\n");
}

#[test]
fn a_remote_that_fails_says_why_and_leaves_no_half_clone_checked_out() {
    let home = tempfile::tempdir().unwrap();
    let missing = home.path().join("no-such-repo");
    let r = decl("api", Some(&format!("file://{}", missing.display())), None, None);
    let err = update_root(home.path(), &r).unwrap_err();
    assert!(!err.is_empty());
    let s = &root_states(home.path(), &[r])[0];
    assert_eq!(s.commit, None);
}

#[test]
fn a_root_that_is_this_repo_or_no_folder_is_reported() {
    let home = tempfile::tempdir().unwrap();
    let states =
        root_states(home.path(), &[decl("me", None, Some("."), None), decl("gone", None, Some("../nowhere-x"), None)]);
    assert_eq!(states[0].problem.as_deref(), Some("is this repo itself"));
    assert!(states[1].problem.as_deref().unwrap().ends_with("is not a folder"));
}

#[test]
fn a_relative_path_is_read_as_the_folder_it_names() {
    let both = tempfile::tempdir().unwrap();
    fs::create_dir_all(both.path().join("web")).unwrap();
    fs::create_dir_all(both.path().join("api")).unwrap();
    let s = &root_states(&both.path().join("web"), &[decl("api", None, Some("../api"), None)])[0];
    assert_eq!(s.dir, fs::canonicalize(both.path().join("api")).unwrap());
    assert_eq!(s.problem, None);
}
