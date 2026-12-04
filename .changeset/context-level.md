---
default: minor
---

# System context maps (C4 Context)

`nonio_map` takes `level: "context"` for a C4 system context diagram: the system this repo builds as one box (cited at
its root manifest or at the `services:` line of the compose file, read as all the code under that folder), the people
who use it, and the outside systems it talks to. Arrows to outside systems are confirmed from the code the same way as
on a container map. The page draws it in C4 notation with its own key, and `nonio export`, `nonio_export` and the
**Export C4** button give a Structurizr system context view or a Mermaid `C4Context` diagram.
