# MCP tools

`nonio mcp` is an MCP server over stdio. Its tools are named `nonio_<verb>` (D29). The agent's own model does all
the reading and writing; nonio hands it work as **requests** inside tool results and checks what it hands back (D06:
no API key, no MCP sampling). The skill (`plugin/skills/nonio/SKILL.md`) tells the agent when to use nonio; the
server's instructions, written for the client that connected, tell it how (D08).

## The tools

| Tool | In which hosts | What it does |
|---|---|---|
| `nonio_map` | all | Starts a map for a question. Returns the map page's link and the first request |
| `nonio_submit` | all | Hands in the output for a request. If it can't be read, the problems come back to fix; otherwise returns the next request, if there is one |
| `nonio_fail` | all | Gives up on a request, saying why in plain words; the person sees it on the map |
| `nonio_next` | all | Gets the next request: after a channel message (Claude Code), or when a result says nonio is still working (other hosts, waiting up to the profile's limit) |
| `nonio_open` | all | Opens saved maps: one by id, or the list. Returns the maps saved in the repo |
| `nonio_screens` | all | Lists what the repo can show of its screens: pages served on this machine now, HTML files, preview setups, image files. Costs nothing |
| `nonio_export` | all | Checks a saved container or context map and returns it as a C4 model: Structurizr DSL or Mermaid C4, only what the check confirmed ([Containers and C4](containers-and-c4.md)) |
| `nonio_capture` | all | Screenshots one page (a `url` on this machine, or an HTML `file` in the repo) so it can be a box's `screen`. Returns the image, the labelled things on it, and the capture id |
| `nonio_listen` | Claude Code only | Waits in the background for the next question asked on the map page; returns with a request when the person asks |
| `nonio_ask` | every host but Claude Code | Asks about an open map with a question the person typed in the agent's chat; nonio adds what they selected on the page |
| `nonio_more` | every host but Claude Code | Reads the next part of a request that came in parts |

Claude Code sees 9 tools (with `nonio_listen`); every other host sees 10 (with `nonio_ask` and `nonio_more`).

### Arguments

| Tool | Arguments |
|---|---|
| `nonio_map` | `question` (required, up to 300 characters, the person's own words); `inventory` (`true` only for "every one of something"); `docs` (`true` only for a question about the documentation; left out, nonio sets it when the question names the docs, and `false` turns that off); `level` (`"containers"` only for how the system is put together, `"context"` only for who uses it and which outside systems it talks to); `repo` |
| `nonio_submit` | `request_id`, `output` (JSON matching the request's schema) |
| `nonio_fail` | `request_id`, `reason` |
| `nonio_next` | none |
| `nonio_open` | `map_id` (leave out for the list); `repo` |
| `nonio_screens` | `repo` |
| `nonio_capture` | `url` (a page on this machine, e.g. `http://localhost:3000/patients`) or `file` (a repo-relative `.html` file); `repo` |
| `nonio_export` | `map_id` (required, a saved container or context map); `format` (`structurizr`, the default, or `mermaid-c4`); `repo` |
| `nonio_listen` | none |
| `nonio_ask` | `question` (required, up to 2000 characters); `url` (the map page's current URL, if known) |
| `nonio_more` | `request_id`; `part` (2 for the second; leave out for the next) |

`repo` is the absolute path of the project. In Claude Code it is optional (nonio knows the project from
`CLAUDE_PROJECT_DIR`); in every other host the agent passes it on every call, since those hosts start nonio in the
plugin's folder.

### Annotations

Every tool says it is not destructive and doesn't reach outside this machine (`destructiveHint: false`,
`openWorldHint: false`); `nonio_next`, `nonio_more`, `nonio_listen`, `nonio_screens` and `nonio_export` also say they only read.
That is true: nonio writes only under `.nonio/` and talks only to 127.0.0.1. Codex uses these hints to decide whether
to ask the person before each call.

## How the work flows

1. The person asks a question; the agent calls `nonio_map`. nonio opens the map page in the browser (or returns the
   link) and gives the agent a request: what to do, a head start from the code facts, and the JSON to return.
2. The agent reads the code with its own read-only tools (read, search, list files), then calls `nonio_submit`.
3. nonio checks the map. What didn't check out comes back as a repair request (only the changes are returned); the
   result of `nonio_submit` is that next request. Up to two repair rounds; the best attempt wins.
4. The map is shown. In Claude Code the agent then calls `nonio_listen` and leaves it running in the background.

Questions about an open map follow the same loop: the explainer answers from the map and the code around its
citations, and explores the repo only when that isn't enough. Anything it adds is checked; a requested change comes
back as a fix to approve, never an edit.

### Per host

- **Claude Code** (`wake`): `nonio_map` and `nonio_submit` wait up to 90 s for the next request, so a map is made
  within one turn. `nonio_listen` runs in the background and returns when the person asks on the page; it returns on
  its own before Claude Code's 30-minute limit, and after about two hours with no question nonio stops listening. If
  work arrives while nothing listens, nonio sends a `notifications/claude/channel` message and the agent calls
  `nonio_next`.
- **Every other host** (the base protocol, D07): no call waits more than 40 s; when a result says nonio is still
  working, the agent calls `nonio_next`. A request longer than 28 000 characters comes in parts, read with
  `nonio_more` before starting. Questions are asked in the chat and come in through `nonio_ask`.

A request nobody picks up says so on the map after a while, and gives up rather than wait forever.

## Rules the server enforces

The skill and the instructions ask the agent not to edit files or run commands that change anything while working
on a nonio request. nonio doesn't rely on that for what it does itself (D25):

- it never reads secret files (`.env`, `.env.*`, `*.pem`, `*.key`, `*.p12`, `id_rsa*`, `id_ed25519*`, `.npmrc`,
  `.netrc`), even through a link;
- it writes only under `.nonio/`, except a fix the person approved on the page, which it writes only if the files
  haven't changed since, never to secrets, `.nonio/` or outside the repo, keeping the originals for undo;
- the page server listens on 127.0.0.1 only, needs the token from the page's URL on every call, and refuses requests
  whose `Host` or `Origin` isn't itself, so other sites in the browser can't drive it;
- screenshots come only from this machine (a page already served on localhost, or an HTML file in the repo), in a
  throwaway browser profile. nonio never starts the app.
