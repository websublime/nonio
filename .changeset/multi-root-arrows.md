---
default: minor
---

# Arrows between repos

A `request` arrow from one repo to another is now proven like one inside a repo: a request in the `from` box reaches a
route of the `to` box (a container, or a route handler) by a literal host naming one application of all the repos, or
by a path no other box or repo also routes. A path both repos route proves nothing, also for an arrow inside one repo.
`then` arrows between repos are read in each repo; `calls` and `imports` don't cross repos.
