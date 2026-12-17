//! Phase 4 exit: arrows from a component to the controller (or handler) its request reaches, confirmed by the facts
//! of both sides: a fetch site in the component and a route whose handler is the controller method. The `shop`
//! fixture has a Vue SFC and a React component calling Spring controllers in Java and Kotlin, a Nuxt page calling a
//! Nitro handler and a Next client component calling an app route.

mod common;

use std::collections::HashMap;

use common::*;
use nonio_core::{Proof, Status};

fn shop() -> std::path::PathBuf {
    fixtures().join("shop")
}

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
    let root = shop();
    let scanner = nonio_scan::Scanner::new(&root, files(&root));
    nonio_core::check(&load(&json("shop.map.json")), &root, &scanner, &nonio_core::CheckOptions::default()).unwrap()
}

#[test]
fn component_to_controller_arrows_are_confirmed_by_facts() {
    let r = report();
    let got: HashMap<&str, (Status, Option<Proof>, Vec<String>)> =
        r.edges.iter().map(|(id, c)| (id.as_str(), (c.status, c.proof, c.reasons.clone()))).collect();
    for id in [
        "vue-java",
        "tsx-kotlin",
        "nuxt",
        "next",
        "through-client",
        "four-hops",
        "bff",
        "client-instance",
        "wrapper",
        "wrapped-instance",
        "wrapped-axios",
    ] {
        assert_eq!(got[id], (Status::Confirmed, Some(Proof::Fact), vec![]), "{id}");
    }
    assert!(r.nodes.values().all(|n| n.status == Status::Confirmed), "{:?}", r.nodes);
}

#[test]
fn a_request_to_another_handler_of_the_same_controller_fails() {
    let r = report();
    let e = &r.edges["wrong-route"];
    assert_eq!(e.status, Status::Unconfirmed);
    assert_eq!(
        e.reasons,
        vec!["no request from web/src/components/OrderList.vue#load matches a route handled by backend/src/main/java/com/shop/orders/OrderController.java#OrderController.get"]
    );
}

#[test]
fn a_request_arrow_follows_call_facts_until_a_boundary() {
    let r = report();
    let status = |id: &str| r.edges[id].status;
    // OrderDetail.vue#open → api/orders.ts#getOrder → fetch(`/api/orders/${id}`).
    assert_eq!(status("through-client"), Status::Confirmed);
    // chain.ts#h1 → h2 → h3 → h4 → h5 fetches: no fixed number of calls.
    assert_eq!(status("four-hops"), Status::Confirmed);
    // A route handler that fetches another API (a backend for the frontend), from its own box.
    assert_eq!(status("bff"), Status::Confirmed);
    // Far.vue#far → chain.ts#h1, but h1 is a box of the map: the arrow should go through it.
    assert_eq!(status("through-a-box"), Status::Unconfirmed);
    // warm.ts#warm → GET and Shell.tsx#Shell → PayButton: both callees are boxes of the map.
    assert_eq!(status("into-entry"), Status::Unconfirmed);
    assert_eq!(status("into-component"), Status::Unconfirmed);
}

/// The shop map without some boxes (and their arrows), checked.
fn without(ids: &[&str]) -> nonio_core::CheckReport {
    let mut m = json("shop.map.json");
    m["nodes"].as_array_mut().unwrap().retain(|n| !ids.contains(&n["id"].as_str().unwrap()));
    m["edges"]
        .as_array_mut()
        .unwrap()
        .retain(|e| !ids.contains(&e["from"].as_str().unwrap()) && !ids.contains(&e["to"].as_str().unwrap()));
    let root = shop();
    let scanner = nonio_scan::Scanner::new(&root, files(&root));
    nonio_core::check(&load(&m), &root, &scanner, &nonio_core::CheckOptions::default()).unwrap()
}

#[test]
fn another_component_or_entry_is_a_boundary_even_when_it_is_not_a_box() {
    let r = without(&["pay", "sapi"]);
    // warm.ts#warm → the Next route handler GET, which fetches: a route handler is another entry of the app.
    assert_eq!(r.edges["into-entry"].status, Status::Unconfirmed);
    // Shell.tsx#Shell → PayButton.tsx#PayButton, which posts: another component.
    assert_eq!(r.edges["into-component"].status, Status::Unconfirmed);
    assert_eq!(
        r.edges["into-component"].reasons,
        vec!["no request from web/src/components/Shell.tsx#Shell matches a route handled by backend/src/main/kotlin/com/shop/billing/InvoiceController.kt#InvoiceController.pay"]
    );
}

