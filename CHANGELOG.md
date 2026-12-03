## 0.1.6 (2026-12-03)

### Fixes

#### Copilot CLI gets its own profile, and nonio knows the plugin's folder in any host

Copilot CLI is recognised by the name it sends (`copilot-cli`): the map says Copilot is working, and questions are asked in its chat. Copilot starts nonio in the plugin's folder, so the plugin's launcher now tells nonio which folder that is, and nonio asks the agent for the repo instead of taking the plugin for the project.

## 0.1.5 (2026-12-02)

### Fixes

#### Claude Code and Codex get their own profile again, and every host starts nonio the same way

Claude Code and Codex now speak MCP 2026-07-28 to nonio: they skip `initialize` and say who they are in each
request. nonio only read the name from `initialize`, so both got the base protocol, and Claude Code lost
`nonio_listen` and the question box on the map. nonio now reads the name from the request as well.

Every host runs the plugin's launcher, which starts an installed `nonio` of the plugin's version before trying `npx`.
`NONIO_LOG=<file>` keeps the line saying which agent connected, for a host that hides the server's log.
`docs/hosts-test.md` is the check to run in each host before a release.

## 0.1.4 (2026-12-02)

### Features

#### Maps of every one of something

`nonio_map` takes an optional `inventory` flag for when the person asks to see every one of something (all the tables, every route, the whole schema). The map then gives each its own box, up to 40, grouped by area, instead of the usual short answer of 6 to 12 boxes. Without the flag, the prompt is the original's, unchanged.

## 0.1.3 (2026-12-02)

### Fixes

#### The Cursor plugin starts an installed nonio first

In Cursor, the plugin now runs a small launcher that starts an installed `nonio` of the plugin's version, and falls back to `npx` only without one. Cursor can run MCP servers in a sandbox where `npx` can't fetch the package; install it once with `npm i -g @websublime/nonio` and the plugin starts it there. `NONIO_BIN` names a binary to use instead.

## 0.1.2 (2026-12-02)

### Fixes

#### Maps open in Cursor even though its sandbox keeps nonio out of the repo

Cursor runs MCP servers in a sandbox that lets them write only to `/tmp`, so saving a map in `.nonio/maps` failed with "Operation not permitted". When the repo refuses a map, nonio now keeps it in `/tmp/nonio/<repo>/maps`: the map opens and is listed as usual, and the agent is told it isn't in the repo, is lost on restart, and that fixes can't be applied until a Cursor team admin lets nonio run without the sandbox. Errors from writing name the file. On connecting, nonio writes the agent's client name, its profile, the repo and the working folder to its log.

## 0.1.1 (2026-11-30)

### Fixes

#### First published release

0.1.0 was tagged but never published: its Apple silicon build asked for a macOS runner GitHub no longer has. This is
the first release on GitHub, npm and Homebrew. The plugin now also installs in Claude Code (`.claude-plugin/`), and
the repo is a marketplace that Claude Code, Codex and Copilot CLI read.

## 0.1.0 (2026-11-30)

### Breaking Changes

#### First release of nonio://

Interactive maps of how code works, checked against the code: the `nonio` binary (`nonio mcp`) with the viewer built
in, packaged as an Agent Plugin for Cursor, Claude Code, Codex and GitHub Copilot, with installers for macOS, Linux
and Windows and npm packages per platform.
