# Checking nonio in each host

nonio has no end-to-end CI: the map is drawn by the host's model, and there is no API key to call one. Everything that
doesn't depend on a model (format, checker, scanner, routes, container arrows, export, MCP with a simulated client of
each host) runs in CI. This is the check a person runs by hand, in each host, before a release (phase 7 in the
roadmap). The same steps, on the same repo, in every host, so a result can be compared with the last release.

It covers every feature a person can reach: each MCP tool, the map levels (code, C4 context and containers, and
zooming between them), the checker's rules
(phase 10 included), `nonio export`, and the viewer (walkthrough, asking on the map, fixes, versions, journeys,
screens, the maps list, stopping). Maps across several repos (D20) are the one feature not in it yet. [Which steps cover which feature](#what-each-feature-is-checked-by) is at the end.

Hosts: Cursor, Claude Code, Codex, GitHub Copilot CLI, VS Code with Copilot. Systems: macOS, Linux, Windows (one per
release is enough when nothing platform-specific changed). Copy
[`tools/hosts-test/results.md`](../tools/hosts-test/results.md) once per host and fill it in as you go.

## Before you start

1. Install nonio once, outside the host: `npm i -g @websublime/nonio@<version>`. `nonio --version` prints it. The
   plugin's launcher starts this binary and only falls back to `npx` without it.
2. Make the repo the steps are about:

   ```sh
   tools/hosts-test/setup.sh            # makes ~/nonio-shop, a copy of the `shop` fixture with two commits
   ```

   On Windows, run it from Git Bash. The repo has Vue, React, Next and Nuxt screens, a Spring (Java) and a Kotlin
   backend, a Spring Cloud Gateway (`gw/`), a Java `WebClient`, a Spring Data repository, a `docker-compose.yml` with
   Postgres and Redis, one HTML page (`web/index.html`) and two Markdown pages (`docs/`). CI runs this script and the export step below
   (`crates/nonio-cli/tests/hosts_test.rs`), so the repo is the same in every host.
3. For the screens step, have Chrome, Chromium, Edge or Brave installed (or name one with `NONIO_CHROME`).
4. Install the plugin in the host (the README lists the command for each) and open `~/nonio-shop` as the project.
   Start each host from a fresh `setup.sh` run: the fix step changes the repo.

## A. What to note when nonio connects

nonio writes one line when a host connects:
`nonio <version>: client "<name>" <version>, as <profile> (<asks>), repo <dir>, cwd <dir>`. It goes to stderr, which
hosts treat as the server's log, but where they show it differs and some hide it (Cursor showed it only for a server
that failed, 2026-12-02). So start the host from a terminal with `NONIO_LOG` set, and nonio adds the line to that file
too:

```sh
NONIO_LOG=~/nonio-connect.log claude      # or codex, copilot, code ~/nonio-shop, cursor ~/nonio-shop
```

(A host that is already running when you set it, or that starts servers with an environment of its own, won't pass it
on: quit the host first. Codex gives servers a minimal environment, so it may not pass `NONIO_LOG` either.)

Write down: the client name and version, the profile nonio chose, the repo and the folder it started in. For a host
nonio doesn't know yet, the profile is `your agent` (the base protocol), and the client name is what nonio needs to
give that host its own profile.

The tool list tells the profile too:

| Profile | Tools |
| --- | --- |
| Claude Code | 9: `nonio_map`, `nonio_next`, `nonio_submit`, `nonio_fail`, `nonio_listen`, `nonio_screens`, `nonio_capture`, `nonio_open`, `nonio_export` |
| Every other host | 10: the same without `nonio_listen`, plus `nonio_ask` and `nonio_more` |

## B. Maps of how the code works

Ask each in a new chat, in these words. Each one is a `nonio_map` call; the agent then loops on `nonio_next` and
`nonio_submit` until the map is done (`nonio_more` when a request came in parts, `nonio_fail` if it gives up).

