---
default: minor
---

# Declare other repos in `.nonio/roots.json`

`.nonio/roots.json` names the other repos a map can read: a clone you already have (`path`, read as it is), or a
`remote` nonio clones one commit deep into `.nonio/repos/<id>` (gitignored) at an optional `ref`. `nonio roots` lists
them with the commit each is at, and `nonio roots update [<id>]` clones or fetches them again with your own git
credentials. Maps don't read these roots yet; that comes with the multi-root checker.
