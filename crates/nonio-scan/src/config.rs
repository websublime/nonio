//! Spring Boot configuration as facts (D37): `application.{yml,yaml,properties}` and `bootstrap.*`, read for the
//! settings that link a request to an application: its name, the base path of its routes and Spring Cloud Gateway
//! routes. Only the documents of the default profile count, and only values written as literal text: a `${…}`
//! placeholder, another profile or a shape this reader doesn't know leaves the setting out (fail closed).
//!
//! Keys follow Spring's relaxed binding: `context-path`, `contextPath` and `context_path` are one key, and a YAML key
//! may hold dots (`server.port: 8080`). YAML and properties are read into the same flat map (`a.b[0].c`).

use std::collections::BTreeMap;

use nonio_facts::{ComposeService, GatewayRoute, SpringConfig};
use yaml_rust2::{Yaml, YamlLoader};

/// Whether `path` is a Spring Boot configuration file of the default profile.
pub fn is_spring_config(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let Some((stem, ext)) = name.rsplit_once('.') else { return false };
    matches!(stem, "application" | "bootstrap") && matches!(ext, "yml" | "yaml" | "properties")
}

/// The settings of one configuration file, or `None` when it sets none of them.
pub fn spring_config(path: &str, text: &str) -> Option<SpringConfig> {
    let docs = if path.ends_with(".properties") { properties_docs(text) } else { yaml_docs(text)? };
    let mut flat: BTreeMap<String, String> = BTreeMap::new();
    for doc in docs {
        if doc.keys().any(|k| k == "spring.config.activate.onprofile" || k == "spring.profiles") {
            continue; // another profile's settings
        }
        flat.extend(doc);
    }
    let literal = |k: &str| flat.get(k).filter(|v| !v.contains("${") && !v.is_empty()).cloned();
    let config = SpringConfig {
        name: literal("spring.application.name"),
        base_path: literal("server.servlet.contextpath").or_else(|| literal("spring.webflux.basepath")),
        gateway: gateway_routes(&flat),
        datasource: flat.get("spring.datasource.url").filter(|v| !v.is_empty()).cloned(),
    };
    (config != SpringConfig::default()).then_some(config)
}

/// Whether `path` is a Docker Compose file of the default set (not an override such as `docker-compose.dev.yml`).
pub fn is_compose(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    matches!(name, "compose.yaml" | "compose.yml" | "docker-compose.yaml" | "docker-compose.yml")
}

/// The services of a compose file at `path`, with `build` contexts as repo paths.
pub fn compose_services(path: &str, text: &str) -> Vec<ComposeService> {
    let Ok(docs) = YamlLoader::load_from_str(text) else { return Vec::new() };
    let Some(Yaml::Hash(services)) = docs.first().map(|d| &d["services"]) else { return Vec::new() };
    let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
    let scalar = |y: &Yaml| match y {
        Yaml::String(s) | Yaml::Real(s) => Some(s.clone()),
        Yaml::Integer(i) => Some(i.to_string()),
        Yaml::Boolean(b) => Some(b.to_string()),
        _ => None,
    };
    let mut out = Vec::new();
    for (name, s) in services {
        let Some(name) = scalar(name) else { continue };
        let context = match &s["build"] {
            Yaml::String(c) => Some(c.clone()),
            b @ Yaml::Hash(_) => match &b["context"] {
                Yaml::String(c) => Some(c.clone()),
                Yaml::BadValue => Some(".".into()),
                _ => None,
            },
            _ => None,
        };
        let build = context.filter(|c| !c.contains("${") && !c.contains("://")).and_then(|c| repo_path(dir, &c));
        let environment = match &s["environment"] {
            Yaml::Hash(h) => h.iter().filter_map(|(k, v)| Some((scalar(k)?, scalar(v)))).collect(),
            Yaml::Array(a) => a
                .iter()
                .filter_map(scalar)
                .map(|e| match e.split_once('=') {
                    Some((k, v)) => (k.to_string(), Some(v.to_string())),
                    None => (e, None),
                })
                .collect(),
            _ => Vec::new(),
        };
        let depends_on = match &s["depends_on"] {
            Yaml::Array(a) => a.iter().filter_map(scalar).collect(),
            Yaml::Hash(h) => h.keys().filter_map(scalar).collect(),
            _ => Vec::new(),
        };
        out.push(ComposeService { name, build, image: scalar(&s["image"]), environment, depends_on });
    }
    out
}

