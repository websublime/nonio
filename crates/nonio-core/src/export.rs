//! A checked container or context map as a C4 model other tools draw (D36): Structurizr DSL first, then Mermaid C4. Only what
//! the check confirmed goes in, each element and relationship tagged with its proof (`fact` from the code facts,
//! `text` from the cited lines alone; a `text` relationship is drawn dashed). Deterministic: the same map and report
//! give the same text.
//!
//! Each area with boxes of its own becomes a software system holding them as containers; an `external` box is a person
//! when it cites only screens (the entry where they act, see `is_person`), else an outside software system of its own. A name like "API (Spring Boot)" gives the container its
//! technology.
//!
//! On a context map (`view: "context"`) each box that isn't `external` is a software system of the repo, drawn as one
//! box in a system context view.

use std::collections::{HashMap, HashSet};

use crate::check::{CheckReport, ClaimCheck, Proof, Status};
use crate::format::{CodeMap, MapEdge, MapNode, NodeKind, View};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Structurizr,
    MermaidC4,
}

impl ExportFormat {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "structurizr" => Some(Self::Structurizr),
            "mermaid-c4" | "mermaid" => Some(Self::MermaidC4),
            _ => None,
        }
    }
}

/// What can't be exported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportError {
    /// Only a container or context map (`view: "containers"` or `"context"`) is a C4 model.
    NotContainers,
    /// The check confirmed no box.
    Empty,
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotContainers => {
                write!(f, "only a container or context map (view \"containers\" or \"context\") can be exported as a C4 model")
            }
            Self::Empty => write!(f, "the check confirmed none of the map's boxes, so there is nothing to export"),
        }
    }
}

struct Element<'m> {
    ident: String,
    node: &'m MapNode,
    name: String,
    technology: Option<String>,
    proof: &'static str,
}

struct Model<'m> {
    /// A context map: the repo's own software systems, each one box.
    context: bool,
    own: Vec<Element<'m>>,
    /// Software systems made from areas: (identifier, label, containers).
    systems: Vec<(String, String, Vec<Element<'m>>)>,
    externals: Vec<Element<'m>>,
    relations: Vec<(String, String, &'m MapEdge, &'static str)>,
}

fn confirmed(c: Option<&ClaimCheck>) -> Option<&'static str> {
    let c = c.filter(|c| c.status == Status::Confirmed && c.proposal.is_none())?;
    Some(if c.proof == Some(Proof::Fact) { "fact" } else { "text" })
}

/// `API (Spring Boot)` → (`API`, `Spring Boot`).
fn split_name(name: &str) -> (String, Option<String>) {
    let name = name.trim();
    if let Some(open) = name.rfind(" (") {
        if let Some(tech) = name[open + 2..].strip_suffix(')') {
            if !tech.trim().is_empty() {
                return (name[..open].trim().to_string(), Some(tech.trim().to_string()));
            }
        }
    }
    (name.to_string(), None)
}

/// Files a person acts in: a page or a component of one. The viewer's `c4.ts` uses the same list.
const UI_EXTENSIONS: &[&str] = &["vue", "svelte", "astro", "html", "htm", "jsx", "tsx"];

/// An outside box is a person when every line it cites is in a screen, and an outside system otherwise.
fn is_person(n: &MapNode) -> bool {
    n.kind == NodeKind::External
        && !n.evidence.is_empty()
        && n.evidence.iter().all(|e| {
            std::path::Path::new(&e.file)
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| UI_EXTENSIONS.contains(&x.to_ascii_lowercase().as_str()))
        })
}

/// An identifier both formats accept, unique among `used`.
fn ident(id: &str, used: &mut HashSet<String>) -> String {
    let base: String = id.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let base = if base.starts_with(|c: char| c.is_ascii_alphabetic()) { base } else { format!("n_{base}") };
    let mut out = base.clone();
    let mut i = 2;
    while !used.insert(out.clone()) {
        out = format!("{base}_{i}");
        i += 1;
    }
    out
}

