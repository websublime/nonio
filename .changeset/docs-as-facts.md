---
default: patch
---

# Markdown docs as facts

The scanner now reads Markdown files (`.md`, `.markdown`): each heading is a section a box can name as its `symbol`
(`docs/guide.md#install`, named as GitHub names the anchor), and each link to a file of the repo is an import. So an
`imports` arrow from a doc to another doc, or to the code it links to, is proven by fact, and stops being confirmed
when the file is gone. On a map of a change, a section counts as changed when the text under its heading is. A path
or a name written in the text is never a link. Code samples in a doc are no longer read as code.
