# The scanner

The scanner (`nonio-scan`) reads source files into code facts: symbols, calls, imports, routes, requests, table reads
and writes, and configuration. The checker trusts only these facts and the text of the files ([The checker](checker.md));
the facts contract lives in `nonio-facts` (`FileFacts`, the `Extractor` trait, D12). Every reader here fails closed:
when something isn't literal text, or could be read two ways, it gives no fact rather than a fact that may be wrong.

## Languages

| Files | Backend | Facts |
|---|---|---|
| `.ts`, `.tsx`, `.js`, `.jsx`, `.mjs`, `.cjs`, `.mts` | oxc 0.153 (`OxcExtractor`, D13) | Symbols, calls, imports, routes, entries, requests, table reads and writes |
| `.vue` | oxc, with the template lowered to JSX (D28) | As TS/JS; template calls belong to `<path>#<template>` |
| `.sql` | oxc backend, by text | The tables a schema file defines |
| `.java`, `.kt`, `.kts`, `.py` | `code2graph` precise tier behind an adapter (`GraphExtractor`, D14, D15) | Symbols, calls, imports; Spring routes, HTTP client requests and Spring Data tables in Java (routes in Kotlin too) |
| `compose.yaml`, `compose.yml`, `docker-compose.yaml`, `docker-compose.yml` | YAML | Services |
| `application.{yml,yaml,properties}`, `bootstrap.*` | YAML and properties | Spring Boot settings |
| `.md`, `.markdown`, `.mdx` | `pulldown-cmark` (D35) | Headings as symbols (sections), links to files of the repo as imports; in `.mdx`, its `import` lines too |
| `.html`, `.htm` | nonio's own tag reader (D35) | Static pages only: headings as symbols (sections), relative URLs to files of the repo as imports |
| `.go` | `code2graph` for symbols and scopes; imports and calls resolved by nonio from the syntax tree and `go.mod` (D38) | Symbols, calls, imports, `func main` of a `package main` as an entry |
| `.rs` | nonio's own reader on `tree-sitter-rust`, with the repo's `Cargo.toml` files (D38) | Symbols, calls, imports (`mod` and `use`), `fn main` of a binary as an entry |

Symbol ids are `<path>#<name>`: `src/orders.ts#createOrder`, `OrderList.vue#refresh`,
`OrderService.java#OrderService.create`, `main.py#get_user`, `docs/guide.md#getting-started`. Imports are repo files,
or `vendor:<package>` for a dependency.

Which files are read: in a git repo, what git tracks or would track (so installed packages and build output named in
`.gitignore` are never read); elsewhere the folder is walked. Always left out: `.nonio/`, `dist/`, `build/`,
`coverage/`, `.next/`, virtual environments and `__pycache__`, files over 2 MB, and secret files. The TS/JS walk also
skips minified files and files over 500,000 UTF-16 units.

## Calls

- **TS, JS and Vue:** resolved by scope and import with oxc's semantic analysis, following re-exports to where the
  symbol is defined. A parameter or local variable never links to an import or top-level symbol that shares its name
  (D16). Workspace packages resolve without being installed, through a virtual view under `.nonio/ws-modules`;
  nothing is written there.
- **Java, Kotlin and Python:** `code2graph` resolves calls across files; the adapter drops the three kinds of edge
  its precise tier still links by name, and resolves typed receivers again from the declared types (fields, Kotlin
  constructor properties, typed locals and parameters, `new X(…)`). Measured: 0 wrong in 216 hand-checked calls over
  five public repos ([Q10](spikes/q10-code2graph.md)). Known gaps: chained calls (`a().b()`), receivers inside
  `apply {}`/`with {}`, inherited fields, `self.x` in Python, Java overloads after the first.
- **Go:** every call is resolved by nonio the way the compiler would, from what the code writes. `f()` is the
  function of the same package (same folder and `package` clause); `pkg.F()` follows the import path to a folder of
  the repo through the `module` line of its `go.mod` files; `x.M()` is the method of the type written for `x` (a
  parameter or receiver, a `var` with a type, a local bound to `&T{}`, `new(T)`, a conversion, an assertion or a
  call whose result type is written), also through struct fields (`s.repo.Save()`) and embedded types. Measured
  against the Go type checker on seven public repos: 14,154 calls, none to a wrong function, 88% to 100% of the
  static calls between functions of the repo found. Left out on purpose: a name with one definition per operating system or build tag,
  methods of interfaces, package-level variables as receivers, range variables, generic type parameters. Local
  names are read from the syntax tree in every way Go declares one, so a local never links to a package name.
