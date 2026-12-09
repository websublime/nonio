//! Making a map: a head start from the code facts, the host's model explores and drafts, the checker re-reads the
//! code, and the model gets up to `repairs` chances to fix what didn't check out. A repair returns only the changes
//! (`patch_map`), not the whole map again, since writing the map is most of the time a map takes. The best attempt
//! wins; nothing unconfirmed is hidden.

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nonio_core::base::resolve_commit;
use nonio_core::check::{check_roots, OtherRoot};
use nonio_core::code::{code_of, CodeView, When};
use nonio_core::edit::{patch_map, MapPatch};
use nonio_core::format::split_root;
use nonio_core::repo::{list_repo_files, DEFAULT_IGNORE};
use nonio_core::roots::{load_roots, root_states};
use nonio_core::{parse_map, settled_proposals, CheckOptions, CheckReport, CodeMap, ParseResult};
use nonio_scan::Scanner;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::bridge::{Agent, AgentError, AgentRequest, Progress, ProgressFn};
use crate::hints::{head_start_for, symbols_by_file};
use crate::prompts::{
    evidence_repair_prompt, maker_prompt_for, patch_repair_prompt, roots_section, shape_repair_prompt, Scope,
};
use crate::schemas::{Schema, MAP, MAP_PATCH};

pub struct MakeOptions {
    pub root: PathBuf,
    pub question: String,
    /// An answer (the default) or an inventory of every one of something.
    pub scope: Scope,
    pub agent: Arc<dyn Agent>,
    /// Repair rounds after the first draft (default 2).
    pub repairs: usize,
    /// Who does the drafting, as the progress names them ("Claude Code", "Cursor").
    pub agent_name: String,
    pub on_progress: Option<ProgressFn>,
    pub cancel: Option<CancellationToken>,
}

