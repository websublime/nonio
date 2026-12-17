---
default: minor
---

# Requests sent from Go and Rust

nonio now reads the requests Go and Rust code sends: `net/http` in Go, `reqwest` and `ureq` in Rust. An arrow from
a Go or Rust function to the handler it calls, in the same repo or in another service, can be proven like the ones
from a frontend.

A request counts only when the client is the library's by what the code writes and the host of the URL is literal
text.

Reading a Rust file with `use ::krate::*;` no longer fails.
