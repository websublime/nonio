# Containers and C4

nonio can draw two levels of the [C4 model](https://c4model.com), checked like any other map:

- **System context:** the system as one box, the people who use it, and the outside systems it talks to.
- **Containers:** what runs on its own (web apps, APIs, workers, databases, caches) and how those talk to each other.

Nobody writes a DSL: the agent draws the map from the code, the checker confirms each arrow from requests, routes,
configuration, table access and imports (D36, D37), and what was confirmed exports to Structurizr DSL or Mermaid C4:
from the command line, the map page, or the agent. On the page you can zoom from one level to the next, down to an
ordinary map of how one app works inside.

## Asking for a context map

Ask what the system is in its surroundings: "Who uses the shop and which outside systems does it talk to?". The
agent calls `nonio_map` with `level: "context"`, and the map has `view: "context"`:

- one box for the software system this repo builds, cited at its name in the manifest at the repo root
  (`package.json`, `pom.xml`, `build.gradle`, `build.gradle.kts`, `pyproject.toml`, `go.mod`, `Cargo.toml`,
  `Dockerfile`) or at the
  `services:` line of the compose file, with no `symbol`. The checker reads it as all the code under that folder;
- a person who uses it as an `external` box, cited at the entry where they act (the login page, the first screen);
- an outside system (a payment provider, an email service, an AI model's API) as an `external` box, cited at the line
  of the code that talks to it: the call with its literal URL, or the import of its SDK;
- up to 12 boxes, in three areas: the system, the people, the outside systems.

The system's own apps, databases and services are not boxes here; they are the containers level.

## Asking for a container map

Ask how the system is put together: "How is this system put together: the apps, services and databases, and how do
they talk?". The agent calls `nonio_map` with `level: "containers"`, and the map has `view: "containers"`:

- one box per container, up to 20, cited at its **manifest** (`package.json`, `build.gradle`, `build.gradle.kts`,
  `pom.xml`, `pyproject.toml`, `go.mod`, `Cargo.toml`, `Dockerfile`) or at its **service in a compose file**, with
  no `symbol`;
- `request` arrows from an app to the app whose routes it calls, and from an app to the database or cache it uses,
  labelled with what goes over them ("JSON/HTTPS", "SQL/JDBC");
- a person as an `external` box citing the entry where they act, and an outside system as an `external` box citing
  the line of an app's code that talks to it (see [Arrows to outside systems](#arrows-to-outside-systems)). One that
  cites only screens (`.vue`, `.svelte`, `.astro`, `.html`, `.htm`, `.jsx`, `.tsx`) is a person; one that cites code
  is an outside system;
- a name like "API (Spring Boot)" gives the container its technology.

## What a container box stands for

| The box cites | It stands for |
|---|---|
| A manifest | The code under that manifest's folder (`""` is the repo root), less what a deeper container on the map holds |
| A compose service with `build:` | The service, and the code of its build folder |
| A compose service with only `image:` | A service that only runs an image (a database, a cache): it has no code of its own |
| The `services:` line of a compose file | The whole system the compose file runs: all the code under its folder (the system box of a context map) |

## What confirms an arrow

| Arrow | Confirmed as `fact` when |
|---|---|
| App → app | A request in the code of the first reaches a route in the code of the second, by the same rules as any `request` arrow: direct, through API clients and wrappers, a base variable, a Spring Cloud Gateway, or a host naming a `spring.application.name` or a compose service built from a folder of the repo. When only the path decided it, no route in another container may match it too |
| App → database | The app's code reads or writes a table (SQL, Prisma, Drizzle, Knex, Kysely, Spring Data), and a URL in the app's compose `environment`, or in the `spring.datasource.url` of the application built from its folder, has that service as its host |

`depends_on`, queues and people are not facts: an arrow for them is proven by its cited lines (`text`). Details in
[The checker](checker.md#arrows-between-containers) and [The scanner](scanner.md#configuration).

### Arrows to outside systems

On a container or a context map, an arrow from an app (or the system) to an outside `external` box is a `fact` when
the outside box cites a line in that app's code:

| Arrow | Confirmed as `fact` when the outside box cites |
|---|---|
| `request` | A call whose literal host is outside the repo, and the cited line names that host: a domain name (it has a dot), not loopback, not an IP address, and not a `spring.application.name` or compose service of the repo (`https://api.stripe.com/v1/charges`) |
| `imports` | The import of a package, and the cited line is that import (`import { Resend } from 'resend'`, a Java `import`). Node's own modules (`fs`, `http`, `crypto`, …) don't count |

Being an outside system is the map's claim: the check proves that the app's code talks to that host or package, not
what is behind it. An outside system known only from configuration or documentation is a `then` arrow, cited there.
Arrows with people are always `then`.

Measured before this was built (2026-12-03, three public repos: polls-app, dockerized-spring-react-mysql,
spring-petclinic-microservices): the scanner of the time confirmed 0 of 7 app or database arrows between containers;
these rules confirm 6 of 7, none wrong.

## How the page draws it

Context and container maps are drawn in C4 notation. Under its name each box says what it is (`[Container: Spring
Boot]`, `[Database: Postgres]`, `[Person]`, `[Software System]`), with the technology taken from the name. On a
container map a `store` box is a cylinder and an area holding containers is a dashed software-system boundary; on a
context map the system's own box is marked apart from the outside systems. An arrow proven only by its cited lines is
dotted, beside the solid arrows the code facts prove. A key in the corner, which can be hidden, explains all of it.

## Zooming between levels

Select a confirmed box on a C4 map and the bubble offers the level below it:

| On | Box | Button | Opens |
|---|---|---|---|
| A context map | The system | **Open its containers** | A container map of that system |
| A container map | An app (not a `store`, not `external`) | **Open its components** | An ordinary map of how that app works inside, kept to the code under its manifest's folder |

People, outside systems and data stores have no level below them. The map below is made once and saved as a map
started from the one above, so its breadcrumb leads back, and the button opens it again instead of making another.

## Exporting a C4 model

Context and container maps export. Three ways give the same text:

- **The map page:** a context or container map has an **Export C4** button. Choose **Structurizr** (downloads `.dsl`) or
  **Mermaid** (downloads `.mmd`).
- **The agent:** ask it to export the map; it calls `nonio_export` with the map's id and the format
  ([MCP tools](mcp-tools.md)).
- **The command line:**

```sh
nonio export <map> [--format structurizr|mermaid-c4] [--repo <dir>]
```

`<map>` is a map file, or the id of a map saved in `.nonio/maps` (`--repo` picks the repo, default the current
folder). nonio checks the map against the repo first and prints the model on stdout. Only what the check confirmed
goes in; proposals and removed code stay out.

A container map:

| Map | Structurizr DSL (default) | Mermaid C4 (`--format mermaid-c4`) |
|---|---|---|
| Area with boxes | `softwareSystem`, named by the area's label | `System_Boundary` |
| Box | `container` with its technology and description | `Container` |
| Box of kind `store` | `container` tagged `Database` (drawn as a cylinder) | `ContainerDb` |
| Box of kind `external` citing only screens | `person` | `Person` |
| Other box of kind `external` | `softwareSystem` tagged `External` | `System_Ext` |
| Arrow | Relationship with its label | `Rel` with its label |
| Proof | Tag `nonio:fact` or `nonio:text`; a `nonio:text` relationship is drawn dashed | The proof in the description |

The Structurizr workspace has one container view per software system (`include *`, `autolayout lr`).

A context map is a Mermaid `C4Context` diagram, and in Structurizr each of the repo's own boxes is a
`softwareSystem` with its own `systemContext` view (`include *`, `autolayout lr`); people and outside systems are as
above (`person`, `softwareSystem` tagged `External`; `Person`, `System_Ext`), the system itself is `System`. Examples:
`crates/nonio-core/tests/fixtures/export/shop.context.dsl` and `shop.context.mmd`.

The export is deterministic: the same map and code give the same text. Only a context or container map can be
exported, and one with no confirmed box is refused.

Example, from the `shop` fixture (`crates/nonio-core/tests/fixtures/export/shop.mmd`):

```
C4Container
    title Which screens call which API handlers?
    Person(shopper, "Shopper", "Someone who buys from the shop. (text)")
    System_Boundary(system_apps, "Applications") {
        Container(k_web, "Web app", "Vue", "text")
        Container(k_api, "API", "Spring Boot", "Takes orders and invoices, and keeps them in the 'orders' table. (text)")
        ...
    }
    System_Boundary(system_data, "Data") {
        ContainerDb(k_db, "Database", "Postgres", "text")
        ...
    }
    Rel(k_web, k_api, "JSON/HTTP", "fact")
    Rel(k_api, k_db, "SQL", "fact")
    Rel(shopper, k_web, "browses orders", "text")
```

Container boxes have no `symbol`, so they are proven by `text` (their manifest line is there); the arrows between them
are where the facts come in.

## Across several repos

A container map can read the other repos declared in `.nonio/roots.json` (D20): an app in another repo is a box like
any other, cited at its manifest there (`api:pom.xml`), and a `request` arrow between repos is a fact by the same
rules, with every repo's routes read at once. See [Several roots](checker.md#several-roots).

## Not yet

- Context arrows are facts only for outside systems the code talks to by a literal host or an SDK import; the Code
  level is out (D36).
- An arrow from an app to a database in another repo's compose file isn't proven yet (D20).
- A persistent C4 model kept across maps is later work (phase 11).
- Routes in Python are not read yet, so a request to a Python app can't be a fact.
