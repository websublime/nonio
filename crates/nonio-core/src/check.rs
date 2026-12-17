//! The checker: decides which claims in a map the code actually backs. It reads the repo and never writes. One
//! function, used everywhere a map reaches a person. No model calls.
//!
//! Facts come from an
//! [`Extractor`] (D12); the checker never learns which backend produced them.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;

use indexmap::IndexMap;
use nonio_facts::{
    client_sites, compose_service_at, find_fetch_sites, gateway_target, is_loopback, match_route, matches_any,
    service_links, settle_calls, site_route, squash, unique_route, wrapper_called, CallFact, EntryKind, Extractor,
    FetchSite, FileFacts, RepoView, RouteFact, SourceFile, SpringConfig, SymbolFact, Through,
};
use regex::Regex;
use serde::Serialize;

use crate::base::{commit_info, line_diff, BaseReader};
use crate::format::{
    split_root, CodeMap, EdgeKind, Evidence, MapAbsence, MapEdge, MapNode, NodeKind, ProposalKind, Root,
};
use crate::repo::{is_secret_path, list_repo_files, Reader, RepoReader, DEFAULT_IGNORE};
use crate::screens::{check_page, check_screen, PageCheck, ScreenCheck};

/// Whether the code backs a claim. `Proposed` is only for a box or arrow that carries a proposal: it isn't in the
/// code, and the proposal says it shouldn't be (an addition not built yet, or a change or removal already made).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Confirmed,
    Unconfirmed,
    Proposed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProposalState {
    Pending,
    Done,
}

/// Where a proposal stands, computed from the repo like everything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ProposalCheck {
    pub kind: ProposalKind,
    pub state: ProposalState,
}

/// `Fact`: the extracted code facts back the claim. `Text`: the cited lines say what the claim says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Proof {
    Fact,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceCheck {
    pub file: String,
    pub line: usize,
    pub ok: bool,
    pub found_at: Option<usize>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    Added,
    Changed,
    Removed,
}

/// On a map of a change: how this box or arrow differs from that commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChangeCheck {
    pub kind: ChangeKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClaimCheck {
    pub status: Status,
    pub proof: Option<Proof>,
    pub evidence: Vec<EvidenceCheck>,
    pub reasons: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposal: Option<ProposalCheck>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<ChangeCheck>,
}

/// What a map of a change is compared with. `commit` is `None` when `ref` names no commit in this repo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SinceCheck {
    #[serde(rename = "ref")]
    pub reference: String,
    pub commit: Option<String>,
    pub date: Option<String>,
    pub subject: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FoundAt {
    pub file: String,
    pub line: usize,
}

/// `searched` is how many files the search covered, so a person can judge whether it looked widely enough.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AbsenceCheck {
    pub status: Status,
    pub found: u64,
    pub searched: usize,
    pub locations: Vec<FoundAt>,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum TourStatus {
    #[serde(rename = "ok")]
    Ok,
    #[serde(rename = "mentions-unconfirmed")]
    MentionsUnconfirmed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TourCheck {
    pub status: TourStatus,
    pub unconfirmed: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct ProposalCount {
    pub pending: usize,
    pub done: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct ChangeCount {
    pub added: usize,
    pub changed: usize,
    pub removed: usize,
}

/// `claims` counts what the map says about the code as it is; what is only proposed is under `proposals`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub claims: usize,
    pub confirmed: usize,
    pub unconfirmed: usize,
    pub proposals: ProposalCount,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changes: Option<ChangeCount>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CheckReport {
    pub nodes: IndexMap<String, ClaimCheck>,
    pub edges: IndexMap<String, ClaimCheck>,
    pub absences: IndexMap<String, AbsenceCheck>,
    pub tour: IndexMap<String, TourCheck>,
    /// By box id, for boxes that carry a screen. Not counted as claims: a screen that fails is simply not shown.
    pub screens: IndexMap<String, ScreenCheck>,
    pub summary: Summary,
    /// Only on a map of a change.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<SinceCheck>,
}

/// How far a cited line may have moved and still count, unless a caller says otherwise.
pub const DEFAULT_LINE_WINDOW: usize = 3;

#[derive(Debug, Clone)]
pub struct CheckOptions {
    /// Extra globs to leave out of searches (build output and nonio's own folder are always left out).
    pub ignore: Vec<String>,
    /// How far a cited line may have moved and still count.
    pub line_window: usize,
}

impl Default for CheckOptions {
    fn default() -> Self {
        Self { ignore: Vec::new(), line_window: DEFAULT_LINE_WINDOW }
    }
}

const MAX_LOCATIONS: usize = 20;

fn file_of(symbol: &str) -> &str {
    &symbol[..symbol.find('#').unwrap_or(0)]
}

fn within(from: &str, symbol: &str) -> bool {
    from == symbol || from.strip_prefix(symbol).is_some_and(|rest| rest.starts_with('.'))
}

fn short(text: &str) -> String {
    if text.encode_utf16().count() > 60 {
        format!("{}…", text.chars().take(57).collect::<String>())
    } else {
        text.to_string()
    }
}

/// The repo as an extractor sees it: one version of the files, and the working tree for files that version
/// doesn't decide (so a commit's imports resolve as they did in that commit).
struct View<'a> {
    repo: &'a dyn Reader,
    fallback: Option<&'a dyn Reader>,
}

impl RepoView for View<'_> {
    fn exists(&self, path: &str) -> bool {
        self.repo.has(path) || self.fallback.is_some_and(|f| f.has(path))
    }
    fn text(&self, path: &str) -> Option<Rc<str>> {
        self.repo.text(path)
    }
}

/// Facts per file, extracted on demand and cached for one check.
pub struct Facts<'a> {
    view: View<'a>,
    extractor: &'a dyn Extractor,
    cache: RefCell<HashMap<String, Option<Rc<FileFacts>>>>,
    routes: std::cell::OnceCell<Rc<[RouteFact]>>,
    apps: std::cell::OnceCell<Rc<[App]>>,
    sites: RefCell<HashMap<String, Rc<[FetchSite]>>>,
    /// The code files of each container folder of the map being checked (one map per check).
    held: RefCell<HashMap<String, Rc<[String]>>>,
    boxes: std::cell::OnceCell<Rc<[Container]>>,
}

/// A Spring Boot application of the repo: the folder of its build file and what its configuration says.
#[derive(Debug, Clone)]
struct App {
    folder: String,
    config: SpringConfig,
}

/// Build files that make a folder an application (D36).
const BUILD_FILES: [&str; 3] = ["pom.xml", "build.gradle", "build.gradle.kts"];

impl<'a> Facts<'a> {
    fn new(repo: &'a dyn Reader, fallback: Option<&'a dyn Reader>, extractor: &'a dyn Extractor) -> Self {
        Self {
            view: View { repo, fallback },
            extractor,
            cache: RefCell::default(),
            routes: Default::default(),
            apps: Default::default(),
            sites: RefCell::default(),
            held: RefCell::default(),
            boxes: Default::default(),
        }
    }

    /// The Spring Boot applications of this version of the repo: every configuration file with settings, under the
    /// nearest folder with a build file (one with none belongs to no application and is left out).
    fn apps(&self) -> Rc<[App]> {
        self.apps
            .get_or_init(|| {
                let files = self.view.repo.list();
                let mut out = Vec::new();
                for p in files.iter().filter(|p| is_spring_config(p)) {
                    let Some(config) = self.get(p).and_then(|f| f.spring.clone()) else { continue };
                    let mut dir = p.as_str();
                    let folder = loop {
                        let Some(i) = dir.rfind('/') else {
                            break BUILD_FILES.iter().any(|b| self.view.repo.has(b)).then(String::new);
                        };
                        dir = &dir[..i];
                        if BUILD_FILES.iter().any(|b| self.view.repo.has(&format!("{dir}/{b}"))) {
                            break Some(dir.to_string());
                        }
                    };
                    if let Some(folder) = folder {
                        out.push(App { folder, config });
                    }
                }
                out.into()
            })
            .clone()
    }

    /// Every route of this version of the repo, read from each code file once, when a check first needs them.
    fn all_routes(&self) -> Rc<[RouteFact]> {
        self.routes
            .get_or_init(|| {
                let files = self.view.repo.list();
                let code =
                    files.iter().filter(|p| ROUTE_FILES.iter().any(|ext| p.ends_with(ext)) && !is_secret_path(p));
                code.filter_map(|p| self.get(p)).flat_map(|f| f.routes.clone()).collect()
            })
            .clone()
    }

    /// Facts for a file this version of the code can read; a file the extractor has nothing for has empty facts.
    pub fn get(&self, file: &str) -> Option<Rc<FileFacts>> {
        if let Some(hit) = self.cache.borrow().get(file) {
            return hit.clone();
        }
        let facts = self.view.repo.text(file).map(|text| {
            Rc::new(self.extractor.extract(&self.view, file, &text).unwrap_or_else(|| FileFacts::empty(file)))
        });
        self.cache.borrow_mut().insert(file.to_string(), facts.clone());
        facts
    }

    /// Calls made in `file`, settled against the symbols of `file` and `others`.
    fn calls(&self, file: &str, others: &[&str]) -> Vec<CallFact> {
        let Some(own) = self.get(file) else {
            return Vec::new();
        };
        let mut names: HashMap<String, HashSet<String>> = HashMap::new();
        for p in std::iter::once(file).chain(others.iter().copied()) {
            if let Some(f) = self.get(p) {
                names.insert(p.to_string(), f.symbols.iter().map(|s| s.name.clone()).collect());
            }
        }
        settle_calls(&own.calls, |f| names.get(f))
    }

    fn symbol(&self, symbol: &str) -> Option<SymbolFact> {
        self.get(file_of(symbol))?.symbols.iter().find(|s| s.id == symbol).cloned()
    }
}