fn model<'m>(map: &'m CodeMap, report: &CheckReport) -> Result<Model<'m>, ExportError> {
    let context = match map.view {
        Some(View::Containers) => false,
        Some(View::Context) => true,
        _ => return Err(ExportError::NotContainers),
    };
    let mut own = Vec::new();
    let mut used = HashSet::new();
    let mut by_node: HashMap<&str, String> = HashMap::new();
    let mut systems: Vec<(String, String, Vec<Element<'m>>)> = Vec::new();
    let mut externals = Vec::new();
    for n in &map.nodes {
        if n.removed == Some(true) {
            continue;
        }
        let Some(proof) = confirmed(report.nodes.get(&n.id)) else { continue };
        let (name, technology) = split_name(&n.name);
        let e = Element { ident: ident(&n.id, &mut used), node: n, name, technology, proof };
        by_node.insert(n.id.as_str(), e.ident.clone());
        if n.kind == NodeKind::External {
            externals.push(e);
            continue;
        }
        if context {
            own.push(e);
            continue;
        }
        match systems.iter_mut().find(|s| s.1 == n.area) {
            Some(s) => s.2.push(e),
            None => systems.push((String::new(), n.area.clone(), vec![e])),
        }
    }
    if by_node.is_empty() {
        return Err(ExportError::Empty);
    }
    // Areas in the map's order, named by their label.
    let order: HashMap<&str, usize> = map.areas.iter().enumerate().map(|(i, a)| (a.id.as_str(), i)).collect();
    systems.sort_by_key(|s| order.get(s.1.as_str()).copied().unwrap_or(usize::MAX));
    for s in &mut systems {
        let label = map.areas.iter().find(|a| a.id == s.1).map_or_else(|| s.1.clone(), |a| a.label.clone());
        s.0 = ident(&format!("system_{}", s.1), &mut used);
        s.1 = label;
    }
    let relations = map
        .edges
        .iter()
        .filter(|e| e.removed != Some(true))
        .filter_map(|e| {
            let proof = confirmed(report.edges.get(&e.id))?;
            Some((by_node.get(e.from.as_str())?.clone(), by_node.get(e.to.as_str())?.clone(), e, proof))
        })
        .collect();
    Ok(Model { context, own, systems, externals, relations })
}

/// Text inside double quotes: no quotes or line breaks.
fn q(s: &str) -> String {
    s.replace('"', "'").replace(['\n', '\r'], " ").trim().to_string()
}

fn description(n: &MapNode) -> String {
    n.explain.as_ref().and_then(|e| e.concept.as_deref()).map(q).unwrap_or_default()
}

pub fn export(map: &CodeMap, report: &CheckReport, format: ExportFormat) -> Result<String, ExportError> {
    let m = model(map, report)?;
    Ok(match format {
        ExportFormat::Structurizr => structurizr(map, &m),
        ExportFormat::MermaidC4 => mermaid(map, &m),
    })
}

fn structurizr(map: &CodeMap, m: &Model<'_>) -> String {
    let mut o = Vec::new();
    o.push(format!(
        "workspace \"{}\" \"Exported by nonio from a checked map; tags say what proves each part.\" {{",
        q(&map.question)
    ));
    o.push("    model {".into());
    for e in &m.externals {
        if is_person(e.node) {
            o.push(format!(
                "        {} = person \"{}\" \"{}\" {{\n            tags \"nonio:{}\"\n        }}",
                e.ident,
                q(&e.name),
                description(e.node),
                e.proof
            ));
            continue;
        }
        o.push(format!(
            "        {} = softwareSystem \"{}\" \"{}\" {{\n            tags \"External\" \"nonio:{}\"\n        }}",
            e.ident,
            q(&e.name),
            description(e.node),
            e.proof
        ));
    }
    for e in &m.own {
        o.push(format!(
            "        {} = softwareSystem \"{}\" \"{}\" {{\n            tags \"nonio:{}\"\n        }}",
            e.ident,
            q(&e.name),
            description(e.node),
            e.proof
        ));
    }
    for (id, label, containers) in &m.systems {
        o.push(format!("        {id} = softwareSystem \"{}\" {{", q(label)));
        for c in containers {
            let mut tags = vec![format!("nonio:{}", c.proof)];
            if c.node.kind == NodeKind::Store {
                tags.insert(0, "Database".into());
            }
            let tags: Vec<String> = tags.iter().map(|t| format!("\"{t}\"")).collect();
            o.push(format!(
                "            {} = container \"{}\" \"{}\" \"{}\" {{\n                tags {}\n            }}",
                c.ident,
                q(&c.name),
                description(c.node),
                q(c.technology.as_deref().unwrap_or("")),
                tags.join(" ")
            ));
        }
        o.push("        }".into());
    }
    for (from, to, e, proof) in &m.relations {
        o.push(format!(
            "        {from} -> {to} \"{}\" {{\n            tags \"nonio:{proof}\"\n        }}",
            q(&e.label)
        ));
    }
    o.push("    }".into());
    o.push("    views {".into());
    for (id, _, _) in &m.systems {
        o.push(format!("        container {id} \"{id}_containers\" {{\n            include *\n            autolayout lr\n        }}"));
    }
    for e in &m.own {
        let id = &e.ident;
        o.push(format!("        systemContext {id} \"{id}_context\" {{\n            include *\n            autolayout lr\n        }}"));
    }
    o.push("        styles {".into());
    o.push("            element \"Database\" {\n                shape cylinder\n            }".into());
    o.push("            relationship \"nonio:text\" {\n                style dashed\n            }".into());
    o.push("        }".into());
    o.push("    }".into());
    o.push("}".into());
    o.join("\n") + "\n"
}

