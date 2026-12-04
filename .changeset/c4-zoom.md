---
default: minor
---

# Zoom between C4 levels on the page

Selecting a confirmed system on a context map offers **Open its containers**, which makes (or opens, if it was made
before) a container map of it. Selecting an app on a container map offers **Open its components**, an ordinary map of
how it works inside, kept to the code under its manifest's folder. Each opened map is started from the one it zoomed in
on, so its breadcrumb leads back up. The page's `POST /api/maps` takes `level` ("containers" or "context") for this.