fn is_spring_config(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    ["application", "bootstrap"]
        .iter()
        .any(|s| ["yml", "yaml", "properties"].iter().any(|e| name == format!("{s}.{e}")))
}

fn in_folder(file: &str, folder: &str) -> bool {
    folder.is_empty() || file.strip_prefix(folder).is_some_and(|r| r.starts_with('/'))
}

/// The route a site in a Spring Cloud Gateway application reaches through it (D37): the gateway route of the
/// application the site is in takes the request, `lb://<name>` names exactly one application of the repo by its
/// `spring.application.name`, and the path left after `StripPrefix` (behind that application's base path) matches
/// one of its routes. `None` when no gateway route takes the request. `Some(None)` when one does but the request
/// can't be followed, or the gateway application's own routes also match it.
fn through_gateway(side: &Side<'_>, site: &FetchSite) -> Option<Option<RouteFact>> {
    if site.host.as_deref().is_some_and(|h| !is_loopback(h)) {
        return None;
    }
    let apps = side.facts.apps();
    let gw = apps
        .iter()
        .filter(|a| !a.config.gateway.is_empty() && in_folder(&site.file, &a.folder))
        .max_by_key(|a| a.folder.len())?;
    let (route, down) = gateway_target(&gw.config.gateway, &site.method, &site.url)?;
    let all = side.facts.all_routes();
    let own: Vec<RouteFact> = all.iter().filter(|r| in_folder(&r.file, &gw.folder)).cloned().collect();
    if site_route(site, &own).is_some() {
        return Some(None);
    }
    let mut named = apps.iter().filter(|a| a.config.name.as_deref() == Some(route.service.as_str()));
    let (Some(target), None) = (named.next(), named.next()) else { return Some(None) };
    let down = format!("{}{down}", target.config.base_path.as_deref().unwrap_or("").trim_end_matches('/'));
    let theirs: Vec<RouteFact> = all.iter().filter(|r| in_folder(&r.file, &target.folder)).cloned().collect();
    Some(match_route(&site.method, &down, false, &theirs).map(|(r, _)| r.clone()))
}

/// The route a site with a literal host that isn't loopback reaches (D37): the host (port dropped) names exactly
/// one application of the repo, by its `spring.application.name` (as a service-discovery client or a Kubernetes
/// service would) or as a service of a compose file built from a folder of the repo, and the path (behind a Spring
/// application's base path) matches one of the routes in that folder. `None` when the site has no such host.
/// `Some(None)` when it has one but no single application or route answers to it.
fn by_host(side: &Side<'_>, site: &FetchSite) -> Option<Option<RouteFact>> {
    let host = site.host.as_deref().filter(|h| !is_loopback(h))?;
    let name = host.split(':').next().unwrap_or(host);
    // Where the code of what answers to the name is, and the path in front of its routes.
    let mut targets: Vec<(String, String)> = Vec::new();
    for a in side.facts.apps().iter().filter(|a| a.config.name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(name)))
    {
        targets.push((a.folder.clone(), a.config.base_path.clone().unwrap_or_default()));
    }
    let mut image_only = false;
    for s in compose_services(side).iter().filter(|s| s.name.eq_ignore_ascii_case(name)) {
        match &s.build {
            // The service a Spring application of that name runs as is the same target.
            Some(folder) if targets.iter().any(|(f, _)| f == folder) => {}
            Some(folder) => targets.push((folder.clone(), String::new())),
            None => image_only = true,
        }
    }
    let [(folder, base)] = targets.as_slice() else { return Some(None) };
    if image_only {
        return Some(None);
    }
    let url = format!("{}{}", base.trim_end_matches('/'), site.url);
    let all = side.facts.all_routes();
    let theirs: Vec<RouteFact> = all.iter().filter(|r| in_folder(&r.file, folder)).cloned().collect();
    Some(match_route(&site.method, &url, site.exact, &theirs).map(|(r, _)| r.clone()))
}

/// Every service of every compose file of this version of the repo.
fn compose_services(side: &Side<'_>) -> Vec<nonio_facts::ComposeService> {
    let mut out = Vec::new();
    for p in side.repo.list().iter().filter(|p| p.ends_with(".yml") || p.ends_with(".yaml")) {
        if let Some(f) = side.facts.get(p) {
            out.extend(f.services.iter().cloned());
        }
    }
    out
}

/// Languages with no `fetch` of their own: a function of that name there is the repo's (D16).
const NO_FETCH: [&str; 6] = [".go", ".rs", ".java", ".kt", ".kts", ".py"];

/// Extensions of the files an extractor may find routes in.
const ROUTE_FILES: [&str; 15] =
    [".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts", ".vue", ".java", ".kt", ".kts", ".py", ".go", ".rs"];

/// One version of the code: the working tree, or the commit a map of a change is compared with.
pub struct Side<'a> {
    pub repo: &'a dyn Reader,
    pub facts: Facts<'a>,
}

/// The readers for both versions of the code a map is read against. Build once, then take [`Sides::now`] and
/// [`Sides::base`].
pub struct Readers {
    pub now: RepoReader,
    /// Set when the map has `since` and it names a commit here.
    pub base: Option<BaseReader>,
}

impl Readers {
    pub fn new(map_since: Option<&str>, root: &Path) -> std::io::Result<Self> {
        let now = RepoReader::new(root)?;
        let base = map_since.and_then(|since| BaseReader::new(now.root(), since));
        Ok(Self { now, base })
    }

    pub fn sides<'a>(&'a self, extractor: &'a dyn Extractor) -> (Side<'a>, Option<Side<'a>>) {
        let now = Side { repo: &self.now, facts: Facts::new(&self.now, None, extractor) };
        let base = self
            .base
            .as_ref()
            .map(|b| Side { repo: b as &dyn Reader, facts: Facts::new(b, Some(&self.now), extractor) });
        (now, base)
    }
}

struct Compare<'s, 'a> {
    reference: &'s str,
    base: Option<&'s Side<'a>>,
}

/// Check every claim of a map of one root against the repo at `root`, with facts from `extractor`.
fn check_one(
    map: &CodeMap,
    root: &Path,
    extractor: &dyn Extractor,
    options: &CheckOptions,
) -> std::io::Result<CheckReport> {
    let readers = Readers::new(map.since.as_deref(), root)?;
    let (now, base) = readers.sides(extractor);
    let window = options.line_window;
    let cmp = map.since.as_deref().map(|reference| Compare { reference, base: base.as_ref() });
    let by_id: HashMap<&str, &MapNode> = map.nodes.iter().map(|n| (n.id.as_str(), n)).collect();

    let mut nodes = IndexMap::new();
    for n in &map.nodes {
        nodes.insert(n.id.clone(), check_node(n, &now, cmp.as_ref(), window));
    }
    let mut edges = IndexMap::new();
    for e in &map.edges {
        edges.insert(e.id.clone(), check_edge(e, &by_id, &now, cmp.as_ref(), window));
    }
    let mut absences = IndexMap::new();
    if !map.absences.is_empty() {
        let ignore: Vec<String> =
            DEFAULT_IGNORE.iter().map(|s| s.to_string()).chain(options.ignore.iter().cloned()).collect();
        let files: Vec<String> =
            list_repo_files(now.repo.root(), &ignore).into_iter().filter(|f| !is_secret_path(f)).collect();
        for a in &map.absences {
            absences.insert(a.id.clone(), check_absence(a, now.repo, &files));
        }
    }

    // A page is checked once, however many boxes show it.
    let page_checks: RefCell<HashMap<String, Option<PageCheck>>> = RefCell::default();
    let imports_of = |file: &str| -> Vec<String> {
        now.facts
            .get(file)
            .map(|f| f.imports.iter().map(|i| i.to.clone()).filter(|to| !to.starts_with("vendor:")).collect())
            .unwrap_or_default()
    };
    let page_of = |id: &str| -> Option<PageCheck> {
        if let Some(hit) = page_checks.borrow().get(id) {
            return hit.clone();
        }
        let checked = map.pages.iter().flatten().find(|p| p.id == id).map(|p| check_page(p, now.repo, &imports_of));
        page_checks.borrow_mut().insert(id.to_string(), checked.clone());
        checked
    };
    let mut screens = IndexMap::new();
    for n in &map.nodes {
        if let Some(sc) = check_screen(n, now.repo, &page_of) {
            screens.insert(n.id.clone(), sc);
        }
    }

    let tour = tour_of(map, &nodes, &edges, &absences);

    let summary = summary_of(&nodes, &edges, &absences, cmp.is_some());
    let since = cmp.as_ref().map(|c| {
        let commit = readers.base.as_ref().map(|b| b.commit().to_string());
        let info = commit.as_deref().map(|commit| commit_info(readers.now.root(), commit)).unwrap_or_default();
        SinceCheck { reference: c.reference.to_string(), commit, date: info.date, subject: info.subject }
    });
    Ok(CheckReport { nodes, edges, absences, tour, screens, summary, since })
}

type Claims = IndexMap<String, ClaimCheck>;

/// Whether each tour stop points only at confirmed claims.
fn tour_of(
    map: &CodeMap,
    nodes: &Claims,
    edges: &Claims,
    absences: &IndexMap<String, AbsenceCheck>,
) -> IndexMap<String, TourCheck> {
    let mut tour = IndexMap::new();
    for t in &map.tour {
        let unconfirmed: Vec<String> = t
            .focus
            .nodes
            .iter()
            .flatten()
            .filter(|id| nodes.get(*id).is_some_and(|c: &ClaimCheck| c.status == Status::Unconfirmed))
            .chain(
                t.focus
                    .edges
                    .iter()
                    .flatten()
                    .filter(|id| edges.get(*id).is_some_and(|c: &ClaimCheck| c.status == Status::Unconfirmed)),
            )
            .chain(
                t.focus
                    .absences
                    .iter()
                    .flatten()
                    .filter(|id| absences.get(*id).is_none_or(|c: &AbsenceCheck| c.status != Status::Confirmed)),
            )
            .cloned()
            .collect();
        let status = if unconfirmed.is_empty() { TourStatus::Ok } else { TourStatus::MentionsUnconfirmed };
        tour.insert(t.id.clone(), TourCheck { status, unconfirmed });
    }

    tour
}

