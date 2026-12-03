---
default: minor
---

# A request whose base URL comes from a variable can confirm an arrow, when only one route fits

`` fetch(`${BACKEND_HOST}/api/user`) `` and `request({ url: API_BASE_URL + "/polls" })` were not read at all. nonio
now reads the literal path after the base, behind the base's literal default when it has one
(`process.env.X || 'http://localhost:8080/api'`). Such a request confirms an arrow only when exactly one route of the
whole repo matches it.

Also read now: a wrapper that takes one object and fetches its `url` (`fetch(options.url, options)`), and literals
joined with `+`: `'/api/orders/' + id` is `/api/orders/{}`, where before it was read as `/api/orders`.