#[test]
fn without_the_box_in_between_the_chain_is_followed_to_its_end() {
    // Far.vue#far → h1 → h2 → h3 → h4 → h5: five calls.
    assert_eq!(without(&["h1"]).edges["through-a-box"].status, Status::Confirmed);
}

#[test]
fn http_clients_are_linked_by_binding_not_by_name() {
    let r = report();
    // `api` is imported from http.ts, where it is `axios.create({ baseURL: '/api' })`: GET /api/invoices.
    assert_eq!(r.edges["client-instance"].status, Status::Confirmed);
    // `external`'s base URL comes from the environment: the request proves nothing.
    assert_eq!(r.edges["unknown-prefix"].status, Status::Unconfirmed);
    // A local object named `axios` is not the library.
    assert_eq!(r.edges["not-axios"].status, Status::Unconfirmed);
}

#[test]
fn a_wrapper_counts_only_where_a_call_fact_reaches_it() {
    let r = report();
    // Recent.vue#recent calls the imported `request`, which fetches `/api${path}`: GET /api/orders.
    assert_eq!(r.edges["wrapper"].status, Status::Confirmed);
    // Lookalike.vue imports the same module but calls its own `request`: same name, not the wrapper.
    assert_eq!(r.edges["wrapper-namesake"].status, Status::Unconfirmed);
}

#[test]
fn wrappers_around_clients_carry_their_prefix() {
    let r = report();
    // billing.ts#apiGet(path) → api.get(path), api = axios.create({ baseURL: '/api' }): GET /api/invoices.
    assert_eq!(r.edges["wrapped-instance"].status, Status::Confirmed);
    // billing.ts#payInvoice(path) → axios.post(`/api/invoices${path}`): POST /api/invoices/7/pay.
    assert_eq!(r.edges["wrapped-axios"].status, Status::Confirmed);
    // billing.ts#mirrorGet(path) → external.get(path), whose base URL comes from the environment.
    assert_eq!(r.edges["wrapped-unknown"].status, Status::Unconfirmed);
}

#[test]
fn a_method_built_at_runtime_never_confirms_the_get_handler() {
    let r = report();
    // `request('/orders', jsonRequest('POST', order))`: the method is not literal text. GET and POST /api/orders have
    // different handlers, so the arrow to the GET handler (`list`) is not proven (D37).
    assert_eq!(r.edges["built-options"].status, Status::Unconfirmed);
}

#[test]
fn a_request_to_another_host_never_matches_a_local_route() {
    let r = report();
    // `fetch('https://orders.example.com/api/orders')` has the path of `GET /api/orders`, on another host.
    assert_eq!(r.edges["other-host"].status, Status::Unconfirmed);
}

#[test]
fn a_base_from_a_variable_counts_only_when_one_route_of_the_repo_matches() {
    let r = report();
    // `${API}/api/invoices`, API from the environment with a loopback default: only InvoiceController.list matches.
    assert_eq!(r.edges["base-unique"].status, Status::Confirmed);
    assert_eq!(r.edges["base-unique"].proof, Some(Proof::Fact));
    // `API + '/api/orders/' + id` matches OrderController.get and the Nuxt handler `orders/[id].get.ts`: unproven.
    assert_eq!(r.edges["base-ambiguous"].status, Status::Unconfirmed);
}

#[test]
fn a_gateway_route_links_a_request_to_the_application_it_names() {
    let r = report();
    // gw/application.yml: Path=/edge/billing/**, StripPrefix=2, lb://billing; backend's spring.application.name is
    // billing. `/edge/billing/api/invoices` goes on as `/api/invoices`: InvoiceController.list.
    assert_eq!(r.edges["gw-list"].status, Status::Confirmed);
    assert_eq!(r.edges["gw-list"].proof, Some(Proof::Fact));
    assert_eq!(r.edges["gw-pay"].status, Status::Confirmed);
    assert_eq!(r.edges["gw-wrong-handler"].status, Status::Unconfirmed);
    // lb://ghost names no application of the repo.
    assert_eq!(r.edges["gw-no-app"].status, Status::Unconfirmed);
}

