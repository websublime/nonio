---
default: minor
---

# Spring Data repositories count as table reads and writes

A Java interface that extends one of Spring Data's repositories (`JpaRepository`, `CrudRepository` and the rest,
imported from Spring) reads its entity's table, and writes it when the base has `save` and `delete`. The entity is
found by import or package, must be a JPA `@Entity` of the repo, and maps to its `@Table(name = …)` or to its name in
snake case. With these facts an arrow from a Spring application to its database container can be a fact (D36).
