---
default: patch
---

# A question that names the docs gets a docs map without the flag

In Claude Code, "What do the docs say about orders and payments, and which code do they point to?" was drawn without
`docs: true`: the docs came out as plain boxes and their links as `then` arrows, proven by text only. When the agent
leaves `docs` out and the question itself names the docs ("docs", "documentation", "README", "documented"), nonio
now gives it the docs rules and the docs head start anyway, so sections are boxes named by `symbol` and links are
`imports` the checker proves. `docs: false` in the call turns this off.
