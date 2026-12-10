---
default: patch
---

# MDX files as docs

`.mdx` files are now read as docs, like Markdown: headings are sections a box can name, links to files of the repo
are imports, and a relative link without its extension can lead to an `.mdx` page. On top of that, the page's own
`import` lines are imports of the repo files they resolve to, and what is inside an MDX comment (`{/* … */}`) is not
read. Before, an `.mdx` file was read as JavaScript: it had no sections, and an `import` in one of its code samples
counted as an import of the page.
