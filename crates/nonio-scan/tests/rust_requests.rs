//! Requests sent with reqwest and ureq: a fact only when the client is the library's by what the code writes and
//! the host of the URL is literal text.

use std::collections::BTreeSet;
use std::rc::Rc;

use nonio_scan::graph_facts;

const CRATE: (&str, &str) = ("Cargo.toml", "[package]\nname = \"shop\"\n");

/// Every request of the repo: `(from, "METHOD host path via", exact)`.
fn requests(files: &[(&str, &str)]) -> BTreeSet<(String, String, bool)> {
    let texts: Vec<(String, Rc<str>)> = files.iter().map(|(p, t)| (p.to_string(), Rc::from(*t))).collect();
    graph_facts(&texts)
        .into_values()
        .flat_map(|facts| {
            facts.requests.into_iter().map(|r| {
                let lib = r.via.trim_start_matches("vendor:").to_string();
                (r.from, format!("{} {} {} {lib}", r.method, r.host.unwrap_or_default(), r.url), r.exact)
            })
        })
        .collect()
}

fn set(expected: &[(&str, &str, bool)]) -> BTreeSet<(String, String, bool)> {
    expected.iter().map(|(a, b, c)| (a.to_string(), b.to_string(), *c)).collect()
}

#[test]
fn functions_and_urls() {
    let main = r#"
mod fake;

const ORDERS: &str = "http://orders:8080/api/orders";
static mut MUTABLE: &str = "http://mutable:8080/api";

async fn list() {
    reqwest::get(ORDERS).await;
}

async fn one(id: u32) {
    reqwest::get(format!("http://orders:8080/api/orders/{id}?full=1")).await;
}

async fn items(id: u32, n: u32) {
    let url = format!("http://orders:8080/api/orders/{}/items/{}", id, n);
    reqwest::get(&url).await;
}

fn blocking() {
    reqwest::blocking::get("http://billing:9000/invoices".to_string());
}

async fn port(port: u16) {
    reqwest::get(format!("http://127.0.0.1:{port}/health")).await;
}

fn root() {
    reqwest::blocking::get("http://billing:9000");
}

fn agent(id: &str) {
    ureq::post("http://billing:9000/invoices").call();
    ureq::delete(&("http://billing:9000/invoices/".to_owned() + id)).call();
}

// Decoys: nothing below is a request with a known host.
async fn decoys(base: &str, id: u32) {
    reqwest::get(format!("{base}/api/orders")).await;
    reqwest::get(format!("http://{base}/api/orders")).await;
    reqwest::get(format!("http://orders-{id}:8080/api/orders")).await;
    reqwest::get(format!("http://orders:8080{base}")).await;
    reqwest::get(base).await;
    reqwest::get("/relative").await;
    reqwest::get(unsafe { MUTABLE }).await;
    let mut url = "http://billing:9000/first".to_string();
    url = base.to_string();
    reqwest::get(&url).await;
    fake::get("http://orders:8080/fake-module");
    let reqwest = fake::Lib;
    reqwest.get("http://orders:8080/shadowed");
}

fn main() {}
"#;
    let fake = r#"
pub struct Lib;
impl Lib {
    pub fn get(&self, url: &str) {}
}
pub fn get(url: &str) {}
"#;
    let other = r#"
use crate::fake as reqwest;
use crate::fake::get;

fn decoys() {
    reqwest::get("http://orders:8080/aliased");
    get("http://orders:8080/imported");
}
"#;
    let main = main.replace("mod fake;", "mod fake;\nmod other;");
    let got = requests(&[CRATE, ("src/main.rs", &main), ("src/fake.rs", fake), ("src/other.rs", other)]);
    let expected = set(&[
        ("src/main.rs#list", "GET orders:8080 /api/orders reqwest", true),
        ("src/main.rs#one", "GET orders:8080 /api/orders/{} reqwest", false),
        ("src/main.rs#items", "GET orders:8080 /api/orders/{}/items/{} reqwest", false),
        ("src/main.rs#blocking", "GET billing:9000 /invoices reqwest", true),
        ("src/main.rs#root", "GET billing:9000 / reqwest", true),
        ("src/main.rs#port", "GET 127.0.0.1 /health reqwest", false),
        ("src/main.rs#agent", "POST billing:9000 /invoices ureq", true),
        ("src/main.rs#agent", "DELETE billing:9000 /invoices/{} ureq", false),
    ]);
    assert_eq!(got, expected);
}

