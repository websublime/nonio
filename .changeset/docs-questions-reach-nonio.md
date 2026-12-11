---
default: patch
---

# A question about the docs now reaches nonio

Asked "What do the docs say about orders and payments, and which code do they point to?", Claude Code read the docs
itself and never called nonio: the skill and the `nonio_map` tool only spoke of how the code works. Both now say
that a question about the documentation is one for nonio, with `docs: true`.
