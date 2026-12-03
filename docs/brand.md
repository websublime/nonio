# nonio:// brand

The `nonio://` mark is a box and a hexagon with a check, joined by an arrow: a map whose boxes and arrows a program
has checked. Files live in [`assets/brand/`](assets/brand/).

| File | Use |
|---|---|
| `nonio-logo.jpg` | Full logo with the `nonio://` wordmark, 1024 × 1024 |
| `nonio-icon.jpg` | Mark without text, 1024 × 1024 (the source of every icon below) |
| `nonio-icon-512.png` | Mark on its square, for listings and social cards |
| `nonio-icon-256.png` | Mark on a rounded tile with transparent corners (the plugin logo, `plugin/assets/logo.png`) |
| `favicon.ico` | 16, 32 and 48 px rounded tiles |
| `apple-touch-icon.png` | 180 × 180, square (iOS rounds it) |
| [`../assets/nonio-banner.jpg`](assets/nonio-banner.jpg) | README banner |

The viewer carries its own copies in `viewer/src/brand/` (favicons, apple-touch icon, and the 96 px mark in the top
bar), which Vite hashes into the build.

## Colours

| Name | Hex | Where |
|---|---|---|
| Ground | `#1a232a` | The tile behind the mark; also the viewer's `theme-color` |
| Signal cyan | `#6df6fc` | The box and the path that leaves it |
| Checked orange | `#f99f61` (glow) / `#b7562b` (deep) | The hexagon and the path that returns |

## Writing the name

Write `nonio://` for the brand and `nonio` for the binary, the crates, the npm packages and identifiers.

## Using the name and logo

The MIT license covers nonio's code. It does not grant rights to the `nonio://` name or logo. You may use them to
refer to the project (in articles, talks, or a link to it); please don't use them in a way that suggests a fork or
another product is nonio, or that websublime endorses it. Keep the mark's proportions and colours, on its own ground.
