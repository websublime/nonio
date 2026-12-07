---
default: minor
---

# Map format for several roots

A map's `roots` can now list up to eight repositories. The first is the home root; paths in any other root are written
`<id>:<path>` (ids of at least 2 characters, without `:`), and each root after the first can carry its own `since` for
`removed` claims. This version of the checker still reads only the home root, and says so on any claim that cites
another one.
