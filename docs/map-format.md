# Map format

A map is JSON that the agent's model writes, the checker verifies and the viewer draws (`CodeMap` version 1,
`nonio_core::format`). `parse_map` validates its shape and references; the checker then computes every status from
the repo. Statuses are never part of the format.

A map of one repo is the same JSON as the original `illuminate` map (D22), whose format is MIT (see `NOTICE`).

## Example

```json
{
  "version": 1,
  "question": "How does the order list reach the backend?",
  "areas": [
    { "id": "ui", "label": "Screens" },
    { "id": "api", "label": "API" }
  ],
  "nodes": [
    {
      "id": "list", "area": "ui", "kind": "entry", "name": "Order list refreshes",
      "symbol": "web/src/components/OrderList.vue#load",
      "explain": { "concept": "Loads the orders when the list is shown." },
      "evidence": [{ "file": "web/src/components/OrderList.vue", "line": 7, "text": "fetch('/api/orders')" }]
    },
    {
      "id": "olist", "area": "api", "kind": "step", "name": "List orders",
      "symbol": "backend/src/main/java/com/shop/orders/OrderController.java#OrderController.list",
      "evidence": [{ "file": "backend/src/main/java/com/shop/orders/OrderController.java", "line": 21, "text": "public List<Order> list()" }]
    }
  ],
  "edges": [
    {
      "id": "loads", "from": "list", "to": "olist", "kind": "request", "label": "loads",
      "evidence": [{ "file": "web/src/components/OrderList.vue", "line": 7, "text": "fetch('/api/orders')" }]
    }
  ],
  "absences": [],
  "tour": [
    { "id": "t1", "title": "The list asks the API", "text": "When the list is shown it fetches /api/orders, which the order controller answers.", "focus": { "nodes": ["list", "olist"], "edges": ["loads"] } }
  ]
}
```

## The map

| Field | Type | |
|---|---|---|
| `version` | `1` | Required |
| `question` | string | Required, at most 300 characters |
| `areas` | [Area] | Required |
| `nodes` | [Box] | Required |
| `edges` | [Arrow] | Required |
| `absences` | [Gap] | Required (may be empty) |
| `tour` | [Stop] | Required |
| `view` | `"journey"`, `"timeline"`, `"containers"` or `"context"` | How the map is drawn ([Maps](maps.md)); absent for the usual map |
| `since` | string | A map of a change: the commit, branch or tag to compare with (`HEAD`, `HEAD~1`, …) |
| `pages` | [Page] | Pages for wireframes |
| `commit` | string or `null` | The commit the map was made at, when known |
| `roots` | [Root] | The code roots, at most 8 (`id`, `commit`, and `since` on a root after the first); absent for a map of one implicit root. See [Several roots](#several-roots) |

## Several roots

A map can read more than one repo (D20). The first root in `roots` is the home root, the repo nonio runs in; a path
with no prefix is in it, so a map of one root reads as it always did. A path or symbol in any other root starts with
that root's id and `:`, as in `api:src/orders/OrderController.java` or
`api:src/orders/OrderController.java#OrderController.list`. Ids of roots after the first are at least 2 characters,
without `:`, and each id is used once. On a map of a change, a root after the first carries its own `since`, which a
`removed` claim in that root needs; the first root's is the map's own `since`.

The other roots are the ones declared in `.nonio/roots.json` ([The `.nonio/` folder](nonio-folder.md#other-repos)),
by the same ids. See [Several roots](checker.md#several-roots) for how the checker reads them.

## Area

`id`, `label`.

## Box (`nodes`)

| Field | |
|---|---|
| `id`, `area`, `name` | Required; `area` is an area's id |
| `kind` | `entry`, `step`, `store`, `external`, `job`; on a journey `screen`, `action`, `choice` |
| `evidence` | [Evidence]: at least one, except on a proposed addition |
| `symbol` | `<file>#<name>` as the facts name it, e.g. `src/patients/service.ts#markConverted` |
| `explain` | `concept`, `how`, `code`: plain-words explanations |
| `screen` | [Screen](#screen) |
| `proposed` | `{ "kind": "add" \| "change" \| "remove", "note": "…" }` |
| `removed` | `true` on a map with `since`: this code was there at that commit and is gone now |
| `branch` | The way through this box is on; absent for what the ways share |

## Arrow (`edges`)

| Field | |
|---|---|
| `id`, `from`, `to`, `label` | Required; `from` and `to` are box ids |
| `kind` | `calls`, `request`, `imports` or `then` ([The checker](checker.md#arrows)) |
| `evidence` | [Evidence]: at least one, except on a proposed addition |
| `proposed`, `removed`, `branch` | As on a box |

## Evidence

`file` (repo-relative, no `..`, no absolute paths, no backslashes), `line` (1-based), `text` (must be on that line,
ignoring whitespace, or within a few lines).

## Gap (`absences`)

| Field | |
|---|---|
| `id`, `claim` | Required; `claim` says what is missing, in plain words |
| `between` | `{ "from": <box id>, "to": <box id> }`: the two boxes it should connect |
| `search` | `{ "pattern": "…", "regex": false, "paths": ["src/**"] }`; `paths` are globs, the whole repo when absent |
| `matches` | The count the search returns (usually 0) |

## Stop (`tour`)

`id`, `title`, `text` (2–3 plain sentences), `focus` (`areas`, `nodes`, `edges`, `absences`: ids it lights up),
optional `terms` (words it uses that need defining) and `ask` (follow-up questions).

## Screen

| Field | |
|---|---|
| `kind` | `capture`, `image`, `sketch` or `wireframe` |
| `capture` | A capture id from `nonio_capture` (`capture`) |
| `file` | An image in the repo (`image`), or the markup file a sketch is drawn from (`sketch`) |
| `elements` | `{ "kind": "heading" \| "button" \| "field" \| "link" \| "text" \| "image", "text": "…", "proposed": true }` (`sketch`) |
| `page`, `region` | A page of the map and one of its regions (`wireframe`) |
| `highlight` | The text of the element the box is about |

## Page

`id`, `name`, `file` (the page's own file), `regions`: each `id`, `slot` (`top`, `left`, `main`, `right` or
`bottom`), `label`, `file` (the page's file or one it imports), and `elements` as on a sketch.

## Validation

`parse_map` refuses a map, listing every problem, when: a required field is missing or of the wrong type; ids repeat;
an arrow or gap names a box that doesn't exist; a tour stop points at something that doesn't exist; a box or arrow
cites nothing without being a proposed addition; an arrow to or from a proposed box isn't itself proposed; a proposed
box doesn't connect through arrows to a box that exists; `removed` appears without `since`, or together with
`proposed`; an arrow outlives a removed box at its end; a gap touches a proposed or removed box; or a screen lacks
what its kind needs (a `capture` id, a `file`, `elements`, an existing `page`).
