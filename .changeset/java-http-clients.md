---
default: minor
---

# Requests from Java HTTP clients reach the application their host names

Spring's `WebClient`, `RestClient` and `RestTemplate` calls are read as requests when the type is imported from
Spring and the URL is literal text with a host (`http://customers-service/owners/{id}`), including a local or field
holding literal text that nothing else assigns. The host, without its port, links the request to the one
application of the repo whose `spring.application.name` it is, and the path (behind that application's base path)
must match one of its routes. A host no application has, or a URL built from something that can change (a setter,
a call, an environment value), proves nothing.
