---
default: patch
---

# Static HTML pages as docs

An `.html` or `.htm` page is now read as a doc, like a Markdown file: each heading (`<h1>` to `<h6>`) is a section a
box can name, by the heading's `id` when it has one and else by the anchor made from its text, and a relative `href`
or `src` to a file of the repo (a page, an image, a stylesheet, a script) is an import the checker can prove. A map
drawn with `docs: true` lists these pages with the docs. Only static pages are read: a file with template syntax in it
(`{{`, `{%`, `<%`, `<?php`) gives nothing, and neither does a URL from the site's root (`/guide/`), a page with
`<base href>`, or a link to a folder.