| # | Kind | Ask | What a good map has |
| --- | --- | --- | --- |
| 1 | How it works | "How does the Pay button reach the backend?" | `PayButton` → `InvoiceController.pay`, the arrow confirmed |
| 2 | What changed | "What did the last commit change?" | The new cancel endpoint: `OrderController.cancel` → `OrderService.cancel` |
| 3 | Journey | "What does someone go through to see an order and pay its invoice?" | The order list or detail, then the pay button, each reaching its controller |
| 4 | Proposal | "How would we add a refund button that calls a new refund endpoint?" | Today's code as it is, with the refund button and endpoint drawn as proposed |
| 5 | Known absence | "Does the FakePay button reach the invoice controller?" | No confirmed arrow: `FakePay` posts through a local object called `axios`, not the library |
| 6 | Inventory | "Show me every HTTP route in this repo." | `inventory: true` in the `nonio_map` call; one box per route, more than 12 boxes allowed (up to 40) |
| 6b | Docs | "What do the docs say about orders and payments, and which code do they point to?" | `docs: true` in the `nonio_map` call; sections of `docs/orders.md` and `docs/payments.md` as boxes named by `symbol` (`docs/orders.md#listing-orders`). Confirmed from facts (`imports`): orders → `OrderController` (the link), orders → payments (the link to `payments.md`), payments → `PayButton`. Not confirmed if drawn as `imports`: payments → `InvoiceController` (named in the text, not linked), anything → `refunds.md` (the page isn't there), any arrow from code to a doc |

## C. The checker's rules for requests (phase 10)

Each answer below is what the checker decides on this repo (the CI tests in `crates/nonio-core/tests/routes.rs` assert
the same arrows on hand-written maps). In a host, the model may draw more or fewer arrows; what matters is that every
arrow it draws gets the status in the table. An arrow marked confirmed here and drawn unconfirmed is a missed proof;
one marked unconfirmed here and shown confirmed is a wrong map, the number that must stay at zero.

| # | Rule | Ask | Confirmed | Not confirmed |
| --- | --- | --- | --- | --- |
| 7 | Spring Cloud Gateway (D37) | "How do the gateway's static page calls reach the backend?" | `gw/.../app.js` `invoices` → `InvoiceController.list` and `pay` → `InvoiceController.pay` (`/edge/billing/**`, `StripPrefix=2`, `lb://billing`, and the backend's `spring.application.name=billing`) | `ghost` → anything: `lb://ghost` names no application of the repo |
| 8 | Java HTTP client (D37) | "Which backend endpoints does the gateway's BillingClient call?" | `invoices` → `InvoiceController.list`, `pay` → `InvoiceController.pay` (host `billing`, the port doesn't matter) | `ghost` (no application named ghost); `later` (the host is in a field a setter changes, so the URL isn't literal) |
| 9 | Base in a variable, host, method (D37) | "Which backend handlers do the Remote and OrderSave components call?" | `Remote.vue` `invoices` → `InvoiceController.list` (`${API}/api/invoices`: only one route of the repo matches) | `Remote.vue` `order` (matches `OrderController.get` and the Nuxt `orders/[id].get.ts`); `OrderSave.vue` `save` → `OrderController.list` (method not literal, GET and POST have different handlers); `OrderSave.vue` request to `https://orders.example.com` (another host) |
| 10 | Spring Data tables (D36) | "What reads and writes the orders table?" | `OrderRepository` (a `JpaRepository<OrderRow, …>`, `@Table(name = "orders")`) reads and writes `orders` | Nothing else in the backend touches `orders` |

## D. The C4 levels and export

| # | Ask | What a good map has |
| --- | --- | --- |
| 11 | "How is the shop put together: which apps, services and databases are there, and how do they talk?" | `level: "containers"` in the `nonio_map` call; the page shows the containers view. Confirmed from facts: web → API, Next (stock) → API, API → Postgres (`SPRING_DATASOURCE_URL` names `db`, Spring Data writes `orders`), stock → Postgres (`DATABASE_URL`, `stock.ts` writes `stock`). Not confirmed if drawn: web → Postgres, anything → Redis (nothing names `cache`), web → Nuxt (`/api/orders/{id}` matches routes in two containers), Postgres → anything. Outside systems: API → Stripe (`PaymentClient` posts to `api.stripe.com`) and Next (stock) → Resend (`mail.ts` imports `resend`) are confirmed; web → Stripe (the call is in the backend), API → `stock` as an outside host (it is a compose service of the repo) and anything → disk through Node's `fs` are not. A connection a framework makes (not a request in the code) is drawn as `then`, not `request` |

| 11d | "Who uses the shop and which outside systems does it talk to?" | `level: "context"` in the `nonio_map` call; the page shows the context view, with **C4 system context** in the key. One box for the shop, cited at `docker-compose.yml`'s `services:` line (or a manifest at the root); the shopper as a person. Confirmed from facts: shop → Stripe (`PaymentClient` posts to `api.stripe.com`) and shop → Resend (`mail.ts` imports `resend`). The shop's own apps and databases are not boxes. Arrows with the shopper are `then` |
| 11e | On map 11d, select the shop and press **Open its containers**; on that map, select the API and press **Open its components** | Each opens a new map one level down, started from the one above (its breadcrumb leads back). The container map is like 11; the API's map stays inside `backend/`. Pressing the same button again opens the map already made instead of making another. People, Stripe and the database offer no button |

Then, in a terminal in `~/nonio-shop` (or in the repo folder that the host's maps went to, see "Where the map was
saved"), export that map with the id `nonio_open` lists or the one in the page's link:

```sh
nonio export <map-id>                        # Structurizr DSL
nonio export <map-id> --format mermaid-c4    # Mermaid C4
```

Note that each prints without errors, that only the confirmed arrows are in it, and that each opens in its tool
(paste the DSL into Structurizr, the Mermaid text into mermaid.live). This step is the same in every host, because it
runs outside it; run it once per release if time is short.

Then the same from the page and from the agent:

- On the containers map, **Export C4**, then **Structurizr** and **Mermaid**: each downloads a file (`.dsl`,
  `.mmd`) with exactly what `nonio export` printed.
- Ask the agent "Export that map as Mermaid C4": it calls `nonio_export` with the map's id and `format:
  "mermaid-c4"`, and gives back the same text.
- Map 11d exports too: **Export C4** and `nonio export <id>` give a Structurizr `systemContext` view and a Mermaid
  `C4Context` diagram with the shop as `System`, the shopper as `Person`, Stripe and Resend as `System_Ext`.
- The page draws the map in C4 notation: each box says what it is under its name (`[Container: Spring Boot]`,
  `[Database: Postgres]`, `[Person]`), the database is a cylinder, each area is a dashed boundary, and an arrow
  proven only by its lines is dotted. The key in the corner explains it.

## E. The viewer

Do these on the maps above. Where the host matters, the table says what each kind of host should do.

| # | Feature | Do | Expected |
| --- | --- | --- | --- |
| 12 | Opening | Note how each map opened | System browser, or the host's own browser where it has one (the link is in the reply) |
| 13 | Walkthrough | On map 1, open **Walkthrough** and step through it | Each stop shows its box or arrow; **Ask about this step** works like 14 |
| 14 | Asking on the map | On map 1, select a box and ask "What does this do?" | Claude Code: the page's box, answered while the session listens (`nonio_listen`); the answer lights up on the map. Other hosts: the page tells you to ask in the chat; ask there and the agent calls `nonio_ask`; the answer still lights up on the map |
| 15 | Answers that offer a map | Ask on the map "How are invoices listed?" | **Open that map**, **Make a new map for this** or **Just answer in words**; each does what it says |
| 16 | Fix | On map 5, ask "Fix FakePay so it really calls the invoice endpoint" | A proposed fix card with a diff and "nothing changed yet"; **Approve** changes the file, re-checks, and the arrow becomes a new confirmed connection; **Undo this fix** puts the file back; **Apply it again** reapplies. Under Cursor's sandbox the fix can't be applied (D32): note the message |
| 17 | Versions of the code | On map 2, switch "Which version of the code to show" | Before shows the code without `cancel`; after shows it added |
| 18 | Proposal | On map 4, switch "Which version of the proposal to show" | **Not built yet** boxes are marked; **Would go** and **Other option**, when the map has them, switch |
| 19 | Journey | On map 3 | **Ways through**, **Main path** and **Shared** show and highlight the path |
| 20 | Screens | Ask "Show the order and pay screens on a journey map" | The agent calls `nonio_screens` (lists `web/index.html`) and `nonio_capture` with `file`; the journey box shows the screenshot. Without a Chrome-like browser `nonio_screens` says so and the map uses a sketch |
| 21 | Code view | Click a box's evidence | The code opens at the cited line; the editor picker changes where code links open |
| 22 | Maps list | **All maps in this repo**, the map switcher, then **New map** with a question | Every map of this run is listed; a new map started on the page is made (Claude Code: through `nonio_listen`; other hosts: the page says to ask in the chat) |
| 23 | Saved maps from the chat | In a new chat: "Open my nonio maps" | `nonio_open` lists the saved maps and opens the list (or gives its link) |
| 24 | Conversation | Open a map's conversation | The questions and answers of steps 14 to 16 are there |
| 25 | Stopping | Press **Stop nonio** on a page, then **Keep running**; press it again and **Stop** | The first leaves it running; the second stops it, every open tab says so, maps stay saved, and the next `nonio_map` call starts it again. Closing every tab while the agent is idle also stops it after a while |

## What to record for each step

Copy [`tools/hosts-test/results.md`](../tools/hosts-test/results.md) and, for each step:

- Done, failed or skipped, and why.
- For a map: claims confirmed and claims rejected (the map's header shows both), and anything wrong on the map that
  the checker let through. That number must stay at zero.
- Whether the request came in parts (`nonio_more`), and whether any call timed out or was cut.
- Where the map was saved: `.nonio/maps` in the repo, or `/tmp/nonio` (the host's sandbox refused the repo, D32).

## Host notes

What each host is known to do, and what has been measured in it. "Measured" means a person ran it in that host; the
rest is what CI simulates or what the host's docs say.

| Host | Measured | Not measured yet |
| --- | --- | --- |
| Claude Code | Steps 1 to 5 on 0.1.5 (2026-12-03); client `claude-code`; starts nonio in the project | Steps 6 to 25 |
| GitHub Copilot CLI | Steps 1 to 5 on 0.1.5, 1.0.119 (2026-12-03); client `copilot-cli`; starts nonio in the plugin's folder | Steps 6 to 25; tool call time and result size limits (Q07) |
| Cursor | Connects (0.1.1 to 0.1.4, 2026-12-02); the sandbox writes only to `/tmp`, so maps go to `/tmp/nonio` | A full run of steps 1 to 25 on the current version |
| Codex | Install from the marketplace, client `codex-mcp-client`, start in the plugin's folder (0.173, with a stand-in server in a container, 2026-12-02) | Everything with a model: no Codex is available to run it (06). Every step is still to run |
| VS Code with Copilot | Nothing | Everything, its client name first |

- **Claude Code** starts nonio in the project and tells it where the project is, so the agent doesn't pass `repo`.
  The page's question box and `nonio_listen` are only offered here. Listening stops after about two hours with no
  question; "listen to nonio" starts it again.
- **Codex** starts nonio in the plugin's folder and doesn't say where the project is: the agent passes `repo` on
  every call, and nonio refuses a call without it. Note whether Codex asks before each tool call (nonio's tools say
  they only write under `.nonio/` and stay on this machine) and whether its sandbox lets nonio write `.nonio/maps`
  and apply a fix (step 16).
- **Cursor** may run nonio in a sandbox that only writes to `/tmp`: maps then live in `/tmp/nonio` and fixes can't be
  applied (D32). Export them with the saved file's path: `nonio export /tmp/nonio/<hash>/maps/<id>.json --repo
  ~/nonio-shop`.
- **Copilot CLI** names itself `copilot-cli` and starts nonio in the plugin's folder, like Codex, so the agent passes
  `repo` (1.0.119, 2026-12-03). How long a tool call may run and how much text a result can carry are not measured
  yet (Q07): nonio gives it the base protocol's limits.
- **VS Code with Copilot** is not measured yet: its client name is the first thing to bring back.

## What each feature is checked by

| Feature | Steps | Also in CI |
| --- | --- | --- |
| Host profile, client name, repo and folder | A | `nonio-server/tests/channel.rs`, `host.rs`; `nonio-cli/tests/mcp.rs` |
| `nonio_map`, `nonio_next`, `nonio_submit` | 1 to 11e (6b included) | `channel.rs` |
| `nonio_fail` | When the agent gives up; the page shows why | `channel.rs` |
| `nonio_more` (parts) | Any map that came in parts, chat hosts | `request.rs` |
| `nonio_ask` | 14, chat hosts | `channel.rs` (Codex) |
| `nonio_listen` | 14, 22, Claude Code | `channel.rs` (Claude Code), `stop.rs` |
| `nonio_screens`, `nonio_capture` | 20 | `nonio-server/tests/screens.rs` |
| `nonio_open` | 23 | `channel.rs` |
| Maps: how it works, changes, journey, proposal, absence | 1 to 5 | `nonio-core/tests/check.rs`, `changes.rs`, `proposals.rs` |
| Inventory (D33) | 6 | `channel.rs` |
| Docs as facts (D35): sections, links, `docs: true` | 6b | `nonio-scan/tests/docs.rs`, `nonio-core/tests/docs.rs`; `channel.rs`, `prompts.rs`, `hints.rs`; `hosts_test.rs` (the table of 6b) |
| Requests: routes, clients, wrappers | 1, 5, 9 | `routes.rs` |
| Gateway, Java HTTP clients, base in a variable, host, method (D37) | 7 to 9 | `routes.rs` |
| Spring Data tables (D36) | 10, 11 | unit tests in `nonio-scan/src/spring_data.rs`, `containers.rs` |
| Containers level and view (D36) | 11 | `containers.rs`, `channel.rs` |
| Arrows to outside systems (D36) | 11, 11d | `containers.rs` |
| Context level and view (D36) | 11d | `nonio-core/tests/export.rs`, `channel.rs`, `prompts.rs` |
| Zoom between C4 levels | 11e | `nonio-server/tests/server.rs`, `viewer/test/export.test.ts` |
| `nonio export` | D | `nonio-cli/tests/export.rs`, `hosts_test.rs` |
| Export C4 button, `nonio_export`, C4 notation | D | `nonio-server/tests/export.rs`, `channel.rs`; `viewer/test/export.test.ts`; `nonio-core/tests/export.rs` |
| Viewer | 12 to 25 | `viewer` tests (`npm test`), `nonio-server/tests/server.rs`, `fixes.rs`, `explainer.rs` |
| Maps across several repos (D20): `roots.json`, `nonio roots`, arrows between repos | Not in this check yet (it needs a second repo) | `nonio-core/tests/roots.rs`, `check.rs`, `containers.rs`; `nonio-server/tests/maker.rs`; `nonio-cli/tests/roots.rs` |
