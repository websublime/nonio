//! A checked container map as a C4 model other tools draw (D36): Structurizr DSL first, then Mermaid C4. Only what
//! the check confirmed goes in, each element and relationship tagged with its proof (`fact` from the code facts,
//! `text` from the cited lines alone; a `text` relationship is drawn dashed). Deterministic: the same map and report
//! give the same text.
//!
//! Each area with boxes of its own becomes a software system holding them as containers; an `external` box (a person
//! or an outside system) is a software system of its own. A name like "API (Spring Boot)" gives the container its
//! technology.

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
    /// Only a container map (`view: "containers"`) is a C4 model.
    NotContainers,
    /// The check confirmed no box.
    Empty,
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotContainers => {
                write!(f, "only a container map (view \"containers\") can be exported as a C4 model")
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
    if map.view != Some(View::Containers) {
        return Err(ExportError::NotContainers);
    }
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
    Ok(Model { systems, externals, relations })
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
        o.push(format!(
            "        {} = softwareSystem \"{}\" \"{}\" {{\n            tags \"External\" \"nonio:{}\"\n        }}",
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
    let mut o = vec!["C4Container".to_string(), format!("    title {}", q(&map.question))];
    for e in &m.externals {
        o.push(format!("    System_Ext({}, \"{}\", \"{}\")", e.ident, q(&e.name), descr(e)));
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
    fn makes_identifiers_both_formats_accept() {
        let mut used = HashSet::new();
        assert_eq!(ident("k-web", &mut used), "k_web");
        assert_eq!(ident("k.web", &mut used), "k_web_2");
        assert_eq!(ident("9lives", &mut used), "n_9lives");
    }
}
