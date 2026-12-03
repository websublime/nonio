---
default: minor
---

# nonio reads Docker Compose services and the database each application connects to

`compose.yaml` and `docker-compose.yml` are read for their services (build folder, image, environment,
`depends_on`), and `spring.datasource.url` is kept from Spring Boot configuration. A URL whose host is literally the
name of another service, in a service's environment or in the datasource of the application built from its folder
(with compose's variables filled in), links the two services. These facts are for the container view that comes
next; maps today don't change.
