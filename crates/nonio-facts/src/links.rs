//! Links between the services of a Docker Compose file, read from configuration (D37 rule 3): a URL whose host is
//! literally the name of another service. Pure: it reads facts, never files.

use std::sync::OnceLock;

use regex::Regex;

use crate::contract::{ComposeService, SpringConfig};

/// One service reaching another by its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceLink {
    pub from: String,
    pub to: String,
    /// Where the URL is: `env SPRING_DATASOURCE_URL`, or `spring.datasource.url` (with the compose variables it took).
    pub via: String,
    /// The URL, with compose's values in place of its `${…}` (`{}` where compose gives none).
    pub url: String,
}

/// The host of a URL with a scheme (`jdbc:mysql://db:3306/x`, `postgres://u:p@db/x`, `http://api:8080`). `None`
/// when a value compose doesn't give stands in the host or port.
pub fn url_service_host(url: &str) -> Option<String> {
    static URL: OnceLock<Regex> = OnceLock::new();
    let authority = url.split_once("://")?.1.split(['/', '?', '#']).next()?;
    if authority.contains(UNSET) {
        return None;
    }
    let re =
        URL.get_or_init(|| Regex::new(r"^[A-Za-z][A-Za-z0-9+.:-]*://(?:[^@/?#]*@)?([A-Za-z0-9_.-]+)").expect("valid"));
    Some(re.captures(url.trim())?[1].to_string())
}

/// Stands for a value compose doesn't give in a filled URL.
const UNSET: char = '\u{0}';

/// `${NAME}` and `${NAME:default}` in `text`, filled from `env`; one with no literal value there becomes [`UNSET`]
/// (a Spring default is not taken: compose decides what the application sees).
fn fill(text: &str, env: &[(String, Option<String>)]) -> String {
    static VAR: OnceLock<Regex> = OnceLock::new();
    let re = VAR.get_or_init(|| Regex::new(r"\$\{([A-Za-z0-9_.-]+)(?::[^}]*)?\}").expect("valid"));
    let mut out = String::new();
    let mut last = 0;
    for c in re.captures_iter(text) {
        let m = c.get(0).expect("match");
        let value = env.iter().find(|(k, _)| *k == c[1]).and_then(|(_, v)| v.as_ref()).filter(|v| !v.contains("${"));
        out.push_str(&text[last..m.start()]);
        match value {
            Some(v) => out.push_str(v),
            None => out.push(UNSET),
        }
        last = m.end();
    }
    out.push_str(&text[last..]);
    out
}

/// The links between `services`: from a service, a URL in its `environment`, or the `spring.datasource.url` of the
/// application built from its folder (`apps`: application folder and configuration) with compose's variables filled
/// in, whose host is the name of another service. Only literal text counts: a value passed through from the shell,
/// or a placeholder compose doesn't set, links nothing. Sorted, without duplicates.
pub fn service_links(services: &[ComposeService], apps: &[(String, SpringConfig)]) -> Vec<ServiceLink> {
    let mut out = Vec::new();
    let names: Vec<&str> = services.iter().map(|s| s.name.as_str()).collect();
    let mut link = |from: &ComposeService, via: String, url: String| {
        if let Some(host) = url_service_host(&url) {
            if host != from.name && names.contains(&host.as_str()) {
                out.push(ServiceLink { from: from.name.clone(), to: host, via, url: url.replace(UNSET, "{}") });
            }
        }
    };
    for s in services {
        for (k, v) in &s.environment {
            if let Some(v) = v.as_ref().filter(|v| !v.contains("${")) {
                link(s, format!("env {k}"), v.clone());
            }
        }
        let Some(folder) = &s.build else { continue };
        let mut built = apps.iter().filter(|(f, _)| f == folder);
        let (Some((_, app)), None) = (built.next(), built.next()) else { continue };
        if let Some(url) = app.datasource.as_deref().map(|d| fill(d, &s.environment)) {
            link(s, "spring.datasource.url".into(), url);
        }
    }
    out.sort_by(|a, b| (&a.from, &a.to, &a.via).cmp(&(&b.from, &b.to, &b.via)));
    out.dedup();
    out
}

