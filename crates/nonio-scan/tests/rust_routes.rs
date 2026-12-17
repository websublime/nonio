//! Routes of Rust HTTP services: read from the app that is served, down through what it is built from.

use std::collections::BTreeSet;
use std::rc::Rc;

use nonio_scan::graph_facts;

const CRATE: (&str, &str) = ("Cargo.toml", "[package]\nname = \"shop\"\n");

/// Every route of the repo: `(file, "METHOD path", handler)`.
fn routes(files: &[(&str, &str)]) -> BTreeSet<(String, String, String)> {
    let texts: Vec<(String, Rc<str>)> = files.iter().map(|(p, t)| (p.to_string(), Rc::from(*t))).collect();
    graph_facts(&texts)
        .into_iter()
        .flat_map(|(file, facts)| {
            facts.routes.into_iter().map(move |r| {
                assert_eq!(r.file, file);
                (file.clone(), format!("{} {}", r.method, r.path), r.handler.unwrap_or_default())
            })
        })
        .collect()
}

fn set(expected: &[(&str, &str, &str)]) -> BTreeSet<(String, String, String)> {
    expected.iter().map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string())).collect()
}

#[test]
fn axum_routers_from_the_one_that_is_served() {
    let main = r#"
mod orders;
mod users;

use axum::routing::{any, get, on, post, MethodFilter};
use axum::Router;

async fn health() {}
async fn fallback() {}
async fn hook() {}

fn api() -> Router {
    let users = users::router();
    Router::new()
        .route("/orders", get(orders::list).post(orders::create))
        .route("/orders/:id", get(orders::show).delete(orders::remove))
        .route("/files/{*path}", get(orders::show))
        .nest("/users", users)
        .route(DYNAMIC, get(health))
}

// Built, never served: its paths have no place.
fn unused() -> Router {
    Router::new().route("/unused", get(health))
}

const DYNAMIC: &str = "/dynamic";

#[tokio::main]
async fn main() {
    let state = ();
    let app = Router::new()
        .route("/health", get(health))
        .route("/hook", on(MethodFilter::POST, hook))
        .route("/any", any(hook))
        .route("/inline", post(|| async {}))
        .nest("/api/v1", api())
        .nest(&prefix(), unused())
        .merge(orders::extra())
        .fallback(fallback)
        .layer(tower::limit::ConcurrencyLimitLayer::new(8))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

fn prefix() -> String { "/x".into() }

#[cfg(test)]
mod tests {
    use super::*;

    // A router of the tests' own.
    async fn serves() {
        let app = Router::new().route("/only-in-tests", get(health));
        let listener = tokio::net::TcpListener::bind("0.0.0.0:0").await.unwrap();
        axum::serve(listener, app).await.unwrap();
    }
}
"#;
    let orders = r#"
use axum::routing::get;
use axum::Router;

pub async fn list() {}
pub async fn create() {}
pub async fn show() {}
pub async fn remove() {}

pub fn extra() -> Router {
    Router::new().route("/extra", get(list))
}
"#;
    let users = r#"
use axum::{routing::get, Router};

async fn me() {}

// A function of the repo named like axum's.
fn post(_: fn()) -> axum::routing::MethodRouter { todo!() }
fn noop() {}

pub fn router() -> Router {
    let mut r = Router::new().route("/me", get(me)).route("/shadow", post(noop));
    r
}

pub fn rebuilt() -> Router {
    let mut r = Router::new().route("/a", get(me));
    r = Router::new().nest("/moved", r);
    r
}
"#;
    let got = routes(&[CRATE, ("src/main.rs", main), ("src/orders.rs", orders), ("src/users.rs", users)]);
    assert_eq!(
        got,
        set(&[
            ("src/main.rs", "GET /health", "src/main.rs#health"),
            ("src/main.rs", "POST /hook", "src/main.rs#hook"),
            ("src/main.rs", "ANY /any", "src/main.rs#hook"),
            ("src/main.rs", "POST /inline", ""),
            ("src/orders.rs", "GET /api/v1/orders", "src/orders.rs#list"),
            ("src/orders.rs", "POST /api/v1/orders", "src/orders.rs#create"),
            ("src/orders.rs", "GET /api/v1/orders/{}", "src/orders.rs#show"),
            ("src/orders.rs", "DELETE /api/v1/orders/{}", "src/orders.rs#remove"),
            ("src/orders.rs", "GET /api/v1/files/{}", "src/orders.rs#show"),
            ("src/users.rs", "GET /api/v1/users/me", "src/users.rs#me"),
            ("src/orders.rs", "GET /extra", "src/orders.rs#list"),
        ])
    );
}

#[test]
fn axum_served_the_older_way_and_a_reassigned_router() {
    let main = r#"
use axum::{routing::get, Router};

async fn a() {}
async fn b() {}

struct App;
impl App {
    fn routes(&self) -> Router { Router::new().route("/from-method", get(a)) }
}

async fn run(app: App) {
    let mut router = Router::new().route("/first", get(a));
    router = Router::new().nest("/moved", router);
    let router = router.route("/after", get(b)).merge(app.routes());
    axum::Server::bind(&"0.0.0.0:3000".parse().unwrap()).serve(router.into_make_service()).await.unwrap();
}

fn main() {}
"#;
    let got = routes(&[CRATE, ("src/main.rs", main)]);
    // `/first` is under `/moved` by the time it is served, which the `let` alone doesn't say.
    assert_eq!(
        got,
        set(&[("src/main.rs", "GET /after", "src/main.rs#b"), ("src/main.rs", "GET /from-method", "src/main.rs#a"),])
    );
}

#[test]
fn actix_apps_scopes_resources_and_configs() {
    let main = r#"
mod api;

use actix_web::{delete, get, post, route, web, App, HttpResponse, HttpServer};

#[get("/")]
async fn index() -> HttpResponse { HttpResponse::Ok().finish() }

#[post("/echo")]
async fn echo() -> HttpResponse { HttpResponse::Ok().finish() }

#[route("/multi", method = "GET", method = "PUT")]
async fn multi() -> HttpResponse { HttpResponse::Ok().finish() }

#[delete("/items/{id}")]
async fn remove() -> HttpResponse { HttpResponse::Ok().finish() }

// Has an attribute, registered nowhere.
#[get("/orphan")]
async fn orphan() -> HttpResponse { HttpResponse::Ok().finish() }

async fn manual() -> HttpResponse { HttpResponse::Ok().finish() }

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    HttpServer::new(|| {
        App::new()
            .app_data(web::Data::new(()))
            .service(
                // A comment between the parentheses is not an argument.
                index,
            )
            .service((echo, multi))
            .route("/hey", web::get().to(manual))
            .route("/all", web::route().to(manual))
            .service(
                web::scope("/api")
                    .wrap(actix_web::middleware::Logger::default())
                    .service(remove)
                    .service(web::resource("/things/{id:\\d+}").route(web::put().to(manual)))
                    .service(web::resource("/plain").route(web::get().to(manual)).route(web::post().to(api::create)))
                    .service(web::scope("/v2").configure(api::config))
                    .service(web::scope(&dynamic()).service(orphan)),
            )
            .configure(api::config)
            .default_service(web::to(manual))
    })
    .bind(("127.0.0.1", 8080))?
    .run()
    .await
}

fn dynamic() -> String { "/d".into() }

#[cfg(test)]
mod tests {
    use super::*;

    #[actix_web::test]
    async fn serves() {
        let _ = actix_web::test::init_service(App::new().service(web::scope("/test-only").service(index))).await;
    }
}
"#;
    let api = r#"
use actix_web::{get, web, HttpResponse};

#[get("/status")]
async fn status() -> HttpResponse { HttpResponse::Ok().finish() }

pub async fn create() -> HttpResponse { HttpResponse::Ok().finish() }

pub fn config(cfg: &mut web::ServiceConfig) {
    cfg.service(status);
    cfg.service(web::resource("/made").route(web::post().to(create))).route("/chained", web::get().to(create));
}
"#;
    let got = routes(&[CRATE, ("src/main.rs", main), ("src/api.rs", api)]);
    assert_eq!(
        got,
        set(&[
            ("src/main.rs", "GET /", "src/main.rs#index"),
            ("src/main.rs", "POST /echo", "src/main.rs#echo"),
            ("src/main.rs", "GET /multi", "src/main.rs#multi"),
            ("src/main.rs", "PUT /multi", "src/main.rs#multi"),
            ("src/main.rs", "GET /hey", "src/main.rs#manual"),
            ("src/main.rs", "ANY /all", "src/main.rs#manual"),
            ("src/main.rs", "DELETE /api/items/{}", "src/main.rs#remove"),
            ("src/main.rs", "GET /api/plain", "src/main.rs#manual"),
            ("src/api.rs", "POST /api/plain", "src/api.rs#create"),
            ("src/api.rs", "GET /api/v2/status", "src/api.rs#status"),
            ("src/api.rs", "POST /api/v2/made", "src/api.rs#create"),
            ("src/api.rs", "GET /api/v2/chained", "src/api.rs#create"),
            ("src/api.rs", "GET /status", "src/api.rs#status"),
            ("src/api.rs", "POST /made", "src/api.rs#create"),
            ("src/api.rs", "GET /chained", "src/api.rs#create"),
        ])
    );
}

