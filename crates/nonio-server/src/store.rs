//! Maps on disk, in the target repo: `.nonio/maps/<id>.json` (D29). Commit them to share; teammates re-check them
//! against their own copy of the code when they open them. Each file also keeps the questions asked on the map with
//! their answers, and where each proposed fix stands, so a reopened map still has its conversation.
//!
//! Ported from `packages/server/src/store.ts` (MIT, Copyright (c) 2026 johnz4021); see NOTICE. The original moves an
//! older `.codemap/` folder over once; nonio has no older folder, and leaves the original's `.illuminate/` alone, so
//! both tools can be used on one repo.
//!
//! When the repo refuses writes (an agent running nonio in a sandbox: Cursor lets its MCP servers write only to
//! `/tmp`), maps are kept aside in a folder of nonio's own under `/tmp`, one per repo, so the map still opens. They
//! don't survive a restart and aren't shared; `kept_aside` says where they are.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use nonio_core::edit::slugify;
use nonio_core::{parse_map, CodeMap};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// nonio's folder in a repo.
pub const STATE_DIR: &str = ".nonio";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapMeta {
    pub id: String,
    pub question: String,
    pub created_at: String,
    pub updated_at: String,
    pub commit: Option<String>,
    pub maker_session: Option<String>,
    pub explainer_session: Option<String>,
    pub cost: f64,
    /// The map this one was started from, when a question there turned out to be about something else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<ParentMap>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParentMap {
    pub map_id: String,
    pub question: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FixStatus {
    Proposed,
    Applied,
    Rejected,
}

/// Where a proposed fix stands. Undo isn't saved: it needs the files as they were, which only the running server has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedFix {
    pub status: FixStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StoredMap {
    pub meta: MapMeta,
    pub map: CodeMap,
    /// The questions asked on the map and their answers, as the explainer writes them.
    pub answers: Vec<Value>,
    pub fixes: BTreeMap<String, SavedFix>,
}

fn valid_id(id: &str) -> bool {
    (1..=80).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// An answer as saved: anything else in the list is left out, so a hand-edited file loses only what doesn't look right.
fn looks_like_answer(a: &Value) -> bool {
    a.get("id").is_some_and(Value::is_string)
        && a.get("question").is_some_and(Value::is_string)
        && a.get("added").is_some_and(Value::is_array)
}

/// A failed write, naming the file. Refused outright usually means the agent runs nonio in a sandbox (Cursor's lets
/// MCP servers write only to /tmp, measured 2026-12-02; `additionalReadwritePaths` in sandbox.json didn't change it).
fn written(path: &Path, e: io::Error) -> io::Error {
    let mut text = format!("Couldn't write {}: {e}", path.display());
    if e.kind() == io::ErrorKind::PermissionDenied {
        text.push_str(". If your agent runs nonio in a sandbox, it may refuse writes here: Cursor lets its MCP servers write only to /tmp, unless a team admin lets nonio run without the sandbox (Team Settings, MCP).");
    }
    io::Error::new(e.kind(), text)
}

#[derive(Debug, Clone)]
pub struct Store {
    base: PathBuf,
    dir: PathBuf,
    /// Where maps go when the repo refuses to be written to.
    aside: PathBuf,
}

/// nonio's own folder for a repo's maps outside the repo: `/tmp/nonio/<hash of the repo's path>/maps`. `/tmp`, not
/// the system temp folder, since `/tmp` is what Cursor's sandbox was measured to allow (2026-12-02).
fn aside_dir(root: &Path) -> PathBuf {
    use sha2::{Digest, Sha256};
    let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let hash = Sha256::digest(root.to_string_lossy().as_bytes());
    let tmp = Path::new("/tmp");
    let tmp = if cfg!(unix) && tmp.is_dir() { tmp.to_path_buf() } else { std::env::temp_dir() };
    let hex: String = hash.iter().take(8).map(|b| format!("{b:02x}")).collect();
    tmp.join("nonio").join(hex).join("maps")
}

impl Store {
    pub fn new(root: &Path) -> Self {
        Store::with_aside(root, aside_dir(root))
    }

    /// A store that keeps maps the repo refuses in `aside`.
    pub fn with_aside(root: &Path, aside: PathBuf) -> Self {
        let base = root.join(STATE_DIR);
        let dir = base.join("maps");
        Store { base, dir, aside }
    }

    /// Where the map is, when its latest copy is kept aside rather than in the repo.
    pub fn aside_file(&self, id: &str) -> Option<PathBuf> {
        let f = self.aside.join(format!("{id}.json"));
        let aside = valid_id(id).then(|| read_stored(&f)).flatten()?;
        let in_repo = self.file(id).ok().and_then(|f| read_stored(&f));
        in_repo.is_none_or(|r| aside.meta.updated_at > r.meta.updated_at).then_some(f)
    }

    /// The folder maps are kept in when the repo refuses them, if any map is there.
    pub fn kept_aside(&self) -> Option<&Path> {
        let any = fs::read_dir(&self.aside).ok()?.flatten().any(|e| e.path().extension().is_some_and(|x| x == "json"));
        any.then_some(self.aside.as_path())
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn file(&self, id: &str) -> io::Result<PathBuf> {
        if !valid_id(id) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("Not a map id: {id}")));
        }
        Ok(self.dir.join(format!("{id}.json")))
    }

    fn ensure(&self) -> io::Result<()> {
        fs::create_dir_all(&self.dir).map_err(|e| written(&self.dir, e))?;
        let ignore = self.base.join(".gitignore");
        // Maps are worth committing; scratch output is not.
        if !ignore.exists() {
            fs::write(&ignore, "fixes/\nws-modules/\n").map_err(|e| written(&ignore, e))?;
        }
        Ok(())
    }

    /// The map, from the repo or from aside, whichever was saved last.
    pub fn get(&self, id: &str) -> Option<StoredMap> {
        let in_repo = self.file(id).ok().and_then(|f| read_stored(&f));
        let aside = valid_id(id).then(|| read_stored(&self.aside.join(format!("{id}.json")))).flatten();
        match (in_repo, aside) {
            (Some(a), Some(b)) => Some(if b.meta.updated_at > a.meta.updated_at { b } else { a }),
            (a, b) => a.or(b),
        }
    }

    /// Written to a temporary file first, then moved over, so a reader never sees half a map. A repo that refuses
    /// the write gets the map kept aside instead.
    pub fn save(&self, stored: &StoredMap) -> io::Result<()> {
        match self.save_in_repo(stored) {
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                fs::create_dir_all(&self.aside).map_err(|e| written(&self.aside, e))?;
                let target = self.aside.join(format!("{}.json", stored.meta.id));
                write_stored(stored, &target)?;
                eprintln!("nonio: {e}. Kept the map in {} instead.", target.display());
                Ok(())
            }
            r => r,
        }
    }

    fn save_in_repo(&self, stored: &StoredMap) -> io::Result<()> {
        self.ensure()?;
        write_stored(stored, &self.file(&stored.meta.id)?)
    }

    /// Every saved map's meta, in the repo or aside, most recently updated first.
    pub fn list(&self) -> Vec<MapMeta> {
        let mut by_id: BTreeMap<String, MapMeta> = BTreeMap::new();
        for m in list_dir(&self.dir).into_iter().chain(list_dir(&self.aside)) {
            match by_id.get(&m.id) {
                Some(have) if have.updated_at >= m.updated_at => {}
                _ => {
                    by_id.insert(m.id.clone(), m);
                }
            }
        }
        let mut metas: Vec<MapMeta> = by_id.into_values().collect();
        metas.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        metas
    }

    /// A new id for a question, unique among saved maps and ids already handed out.
    pub fn new_id(&self, question: &str, taken: &HashSet<String>) -> String {
        let base = slugify(question);
        (1..)
            .map(|i| if i == 1 { base.clone() } else { format!("{base}-{i}") })
            .find(|id| {
                !taken.contains(id)
                    && !self.dir.join(format!("{id}.json")).exists()
                    && !self.aside.join(format!("{id}.json")).exists()
            })
            .expect("an unused id")
    }
}

