---
default: minor
---

# Export a container map from the page and from the agent

A container map's page has an **Export C4** button that downloads the checked model as Structurizr DSL (`.dsl`) or
Mermaid C4 (`.mmd`), and the new `nonio_export` tool hands the same text to the agent by the saved map's id. Both
check the map against the code first and give exactly what `nonio export` prints.
