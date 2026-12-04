//! Requests sent with Spring's HTTP clients in Java (D37): `WebClient`, `RestClient` and `RestTemplate`, read from the
//! syntax tree like the routes in [`crate::spring`].
//!
//! A call is a request only when what it is called on is one of these clients by its written type: a field, local or
//! parameter declared as `WebClient`, `WebClient.Builder`, `RestClient`, `RestClient.Builder` or `RestTemplate` (the
//! type imported from Spring, or written in full), or a chain that starts at the class itself (`WebClient.create()`).
//! Never by the name of the variable (D16).
//!
//! The URL must be absolute with a literal host: a string literal, literals joined with `+`, or a name whose only
//! value is a literal (a local, or a field assigned nowhere but where it is declared). `{name}` URI variables and
//! anything else in the path are `{}`. A URL relative to a base URL, or with a host that isn't literal text, is no
//! request: the host is what tells which application it reaches.

use nonio_facts::{url_host, url_path, RequestFact, SymbolFact, SymbolKind, UNKNOWN_METHOD};
use tree_sitter::{Node, Parser};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Lib {
    WebClient,
    RestClient,
    RestTemplate,
}

impl Lib {
    fn vendor(self) -> &'static str {
        match self {
            Self::WebClient => "vendor:spring-webclient",
            Self::RestClient => "vendor:spring-restclient",
            Self::RestTemplate => "vendor:spring-resttemplate",
        }
    }

    fn from_type(ty: &str, imports: &[String]) -> Option<Self> {
        let ty = ty.split('<').next().unwrap_or(ty).trim();
        let (lib, pkg) = [
            ("WebClient", (Self::WebClient, "org.springframework.web.reactive.function.client")),
            ("RestClient", (Self::RestClient, "org.springframework.web.client")),
            ("RestTemplate", (Self::RestTemplate, "org.springframework.web.client")),
        ]
        .into_iter()
        .find_map(|(name, (lib, pkg))| {
            let short = ty.strip_prefix(&format!("{pkg}.")).unwrap_or(ty);
            (short == name || short == format!("{name}.Builder")).then_some((lib, pkg))
        })?;
        let name = match lib {
            Self::WebClient => "WebClient",
            Self::RestClient => "RestClient",
            Self::RestTemplate => "RestTemplate",
        };
        let full = ty.starts_with(&format!("{pkg}."));
        let imported = imports.iter().any(|i| *i == format!("{pkg}.{name}") || *i == format!("{pkg}.*"));
        (full || imported).then_some(lib)
    }
}

const VERBS: [&str; 7] = ["get", "post", "put", "delete", "patch", "head", "options"];

/// `RestTemplate` methods that take the URL first, with the method they send.
const TEMPLATE: [(&str, &str); 10] = [
    ("getForObject", "GET"),
    ("getForEntity", "GET"),
    ("postForObject", "POST"),
    ("postForEntity", "POST"),
    ("postForLocation", "POST"),
    ("put", "PUT"),
    ("delete", "DELETE"),
    ("patchForObject", "PATCH"),
    ("headForHeaders", "HEAD"),
    ("exchange", ""),
];

/// The requests sent with Spring's HTTP clients in one Java file, each from the innermost method in `symbols`.
pub fn java_requests(path: &str, text: &str, symbols: &[SymbolFact]) -> Vec<RequestFact> {
    if !path.ends_with(".java") || !["WebClient", "RestClient", "RestTemplate"].iter().any(|n| text.contains(n)) {
        return Vec::new();
    }
    let mut parser = Parser::new();
    if parser.set_language(&tree_sitter_java::LANGUAGE.into()).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(text, None) else { return Vec::new() };
    let root = tree.root_node();
    let imports: Vec<String> = children(root)
        .into_iter()
        .filter(|n| n.kind() == "import_declaration")
        .map(|n| {
            let t = &text[n.byte_range()];
            t.trim_start_matches("import").trim().trim_end_matches(';').trim().to_string()
        })
        .collect();
    let r = Reader { text, path, symbols, imports };
    let mut out = Vec::new();
    r.walk(root, &mut out);
    out.dedup();
    out
}

