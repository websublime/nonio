---
default: minor
---

# Multi-repo maps: boxes citing two repos, gateways between repos

Found splitting three public repos into several: a box is now checked in the repo of its symbol or first cited line,
and lines it cites in another repo (a manifest here, a compose service there) are read in that repo, instead of the
box being refused. A gateway's `lb://<name>` reaches the application of that name in any of the map's repos.