fn mermaid(map: &CodeMap, m: &Model<'_>) -> String {
    let descr = |e: &Element<'_>| {
        let d = description(e.node);
        if d.is_empty() {
            e.proof.to_string()
        } else {
            format!("{d} ({})", e.proof)
        }
    };
    let kind = if m.context { "C4Context" } else { "C4Container" };
    let mut o = vec![kind.to_string(), format!("    title {}", q(&map.question))];
    for e in &m.externals {
        let shape = if is_person(e.node) { "Person" } else { "System_Ext" };
        o.push(format!("    {shape}({}, \"{}\", \"{}\")", e.ident, q(&e.name), descr(e)));
    }
    for e in &m.own {
        o.push(format!("    System({}, \"{}\", \"{}\")", e.ident, q(&e.name), descr(e)));
    }
    for (id, label, containers) in &m.systems {
        o.push(format!("    System_Boundary({id}, \"{}\") {{", q(label)));
        for c in containers {
            let shape = if c.node.kind == NodeKind::Store { "ContainerDb" } else { "Container" };
            o.push(format!(
                "        {shape}({}, \"{}\", \"{}\", \"{}\")",
                c.ident,
                q(&c.name),
                q(c.technology.as_deref().unwrap_or("")),
                descr(c)
            ));
        }
        o.push("    }".into());
    }
    for (from, to, e, proof) in &m.relations {
        o.push(format!("    Rel({from}, {to}, \"{}\", \"{proof}\")", q(&e.label)));
    }
    o.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_the_technology_off_the_name() {
        assert_eq!(split_name("API (Spring Boot)"), ("API".into(), Some("Spring Boot".into())));
        assert_eq!(split_name("Web app"), ("Web app".into(), None));
        assert_eq!(split_name("Odd ()"), ("Odd ()".into(), None));
    }

    #[test]
    fn takes_an_outside_box_citing_only_screens_for_a_person() {
        let node = |files: &[&str]| -> MapNode {
            serde_json::from_value(serde_json::json!({
                "id": "x", "name": "X", "kind": "external", "area": "a",
                "evidence": files.iter().map(|f| serde_json::json!({ "file": f, "line": 1, "text": "x" })).collect::<Vec<_>>(),
            }))
            .unwrap()
        };
        assert!(is_person(&node(&["web/src/OrderList.vue"])));
        assert!(is_person(&node(&["app/page.TSX"])));
        assert!(!is_person(&node(&["api/src/pay.ts"])));
        assert!(!is_person(&node(&["web/App.tsx", "api/pay.ts"])));
        assert!(!is_person(&node(&[])));
    }

    #[test]
    fn makes_identifiers_both_formats_accept() {
        let mut used = HashSet::new();
        assert_eq!(ident("k-web", &mut used), "k_web");
        assert_eq!(ident("k.web", &mut used), "k_web_2");
        assert_eq!(ident("9lives", &mut used), "n_9lives");
    }
}