fn children(n: Node<'_>) -> Vec<Node<'_>> {
    let mut c = n.walk();
    n.children(&mut c).collect()
}

fn named(n: Node<'_>) -> Vec<Node<'_>> {
    let mut c = n.walk();
    n.named_children(&mut c).collect()
}

struct Reader<'a> {
    text: &'a str,
    path: &'a str,
    symbols: &'a [SymbolFact],
    imports: Vec<String>,
}

/// A variable a name may stand for: its declared type and the value it is declared with.
struct Var<'t> {
    ty: String,
    value: Option<Node<'t>>,
    /// Assigned only where it is declared.
    once: bool,
}

impl<'a> Reader<'a> {
    fn src(&self, n: Node<'_>) -> &'a str {
        &self.text[n.byte_range()]
    }

    fn walk(&self, n: Node<'_>, out: &mut Vec<RequestFact>) {
        if n.kind() == "method_invocation" {
            if let Some(r) = self.request(n) {
                out.push(r);
            }
        }
        for c in children(n) {
            self.walk(c, out);
        }
    }

    /// `<client chain>.get().uri(url, …)`, `.method(HttpMethod.X).uri(url, …)`, or `<template>.getForObject(url, …)`.
    fn request(&self, call: Node<'_>) -> Option<RequestFact> {
        let name = self.src(call.child_by_field_name("name")?);
        let args = named(call.child_by_field_name("arguments")?);
        let object = call.child_by_field_name("object")?;
        let (lib, method, url) = if name == "uri" {
            if object.kind() != "method_invocation" {
                return None;
            }
            let verb = self.src(object.child_by_field_name("name")?);
            let method = if VERBS.contains(&verb) {
                verb.to_uppercase()
            } else if verb == "method" {
                let a = named(object.child_by_field_name("arguments")?);
                self.http_method(a.first().copied())
            } else {
                return None;
            };
            let lib = self.client_of(object.child_by_field_name("object")?, call)?;
            if lib == Lib::RestTemplate {
                return None;
            }
            (lib, method, *args.first()?)
        } else {
            let (_, fixed) = TEMPLATE.iter().find(|(n, _)| *n == name)?;
            if self.client_of(object, call)? != Lib::RestTemplate {
                return None;
            }
            let method = if fixed.is_empty() { self.http_method(args.get(1).copied()) } else { (*fixed).to_string() };
            (Lib::RestTemplate, method, *args.first()?)
        };
        let (raw, holes) = self.value(url, call)?;
        let host = url_host(&raw).filter(|h| !h.contains("{}"))?;
        let url = url_path(&raw)?;
        Some(RequestFact {
            from: self.enclosing(call.start_byte()).unwrap_or_else(|| self.path.to_string()),
            method,
            url,
            host: Some(host),
            exact: holes == 0,
            via: lib.vendor().into(),
        })
    }

    /// `HttpMethod.POST` as `POST`; anything else unknown.
    fn http_method(&self, arg: Option<Node<'_>>) -> String {
        let Some(a) = arg else { return UNKNOWN_METHOD.into() };
        let t = self.src(a);
        match t.strip_prefix("HttpMethod.") {
            Some(m) if VERBS.contains(&m.to_lowercase().as_str()) => m.to_uppercase(),
            _ => UNKNOWN_METHOD.into(),
        }
    }

    /// The client a chain starts from: a variable declared with a client type, or the client class itself
    /// (`WebClient.create()`, `RestClient.builder()`).
    fn client_of(&self, mut n: Node<'_>, at: Node<'_>) -> Option<Lib> {
        loop {
            match n.kind() {
                "method_invocation" => {
                    let object = n.child_by_field_name("object")?;
                    n = object;
                }
                "identifier" => {
                    let name = self.src(n);
                    if let Some(v) = self.var(name, at) {
                        return Lib::from_type(&v.ty, &self.imports);
                    }
                    return Lib::from_type(name, &self.imports);
                }
                "field_access" => {
                    let object = n.child_by_field_name("object")?;
                    if object.kind() != "this" {
                        return Lib::from_type(self.src(n), &self.imports);
                    }
                    let field = self.src(n.child_by_field_name("field")?);
                    return Lib::from_type(&self.field(field, at)?.ty, &self.imports);
                }
                "scoped_identifier" => return Lib::from_type(self.src(n), &self.imports),
                _ => return None,
            }
        }
    }

    /// The text a URL expression always has, with `{}` for what isn't literal, and how many `{}` it has.
    fn value(&self, n: Node<'_>, at: Node<'_>) -> Option<(String, usize)> {
        match n.kind() {
            "string_literal" => {
                let t = self.src(n);
                if t.starts_with("\"\"\"") {
                    return None;
                }
                let inner = t.strip_prefix('"')?.strip_suffix('"')?;
                if inner.contains('\\') {
                    return None;
                }
                let (s, holes) = uri_vars(inner);
                Some((s, holes))
            }
            "binary_expression" => {
                let op = n.child_by_field_name("operator").map(|o| self.src(o));
                if op != Some("+") {
                    return Some(("{}".into(), 1));
                }
                let (l, lh) = self.value(n.child_by_field_name("left")?, at)?;
                let (r, rh) = self.value(n.child_by_field_name("right")?, at)?;
                Some((l + &r, lh + rh))
            }
            "parenthesized_expression" => self.value(*named(n).first()?, at),
            "identifier" => {
                let v = self.var(self.src(n), at);
                match v {
                    Some(Var { value: Some(init), once: true, .. }) if is_literal(init) => self.value(init, at),
                    _ => Some(("{}".into(), 1)),
                }
            }
            "field_access" if n.child_by_field_name("object").is_some_and(|o| o.kind() == "this") => {
                let field = self.src(n.child_by_field_name("field")?);
                match self.field(field, at) {
                    Some(Var { value: Some(init), once: true, .. }) if is_literal(init) => self.value(init, at),
                    _ => Some(("{}".into(), 1)),
                }
            }
            _ => Some(("{}".into(), 1)),
        }
    }

    /// What a bare name means at `at`: a local or parameter of the enclosing method, else a field of the class.
    fn var<'t>(&self, name: &str, at: Node<'t>) -> Option<Var<'t>> {
        let mut n = at;
        while let Some(p) = n.parent() {
            n = p;
            if matches!(n.kind(), "method_declaration" | "constructor_declaration" | "lambda_expression") {
                if let Some(v) = self.local(name, n) {
                    return Some(v);
                }
            }
            if n.kind() == "class_body" {
                break;
            }
        }
        self.field(name, at)
    }

    /// A parameter or local variable of `method` named `name`.
    fn local<'t>(&self, name: &str, method: Node<'t>) -> Option<Var<'t>> {
        if let Some(params) = method.child_by_field_name("parameters") {
            for p in named(params) {
                if p.child_by_field_name("name").is_some_and(|x| self.src(x) == name) {
                    let ty = p.child_by_field_name("type").map(|t| self.src(t).to_string())?;
                    return Some(Var { ty, value: None, once: false });
                }
            }
        }
        let body = method.child_by_field_name("body")?;
        let mut found = None;
        self.find_decl(body, "local_variable_declaration", name, &mut found);
        let (ty, value) = found?;
        let once = !self.assigned(body, name, false);
        Some(Var { ty, value, once })
    }

    /// A field named `name` of the class around `at`.
    fn field<'t>(&self, name: &str, at: Node<'t>) -> Option<Var<'t>> {
        let mut n = at;
        while n.kind() != "class_body" {
            n = n.parent()?;
        }
        let body = n;
        for f in named(body).into_iter().filter(|c| c.kind() == "field_declaration") {
            let ty = f.child_by_field_name("type").map(|t| self.src(t).to_string())?;
            for d in named(f).into_iter().filter(|d| d.kind() == "variable_declarator") {
                if d.child_by_field_name("name").is_some_and(|x| self.src(x) == name) {
                    let value = d.child_by_field_name("value");
                    let once = !self.assigned(body, name, true);
                    return Some(Var { ty, value, once });
                }
            }
        }
        None
    }

    fn find_decl<'t>(&self, n: Node<'t>, kind: &str, name: &str, found: &mut Option<(String, Option<Node<'t>>)>) {
        if n.kind() == kind {
            let ty = n.child_by_field_name("type").map(|t| self.src(t).to_string()).unwrap_or_default();
            for d in named(n).into_iter().filter(|d| d.kind() == "variable_declarator") {
                if d.child_by_field_name("name").is_some_and(|x| self.src(x) == name) && found.is_none() {
                    *found = Some((ty.clone(), d.child_by_field_name("value")));
                }
            }
        }
        for c in children(n) {
            self.find_decl(c, kind, name, found);
        }
    }

    /// Whether `name` (or `this.name`, for a field) is assigned anywhere under `n`, or changed with `++`/`--`.
    fn assigned(&self, n: Node<'_>, name: &str, field: bool) -> bool {
        if n.kind() == "assignment_expression" {
            if let Some(left) = n.child_by_field_name("left") {
                let target = match left.kind() {
                    "identifier" => Some(self.src(left)),
                    "field_access" if field => left.child_by_field_name("field").map(|f| self.src(f)),
                    _ => None,
                };
                if target == Some(name) {
                    return true;
                }
            }
        }
        children(n).into_iter().any(|c| self.assigned(c, name, field))
    }

    fn enclosing(&self, at: usize) -> Option<String> {
        self.symbols
            .iter()
            .filter(|s| matches!(s.kind, SymbolKind::Method | SymbolKind::Function))
            .filter(|s| s.span.start <= at && at < s.span.end)
            .min_by_key(|s| s.span.end - s.span.start)
            .map(|s| s.id.clone())
    }
}

