---
default: minor
---

# Routes of Rust services

nonio now reads the routes of axum and actix-web services, so an arrow from a frontend or another service to a
Rust handler can be proven like any other request.

Routes are read from the app that is served, down through `nest`, `merge`, scopes, resources and config functions.
A route counts only when its whole path is written in the code.
