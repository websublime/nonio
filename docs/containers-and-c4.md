# Containers and C4

nonio can draw the [C4 model](https://c4model.com)'s container level, checked like any other map: what runs on its
own (web apps, APIs, workers, databases, caches) and how those talk to each other. Nobody writes a DSL: the agent
draws the map from the code, the checker confirms each arrow from requests, routes, configuration and table access
(D36, D37), and `nonio export` turns what was confirmed into Structurizr DSL or Mermaid C4.

## Asking for a container map

Ask how the system is put together: "How is this system put together: the apps, services and databases, and how do
they talk?". The agent calls `nonio_map` with `level: "containers"`, and the map has `view: "containers"`:

- one box per container, up to 20, cited at its **manifest** (`package.json`, `build.gradle`, `build.gradle.kts`,
  `pom.xml`, `pyproject.toml`, `Dockerfile`) or at its **service in a compose file**, with no `symbol`;
- `request` arrows from an app to the app whose routes it calls, and from an app to the database or cache it uses,
  labelled with what goes over them ("JSON/HTTPS", "SQL/JDBC");
- a person or outside system as an `external` box, citing the entry where it acts;
- a name like "API (Spring Boot)" gives the container its technology.

## What a container box stands for

| The box cites | It stands for |
|---|---|
| A manifest | The code under that manifest's folder (`""` is the repo root), less what a deeper container on the map holds |
| A compose service with `build:` | The service, and the code of its build folder |
| A compose service with only `image:` | A service that only runs an image (a database, a cache): it has no code of its own |

## What confirms an arrow

| Arrow | Confirmed as `fact` when |
|---|---|
| App → app | A request in the code of the first reaches a route in the code of the second, by the same rules as any `request` arrow: direct, through API clients and wrappers, a base variable, a Spring Cloud Gateway, or a host naming a `spring.application.name`. When only the path decided it, no route in another container may match it too |
| App → database | The app's code reads or writes a table (SQL, Prisma, Drizzle, Knex, Kysely, Spring Data), and a URL in the app's compose `environment`, or in the `spring.datasource.url` of the application built from its folder, has that service as its host |

`depends_on`, queues and people are not facts: an arrow for them is proven by its cited lines (`text`). Details in
[The checker](checker.md#arrows-between-containers) and [The scanner](scanner.md#configuration).

Measured before this was built (2026-12-03, three public repos: polls-app, dockerized-spring-react-mysql,
spring-petclinic-microservices): the scanner of the time confirmed 0 of 7 app or database arrows between containers;
these rules confirm 6 of 7, none wrong.

## Exporting a C4 model

```sh
nonio export <map> [--format structurizr|mermaid-c4] [--repo <dir>]
```

`<map>` is a map file, or the id of a map saved in `.nonio/maps` (`--repo` picks the repo, default the current
folder). nonio checks the map against the repo first and prints the model on stdout. Only what the check confirmed
goes in; proposals and removed code stay out.

| Map | Structurizr DSL (default) | Mermaid C4 (`--format mermaid-c4`) |
|---|---|---|
| Area with boxes | `softwareSystem`, named by the area's label | `System_Boundary` |
| Box | `container` with its technology and description | `Container` |
| Box of kind `store` | `container` tagged `Database` (drawn as a cylinder) | `ContainerDb` |
| Box of kind `external` | `softwareSystem` tagged `External` | `System_Ext` |
| Arrow | Relationship with its label | `Rel` with its label |
| Proof | Tag `nonio:fact` or `nonio:text`; a `nonio:text` relationship is drawn dashed | The proof in the description |

The Structurizr workspace has one container view per software system (`include *`, `autolayout lr`). The export is
deterministic: the same map and code give the same text. Only a container map can be exported, and one with no
confirmed box is refused.

Example, from the `shop` fixture (`crates/nonio-core/tests/fixtures/export/shop.mmd`):

```
C4Container
    title Which screens call which API handlers?
    System_Ext(shopper, "Shopper", "Someone who buys from the shop. (text)")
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

## Not yet

- The System Context level is limited to outside systems a fact shows; the Code level is out (D36).
- Export works from the command line only; the viewer and the MCP tools don't export yet.
- A persistent C4 model kept across maps is later work (phase 11).
- Routes in Python and Go are not read yet, so a request to a Python or Go app can't be a fact.
