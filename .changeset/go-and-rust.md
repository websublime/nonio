---
default: minor
---

# Maps of Go and Rust code

nonio now reads `.go` and `.rs` files: their functions, types and methods, the files they import, the calls between
them and where a program starts (`func main`, `fn main`). A map of a Go or Rust repo gets arrows the checker can
prove, as it does for TypeScript, Java, Kotlin and Python.

Calls are linked only where the code says which function is meant: through the package or module path, or through
the type written for the value. Measured against the Go type checker and rust-analyzer on public repos, no call
was linked to a wrong function. Routes and HTTP clients of Go and Rust are not read yet.
