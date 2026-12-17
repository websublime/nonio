---
default: minor
---

# Go and Rust services as containers

A box of a Containers or Context map can now cite `go.mod` or `Cargo.toml`: it stands for the code under that
folder, like a `package.json` or a `pom.xml` does.

A request whose host is the name of a service in a compose file (`http://orders:8080/…`, with `orders` built from
a folder of the repo) now reaches the routes of that folder, in any language.

Two fixes: routes of Rust services now count in arrows between containers, and a function named `fetch` in Go,
Rust, Java, Kotlin or Python is no longer read as the browser's `fetch`.
