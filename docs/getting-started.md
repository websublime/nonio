# Getting started

nonio has two parts you install: the `nonio` binary, a single native program with the map viewer built in, and the
plugin, which tells your agent about nonio and starts the binary as an MCP server. The plugin can fetch the binary
on its own with `npx`, but installing it once makes the start faster and independent of npm's cache and network.

## 1. Install the binary

Pick one.

**npm** (public npm, or an internal registry your npm configuration points the `@websublime` scope at):

```sh
npm i -g @websublime/nonio
nonio --version
```

The npm package carries the binary for your platform (macOS, Linux and Windows); nothing is downloaded from GitHub
and no install script runs. To match a plugin exactly, install its version: `npm i -g @websublime/nonio@0.1.6`.

**Installer from the GitHub Release** (macOS and Linux, then Windows PowerShell):

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/websublime/nonio/releases/latest/download/nonio-cli-installer.sh | sh
```

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://github.com/websublime/nonio/releases/latest/download/nonio-cli-installer.ps1 | iex"
```

The release also has the archives (`nonio-cli-<target>.tar.xz`, `.zip` on Windows) with checksums.

**From source** (Rust 1.97 or later, and Node for the viewer):

```sh
git clone https://github.com/websublime/nonio && cd nonio
(cd viewer && npm ci && npm run build)   # first, so the binary carries the viewer
cargo build --release -p nonio-cli       # target/release/nonio
```

A binary built without `viewer/dist` still runs; its pages say how to build the viewer.

## 2. Install the plugin in your agent

The repo is a plugin marketplace. In short:

| Host | Install |
|---|---|
| Claude Code | `/plugin marketplace add websublime/nonio`, then `/plugin install nonio@nonio` |
| Cursor | Import `websublime/nonio` as a team marketplace, or copy `plugin/` to `~/.cursor/plugins/local/nonio` and reload |
| Codex | `codex plugin marketplace add websublime/nonio`, then `codex plugin add nonio@nonio` |
| GitHub Copilot CLI | `copilot plugin marketplace add websublime/nonio`, then `copilot plugin install nonio@nonio` |
| VS Code (Copilot) | Add `websublime/nonio` to the `chat.plugins.marketplaces` setting and install nonio from it |

The plugin needs Node (`node` on the `PATH`). [Hosts](hosts.md) has the details per host, including Cursor's sandbox.

Without the plugin, any MCP client can run the binary directly, for example:

```sh
claude mcp add --scope user nonio -- nonio mcp
```

## 3. Ask for a map

Open your project in the agent and ask a question about how something works across files:

- "How does the Pay button reach the backend?"
- "What happens when a user signs up?"
- "What did the last commit change?"
- "How would we add a refund button that calls a new refund endpoint?"
- "How is this system put together: the apps, services and databases?"

The agent calls `nonio_map`, reads the code, and hands in a map. nonio checks it and opens it in your browser at
`http://127.0.0.1:4317/…`. Take the walkthrough first; then select boxes and arrows and ask about them
([The viewer](viewer.md)). Maps are saved in `.nonio/maps/` in the repo ([The `.nonio/` folder](nonio-folder.md)).

## When the agent has no `nonio_map` tool

The plugin is installed but the server didn't start. Check, in this order:

1. `node --version` and `npx --version` both work.
2. `nonio --version` prints the plugin's version. If not, install it (step 1), or run
   `npx -y @websublime/nonio@<version> --version` to see whether npm can fetch it.
3. `E404`, `E401` or `E403` for `@websublime/nonio` means npm can't reach the registry that holds nonio. Inside a
   company that is usually an internal registry: npm needs `@websublime:registry=<registry URL>` and a sign-in.
4. Restart the agent's MCP servers (or reload the window) and ask again.

Your agent's log for MCP servers shows what the launcher tried; lines start with `nonio launcher:`.