fn summary_of(
    nodes: &Claims,
    edges: &Claims,
    absences: &IndexMap<String, AbsenceCheck>,
    with_changes: bool,
) -> Summary {
    let statuses: Vec<Status> = nodes
        .values()
        .map(|c| c.status)
        .chain(edges.values().map(|c| c.status))
        .chain(absences.values().map(|c| c.status))
        .collect();
    let count = |s: Status| statuses.iter().filter(|x| **x == s).count();
    let claims = || nodes.values().chain(edges.values());
    let mut proposals = ProposalCount::default();
    for p in claims().filter_map(|c| c.proposal) {
        match p.state {
            ProposalState::Pending => proposals.pending += 1,
            ProposalState::Done => proposals.done += 1,
        }
    }
    let changes = with_changes.then(|| {
        let mut c = ChangeCount::default();
        for k in claims().filter_map(|c| c.change.as_ref().map(|x| x.kind)) {
            match k {
                ChangeKind::Added => c.added += 1,
                ChangeKind::Changed => c.changed += 1,
                ChangeKind::Removed => c.removed += 1,
            }
        }
        c
    });
    let (confirmed, unconfirmed) = (count(Status::Confirmed), count(Status::Unconfirmed));
    Summary { claims: confirmed + unconfirmed, confirmed, unconfirmed, proposals, changes }
}

/// A root of a map besides the first (D20): its id in the map, the folder it is read from, and the facts of its code.
pub struct OtherRoot<'a> {
    pub id: &'a str,
    pub dir: &'a Path,
    pub extractor: &'a dyn Extractor,
}

/// Check every claim of `map` against the repo at `root`, with facts from `extractor`.
pub fn check(
    map: &CodeMap,
    root: &Path,
    extractor: &dyn Extractor,
    options: &CheckOptions,
) -> std::io::Result<CheckReport> {
    check_roots(map, root, extractor, &[], options)
}

/// Where a claim's code is: the first root (`None`), one other root, or more than one.
#[derive(Clone, PartialEq, Eq)]
enum Place {
    One(Option<String>),
    Several,
}

fn place_of<'m>(roots: Option<&[Root]>, files: impl Iterator<Item = &'m str>) -> Place {
    let mut at: Option<Option<&str>> = None;
    for f in files {
        let here = split_root(roots, f).0;
        match at {
            None => at = Some(here),
            Some(a) if a != here => return Place::Several,
            _ => {}
        }
    }
    Place::One(at.flatten().map(str::to_string))
}

/// Where an arrow's code is: its own evidence and both of its ends.
fn edge_place(roots: Option<&[Root]>, nodes: &HashMap<String, Place>, e: &MapEdge) -> Place {
    let ends = [&e.from, &e.to].into_iter().filter_map(|id| nodes.get(id.as_str()).cloned());
    let own = (!e.evidence.is_empty()).then(|| place_of(roots, e.evidence.iter().map(|x| x.file.as_str())));
    let mut at: Option<Place> = None;
    for p in own.into_iter().chain(ends) {
        if p == Place::Several {
            return p;
        }
        match &at {
            None => at = Some(p),
            Some(a) if *a != p => return Place::Several,
            _ => {}
        }
    }
    at.unwrap_or(Place::One(None))
}

/// The root a box is checked in: the root of its symbol, else of its first cited line. A box may cite lines in other
/// roots too (a container's manifest here, its compose service there); those are read in their own roots. Only a
/// symbol in one root and a first line in another can't be placed.
fn node_place(roots: Option<&[Root]>, n: &MapNode) -> Place {
    let sym = n.symbol.as_deref().map(|s| split_root(roots, file_of(s)).0);
    let first = n.evidence.first().map(|e| split_root(roots, &e.file).0);
    match (sym, first) {
        (Some(s), Some(f)) if s != f => Place::Several,
        (s, f) => Place::One(s.or(f).flatten().map(str::to_string)),
    }
}

fn strip<'p>(roots: Option<&[Root]>, path: &'p str) -> &'p str {
    split_root(roots, path).1
}

/// `c` with the lines a box cites outside its own root read in theirs (D20).
fn with_lines_elsewhere(
    mut c: ClaimCheck,
    lines: &[&Evidence],
    declared: Option<&[Root]>,
    root: &Path,
    roots: &[OtherRoot<'_>],
    window: usize,
) -> ClaimCheck {
    for e in lines {
        let (id, rel) = split_root(declared, &e.file);
        let dir = match id {
            None => Some(root),
            Some(id) => roots.iter().find(|r| r.id == id).map(|r| r.dir),
        };
        let local = Evidence { file: rel.to_string(), ..(*e).clone() };
        let mut x = match dir.map(RepoReader::new) {
            Some(Ok(reader)) => check_evidence(&reader, &local, window),
            _ => EvidenceCheck {
                file: rel.to_string(),
                line: e.line,
                ok: false,
                found_at: None,
                reason: Some("that root isn't here to read".into()),
            },
        };
        x.file = e.file.clone();
        if !x.ok {
            c.reasons.extend(evidence_reasons(std::slice::from_ref(&x)));
            c.status = Status::Unconfirmed;
        }
        c.evidence.push(x);
    }
    c
}

/// Check every claim of a map that may read several roots (D20). Each box and arrow is checked in the root its code
/// is in, against that root's facts, as a map of that root alone; `roots` holds the roots after the first that are
/// here to read. Gaps, screens and pages are read in the first root.
pub fn check_roots(
    map: &CodeMap,
    root: &Path,
    extractor: &dyn Extractor,
    roots: &[OtherRoot<'_>],
    options: &CheckOptions,
) -> std::io::Result<CheckReport> {
    let declared = map.roots.as_deref();
    let Some(others) = declared.filter(|r| r.len() > 1).map(|r| &r[1..]) else {
        return check_one(map, root, extractor, options);
    };
    let node_place: HashMap<String, Place> =
        map.nodes.iter().map(|n| (n.id.clone(), node_place(declared, n))).collect();
    let root_of = |p: &str| split_root(declared, p).0.map(str::to_string);
    let in_place = |e: &Evidence, n: &MapNode| Place::One(root_of(&e.file)) == node_place[&n.id];
    let edge_place = |e: &MapEdge| edge_place(declared, &node_place, e);
    let home_place = Place::One(None);

    // The first root: everything but the boxes and arrows of other roots.
    let mut home = map.clone();
    home.nodes.retain(|n| node_place[&n.id] == home_place);
    for n in &mut home.nodes {
        let keep: Vec<Evidence> = n.evidence.iter().filter(|e| in_place(e, n)).cloned().collect();
        n.evidence = keep;
    }
    home.edges.retain(|e| edge_place(e) == home_place);
    let mut report = check_one(&home, root, extractor, options)?;

    let mut checked: HashMap<String, ClaimCheck> = HashMap::new();
    let mut checked_edges: HashMap<String, ClaimCheck> = HashMap::new();
    for decl in others {
        let id = decl.id.as_str();
        let here = Place::One(Some(id.to_string()));
        let mut sub = map.clone();
        sub.nodes.retain(|n| node_place[&n.id] == here);
        sub.edges.retain(|e| edge_place(e) == here);
        if sub.nodes.is_empty() && sub.edges.is_empty() {
            continue;
        }
        let Some(other) = roots.iter().find(|r| r.id == id) else {
            let why = format!(
                "root \"{id}\" isn't here to read: declare it in .nonio/roots.json and run `nonio roots update`"
            );
            for n in &sub.nodes {
                checked.insert(n.id.clone(), fail(Vec::new(), vec![why.clone()]));
            }
            for e in &sub.edges {
                checked_edges.insert(e.id.clone(), fail(Vec::new(), vec![why.clone()]));
            }
            continue;
        };
        for n in &mut sub.nodes {
            n.symbol = n.symbol.as_deref().map(|s| strip(declared, s).to_string());
            let keep: Vec<Evidence> = n.evidence.iter().filter(|e| in_place(e, n)).cloned().collect();
            n.evidence = keep;
            for e in &mut n.evidence {
                e.file = strip(declared, &e.file).to_string();
            }
            n.screen = None;
        }
        for e in &mut sub.edges {
            for x in &mut e.evidence {
                x.file = strip(declared, &x.file).to_string();
            }
        }
        sub.roots = None;
        sub.since = decl.since.clone();
        sub.absences.clear();
        sub.tour.clear();
        sub.pages = None;
        let r = check_one(&sub, other.dir, other.extractor, options)?;
        let prefix = |mut c: ClaimCheck| {
            for e in &mut c.evidence {
                e.file = format!("{id}:{}", e.file);
            }
            c.reasons = c.reasons.into_iter().map(|x| format!("{id}: {x}")).collect();
            c
        };
        checked.extend(r.nodes.into_iter().map(|(k, c)| (k, prefix(c))));
        checked_edges.extend(r.edges.into_iter().map(|(k, c)| (k, prefix(c))));
    }

    // In the map's order, with what no one root can prove yet.
    let mut nodes = IndexMap::new();
    for n in &map.nodes {
        let c = match &node_place[&n.id] {
            Place::Several => {
                fail(Vec::new(), vec!["a box's symbol and its first cited line are in different roots".into()])
            }
            Place::One(None) => report.nodes.shift_remove(&n.id).expect("checked in the first root"),
            Place::One(Some(_)) => checked.remove(&n.id).expect("checked in its root"),
        };
        // Lines the box cites in other roots, each read in its own.
        let c = match &node_place[&n.id] {
            Place::One(_) => {
                let away: Vec<&Evidence> = n.evidence.iter().filter(|e| !in_place(e, n)).collect();
                with_lines_elsewhere(c, &away, declared, root, roots, options.line_window)
            }
            Place::Several => c,
        };
        nodes.insert(n.id.clone(), c);
    }
    // Arrows between roots (Q12), read with every root's code at once. A request arrow proven inside one root is read
    // again against every root: a path that also fits a route in another repo proves nothing.
    let readable = |p: &Place| match p {
        Place::One(None) => true,
        Place::One(Some(id)) => roots.iter().any(|r| r.id == id),
        Place::Several => false,
    };
    let crossing: Vec<&MapEdge> = map
        .edges
        .iter()
        .filter(|e| edge_place(e) == Place::Several)
        .filter(|e| [&e.from, &e.to].iter().all(|id| node_place.get(id.as_str()).is_some_and(|p| *p != Place::Several)))
        .collect();
    let recheck: Vec<&MapEdge> = map
        .edges
        .iter()
        .filter(|e| e.kind == EdgeKind::Request && !roots.is_empty() && readable(&edge_place(e)))
        .filter(|e| {
            let c = report.edges.get(&e.id).or_else(|| checked_edges.get(&e.id));
            c.is_some_and(|c| c.status == Status::Confirmed && c.proof == Some(Proof::Fact))
        })
        .collect();
    let mut across: HashMap<String, ClaimCheck> = HashMap::new();
    if !crossing.is_empty() || !recheck.is_empty() {
        let mut readers: Vec<(Option<String>, Readers, &dyn Extractor)> =
            vec![(None, Readers::new(None, root)?, extractor)];
        for r in roots {
            readers.push((Some(r.id.to_string()), Readers::new(None, r.dir)?, r.extractor));
        }
        let sides: Vec<RootSide> = readers
            .iter()
            .map(|(id, r, x)| {
                let nodes = map
                    .nodes
                    .iter()
                    .filter(|n| node_place[&n.id] == Place::One(id.clone()))
                    .map(|n| {
                        let mut n = n.clone();
                        let place = node_place[&n.id].clone();
                        n.evidence.retain(|e| Place::One(root_of(&e.file)) == place);
                        n.symbol = n.symbol.as_deref().map(|s| strip(declared, s).to_string());
                        for e in &mut n.evidence {
                            e.file = strip(declared, &e.file).to_string();
                        }
                        (n.id.clone(), n)
                    })
                    .collect();
                RootSide { id: id.clone(), side: r.sides(*x).0, nodes }
            })
            .collect();
        for e in crossing {
            across.insert(e.id.clone(), check_cross(e, declared, &sides, options.line_window));
        }
        let ends = |id: &str| sides.iter().find_map(|r| r.nodes.get(id).map(|n| (r, n)));
        for e in recheck {
            let (Some((a, from)), Some((b, to))) = (ends(&e.from), ends(&e.to)) else { continue };
            if let Err((true, why)) = cross_request(a, from, b, to, &sides, options.line_window) {
                let c = report.edges.get_mut(&e.id).or_else(|| checked_edges.get_mut(&e.id)).expect("checked");
                c.status = Status::Unconfirmed;
                c.reasons.push(why);
            }
        }
    }
    let mut edges = IndexMap::new();
    for e in &map.edges {
        let c = match edge_place(e) {
            Place::Several => across.remove(&e.id).unwrap_or_else(|| {
                fail(Vec::new(), vec!["an arrow to or from a box that cites code in more than one root".into()])
            }),
            Place::One(None) => report.edges.shift_remove(&e.id).expect("checked in the first root"),
            Place::One(Some(_)) => checked_edges.remove(&e.id).expect("checked in its root"),
        };
        edges.insert(e.id.clone(), c);
    }
    let with_changes = map.since.is_some() || others.iter().any(|r| r.since.is_some());
    report.tour = tour_of(map, &nodes, &edges, &report.absences);
    report.summary = summary_of(&nodes, &edges, &report.absences, with_changes);
    report.nodes = nodes;
    report.edges = edges;
    Ok(report)
}

/// One root's code, read for arrows between roots: its id (`None` for the first), its side, and its boxes with the
/// root's prefix taken off their paths.
struct RootSide<'a> {
    id: Option<String>,
    side: Side<'a>,
    nodes: HashMap<String, MapNode>,
}

impl RootSide<'_> {
    fn containers(&self, window: usize) -> Vec<Container> {
        self.nodes.values().filter_map(|n| container_of(n, &self.side, window)).collect()
    }
}

