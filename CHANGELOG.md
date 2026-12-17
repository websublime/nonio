## 0.1.13 (2026-12-17)

### Features

#### Maps of Go and Rust code

nonio now reads `.go` and `.rs` files: their functions, types and methods, the files they import, the calls between
them and where a program starts (`func main`, `fn main`). A map of a Go or Rust repo gets arrows the checker can
prove, as it does for TypeScript, Java, Kotlin and Python.

Calls are linked only where the code says which function is meant: through the package or module path, or through
the type written for the value. Measured against the Go type checker and rust-analyzer on public repos, no call
was linked to a wrong function.

#### Go and Rust services as containers

A box of a Containers or Context map can now cite `go.mod` or `Cargo.toml`: it stands for the code under that
folder, like a `package.json` or a `pom.xml` does.

A request whose host is the name of a service in a compose file (`http://orders:8080/…`, with `orders` built from
a folder of the repo) now reaches the routes of that folder, in any language.

Two fixes: routes of Rust services now count in arrows between containers, and a function named `fetch` in Go,
Rust, Java, Kotlin or Python is no longer read as the browser's `fetch`.

#### Requests sent from Go and Rust

nonio now reads the requests Go and Rust code sends: `net/http` in Go, `reqwest` and `ureq` in Rust. An arrow from
a Go or Rust function to the handler it calls, in the same repo or in another service, can be proven like the ones
from a frontend.

A request counts only when the client is the library's by what the code writes and the host of the URL is literal
text.

Reading a Rust file with `use ::krate::*;` no longer fails.

#### Routes of Go services

nonio now reads the routes a Go service registers with `net/http`, gin, echo, chi, fiber and gorilla/mux, so an
arrow from a frontend or another service to a Go handler can be proven like any other request.

A route counts only when its whole path is written in the code: nonio follows groups, mounted routers and routers
passed between functions, and leaves out any route whose prefix comes from a variable.

#### Routes of Rust services

nonio now reads the routes of axum and actix-web services, so an arrow from a frontend or another service to a
Rust handler can be proven like any other request.

Routes are read from the app that is served, down through `nest`, `merge`, scopes, resources and config functions.
A route counts only when its whole path is written in the code.

## 0.1.12 (2026-12-11)

### Fixes

#### A question that names the docs gets a docs map without the flag

In Claude Code, "What do the docs say about orders and payments, and which code do they point to?" was drawn without
`docs: true`: the docs came out as plain boxes and their links as `then` arrows, proven by text only. When the agent
leaves `docs` out and the question itself names the docs ("docs", "documentation", "README", "documented"), nonio
now gives it the docs rules and the docs head start anyway, so sections are boxes named by `symbol` and links are
`imports` the checker proves. `docs: false` in the call turns this off.

## 0.1.11 (2026-12-11)

### Fixes

#### A question about the docs now reaches nonio

Asked "What do the docs say about orders and payments, and which code do they point to?", Claude Code read the docs
itself and never called nonio: the skill and the `nonio_map` tool only spoke of how the code works. Both now say
that a question about the documentation is one for nonio, with `docs: true`.

## 0.1.10 (2026-12-11)

### Fixes

#### Static HTML pages as docs

An `.html` or `.htm` page is now read as a doc, like a Markdown file: each heading (`<h1>` to `<h6>`) is a section a
box can name, by the heading's `id` when it has one and else by the anchor made from its text, and a relative `href`
or `src` to a file of the repo (a page, an image, a stylesheet, a script) is an import the checker can prove. A map
drawn with `docs: true` lists these pages with the docs. Only static pages are read: a file with template syntax in it
(`{{`, `{%`, `<%`, `<?php`) gives nothing, and neither does a URL from the site's root (`/guide/`), a page with
`<base href>`, or a link to a folder.

## 0.1.9 (2026-12-10)

### Fixes

#### Doc links and imports from the folder of a Docusaurus site

In a Docusaurus site (a folder with `docusaurus.config.*`), `@site/…` is now read as that folder, in Markdown links
and in the imports of `.mdx` files. A link from the root to a Markdown file (`/guides/intro.mdx`) is an import when
one folder between the page and the site's folder has that file, and a link from the root to another file
(`/img/logo.png`) is the file in `static`, unless the config names `staticDirectories`. URL paths (`/docs/intro`)
still prove nothing: they are routes.

#### Doc links written without the extension

