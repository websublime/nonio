# The checker

The checker decides which claims of a map the code backs. It is one deterministic function (`nonio_core::check`),
used everywhere a map reaches a person: when the agent hands a map in, when a map is opened, when an answer adds to
it, and by `nonio export`. It reads the repo, never writes, and calls no model. Statuses are never stored in the map:
they are computed from the code every time, so a map saved last month is checked against today's code when it is
opened.

The checker knows the code only through code facts (symbols, calls, imports, routes, requests, tables, configuration)
from an `Extractor` ([The scanner](scanner.md)), and through the text of the files. It never learns which backend
produced a fact (D12).

## Status and proof

Every box, arrow, gap and screen gets a status:

| Status | Meaning |
|---|---|
| `confirmed` | The code backs the claim |
| `unconfirmed` | It doesn't, or it can't be shown; the reasons say why |
| `proposed` | Only for a box or arrow with a proposal: it isn't in the code, and the proposal says it shouldn't be yet |

A confirmed claim also says how it was proven:

| Proof | Meaning |
|---|---|
| `fact` | The code facts back the claim: the function exists, the call is there, the request reaches the route |
| `text` | The cited lines say what the claim says, and no fact can show more (an arrow of kind `then`, a box with no `symbol`) |

`text` is weaker than `fact` but still checked: the lines must be there. The viewer and the C4 export keep the two
apart (an exported `text` relationship is drawn dashed).

**An edge resolved only by a name is never proof (D16).** If a call could only be linked by the name written at the
call site (two functions called `save`, a parameter called `axios`), it is not a fact, and an arrow that needs it is
not confirmed as `fact`.

## Evidence

Each claim cites lines: `file`, `line` and `text`. A citation holds when `text` is on that line (ignoring
whitespace), within 3 lines of it, or on the one line of the file that has it. A file that can't be read (missing,
over 2 MB, or secret: `.env`, keys, `.npmrc`, `.netrc`) fails the citation. Paths are relative to the repo and can't
climb out of it.

## Boxes

A box is confirmed when its citations hold. A box that names its code (`symbol`, `<file>#<name>`, for example
`src/api/orders.ts#createOrder`, `OrderService.java#OrderService.create`, or a section of a doc,
`docs/guide.md#install`) also needs that symbol in the code facts,
and is then proven by `fact`; a box with no symbol is proven by `text`.

## Arrows

An arrow's citations must hold first. Then, by kind:

