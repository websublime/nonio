# The `.nonio/` folder

nonio keeps what it writes in a repo under `.nonio/` at the repo's root (D29). It never scans or searches that
folder, and it writes nowhere else in the repo except a fix you approved on the map.

```
.nonio/
├── maps/
│   └── <id>.json          a map, its conversation and where its fixes stand
├── screens/
│   ├── <capture>.png      a screenshot taken with nonio_capture
│   └── <capture>.json     what was visible on it, and the image's SHA-256
├── fixes/
│   └── <fix id>/
│       └── originals.json the files as they were before an applied fix, for undo
├── roots.json             the other repos maps can read (you write it; commit it)
└── repos/
    └── <id>/              a shallow clone nonio made of a root with only a remote (gitignored)
```

## Maps

`.nonio/maps/<id>.json` holds:

| Key | What |
|---|---|
| `meta` | Id, question, when it was made and updated, the commit it was made at, and the map it was started from (when a question on one map turned into a new map) |
| `map` | The map itself ([Map format](map-format.md)) |
| `answers` | The questions asked on the map, with their answers |
| `fixes` | Where each proposed fix stands: proposed, applied or rejected |

Statuses are not stored. A map is checked against the code every time it is opened, so a map file can be committed
and shared: a teammate opening it sees it checked against their own copy of the code. Map ids are lower-case letters,
digits and `-`, from the question.

`nonio_open` lists and opens saved maps; `nonio export <id>` exports a saved container map.

## Screens

A capture is a PNG and a record of what was visible on it (labelled elements and where they are) with the image's
hash. The checker uses a capture only while the image is still the one taken, and only to mark an element whose text
is also in the box's cited code.

## Fixes

Before writing an approved fix, nonio saves the originals of the files it changes in `.nonio/fixes/<fix id>/`. Undo
puts them back, unless the files changed again after the fix. Undo is offered only while the nonio that applied the
fix is running; after that, use git.

## Other repos

A map can read more repos than the one nonio runs in (D20). Declare them in `.nonio/roots.json`, and commit it so the
team shares it:

```json
{
  "roots": [
    { "id": "web", "remote": "git@github.com:acme/shop-web.git", "path": "../shop-web" },
    { "id": "api", "remote": "git@github.com:acme/shop-api.git", "ref": "main" }
  ]
}
```

| Field | |
|---|---|
| `id` | Required: 2 to 40 lowercase letters, digits and `-`. Maps write paths in this root as `<id>:<path>` |
| `path` | A clone you already have, relative to this repo or absolute. Read as it is, like this repo; nonio never writes, fetches or checks out there |
| `remote` | What to clone when there is no `path`, into `.nonio/repos/<id>` with `nonio roots update` |
| `ref` | Only with no `path`: the branch, tag or commit to clone; the remote's default branch when absent |

Each root needs a `path` or a `remote`; at most 7 roots, so a map reads at most 8 with this repo. `.nonio/repos/` is
in `.nonio/.gitignore`. See [`nonio roots`](cli.md#nonio-roots).

When you ask for a map, the agent is told about every root it can read now, with each one's head start, and explores
them like this repo. The map lists the roots it cites (this repo first, with its folder's name as the id) and the
commit each was read at. On the page, code from another root shows its id (`api: OrderController.java`) and opens in
that root's folder. Fixes change only this repo: a fix that edits another root is refused.

## When the repo refuses writes

Some agents run MCP servers in a sandbox: Cursor's lets them write only to `/tmp`. When `.nonio/maps` can't be
written, nonio keeps maps in `/tmp/nonio/<hash of the repo's path>/maps` and tells the agent (D32). Those maps open
and are listed as usual, but they aren't in the repo, are lost on restart, and fixes can't be applied there. A Cursor
team admin can let nonio run without the sandbox under Team Settings, MCP.

## Git

nonio doesn't edit your repo's `.gitignore`. It writes its own `.nonio/.gitignore`, which leaves out `fixes/`,
`ws-modules/` and `repos/`. Commit `.nonio/maps/` and `.nonio/roots.json` to share maps with the team. `.nonio/fixes/` only matters to
the running nonio, and `.nonio/screens/` holds images that can be large; leave them out of commits unless the maps
you share use those captures.

## What nonio never reads

Secret files are never read, even through a symbolic link: `.env`, `.env.*`, `*.pem`, `*.key`, `*.p12`, `id_rsa*`,
`id_ed25519*`, `.npmrc` and `.netrc`, matched without regard to case. Files over 2 MB are not read. Paths in a map
are relative to the repo and can't climb out of it (no absolute paths, `..` or backslashes).