/// An arrow between two roots (Q12). A `then` arrow is proven by its cited lines, each read in its own root. A
/// `request` arrow is proven when a request the `from` box makes (in its own root, as within one root) reaches a
/// route of the `to` box in the other root: by a literal host that names exactly one application of all the roots,
/// or by its path when that path fits routes of the `to` box and of no other box or root. Calls and imports don't
/// cross repos.
fn check_cross(e: &MapEdge, roots: Option<&[Root]>, sides: &[RootSide<'_>], window: usize) -> ClaimCheck {
    let side_of = |id: Option<&str>| sides.iter().find(|r| r.id.as_deref() == id);
    let evidence: Vec<EvidenceCheck> = e
        .evidence
        .iter()
        .map(|x| {
            let (id, rel) = split_root(roots, &x.file);
            let local = Evidence { file: rel.to_string(), ..x.clone() };
            let mut c = match side_of(id) {
                Some(r) => check_evidence(r.side.repo, &local, window),
                None => EvidenceCheck {
                    file: rel.to_string(),
                    line: x.line,
                    ok: false,
                    found_at: None,
                    reason: Some("that root isn't here to read".into()),
                },
            };
            c.file = x.file.clone();
            c
        })
        .collect();
    let mut reasons = evidence_reasons(&evidence);
    let ends = |id: &str| sides.iter().find_map(|r| r.nodes.get(id).map(|n| (r, n)));
    let (Some((a, from)), Some((b, to))) = (ends(&e.from), ends(&e.to)) else {
        reasons.push("an end of this arrow is in a root that isn't here to read".into());
        return fail(evidence, reasons);
    };
    match e.kind {
        EdgeKind::Then => return result(evidence, reasons, Proof::Text),
        EdgeKind::Request => {}
        _ => {
            reasons.push(format!(
                "a {} arrow can't go from one repo to another: code in two repos talks through requests",
                e.kind.as_str()
            ));
            return fail(evidence, reasons);
        }
    }
    if !reasons.is_empty() {
        return result(evidence, reasons, Proof::Text);
    }
    if let Err((_, why)) = cross_request(a, from, b, to, sides, window) {
        reasons.push(why);
    }
    result(evidence, reasons, Proof::Fact)
}

fn cross_request(
    a: &RootSide<'_>,
    from: &MapNode,
    b: &RootSide<'_>,
    to: &MapNode,
    sides: &[RootSide<'_>],
    window: usize,
) -> Result<(), (bool, String)> {
    let name = |r: &RootSide<'_>, n: &MapNode| {
        format!("{}{}", r.id.as_deref().map(|i| format!("{i}:")).unwrap_or_default(), n.id)
    };
    let (a_boxes, b_boxes) = (a.containers(window), b.containers(window));
    let (ca, cb) = (container_of(from, &a.side, window), container_of(to, &b.side, window));
    // The requests the `from` box makes, and the routes of the `to` box.
    let (sites, theirs): (Vec<FetchSite>, Vec<RouteFact>) = match (&ca, &cb) {
        (Some(ca), Some(cb)) => {
            let (Some(fa), Some(fb)) = (ca.folder.as_deref(), cb.folder.as_deref()) else {
                return Err((
                    false,
                    "this version of nonio doesn't prove an arrow between repos to or from a service that only runs an image"
                        .into(),
                ));
            };
            let sites =
                held_files(&a.side, fa, &a_boxes).iter().flat_map(|f| file_sites(&a.side, f).to_vec()).collect();
            let routes =
                b.side.facts.all_routes().iter().filter(|r| owner(&r.file, &b_boxes) == Some(fb)).cloned().collect();
            (sites, routes)
        }
        (None, None) => {
            let file = |n: &MapNode| n.symbol.as_deref().map(file_of).unwrap_or(&n.evidence[0].file).to_string();
            let boxes: HashSet<&str> = a
                .nodes
                .values()
                .filter_map(|n| n.symbol.as_deref())
                .filter(|s| Some(*s) != from.symbol.as_deref())
                .collect();
            let sites = reached(&a.side, &file(from), from.symbol.as_deref(), &boxes)
                .iter()
                .flat_map(|(f, sym)| {
                    file_sites(&a.side, f)
                        .iter()
                        .filter(|s| sym.as_deref().is_none_or(|x| within(&s.from, x)))
                        .cloned()
                        .collect::<Vec<_>>()
                })
                .collect();
            let routes = b.side.facts.get(&file(to)).map(|f| f.routes.clone()).unwrap_or_default();
            let routes = routes.into_iter().filter(|r| to.symbol.is_none() || r.handler == to.symbol).collect();
            (sites, routes)
        }
        _ => {
            return Err((
                false,
                "an arrow between repos goes from a container to a container, or from a function to a route handler"
                    .into(),
            ))
        }
    };
    let mut ambiguous = false;
    for site in &sites {
        // A request the `from` root's gateway takes goes where the gateway sends it, in whichever root that is.
        if let Some(via) = gateway_across(a, site, sides) {
            if let Some((i, route)) = via {
                if std::ptr::eq(&sides[i], b) && theirs.contains(&route) {
                    return Ok(());
                }
            }
            continue;
        }
        if site.host.as_deref().is_some_and(|h| !is_loopback(h)) {
            // A literal host: it must name exactly one application of all the roots.
            let named: Vec<(usize, RouteFact)> = sides
                .iter()
                .enumerate()
                .filter_map(|(i, r)| match by_host(&r.side, site) {
                    Some(Some(route)) => Some((i, route)),
                    _ => None,
                })
                .collect();
            if let [(i, route)] = named.as_slice() {
                if std::ptr::eq(&sides[*i], b) && theirs.contains(route) {
                    return Ok(());
                }
            }
            continue;
        }
        // By path: every route of every root the request fits.
        let fits = |r: &RouteFact| route_fits_site(site, r);
        let mut inside = 0;
        let mut outside = 0;
        for r in sides {
            for route in r.side.facts.all_routes().iter().filter(|x| fits(x)) {
                if std::ptr::eq(r, b) && theirs.contains(route) {
                    inside += 1;
                } else {
                    outside += 1;
                }
            }
        }
        if inside == 0 {
            continue;
        }
        if outside > 0 || (site.loose && inside > 1) {
            ambiguous = true;
            continue;
        }
        return Ok(());
    }
    Err(if ambiguous {
        (
            true,
            format!(
                "the requests from {} that match a route of {} also match a route elsewhere, in this repo or another",
                name(a, from),
                name(b, to)
            ),
        )
    } else {
        (false, format!("no request from {} matches a route of {}", name(a, from), name(b, to)))
    })
}

/// [`through_gateway`] over every root (D20): the gateway is the `from` root's, and `lb://<name>` names exactly one
/// application of all the roots. `Some((root, route))` for the route it reaches, `Some(None)` when the gateway takes
/// the request but it can't be followed, `None` when no gateway route takes it.
fn gateway_across(a: &RootSide<'_>, site: &FetchSite, sides: &[RootSide<'_>]) -> Option<Option<(usize, RouteFact)>> {
    if site.host.as_deref().is_some_and(|h| !is_loopback(h)) {
        return None;
    }
    let apps = a.side.facts.apps();
    let gw = apps
        .iter()
        .filter(|x| !x.config.gateway.is_empty() && in_folder(&site.file, &x.folder))
        .max_by_key(|x| x.folder.len())?;
    let (route, down) = gateway_target(&gw.config.gateway, &site.method, &site.url)?;
    let own: Vec<RouteFact> =
        a.side.facts.all_routes().iter().filter(|r| in_folder(&r.file, &gw.folder)).cloned().collect();
    if site_route(site, &own).is_some() {
        return Some(None);
    }
    let named: Vec<(usize, App)> = sides
        .iter()
        .enumerate()
        .flat_map(|(i, r)| {
            r.side
                .facts
                .apps()
                .iter()
                .filter(|x| x.config.name.as_deref() == Some(route.service.as_str()))
                .map(|x| (i, x.clone()))
                .collect::<Vec<_>>()
        })
        .collect();
    let [(i, target)] = named.as_slice() else { return Some(None) };
    let down = format!("{}{down}", target.config.base_path.as_deref().unwrap_or("").trim_end_matches('/'));
    let theirs: Vec<RouteFact> =
        sides[*i].side.facts.all_routes().iter().filter(|r| in_folder(&r.file, &target.folder)).cloned().collect();
    Some(match_route(&site.method, &down, false, &theirs).map(|(r, _)| (*i, r.clone())))
}

