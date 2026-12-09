---
default: patch
---

# `nonio mcp` stops when the agent stops it

Stopped with SIGTERM or SIGINT while the agent kept stdin open, `nonio mcp` waited forever for the thread that reads
stdin, and the plugin's launcher waited on it: each old chat left a server behind. It now stops within a second. It
also stops when the process that started it is killed outright (checked every 2 seconds, not on Windows), and the
launcher passes SIGHUP on as well.
