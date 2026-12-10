---
default: patch
---

# Doc links from the root of a VitePress site

In a VitePress site (a folder with `.vitepress/config.*`), a Markdown link that starts with `/` is now read from the
site's root the way VitePress routes it: `/guide/` is `guide/index.md`, `/guide/api` and `/guide/api.html` are
`guide/api.md`, and `/logo.svg` is the file in `public`. Such a link is an import the checker can prove. A config that
names `srcDir`, `rewrites` or `extends` proves nothing, and other doc sites are not read yet.
