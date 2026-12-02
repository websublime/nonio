---
default: patch
---

# Say which file couldn't be written, and how to let a sandboxed agent write

When saving a map fails, the error names the file. A refused write also says how to let an agent that runs nonio in a sandbox (Cursor can) write to the repo: add the repo to `additionalReadwritePaths` in `~/.cursor/sandbox.json`. On connecting, nonio writes the agent's client name, its profile, the repo and the working folder to its log (Cursor: Output → MCP Logs).
