//! The other repos a map can read (D20), as declared in `.nonio/roots.json` in the repo nonio runs in (the home root):
//!
//! ```json
//! { "roots": [
//!     { "id": "web", "remote": "git@github.com:acme/shop-web.git", "path": "../shop-web" },
//!     { "id": "api", "remote": "git@github.com:acme/shop-api.git", "ref": "main" }
//! ] }
//! ```
//!
//! A root with `path` is a clone the person already has, read as it is, like the home root. A root with only `remote`
//! is cloned shallow by nonio into `.nonio/repos/<id>` (gitignored), at `ref` or the remote's default branch, and
//! fetched again by `nonio roots update`. nonio never writes to a root with `path`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use crate::format::{is_git_ref, MAX_ROOTS};

/// Where the roots are declared, relative to the home root.
pub const ROOTS_FILE: &str = ".nonio/roots.json";
/// Where nonio keeps the clones it makes, relative to the home root.
pub const CLONES_DIR: &str = ".nonio/repos";

/// One root as declared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RootDecl {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RootsFile {
    roots: Vec<RootDecl>,
}

/// A root's id: 2 to 40 lowercase letters, digits and `-`, starting with a letter or digit. It prefixes paths in maps
/// (`api:src/x.ts`), so it never holds `:`.
pub fn is_root_id(id: &str) -> bool {
    let b = id.as_bytes();
    (2..=40).contains(&b.len())
        && b[0].is_ascii_alphanumeric()
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// A remote git can clone, without being read as an option or running a command: no leading `-`, no `ext::` or
/// `fd::` transports, no whitespace or control characters.
fn is_safe_remote(r: &str) -> bool {
    let lower = r.to_ascii_lowercase();
    !r.is_empty()
        && r.len() <= 500
        && !r.starts_with('-')
        && !lower.starts_with("ext::")
        && !lower.starts_with("fd::")
        && !r.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// The roots declared in `home`'s `.nonio/roots.json`: none when the file isn't there, or every problem with it.
pub fn load_roots(home: &Path) -> Result<Vec<RootDecl>, Vec<String>> {
    let file = home.join(ROOTS_FILE);
    let text = match fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(vec![format!("can't read {ROOTS_FILE}: {e}")]),
    };
    parse_roots(&text)
}

/// The roots in the text of a `roots.json`, or every problem with it.
pub fn parse_roots(text: &str) -> Result<Vec<RootDecl>, Vec<String>> {
    let parsed: RootsFile = serde_json::from_str(text).map_err(|e| vec![format!("{ROOTS_FILE} is not valid: {e}")])?;
    let mut problems = Vec::new();
    // The home root is the first root of every map, so the file can name the rest.
    if parsed.roots.len() > MAX_ROOTS - 1 {
        problems.push(format!(
            "a map reads at most {MAX_ROOTS} roots: {ROOTS_FILE} names at most {} besides this repo",
            MAX_ROOTS - 1
        ));
    }
    for (i, r) in parsed.roots.iter().enumerate() {
        let at = format!("roots.{i}");
        if !is_root_id(&r.id) {
            problems.push(format!("{at}.id: \"{}\" isn't a root id (2 to 40 lowercase letters, digits and `-`)", r.id));
        } else if parsed.roots[..i].iter().any(|x| x.id == r.id) {
            problems.push(format!("{at}.id: \"{}\" is used twice", r.id));
        }
        match (&r.remote, &r.path) {
            (None, None) => problems.push(format!("{at}: needs a `remote` to clone or a `path` to a clone you have")),
            (Some(remote), _) if !is_safe_remote(remote) => {
                problems.push(format!("{at}.remote: \"{remote}\" isn't a git remote nonio will clone"))
            }
            _ => {}
        }
        if r.path.as_deref().is_some_and(|p| p.trim().is_empty()) {
            problems.push(format!("{at}.path: is empty"));
        }
        if let Some(reference) = &r.reference {
            if r.path.is_some() {
                problems
                    .push(format!("{at}.ref: a root with `path` is read as it is checked out, so it takes no `ref`"));
            } else if !is_git_ref(reference) {
                problems.push(format!("{at}.ref: \"{reference}\" isn't a branch, tag or commit"));
            }
        }
    }
    if problems.is_empty() {
        Ok(parsed.roots)
    } else {
        Err(problems)
    }
}

/// Where a root is read from, and the commit checked out there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RootState {
    pub id: String,
    /// The folder the root is read from.
    pub dir: PathBuf,
    /// Whether nonio made (and may update) the clone.
    pub cloned_by_nonio: bool,
    /// The commit checked out, when the folder is a git repo.
    pub commit: Option<String>,
    /// Why the root can't be read now, if it can't.
    pub problem: Option<String>,
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        // Never wait on a password prompt: a remote that needs one fails with git's own message.
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|e| format!("can't run git: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("git failed").trim();
        Err(last.to_string())
    }
}

