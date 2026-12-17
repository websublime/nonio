//! Routes of Go HTTP routers: a route is a fact only when its whole path is written.

use std::collections::BTreeSet;
use std::rc::Rc;

use nonio_scan::graph_facts;

const MOD: (&str, &str) = ("go.mod", "module example.com/shop\n\ngo 1.22\n");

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
fn net_http_patterns() {
    let main = r#"package main

import (
	"net/http"

	"example.com/shop/orders"
)

type server struct{ mux *http.ServeMux }

func (s *server) health(w http.ResponseWriter, r *http.Request) {}
func (s *server) items() http.Handler                          { return nil }

func main() {
	s0 := &server{}
	mux := http.NewServeMux()
	mux.HandleFunc("GET /orders/{id}", orders.Get)
	mux.HandleFunc("POST /orders", orders.Create)
	mux.HandleFunc("/legacy", legacy)
	mux.HandleFunc("GET /{$}", home)
	mux.Handle("GET /wrapped", http.HandlerFunc(legacy))
	mux.Handle("GET /guarded", auth(http.HandlerFunc(legacy)))
	mux.Handle("GET /chained", chain(legacy, auth))
	// What the builder is given is a dependency, not the handler.
	mux.Handle("GET /built", auth(s0.items()))
	mux.Handle("/static/", http.StripPrefix("/static/", http.FileServer(http.Dir("."))))
	// A host, and a path that is not written.
	mux.HandleFunc("example.com/host", legacy)
	mux.HandleFunc(prefix+"/built", legacy)
	http.HandleFunc("/default", legacy)
	s := &server{mux: mux}
	s.mux.HandleFunc("GET /health", s.health)
	s.mux.Handle("GET /items", s.items())
	mux.HandleFunc("GET /inline", func(w http.ResponseWriter, r *http.Request) {})
	http.ListenAndServe(":8080", mux)
}

const prefix = "/v1"

func register(mux *http.ServeMux) { mux.HandleFunc("DELETE /orders/{id}", orders.Delete) }

func auth(h http.Handler) http.Handler                           { return h }
func chain(h http.HandlerFunc, m ...func(http.Handler) http.Handler) http.Handler { return h }
func legacy(w http.ResponseWriter, r *http.Request) {}
func home(w http.ResponseWriter, r *http.Request)   {}
"#;
    let orders = r#"package orders

import "net/http"

func Get(w http.ResponseWriter, r *http.Request)    {}
func Create(w http.ResponseWriter, r *http.Request) {}
func Delete(w http.ResponseWriter, r *http.Request) {}
"#;
    let got = routes(&[MOD, ("main.go", main), ("orders/orders.go", orders)]);
    assert_eq!(
        got,
        set(&[
            ("orders/orders.go", "GET /orders/{}", "orders/orders.go#Get"),
            ("orders/orders.go", "POST /orders", "orders/orders.go#Create"),
            ("orders/orders.go", "DELETE /orders/{}", "orders/orders.go#Delete"),
            ("main.go", "ANY /legacy", "main.go#legacy"),
            ("main.go", "GET /", "main.go#home"),
            ("main.go", "GET /wrapped", "main.go#legacy"),
            ("main.go", "GET /guarded", "main.go#legacy"),
            ("main.go", "GET /chained", ""),
            ("main.go", "GET /built", ""),
            ("main.go", "ANY /static", ""),
            ("main.go", "ANY /default", "main.go#legacy"),
            ("main.go", "GET /health", "main.go#server.health"),
            ("main.go", "GET /items", "main.go#server.items"),
            ("main.go", "GET /inline", ""),
        ])
    );
}

#[test]
fn a_stripped_prefix_leaves_only_what_the_function_shows() {
    let main = r#"package main

import "net/http"

func main() {
	api := http.NewServeMux()
	api.HandleFunc("GET /orders", list)
	root := http.NewServeMux()
	root.HandleFunc("GET /health", health)
	root.Handle("/api/", http.StripPrefix("/api", api))
	http.ListenAndServe(":8080", root)
}

// Where this mux is mounted is not written here.
func register(mux *http.ServeMux) { mux.HandleFunc("GET /items", list) }

func list(w http.ResponseWriter, r *http.Request)   {}
func health(w http.ResponseWriter, r *http.Request) {}
"#;
    let got = routes(&[MOD, ("main.go", main)]);
    assert_eq!(got, set(&[("main.go", "GET /health", "main.go#health"), ("main.go", "ANY /api", "")]));
}

