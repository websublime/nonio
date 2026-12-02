---
default: patch
---

# Maps open in Cursor even though its sandbox keeps nonio out of the repo

Cursor runs MCP servers in a sandbox that lets them write only to `/tmp`, so saving a map in `.nonio/maps` failed with "Operation not permitted". When the repo refuses a map, nonio now keeps it in `/tmp/nonio/<repo>/maps`: the map opens and is listed as usual, and the agent is told it isn't in the repo, is lost on restart, and that fixes can't be applied until a Cursor team admin lets nonio run without the sandbox. Errors from writing name the file. On connecting, nonio writes the agent's client name, its profile, the repo and the working folder to its log.