/// Whether a request fits a route by its path, whatever the request's base (D37 loose sites included).
fn route_fits_site(site: &FetchSite, r: &RouteFact) -> bool {
    match_route(&site.method, &site.url, site.exact && !site.loose, std::slice::from_ref(r)).is_some()
}

/// A proposal the code has already settled: an addition it has, or a change or removal whose cited code isn't there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settled {
    pub id: String,
    /// `box` or `arrow`.
    pub what: &'static str,
    pub kind: ProposalKind,
    pub reasons: Vec<String>,
}

/// Proposals the code has already settled. On a map made earlier that is the proposal carried out; in a map being
/// written it is a mistake (the code was misread), so the maker and the explainer send these back.
pub fn settled_proposals(report: &CheckReport) -> Vec<Settled> {
    let of = |what: &'static str, group: &IndexMap<String, ClaimCheck>| -> Vec<Settled> {
        group
            .iter()
            .filter_map(|(id, c)| {
                c.proposal.filter(|p| p.state == ProposalState::Done).map(|p| Settled {
                    id: id.clone(),
                    what,
                    kind: p.kind,
                    reasons: c.reasons.clone(),
                })
            })
            .collect()
    };
    let mut out = of("box", &report.nodes);
    out.extend(of("arrow", &report.edges));
    out
}

/// Whether a cited line is in that version of the code, and where: on its line, a few lines off, or the one line of
/// the file that has its text.
pub fn check_evidence(repo: &dyn Reader, e: &Evidence, window: usize) -> EvidenceCheck {
    let at = |ok, found_at, reason| EvidenceCheck { file: e.file.clone(), line: e.line, ok, found_at, reason };
    let text = match repo.read(&e.file) {
        Ok(t) => t,
        Err(reason) => return at(false, None, Some(reason)),
    };
    let lines: Vec<&str> = text.split('\n').collect();
    let want = squash(&e.text);
    // Blank text is on every line, so it proves nothing.
    if want.is_empty() {
        return at(false, None, Some("the cited text is blank".into()));
    }
    let has = |n: usize| n >= 1 && lines.get(n - 1).is_some_and(|l| squash(l).contains(&want));
    for d in 0..=window {
        let tries: &[Option<usize>] = if d == 0 { &[Some(e.line)] } else { &[e.line.checked_sub(d), Some(e.line + d)] };
        for n in tries.iter().flatten() {
            if has(*n) {
                return at(true, Some(*n), None);
            }
        }
    }
    // Code moves (a fix above it, a new import). Text that appears on exactly one line of the file is still that line.
    let hits: Vec<usize> = (1..=lines.len()).filter(|n| has(*n)).collect();
    if hits.len() == 1 {
        return at(true, Some(hits[0]), None);
    }
    let reason = if hits.len() > 1 {
        format!(
            "\"{}\" isn't on line {} or near it, and appears {} times elsewhere in the file",
            short(&e.text),
            e.line,
            hits.len()
        )
    } else if e.line > lines.len() {
        format!("the file has only {} lines", lines.len())
    } else {
        format!("\"{}\" isn't on line {} or near it", short(&e.text), e.line)
    };
    at(false, None, Some(reason))
}

fn evidence_reasons(evidence: &[EvidenceCheck]) -> Vec<String> {
    evidence
        .iter()
        .filter(|x| !x.ok)
        .map(|x| format!("{}:{}: {}", x.file, x.line, x.reason.as_deref().unwrap_or("")))
        .collect()
}

fn result(evidence: Vec<EvidenceCheck>, reasons: Vec<String>, proof: Proof) -> ClaimCheck {
    let (status, proof) =
        if reasons.is_empty() { (Status::Confirmed, Some(proof)) } else { (Status::Unconfirmed, None) };
    ClaimCheck { status, proof, evidence, reasons, proposal: None, change: None }
}

fn fail(evidence: Vec<EvidenceCheck>, reasons: Vec<String>) -> ClaimCheck {
    ClaimCheck { status: Status::Unconfirmed, proof: None, evidence, reasons, proposal: None, change: None }
}

/// A box or arrow that carries a proposal, read from what the ordinary check found. An addition is in the code once
/// it checks out; a change or removal is pending while its cited code is still there.
fn as_proposal(kind: ProposalKind, mut c: ClaimCheck) -> ClaimCheck {
    let in_code = c.status == Status::Confirmed;
    // An addition is done once it is in the code; a change or removal once its cited code isn't.
    let done = (kind == ProposalKind::Add) == in_code;
    if !in_code {
        c.status = Status::Proposed;
    }
    c.proposal = Some(ProposalCheck { kind, state: if done { ProposalState::Done } else { ProposalState::Pending } });
    c
}

fn check_node(n: &MapNode, now: &Side<'_>, cmp: Option<&Compare<'_, '_>>, window: usize) -> ClaimCheck {
    if n.is_removed() {
        return check_gone(cmp, |side| check_node_now(n, side, window), || node_still_there(n, now));
    }
    let c = check_node_as_is(n, now, window);
    // Only what is in the code and isn't a proposal can have changed since.
    let Some(base) = cmp.and_then(|c| c.base) else {
        return c;
    };
    if n.proposed.is_some() || c.status != Status::Confirmed {
        return c;
    }
    match node_change(n, now, base) {
        Some(change) => ClaimCheck { change: Some(change), ..c },
        None => c,
    }
}

fn check_node_as_is(n: &MapNode, now: &Side<'_>, window: usize) -> ClaimCheck {
    let Some(p) = &n.proposed else {
        return check_node_now(n, now, window);
    };
    if p.kind != ProposalKind::Add {
        return as_proposal(p.kind, check_node_now(n, now, window));
    }
    // An addition is in the code once the function it names exists. Without a name there is nothing to look for.
    if n.symbol.is_none() {
        return as_proposal(
            ProposalKind::Add,
            fail(Vec::new(), vec!["it names no `symbol`, so the code can't show whether it has been built".into()]),
        );
    }
    let bare = MapNode { evidence: Vec::new(), ..n.clone() };
    as_proposal(ProposalKind::Add, check_node_now(&bare, now, window))
}