#[test]
fn a_long_chain_keeps_every_route() {
    // Sixty routes in one chain, in each framework: none is lost to the length.
    let axum: String = (0..60).map(|i| format!("        .route(\"/a{i}\", get(h))\n")).collect();
    let actix: String = (0..60).map(|i| format!("            .route(\"/b{i}\", web::get().to(h))\n")).collect();
    let main = format!(
        "use axum::{{routing::get, Router}};\nuse actix_web::{{web, App}};\n\nasync fn h() {{}}\n\n\
         async fn serve_axum() {{\n    let app = Router::new()\n{axum}        .with_state(());\n    \
         axum::serve(listener(), app).await.unwrap();\n}}\n\n\
         fn serve_actix() {{\n    let _ = App::new()\n        .service(\n            web::scope(\"/s\")\n{actix}        )\n        .wrap(());\n}}\n\n\
         fn listener() {{}}\nfn main() {{}}\n"
    );
    let got = routes(&[CRATE, ("src/main.rs", &main)]);
    assert_eq!(got.len(), 120, "{got:?}");
    assert!(got.contains(&("src/main.rs".to_string(), "GET /a0".to_string(), "src/main.rs#h".to_string())));
    assert!(got.contains(&("src/main.rs".to_string(), "GET /s/b0".to_string(), "src/main.rs#h".to_string())));
    assert!(got.contains(&("src/main.rs".to_string(), "GET /s/b59".to_string(), "src/main.rs#h".to_string())));
}
