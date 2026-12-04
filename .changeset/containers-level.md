---
default: minor
---

# `nonio_map` can draw a container diagram

`nonio_map` takes `level: "containers"` for questions about how the system is put together at the level of what
runs. The prompt then asks for one box per container, cited at its manifest or compose service, with `request`
arrows the checker confirms, and the map has `view: "containers"`. Without `level`, the prompt is unchanged.
