---
default: patch
---

# Doc links and imports from the folder of a Docusaurus site

In a Docusaurus site (a folder with `docusaurus.config.*`), `@site/…` is now read as that folder, in Markdown links
and in the imports of `.mdx` files. A link from the root to a Markdown file (`/guides/intro.mdx`) is an import when
one folder between the page and the site's folder has that file, and a link from the root to another file
(`/img/logo.png`) is the file in `static`, unless the config names `staticDirectories`. URL paths (`/docs/intro`)
still prove nothing: they are routes.
