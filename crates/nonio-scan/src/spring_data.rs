//! Table reads and writes of Spring Data repositories in Java (D36): an interface that extends one of Spring Data's
//! repository interfaces (imported from `org.springframework.data`, or written in full) reads its entity's table, and
//! writes it too when the interface it extends has `save` and `delete` (the `CrudRepository` family).
//!
//! The entity is the first type argument (`JpaRepository<Owner, Integer>`), found the way Java finds it: an import
//! of that name, else a class of the same package, else a `.*` import. It must be a JPA `@Entity` of the repo
//! (`jakarta.persistence` or `javax.persistence`) and exactly one class: a name that could be two classes gives
//! nothing (D16). The table is `@Table(name = "…")` when it is literal text, else the entity's name (`@Entity(name =
//! "…")` or the class name) in snake case, as Spring Boot's default naming strategy writes it.

use nonio_facts::{SymbolFact, SymbolKind, WriteSite};
use tree_sitter::{Node, Parser};

const VIA: &str = "spring-data";

/// Spring Data repository interfaces, with their package and whether they write.
const REPOSITORIES: [(&str, &str, bool); 8] = [
    ("Repository", "org.springframework.data.repository", false),
    ("CrudRepository", "org.springframework.data.repository", true),
    ("ListCrudRepository", "org.springframework.data.repository", true),
    ("PagingAndSortingRepository", "org.springframework.data.repository", false),
    ("ListPagingAndSortingRepository", "org.springframework.data.repository", false),
    ("JpaRepository", "org.springframework.data.jpa.repository", true),
    ("ReactiveCrudRepository", "org.springframework.data.repository.reactive", true),
    ("MongoRepository", "org.springframework.data.mongodb.repository", true),
];

/// A JPA entity of one file: its full class name and the table it maps to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entity {
    pub class: String,
    pub table: String,
}

/// A Spring Data repository of one file: the interface's symbol, the entity type as written, the names it could be
/// (in the order Java looks), and whether it writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataRepository {
    pub symbol: Option<String>,
    pub candidates: Vec<String>,
    pub writes: bool,
}

struct Unit<'t> {
    text: &'t str,
    package: String,
    imports: Vec<String>,
}

fn parse(text: &str) -> Option<tree_sitter::Tree> {
    let mut parser = Parser::new();
    parser.set_language(&tree_sitter_java::LANGUAGE.into()).ok()?;
    parser.parse(text, None)
}

fn named(n: Node<'_>) -> Vec<Node<'_>> {
    let mut c = n.walk();
    n.named_children(&mut c).collect()
}

impl<'t> Unit<'t> {
    fn new(text: &'t str, root: Node<'_>) -> Self {
        let mut package = String::new();
        let mut imports = Vec::new();
        for n in named(root) {
            let t = text[n.byte_range()].trim().trim_end_matches(';');
            match n.kind() {
                "package_declaration" => package = t.trim_start_matches("package").trim().to_string(),
                "import_declaration" if !t.contains(" static ") => {
                    imports.push(t.trim_start_matches("import").trim().to_string())
                }
                _ => {}
            }
        }
        Self { text, package, imports }
    }

    fn src(&self, n: Node<'_>) -> &'t str {
        &self.text[n.byte_range()]
    }

    /// Whether a type written as `name` is `pkg.simple`: written in full, or imported.
    fn is(&self, name: &str, pkg: &str, simple: &str) -> bool {
        name == format!("{pkg}.{simple}")
            || (name == simple
                && self.imports.iter().any(|i| *i == format!("{pkg}.{simple}") || *i == format!("{pkg}.*")))
    }

    /// The annotations on a declaration: (name as written, the node).
    fn annotations<'n>(&self, decl: Node<'n>) -> Vec<(&'t str, Node<'n>)> {
        let Some(m) = named(decl).into_iter().find(|c| c.kind() == "modifiers") else { return Vec::new() };
        named(m)
            .into_iter()
            .filter(|a| matches!(a.kind(), "annotation" | "marker_annotation"))
            .filter_map(|a| Some((self.src(a.child_by_field_name("name")?), a)))
            .collect()
    }

    /// The literal string given to `key` in an annotation (`name = "x"`).
    fn annotation_value(&self, a: Node<'_>, key: &str) -> Option<String> {
        let args = a.child_by_field_name("arguments")?;
        named(args).into_iter().find_map(|p| {
            if p.kind() != "element_value_pair" || self.src(p.child_by_field_name("key")?) != key {
                return None;
            }
            let v = p.child_by_field_name("value")?;
            let s = self.src(v);
            (v.kind() == "string_literal" && !s.starts_with("\"\"\"")).then(|| s.trim_matches('"').to_string())
        })
    }

    fn persistence(&self, written: &str, simple: &str) -> bool {
        ["jakarta.persistence", "javax.persistence"].iter().any(|p| self.is(written, p, simple))
    }
}

/// The JPA entities declared in a Java file.
pub fn entities(path: &str, text: &str) -> Vec<Entity> {
    if !path.ends_with(".java") || !text.contains("Entity") {
        return Vec::new();
    }
    let Some(tree) = parse(text) else { return Vec::new() };
    let u = Unit::new(text, tree.root_node());
    let mut out = Vec::new();
    for class in named(tree.root_node()).into_iter().filter(|n| n.kind() == "class_declaration") {
        let Some(name) = class.child_by_field_name("name").map(|n| u.src(n)) else { continue };
        let anns = u.annotations(class);
        let Some((_, entity)) = anns.iter().find(|(n, _)| u.persistence(n, "Entity")) else { continue };
        let entity_name = u.annotation_value(*entity, "name").unwrap_or_else(|| name.to_string());
        let table = anns
            .iter()
            .find(|(n, _)| u.persistence(n, "Table"))
            .and_then(|(_, a)| u.annotation_value(*a, "name"))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| snake(&entity_name));
        let class = if u.package.is_empty() { name.to_string() } else { format!("{}.{name}", u.package) };
        out.push(Entity { class, table });
    }
    out
}

