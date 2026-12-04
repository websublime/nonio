# Development

## Building

Rust 1.97 or later (`rust-version` in `Cargo.toml`; `rust-toolchain.toml` uses stable with rustfmt and clippy), and
Node for the viewer and the plugin's launcher.

```sh
(cd viewer && npm ci && npm run build)   # first, so the binary carries the viewer
cargo build --release -p nonio-cli       # target/release/nonio
```

To try a local build in an agent, point the plugin's launcher at it (`NONIO_BIN=/path/to/target/release/nonio`), or
add it as an MCP server directly: `claude mcp add --scope user nonio -- /path/to/target/release/nonio mcp`.

## Layout

| Path | What |
|---|---|
| `crates/nonio-facts` | The facts contract and pure functions over facts |
| `crates/nonio-scan` | The extractors ([its README](../crates/nonio-scan/README.md) has the design choices) |
| `crates/nonio-core` | Map format, checker, readers, screens, code views, C4 export |
| `crates/nonio-server` | Host profiles, bridge, prompts, maker, explainer, fixes, store, screens, page server, MCP channel |
| `crates/nonio-cli` | The `nonio` binary |
| `viewer/` | The web page |
| `plugin/` | The Agent Plugin (manifests, skill, launcher); `.claude-plugin/` and `.cursor-plugin/` at the root are the marketplaces |
| `tools/npm-packages` | Builds the npm packages from release archives, publishes them, and smoke-tests them |
| `tools/hosts-test` | Makes the repo for the manual check in each host ([hosts-test.md](hosts-test.md)) |
| `tools/spike-vue` | The Q11 spike ([spikes/q11-vue.md](spikes/q11-vue.md)) |

## Tests

```sh
cargo test --all
(cd viewer && npm ci && npm run typecheck && npm test)
```

nonio has no end-to-end test with a model: the map is drawn by the host's model, and there is no API key to call
one. Everything that doesn't depend on a model runs in CI: the format, the checker, the scanner, routes, the MCP
channel with a simulated client, the viewer, and the plugin manifests. The check that needs a model is run by hand
in each host before a release ([hosts-test.md](hosts-test.md)).

- `crates/nonio-core/tests` run the checker on facts from `nonio-scan` against fixtures (`shop`, `care-app`) and
  assert those facts equal `tests/fixtures/recorded-facts.json`.
- `crates/nonio-core/tests/export.rs` compares the C4 export with `tests/fixtures/export/shop.dsl` and `shop.mmd`;
  `NONIO_BLESS=1` rewrites them.
- `crates/nonio-cli/tests/plugin.rs` fails when the versions in `plugin/` drift from the workspace version.
- The viewer's tests read their maps through nonio's own parser and checker (they build the `viewer-maps` example).

When porting a module from `illuminate`, port its tests first: they make no model calls, and they are the
specification (D26). What is carried over keeps the original's MIT notice in `NOTICE`.

## CI

`.github/workflows/ci.yml` runs `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (on stable clippy,
which can have lints newer than your local toolchain), `cargo test` on Linux and macOS and with the minimum Rust
(1.97), a check that no change file was released already, the viewer's typecheck, tests and build, a validation of
`plugin.json` and `mcp.json` against the Agent Plugins schemas, `knope --validate`, and a build and smoke test of
the npm packages.

## Changes and releases

Every PR that changes behaviour adds a change file: `knope document-change`, or `.changeset/<name>.md` by hand, with
`major`, `minor` or `patch`. Releases are then automatic; [RELEASING.md](../RELEASING.md) has the steps and the
secrets.

## Decisions

The decisions behind the design are numbered (D04, D16, D36, …) and referred to across the code and these pages.
The measurements behind some of them are in [spikes/](spikes/).