- **Rust:** nonio builds the module tree of every crate from its `Cargo.toml` and `mod` lines, then resolves each
  call from what the code writes. A path (`f()`, `orders::create()`, `crate::a::b()`, `Type::new()`) follows `use`
  lines, `pub use` re-exports, glob imports of modules of the repo and the names of the repo's other crates;
  `x.m()` is the method of the type written for `x` (`self`, a parameter or `let` with a type, a struct literal, a
  struct field, a call whose return type is written, also through `&`, `Box`, `Rc`, `Arc`, `?`, `.await` and
  `unwrap()`), taken from the type's own `impl` blocks, or from the one trait implemented for it that has the
  method. Measured against rust-analyzer on nonio itself and four public repos (ripgrep, just, bat, axum): 23,090
  calls, none to a wrong function, 72% to 93% of the calls to functions of the repo found. Left out on purpose:
  calls inside macros (`println!`, `vec!`, `assert!` arguments), methods of trait objects and of generic
  parameters, methods of a trait with type arguments (`From<T>`: the argument chooses the `impl`), trait methods
  of a type a macro writes an `impl` for, inferred types (`let x = iter.next()`), a method that an inherent `impl` and a trait both
  give, a file that is a module of two crates and resolves differently in each, `#[path]` modules. Local names
  (patterns in `let`, `match`, `if let`, `for`, closures, parameters, generics) hide paths as they do in Rust.
- **Vue templates:** with `<script setup>`, the template's names resolve against the script; a handler given by
  reference (`@click="refresh"`) counts as a call. Options API templates give no calls rather than calls linked by
  name. Details in [`crates/nonio-scan/README.md`](../crates/nonio-scan/README.md).

## Routes

Routes come from three kinds of declaration, each framework written as configuration (D17):

| Framework | How | Example |
|---|---|---|
| Next.js | Files | `app/orders/route.ts` (one route per exported method), `app/**/page.tsx`, `pages/**` |
| Nuxt / Nitro | Files, under the folder of `nuxt.config` | `server/api/orders/index.get.ts` → `GET /api/orders`; `server/routes/**`; `pages/` or `app/pages/` |
| Express, Hono (and `@hono/zod-openapi`), Fastify, Koa router (`@koa/router`, `koa-router`) | Calls with a literal path on an instance | `app.get('/x', h)`, `new Hono().basePath('/api')`, `new Router({ prefix: '/x' })`, Fastify's `app.route({ method, url, handler })` |
| Rust: axum, actix-web | The expression that builds the app that is served | `Router::new().route("/orders/{id}", get(show).delete(remove)).nest("/api", api())`; `App::new().service(web::scope("/api").service(list))` with `#[get("/orders")]` on `list`, `.route("/x", web::get().to(h))`, `.configure(config)` |
| Spring MVC (Java, Kotlin) | Annotations | `@RestController` or `@Controller` with `@RequestMapping` on the class and `@GetMapping`, `@PostMapping`, `@PutMapping`, `@DeleteMapping`, `@PatchMapping` or `@RequestMapping` on the method |
| Go: `net/http`, gin, echo, chi, fiber, gorilla/mux | Calls with a literal path on a router whose prefix is written | `mux.HandleFunc("GET /orders/{id}", h)`, `r.Group("/api").GET("/x", h)`, chi's `r.Route("/orders", func(r chi.Router) { … })` and `r.Mount("/admin", admin())`, gorilla's `r.PathPrefix("/api").Subrouter()` and `.Methods("GET")` |

Spring routes use literal paths only (a string, an array of strings, or literals joined with `+`); a constant or a
template makes no route on that class or method. Mappings inherited from an interface or superclass are not
followed. Python routes are not read yet.

A Go route is a fact when the whole path is written: a literal path, on a router made by the framework's
constructor (`gin.Default()`, `chi.NewRouter()`, `http.NewServeMux()`…) or typed as its root (`*gin.Engine`,
`*echo.Echo`, `*http.ServeMux`), under groups with literal prefixes. nonio follows a router into the functions it is
passed to (`users.Register(v1.Group("/users"))`), out of the functions that return it, into `Mount` and into
struct fields, and gives a route for each place where the prefix is written. A group whose prefix is a variable, a
list of functions called in a loop and a method called through an interface give no route. The handler is the
function the registration names, also inside `http.HandlerFunc(…)` or one middleware (`auth(h)`); the route is a
fact of the handler's file, or of the registering file when the handler is a function literal. `_test.go` files
register nothing. Measured on 11 public repos: 348 routes, 129 checked by hand against the code, none with a wrong
path.

