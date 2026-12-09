---
default: minor
---

# Maps that read your other repos

When `.nonio/roots.json` names other repos, the agent making a map is told about each one it can read, with its head
start, and writes paths there as `<id>:<path>`. nonio adds the map's `roots` (this repo first, then each repo the map
cites, with the commit it was read at). On the page, code from another repo is read there, keeps its prefix and opens
in that repo's folder. Fixes still change only this repo.
