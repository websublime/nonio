//! Phase 10 (D36): arrows between containers. A box with no symbol that cites a manifest stands for the code under
//! the manifest's folder; one that cites a compose service stands for the service (and its `build` folder). The
//! `shop` fixture has web (Vue/React), backend (Spring), next and nuxt folders and a `docker-compose.yml` with a
//! Postgres and a Redis service.

mod common;

use common::*;
use nonio_core::{Proof, Status};

fn files(root: &std::path::Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out
}

fn report() -> nonio_core::CheckReport {
    let root = fixtures().join("shop");
    let scanner = nonio_scan::Scanner::new(&root, files(&root));
    let map = load(&json("shop.containers.map.json"));
    nonio_core::check(&map, &root, &scanner, &nonio_core::CheckOptions::default()).unwrap()
}

fn status(r: &nonio_core::CheckReport, id: &str) -> (Status, Option<Proof>) {
    (r.edges[id].status, r.edges[id].proof)
}

#[test]
fn a_request_between_containers_is_a_fact_when_a_site_in_one_reaches_a_route_in_the_other() {
    let r = report();
    assert!(r.nodes.values().all(|n| n.status == Status::Confirmed), "{:?}", r.nodes);
    // web/: fetch('/api/orders') and others reach backend's controllers.
    assert_eq!(status(&r, "web-api"), (Status::Confirmed, Some(Proof::Fact)), "{:?}", r.edges["web-api"].reasons);
    // next/app/api/stock/route.ts: the BFF fetches '/api/orders'.
    assert_eq!(status(&r, "next-api"), (Status::Confirmed, Some(Proof::Fact)), "{:?}", r.edges["next-api"].reasons);
    // The backend makes no request to the web app, and the web app none to the next app.
    assert_eq!(r.edges["api-web"].status, Status::Unconfirmed);
    assert_eq!(r.edges["web-next"].status, Status::Unconfirmed);
}

#[test]
fn a_path_that_matches_routes_in_two_containers_proves_nothing() {
    let r = report();
    // fetch(`/api/orders/${id}`) matches nuxt's orders/[id].get.ts and the backend's OrderController.get.
    assert_eq!(r.edges["web-nuxt"].status, Status::Unconfirmed);
    assert!(r.edges["web-nuxt"].reasons[0].contains("also match a route outside"), "{:?}", r.edges["web-nuxt"].reasons);
}

#[test]
fn an_arrow_to_a_database_needs_a_url_naming_it_and_table_access() {
    let r = report();
    // stock (built from next/) has DATABASE_URL=postgres://shop@db/... and next/lib/stock.ts writes a table.
    assert_eq!(status(&r, "stock-db"), (Status::Confirmed, Some(Proof::Fact)), "{:?}", r.edges["stock-db"].reasons);
    // The same through next/package.json: the service built from next/.
    assert_eq!(status(&r, "next-db"), (Status::Confirmed, Some(Proof::Fact)), "{:?}", r.edges["next-db"].reasons);
    // api has SPRING_DATASOURCE_URL naming db, and backend's OrderRepository (Spring Data) reads and writes `orders`.
    assert_eq!(status(&r, "api-db"), (Status::Confirmed, Some(Proof::Fact)), "{:?}", r.edges["api-db"].reasons);
    // web is built by compose too, but nothing in its environment names db.
    assert_eq!(r.edges["web-db"].status, Status::Unconfirmed);
    assert!(r.edges["web-db"].reasons[0].contains("names service db"), "{:?}", r.edges["web-db"].reasons);
    // Nothing names the cache, and a database makes no requests.
    assert_eq!(r.edges["stock-cache"].status, Status::Unconfirmed);
    assert_eq!(r.edges["db-api"].status, Status::Unconfirmed);
}

#[test]
fn an_arrow_from_a_container_to_a_box_that_is_not_one_says_so() {
    let r = report();
    // nuxt.config.ts is no manifest: the box is not a container.
    assert_eq!(r.edges["web-config"].status, Status::Unconfirmed);
    assert!(
        r.edges["web-config"].reasons[0].starts_with("k-web is a container but k-config isn't"),
        "{:?}",
        r.edges["web-config"].reasons
    );
}

