---
default: patch
---

# Maps that draw the docs: `docs: true` on `nonio_map`

For a question about the documentation, the agent passes `docs: true`: the map rules gain a section on drawing
Markdown sections as boxes and their links as `imports` arrows, and the head start lists each doc's sections and the
files it links to. Without the flag the prompt is unchanged. When a box names a section a doc doesn't have, the
repair round sends back the sections it has. The host check has a docs step (6b).
