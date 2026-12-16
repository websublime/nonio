# How it works

```
 person ──question──▶ agent (Claude Code, Cursor, Codex, Copilot)
                        │  reads the code with its own tools
                        │  MCP over stdio: nonio_map, nonio_submit, …
                        ▼
                    nonio mcp ──────────────── one process ───────────────┐
                    │ MCP channel (rmcp): tools shaped per host           │
                    │ bridge: hands requests to the agent in tool results │
                    │ maker, explainer, fixes                             │
                    │ checker  ◀── code facts ── scanner (oxc, code2graph)│
                    │ store: .nonio/maps                                  │
                    │ page server on 127.0.0.1 (HTTP + WebSocket, token)  │
                    └───────────────────────────┬─────────────────────────┘
                                                ▼
                                     viewer in the browser
```

## The idea

A diagram drawn by a model can be wrong in ways that look right. nonio keeps the model for what it is good at
(reading code, choosing what matters, explaining it) and puts a deterministic program between the model and the
person: every box and arrow cites the code, and the checker tests each citation and each connection against facts
extracted from the code before anything is shown. A connection resolved only by a name is never proof (D16).

nonio uses the model of the agent it runs in, on the person's own sign-in: no API key and no MCP sampling (D06). It
hands the model work in tool results, and the model hands results back with `nonio_submit`.

## The pieces

| Crate | What it holds |
|---|---|
| `nonio-facts` | The facts contract (`FileFacts`, `Extractor`, D12) and pure functions over facts: settling calls, request sites, route matching, gateway routes, compose links, globs |
| `nonio-scan` | The extractors: TS/JS and Vue on oxc, Java, Kotlin and Python through `code2graph` with nonio's adapter and resolver, Go and Rust with nonio's own call resolvers, Spring routes, HTTP clients and Spring Data, Spring and compose configuration ([The scanner](scanner.md)) |
| `nonio-core` | The map format (`parse_map`), the checker (`check`), map edits, the working-tree and git readers, screens, code views, and the C4 export ([The checker](checker.md)) |
| `nonio-server` | Host profiles, the bridge, prompts and output schemas, the head start, the maker, the explainer, fixes, the map store, screens and captures, the page server, and the MCP channel with the `nonio_*` tools |
| `nonio-cli` | The `nonio` binary: `nonio mcp` and `nonio export`, with `viewer/dist` built in |
| `viewer/` | The web page (React, React Flow, ELK) |
| `plugin/` | The Agent Plugin: manifests, the skill, and the launcher |

## Making a map

1. **The question.** The agent calls `nonio_map` with the person's words. nonio picks the prompt for it (the usual
   map, or the rules for `inventory`, `docs` or `level: "containers"` and `level: "context"`) and opens the page, which shows progress.
2. **The head start.** A quick deterministic scan says what the facts already know: ways in, routes, which requests
   hit which routes, which tables are written; for a change, which files and functions differ from the commit.
3. **The draft.** The request reaches the agent in a tool result. Its model explores the repo with read-only tools
   and returns the map as JSON matching the request's schema.
4. **The check.** `parse_map` validates the shape; the checker tests every claim. What didn't check out goes back to
   the model with the reasons, which returns only the changes. Up to two repair rounds; the best attempt wins, and
   nothing unconfirmed is hidden.
5. **The map.** Saved in `.nonio/maps/`, drawn in the viewer with its status.

## Answering on a map

The explainer answers in up to two steps: first from the map and the code around its citations, with no tools; if
that isn't enough, by exploring the repo. Anything it adds must pass the checker or it isn't drawn. A requested
change comes back as a fix proposal, validated by nonio, and written only after the person approves it on the page.

How the question reaches the agent depends on the host: in Claude Code a `nonio_listen` call waiting in the
background returns with it; elsewhere the person asks in the chat and the agent calls `nonio_ask` (D10).

## Hosts

nonio keeps a profile of capabilities per host and puts an unknown client on the base protocol (D07): short calls,
carrying on with `nonio_next`, questions in the chat, long requests in parts. A known host's profile is an upgrade:
Claude Code can wake the session from the page, wait longer per call, and take requests in one piece. See
[Hosts](hosts.md).

## Safety

- The checker reads, never writes. The server writes only under `.nonio/`, plus a fix the person approved, and
  enforces that itself rather than asking the agent (D25).
- Secret files are never read, even through a link.
- The page server binds to 127.0.0.1, needs the page's token on every call, refuses foreign `Host` and `Origin`
  headers, and stops itself when nobody is looking.
- Screenshots come only from this machine, in a throwaway browser profile; nonio never starts the app.
- nonio doesn't check for updates against npm or anywhere else.

## Where this comes from

nonio is inspired by [`illuminate`](https://github.com/johnz4021/illuminate) (MIT, Copyright 2026 johnz4021). The map
format, the prompts and some logic and tests were carried over and carry its notice in [`NOTICE`](../NOTICE); the
rest is websublime's. nonio is a project of its own and diverges wherever there is a reason: a Rust binary, a facts
contract, more languages and frameworks, host profiles, C4 context and container maps, and maps across several repos.
