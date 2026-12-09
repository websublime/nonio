---
default: patch
---

# Doc links written without the extension

A relative link in a Markdown file to a page written without its extension, as VitePress and Docusaurus sites write
them (`[options](./server-options#host)` for `server-options.md`), is now an import of that page, when only one page
can be meant: no file has the name as written, one of `<path>.md` and `<path>.markdown` exists, and no
`<path>/index.md` or `<path>/README.md` does. Links from the site's root (`/guide/api`) still prove nothing.
