<p align="center">
  <img src="docs/assets/nonio-banner.jpg" alt="nonio://" width="100%">
</p>

# nonio://

Interactive maps of how code works, where every box and every arrow is checked against the code by a deterministic
program before it is shown. Written in Rust.

The `nonio` binary runs as an MCP server (`nonio mcp`) inside Cursor, Claude Code, Codex or GitHub Copilot, with the
map viewer built in. It draws C4 context and container maps and exports them as Structurizr DSL or Mermaid C4
(`nonio export`), and a map can read several repos at once (`.nonio/roots.json`, `nonio roots`).

<p align="center">
  <img src="docs/assets/viewer/nonio-graph-claude.png" alt="A nonio map in the viewer: areas for the docs, the shop website and the shop server, with checked boxes and labelled arrows" width="100%">
</p>

**Documentation:** [docs/](docs/README.md): [getting started](docs/getting-started.md), [hosts](docs/hosts.md),
[maps](docs/maps.md), [the checker](docs/checker.md), [the scanner](docs/scanner.md), [MCP tools](docs/mcp-tools.md),
[command line](docs/cli.md).

## Workspace

| Crate | What it holds |
|---|---|
| `nonio-facts` | The facts contract (`FileFacts`, `Extractor`), and the pure functions over facts the checker needs: settling calls, `fetch` sites, route matching, globs |
| `nonio-core` | The map format (`parse_map`), the checker (`check`), map edits, the working-tree and git readers, screens and code views, the C4 export (`export`), and the other repos a map reads (`roots`) |
| `nonio-scan` | The TS/JS extraction backend on oxc (`OxcExtractor`); see [its README](crates/nonio-scan/README.md) for its design choices |
| `nonio-server` | Host profiles (D07), the bridge that hands work to the host's model in tool results (D06), the request text and its parts, the map store in `.nonio/maps`, the output schemas and prompts, the head start, the maker, the explainer (answers on a map), fixes (proposed, applied on approval, undone), the chat reply, and the page server on 127.0.0.1 (HTTP API and WebSocket, token, Host and Origin checks, stops itself when nobody is looking), and screens: what a repo can show, and captures from the installed Chrome over the DevTools protocol (`NONIO_CHROME` names one), and the MCP channel (rmcp) with the `nonio_*` tools, shaped per host: Claude Code listens on the map, Codex and Cursor ask from the chat |
| `nonio-cli` | The `nonio` binary: `nonio mcp` runs the MCP channel over stdio, `nonio export` prints a checked C4 map, `nonio roots` lists and clones the other repos maps read, with `viewer/dist` built in (rust-embed); a build without the viewer still runs and its pages say how to build it |

The checker knows facts only through the `Extractor` trait. `nonio-scan` implements it for TS/JS and Vue on oxc, and
for Java, Kotlin and Python through the `code2graph` adapter and the field resolver (D14, D15), for Go with its
own call resolver over `code2graph`'s symbols, and for Rust with its own reader on `tree-sitter-rust` (D38).

## Viewer

`viewer/` is the web page that shows a map (React, React Flow and ELK). The page server serves its
built `dist/`.

```sh
cd viewer
npm ci
npm test         # builds the viewer-maps example: the tests read their maps through nonio's own parser and checker
npm run build
cargo run -p nonio-server --example preview   # the care-app map in the real server, no model; open the printed link
```

## Running it

```sh
(cd viewer && npm ci && npm run build)   # first, so the binary carries the viewer
cargo build --release -p nonio-cli
claude mcp add --scope user nonio -- /path/to/target/release/nonio mcp
```