/// Code the map says was removed: it must check out against the commit the map is compared with, and no longer be
/// in the code now. Anything else is a claim that doesn't hold.
fn check_gone(
    cmp: Option<&Compare<'_, '_>>,
    at: impl Fn(&Side<'_>) -> ClaimCheck,
    still_there: impl Fn() -> bool,
) -> ClaimCheck {
    let Some(cmp) = cmp else {
        return fail(Vec::new(), vec!["the map names no commit (`since`) for this to have been removed after".into()]);
    };
    let Some(base) = cmp.base else {
        return fail(
            Vec::new(),
            vec![format!("\"{}\" isn't a commit in this repo, so there is nothing to compare with", cmp.reference)],
        );
    };
    let was = at(base);
    if was.status != Status::Confirmed {
        let reasons = was.reasons.iter().map(|r| format!("in the code as it was: {r}")).collect();
        return fail(was.evidence, reasons);
    }
    if still_there() {
        return fail(was.evidence, vec!["it is still in the code, so it wasn't removed (drop `removed`)".into()]);
    }
    ClaimCheck { change: Some(ChangeCheck { kind: ChangeKind::Removed, diff: None }), ..was }
}

/// Whether `text` is on some line of `file` in that version of the code.
fn has_line(side: &Side<'_>, file: &str, text: &str) -> bool {
    let Some(source) = side.repo.text(file) else {
        return false;
    };
    let want = squash(text);
    source.split('\n').any(|l| squash(l).contains(&want))
}

/// A removed box is still there while its function exists, or (when it names none) while any line it cites does.
fn node_still_there(n: &MapNode, now: &Side<'_>) -> bool {
    if let Some(sym) = &n.symbol {
        if now.facts.get(file_of(sym)).is_some() {
            return now.facts.symbol(sym).is_some();
        }
    }
    n.evidence.iter().any(|e| has_line(now, &e.file, &e.text))
}

fn span_text(text: &str, s: &SymbolFact) -> String {
    let end = s.span.end.min(text.len());
    text.get(s.span.start.min(end)..end).unwrap_or_default().to_string()
}

/// How a box that is in the code differs from the commit the map is compared with.
fn node_change(n: &MapNode, now: &Side<'_>, base: &Side<'_>) -> Option<ChangeCheck> {
    let added = Some(ChangeCheck { kind: ChangeKind::Added, diff: None });
    if let Some(sym) = &n.symbol {
        let file = file_of(sym);
        let cur = now.facts.symbol(sym);
        if cur.is_some() && !base.repo.has(file) {
            return added;
        }
        if let (Some(cur), Some(_)) = (&cur, base.facts.get(file)) {
            let Some(old) = base.facts.symbol(sym) else {
                return added;
            };
            if old.sig_hash == cur.sig_hash && old.body_hash == cur.body_hash {
                return None;
            }
            let before = span_text(&base.repo.text(file).unwrap_or_default(), &old);
            let after = span_text(&now.repo.text(file).unwrap_or_default(), cur);
            let diff = line_diff(&before, &after, 2, 60).filter(|d| !d.is_empty());
            return Some(ChangeCheck { kind: ChangeKind::Changed, diff });
        }
    }
    if n.evidence.is_empty() {
        return None;
    }
    if n.evidence.iter().all(|e| !base.repo.has(&e.file)) {
        return added;
    }
    n.evidence
        .iter()
        .any(|e| !has_line(base, &e.file, &e.text))
        .then_some(ChangeCheck { kind: ChangeKind::Changed, diff: None })
}

fn check_node_now(n: &MapNode, side: &Side<'_>, window: usize) -> ClaimCheck {
    let evidence: Vec<EvidenceCheck> = n.evidence.iter().map(|e| check_evidence(side.repo, e, window)).collect();
    let mut reasons = evidence_reasons(&evidence);
    let Some(sym) = n.symbol.as_ref().filter(|_| reasons.is_empty()) else {
        return result(evidence, reasons, Proof::Text);
    };
    if side.facts.symbol(sym).is_none() {
        reasons.push(format!("the code has no symbol {sym}"));
    }
    result(evidence, reasons, Proof::Fact)
}

/// Whether the code facts alone can show an arrow: a call, request or import between boxes that name their code.
fn fact_backed(e: &MapEdge, by_id: &HashMap<&str, &MapNode>) -> bool {
    let (Some(from), Some(to)) = (by_id.get(e.from.as_str()), by_id.get(e.to.as_str())) else {
        return false;
    };
    e.kind != EdgeKind::Then
        && (e.kind != EdgeKind::Calls || (from.symbol.is_some() && to.symbol.is_some()))
        && [from, to].iter().all(|n| n.symbol.is_some() || !n.evidence.is_empty())
}

fn check_edge(
    e: &MapEdge,
    by_id: &HashMap<&str, &MapNode>,
    now: &Side<'_>,
    cmp: Option<&Compare<'_, '_>>,
    window: usize,
) -> ClaimCheck {
    let bare = MapEdge { evidence: Vec::new(), ..e.clone() };
    let in_facts = |side: &Side<'_>| {
        fact_backed(e, by_id) && check_edge_now(&bare, by_id, side, window).status == Status::Confirmed
    };
    if e.is_removed() {
        // Gone when the facts no longer show it, or (for an arrow only its lines prove) when a line it cites has gone.
        let still_there = || {
            if fact_backed(e, by_id) {
                in_facts(now)
            } else {
                e.evidence.iter().all(|x| has_line(now, &x.file, &x.text))
            }
        };
        return check_gone(cmp, |side| check_edge_now(e, by_id, side, window), still_there);
    }
    let c = check_edge_as_is(e, by_id, now, window);
    let Some(base) = cmp.and_then(|c| c.base) else {
        return c;
    };
    if e.proposed.is_some() || c.status != Status::Confirmed {
        return c;
    }
    // An arrow is new, or it isn't: new when the facts didn't show it then, or when a line that proves it wasn't there.
    let added = if fact_backed(e, by_id) {
        !in_facts(base)
    } else {
        e.evidence.iter().any(|x| !has_line(base, &x.file, &x.text))
    };
    if added {
        ClaimCheck { change: Some(ChangeCheck { kind: ChangeKind::Added, diff: None }), ..c }
    } else {
        c
    }
}

fn check_edge_as_is(e: &MapEdge, by_id: &HashMap<&str, &MapNode>, now: &Side<'_>, window: usize) -> ClaimCheck {
    let Some(p) = &e.proposed else {
        return check_edge_now(e, by_id, now, window);
    };
    if p.kind != ProposalKind::Add {
        return as_proposal(p.kind, check_edge_now(e, by_id, now, window));
    }
    // An added arrow is in the code once the facts show the call, request or import it stands for.
    if !fact_backed(e, by_id) {
        let why = "the code facts can't show whether this arrow has been built (it isn't a call, request or import between named functions)";
        return as_proposal(ProposalKind::Add, fail(Vec::new(), vec![why.into()]));
    }
    let bare = MapEdge { evidence: Vec::new(), ..e.clone() };
    as_proposal(ProposalKind::Add, check_edge_now(&bare, by_id, now, window))
}

fn check_edge_now(e: &MapEdge, by_id: &HashMap<&str, &MapNode>, side: &Side<'_>, window: usize) -> ClaimCheck {
    let evidence: Vec<EvidenceCheck> = e.evidence.iter().map(|x| check_evidence(side.repo, x, window)).collect();
    let mut reasons = evidence_reasons(&evidence);
    let (Some(from), Some(to)) = (by_id.get(e.from.as_str()), by_id.get(e.to.as_str())) else {
        return result(evidence, reasons, Proof::Text);
    };
    if !reasons.is_empty() || e.kind == EdgeKind::Then {
        return result(evidence, reasons, Proof::Text);
    }

    if e.kind == EdgeKind::Calls {
        let (Some(fs), Some(ts)) = (&from.symbol, &to.symbol) else {
            return result(evidence, reasons, Proof::Text);
        };
        let calls = side.facts.calls(file_of(fs), &[file_of(ts)]);
        if !calls.iter().any(|c| within(&c.from, fs) && &c.to == ts) {
            reasons.push(format!("the code has no call from {fs} to {ts}"));
        }
        return result(evidence, reasons, Proof::Fact);
    }

    // From a container to an outside system (D36): a request to its literal host, or the import of its SDK, in the
    // container's code at the line the outside box cites.
    if matches!(e.kind, EdgeKind::Request | EdgeKind::Imports) && to.kind == NodeKind::External {
        if let Some(a) = container_of(from, side, window) {
            let boxes = side
                .facts
                .boxes
                .get_or_init(|| by_id.values().filter_map(|n| container_of(n, side, window)).collect())
                .clone();
            if let Err(why) = to_outside(side, &a, to, e.kind, &boxes, window) {
                reasons.push(why);
            }
            return result(evidence, reasons, Proof::Fact);
        }
    }

    if e.kind == EdgeKind::Request {
        let boxes = side
            .facts
            .boxes
            .get_or_init(|| by_id.values().filter_map(|n| container_of(n, side, window)).collect())
            .clone();
        match (container_of(from, side, window), container_of(to, side, window)) {
            (None, None) => {}
            (Some(a), Some(b)) => {
                if let Err(why) = container_request(side, &a, &b, &boxes) {
                    reasons.push(why);
                }
                return result(evidence, reasons, Proof::Fact);
            }
            // One end is a container and the other isn't: say that, not what an arrow between functions needs (D36).
            (a, _) => {
                let (c, other) = if a.is_some() { (from, to) } else { (to, from) };
                reasons.push(format!(
                    "{} is a container but {} isn't: an arrow between containers needs both boxes cited at a manifest (package.json, pom.xml, build.gradle, pyproject.toml, go.mod, Cargo.toml, Dockerfile) or at a service of a compose file (compose.yaml, docker-compose.yml)",
                    c.id, other.id
                ));
                return result(evidence, reasons, Proof::Fact);
            }
        }
    }

    let file_or_cited =
        |n: &MapNode| -> String { n.symbol.as_deref().map(file_of).unwrap_or_else(|| &n.evidence[0].file).to_string() };
    let from_file = file_or_cited(from);
    let to_file = file_or_cited(to);
    let Some(from_facts) = side.facts.get(&from_file) else {
        reasons.push(format!("{from_file} can't be read"));
        return result(evidence, reasons, Proof::Fact);
    };

    if e.kind == EdgeKind::Imports {
        if !from_facts.imports.iter().any(|i| i.to == to_file) {
            reasons.push(format!("{from_file} doesn't import {to_file}"));
        }
        return result(evidence, reasons, Proof::Fact);
    }

    // request: a fetch in the `from` box (direct, or through a wrapper it imports), or in a function the box reaches
    // through call facts (D30), that matches a route in the `to` box.
    let routes = side.facts.get(&to_file).map(|f| f.routes.clone()).unwrap_or_default();
    let boxes: HashSet<&str> = by_id
        .values()
        .filter_map(|n| n.symbol.as_deref())
        .filter(|s| Some(*s) != from.symbol.as_deref() && Some(*s) != to.symbol.as_deref())
        .collect();
    let matched = reached(side, &from_file, from.symbol.as_deref(), &boxes)
        .iter()
        .any(|(file, symbol)| requests_route(side, file, symbol.as_deref(), &routes, to.symbol.as_deref()));
    if !matched {
        let from_name = from.symbol.clone().unwrap_or_else(|| from_file.clone());
        let to_name = to.symbol.clone().unwrap_or_else(|| to_file.clone());
        reasons.push(format!("no request from {from_name} matches a route handled by {to_name}"));
    }
    result(evidence, reasons, Proof::Fact)
}