fn head_commit(dir: &Path) -> Option<String> {
    git(dir, &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"]).ok().filter(|c| !c.is_empty())
}

/// The folder `decl` is read from: its `path` (relative to `home` unless absolute), or nonio's clone.
pub fn root_dir(home: &Path, decl: &RootDecl) -> PathBuf {
    match &decl.path {
        Some(p) => home.join(p),
        None => home.join(CLONES_DIR).join(&decl.id),
    }
}

/// Where each declared root is read from, and whether it can be read now. Runs no network command.
pub fn root_states(home: &Path, roots: &[RootDecl]) -> Vec<RootState> {
    roots
        .iter()
        .map(|d| {
            // `../api` is shown, and given to the model, as the folder it names.
            let dir = root_dir(home, d);
            let dir = fs::canonicalize(&dir).unwrap_or(dir);
            let cloned_by_nonio = d.path.is_none();
            let problem = if !dir.is_dir() {
                Some(if cloned_by_nonio {
                    "not cloned yet: run `nonio roots update`".to_string()
                } else {
                    format!("{} is not a folder", dir.display())
                })
            } else if same_dir(&dir, home) {
                Some("is this repo itself".to_string())
            } else {
                None
            };
            let commit = problem.is_none().then(|| head_commit(&dir)).flatten();
            RootState { id: d.id.clone(), dir, cloned_by_nonio, commit, problem }
        })
        .collect()
}

fn same_dir(a: &Path, b: &Path) -> bool {
    matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(x), Ok(y)) if x == y)
}

/// What `update_root` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Updated {
    /// Cloned or fetched again, now at this commit.
    Fetched(String),
    /// A clone the person has: nonio reads it as it is and never fetches or checks out there.
    ReadAsIs,
}

/// Clones a root that has no `path` into `.nonio/repos/<id>`, or fetches it again: one commit deep, at `ref` or the
/// remote's default branch. Uses the person's own git and credentials.
pub fn update_root(home: &Path, decl: &RootDecl) -> Result<Updated, String> {
    if decl.path.is_some() {
        return Ok(Updated::ReadAsIs);
    }
    let remote = decl.remote.as_deref().ok_or("has no remote")?;
    if !is_root_id(&decl.id) || !is_safe_remote(remote) {
        return Err("isn't a root nonio will clone".into());
    }
    let reference = decl.reference.as_deref().unwrap_or("HEAD");
    if !is_git_ref(reference) {
        return Err(format!("\"{reference}\" isn't a branch, tag or commit"));
    }
    let clones = home.join(CLONES_DIR);
    fs::create_dir_all(&clones).map_err(|e| format!("can't make {}: {e}", clones.display()))?;
    ignore_clones(home)?;
    let dir = clones.join(&decl.id);
    if !dir.join(".git").exists() {
        fs::create_dir_all(&dir).map_err(|e| format!("can't make {}: {e}", dir.display()))?;
        git(&dir, &["init", "--quiet"])?;
    }
    // The remote is set each time, so an edited roots.json takes effect.
    if git(&dir, &["remote", "get-url", "origin"]).is_ok() {
        git(&dir, &["remote", "set-url", "origin", "--", remote])?;
    } else {
        git(&dir, &["remote", "add", "origin", "--", remote])?;
    }
    git(&dir, &["fetch", "--quiet", "--depth", "1", "--no-tags", "origin", "--", reference])?;
    git(&dir, &["checkout", "--quiet", "--detach", "--force", "FETCH_HEAD"])?;
    head_commit(&dir).map(Updated::Fetched).ok_or_else(|| "fetched, but has no commit checked out".into())
}

/// Makes sure `.nonio/.gitignore` keeps nonio's clones out of the home repo.
fn ignore_clones(home: &Path) -> Result<(), String> {
    let file = home.join(".nonio/.gitignore");
    let text = fs::read_to_string(&file).unwrap_or_default();
    if text.lines().any(|l| l.trim() == "repos/" || l.trim() == "/repos/") {
        return Ok(());
    }
    let sep = if text.is_empty() || text.ends_with('\n') { "" } else { "\n" };
    fs::write(&file, format!("{text}{sep}repos/\n")).map_err(|e| format!("can't write {}: {e}", file.display()))
}