#[test]
fn a_java_client_reaches_the_application_its_host_names() {
    let r = report();
    // gw/BillingClient.java: WebClient with `http://billing/...`; backend's spring.application.name is billing.
    assert_eq!(r.edges["wc-list"].status, Status::Confirmed, "{:?}", r.edges["wc-list"].reasons);
    assert_eq!(r.edges["wc-list"].proof, Some(Proof::Fact));
    // `http://billing:8080/api/invoices/{id}/pay`: the port doesn't change the application.
    assert_eq!(r.edges["wc-pay"].status, Status::Confirmed, "{:?}", r.edges["wc-pay"].reasons);
    assert_eq!(r.edges["wc-wrong-handler"].status, Status::Unconfirmed);
    // `ghost` names no application of the repo.
    assert_eq!(r.edges["wc-no-app"].status, Status::Unconfirmed);
    // The host is in a field a setter can change, so the URL isn't literal text.
    assert_eq!(r.edges["wc-settable"].status, Status::Unconfirmed);
}

// Several roots (D20): the shop's backend in a repo of its own, the gateway and its clients in this one.

#[test]
fn a_gateway_or_a_host_reaches_the_application_it_names_in_another_repo() {
    let shop = shop();
    let (web, api) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    for f in files(&shop) {
        let (dir, rel) = match f.strip_prefix("backend/") {
            Some(rest) => (api.path(), rest.to_string()),
            None => (web.path(), f.clone()),
        };
        std::fs::create_dir_all(dir.join(&rel).parent().unwrap()).unwrap();
        std::fs::copy(shop.join(&f), dir.join(&rel)).unwrap();
    }
    let mut m = json("shop.map.json");
    m["roots"] = serde_json::json!([{ "id": "web" }, { "id": "api" }]);
    let edges = ["gw-list", "gw-pay", "gw-wrong-handler", "gw-no-app", "wc-list", "wc-pay"];
    m["edges"].as_array_mut().unwrap().retain(|e| edges.contains(&e["id"].as_str().unwrap()));
    let keep = ["ipay", "ilist", "gw-inv", "gw-pay", "gw-ghost", "wc-inv", "wc-pay"];
    m["nodes"].as_array_mut().unwrap().retain(|n| keep.contains(&n["id"].as_str().unwrap()));
    m["tour"] = serde_json::json!([]);
    m["absences"] = serde_json::json!([]);
    for n in m["nodes"].as_array_mut().unwrap() {
        if let Some(s) = n["symbol"].as_str().and_then(|s| s.strip_prefix("backend/")) {
            n["symbol"] = serde_json::json!(format!("api:{s}"));
        }
        if let Some(f) = n["evidence"][0]["file"].as_str().and_then(|s| s.strip_prefix("backend/")) {
            n["evidence"][0]["file"] = serde_json::json!(format!("api:{f}"));
        }
    }
    let map = load(&m);
    let (ws, xs) = (
        nonio_scan::Scanner::new(web.path(), files(web.path())),
        nonio_scan::Scanner::new(api.path(), files(api.path())),
    );
    let others = [nonio_core::check::OtherRoot { id: "api", dir: api.path(), extractor: &xs }];
    let r =
        nonio_core::check::check_roots(&map, web.path(), &ws, &others, &nonio_core::CheckOptions::default()).unwrap();
    // lb://billing names the backend's application, now in "api".
    for id in ["gw-list", "gw-pay", "wc-list", "wc-pay"] {
        assert_eq!(
            (r.edges[id].status, r.edges[id].proof),
            (Status::Confirmed, Some(Proof::Fact)),
            "{id}: {:?}",
            r.edges[id].reasons
        );
    }
    assert_eq!(r.edges["gw-wrong-handler"].status, Status::Unconfirmed);
    assert_eq!(r.edges["gw-no-app"].status, Status::Unconfirmed);
}

// Go and Rust (D38): requests sent with `net/http` and `reqwest` reach the routes of Go and Rust routers.

