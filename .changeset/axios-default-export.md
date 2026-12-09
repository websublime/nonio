---
default: patch
---

# `export default axios.create(...)` is a client

A file that exports an axios (or ky, ofetch) instance by default, the shape many apps copy
(`export default axios.create({ baseURL: "http://localhost:8080/api" })`), now counts as a client named `default`, so
requests made through it carry its base URL and match the routes they reach. Found measuring maps across two public
repos (bezkoder's React frontend and Spring Boot backend). Other repos in `nonio roots` and the agent's prompt are
shown as the folder they name, not as `../api`.
