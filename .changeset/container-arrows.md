---
default: minor
---

# Arrows between containers are checked against the code

A box with no `symbol` whose first cited line is in a manifest (`package.json`, `build.gradle`, `build.gradle.kts`,
`pom.xml`, `pyproject.toml`, `Dockerfile`) stands for the code under that folder; one that cites a service of a
compose file stands for that service and the folder it is built from. A `request` arrow between two such boxes is a
fact when a request in the code of one reaches a route in the code of the other (through a base variable, a gateway
or a host when those decide it), and, when the path alone decides it, no route outside the target matches it too. An
arrow to a service that only runs an image (a database) needs a URL of the source service naming it and a table read
or write in the source's code.