/// The `from` box and the functions it reaches through call facts (D30): the box itself first (its symbol, or the
/// whole file when it has none), then each symbol a call fact names, as far as the calls go, but never into another
/// unit of the app ([`is_boundary`]). Call facts are resolved by scope, import or type, never by name alone (D16), so
/// every step is one a reader would also make.
fn reached(side: &Side<'_>, file: &str, symbol: Option<&str>, boxes: &HashSet<&str>) -> Vec<(String, Option<String>)> {
    let mut out: Vec<(String, Option<String>)> = vec![(file.to_string(), symbol.map(str::to_string))];
    let mut seen: HashSet<String> = symbol.map(str::to_string).into_iter().collect();
    let mut i = 0;
    while i < out.len() {
        let (at, within_symbol) = out[i].clone();
        i += 1;
        let Some(facts) = side.facts.get(&at) else { continue };
        let others: Vec<&str> =
            facts.imports.iter().filter(|i| !i.to.starts_with("vendor:")).map(|i| i.to.as_str()).collect();
        for c in side.facts.calls(&at, &others) {
            if within_symbol.as_deref().is_some_and(|s| !within(&c.from, s)) {
                continue;
            }
            if !c.to.contains('#') || c.to.starts_with("vendor:") || c.to.starts_with("table:") {
                continue;
            }
            if !seen.insert(c.to.clone()) || is_boundary(side, &c.to, file, symbol, boxes) {
                continue;
            }
            out.push((file_of(&c.to).to_string(), Some(c.to.clone())));
        }
    }
    out
}

/// Where a `request` arrow stops following calls: a function that is a box of the map itself (the arrow should go
/// through that box), or one in another unit of the app: another Vue component, a React component (a `.jsx`/`.tsx`
/// function named in capitals), or a page, route handler or other entry point. Inside the `from` box's own symbol
/// nothing is a boundary; the rest of its file is, when it is one of those.
fn is_boundary(side: &Side<'_>, to: &str, start_file: &str, start: Option<&str>, boxes: &HashSet<&str>) -> bool {
    if start.is_some_and(|s| within(to, s)) {
        return false;
    }
    if boxes.iter().any(|b| within(to, b)) {
        return true;
    }
    let file = file_of(to);
    if file.ends_with(".vue") && file != start_file {
        return true;
    }
    let name = to[file.len() + 1..].split('.').next().unwrap_or("");
    let jsx = file.ends_with(".tsx") || file.ends_with(".jsx");
    if jsx && name.starts_with(|c: char| c.is_ascii_uppercase()) {
        return true;
    }
    side.facts.get(file).is_some_and(|f| {
        f.entries.iter().any(|e| match &e.symbol {
            Some(s) => within(to, s),
            None => file != start_file && matches!(e.kind, EntryKind::Page | EntryKind::Route),
        })
    })
}

/// Whether a fetch site in `symbol` (or anywhere in `file`) matches one of `routes` handled by `handler` (any
/// handler when `None`). Sites through a wrapper count when the wrapper is in the file or one it imports.
fn requests_route(
    side: &Side<'_>,
    file: &str,
    symbol: Option<&str>,
    routes: &[nonio_facts::RouteFact],
    handler: Option<&str>,
) -> bool {
    file_sites(side, file).iter().any(|site| {
        if symbol.is_some_and(|s| !within(&site.from, s)) {
            return false;
        }
        site_target(side, site, routes).is_some_and(|(route, _)| match handler {
            Some(h) => route.handler.as_deref() == Some(h),
            None => true,
        })
    })
}

/// The fetch sites of `file` that hold by the facts: direct calls, calls on a client or through a wrapper it
/// imports, and wrapper calls only when the call facts show them ([`wrapper_called`]).
fn file_sites(side: &Side<'_>, file: &str) -> Rc<[FetchSite]> {
    if let Some(hit) = side.facts.sites.borrow().get(file) {
        return hit.clone();
    }
    let sites: Rc<[FetchSite]> = read_sites(side, file).into();
    side.facts.sites.borrow_mut().insert(file.to_string(), sites.clone());
    sites
}

fn read_sites(side: &Side<'_>, file: &str) -> Vec<FetchSite> {
    let Some(facts) = side.facts.get(file) else {
        return Vec::new();
    };
    let neighbours: Vec<String> = std::iter::once(file.to_string())
        .chain(facts.imports.iter().filter(|i| !i.to.starts_with("vendor:")).map(|i| i.to.clone()))
        .collect();
    let loaded: Vec<(String, Rc<str>, Rc<FileFacts>)> =
        neighbours.iter().filter_map(|p| Some((p.clone(), side.repo.text(p)?, side.facts.get(p)?))).collect();
    // `fetch` is found by its name in the text: only where the language has it. The backends of the other languages
    // resolve their clients themselves.
    let sources: Vec<SourceFile<'_>> = loaded
        .iter()
        .filter(|(path, _, _)| !NO_FETCH.iter().any(|ext| path.ends_with(ext)))
        .map(|(path, source, f)| SourceFile { path, source, symbols: &f.symbols })
        .collect();
    let client = |id: &str| {
        let f = side.facts.get(file_of(id))?;
        if let Some(c) = f.clients.iter().find(|c| c.id == id) {
            return Some(Through::Client(c.clone()));
        }
        f.wrappers.iter().find(|w| w.id == id).cloned().map(Through::Wrapper)
    };
    let mut sites = find_fetch_sites(&sources);
    sites.extend(client_sites(&facts, client));
    let others: Vec<&str> = neighbours.iter().skip(1).map(String::as_str).collect();
    let calls = side.facts.calls(file, &others);
    sites.into_iter().filter(|site| site.file == file && wrapper_called(site, &calls)).collect()
}

/// The route of `routes` a site reaches, and whether it got there by its path alone (no base variable, gateway or
/// host decided it): only then can a route of another container with the same path make it ambiguous (D36).
fn site_target(side: &Side<'_>, site: &FetchSite, routes: &[RouteFact]) -> Option<(RouteFact, bool)> {
    let some = |r: Option<RouteFact>| r.filter(|r| routes.contains(r)).map(|r| (r, false));
    // A site behind a base that isn't literal text counts only when one route of the whole repo matches (D37).
    if site.loose {
        some(unique_route(site, &side.facts.all_routes()).cloned())
    } else if let Some(through) = through_gateway(side, site) {
        some(through)
    } else if let Some(named) = by_host(side, site) {
        some(named)
    } else {
        site_route(site, routes).map(|(r, _)| (r.clone(), true))
    }
}

/// Files that make the folder they are in a container when a box cites them (D36).
const MANIFESTS: [&str; 8] = [
    "package.json",
    "build.gradle",
    "build.gradle.kts",
    "pom.xml",
    "pyproject.toml",
    "go.mod",
    "Cargo.toml",
    "Dockerfile",
];

/// What a box of a Containers map stands for (D36): a box with no symbol whose first line is in a manifest (the
/// manifest's folder) or in a service of a compose file (the service, and its `build` folder when it has one).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Container {
    /// The code of the container: every file under this folder (`""` is the repo root) that no deeper container of
    /// the map holds. `None` for a service that only runs an image.
    folder: Option<String>,
    /// The compose file and the service's name, when the box cites a service.
    service: Option<(String, String)>,
}

fn container_of(n: &MapNode, side: &Side<'_>, window: usize) -> Option<Container> {
    let e = n.evidence.first().filter(|_| n.symbol.is_none())?;
    let (dir, name) = e.file.rsplit_once('/').unwrap_or(("", e.file.as_str()));
    if MANIFESTS.contains(&name) {
        return Some(Container { folder: Some(dir.to_string()), service: None });
    }
    let facts = side.facts.get(&e.file)?;
    if facts.services.is_empty() {
        return None;
    }
    let line = check_evidence(side.repo, e, window).found_at.unwrap_or(e.line);
    let text = side.repo.text(&e.file)?;
    // The `services:` line stands for the whole system the compose file runs: all the code under its folder.
    if text.split('\n').nth(line.saturating_sub(1)).is_some_and(|l| l.trim_end() == "services:") {
        return Some(Container { folder: Some(dir.to_string()), service: None });
    }
    let service = compose_service_at(&text, line)?;
    let s = facts.services.iter().find(|s| s.name == service)?;
    Some(Container { folder: s.build.clone(), service: Some((e.file.clone(), service)) })
}

/// The code files that belong to the container at `folder` (see [`owner`]), read once per check.
fn held_files(side: &Side<'_>, folder: &str, boxes: &[Container]) -> Rc<[String]> {
    if let Some(hit) = side.facts.held.borrow().get(folder) {
        return hit.clone();
    }
    let files: Rc<[String]> = side
        .repo
        .list()
        .iter()
        .filter(|p| ROUTE_FILES.iter().any(|ext| p.ends_with(ext)) && !is_secret_path(p))
        .filter(|p| owner(p, boxes) == Some(folder))
        .cloned()
        .collect();
    side.facts.held.borrow_mut().insert(folder.to_string(), files.clone());
    files
}

