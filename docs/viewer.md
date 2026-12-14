# The viewer

The viewer is the web page that shows a map: React, React Flow and ELK, built into the `nonio` binary and served on
`127.0.0.1` (D09). The link nonio gives carries a token (`?t=…`); the page sends it on every call, and nothing
without it reaches the server. nonio opens the page in your browser, or in the agent's built-in browser where it has
one (Codex).

## The start page

Lists the maps already made in this repo, with a box to ask for a new one. Where questions are asked in the agent's
chat (every host but Claude Code), the box says to ask there instead.

While a map is being made, the page shows the question and the steps done so far.

![The page while a map is being made in Claude Code: the question and the steps done so far](assets/viewer/nonio-loading-claude.png)

## A map

![A map of what the docs say about orders and payments: areas, checked boxes and labelled arrows, with "Every part is in the code" above](assets/viewer/nonio-graph-claude.png)

Areas hold boxes; labelled arrows connect them. Above the map, a line says what the check found, and no more than it
found:

- **✓ Every part is in the code**: every box and arrow was just checked and is really there, and every gap's search
  still finds nothing. That shows each part is real, not that the map covers everything.
- **N parts of this map don't match the code**: usually the code changed after the map was made. Those parts are
  dashed and marked `?` on the map; select one to see why.
- **N proposed changes** (or **N of M proposed changes done**), on a map with proposals.
- **Changes since `<commit>`**, on a map of a change, with how many parts were added, changed or removed.

A switcher in the top bar jumps to any other map of the repo.

How things are drawn:

| On the map | Means |
|---|---|
| Solid box or arrow | Confirmed |
| Dashed, marked `?` | Not confirmed by the check |
| Red dashed arrow | A gap: a connection that should be there and isn't |
| Green dashed arrow | A proposed fix |
| Violet | Part of a proposal: not in the code yet, or would change or go |
| Green, amber, red badges | On a map of a change: added, changed (with `+3 −1`), removed |
| Coloured paths with a key | Ways through (branches), each in its own colour |

A key explains whatever the map uses. On a map with a proposal, it switches between the code now, the code with the
change (or with each option), and both at once; on a map of a change, between versions.

**Journeys** are drawn left to right with the main path on one line and branches off it, and each screen box can
carry a small wireframe of its page. **Timelines** have one lane per party, time running left to right. **Context
and container maps** are drawn in C4 notation: each box says what it is under its name (`[Container: Spring Boot]`,
`[Database: Postgres]`, `[Person]`, `[Software System]`); on a container map a database is a cylinder and each area
is a dashed boundary; an arrow proven only by its lines is dotted; a key in the corner explains it. Their **Export
C4** button downloads the checked model as Structurizr DSL (`.dsl`) or Mermaid C4 (`.mmd`), and a confirmed box
offers the level below it: **Open its containers** on a context map, **Open its components** on a container map
([Containers and C4](containers-and-c4.md#zooming-between-levels)). Labels slide
along their arrows to stay clear of boxes; one that can't fit becomes a small `⋯` pill that shows its words when
pointed at.

**Moving around:** drag the canvas to pan and scroll to zoom, or use the buttons in the bottom-left corner: zoom in,
zoom out, show the whole map, and save the map as a picture (a PNG of the whole map at full size, whatever the
camera shows). A map with more than 12 boxes also has a small overview in the bottom-right corner;
drag in it to move, scroll on it to zoom.

## The walkthrough

The way into a map. A bubble beside the boxes each stop lights up, with the stop's text and the buttons to move on.
The button glows until you've taken it once.

![The first stop of a walkthrough: its text in a bubble, and the boxes and arrows it is about lit up](assets/viewer/nonio-walkthrough-claude.png)

## Selecting

Click a box or an arrow to select it (Shift-click adds). With the keyboard, Tab moves from box to box and then from
arrow to arrow, and Enter or Space selects the one in focus. A bubble beside it says what it is, and shows:

- what the check found, and why when it didn't confirm it;
- the code behind it: the cited lines in context, syntax-coloured, each block with a link that opens the file at that
  line in your editor (VS Code, Cursor, Windsurf or Zed; the choice is remembered). Code from another repo of a
  multi-repo map shows that repo's id (`api: OrderController.java`) and opens in that repo's folder;
- its screen, if it has one: a screenshot nonio took, an image from the repo, a wireframe of its page with its part
  marked, or a sketch of a component. Only confirmed screens are shown.

## Asking

What you select rides along with your question as chips, and so does the walkthrough stop on screen.

- **Claude Code:** type in the question box (Enter sends, Shift+Enter adds a line). The answer comes in the panel
  beside the map, a few plain sentences with the boxes it relies on lit up.
- **Every other host:** the box says to ask in the agent's chat beside the page. The page tells nonio what you
  selected, so the agent's answer is about it, and it still lights up on the map. See
  [Hosts](hosts.md#what-differs-between-hosts) for why (D10).

![A question about a selected box in Claude Code: the answer in the panel beside the map, with the code it relies on and the boxes lit up](assets/viewer/nonio-chat-claude.png)

The panel is the conversation about the map: each question, the reply, and what came with it:

- **boxes it added**, checked like the rest of the map;
- **the offer of a new map**, when the question turned out to be about another part of the app (or the map that
  already covers it);
- **a fix to approve**. A fix closes a gap or makes a requested change. You see its diff before anything is
  written, and **Reject** drops it. **Approve** writes exactly that change (only if the files haven't changed since), then the map gets the
  new connection and drops the gap. **Undo this fix** puts the files back, unless they were changed again after the
  fix. Undo ends when nonio stops; after that, use git.

The conversation and the state of each fix are saved with the map, so a reopened map still has them.

## Stopping

The Stop button ends nonio for every tab, and Undo for applied fixes with it, so it asks first. nonio also stops on
its own once no tab has been open for a while and the agent isn't working. A tab shows when nonio has stopped.

## Building the viewer

```sh
cd viewer
npm ci
npm test         # the tests read their maps through nonio's own parser and checker
npm run build    # viewer/dist, which the binary embeds
cargo run -p nonio-server --example preview   # the care-app map in the real server, no model; open the printed link
```