#[test]
fn gin_and_echo_groups() {
    let main = r#"package main

import (
	"net/http"

	"github.com/gin-gonic/gin"
	"github.com/labstack/echo/v4"
)

type api struct{ router *gin.Engine }

func (a *api) pay(c *gin.Context) {}

func main() {
	r := gin.Default()
	r.GET("/ping", ping)
	v1 := r.Group("/v1")
	v1.POST("/orders/:id", auth, create)
	admin := v1.Group("admin", auth)
	admin.Any("/stats", stats)
	r.GET("/files/*filepath", ping)
	r.Handle(http.MethodDelete, "/orders/:id", create)
	r.Handle("PATCH", "/orders/:id", create)
	// Not written: the method, the path, the group.
	r.Handle(verb, "/x", ping)
	r.GET(path, ping)
	dyn := r.Group(path)
	dyn.GET("/y", ping)
	a := &api{router: r}
	a.router.PUT("/pay", a.pay)

	e := echo.New()
	e.GET("/users/:id", user)
	g := e.Group("/api")
	g.Add("POST", "/users", user)
}

func mount(r *gin.Engine, g *gin.RouterGroup, e *echo.Echo, eg *echo.Group) {
	r.GET("/engine", ping)
	g.GET("/group", ping)
	e.DELETE("/echo", user)
	eg.GET("/echo-group", user)
}

func reassigned() {
	r := gin.New()
	g := r.Group("/a")
	g = r.Group("/b")
	g.GET("/z", ping)
}

var verb, path = "GET", "/p"

func ping(c *gin.Context)       {}
func auth(c *gin.Context)       {}
func create(c *gin.Context)     {}
func stats(c *gin.Context)      {}
func user(c echo.Context) error { return nil }
"#;
    let got = routes(&[MOD, ("main.go", main)]);
    assert_eq!(
        got,
        set(&[
            ("main.go", "GET /ping", "main.go#ping"),
            ("main.go", "POST /v1/orders/{}", "main.go#create"),
            ("main.go", "ANY /v1/admin/stats", "main.go#stats"),
            ("main.go", "GET /files/{}", "main.go#ping"),
            ("main.go", "DELETE /orders/{}", "main.go#create"),
            ("main.go", "PATCH /orders/{}", "main.go#create"),
            ("main.go", "PUT /pay", "main.go#api.pay"),
            ("main.go", "GET /users/{}", "main.go#user"),
            ("main.go", "POST /api/users", "main.go#user"),
            ("main.go", "GET /engine", "main.go#ping"),
            ("main.go", "DELETE /echo", "main.go#user"),
        ])
    );
}

#[test]
fn chi_fiber_and_gorilla_routers_that_stay_in_the_function() {
    let main = r#"package main

import (
	"net/http"

	"github.com/go-chi/chi/v5"
	"github.com/gofiber/fiber/v2"
	"github.com/gorilla/mux"
)

func main() {
	r := chi.NewRouter()
	r.Get("/", home)
	r.Route("/orders", func(r chi.Router) {
		r.Post("/", home)
		r.Route("/{id:[0-9]+}", func(r chi.Router) {
			r.Get("/", home)
			r.With(mw).Delete("/", home)
		})
	})
	r.Group(func(r chi.Router) {
		r.Method("PUT", "/settings", http.HandlerFunc(home))
		r.MethodFunc(http.MethodPatch, "/settings", home)
	})
	r.Mount("/admin", admin())
	http.ListenAndServe(":3000", r)

	app := fiber.New()
	app.Get("/f", fib)
	api := app.Group("/api")
	api.Post("/f", mwf, fib)
	app.Listen(":3001")

	g := mux.NewRouter()
	g.HandleFunc("/g/{id}", home).Methods("GET", http.MethodPost)
	g.HandleFunc("/any", home)
	g.HandleFunc("/host", home).Host("example.com")
	s := g.PathPrefix("/sub").Subrouter()
	s.HandleFunc("/x", home).Name("x").Methods("PUT")
	srv := &http.Server{Handler: g}
	srv.ListenAndServe()
}

// Mounted under "/admin" by `main`.
func admin() chi.Router {
	r := chi.NewRouter()
	r.Get("/users", home)
	return r
}

func passed() {
	r := chi.NewRouter()
	r.Get("/passed", home)
	attach(r)
	g := mux.NewRouter()
	g.HandleFunc("/passed", home)
	attach(g)
}

func param(r chi.Router, g *mux.Router, app *fiber.App) {
	r.Get("/param", home)
	g.HandleFunc("/param", home)
	app.Get("/param", fib)
}

var sink http.Handler

// Kept in a variable: where it is served is not written.
func attach(h http.Handler) { sink = h }
func mw(next http.Handler) http.Handler            { return next }
func home(w http.ResponseWriter, r *http.Request) {}
func fib(c *fiber.Ctx) error                      { return nil }
func mwf(c *fiber.Ctx) error                      { return nil }
"#;
    let got = routes(&[MOD, ("main.go", main)]);
    assert_eq!(
        got,
        set(&[
            ("main.go", "GET /", "main.go#home"),
            ("main.go", "POST /orders", "main.go#home"),
            ("main.go", "GET /orders/{}", "main.go#home"),
            ("main.go", "DELETE /orders/{}", "main.go#home"),
            ("main.go", "PUT /settings", "main.go#home"),
            ("main.go", "PATCH /settings", "main.go#home"),
            ("main.go", "GET /admin/users", "main.go#home"),
            ("main.go", "GET /f", "main.go#fib"),
            ("main.go", "POST /api/f", "main.go#fib"),
            ("main.go", "GET /g/{}", "main.go#home"),
            ("main.go", "POST /g/{}", "main.go#home"),
            ("main.go", "ANY /any", "main.go#home"),
            ("main.go", "PUT /sub/x", "main.go#home"),
        ])
    );
}

