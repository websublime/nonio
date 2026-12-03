---
default: minor
---

# Requests through a Spring Cloud Gateway reach the service it routes them to

nonio now reads Spring Boot `application.yml`, `application.yaml` and `application.properties` (and `bootstrap.*`):
the application name, the base path, and Spring Cloud Gateway routes. A request from code inside the gateway's
application (its SPA, for example) that a gateway route takes (`Path=/api/customer/**`, `StripPrefix=2`,
`uri: lb://customers-service`) goes on to the application whose `spring.application.name` is `customers-service`,
and confirms an arrow to the handler there that matches what is left of the path.

Only literal text and the default profile count. A route with a predicate other than `Path` and `Method`, a filter
that rewrites the path, two routes that both take a request, or a name that two applications share confirm nothing.