/// The folder of the deepest container of `boxes` that holds `file`.
fn owner<'c>(file: &str, boxes: &'c [Container]) -> Option<&'c str> {
    boxes.iter().filter_map(|c| c.folder.as_deref()).filter(|f| in_folder(file, f)).max_by_key(|f| f.len())
}

/// A `request` arrow between two containers (D36). To an application: a fetch site in the code of `a` reaches a
/// route in the code of `b` by the rules of D30, D31 and D37, and when the path alone decided it, no route outside `b`
/// matches it too. To a service that only runs an image (a database): `a` reads or writes a table, and a URL in its
/// compose environment or datasource names that service (D37 rule 3).
fn container_request(side: &Side<'_>, a: &Container, b: &Container, boxes: &[Container]) -> Result<(), String> {
    let Some(from) = a.folder.as_deref() else {
        return Err("a service that only runs an image makes no requests the code shows".into());
    };
    let name = |f: &str| if f.is_empty() { "the repo root".to_string() } else { f.to_string() };
    let files = held_files(side, from, boxes);
    let Some(to) = b.folder.as_deref() else { return to_service(side, a, b, from, &files) };
    let all = side.facts.all_routes();
    let in_b = |file: &str| owner(file, boxes) == Some(to);
    let mut ambiguous = false;
    for file in files.iter() {
        for site in file_sites(side, file).iter() {
            let Some((route, by_path)) = site_target(side, site, &all) else { continue };
            if by_path {
                // Every route the path fits, not only the best one: two containers with the route make it ambiguous.
                let fits = |r: &&RouteFact| {
                    match_route(&site.method, &site.url, site.exact, std::slice::from_ref(*r)).is_some()
                };
                let (inside, outside): (Vec<&RouteFact>, Vec<&RouteFact>) =
                    all.iter().filter(fits).partition(|r| in_b(&r.file));
                if inside.is_empty() {
                    continue;
                }
                if !outside.is_empty() {
                    ambiguous = true;
                    continue;
                }
            } else if !in_b(&route.file) {
                continue;
            }
            return Ok(());
        }
    }
    Err(if ambiguous {
        format!("the requests from {} that match a route in {} also match a route outside it", name(from), name(to))
    } else {
        format!("no request from the code in {} matches a route in {}", name(from), name(to))
    })
}

/// Node's own modules: importing one is no outside system.
const NODE_BUILTINS: [&str; 16] = [
    "assert",
    "buffer",
    "child_process",
    "crypto",
    "events",
    "fs",
    "http",
    "https",
    "net",
    "os",
    "path",
    "stream",
    "timers",
    "url",
    "util",
    "zlib",
];

/// The names the repo's own applications answer to: each Spring application's name and each compose service.
fn own_names(side: &Side<'_>) -> HashSet<String> {
    let mut out: HashSet<String> =
        side.facts.apps().iter().filter_map(|a| a.config.name.as_deref().map(str::to_ascii_lowercase)).collect();
    for p in side.repo.list().iter().filter(|p| p.ends_with(".yml") || p.ends_with(".yaml")) {
        if let Some(f) = side.facts.get(p) {
            out.extend(f.services.iter().map(|s| s.name.to_ascii_lowercase()));
        }
    }
    out
}

/// A host outside the repo: a domain name (it has a dot), not loopback, and not the name of one of the repo's own
/// applications or compose services.
fn outside_host(host: &str, own: &HashSet<String>) -> bool {
    let name = host.split(':').next().unwrap_or(host).to_ascii_lowercase();
    !is_loopback(host) && name.contains('.') && !own.contains(&name) && name.parse::<std::net::IpAddr>().is_err()
}

/// An arrow from container `a` to the outside box `to` (D36). `request`: a fetch site in the file `to` cites, in
/// `a`'s code, has a literal host outside the repo ([`outside_host`]) and the cited line names it. `imports`: that
/// file imports a package (not one of Node's own modules) and the cited line is the import naming it.
fn to_outside(
    side: &Side<'_>,
    a: &Container,
    to: &MapNode,
    kind: EdgeKind,
    boxes: &[Container],
    window: usize,
) -> Result<(), String> {
    let Some(folder) = a.folder.as_deref() else {
        return Err("a service that only runs an image makes no requests the code shows".into());
    };
    let name = if folder.is_empty() { "the repo root" } else { folder };
    let Some(cited) = to.evidence.first() else {
        return Err(format!("{} cites no line of the code that talks to it", to.id));
    };
    if !held_files(side, folder, boxes).iter().any(|f| f == &cited.file) {
        return Err(format!("{} cites {}, which isn't in the code of {name}", to.id, cited.file));
    }
    let at = check_evidence(side.repo, cited, window).found_at.unwrap_or(cited.line);
    let line = side
        .repo
        .text(&cited.file)
        .and_then(|t| t.split('\n').nth(at.saturating_sub(1)).map(str::to_string))
        .unwrap_or_default();
    let line_lower = line.to_ascii_lowercase();
    if kind == EdgeKind::Request {
        let own = own_names(side);
        let named = file_sites(side, &cited.file).iter().any(|s| {
            s.host
                .as_deref()
                .is_some_and(|h| outside_host(h, &own) && line_lower.contains(h.split(':').next().unwrap_or(h)))
        });
        return if named {
            Ok(())
        } else {
            Err(format!(
                "no request in {} at line {at} goes to a host outside the repo (a domain name, not one of the repo's own applications or services)",
                cited.file
            ))
        };
    }
    let imports = side.facts.get(&cited.file).map(|f| f.imports.clone()).unwrap_or_default();
    let trimmed = line.trim_start();
    let is_import = trimmed.starts_with("import ") || line.contains("require(") || trimmed.starts_with("from ");
    let named = imports.iter().filter_map(|i| i.to.strip_prefix("vendor:")).any(|pkg| {
        let bare = pkg.strip_prefix("node:").unwrap_or(pkg);
        let quoted = ['"', '\'', '`']
            .iter()
            .any(|q| line.contains(&format!("{q}{pkg}{q}")) || line.contains(&format!("{q}{pkg}/")));
        let java = trimmed.starts_with("import ")
            && (line.contains(&format!(" {pkg};")) || line.contains(&format!(" {pkg}.")));
        !pkg.starts_with("node:") && !NODE_BUILTINS.contains(&bare) && is_import && (quoted || java)
    });
    if named {
        Ok(())
    } else {
        Err(format!("line {at} of {} doesn't import a package (Node's own modules don't count)", cited.file))
    }
}

fn to_service(side: &Side<'_>, a: &Container, b: &Container, from: &str, files: &[String]) -> Result<(), String> {
    let Some((compose, target)) = &b.service else { return Err("the target is not a compose service".into()) };
    let services = side.facts.get(compose).map(|f| f.services.clone()).unwrap_or_default();
    let source = match &a.service {
        Some((c, s)) if c == compose => Some(s.clone()),
        _ => {
            let mut built = services.iter().filter(|s| s.build.as_deref() == Some(from));
            match (built.next(), built.next()) {
                (Some(s), None) => Some(s.name.clone()),
                _ => None,
            }
        }
    };
    let Some(source) = source else {
        return Err(format!(
            "no single service of {compose} is built from {}",
            if from.is_empty() { "the repo root" } else { from }
        ));
    };
    let apps: Vec<(String, SpringConfig)> =
        side.facts.apps().iter().map(|a| (a.folder.clone(), a.config.clone())).collect();
    if !service_links(&services, &apps).iter().any(|l| l.from == source && &l.to == target) {
        return Err(format!("no URL of service {source} names service {target}"));
    }
    let tables = files.iter().filter_map(|f| side.facts.get(f)).any(|f| !f.writes.is_empty() || !f.reads.is_empty());
    if !tables {
        return Err(format!("the code of service {source} reads or writes no table the facts show"));
    }
    Ok(())
}

fn check_absence(a: &MapAbsence, repo: &dyn Reader, files: &[String]) -> AbsenceCheck {
    let pattern = if a.search.regex { a.search.pattern.clone() } else { regex::escape(&a.search.pattern) };
    let Ok(pattern) = Regex::new(&pattern) else {
        return AbsenceCheck {
            status: Status::Unconfirmed,
            found: 0,
            searched: 0,
            locations: Vec::new(),
            reasons: vec!["the search pattern is not a valid regular expression".into()],
        };
    };
    let (mut found, mut searched) = (0u64, 0usize);
    let mut locations = Vec::new();
    for file in files {
        if a.search.paths.as_ref().is_some_and(|globs| !matches_any(globs, file)) {
            continue;
        }
        let Some(text) = repo.text(file) else {
            continue;
        };
        searched += 1;
        for (i, line) in text.split('\n').enumerate() {
            let n = pattern.find_iter(line).count() as u64;
            if n == 0 {
                continue;
            }
            found += n;
            if locations.len() < MAX_LOCATIONS {
                locations.push(FoundAt { file: file.clone(), line: i + 1 });
            }
        }
    }
    let mut reasons = Vec::new();
    if found != a.matches {
        reasons.push(format!(
            "the search finds {found} {}; the map says {}",
            if found == 1 { "match" } else { "matches" },
            a.matches
        ));
    }
    // A search that read no files proves nothing, whatever it claims to have found.
    if searched == 0 {
        reasons.push(match &a.search.paths {
            Some(p) => format!("no files match {}, so nothing was searched", p.join(", ")),
            None => "there were no files to search".into(),
        });
    }
    let status = if reasons.is_empty() { Status::Confirmed } else { Status::Unconfirmed };
    AbsenceCheck { status, found, searched, locations, reasons }
}