impl MakeOptions {
    pub fn new(root: impl Into<PathBuf>, question: impl Into<String>, agent: Arc<dyn Agent>) -> Self {
        MakeOptions {
            root: root.into(),
            question: question.into(),
            scope: Scope::Answer,
            agent,
            repairs: 2,
            agent_name: "your agent".into(),
            on_progress: None,
            cancel: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MakeResult {
    pub map: CodeMap,
    pub report: CheckReport,
    pub session_id: Option<String>,
    pub cost: f64,
    pub rounds: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MakeError {
    Agent(AgentError),
    /// No reply could be read as a map, with the last problems found.
    Unreadable(String),
    Io(String),
}

impl fmt::Display for MakeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MakeError::Agent(e) => e.fmt(f),
            MakeError::Unreadable(m) | MakeError::Io(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for MakeError {}

/// The model's map with the person's question and the format's version, whatever the model wrote there.
fn with_question(output: &Value, question: &str) -> Value {
    let mut v = output.clone();
    if let Value::Object(o) = &mut v {
        o.insert("version".into(), 1.into());
        o.insert("question".into(), question.into());
    }
    v
}

/// The model's changes applied to the map they're for, or what stops them from applying.
fn apply_patch(map: &CodeMap, output: &Value) -> ParseResult {
    let problems = MAP_PATCH.problems(output);
    if !problems.is_empty() {
        return Err(problems.into_iter().map(|p| p.replacen("(output)", "(changes)", 1)).collect());
    }
    let list = |k: &str| output.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let patch = MapPatch {
        areas: list("areas"),
        nodes: list("nodes"),
        edges: list("edges"),
        absences: list("absences"),
        remove: list("remove").into_iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
    };
    patch_map(map, &patch)
}

/// A map of a change names what it is compared with (`since`: "HEAD", a branch). That is pinned to the commit it
/// means right now, so the map shows the same change after the work is committed. A name that is no commit is sent
/// back.
fn pinned(parsed: ParseResult, root: &Path) -> ParseResult {
    let mut map = parsed?;
    let Some(since) = map.since.clone() else { return Ok(map) };
    match resolve_commit(root, &since) {
        Some(commit) => {
            map.since = Some(commit);
            Ok(map)
        }
        None => Err(vec![format!("since: \"{since}\" isn't a commit in this repo. Use \"HEAD\" for work that isn't committed yet, \"HEAD~1\" for the last commit, or leave `since` out if the map isn't about a change.")]),
    }
}

/// A root of the map besides this repo (D20) that can be read now: declared in `.nonio/roots.json`, and cloned or
/// found at its `path`.
#[derive(Debug, Clone)]
pub struct HereRoot {
    pub id: String,
    pub dir: PathBuf,
    pub commit: Option<String>,
}

/// The roots declared for the repo at `root` that can be read now. A `roots.json` that isn't valid gives none.
pub fn readable_roots(root: &Path) -> Vec<HereRoot> {
    let declared = load_roots(root).unwrap_or_default();
    root_states(root, &declared)
        .into_iter()
        .filter(|s| s.problem.is_none())
        .map(|s| HereRoot { id: s.id, dir: s.dir, commit: s.commit })
        .collect()
}

/// The id of this repo, as the first of a map's roots: its folder's name in the form root ids take, unless another
/// root has that id.
pub fn home_id(root: &Path, others: &[HereRoot]) -> String {
    let name = fs_name(root);
    let mut id: String = name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .chars()
        .take(40)
        .collect();
    if id.len() < 2 {
        id = "home".into();
    }
    while others.iter().any(|r| r.id == id) {
        id.push_str("-home");
    }
    id
}

fn fs_name(root: &Path) -> String {
    let real = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    real.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Gives a map the roots it reads (D20): this repo first, then each readable root it cites by `<id>:`, each with the
/// commit it was read at. A map that cites no other root is left as it is.
fn with_roots(output: &Value, root: &Path, others: &[HereRoot]) -> Value {
    let mut v = output.clone();
    if others.is_empty() {
        return v;
    }
    let text = output.to_string();
    let cited: Vec<&HereRoot> = others.iter().filter(|r| text.contains(&format!("\"{}:", r.id))).collect();
    if cited.is_empty() {
        return v;
    }
    let mut list = vec![json!({ "id": home_id(root, others), "commit": resolve_commit(root, "HEAD") })];
    list.extend(cited.iter().map(|r| json!({ "id": r.id, "commit": r.commit })));
    if let Value::Object(o) = &mut v {
        o.insert("roots".into(), Value::Array(list));
    }
    v
}

/// The code behind a box or arrow, read in the root its code is in (D20). Files from another root keep its prefix.
pub fn code_of_item(map: &CodeMap, root: &Path, item: &str, when: When) -> std::io::Result<Option<CodeView>> {
    let roots = map.roots.as_deref();
    let (evidence, symbol) = if let Some(n) = map.nodes.iter().find(|n| n.id == item) {
        (&n.evidence, n.symbol.as_deref())
    } else if let Some(e) = map.edges.iter().find(|e| e.id == item) {
        (&e.evidence, None)
    } else {
        return Ok(None);
    };
    let first = symbol.or_else(|| evidence.first().map(|e| e.file.as_str())).unwrap_or("");
    let Some(id) = split_root(roots, first).0 else {
        let scanner = Scanner::new(root, list_repo_files(root, DEFAULT_IGNORE));
        return code_of(map, root, &scanner, item, when);
    };
    let Some(here) = readable_roots(root).into_iter().find(|r| r.id == id) else { return Ok(None) };
    // The item alone, as a map of that root.
    let strip = |p: &str| split_root(roots, p).1.to_string();
    let mut sub = map.clone();
    sub.nodes.retain(|n| n.id == item);
    sub.edges.retain(|e| e.id == item);
    for n in &mut sub.nodes {
        n.symbol = n.symbol.as_deref().map(strip);
        n.evidence.retain(|e| split_root(roots, &e.file).0 == Some(id));
        n.evidence.iter_mut().for_each(|e| e.file = strip(&e.file));
    }
    for e in &mut sub.edges {
        e.evidence.retain(|x| split_root(roots, &x.file).0 == Some(id));
        e.evidence.iter_mut().for_each(|x| x.file = strip(&x.file));
    }
    sub.since = roots.and_then(|r| r.iter().find(|x| x.id == id)).and_then(|r| r.since.clone());
    sub.roots = None;
    let scanner = Scanner::new(&here.dir, list_repo_files(&here.dir, DEFAULT_IGNORE));
    let view = code_of(&sub, &here.dir, &scanner, item, when)?;
    Ok(view.map(|mut v| {
        v.blocks.iter_mut().for_each(|b| b.file = format!("{id}:{}", b.file));
        v
    }))
}

/// The checker's report, with facts from every backend.
pub fn check_map(map: &CodeMap, root: &Path) -> Result<CheckReport, MakeError> {
    let scanner = Scanner::new(root, list_repo_files(root, DEFAULT_IGNORE));
    // The map's other roots (D20), from .nonio/roots.json, where they can be read now. A root that can't is reported
    // on each claim that cites it.
    let wanted: Vec<&str> = map.roots.iter().flatten().skip(1).map(|r| r.id.as_str()).collect();
    let here: Vec<(String, PathBuf, Scanner)> = if wanted.is_empty() {
        Vec::new()
    } else {
        let declared = load_roots(root).unwrap_or_default();
        let declared: Vec<_> = declared.into_iter().filter(|d| wanted.contains(&d.id.as_str())).collect();
        root_states(root, &declared)
            .into_iter()
            .filter(|s| s.problem.is_none())
            .map(|s| {
                let scanner = Scanner::new(&s.dir, list_repo_files(&s.dir, DEFAULT_IGNORE));
                (s.id, s.dir, scanner)
            })
            .collect()
    };
    let others: Vec<OtherRoot> =
        here.iter().map(|(id, dir, scanner)| OtherRoot { id, dir, extractor: scanner }).collect();
    check_roots(map, root, &scanner, &others, &CheckOptions::default()).map_err(|e| MakeError::Io(e.to_string()))
}

/// What the check sends back: claims it couldn't confirm, and proposals the code shows were misread.
fn off(r: &CheckReport) -> usize {
    r.summary.unconfirmed + settled_proposals(r).len()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reply {
    Map,
    Patch,
}

pub async fn make_map(o: MakeOptions) -> Result<MakeResult, MakeError> {
    let status = |text: String| {
        if let Some(f) = &o.on_progress {
            f(Progress::status(text));
        }
    };
    let who = o.agent_name.as_str();
    status("Scanning the code for ways in, routes and tables".into());
    let (hints, symbols): (String, HashMap<String, Vec<String>>) = {
        let h = head_start_for(&o.root, o.scope);
        let symbols = symbols_by_file(h.scan.as_ref());
        (h.text, symbols)
    };
    // Other repos the map may read (D20): each one's head start, under its id.
    let others = readable_roots(&o.root);
    let hints = if others.is_empty() {
        hints
    } else {
        let mut out = vec![hints, roots_section(&home_id(&o.root, &others), &others)];
        for r in &others {
            out.push(format!(
                "## Head start for the repo `{}` (paths here are inside it: write them as `{}:<path>`)\n{}",
                r.id,
                r.id,
                head_start_for(&r.dir, o.scope).text
            ));
        }
        out.join("\n\n")
    };
    let symbols_in = move |file: &str| symbols.get(file).cloned().unwrap_or_default();
    status(format!("{who} is exploring the code"));
    let run = |prompt: String, resume: Option<String>, schema: &'static Schema| {
        let mut req = AgentRequest::new(prompt, schema.json.clone(), o.root.clone());
        req.label = Some(format!("Making the map for \"{}\"", o.question));
        req.validate = Some(schema.validator());
        req.resume = resume;
        req.on_progress = o.on_progress.clone();
        req.cancel = o.cancel.clone();
        o.agent.ask(req)
    };

    let mut res = run(maker_prompt_for(&o.question, &hints, o.scope), None, &MAP).await.map_err(MakeError::Agent)?;
    let mut cost = res.cost.unwrap_or(0.0);
    let mut rounds = 1;
    let mut best: Option<(CodeMap, CheckReport)> = None;
    let mut last_problems: Vec<String> = Vec::new();
    // What the last reply is: a whole map, or changes to `current`, the last map that could be read.
    let mut reply = Reply::Map;
    let mut current: Option<CodeMap> = None;

    let mut attempt = 0;
    loop {
        let parsed = match (&current, reply) {
            (Some(map), Reply::Patch) => apply_patch(map, &res.output),
            _ => parse_map(&with_roots(&with_question(&res.output, &o.question), &o.root, &others)),
        };
        let parsed = pinned(parsed, &o.root);
        let parsed_ok = parsed.is_ok();
        let repair: Option<(String, Reply)> = match parsed {
            Err(problems) => {
                let r = if current.is_some() {
                    (patch_repair_prompt(&problems), Reply::Patch)
                } else {
                    (shape_repair_prompt(&problems), Reply::Map)
                };
                last_problems = problems;
                Some(r)
            }
            Ok(map) => {
                status("Checking every claim against the code".into());
                let report = check_map(&map, &o.root)?;
                status(format!("{} of {} claims confirmed", report.summary.confirmed, report.summary.claims));
                let repair =
                    (off(&report) > 0).then(|| (evidence_repair_prompt(&report, Some(&symbols_in)), Reply::Patch));
                if best.as_ref().is_none_or(|(_, b)| off(&report) < off(b)) {
                    best = Some((map.clone(), report));
                }
                current = Some(map);
                repair
            }
        };
        let Some((prompt, next)) = repair else { break };
        if attempt >= o.repairs {
            break;
        }
        status(if parsed_ok {
            format!("Asking {who} to fix the claims that didn't check out")
        } else if current.is_some() {
            format!("Asking {who} to fix its changes")
        } else {
            format!("Asking {who} to fix the map's structure")
        });
        res = run(prompt, res.session_id.clone(), if next == Reply::Map { &MAP } else { &MAP_PATCH })
            .await
            .map_err(MakeError::Agent)?;
        reply = next;
        cost += res.cost.unwrap_or(0.0);
        rounds += 1;
        attempt += 1;
    }
    let Some((map, report)) = best else {
        let first: Vec<String> = last_problems.into_iter().take(5).collect();
        return Err(MakeError::Unreadable(format!("{who}'s map couldn't be read: {}", first.join("; "))));
    };
    Ok(MakeResult { map, report, session_id: res.session_id, cost, rounds })
}
