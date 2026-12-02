---
default: patch
---

# The Cursor plugin starts an installed nonio first

In Cursor, the plugin now runs a small launcher that starts an installed `nonio` of the plugin's version, and falls back to `npx` only without one. Cursor can run MCP servers in a sandbox where `npx` can't fetch the package; install it once with `npm i -g @websublime/nonio` and the plugin starts it there. `NONIO_BIN` names a binary to use instead.
