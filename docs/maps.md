# Maps

A map answers one question about the code. It is made of **areas** (parts of the app), **boxes** inside them,
labelled **arrows** between boxes, **gaps** (a connection that should be there and isn't), and a **walkthrough**
that tells the answer stop by stop. Every box and arrow cites the code that backs it, and the checker tests each
citation before the map is shown ([The checker](checker.md)). What the check doesn't confirm is shown as such, never
as fact.

The agent picks the kind of map from the question; you don't have to name it. This page lists what a map can be.
The JSON behind it is in [Map format](map-format.md).

## A flow (the usual map)

"How does the Pay button reach the backend?", "What happens when a user signs up?". A short answer of 6 to 12 boxes
in a few areas, with the steps in order. Boxes are of these kinds:

| Kind | For |
|---|---|
| `entry` | A way in: where the flow starts (a page, a route handler, a command) |
| `step` | A function or piece of code along the way |
| `store` | Where data is kept: a table, a queue, a cache |
| `external` | Something outside: a payment provider, an email service; on a container map also a person |
| `job` | Scheduled or background work |

Arrows are of these kinds:

| Kind | Claims | Can be proven from code facts |
|---|---|---|
| `calls` | One function calls another | yes, when both boxes name a function (`symbol`) |
| `request` | An HTTP request reaches a route (`fetch` → controller) | yes |
| `imports` | One file imports another | yes |
| `then` | Happens next, in a way no fact can show (an event, a timer, a person) | no: proven by its cited lines alone |

## Ways through (branches)

When the answer has more than one way through and the difference matters (two ways in that meet later, an error or
cancel path, options of a change being compared), boxes and arrows on only one of them carry a `branch` name. The
viewer gives each branch its own colour and a key. At most 5 branches.

## A journey (what a person sees and does)

"What does someone go through to see an order and pay its invoice?". `view: "journey"` draws a user flow, left to
right, with no code on the boxes (the code is one click away). Boxes are `screen` (what the person looks at),
`action` (what they do) or `choice` (where they pick a way forward, each arrow out of it one option). Areas are the
stages as the person lives them. One main path runs in a straight line, branches leave it. Each screen box can show a
wireframe of its page with its own part marked (see [Screens](#screens)). Where the journey stops short (a button
that leads nowhere), the map records a gap.

## A timeline (parties taking turns)

"How does login through Google work?". `view: "timeline"` is for two or more parties handing off to each other,
back and forth, where the order is the point: a protocol, a login through an outside service, a payment and its
webhook. Each area is a lane (one party), and time runs left to right.

## Containers (how the system is put together)

"How is this system put together?". `view: "containers"` is a C4 container diagram: one box per thing that runs on
its own (a web app, an API, a worker, a database), cited at its manifest or compose service, with `request` arrows
the checker confirms from requests, routes, configuration and table access. Up to 20 containers. The agent asks for
it with `level: "containers"` on `nonio_map`. A container map can be exported to Structurizr DSL or Mermaid C4. See
[Containers and C4](containers-and-c4.md).

## The system in its context

"Who uses this system and which outside systems does it talk to?". `view: "context"` is a C4 system context
diagram: the system as one box, the people who use it, and the outside systems it talks to (a payment provider, an
email service), up to 12 boxes. An arrow to an outside system is a fact when the code calls its literal host or
imports its SDK. The agent asks for it with `level: "context"` on `nonio_map`. On the page, the system box opens its
container map, and a container opens a map of how it works inside. See [Containers and C4](containers-and-c4.md).

## Every one of something (inventory)

"Show me all the tables", "every route". The agent passes `inventory: true` to `nonio_map`, and the map gives each
one its own box, up to 40, grouped by area, instead of the usual short answer (D33). Without the flag, the map
rules are the original's.

## The docs next to the code

"What do the docs say about payments, and which code do they point to?", "How do the pages of the guide link to each
other?". The agent passes `docs: true` to `nonio_map`; when it leaves the flag out and the
question itself names the docs ("docs", "documentation", "README", "documented"), nonio takes it as set. Sections of Markdown files and of static HTML pages become boxes (`symbol`
`docs/guide.md#install`, the anchor as GitHub writes it, or the heading's `id` in an HTML page), and a link from a doc to another doc or to a code file is an
`imports` arrow the checker confirms from the link itself (D35). So a doc that links to a file that is gone shows as
an unconfirmed arrow, and on a map of a change a section shows as changed when its text is.

Only links are facts. A path or a function named in the text, a link to a website, and two pages being about the
same thing are drawn as `then`, proven by their text. Without the flag the map rules are the original's; the agent
can still cite a line of a doc as evidence. See [The scanner](scanner.md#docs).

## A proposal (how a change would look)

"How would we add a refund button that calls a new refund endpoint?". The map draws the code as it is, with the
change on top: boxes and arrows marked `proposed` as an addition, a change or a removal, each with a note. An
addition cites no code; it names the `symbol` and the arrow `kind` it would have. The viewer can show the code now,
with the change, or both.

nonio works out from the code which proposals are done, every time the map is shown: an addition is done once the
code has it, a change or removal once its cited code is gone. So after the change is built, reopen the map to see it
carried out. When asked to compare ways of making a change, each option is a branch.

## A change (what a commit or task did)

"What did the last commit change?", "What did you just change?". The map sets `since` to the commit to compare with
(`HEAD` for uncommitted work, `HEAD~1` for the last commit, or a branch or commit). The agent draws the code as it is
now; nonio works out from the two versions which boxes and arrows are **new** or **different** (with a `+3 −1` diff
badge). Only code that was deleted is marked by the agent (`removed`), citing the lines as they were; the checker
checks it was there at that commit and is gone now. A key on the map shows which version is drawn.

## Gaps (known absences)

A gap is a claim that something is missing: a step that should lead to the next and doesn't (an event nothing
listens for, a job nothing starts). It is drawn as a red dashed arrow between the two boxes it should connect. It
carries a search (`pattern`, optional `regex` and `paths` globs) and the number of matches the agent found; the
checker runs the search again and confirms the gap only when the count is the same and at least one file was
searched. Most maps have no gaps.

## The walkthrough

Every map has a tour: stops with a title, two or three plain sentences, the boxes, arrows and gaps they light up,
and terms that need defining. It points only at things the agent is confident in, and the check marks a stop that
mentions a claim it didn't confirm (`mentions-unconfirmed`).

## Screens

A box can show what the person sees there:

| Screen | What it is | Checked by |
|---|---|---|
| `capture` | A screenshot nonio took of a page served on this machine, or of an HTML file in the repo (`nonio_capture`) | The capture's record in `.nonio/screens/` and its image hash; the marked element must be on the capture and its text in the box's cited code |
| `image` | An image file in the repo | The file is an image in the repo, and the box's cited code names it |
| `sketch` | A rough drawing of one component's visible parts (headings, buttons, fields, links, text, images) | Every element's text is in the sketch's markup file (except elements marked as proposed) |
| `wireframe` | One of the map's `pages`, with the box's region and element marked | Each region's file is the page's file or one it imports; every element's text is in that file; the box cites the page's code |

Captures run in the installed Chrome, headless, in a throwaway profile, so pages behind a login show their login
page. nonio never starts your app to take one. Only confirmed screens are drawn.

## Questions on a map

Once a map is open you can ask about it: a box, an arrow, a selection, a walkthrough stop. The answer is a few
sentences beside the map, with the boxes it relies on lit up. The agent may add boxes it found (checked like the rest),
offer a new map when the question is about another part of the app, or propose a fix for a gap, which nonio applies
only after you approve it. See [The viewer](viewer.md).

## Across several repos

A map can read the other repos declared in `.nonio/roots.json` (D20), up to 8 with the repo nonio runs in: a
frontend in one repo calling an API in another, or a container map of a system split across repos. The agent is
told about every repo it can read and explores them like this one; code from another repo carries its id
(`api:src/orders/OrderController.java`). A request from one repo to a route in another is checked like one inside a
repo; calls and imports don't cross repos. Fixes change only the repo nonio runs in. See
[The `.nonio/` folder](nonio-folder.md#other-repos) and [Several roots](checker.md#several-roots).

## Limits

- A question is at most 300 characters.
- A map reads at most 8 repos: the one nonio runs in and 7 declared in `.nonio/roots.json`.