Rust routes are read from the top down: from the app that is served (`axum::serve(listener, app)`, what
`.into_make_service()` is called on, a chain that starts at `App::new()`), through each method of the chain, into
the `let`s and the functions of the repo the chain names. `nest`, `web::scope` and `web::resource` add their
literal prefix; `merge`, `.service(…)` and `.configure(f)` add what they are given; `layer`, `with_state`, `wrap`
and the like change nothing. A path that is not a string literal, a `let mut` that is assigned again and a router
no served app reaches give no route. Apps built in tests are not the service. Measured on six public repos: 518
routes; 155 compared with an independent reading of Lemmy's route table and 45 checked by hand, none with a wrong
path.

Path parameters (`[id]`, `:id`, `{id}`) all become `{}`.

## Requests

| Source | Read as a request when |
|---|---|
| `fetch`, `$fetch`, `ofetch`, `useFetch`, `useLazyFetch` | The first argument is a URL literal (string or template; holes become `{}`), or literals joined with `+` |
| A project wrapper | A function whose own `fetch` takes a URL that isn't literal (`fetch(path)`, ``fetch(`/api${path}`)``, `fetch(options.url, options)`) is a wrapper with that prefix; a call to it with a literal URL is a request, counted only when the call facts show the call |
| axios, ky, got, ofetch (D31) | The call resolves by import or scope to the library, or to an instance made by its factory (`axios.create({ baseURL })`, `ky.create({ prefixUrl })`); the instance's prefix must be literal text |
| A base variable (D37) | `` `${BASE}/path` `` or `BASE + "/path"`: the literal path is kept, behind the base's literal default when it has one (`process.env.X \|\| 'http://localhost:8080/api'`). The request is marked loose: it confirms only when one route of the whole repo matches |

The method comes from the options: a literal `method`, `GET` when there are no options or they don't name a method,
and unknown when the options aren't literal text (`fetch(url, opts)`, `{ ...opts }`). The host of an absolute URL is
kept, lower case, so a request to another host never matches a route of this repo by its path.

### HTTP clients