#[test]
fn go_and_rust_clients_reach_go_and_rust_routes() {
    let dir = tempfile::tempdir().unwrap();
    let sources = [
        ("go.mod", "module example.com/shop\n\ngo 1.22\n"),
        (
            "svc/main.go",
            "package main\n\nimport \"net/http\"\n\nfunc getOrder(w http.ResponseWriter, r *http.Request) {}\n\nfunc main() {\n\tmux := http.NewServeMux()\n\tmux.HandleFunc(\"GET /orders/{id}\", getOrder)\n\thttp.ListenAndServe(\":8080\", mux)\n}\n",
        ),
        (
            "svc/client.go",
            "package main\n\nimport \"net/http\"\n\nfunc fetchOrder(id string) {\n\thttp.Get(\"http://localhost:8080/orders/\" + id)\n}\n\nfunc fetchItem() {\n\thttp.Get(\"http://localhost:3000/items/1\")\n}\n\nfunc fetch(path string) {}\n\nfunc byName() {\n\tfetch(\"/orders/1\")\n}\n",
        ),
        ("Cargo.toml", "[package]\nname = \"items\"\n"),
        (
            "src/main.rs",
            "mod client;\n\nuse axum::routing::get;\nuse axum::Router;\n\nasync fn item() {}\n\n#[tokio::main]\nasync fn main() {\n    let app = Router::new().route(\"/items/{id}\", get(item));\n    let listener = tokio::net::TcpListener::bind(\"0.0.0.0:3000\").await.unwrap();\n    axum::serve(listener, app).await.unwrap();\n}\n",
        ),
        (
            "src/client.rs",
            "pub async fn fetch_order(id: u32) {\n    reqwest::get(format!(\"http://127.0.0.1:8080/orders/{id}\")).await;\n}\n",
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
    let node = |id: &str, symbol: &str, needle: &str| {
        let file = symbol.split('#').next().unwrap();
        serde_json::json!({ "id": id, "area": "all", "name": id, "symbol": symbol, "evidence": at(file, needle) })
    };
    let edge = |id: &str, from: &str, to: &str, file: &str, needle: &str| {
        serde_json::json!({
            "id": id, "from": from, "to": to, "kind": "request", "label": "calls", "evidence": at(file, needle)
        })
    };
    let mut m = json("shop.map.json");
    m["areas"] = serde_json::json!([{ "id": "all", "label": "All" }]);
    m["nodes"] = serde_json::json!([
        node("go-order", "svc/main.go#getOrder", "func getOrder"),
        node("go-fetch-order", "svc/client.go#fetchOrder", "func fetchOrder"),
        node("go-fetch-item", "svc/client.go#fetchItem", "func fetchItem"),
        node("go-by-name", "svc/client.go#byName", "func byName"),
        node("rust-item", "src/main.rs#item", "async fn item"),
        node("rust-fetch-order", "src/client.rs#fetch_order", "pub async fn fetch_order"),
    ]);
    m["edges"] = serde_json::json!([
        edge("go-go", "go-fetch-order", "go-order", "svc/client.go", "orders/"),
        edge("go-rust", "go-fetch-item", "rust-item", "svc/client.go", "items/1"),
        edge("rust-go", "rust-fetch-order", "go-order", "src/client.rs", "reqwest::get"),
        edge("wrong", "go-fetch-order", "rust-item", "svc/client.go", "orders/"),
        // A Go function named `fetch` is not the browser's.
        edge("by-name", "go-by-name", "go-order", "svc/client.go", "fetch(\"/orders/1\")"),
    ]);
    let scanner = nonio_scan::Scanner::new(dir.path(), sources.iter().map(|(p, _)| p.to_string()));
    let r = nonio_core::check(&load(&m), dir.path(), &scanner, &nonio_core::CheckOptions::default()).unwrap();
    for id in ["go-go", "go-rust", "rust-go"] {
        assert_eq!(r.edges[id].status, Status::Confirmed, "{id}: {:?}", r.edges[id].reasons);
        assert_eq!(r.edges[id].proof, Some(Proof::Fact), "{id}");
    }
    assert_eq!(r.edges["wrong"].status, Status::Unconfirmed, "{:?}", r.edges["wrong"]);
    assert_eq!(r.edges["by-name"].status, Status::Unconfirmed, "{:?}", r.edges["by-name"]);
}
