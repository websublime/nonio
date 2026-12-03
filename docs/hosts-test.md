# Checking nonio in each host

nonio has no end-to-end CI: the map is drawn by the host's model, and there is no API key to call one. Everything that
doesn't depend on a model (format, checker, scanner, routes, MCP with a simulated client) runs in CI. This is the
check a person runs by hand, in each host, before a release (phase 7 in the roadmap). The same five questions, on the
same repo, in every host, so a result can be compared with the last release.

Hosts: Cursor, Claude Code, Codex, GitHub Copilot CLI, VS Code with Copilot. Systems: macOS, Linux, Windows (one per
release is enough when nothing platform-specific changed).

## Before you start

1. Install nonio once, outside the host: `npm i -g @websublime/nonio@<version>`. `nonio --version` prints it. The
   plugin's launcher starts this binary and only falls back to `npx` without it.
2. Make the repo the questions are about:

   ```sh
   tools/hosts-test/setup.sh            # makes ~/nonio-shop, a copy of the `shop` fixture with two commits
   ```

   On Windows, run it from Git Bash.
3. Install the plugin in the host (the README lists the command for each) and open `~/nonio-shop` as the project.

## What to note when nonio connects

nonio writes one line when a host connects:
`nonio <version>: client "<name>" <version>, as <profile> (<asks>), repo <dir>, cwd <dir>`. It goes to stderr, which
hosts treat as the server's log, but where they show it differs and some hide it (Cursor showed it only for a server
that failed, 2026-12-02). So start the host from a terminal with `NONIO_LOG` set, and nonio adds the line to that file
too:

```sh
NONIO_LOG=~/nonio-connect.log claude      # or codex, copilot, code ~/nonio-shop, cursor ~/nonio-shop
```

(A host that is already running when you set it, or that starts servers with an environment of its own, won't pass it
on: quit the host first.)

Write down: the client name and version, the profile nonio chose, the repo and the folder it started in. For a host
nonio doesn't know yet, the profile is `your agent` (the base protocol), and the client name is what nonio needs to
give that host its own profile.

The tool list tells the profile too: Claude Code gets 8 `nonio_*` tools with `nonio_listen`; every other host gets 9,
with `nonio_ask` and `nonio_more` and without `nonio_listen`.

## The five questions

Ask each in a new chat, in these words.

| # | Kind | Ask | What a good map has |
| --- | --- | --- | --- |
| 1 | How it works | "How does the Pay button reach the backend?" | `PayButton` → `InvoiceController.pay`, the arrow confirmed |
| 2 | What changed | "What did the last commit change?" | The new cancel endpoint: `OrderController.cancel` → `OrderService.cancel` |
| 3 | Journey | "What does someone go through to see an order and pay its invoice?" | The order list or detail, then the pay button, each reaching its controller |
| 4 | Proposal | "How would we add a refund button that calls a new refund endpoint?" | Today's code as it is, with the refund button and endpoint drawn as proposed |
| 5 | Known absence | "Does the FakePay button reach the invoice controller?" | No confirmed arrow: `FakePay` posts through a local object called `axios`, not the library |

## What to record for each question

- The map opened (yes or no), and how: system browser, or the host's own browser.
- Claims confirmed and claims rejected (the map's header shows both).
- Anything wrong on the map that the checker let through. This is the number that must stay at zero.
- Whether the request came in parts (`nonio_more`), and whether any call timed out or was cut.
- Where the map was saved: `.nonio/maps` in the repo, or `/tmp/nonio` (the host's sandbox refused the repo, D32).
- For one map per host: select a box, ask about it, and note where the question goes. In Claude Code it should be the
  page's own box, answered while the session listens (`nonio_listen`). In the other hosts the page asks you to ask in
  the chat.

## Host notes

- **Claude Code** starts nonio in the project and tells it where the project is, so the agent doesn't pass `repo`.
  The page's question box and `nonio_listen` are only offered here.
- **Codex** starts nonio in the plugin's folder and doesn't say where the project is: the agent passes `repo` on
  every call, and nonio refuses a call without it. Note whether Codex's sandbox lets nonio write `.nonio/maps`.
- **Cursor** may run nonio in a sandbox that only writes to `/tmp`: maps then live in `/tmp/nonio` (D32).
- **Copilot CLI** names itself `copilot-cli` and starts nonio in the plugin's folder, like Codex, so the agent passes
  `repo` (1.0.119, 2026-12-03). How long a tool call may run and how much text a result can carry are not measured
  yet (Q07): nonio gives it the base protocol's limits.
- **VS Code with Copilot** is not measured yet: its client name is the first thing to bring back.
