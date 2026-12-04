---
default: minor
---

# `nonio export` prints a container map as a C4 model

`nonio export <map> [--format structurizr|mermaid-c4] [--repo <dir>]` checks a container map (`view: "containers"`)
against the repo and prints it as Structurizr DSL (the default) or Mermaid C4. Only what the check confirmed goes in.
Each area becomes a software system holding its containers, an external box becomes a software system of its own,
a name like "API (Spring Boot)" gives the technology, and every element and relationship is tagged `nonio:fact` or
`nonio:text` by what proves it (a `text` relationship is drawn dashed). `<map>` is a map file or the id of a map in
`.nonio/maps`.