A relative link in a Markdown file to a page written without its extension, as VitePress and Docusaurus sites write
them (`[options](./server-options#host)` for `server-options.md`), is now an import of that page, when only one page
can be meant: no file has the name as written, one of `<path>.md` and `<path>.markdown` exists, and no
`<path>/index.md` or `<path>/README.md` does. Links from the site's root (`/guide/api`) still prove nothing.

#### MDX files as docs

`.mdx` files are now read as docs, like Markdown: headings are sections a box can name, links to files of the repo
are imports, and a relative link without its extension can lead to an `.mdx` page. On top of that, the page's own
`import` lines are imports of the repo files they resolve to, and what is inside an MDX comment (`{/* … */}`) is not
read. Before, an `.mdx` file was read as JavaScript: it had no sections, and an `import` in one of its code samples
counted as an import of the page.

#### Doc links from the root of a VitePress site

In a VitePress site (a folder with `.vitepress/config.*`), a Markdown link that starts with `/` is now read from the
site's root the way VitePress routes it: `/guide/` is `guide/index.md`, `/guide/api` and `/guide/api.html` are
`guide/api.md`, and `/logo.svg` is the file in `public`. Such a link is an import the checker can prove. A config that
names `srcDir`, `rewrites` or `extends` proves nothing, and other doc sites are not read yet.

## 0.1.8 (2026-12-09)

### Fixes

#### Markdown docs as facts

The scanner now reads Markdown files (`.md`, `.markdown`): each heading is a section a box can name as its `symbol`
(`docs/guide.md#install`, named as GitHub names the anchor), and each link to a file of the repo is an import. So an
`imports` arrow from a doc to another doc, or to the code it links to, is proven by fact, and stops being confirmed
when the file is gone. On a map of a change, a section counts as changed when the text under its heading is. A path
or a name written in the text is never a link. Code samples in a doc are no longer read as code.

#### Documentation for C4 context maps, zooming and maps across several repos

The docs now cover the C4 context level (`level: "context"`), arrows to outside systems, zooming between levels on the
page, exporting context maps, maps that read several repos (`.nonio/roots.json`, `nonio roots`) and how `nonio mcp`
stops. `nonio --help` and the `nonio_export` tool say that context maps export too.

#### Maps that draw the docs: `docs: true` on `nonio_map`

For a question about the documentation, the agent passes `docs: true`: the map rules gain a section on drawing
Markdown sections as boxes and their links as `imports` arrows, and the head start lists each doc's sections and the
files it links to. Without the flag the prompt is unchanged. When a box names a section a doc doesn't have, the
repair round sends back the sections it has. The host check has a docs step (6b).

#### Zoom buttons, an overview, a picture of the map and the keyboard

The page now has buttons to zoom in, zoom out and show the whole map, a button that saves the
whole map as a PNG, and a map with more than 12 boxes gets a small
overview in the corner to move around in. Tab moves between boxes and arrows, Enter or Space selects the one in focus,
and each says what it is to a screen reader. The viewer moved to React Flow 13.

#### A smaller binary, and notices for the viewer's libraries

The viewer no longer ships its source maps inside the `nonio` binary: what the binary carries of the viewer went from
8.5 MB to 2.1 MB. `NOTICE` now lists the libraries bundled in the viewer with their licenses, including elkjs (Eclipse
Public License 2.0) and where its source code is.

## 0.1.7 (2026-12-09)

### Features

#### `nonio export` prints a container map as a C4 model

`nonio export <map> [--format structurizr|mermaid-c4] [--repo <dir>]` checks a container map (`view: "containers"`)
against the repo and prints it as Structurizr DSL (the default) or Mermaid C4. Only what the check confirmed goes in.
Each area becomes a software system holding its containers, an external box becomes a software system of its own,
a name like "API (Spring Boot)" gives the technology, and every element and relationship is tagged `nonio:fact` or
`nonio:text` by what proves it (a `text` relationship is drawn dashed). `<map>` is a map file or the id of a map in
`.nonio/maps`.

#### Container maps are drawn in C4 notation

On a container map every box says what it is in C4 terms under its name (`[Container: Spring Boot]`,
`[Database: Postgres]`, `[Person]`), with the technology taken from the name. A database is a cylinder, an area holding
containers is a dashed software-system boundary, and an arrow proven only by its cited lines is dotted, beside solid
arrows proven by the code facts. A key in the corner (which can be hidden) explains all of it.