#[test]
fn an_arrow_to_an_outside_system_is_a_fact_at_a_request_to_its_host_or_the_import_of_its_sdk() {
    let r = report();
    // backend/…/PaymentClient.java: restClient.post().uri("https://api.stripe.com/v1/charges").
    assert_eq!(status(&r, "api-stripe"), (Status::Confirmed, Some(Proof::Fact)), "{:?}", r.edges["api-stripe"].reasons);
    // next/lib/mail.ts: import { Resend } from 'resend'.
    assert_eq!(
        status(&r, "next-resend"),
        (Status::Confirmed, Some(Proof::Fact)),
        "{:?}",
        r.edges["next-resend"].reasons
    );
    // Node's own `fs` is no outside system.
    assert_eq!(r.edges["next-disk"].status, Status::Unconfirmed);
    assert!(r.edges["next-disk"].reasons[0].contains("Node's own modules"), "{:?}", r.edges["next-disk"].reasons);
    // `stock` is one of the repo's own compose services, not an outside host.
    assert_eq!(r.edges["api-stock-host"].status, Status::Unconfirmed);
    assert!(
        r.edges["api-stock-host"].reasons[0].contains("outside the repo"),
        "{:?}",
        r.edges["api-stock-host"].reasons
    );
    // The Stripe call is in the backend's code, not the web app's.
    assert_eq!(r.edges["web-stripe"].status, Status::Unconfirmed);
    assert!(
        r.edges["web-stripe"].reasons[0].contains("isn't in the code of web"),
        "{:?}",
        r.edges["web-stripe"].reasons
    );
}

// Several roots (D20, Q12): the shop with its backend in a repo of its own.

fn copy(from: &std::path::Path, to: &std::path::Path) {
    for f in files(from) {
        let target = to.join(&f);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::copy(from.join(&f), target).unwrap();
    }
}

/// The shop without `backend/`, and `backend/` as a repo of its own, with the map's containers that matter here.
fn split_report() -> nonio_core::CheckReport {
    let shop = fixtures().join("shop");
    let (web, api) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    copy(&shop, web.path());
    std::fs::remove_dir_all(web.path().join("backend")).unwrap();
    copy(&shop.join("backend"), api.path());
    let mut m = json("shop.containers.map.json");
    m["roots"] = serde_json::json!([{ "id": "web" }, { "id": "api" }]);
    let keep = ["k-web", "k-api", "k-next", "k-nuxt"];
    m["nodes"].as_array_mut().unwrap().retain(|n| keep.contains(&n["id"].as_str().unwrap()));
    let edges = ["web-api", "next-api", "api-web", "web-nuxt"];
    m["edges"].as_array_mut().unwrap().retain(|e| edges.contains(&e["id"].as_str().unwrap()));
    m["tour"] = serde_json::json!([]);
    for n in m["nodes"].as_array_mut().unwrap().iter_mut().filter(|n| n["id"] == "k-api") {
        n["evidence"][0]["file"] = serde_json::json!("api:build.gradle.kts");
    }
    for e in m["edges"].as_array_mut().unwrap().iter_mut().filter(|e| e["id"] == "api-web") {
        e["evidence"][0]["file"] = serde_json::json!("api:build.gradle.kts");
    }
    let map = load(&m);
    let (ws, xs) = (
        nonio_scan::Scanner::new(web.path(), files(web.path())),
        nonio_scan::Scanner::new(api.path(), files(api.path())),
    );
    let others = [nonio_core::check::OtherRoot { id: "api", dir: api.path(), extractor: &xs }];
    nonio_core::check::check_roots(&map, web.path(), &ws, &others, &nonio_core::CheckOptions::default()).unwrap()
}

#[test]
fn a_request_from_one_repo_reaches_a_container_in_another() {
    let r = split_report();
    assert!(r.nodes.values().all(|n| n.status == Status::Confirmed), "{:?}", r.nodes);
    assert_eq!(status(&r, "web-api"), (Status::Confirmed, Some(Proof::Fact)), "{:?}", r.edges["web-api"].reasons);
    assert_eq!(status(&r, "next-api"), (Status::Confirmed, Some(Proof::Fact)), "{:?}", r.edges["next-api"].reasons);
    assert_eq!(
        r.edges["api-web"].reasons,
        vec!["no request from api:k-api matches a route of k-web"],
        "the backend makes no request to the web app"
    );
}

#[test]
fn a_path_that_matches_routes_in_two_repos_proves_nothing() {
    let r = split_report();
    // fetch(`/api/orders/${id}`) matches nuxt's orders/[id].get.ts here and OrderController.get in the backend's repo.
    assert_eq!(r.edges["web-nuxt"].status, Status::Unconfirmed);
    assert_eq!(
        r.edges["web-nuxt"].reasons,
        vec!["the requests from k-web that match a route of k-nuxt also match a route elsewhere, in this repo or another"]
    );
}

// Go and Rust (D38): `go.mod` and `Cargo.toml` make a folder a container, and a host that names a service of the
// compose file reaches the routes of the folder that service is built from.

