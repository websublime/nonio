---
default: patch
---

# A request to another host, or with a method built at runtime, no longer confirms an arrow

nonio kept only the path of a URL, so `fetch('https://api.stripe.com/v1/charges')` could confirm an arrow to a route of
the repo with the path `/v1/charges`. The host is now kept, and a request to any host other than loopback
(`localhost`, `127.0.0.1`) matches no route of the repo.

A request whose options are not literal text (`request(url, jsonRequest('POST', body))`, `fetch(url, opts)`,
`{ ...opts }`) was read as `GET`, which could confirm an arrow to the `GET` handler for what is really a `PUT`. Its
method is now unknown: it matches a route only when every route on that path, of any method, has the same handler.