`--repo <dir>` picks the repo (default: the host's project folder, else the current one); `--port <n>` the page
server's port (default 4317). `NONIO_HOST` forces a host profile (`claude-code`, `codex`, `copilot-cli`, `cursor`, `base`). `NONIO_LOG=<file>` adds the line saying which agent connected to that file, for a host that hides the server's log.

## Plugin

`plugin/` is nonio as an [Agent Plugin](https://agent-plugins.org/) (spec 1.0.0, D04): `plugin.json`, `mcp.json` and
the `nonio` skill, plus `.cursor-plugin/plugin.json` for Cursor and `.claude-plugin/plugin.json` for Claude Code. Every
host runs the same launcher, `plugin/bin/nonio-mcp.mjs` (D34), so the plugin needs Node. The launcher starts an
installed `nonio` of the plugin's version, and falls back to `npx -y @websublime/nonio@<version> mcp` only without one
(`NONIO_BIN` names a binary to use instead). npm then decides where the package comes from: the public npm registry,
or an internal one when the `@websublime` scope points there. Installing it once, `npm i -g @websublime/nonio@<version>`,
makes the start independent of npm's cache and network.

Cursor can run MCP servers in a sandbox that writes only to `/tmp` and may block the network, so `npx` can't fetch the
package there: install it first. In the sandbox nonio keeps maps in `/tmp/nonio` and can't apply fixes (D32); a Cursor
team admin can let it run without the sandbox under Team Settings, MCP.

The repo is a marketplace for each host that installs plugins from git:

| Host | Reads | Install |
| --- | --- | --- |
| Cursor | `plugin.json`, `.cursor-plugin/` (its servers override `mcp.json`) | Import this repo (or a mirror) as a team marketplace; it lists `.cursor-plugin/marketplace.json`. Locally: copy `plugin/` to `~/.cursor/plugins/local/nonio` and reload the window. |
| Claude Code | only `.claude-plugin/` (it ignores the root `plugin.json` and `mcp.json`) | `/plugin marketplace add websublime/nonio`, then `/plugin install nonio@nonio`. |
| Codex | `plugin.json`, `mcp.json` | `codex plugin marketplace add websublime/nonio` (Codex reads `.claude-plugin/marketplace.json`), then `codex plugin add nonio@nonio`. Codex starts the server in the plugin's folder, so the agent passes `repo` on each call. |
| GitHub Copilot CLI | `plugin.json`, `mcp.json` | `copilot plugin marketplace add websublime/nonio`, then `copilot plugin install nonio@nonio`. |
| VS Code (Copilot) | `plugin.json`, `mcp.json` | Add `websublime/nonio` to the `chat.plugins.marketplaces` setting and install nonio from it. |

[`docs/hosts-test.md`](docs/hosts-test.md) is the check to run in each host before a release: every MCP tool, both map levels, the checker's rules, `nonio export` and the viewer, on the repo `tools/hosts-test/setup.sh` makes.

> [!WARNING]
> **Asking on the map works only in Claude Code.** The question box on the map page needs a host that can keep a
> tool call waiting in the background and wake the session when the person asks. Today only Claude Code does
> (`nonio_listen`).
>
> - **Cursor, Codex, Copilot (CLI and VS Code):** the box is off by design (D10). The page tells you to ask in the
>   agent's chat instead, and the answer still lights up on the map.
> - **Claude Code:** the box works while the session listens. It doesn't when:
>   - nonio is older than 0.1.5: Claude Code was put on the base protocol and never listened;
>   - nobody asked on the map for about two hours: nonio stops listening on purpose, and the page says Claude Code
>     isn't listening. Say "listen to nonio" in Claude Code to start again;
>   - the session is busy (the question waits for the turn to end) or closed (nobody picks it up).

Releases are built by `dist` from a `v*` tag (`dist-workspace.toml`, `.github/workflows/release.yml`): a GitHub
Release with archives for macOS, Linux and Windows, and shell and PowerShell installers. The npm
packages are built from those archives by [`tools/npm-packages`](tools/npm-packages/README.md): one per platform with
the binary inside, so `npx` needs no download from GitHub and no install script, from public npm or an internal
registry.

How a release is made, and the secrets it needs: [RELEASING.md](RELEASING.md).

The versions in `plugin/` follow the workspace version; `cargo test -p nonio-cli --test plugin` fails when they drift.

## Tests

```sh
cargo test
```

The tests in `crates/nonio-core/tests` run the checker on facts from `nonio-scan` and assert that those equal the
recorded facts in `crates/nonio-core/tests/fixtures/recorded-facts.json`.

## Brand

The logo, icons and colours are in [docs/brand.md](docs/brand.md).

## License

MIT. Some parts carry third-party MIT copyright notices; see [NOTICE](NOTICE).