#[test]
fn go_and_rust_services_are_containers_that_call_each_other_by_service_name() {
    let dir = tempfile::tempdir().unwrap();
    let sources = [
        (
            "docker-compose.yml",
            "services:\n  orders:\n    build: ./orders\n  items:\n    build: ./items\n  audit:\n    build: ./audit\n  cache:\n    image: redis:7\n",
        ),
        ("orders/go.mod", "module example.com/orders\n\ngo 1.22\n"),
        (
            "orders/main.go",
            "package main\n\nimport \"net/http\"\n\nfunc getOrder(w http.ResponseWriter, r *http.Request) {\n\thttp.Get(\"http://items:3000/items/1\")\n\thttp.Get(\"http://cache:6379/items/1\")\n\thttp.Get(\"http://ghost:3000/log\")\n}\n\nfunc main() {\n\tmux := http.NewServeMux()\n\tmux.HandleFunc(\"GET /orders/{id}\", getOrder)\n\thttp.ListenAndServe(\":8080\", mux)\n}\n",
        ),
        ("items/Cargo.toml", "[package]\nname = \"items\"\n"),
        (
            "items/src/main.rs",
            "use axum::routing::get;\nuse axum::Router;\n\nasync fn item() {\n    reqwest::get(\"http://orders:8080/orders/1\").await;\n}\n\n#[tokio::main]\nasync fn main() {\n    let app = Router::new().route(\"/items/{id}\", get(item));\n    let listener = tokio::net::TcpListener::bind(\"0.0.0.0:3000\").await.unwrap();\n    axum::serve(listener, app).await.unwrap();\n}\n",
        ),
        ("audit/go.mod", "module example.com/audit\n\ngo 1.22\n"),
        (
            "audit/main.go",
            "package main\n\nimport \"net/http\"\n\nfunc log(w http.ResponseWriter, r *http.Request) {}\n\nfunc main() {\n\thttp.HandleFunc(\"/log\", log)\n\thttp.HandleFunc(\"/items/{id}\", log)\n\thttp.ListenAndServe(\":3000\", nil)\n}\n",
        ),
    ];
    for (path, text) in sources {
        std::fs::create_dir_all(dir.path().join(path).parent().unwrap()).unwrap();
        std::fs::write(dir.path().join(path), text).unwrap();
    }
    let at = |file: &str, needle: &str| {
        let text = sources.iter().find(|(p, _)| *p == file).unwrap().1;
        let (i, line) = text.lines().enumerate().find(|(_, l)| l.contains(needle)).unwrap();
        serde_json::json!([{ "file": file, "line": i + 1, "text": line.trim() }])
    };
    let node = |id: &str, file: &str, needle: &str| serde_json::json!({ "id": id, "area": "all", "name": id, "kind": "step", "evidence": at(file, needle) });
    let edge = |id: &str, from: &str, to: &str, file: &str, needle: &str| {
        serde_json::json!({
            "id": id, "from": from, "to": to, "kind": "request", "label": "JSON/HTTP", "evidence": at(file, needle)
        })
    };
    let mut m = json("shop.containers.map.json");
    m["areas"] = serde_json::json!([{ "id": "all", "label": "All" }]);
    m["nodes"] = serde_json::json!([
        node("orders", "orders/go.mod", "module"),
        node("items", "items/Cargo.toml", "name ="),
        node("audit", "audit/go.mod", "module"),
    ]);
    m["edges"] = serde_json::json!([
        edge("orders-items", "orders", "items", "orders/go.mod", "module"),
        edge("items-orders", "items", "orders", "items/Cargo.toml", "name ="),
        // `ghost` names no service, and the request to `items` is not one to audit's route of the same path.
        edge("orders-audit", "orders", "audit", "orders/go.mod", "module"),
        edge("items-audit", "items", "audit", "items/Cargo.toml", "name ="),
    ]);
    let scanner = nonio_scan::Scanner::new(dir.path(), sources.iter().map(|(p, _)| p.to_string()));
    let r = nonio_core::check(&load(&m), dir.path(), &scanner, &nonio_core::CheckOptions::default()).unwrap();
    assert!(r.nodes.values().all(|n| n.status == Status::Confirmed), "{:?}", r.nodes);
    for id in ["orders-items", "items-orders"] {
        assert_eq!(r.edges[id].status, Status::Confirmed, "{id}: {:?}", r.edges[id].reasons);
        assert_eq!(r.edges[id].proof, Some(Proof::Fact), "{id}");
    }
    for id in ["orders-audit", "items-audit"] {
        assert_eq!(r.edges[id].status, Status::Unconfirmed, "{id}");
    }
}
