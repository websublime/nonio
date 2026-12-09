---
default: patch
---

# A smaller binary, and notices for the viewer's libraries

The viewer no longer ships its source maps inside the `nonio` binary: what the binary carries of the viewer went from
8.5 MB to 2.1 MB. `NOTICE` now lists the libraries bundled in the viewer with their licenses, including elkjs (Eclipse
Public License 2.0) and where its source code is.
