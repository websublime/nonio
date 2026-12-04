---
default: minor
---

# Arrows from a container to an outside system can be facts

On a container map, an arrow from an app to an outside system (an `external` box) is confirmed from the code: as
`request` when the outside box cites a call whose literal URL has a host outside the repo (a domain name that isn't one
of the repo's own applications or compose services), as `imports` when it cites the import of a package (Node's own
modules don't count). The cited line must be in that app's code. The container rules of `nonio_map` now ask for these
arrows instead of `then`, and the export carries them as `nonio:fact`.
