# Command line

```
nonio mcp           run as an MCP server over stdio (your agent starts it)
nonio export <map>  check a context or container map and print it as a C4 model
nonio roots [update [<id>]]  list the other repos maps can read, or clone and fetch them
nonio --version     print the version
nonio --help        print the help
```

Maps are made by the agent's own model, through the MCP server; the command line only runs the server and exports
maps.

## `nonio mcp`

Runs nonio as an MCP server over stdio (D29). The agent starts it, usually through the plugin's launcher
([Hosts](hosts.md#the-launcher)); stdout carries the protocol, and everything nonio says goes to stderr.

| Option | Default | What it does |
|---|---|---|
| `--repo <dir>` | `CLAUDE_PROJECT_DIR` when the host sets it, else the current folder | The repo maps are about. When nonio is started in the plugin's own folder with no repo given, it asks the agent to pass `repo` on each call instead of taking the plugin for the project |
| `--port <n>` | `4317` | The page server's port on 127.0.0.1. A taken port moves to the next 10, then to any free one |

The page server starts when a tool first needs it (a map, a list of maps) and stops itself once no nonio tab has
been open for a while and the agent isn't working, or when you press Stop on the page. Ctrl+C, SIGTERM or SIGHUP
stops nonio, even while the agent keeps stdin open. On macOS and Linux nonio also stops within about 2 seconds once
the process that started it is gone (an agent killed without a word), so no server is left behind per old chat.

Started with no command and stdin not a terminal (an MCP client that forgot `mcp`), nonio says so on stderr and
exits with code 1.

## `nonio export`

```sh
nonio export <map> [--format structurizr|mermaid-c4] [--repo <dir>]
```

Checks a context or container map (`view: "context"` or `"containers"`) against the repo and prints it as Structurizr DSL (the default) or
Mermaid C4 (`mermaid-c4`, or `mermaid`). `<map>` is a path to a map file, or the id of a map in `<repo>/.nonio/maps`.
`--repo` defaults to the current folder. A saved map file (with `meta` and `map`) and a bare map both work.

Exit codes: `0` printed, `1` the map can't be read, isn't valid, isn't a context or container map, or has no confirmed box, `2`
a usage error. See [Containers and C4](containers-and-c4.md).

## `nonio roots`

```sh
nonio roots [list] [--repo <dir>]
nonio roots update [<id>] [--repo <dir>]
```

Lists the other repos declared in `<repo>/.nonio/roots.json` (D20): where each is read from, whether it is your clone
or one nonio made, and the commit checked out there. `update` clones each root declared with only a `remote` into
`.nonio/repos/<id>`, one commit deep, at its `ref` or the remote's default branch, or fetches it again; with `<id>`,
only that root. It uses your own git and credentials, and never asks for a password (a remote that needs one fails
with git's message). A root with a `path` is your clone: nonio reads it as it is and never fetches or checks out there.

Exit codes: `0` every root can be read (or was fetched), `1` `roots.json` isn't valid, a root can't be read, or a
fetch failed, `2` a usage error. See [The `.nonio/` folder](nonio-folder.md#other-repos).

## Environment variables

| Variable | Read by | What it does |
|---|---|---|
| `NONIO_HOST` | `nonio mcp` | Forces a host profile: `claude-code`, `codex`, `copilot-cli`, `cursor` or `base` ([Hosts](hosts.md#what-differs-between-hosts)) |
| `NONIO_LOG` | `nonio mcp` | A file nonio appends the line saying which agent connected to, for hosts that hide the server's log |
| `NONIO_CHROME` | `nonio mcp` | The Chrome or Chromium binary for screenshots (`nonio_capture`), instead of looking for the installed one |
| `NONIO_BIN` | the plugin's launcher | A `nonio` binary to start instead of looking on the `PATH` |
| `NONIO_PLUGIN_ROOT` | `nonio mcp` | Set by the launcher to the plugin's folder, so nonio knows that folder isn't the project. `PLUGIN_ROOT`, `CURSOR_PLUGIN_ROOT` and `CLAUDE_PLUGIN_ROOT` count too |
| `CLAUDE_PROJECT_DIR` | `nonio mcp` | Set by Claude Code: the project's folder |