#[test]
fn clients_by_their_written_type() {
    let main = r#"
mod fake;

use std::sync::Arc;

use reqwest::blocking::Client as Blocking;
use reqwest::{Client, Method};

struct Service {
    http: Client,
    shared: Arc<reqwest::Client>,
    other: fake::Client,
}

fn build() -> reqwest::Client {
    Client::builder().build().unwrap()
}

impl Service {
    async fn field(&self) {
        self.http.get("http://orders:8080/field").send().await;
        self.shared.put("http://orders:8080/shared").send().await;
    }

    // Decoy: a client of the repo.
    async fn decoy(&self) {
        self.other.get("http://orders:8080/fake-field");
    }
}

async fn param(client: &Client, other: &fake::Client, data: actix_web::web::Data<Client>) {
    client.post("http://orders:8080/param").send().await;
    data.get("http://orders:8080/data").send().await;
    other.get("http://orders:8080/fake-param");
}

async fn made(id: u32) {
    let a = Client::new();
    a.delete(format!("http://orders:8080/made/{id}")).send().await;
    let b = reqwest::Client::builder().user_agent("x").build().unwrap();
    b.patch("http://orders:8080/built").send().await;
    let c: Client = Default::default();
    c.head("http://orders:8080/declared").send().await;
    let d = build();
    d.request(Method::PUT, "http://orders:8080/returned").send().await;
    d.request(pick(), "http://orders:8080/unknown").send().await;
    Client::new().get("http://orders:8080/inline").send().await;
    let e = a.clone();
    e.get("http://orders:8080/cloned").send().await;
}

fn blocking() {
    let c = Blocking::new();
    c.get("http://billing:9000/blocking").send();
}

fn agents(kept: &ureq::Agent) {
    let agent = ureq::builder().user_agent("x").build();
    agent.get("http://billing:9000/agent").call();
    kept.put("http://billing:9000/kept").call();
    ureq::agent().delete("http://billing:9000/inline").call();
}

fn pick() -> Method {
    Method::GET
}

// Decoys: `get` on what is not reqwest's client.
fn decoys(map: std::collections::HashMap<&str, u32>) {
    map.get("http://orders:8080/map");
    let f = fake::Client::new();
    f.get("http://orders:8080/fake-local");
    let g = fake::build();
    g.get("http://orders:8080/fake-returned");
}

fn main() {}
"#;
    let fake = r#"
pub struct Client;
impl Client {
    pub fn new() -> Self { Client }
    pub fn get(&self, url: &str) {}
}
pub fn build() -> Client { Client }
"#;
    let other = r#"
use crate::fake::Client;

fn decoy() {
    let c = Client::new();
    c.get("http://orders:8080/fake-import");
}
"#;
    let main = main.replace("mod fake;", "mod fake;\nmod other;");
    let got = requests(&[CRATE, ("src/main.rs", &main), ("src/fake.rs", fake), ("src/other.rs", other)]);
    let expected = set(&[
        ("src/main.rs#Service.field", "GET orders:8080 /field reqwest", true),
        ("src/main.rs#Service.field", "PUT orders:8080 /shared reqwest", true),
        ("src/main.rs#param", "POST orders:8080 /param reqwest", true),
        ("src/main.rs#param", "GET orders:8080 /data reqwest", true),
        ("src/main.rs#made", "DELETE orders:8080 /made/{} reqwest", false),
        ("src/main.rs#made", "PATCH orders:8080 /built reqwest", true),
        ("src/main.rs#made", "HEAD orders:8080 /declared reqwest", true),
        ("src/main.rs#made", "PUT orders:8080 /returned reqwest", true),
        ("src/main.rs#made", "? orders:8080 /unknown reqwest", true),
        ("src/main.rs#made", "GET orders:8080 /inline reqwest", true),
        ("src/main.rs#made", "GET orders:8080 /cloned reqwest", true),
        ("src/main.rs#blocking", "GET billing:9000 /blocking reqwest", true),
        ("src/main.rs#agents", "GET billing:9000 /agent ureq", true),
        ("src/main.rs#agents", "PUT billing:9000 /kept ureq", true),
        ("src/main.rs#agents", "DELETE billing:9000 /inline ureq", true),
    ]);
    assert_eq!(got, expected);
}
