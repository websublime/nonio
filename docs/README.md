# nonio:// documentation

nonio draws interactive maps of how code works. The coding agent you already use (Claude Code, Cursor, Codex or
GitHub Copilot) reads the code and writes the map; a deterministic program, the checker, tests every box and arrow
against the code before the map is shown. nonio needs no API key: it uses the model of the agent it runs in.

## Using nonio

| Page | What it covers |
|---|---|
| [Getting started](getting-started.md) | Installing the binary and the plugin, and asking for a first map |
| [Hosts](hosts.md) | Cursor, Claude Code, Codex, Copilot CLI and VS Code: how each installs nonio and what differs between them |
| [Maps](maps.md) | What a map can show: flows, journeys, timelines, system context, containers, every one of something, proposals, changes, gaps, several repos |
| [The viewer](viewer.md) | The map page in the browser: walkthrough, selecting, asking, fixes, the code behind a box |
| [Containers and C4](containers-and-c4.md) | Context and container maps, drawn in C4 notation, zoomed level to level, and exported to Structurizr DSL or Mermaid C4 |
| [The `.nonio/` folder](nonio-folder.md) | What nonio writes in your repo, what it never reads, sharing maps, and the other repos a map can read (`roots.json`) |

## Reference

| Page | What it covers |
|---|---|
| [Command line](cli.md) | `nonio mcp`, `nonio export`, `nonio roots`, options and environment variables |
| [MCP tools](mcp-tools.md) | The `nonio_*` tools the agent calls, and the protocol behind them |
| [The checker](checker.md) | How each claim is checked, `fact` versus `text`, and what confirmed means |
| [The scanner](scanner.md) | The code facts: languages, routes, HTTP clients, tables, configuration |
| [Map format](map-format.md) | The JSON the agent writes and the checker reads |
| [How it works](how-it-works.md) | The pieces (agent, MCP channel, page server, checker, scanner) and how a map is made |

## Working on nonio

| Page | What it covers |
|---|---|
| [Development](development.md) | Building, testing and the layout of the workspace |
| [Checking nonio in each host](hosts-test.md) | The manual check run in each host before a release |
| [Releasing](../RELEASING.md) | How a release is made, and the secrets it needs |
| [Brand](brand.md) | The `nonio://` logo, icons and colours |
| [Spikes](spikes/) | Measurements behind past decisions (Q10 `code2graph`, Q11 Vue, Q18 maps of supplied data) |

These pages describe nonio as it is on `main`. Where a behaviour depends on a host and has not been measured yet,
the page says so.
