---
default: minor
---

# Check maps that read several repos

The checker now reads every root a map names: each box, and each arrow inside one root, is checked in that root
against its own facts, and compared with that root's own `since` on a map of a change. Reasons and evidence from
another root start with its id. The roots come from `.nonio/roots.json`; a claim in a root that isn't declared or
can't be read says so, and an arrow between two roots is not proven yet.
