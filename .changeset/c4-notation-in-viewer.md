---
default: minor
---

# Container maps are drawn in C4 notation

On a container map every box says what it is in C4 terms under its name (`[Container: Spring Boot]`,
`[Database: Postgres]`, `[Person]`), with the technology taken from the name. A database is a cylinder, an area holding
containers is a dashed software-system boundary, and an arrow proven only by its cited lines is dotted, beside solid
arrows proven by the code facts. A key in the corner (which can be hidden) explains all of it.

An outside box that cites only screens is a person, and one that cites code is an outside system. `nonio export` and
`nonio_export` follow the same rule: such a box is now a `person` in Structurizr and a `Person` in Mermaid C4.