/// `rel` (relative to the folder `dir`) as a repo path; `None` when it leaves the repo.
fn repo_path(dir: &str, rel: &str) -> Option<String> {
    let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    for p in rel.trim_end_matches('/').split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

/// A key in Spring's relaxed form: lower case, no `-` or `_`, `[i]` kept.
fn relaxed(key: &str) -> String {
    key.chars().filter(|c| *c != '-' && *c != '_').flat_map(char::to_lowercase).collect()
}

fn yaml_docs(text: &str) -> Option<Vec<BTreeMap<String, String>>> {
    let docs = YamlLoader::load_from_str(text).ok()?;
    Some(
        docs.iter()
            .map(|d| {
                let mut out = BTreeMap::new();
                flatten("", d, &mut out);
                out
            })
            .collect(),
    )
}

fn flatten(prefix: &str, y: &Yaml, out: &mut BTreeMap<String, String>) {
    let join = |k: &str| if prefix.is_empty() { relaxed(k) } else { format!("{prefix}.{}", relaxed(k)) };
    match y {
        Yaml::Hash(h) => {
            for (k, v) in h {
                let key = match k {
                    Yaml::String(s) => s.clone(),
                    Yaml::Integer(i) => i.to_string(),
                    Yaml::Boolean(b) => b.to_string(),
                    _ => continue,
                };
                flatten(&join(&key), v, out);
            }
        }
        Yaml::Array(a) => {
            for (i, v) in a.iter().enumerate() {
                flatten(&format!("{prefix}[{i}]"), v, out);
            }
        }
        Yaml::String(s) | Yaml::Real(s) => {
            out.insert(prefix.to_string(), s.clone());
        }
        Yaml::Integer(i) => {
            out.insert(prefix.to_string(), i.to_string());
        }
        Yaml::Boolean(b) => {
            out.insert(prefix.to_string(), b.to_string());
        }
        _ => {}
    }
}

/// `key=value` (or `key: value`) lines; `#---` and `!---` start a new document.
fn properties_docs(text: &str) -> Vec<BTreeMap<String, String>> {
    let mut docs = vec![BTreeMap::new()];
    for line in text.lines() {
        let line = line.trim();
        if line == "#---" || line == "!---" {
            docs.push(BTreeMap::new());
            continue;
        }
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        let Some(at) = line.find(['=', ':']) else { continue };
        let (k, v) = (line[..at].trim(), line[at + 1..].trim());
        docs.last_mut().expect("one document").insert(relaxed(k), v.to_string());
    }
    docs
}

/// Filters that change the path a route sends on; with one of them the downstream path isn't known.
const REWRITES: [&str; 5] = ["rewritepath", "prefixpath", "setpath", "redirectto", "stripprefix"];

/// The routes under every key Spring Cloud Gateway reads them from (the server WebFlux and WebMVC keys of
/// 4.3+, and the older `spring.cloud.gateway.routes`).
fn gateway_routes(flat: &BTreeMap<String, String>) -> Vec<GatewayRoute> {
    let mut out = Vec::new();
    for base in ["spring.cloud.gateway", "spring.cloud.gateway.server.webflux", "spring.cloud.gateway.server.webmvc"] {
        // A default filter that rewrites paths applies to every route.
        if items(flat, &format!("{base}.defaultfilters")).iter().any(|f| REWRITES.contains(&f.name.as_str())) {
            continue;
        }
        let mut i = 0;
        while let Some(r) = gateway_route(flat, &format!("{base}.routes[{i}]")) {
            out.extend(r);
            i += 1;
        }
    }
    out
}

/// `Some(None)` for a route that is there but can't be read as one of ours; `None` past the last route.
fn gateway_route(flat: &BTreeMap<String, String>, at: &str) -> Option<Option<GatewayRoute>> {
    if !flat.keys().any(|k| k.starts_with(&format!("{at}."))) {
        return None;
    }
    let get = |k: &str| flat.get(&format!("{at}.{k}")).filter(|v| !v.contains("${"));
    let route = || {
        let service = get("uri")?.strip_prefix("lb://")?.trim_end_matches('/').to_string();
        if service.is_empty() || service.contains('/') {
            return None;
        }
        let (mut paths, mut methods) = (Vec::new(), Vec::new());
        for p in items(flat, &format!("{at}.predicates")) {
            match p.name.as_str() {
                "path" => paths.extend(p.args),
                "method" => methods.extend(p.args.iter().map(|m| m.to_uppercase())),
                _ => return None, // another predicate narrows the route in a way the text can't settle
            }
        }
        let mut strip = 0;
        for f in items(flat, &format!("{at}.filters")) {
            if f.name == "stripprefix" {
                strip = f.args.first()?.parse().ok()?;
            } else if REWRITES.contains(&f.name.as_str()) {
                return None;
            }
        }
        if paths.is_empty() || paths.iter().any(|p| p.contains("${") || !p.starts_with('/')) {
            return None;
        }
        Some(GatewayRoute { id: get("id").cloned().unwrap_or_else(|| service.clone()), paths, methods, strip, service })
    };
    Some(route())
}

/// A predicate or filter: its name in relaxed form and its arguments.
struct Item {
    name: String,
    args: Vec<String>,
}

/// The predicates or filters at `at`: the shortcut form (`Path=/a/**,/b/**`, `StripPrefix=2`) or the expanded one
/// (`name: Path` with `args`). An item whose arguments aren't literal text has none.
fn items(flat: &BTreeMap<String, String>, at: &str) -> Vec<Item> {
    let mut out = Vec::new();
    let mut i = 0;
    loop {
        let key = format!("{at}[{i}]");
        if let Some(short) = flat.get(&key) {
            let (name, args) = short.split_once('=').unwrap_or((short, ""));
            let args = args.split(',').map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect();
            out.push(Item { name: relaxed(name.trim()), args });
        } else if let Some(name) = flat.get(&format!("{key}.name")) {
            let args_at = format!("{key}.args.");
            let args = flat.iter().filter(|(k, _)| k.starts_with(&args_at)).map(|(_, v)| v.clone()).collect();
            out.push(Item { name: relaxed(name), args });
        } else {
            return out;
        }
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PETCLINIC_GATEWAY: &str = r#"spring:
  application:
    name: api-gateway
  config:
    import: optional:configserver:${CONFIG_SERVER_URL:http://localhost:8888/}
  cloud:
    gateway:
      server:
        webflux:
          default-filters:
            - name: CircuitBreaker
              args:
                name: defaultCircuitBreaker
                fallbackUri: forward:/fallback
          routes:
            - id: vets-service
              uri: lb://vets-service
              predicates:
                - Path=/api/vet/**
              filters:
                - StripPrefix=2
            - id: genai-service
              uri: lb://genai-service
              predicates:
                - Path=/api/genai/**
              filters:
                - StripPrefix=2
                - CircuitBreaker=name=genaiCircuitBreaker,fallbackUri=/fallback
---
spring:
  config:
    activate:
      on-profile: docker
  cloud:
    gateway:
      routes:
        - id: docker-only
          uri: lb://elsewhere
          predicates:
            - Path=/x/**
"#;

    #[test]
    fn reads_the_name_and_gateway_routes_of_the_default_profile() {
        let c = spring_config("gw/src/main/resources/application.yml", PETCLINIC_GATEWAY).unwrap();
        assert_eq!(c.name.as_deref(), Some("api-gateway"));
        let routes: Vec<String> =
            c.gateway.iter().map(|r| format!("{} {:?} strip={} -> {}", r.id, r.paths, r.strip, r.service)).collect();
        assert_eq!(
            routes,
            [
                "vets-service [\"/api/vet/**\"] strip=2 -> vets-service",
                "genai-service [\"/api/genai/**\"] strip=2 -> genai-service",
            ]
        );
    }

    #[test]
    fn leaves_out_what_is_not_literal_or_rewrites_the_path() {
        let yml = r#"spring.application.name: ${APP_NAME:orders}
server:
  servlet:
    context-path: /shop
spring.cloud.gateway.routes:
  - id: rewrite
    uri: lb://a
    predicates: [Path=/a/**]
    filters:
      - "RewritePath=/a/(?<s>.*), /$\\{s}"
  - id: host
    uri: lb://b
    predicates: [Path=/b/**, Host=**.example.com]
  - id: http
    uri: http://c:8080
    predicates: [Path=/c/**]
  - id: expanded
    uri: lb://d
    predicates:
      - name: Path
        args:
          patterns: /d/**
      - Method=GET,POST
    filters:
      - name: StripPrefix
        args:
          parts: 1
"#;
        let c = spring_config("application.yml", yml).unwrap();
        assert_eq!(c.name, None, "a placeholder is not literal text");
        assert_eq!(c.base_path.as_deref(), Some("/shop"));
        let routes: Vec<String> =
            c.gateway.iter().map(|r| format!("{} {:?} {:?} {}", r.id, r.paths, r.methods, r.strip)).collect();
        assert_eq!(routes, ["expanded [\"/d/**\"] [\"GET\", \"POST\"] 1"]);
    }

    #[test]
    fn reads_compose_services_with_their_build_folder_and_environment() {
        let yml = r#"services:
  mysql:
    image: mysql:8.2
    environment:
      - MYSQL_ALLOW_EMPTY_PASSWORD=yes
      - MYSQL_USER
  backend:
    depends_on:
      - mysql
    build:
      context: ./backend
      dockerfile: Dockerfile
    environment:
      DB_HOST: mysql:3306
      PORT: 8080
  web:
    build: ../outside/../web
"#;
        let s = compose_services("deploy/docker-compose.yml", yml);
        let got: Vec<String> = s
            .iter()
            .map(|s| format!("{} {:?} {:?} {:?} {:?}", s.name, s.build, s.image, s.environment, s.depends_on))
            .collect();
        assert_eq!(
            got,
            [
                "mysql None Some(\"mysql:8.2\") [(\"MYSQL_ALLOW_EMPTY_PASSWORD\", Some(\"yes\")), (\"MYSQL_USER\", None)] []",
                "backend Some(\"deploy/backend\") None [(\"DB_HOST\", Some(\"mysql:3306\")), (\"PORT\", Some(\"8080\"))] [\"mysql\"]",
                "web Some(\"web\") None [] []",
            ]
        );
        assert!(
            is_compose("docker-compose.yml") && is_compose("a/compose.yaml") && !is_compose("docker-compose.dev.yml")
        );
        let ds = spring_config(
            "application.yml",
            "spring:\n  datasource:\n    url: jdbc:mysql://${DB_HOST}/${DB_DATABASE}\n",
        )
        .unwrap();
        assert_eq!(ds.datasource.as_deref(), Some("jdbc:mysql://${DB_HOST}/${DB_DATABASE}"));
    }

    #[test]
    fn reads_properties_and_their_profile_documents() {
        let props = "spring.application.name=customers-service\nspring.cloud.gateway.routes[0].uri=lb://x\nspring.cloud.gateway.routes[0].predicates[0]=Path=/x/**\n#---\nspring.config.activate.on-profile=dev\nspring.application.name=other\n";
        let c = spring_config("svc/src/main/resources/application.properties", props).unwrap();
        assert_eq!(c.name.as_deref(), Some("customers-service"));
        assert_eq!(c.gateway.len(), 1);
        assert!(is_spring_config("a/b/application.yaml") && is_spring_config("bootstrap.properties"));
        assert!(!is_spring_config("application-docker.yml") && !is_spring_config("app.yml"));
    }
}
