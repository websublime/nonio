---
default: patch
---

# `nonio_submit` no longer misses a job that finishes at once

`nonio_submit` started listening for the finished job only after handing the output in, so a job that finished in
between was missed and the call said nonio was still working until its wait ran out. It now listens first.