An outside box that cites only screens is a person, and one that cites code is an outside system. `nonio export` and
`nonio_export` follow the same rule: such a box is now a `person` in Structurizr and a `Person` in Mermaid C4.

#### Zoom between C4 levels on the page

Selecting a confirmed system on a context map offers **Open its containers**, which makes (or opens, if it was made
before) a container map of it. Selecting an app on a container map offers **Open its components**, an ordinary map of
how it works inside, kept to the code under its manifest's folder. Each opened map is started from the one it zoomed in
on, so its breadcrumb leads back up. The page's `POST /api/maps` takes `level` ("containers" or "context") for this.

#### nonio reads Docker Compose services and the database each application connects to

`compose.yaml` and `docker-compose.yml` are read for their services (build folder, image, environment,
`depends_on`), and `spring.datasource.url` is kept from Spring Boot configuration. A URL whose host is literally the
name of another service, in a service's environment or in the datasource of the application built from its folder
(with compose's variables filled in), links the two services. These facts are for the container view that comes
next; maps today don't change.

#### Arrows between containers are checked against the code

A box with no `symbol` whose first cited line is in a manifest (`package.json`, `build.gradle`, `build.gradle.kts`,
`pom.xml`, `pyproject.toml`, `Dockerfile`) stands for the code under that folder; one that cites a service of a
compose file stands for that service and the folder it is built from. A `request` arrow between two such boxes is a
fact when a request in the code of one reaches a route in the code of the other (through a base variable, a gateway
or a host when those decide it), and, when the path alone decides it, no route outside the target matches it too. An
arrow to a service that only runs an image (a database) needs a URL of the source service naming it and a table read
or write in the source's code.

#### `nonio_map` can draw a container diagram

`nonio_map` takes `level: "containers"` for questions about how the system is put together at the level of what
runs. The prompt then asks for one box per container, cited at its manifest or compose service, with `request`
arrows the checker confirms, and the map has `view: "containers"`. Without `level`, the prompt is unchanged.

#### System context maps (C4 Context)

`nonio_map` takes `level: "context"` for a C4 system context diagram: the system this repo builds as one box (cited at
its root manifest or at the `services:` line of the compose file, read as all the code under that folder), the people
who use it, and the outside systems it talks to. Arrows to outside systems are confirmed from the code the same way as
on a container map. The page draws it in C4 notation with its own key, and `nonio export`, `nonio_export` and the
**Export C4** button give a Structurizr system context view or a Mermaid `C4Context` diagram.

#### Export a container map from the page and from the agent

A container map's page has an **Export C4** button that downloads the checked model as Structurizr DSL (`.dsl`) or
Mermaid C4 (`.mmd`), and the new `nonio_export` tool hands the same text to the agent by the saved map's id. Both
check the map against the code first and give exactly what `nonio export` prints.

#### Requests from Java HTTP clients reach the application their host names

Spring's `WebClient`, `RestClient` and `RestTemplate` calls are read as requests when the type is imported from
Spring and the URL is literal text with a host (`http://customers-service/owners/{id}`), including a local or field
holding literal text that nothing else assigns. The host, without its port, links the request to the one
application of the repo whose `spring.application.name` it is, and the path (behind that application's base path)
must match one of its routes. A host no application has, or a URL built from something that can change (a setter,
a call, an environment value), proves nothing.

#### Arrows between repos

A `request` arrow from one repo to another is now proven like one inside a repo: a request in the `from` box reaches a
route of the `to` box (a container, or a route handler) by a literal host naming one application of all the repos, or
by a path no other box or repo also routes. A path both repos route proves nothing, also for an arrow inside one repo.
`then` arrows between repos are read in each repo; `calls` and `imports` don't cross repos.

#### Check maps that read several repos

The checker now reads every root a map names: each box, and each arrow inside one root, is checked in that root
against its own facts, and compared with that root's own `since` on a map of a change. Reasons and evidence from
another root start with its id. The roots come from `.nonio/roots.json`; a claim in a root that isn't declared or
can't be read says so, and an arrow between two roots is not proven yet.

#### Map format for several roots

A map's `roots` can now list up to eight repositories. The first is the home root; paths in any other root are written
`<id>:<path>` (ids of at least 2 characters, without `:`), and each root after the first can carry its own `since` for
`removed` claims. This version of the checker still reads only the home root, and says so on any claim that cites
another one.

#### Maps that read your other repos

When `.nonio/roots.json` names other repos, the agent making a map is told about each one it can read, with its head
start, and writes paths there as `<id>:<path>`. nonio adds the map's `roots` (this repo first, then each repo the map
cites, with the commit it was read at). On the page, code from another repo is read there, keeps its prefix and opens
in that repo's folder. Fixes still change only this repo.

#### Multi-repo maps: boxes citing two repos, gateways between repos

Found splitting three public repos into several: a box is now checked in the repo of its symbol or first cited line,
and lines it cites in another repo (a manifest here, a compose service there) are read in that repo, instead of the
box being refused. A gateway's `lb://<name>` reaches the application of that name in any of the map's repos.

#### Arrows from a container to an outside system can be facts

On a container map, an arrow from an app to an outside system (an `external` box) is confirmed from the code: as
`request` when the outside box cites a call whose literal URL has a host outside the repo (a domain name that isn't one
of the repo's own applications or compose services), as `imports` when it cites the import of a package (Node's own
modules don't count). The cited line must be in that app's code. The container rules of `nonio_map` now ask for these
arrows instead of `then`, and the export carries them as `nonio:fact`.

#### A request whose base URL comes from a variable can confirm an arrow, when only one route fits

`` fetch(`${BACKEND_HOST}/api/user`) `` and `request({ url: API_BASE_URL + "/polls" })` were not read at all. nonio
now reads the literal path after the base, behind the base's literal default when it has one
(`process.env.X || 'http://localhost:8080/api'`). Such a request confirms an arrow only when exactly one route of the
whole repo matches it.

Also read now: a wrapper that takes one object and fetches its `url` (`fetch(options.url, options)`), and literals
joined with `+`: `'/api/orders/' + id` is `/api/orders/{}`, where before it was read as `/api/orders`.

#### Declare other repos in `.nonio/roots.json`

`.nonio/roots.json` names the other repos a map can read: a clone you already have (`path`, read as it is), or a
`remote` nonio clones one commit deep into `.nonio/repos/<id>` (gitignored) at an optional `ref`. `nonio roots` lists
them with the commit each is at, and `nonio roots update [<id>]` clones or fetches them again with your own git
credentials. Maps don't read these roots yet; that comes with the multi-root checker.

#### Requests through a Spring Cloud Gateway reach the service it routes them to

nonio now reads Spring Boot `application.yml`, `application.yaml` and `application.properties` (and `bootstrap.*`):
the application name, the base path, and Spring Cloud Gateway routes. A request from code inside the gateway's
application (its SPA, for example) that a gateway route takes (`Path=/api/customer/**`, `StripPrefix=2`,
`uri: lb://customers-service`) goes on to the application whose `spring.application.name` is `customers-service`,
and confirms an arrow to the handler there that matches what is left of the path.

Only literal text and the default profile count. A route with a predicate other than `Path` and `Method`, a filter
that rewrites the path, two routes that both take a request, or a name that two applications share confirm nothing.

#### Spring Data repositories count as table reads and writes

A Java interface that extends one of Spring Data's repositories (`JpaRepository`, `CrudRepository` and the rest,
imported from Spring) reads its entity's table, and writes it when the base has `save` and `delete`. The entity is
found by import or package, must be a JPA `@Entity` of the repo, and maps to its `@Table(name = …)` or to its name in
snake case. With these facts an arrow from a Spring application to its database container can be a fact (D36).

### Fixes

#### `export default axios.create(...)` is a client

A file that exports an axios (or ky, ofetch) instance by default, the shape many apps copy
(`export default axios.create({ baseURL: "http://localhost:8080/api" })`), now counts as a client named `default`, so
requests made through it carry its base URL and match the routes they reach. Found measuring maps across two public
repos (bezkoder's React frontend and Spring Boot backend). Other repos in `nonio roots` and the agent's prompt are
shown as the folder they name, not as `../api`.

#### Container maps draw framework connections as `then`

The container rules of `nonio_map` keep `request` for what the repo's code does (calls to another app's routes,
table reads and writes) and ask for `then` for what a framework does on its own (config server, service registry,
traces, metrics), for containers that only run someone else's image, and for a database declared outside the compose
file. An arrow from a container to a box that isn't one now says so instead of giving the reason meant for functions.

#### `nonio mcp` stops when the agent stops it

Stopped with SIGTERM or SIGINT while the agent kept stdin open, `nonio mcp` waited forever for the thread that reads
stdin, and the plugin's launcher waited on it: each old chat left a server behind. It now stops within a second. It
also stops when the process that started it is killed outright (checked every 2 seconds, not on Windows), and the
launcher passes SIGHUP on as well.

#### A request to another host, or with a method built at runtime, no longer confirms an arrow

nonio kept only the path of a URL, so `fetch('https://api.stripe.com/v1/charges')` could confirm an arrow to a route of
the repo with the path `/v1/charges`. The host is now kept, and a request to any host other than loopback
(`localhost`, `127.0.0.1`) matches no route of the repo.

A request whose options are not literal text (`request(url, jsonRequest('POST', body))`, `fetch(url, opts)`,
`{ ...opts }`) was read as `GET`, which could confirm an arrow to the `GET` handler for what is really a `PUT`. Its
method is now unknown: it matches a route only when every route on that path, of any method, has the same handler.

#### `nonio_submit` no longer misses a job that finishes at once

`nonio_submit` started listening for the finished job only after handing the output in, so a job that finished in
between was missed and the call said nonio was still working until its wait ran out. It now listens first.

## 0.1.6 (2026-12-03)

### Fixes

#### Copilot CLI gets its own profile, and nonio knows the plugin's folder in any host

Copilot CLI is recognised by the name it sends (`copilot-cli`): the map says Copilot is working, and questions are asked in its chat. Copilot starts nonio in the plugin's folder, so the plugin's launcher now tells nonio which folder that is, and nonio asks the agent for the repo instead of taking the plugin for the project.

## 0.1.5 (2026-12-02)

### Fixes

#### Claude Code and Codex get their own profile again, and every host starts nonio the same way

Claude Code and Codex now speak MCP 2026-07-28 to nonio: they skip `initialize` and say who they are in each
request. nonio only read the name from `initialize`, so both got the base protocol, and Claude Code lost
`nonio_listen` and the question box on the map. nonio now reads the name from the request as well.

Every host runs the plugin's launcher, which starts an installed `nonio` of the plugin's version before trying `npx`.
`NONIO_LOG=<file>` keeps the line saying which agent connected, for a host that hides the server's log.
`docs/hosts-test.md` is the check to run in each host before a release.

## 0.1.4 (2026-12-02)

### Features

#### Maps of every one of something

`nonio_map` takes an optional `inventory` flag for when the person asks to see every one of something (all the tables, every route, the whole schema). The map then gives each its own box, up to 40, grouped by area, instead of the usual short answer of 6 to 12 boxes. Without the flag, the prompt is the original's, unchanged.

## 0.1.3 (2026-12-02)

### Fixes

#### The Cursor plugin starts an installed nonio first

In Cursor, the plugin now runs a small launcher that starts an installed `nonio` of the plugin's version, and falls back to `npx` only without one. Cursor can run MCP servers in a sandbox where `npx` can't fetch the package; install it once with `npm i -g @websublime/nonio` and the plugin starts it there. `NONIO_BIN` names a binary to use instead.

## 0.1.2 (2026-12-02)

### Fixes

#### Maps open in Cursor even though its sandbox keeps nonio out of the repo

Cursor runs MCP servers in a sandbox that lets them write only to `/tmp`, so saving a map in `.nonio/maps` failed with "Operation not permitted". When the repo refuses a map, nonio now keeps it in `/tmp/nonio/<repo>/maps`: the map opens and is listed as usual, and the agent is told it isn't in the repo, is lost on restart, and that fixes can't be applied until a Cursor team admin lets nonio run without the sandbox. Errors from writing name the file. On connecting, nonio writes the agent's client name, its profile, the repo and the working folder to its log.

## 0.1.1 (2026-11-30)

### Fixes

#### First published release

0.1.0 was tagged but never published: its Apple silicon build asked for a macOS runner GitHub no longer has. This is
the first release on GitHub, npm and Homebrew. The plugin now also installs in Claude Code (`.claude-plugin/`), and
the repo is a marketplace that Claude Code, Codex and Copilot CLI read.

## 0.1.0 (2026-11-30)

### Breaking Changes

#### First release of nonio://

Interactive maps of how code works, checked against the code: the `nonio` binary (`nonio mcp`) with the viewer built
in, packaged as an Agent Plugin for Cursor, Claude Code, Codex and GitHub Copilot, with installers for macOS, Linux
and Windows and npm packages per platform.