Spring's `WebClient`, `RestClient` and `RestTemplate` in Java are read as requests when the receiver is one of these
types by its written type (a field, local or parameter declared as `WebClient`, `WebClient.Builder`, `RestClient`,
`RestClient.Builder` or `RestTemplate`, imported from Spring or written in full), or a chain that starts at the class
(`WebClient.create()`). Never by the variable's name. The URL must be absolute with a literal host: a literal,
literals joined with `+`, or a local or field whose only value is a literal. `{name}` URI variables become `{}`. A
relative URL, or a host that isn't literal (a setter, a call, an environment value), gives no request. The host links
the request to the application whose `spring.application.name` it is ([The checker](checker.md#how-a-request-reaches-a-route)).

Go's `net/http` is read the same way. A request is a function of the package (`http.Get`, `http.Head`, `http.Post`,
`http.PostForm`, `http.NewRequest`, `http.NewRequestWithContext`) or `Get`, `Head`, `Post`, `PostForm` on an
`http.Client`: `http.DefaultClient`, an `http.Client{…}` literal, or a local, parameter, package variable or struct
field whose written type or value is one. `http` must be the import, not a local or a package of the repo with that
name. In a `_test.go` file `http.NewRequest` is not a request: a test hands what it builds to the handler itself.

In Rust, `reqwest` and `ureq` are read: `reqwest::get(url)`, `reqwest::blocking::get(url)`, `ureq::get(url)` and
the other verbs, and `get`, `post`, `put`, `patch`, `delete`, `head` and `request(Method::X, url)` on a client.
A client is `Client::new()`, `Client::default()`, a `Client::builder()…build()` chain, `ureq::agent()`, or a
parameter, `let`, struct field or function of the repo whose written type is `reqwest::Client`,
`reqwest::blocking::Client` or `ureq::Agent` (also behind `&`, `Arc`, `Rc`, `Box` or actix's `Data`). The path must
lead out of the repo: `use` lines are followed, and a module, a crate or a local of that name gives nothing. Calls
inside a macro are not read.

For Go and Rust the URL is a string literal, literals joined with `+`, a `fmt.Sprintf` or `format!` with a literal
format, or a name with one value (a constant, or a local nothing assigns to again). What is not literal in the path
becomes `{}`. The host name must be literal; a port that is not (`http://127.0.0.1:%d/health`) is left out, and a
URL that stops at the host has the path `/`. A base URL from a variable, a field or the environment gives no
request, and neither does a client behind a wrapper of the repo, a client taken from an extractor pattern
(`State(client): State<Client>`), or another library (resty, `awc`, `hyper`).

## Tables

| Source | Reads | Writes |
|---|---|---|
| SQL in strings (upper-case keywords), and the first argument of `db`, `pool`, `client`, `conn`, `sql` or `knex` `.query`, `.execute`, `.raw`, `.unsafe` | Tables after `FROM` and `JOIN` in a `SELECT` or `WITH` | `INSERT INTO`, `REPLACE INTO`, `UPDATE … SET`, `DELETE FROM`, `MERGE INTO` |
| A `db` helper with a literal table | `db.get("t")`, `db.where("t", …)`, `db.all("t")`, `db.count("t")` | `db.insert("t", …)`, `db.update("t", …)` |
| Prisma | `prisma.user.findMany(…)`, `findUnique`, `findFirst`, `count`, `aggregate`, `groupBy` | `create`, `update`, `upsert`, `delete` and their `Many` forms |
| Drizzle | `.from(users)`, `db.query.users.findMany(…)` | `.insert(users).values(…)`, `.update(users).set(…)`, `.delete(users).where(…)` |
| Knex | through `knex.raw(sql)` | `knex("t")` followed by `.insert`, `.update`, `.del`, `.upsert`, `.merge`, `.increment` |
| Kysely | `.selectFrom("t")` | `.insertInto`, `.updateTable`, `.deleteFrom`, `.mergeInto` |
| Spring Data (Java) | An interface extending a Spring Data repository (`JpaRepository<Owner, Integer>` and the rest) reads its entity's table | Also writes it when the base has `save` and `delete` (`CrudRepository` family) |

The text readers run on TS, JS and Vue files; in Java, Spring Data repositories are the source. Kotlin and Python
have no table facts yet. `.sql` schema files say which tables exist. For Spring Data, the entity is found the way Java finds it (import, same
package, then a `.*` import), must be a JPA `@Entity` of the repo (`jakarta.persistence` or `javax.persistence`), and
maps to `@Table(name = …)` when literal, else to its name in snake case.

## Docs

A Markdown file gives two kinds of fact (D35), so a doc can be a box of a map and its links can be arrows the code
proves:

- **Sections.** Each heading is a symbol named by its anchor as GitHub writes it: lower case, spaces to `-`,
  punctuation dropped, and `-1`, `-2` for a heading that repeats. `## Facts contract` in `docs/arch.md` is
  `docs/arch.md#facts-contract`. The section runs to the next heading of the same level or above, so on a map of a
  change it counts as changed when any text under it is; re-wrapping the lines changes nothing.
- **Links.** A link or an image whose target is a file of the repo is an import of that file, from a doc to a doc
  or to code: `[scanner](../src/scan.ts)`, `[guide](guide.md#install)`, `![flow](img/flow.png)`, reference links.
  The path is read from the file's folder, or from the repo root when it starts with `/`; the `#anchor` is not
  checked.
- **Links without the extension.** Doc sites (VitePress, Docusaurus) write a relative link to a page without its
  extension: `[options](./server-options#host)` for `server-options.md` next to the file. It is an import of that
  page when nothing else can be meant: no file has the name as written, exactly one of `<path>.md`,
  `<path>.markdown` and `<path>.mdx` exists, and there is no `<path>/index.md` or `<path>/README.md`.
- **Links from the site's root.** In a VitePress site (the nearest folder above the file with a
  `.vitepress/config.{js,ts,mjs,mts}`), a link that starts with `/` is read from that folder as VitePress routes it:
  `/guide/` is `guide/index.md`; `/guide/api`, `/guide/api.md` and `/guide/api.html` are `guide/api.md` (or
  `guide/api/index.md`; nothing when both exist); what is no page is a file of the site as written or in its
  `public` folder (`/logo.svg`). A config that names `srcDir`, `rewrites` or `extends` puts pages somewhere the
  files don't show, so links from the root prove nothing there.
- **Docusaurus sites.** In a Docusaurus site (the nearest folder above the file with a `docusaurus.config.*`):
  `@site/…` is that folder, in a link (`[intro](@site/docs/intro.mdx)`) and in an `.mdx` import
  (`import Chart from '@site/src/components/Chart'`); a link from the root to a Markdown file
  (`/guides/intro.mdx`) is read from the content root or the site's folder, and is an import when exactly one
  folder between the file and the site's folder has it; a link from the root to any other file (`/img/logo.png`)
  is in the site's `static` folder, unless the config names `staticDirectories`. A URL path (`/docs/intro`) is a
  route, which depends on the config and on each page's front matter: it proves nothing.
- Anywhere else (MkDocs and other doc sites are not read yet), `/path` is a file from the repo's root, as GitHub
  reads it, or nothing.

Nothing else is a fact: a link to a site, to a folder or to a file that isn't there; a path or a name written in the
text or in code (`` `src/scan.ts` ``, `check()`), which would be a link by name alone; raw HTML; anything inside a
code sample. Front matter is skipped.

An `.mdx` file is read the same way, with what MDX adds:

- its `import` and `export … from` lines, at the top level of the page, are imports of the repo files they resolve
  to by relative path (`import Chart from '../src/Chart'`), resolved as in code. A package, or an alias other
  than Docusaurus's `@site/…` (`@theme/…`), gives no import;
- what is inside an MDX comment (`{/* … */}`) is not read;
- headings and links inside a component (`<TabItem>`) count when Markdown reads them as such: with a blank line
  around them and no indentation of four spaces or more.

### HTML pages

A static HTML page (`.html`, `.htm`) gives the same two kinds of fact:

- **Sections.** Each heading, `<h1>` to `<h6>`, is a symbol. Its name is the heading's own `id` when it has one,
  since that is the anchor the page answers to (`<h2 id="install">` in `site/guide.html` is
  `site/guide.html#install`), and else the anchor made from its text as for a Markdown heading. A heading with no
  text and no `id`, or one that never closes, is not a section.
- **Links.** A relative URL that names a file of the repo is an import of that file: `href` of `<a>`, `<area>` and
  `<link>`, `src` of `<img>`, `<script>`, `<iframe>`, `<source>`, `<video>` and `<audio>`. So a page imports the
  pages it links to, its images, its stylesheets and its scripts. The `#anchor` and the `?query` are not checked.

Only a page whose text is what the browser gets is read. A file with template syntax anywhere in it (`{{`, `{%`,
`<%`, `<?php`, `<?=`) is a template a program fills in (Angular, Vue, Jinja, Django, ERB, EJS, PHP…): where its
links lead is decided when it is served, so it gives no sections and no imports. Nor is any of these a fact: a URL
from the site's root (`/guide/`), since which folder of the repo is the site's root isn't known; any URL of a page
with `<base href>`; a link to a folder (`api/` for `api/index.html`); what is inside a comment, a `<script>`, a
`<style>`, a `<textarea>` or the `<title>`.

## Entry points

From `package.json`: `bin`, `main`, and `scripts` that run a source file. Pages and route handlers are entry points
too. The checker uses them as boundaries when it follows calls from a box.

## Configuration

### Spring Boot

`application.yml`, `application.yaml`, `application.properties` and `bootstrap.*`, read with Spring's relaxed binding
(`context-path`, `contextPath` and `context_path` are one key). Only the default profile and only literal values
count; a `${…}` placeholder leaves the setting out. What is kept:

- `spring.application.name`: the name other services reach the application by (service discovery, a gateway's
  `lb://`, a host in a URL);
- the base path: `server.servlet.context-path`, or `spring.webflux.base-path`;
- `spring.datasource.url`, as written (compose may fill in its placeholders);
- Spring Cloud Gateway routes (`spring.cloud.gateway`, and the newer `…server.webflux` and `…server.webmvc` keys):
  `Path` and `Method` predicates, `StripPrefix`, and `uri: lb://<name>`. A route with any other predicate, or a
  filter that rewrites the path, confirms nothing.

### Docker Compose

`compose.yaml`, `compose.yml`, `docker-compose.yaml` and `docker-compose.yml`: each service's `build` folder, `image`,
`environment` and `depends_on`. A URL whose host is literally the name of another service, in a service's
environment or in the datasource URL of the application built from its folder (its `${NAME}` placeholders filled
from the service's environment; a Spring default after `:` is not taken, since compose decides what the application
sees), links the two services. A value passed through from the shell, or a placeholder compose doesn't set, links
nothing.

## The head start

Before the agent reads anything, nonio gives it what a quick scan of the facts already knows: ways in, routes,
which requests hit which routes, which tables are written, and for a map of a change, which files and functions
differ from the commit. A map that draws the docs (`docs: true`) also gets the sections of each Markdown file and
static HTML page, and the files it links to. The agent spends its reading on the question instead of on finding the edges.

## Seeing the facts

`cargo run -p nonio-scan --example dump_facts -- <root> <file>...` prints the facts of any set of files as JSON.
