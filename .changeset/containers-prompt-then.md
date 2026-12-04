---
default: patch
---

# Container maps draw framework connections as `then`

The container rules of `nonio_map` keep `request` for what the repo's code does (calls to another app's routes,
table reads and writes) and ask for `then` for what a framework does on its own (config server, service registry,
traces, metrics), for containers that only run someone else's image, and for a database declared outside the compose
file. An arrow from a container to a box that isn't one now says so instead of giving the reason meant for functions.
