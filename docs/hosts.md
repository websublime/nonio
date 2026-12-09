# Hosts

nonio runs inside a coding agent (the host). The host's model reads the code and writes the map; nonio hands it the
work in tool results and checks what comes back (D06). Every host gets the same plugin and the same skill; what
differs between hosts comes from nonio's server, which knows which client it is talking to (D07, D08).

## Installing

| Host | Reads | Install |
| --- | --- | --- |
| Cursor | `plugin.json`, `.cursor-plugin/` (its servers override `mcp.json`) | Import this repo (or a mirror) as a team marketplace; it lists `.cursor-plugin/marketplace.json`. Locally: copy `plugin/` to `~/.cursor/plugins/local/nonio` and reload the window. |
| Claude Code | only `.claude-plugin/` (it ignores the root `plugin.json` and `mcp.json`) | `/plugin marketplace add websublime/nonio`, then `/plugin install nonio@nonio`. |
| Codex | `plugin.json`, `mcp.json` | `codex plugin marketplace add websublime/nonio` (Codex reads `.claude-plugin/marketplace.json`), then `codex plugin add nonio@nonio`. |
| GitHub Copilot CLI | `plugin.json`, `mcp.json` | `copilot plugin marketplace add websublime/nonio`, then `copilot plugin install nonio@nonio`. |
| VS Code (Copilot) | `plugin.json`, `mcp.json` | Add `websublime/nonio` to the `chat.plugins.marketplaces` setting and install nonio from it. |

The plugin (`plugin/`) follows [Agent Plugins](https://agent-plugins.org/) spec 1.0.0: `plugin.json`, `mcp.json`, the
`nonio` skill (`skills/nonio/SKILL.md`), and `.cursor-plugin/plugin.json` and `.claude-plugin/plugin.json` for the
hosts that read their own manifest (D04).

### The launcher

Every host starts the same launcher, `plugin/bin/nonio-mcp.mjs`, with Node (D34). It:

1. runs `NONIO_BIN` if set, else the first `nonio` on the `PATH` (or next to `node`) whose `--version` is the
   plugin's version;
2. falls back to `npx -y @websublime/nonio@<version> mcp` only when there is none;
3. sets `NONIO_PLUGIN_ROOT` to the plugin's folder, so nonio never takes the plugin for your project;
4. passes SIGINT, SIGTERM and SIGHUP on to nonio, so stopping the server in the host stops nonio too.

npm decides where the package comes from: public npm, or an internal registry when the `@websublime` scope points
there. Installing nonio once (`npm i -g @websublime/nonio@<version>`) avoids `npx` altogether.

## What differs between hosts

| | Claude Code | Codex | Copilot CLI | Cursor | VS Code (Copilot) and unknown clients |
|---|---|---|---|---|---|
| Recognised by | client name `claude-code` | `codex-mcp-client` | `copilot-cli` | only with `NONIO_HOST=cursor` | the base protocol |
| Ask on the map page | yes (`nonio_listen`) | no: ask in the chat | no: ask in the chat | no: ask in the chat | no: ask in the chat |
| Tools | 9, with `nonio_listen` | 10, with `nonio_ask` and `nonio_more` | 10 | 10 | 10 |
| Where the project is | `CLAUDE_PROJECT_DIR`; `repo` is optional | the agent passes `repo` on every call | the agent passes `repo` | the agent passes `repo` | the agent passes `repo` |
| How long a call waits | 90 s | 40 s | 40 s | 40 s | 40 s |
| Long requests | in one result | in parts of 28 000 characters (`nonio_more`) | in parts | in parts | in parts |
| Where the map opens | system browser | Codex's built-in browser when it has one, else the link | system browser | system browser | system browser |

A client nonio doesn't recognise gets the base protocol (D07): short calls, carrying on with `nonio_next`, questions
asked in the chat, long requests in parts. It works in every host; a known host's profile is an upgrade.
`NONIO_HOST` forces a profile: `claude-code`, `codex`, `copilot-cli`, `cursor` or `base`.

What each value rests on is in `crates/nonio-server/src/host.rs`. Cursor's and Copilot CLI's timeouts and output
limits are not measured yet (Q06, Q07), so they keep the base protocol's values. VS Code with Copilot is not measured
yet: its client name is the first thing to bring back.

> [!WARNING]
> **Asking on the map works only in Claude Code.** The question box on the map page needs a host that can keep a
> tool call waiting in the background and wake the session when the person asks. Today only Claude Code does
> (`nonio_listen`).
>
> - **Cursor, Codex, Copilot (CLI and VS Code):** the box is off by design (D10). The page tells you to ask in the
>   agent's chat instead, and the answer still lights up on the map. The page tells nonio what you selected, so the
>   question in the chat is about it.
> - **Claude Code:** the box works while the session listens. It doesn't when:
>   - nonio is older than 0.1.5;
>   - nobody asked on the map for about two hours: nonio stops listening on purpose, and the page says Claude Code
>     isn't listening. Say "listen to nonio" in Claude Code to start again;
>   - the session is busy (the question waits for the turn to end) or closed (nobody picks it up).

## Host notes

**Claude Code** starts nonio in the project and sets `CLAUDE_PROJECT_DIR`, so the agent doesn't pass `repo`. After a
map is ready it keeps one `nonio_listen` call running in the background; a question on the page returns it with work
to do.

**Codex** starts a plugin's server in the plugin's folder and doesn't say where the project is: the agent passes
`repo` on every call, and nonio refuses a call without it. Codex asks before each MCP tool call unless the tool says
it only reads, or neither destroys anything nor reaches outside the machine; nonio's tools say so, since they write
only under `.nonio/` and talk only to this machine.

**Copilot CLI** names itself `copilot-cli` and, like Codex, starts nonio in the plugin's folder, so the agent passes
`repo`.

**Cursor** can run MCP servers in a sandbox that writes only to `/tmp` and may block the network:

- `npx` can't fetch the package there, so install nonio first (`npm i -g @websublime/nonio@<version>`).
- Saving to `.nonio/maps` is refused, so nonio keeps maps in `/tmp/nonio/<hash of the repo>/maps` and tells the
  agent (D32). Those maps open and are listed as usual, but they aren't in the repo, are lost on restart, and fixes
  can't be applied.
- A Cursor team admin can let nonio run without the sandbox under Team Settings, MCP.

## Seeing which host nonio took you for

When a host connects, nonio writes one line to stderr:

```
nonio <version>: client "<name>" <version>, as <profile> (<asks>), repo <dir>, cwd <dir>
```

Hosts show stderr as the server's log, but some hide it. Start the host from a terminal with `NONIO_LOG=<file>` and
nonio appends the line to that file too:

```sh
NONIO_LOG=~/nonio-connect.log claude      # or codex, copilot, cursor ~/project, code ~/project
```

A host already running when you set it won't pass it on: quit it first. [Checking nonio in each host](hosts-test.md)
is the full check run in each host before a release.
