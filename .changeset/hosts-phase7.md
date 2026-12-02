---
default: patch
---

# Claude Code and Codex get their own profile again, and every host starts nonio the same way

Claude Code and Codex now speak MCP 2026-07-28 to nonio: they skip `initialize` and say who they are in each
request. nonio only read the name from `initialize`, so both got the base protocol, and Claude Code lost
`nonio_listen` and the question box on the map. nonio now reads the name from the request as well.

Every host runs the plugin's launcher, which starts an installed `nonio` of the plugin's version before trying `npx`.
`NONIO_LOG=<file>` keeps the line saying which agent connected, for a host that hides the server's log.
`docs/hosts-test.md` is the check to run in each host before a release.
