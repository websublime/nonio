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
