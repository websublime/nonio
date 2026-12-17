---
default: minor
---

# Routes of Go services

nonio now reads the routes a Go service registers with `net/http`, gin, echo, chi, fiber and gorilla/mux, so an
arrow from a frontend or another service to a Go handler can be proven like any other request.

A route counts only when its whole path is written in the code: nonio follows groups, mounted routers and routers
passed between functions, and leaves out any route whose prefix comes from a variable.