#[test]
fn a_name_like_a_framework_is_not_one() {
    // `gin` and `http` here are packages of the repo and a local.
    let main = r#"package main

import (
	"example.com/shop/gin"
	web "net/http"
)

func main() {
	r := gin.Default()
	r.GET("/ping", nil)
	http := web.NewServeMux()
	http.HandleFunc("GET /real", h)
	web.HandleFunc("/also", h)
}

func h(w web.ResponseWriter, r *web.Request) {}
"#;
    let gin =
        "package gin\n\ntype R struct{}\n\nfunc Default() *R { return nil }\n\nfunc (r *R) GET(p string, h any) {}\n";
    let got = routes(&[MOD, ("main.go", main), ("gin/gin.go", gin)]);
    assert_eq!(got, set(&[("main.go", "GET /real", "main.go#h"), ("main.go", "ANY /also", "main.go#h")]));
}

#[test]
fn a_router_passed_to_a_function_keeps_its_prefix() {
    let main = r#"package main

import (
	"net/http"

	"github.com/gin-gonic/gin"
	"github.com/go-chi/chi/v5"

	"example.com/shop/users"
)

type server struct{}

func (s *server) routes(g *gin.RouterGroup) { g.GET("/health", ping) }

func main() {
	r := gin.Default()
	v1 := r.Group("/api")
	users.Register(v1.Group("/users"))
	// Twice: under two prefixes.
	users.Profiles(v1.Group("/profiles"))
	users.Profiles(r.Group("/public/profiles"))
	// One caller passes a group that is not written: the other still registers.
	users.Unknown(v1)
	users.Unknown(r.Group(os()))
	// Kept as a value: who calls it is not written.
	keep := users.Stored
	keep(v1)
	s := &server{}
	s.routes(v1)

	c := chi.NewRouter()
	c.Route("/orders", orders)
	c.Group(open)
	mounted(c)
	http.ListenAndServe(":8080", c)
}

func orders(r chi.Router) { r.Get("/{id}", show); deeper(r) }
func deeper(r chi.Router) { r.Delete("/{id}", show) }
func open(r chi.Router)   { r.Get("/open", show) }

// Mounted under "/m" of the router `main` passes.
func mounted(r chi.Router) {
	sub := chi.NewRouter()
	sub.Get("/sub", show)
	r.Mount("/m", sub)
}

func nobody(r chi.Router) { r.Get("/nobody", show) }

func os() string                                  { return "/x" }
func ping(c *gin.Context)                         {}
func show(w http.ResponseWriter, r *http.Request) {}
"#;
    let users = r#"package users

import "github.com/gin-gonic/gin"

func Register(router *gin.RouterGroup) {
	router.POST("", create)
	router.POST("/login", login)
}

func Profiles(router *gin.RouterGroup) { router.GET("/:name", profile) }
func Unknown(router *gin.RouterGroup)  { router.GET("/unknown", profile) }
func Stored(router *gin.RouterGroup)   { router.GET("/stored", profile) }

func create(c *gin.Context)  {}
func login(c *gin.Context)   {}
func profile(c *gin.Context) {}
"#;
    let got = routes(&[MOD, ("main.go", main), ("users/users.go", users)]);
    assert_eq!(
        got,
        set(&[
            ("users/users.go", "POST /api/users", "users/users.go#create"),
            ("users/users.go", "POST /api/users/login", "users/users.go#login"),
            ("users/users.go", "GET /api/profiles/{}", "users/users.go#profile"),
            ("users/users.go", "GET /public/profiles/{}", "users/users.go#profile"),
            ("users/users.go", "GET /api/unknown", "users/users.go#profile"),
            ("main.go", "GET /api/health", "main.go#ping"),
            ("main.go", "GET /orders/{}", "main.go#show"),
            ("main.go", "DELETE /orders/{}", "main.go#show"),
            ("main.go", "GET /open", "main.go#show"),
            ("main.go", "GET /m/sub", "main.go#show"),
        ])
    );
}