/// The service of a compose file whose block holds `line` (1-based): the key, under top-level `services:`, of the
/// nearest line above (or at) it with the indent of the first service. `None` outside `services:`.
pub fn compose_service_at(text: &str, line: usize) -> Option<String> {
    let lines: Vec<&str> = text.split('\n').collect();
    let indent = |l: &str| l.len() - l.trim_start().len();
    let blank = |l: &str| l.trim().is_empty() || l.trim_start().starts_with('#');
    let start = lines.iter().position(|l| l.trim_end() == "services:")?;
    let first = lines.iter().skip(start + 1).find(|l| !blank(l))?;
    let depth = indent(first);
    let end = lines
        .iter()
        .enumerate()
        .skip(start + 1)
        .find(|(_, l)| !blank(l) && indent(l) == 0)
        .map_or(lines.len(), |(i, _)| i);
    if depth == 0 || line <= start + 1 || line > end {
        return None;
    }
    for l in lines[start + 1..line].iter().rev() {
        if blank(l) {
            continue;
        }
        match indent(l) {
            d if d == depth => {
                let key = l.trim().strip_suffix(':').or_else(|| l.trim().split_once(':').map(|(k, _)| k))?;
                return Some(key.trim().trim_matches(['"', '\'']).to_string());
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_the_service_a_line_is_in() {
        let text = "version: '3'\nservices:\n  api:\n    build: ./backend\n    environment:\n      - X=1\n\n  \"db\":\n    image: postgres:16\nvolumes:\n  data:\n";
        assert_eq!(compose_service_at(text, 3).as_deref(), Some("api"));
        assert_eq!(compose_service_at(text, 6).as_deref(), Some("api"));
        assert_eq!(compose_service_at(text, 9).as_deref(), Some("db"));
        assert_eq!(compose_service_at(text, 2), None);
        assert_eq!(compose_service_at(text, 11), None);
    }

    use super::*;

    fn svc(name: &str, build: Option<&str>, env: &[(&str, Option<&str>)]) -> ComposeService {
        ComposeService {
            name: name.into(),
            build: build.map(str::to_string),
            image: None,
            environment: env.iter().map(|(k, v)| (k.to_string(), v.map(str::to_string))).collect(),
            depends_on: Vec::new(),
        }
    }

    fn got(links: &[ServiceLink]) -> Vec<String> {
        links.iter().map(|l| format!("{} -> {} via {}", l.from, l.to, l.via)).collect()
    }

    #[test]
    fn a_datasource_url_in_the_compose_environment_names_the_database_service() {
        // spring-security-react-ant-design-polls-app
        let services = [
            svc(
                "app-server",
                Some("polling-app-server"),
                &[("SPRING_DATASOURCE_URL", Some("jdbc:mysql://db:3306/polls?useSSL=false"))],
            ),
            svc("app-client", Some("polling-app-client"), &[]),
            svc("db", None, &[("MYSQL_DATABASE", Some("polls"))]),
        ];
        assert_eq!(got(&service_links(&services, &[])), ["app-server -> db via env SPRING_DATASOURCE_URL"]);
    }

    #[test]
    fn a_placeholder_in_the_datasource_is_filled_from_the_compose_environment() {
        // dockerized-spring-react-mysql: `jdbc:mysql://${DB_HOST}/${DB_DATABASE}` and `DB_HOST=mysql:3306`.
        let services = [
            svc("mysql", None, &[("MYSQL_USER", None)]),
            svc("backend", Some("backend"), &[("DB_HOST", Some("mysql:3306")), ("DB_DATABASE", None)]),
            svc("other", Some("other"), &[("DB_HOST", None)]),
        ];
        let app = |ds: &str| SpringConfig { datasource: Some(ds.into()), ..SpringConfig::default() };
        let apps = [
            ("backend".to_string(), app("jdbc:mysql://${DB_HOST}/${DB_DATABASE}")),
            ("other".to_string(), app("jdbc:mysql://${DB_HOST:mysql}/x")),
        ];
        let links = service_links(&services, &apps);
        assert_eq!(got(&links), ["backend -> mysql via spring.datasource.url"]);
        assert_eq!(links[0].url, "jdbc:mysql://mysql:3306/{}", "the database name is passed from the shell");
    }

    #[test]
    fn hosts_that_are_not_a_service_link_nothing() {
        let services = [
            svc(
                "api",
                Some("api"),
                &[
                    ("DB", Some("postgres://u:p@localhost/x")),
                    ("SELF", Some("http://api:8080")),
                    ("PAY", Some("https://api.stripe.com")),
                ],
            ),
            svc("db", None, &[]),
        ];
        assert!(service_links(&services, &[]).is_empty());
        assert_eq!(url_service_host("redis://cache:6379/0").as_deref(), Some("cache"));
        assert_eq!(url_service_host("mysql:3306"), None);
    }
}