fn is_literal(n: Node<'_>) -> bool {
    match n.kind() {
        "string_literal" => true,
        "binary_expression" | "parenthesized_expression" => {
            let mut c = n.walk();
            let all: Vec<Node<'_>> = n.named_children(&mut c).collect();
            all.into_iter().all(is_literal)
        }
        _ => false,
    }
}

/// `{name}` URI template variables as `{}`, with their count.
fn uri_vars(s: &str) -> (String, usize) {
    let mut out = String::new();
    let mut holes = 0;
    let mut rest = s;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        match rest[i..].find('}') {
            Some(j) => {
                out.push_str("{}");
                holes += 1;
                rest = &rest[i + j + 1..];
            }
            None => {
                out.push_str(&rest[i..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    (out, holes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nonio_facts::Span;

    fn sym(file: &str, name: &str, text: &str, needle: &str) -> SymbolFact {
        let start = text.find(needle).unwrap();
        SymbolFact {
            id: format!("{file}#{name}"),
            file: file.into(),
            name: name.into(),
            kind: SymbolKind::Method,
            exported: true,
            parent: None,
            span: Span { start, end: start + needle.len() },
            sig_hash: String::new(),
            body_hash: String::new(),
        }
    }

    fn got(r: &[RequestFact]) -> Vec<String> {
        r.iter().map(|r| format!("{} {} {} {:?} {} {}", r.from, r.method, r.url, r.host, r.exact, r.via)).collect()
    }

    #[test]
    fn reads_webclient_requests_with_a_literal_host() {
        // spring-petclinic-microservices: CustomersServiceClient and VisitsServiceClient.
        let f = "C.java";
        let t = r#"import org.springframework.web.reactive.function.client.WebClient;
class C {
    private final WebClient.Builder webClientBuilder;
    private String hostname = "http://visits-service/";
    private static final String VETS = "http://vets-service/";
    C(WebClient.Builder b) { this.webClientBuilder = b; }
    Mono<Owner> owner(int id) {
        return webClientBuilder.build().get().uri("http://customers-service/owners/{ownerId}", id).retrieve().bodyToMono(Owner.class);
    }
    Mono<Visits> visits(String ids) {
        return webClientBuilder.build().get().uri(hostname + "pets/visits?petId={petId}", ids).retrieve().bodyToMono(Visits.class);
    }
    void setHostname(String h) { this.hostname = h; }
    Mono<Vets> vets() {
        String local = "http://vets-service/";
        webClientBuilder.build().post().uri(VETS + "vets").retrieve();
        return webClientBuilder.build().method(HttpMethod.PUT).uri(local + "vets/" + 1).retrieve().bodyToMono(Vets.class);
    }
}
"#;
        let symbols = [
            sym(f, "C.owner", t, "Mono<Owner> owner"),
            sym(f, "C.visits", t, "Mono<Visits> visits"),
            sym(f, "C.vets", t, "Mono<Vets> vets"),
        ];
        let symbols: Vec<SymbolFact> = symbols
            .into_iter()
            .map(|mut s| {
                s.span.end = t[s.span.start..].find("\n    }").map_or(t.len(), |e| s.span.start + e);
                s
            })
            .collect();
        assert_eq!(
            got(&java_requests(f, t, &symbols)),
            [
                "C.java#C.owner GET /owners/{} Some(\"customers-service\") false vendor:spring-webclient",
                // `hostname` has a setter: its value isn't only the literal, so no request.
                "C.java#C.vets POST /vets Some(\"vets-service\") true vendor:spring-webclient",
                "C.java#C.vets PUT /vets/{} Some(\"vets-service\") false vendor:spring-webclient",
            ]
        );
    }

    #[test]
    fn reads_rest_client_and_rest_template_by_their_written_type() {
        let f = "D.java";
        let t = r#"import org.springframework.web.client.RestClient;
import org.springframework.web.client.RestTemplate;
class D {
    private final RestClient restClient = RestClient.builder().build();
    private final RestTemplate template;
    private final Other webClient;
    void a(int id) {
        restClient.post().uri("http://customers-service/owners/" + id + "/pets").retrieve();
        restClient.get().uri(base() + "/owners").retrieve();
        template.getForObject("http://billing:8080/invoices", String.class);
        template.exchange("http://billing/invoices/{id}", HttpMethod.DELETE, null, Void.class, id);
        template.exchange("http://billing/invoices", m, null, Void.class);
        webClient.get().uri("http://customers-service/owners").retrieve();
        RestClient.create().get().uri("https://api.stripe.com/v1/charges").retrieve();
    }
}
"#;
        assert_eq!(
            got(&java_requests(f, t, &[])),
            [
                "D.java POST /owners/{}/pets Some(\"customers-service\") false vendor:spring-restclient",
                "D.java GET /invoices Some(\"billing:8080\") true vendor:spring-resttemplate",
                "D.java DELETE /invoices/{} Some(\"billing\") false vendor:spring-resttemplate",
                "D.java ? /invoices Some(\"billing\") true vendor:spring-resttemplate",
                "D.java GET /v1/charges Some(\"api.stripe.com\") true vendor:spring-restclient",
            ],
            "a host from a call is not literal; `webClient` of another type is not a client"
        );
    }

    #[test]
    fn needs_the_spring_import() {
        let t = "class E { WebClient c; void a() { c.get().uri(\"http://x/y\").retrieve(); } }\n";
        assert!(java_requests("E.java", t, &[]).is_empty());
    }
}