| Kind | Confirmed as `fact` when |
|---|---|
| `calls` | Both boxes name a symbol, and the facts have a call from inside the `from` symbol to the `to` symbol. Calls are resolved by scope, import or written type, never by name |
| `imports` | The `from` box's file imports the `to` box's file. For a Markdown file or a static HTML page, an import is a link to that file ([The scanner](scanner.md#docs)) |
| `request` | A request in the `from` box, or in a function it reaches through call facts, matches a route whose handler is the `to` box's symbol (below) |
| `then` | Never: proven by its citations alone (`text`) |

Without the symbols or files a fact needs, an arrow falls back to `text`.

### How a request reaches a route

1. **Where the request is.** In the `from` box's symbol (or file), or in any function it reaches through call facts,
   with no fixed number of steps (D30). The search stops at a boundary: a function that is itself a box of the map,
   another component (a Vue SFC, or a JSX/TSX function named in capitals), or a page, route handler or other entry
   point. So a component that calls an API client that calls `fetch` confirms the arrow to the controller, while a
   top-level `App.vue` doesn't confirm arrows to everything below it.
2. **What counts as a request.** `fetch`, `$fetch`, `ofetch`, `useFetch` and `useLazyFetch` with a URL literal;
   calls through a project wrapper (a function whose own `fetch` takes its argument), only when the call facts show
   the call; and calls on an HTTP client library or an instance of one (axios, ky, got, ofetch), resolved by import
   or scope to the library, never by the name written (D31). In Java, Spring's `WebClient`, `RestClient` and
   `RestTemplate`, Go's `net/http` and Rust's `reqwest` and `ureq`, with a literal host
   ([The scanner](scanner.md#http-clients)).
3. **Matching the route.** Same number of path segments, each equal or matched through a `{}` on either side, and
   the same method (a route with method `ANY` matches any). Among matches, the one with the fewest wildcards wins.
   The route's handler must be the `to` box's symbol.

Phase 10 (D37) added these rules, all on literal text only, all fail closed:

| Rule | Example | Confirms when |
|---|---|---|
| **Host** | `fetch('https://api.stripe.com/v1/charges')` | A host other than loopback (`localhost`, `127.0.0.1`) never matches a route of this repo by path. It reaches an application of the repo only when the host (port dropped) names exactly one application: by its `spring.application.name`, or as a service of a compose file built from a folder of the repo (`build: ./orders`). The path, behind a Spring application's base path, must match one of the routes in that folder |
| **Unknown method** | `request(url, jsonRequest('POST', body))`, `fetch(url, opts)` | The method is unknown, not `GET`: it matches only when every route on that path, of any method, has the same handler |
| **Base variable** | `` fetch(`${BACKEND_HOST}/api/user`) ``, `API_BASE_URL + "/polls"` | The literal path after the base is read, behind the base's literal default when it has one (`process.env.X \|\| 'http://localhost:8080/api'`). It confirms only when exactly one route of the whole repo matches |
| **Gateway** | A request from code inside a Spring Cloud Gateway application | A gateway route takes it (`Path`, `Method`, `StripPrefix`, `uri: lb://<name>`), `<name>` is exactly one application's `spring.application.name`, the rest of the path matches one of its routes, and the gateway application's own routes don't match it |

### Arrows between containers

On a container map ([Containers and C4](containers-and-c4.md)), a `request` arrow between two boxes that stand for
containers is checked by what each container holds (D36):

- **To an application:** a request in the code of `A` reaches a route in the code of `B` by the rules above. When
  the path alone decided it (no base variable, gateway or host), no route outside `B` may match it too.
- **To a service that only runs an image (a database):** `A` reads or writes a table in its code, and a URL in `A`'s
  compose `environment`, or the `spring.datasource.url` of the application built from `A`'s folder (with compose's
  variables filled in), names that service as its host.
- **To an outside system** (an `external` box, on a container or a context map): the outside box cites a line in
  `A`'s code. A `request` arrow needs a request there whose literal host is outside the repo (a domain name, not
  loopback, not an IP address, not a `spring.application.name` or compose service of the repo) and named on that line;
  an `imports` arrow needs that line to be the import of a package (Node's own modules don't count). That the host or
  package is an outside system is the map's claim; the check proves only that `A` talks to it.

On a context map the system box stands for all the code under its manifest's folder, or, cited at a compose file's
`services:` line, under the compose file's folder, so its arrows to outside systems are checked the same way.

## Gaps

A gap (an absence) carries a search: a `pattern` (literal, or a regular expression with `regex`), optional `paths`
globs, and `matches`, the count the agent found. The checker runs the search again over the repo's files (build
output and `.nonio/` left out). It is confirmed when the count is the same and at least one file was searched; the
result says how many files were searched and where the matches are.

## Proposals and changes

- An **added** box or arrow is `proposed` (pending) until the code has it; it is done once it checks out. An added
  arrow can only be shown done when it is a call, request or import between named boxes.
- A **changed** or **removed** box or arrow is pending while its cited code is still there, done once it isn't.
- On a map of a change (`since`), confirmed boxes and arrows are compared with that commit: a box is **added** or
  **changed** (with its diff) by its symbol's code, an arrow is **added** when the facts didn't show it then, or a
  line that proves it wasn't there. A **removed** claim must check out against that commit and be gone now.
- When the agent proposes something the code already has, nonio sends it back: either it is drawn as code that
  exists, or it is dropped.

## Several roots

On a map that reads more than one repo (D20), each box is checked in the root of its symbol (or, with none, of its
first cited line), with that root's facts, as if the map were of that root alone, and so is each arrow whose evidence
and both ends are in one root. Lines a box cites in other roots (a container's manifest in its repo, its service in
another repo's compose file) are read in their own roots. A reason from another root starts with its id
(`api: src/email/send.ts:1: …`), and so do its evidence files. A root after the first is compared with its own
`since`. Gaps, screens and pages are read in the home root.

An arrow between roots (Q12) is proven the way it would be inside one repo, with every root's code read at once:
- `then`: its cited lines, each read in its own root.
- `request`, between containers or from a function to a route handler: a request the `from` box makes reaches a route
  of the `to` box in the other root, by a literal host that names exactly one application of all the roots, or by its
  path when that path fits no route of any other box or root. A request the `from` repo's gateway takes goes where
  the gateway's `lb://<name>` sends it: the one application of all the roots with that name.
- An arrow between repos to or from a compose service that only runs an image (a database in another repo's compose
  file) isn't proven yet: a compose file can't say which other repo it builds.
- `calls` and `imports` don't cross repos: code in two repos talks through requests.

A `request` arrow proven inside one root is also read against every other root: a path another repo also routes is
ambiguous and proves nothing. What no root can prove is unconfirmed, with a reason: a box whose symbol and first cited line
are in two roots, an arrow to or from one, and any claim in a root that isn't declared in `.nonio/roots.json` or can't be read (not cloned
yet, or no folder at its `path`).

## What the agent sees

When a map is handed in, nonio checks it and sends back every unconfirmed claim with its reasons ("the code has no
call from X to Y", "no request from X matches a route handled by Y"). The agent corrects or drops only those, returning
just the changes, and the map is checked again, up to two repair rounds. The best attempt wins, and what is still
unconfirmed is shown as unconfirmed, never hidden.