/// The Spring Data repositories declared in a Java file.
pub fn repositories(path: &str, text: &str, symbols: &[SymbolFact]) -> Vec<DataRepository> {
    if !path.ends_with(".java") || !text.contains("Repository") {
        return Vec::new();
    }
    let Some(tree) = parse(text) else { return Vec::new() };
    let u = Unit::new(text, tree.root_node());
    let mut out = Vec::new();
    for decl in named(tree.root_node()).into_iter().filter(|n| n.kind() == "interface_declaration") {
        let Some(name) = decl.child_by_field_name("name").map(|n| u.src(n)) else { continue };
        let Some(ext) = named(decl).into_iter().find(|c| c.kind() == "extends_interfaces") else { continue };
        let types = named(ext).into_iter().flat_map(named).filter(|t| t.kind() == "generic_type");
        let mut found: Option<(String, bool)> = None;
        for t in types {
            let Some(base) = named(t).into_iter().find(|c| c.kind() != "type_arguments").map(|c| u.src(c)) else {
                continue;
            };
            let Some(writes) = REPOSITORIES.iter().find(|(simple, pkg, _)| u.is(base, pkg, simple)).map(|(_, _, w)| *w)
            else {
                continue;
            };
            let Some(args) = named(t).into_iter().find(|c| c.kind() == "type_arguments") else { continue };
            let Some(first) = named(args).into_iter().next() else { continue };
            if !matches!(first.kind(), "type_identifier" | "scoped_type_identifier") {
                continue;
            }
            let entity = u.src(first).to_string();
            found = Some(match found {
                Some((e, w)) if e == entity => (e, w || writes),
                Some(_) => {
                    found = None;
                    break;
                }
                None => (entity, writes),
            });
        }
        let Some((entity, writes)) = found else { continue };
        let candidates = if entity.contains('.') {
            vec![entity]
        } else {
            let imported: Vec<String> =
                u.imports.iter().filter(|i| i.rsplit('.').next() == Some(entity.as_str())).cloned().collect();
            if !imported.is_empty() {
                imported
            } else {
                let mut c = vec![if u.package.is_empty() { entity.clone() } else { format!("{}.{entity}", u.package) }];
                c.extend(u.imports.iter().filter_map(|i| i.strip_suffix(".*")).map(|p| format!("{p}.{entity}")));
                c
            }
        };
        let symbol = symbols.iter().find(|s| s.kind == SymbolKind::Type && s.name == name).map(|s| s.id.clone());
        out.push(DataRepository { symbol, candidates, writes });
    }
    out
}