fn read_stored(file: &Path) -> Option<StoredMap> {
    let raw: Value = serde_json::from_str(&fs::read_to_string(file).ok()?).ok()?;
    let map = parse_map(raw.get("map")?).ok()?;
    let meta: MapMeta = serde_json::from_value(raw.get("meta")?.clone()).ok()?;
    // Maps saved before answers were kept have neither.
    let answers = match raw.get("answers") {
        Some(Value::Array(a)) => a.iter().filter(|a| looks_like_answer(a)).cloned().collect(),
        _ => Vec::new(),
    };
    let fixes = match raw.get("fixes") {
        Some(Value::Object(o)) => {
            o.iter().filter_map(|(k, v)| serde_json::from_value(v.clone()).ok().map(|f| (k.clone(), f))).collect()
        }
        _ => BTreeMap::new(),
    };
    Some(StoredMap { meta, map, answers, fixes })
}

fn write_stored(stored: &StoredMap, target: &Path) -> io::Result<()> {
    let tmp = target.with_extension("json.tmp");
    let mut text = serde_json::to_string_pretty(stored).map_err(io::Error::other)?;
    text.push('\n');
    fs::write(&tmp, text).map_err(|e| written(&tmp, e))?;
    fs::rename(&tmp, target).map_err(|e| written(target, e))
}

fn list_dir(dir: &Path) -> Vec<MapMeta> {
    let Ok(dir) = fs::read_dir(dir) else { return Vec::new() };
    dir.flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| {
            let raw: Value = serde_json::from_str(&fs::read_to_string(p).ok()?).ok()?;
            serde_json::from_value(raw.get("meta")?.clone()).ok()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_write_names_the_file_and_says_how_to_allow_it() {
        let e = written(Path::new("/repo/.nonio/maps"), io::Error::from_raw_os_error(1));
        assert_eq!(e.kind(), io::ErrorKind::PermissionDenied);
        let text = e.to_string();
        assert!(text.starts_with("Couldn't write /repo/.nonio/maps: Operation not permitted"), "{text}");
        assert!(text.contains("Cursor lets its MCP servers write only to /tmp"), "{text}");
        let other = written(Path::new("/repo/x"), io::Error::new(io::ErrorKind::StorageFull, "full")).to_string();
        assert_eq!(other, "Couldn't write /repo/x: full");
    }
}