/// The table a repository's entity maps to: the first candidate name that is an entity of the repo, when exactly one
/// entity has that name.
pub fn table_of(r: &DataRepository, entities: &[Entity]) -> Option<String> {
    for c in &r.candidates {
        let mut hits = entities.iter().filter(|e| &e.class == c);
        match (hits.next(), hits.next()) {
            (Some(e), None) => return Some(e.table.clone()),
            (Some(_), Some(_)) => return None,
            _ => {}
        }
    }
    None
}

/// The table sites of a repository: a read, and a write when it writes.
pub fn sites(r: &DataRepository, table: &str) -> (Vec<WriteSite>, Vec<WriteSite>) {
    let site = WriteSite { table: table.to_string(), symbol: r.symbol.clone(), via: VIA.to_string() };
    let writes = if r.writes { vec![site.clone()] } else { Vec::new() };
    (writes, vec![site])
}

/// `PetType` → `pet_type`, the way Spring Boot's default physical naming strategy names a table.
fn snake(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::new();
    for (i, c) in chars.iter().enumerate() {
        if c.is_uppercase() && i > 0 {
            let prev = chars[i - 1];
            let next_lower = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
            if prev.is_lowercase() || prev.is_ascii_digit() || (prev.is_uppercase() && next_lower) {
                out.push('_');
            }
        }
        out.extend(c.to_lowercase());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: &str = r#"package org.petclinic.customers.model;

import jakarta.persistence.Entity;
import jakarta.persistence.Table;

@Entity
@Table(name = "owners")
public class Owner {}
"#;

    const PET_TYPE: &str = r#"package org.petclinic.customers.model;

import jakarta.persistence.*;

@Entity
public class PetType {}
"#;

    const NOT_JPA: &str = r#"package org.petclinic.customers.model;

@Entity
public class Ghost {}
"#;

    #[test]
    fn reads_entities_and_their_tables() {
        assert_eq!(
            entities("a/Owner.java", OWNER),
            vec![Entity { class: "org.petclinic.customers.model.Owner".into(), table: "owners".into() }]
        );
        assert_eq!(entities("a/PetType.java", PET_TYPE)[0].table, "pet_type");
        // `@Entity` without the JPA import is someone else's annotation.
        assert!(entities("a/Ghost.java", NOT_JPA).is_empty());
        assert_eq!(snake("HTTPServer"), "http_server");
        assert_eq!(snake("Vet"), "vet");
    }

    #[test]
    fn reads_repositories_and_finds_their_entity_by_import_or_package() {
        let all: Vec<Entity> =
            [entities("a/Owner.java", OWNER), entities("a/PetType.java", PET_TYPE)].into_iter().flatten().collect();
        let repo = r#"package org.petclinic.customers.model;

import org.springframework.data.jpa.repository.JpaRepository;

public interface OwnerRepository extends JpaRepository<Owner, Integer> { }
"#;
        let sym = SymbolFact {
            id: "a/OwnerRepository.java#OwnerRepository".into(),
            name: "OwnerRepository".into(),
            file: "a/OwnerRepository.java".into(),
            kind: SymbolKind::Type,
            exported: true,
            parent: None,
            span: nonio_facts::Span { start: 0, end: 0 },
            sig_hash: String::new(),
            body_hash: String::new(),
        };
        let r = repositories("a/OwnerRepository.java", repo, std::slice::from_ref(&sym));
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].symbol.as_deref(), Some("a/OwnerRepository.java#OwnerRepository"));
        assert!(r[0].writes);
        assert_eq!(table_of(&r[0], &all).as_deref(), Some("owners"));

        // Imported from another package; a read-only base.
        let other = r#"package org.petclinic.web;

import org.petclinic.customers.model.PetType;
import org.springframework.data.repository.Repository;

interface Types extends Repository<PetType, Integer> {}
"#;
        let r = repositories("b/Types.java", other, &[]);
        assert!(!r[0].writes);
        assert_eq!(table_of(&r[0], &all).as_deref(), Some("pet_type"));

        // Not Spring's JpaRepository, and an entity the repo doesn't have.
        let own = "package x;\ninterface A extends JpaRepository<Owner, Integer> {}\n";
        assert!(repositories("c/A.java", own, &[]).is_empty());
        let missing = "package x;\nimport org.springframework.data.repository.CrudRepository;\ninterface B extends CrudRepository<Owner, Long> {}\n";
        let r = repositories("c/B.java", missing, &[]);
        assert_eq!(table_of(&r[0], &all), None);
    }
}
