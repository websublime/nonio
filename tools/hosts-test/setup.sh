#!/bin/sh
# Makes the repo the host check asks about (docs/hosts-test.md): a copy of the `shop` fixture with two commits, the
# second adding an order cancel endpoint, so "what did the last commit change?" has one answer.
# Usage: tools/hosts-test/setup.sh [dir]   (default: ~/nonio-shop; the folder must not exist yet)
set -eu
here=$(cd "$(dirname "$0")" && pwd)
fixture="$here/../../crates/nonio-core/tests/fixtures/shop"
dest=${1:-"$HOME/nonio-shop"}
if [ -e "$dest" ]; then
  echo "$dest already exists; remove it or pass another folder" >&2
  exit 1
fi
cp -R "$fixture" "$dest"
cd "$dest"
git init -q
git add -A
git -c user.name=nonio -c user.email=nonio@example.invalid commit -q -m "Shop as it was"

svc=backend/src/main/java/com/shop/orders/OrderService.java
ctl=backend/src/main/java/com/shop/orders/OrderController.java
# Drop each file's last line (the closing brace) and append the new method and the brace.
for f in "$svc" "$ctl"; do sed '$d' "$f" > "$f.tmp" && mv "$f.tmp" "$f"; done
cat >> "$svc" <<'JAVA'

    public Order cancel(long id) {
        return find(id);
    }
}
JAVA
cat >> "$ctl" <<'JAVA'

    @PostMapping("/{id}/cancel")
    public Order cancel(@PathVariable long id) {
        return orders.cancel(id);
    }
}
JAVA
git add -A
git -c user.name=nonio -c user.email=nonio@example.invalid commit -q -m "Let an order be cancelled"
echo "Ready: $dest (two commits). Open this folder in the host you are checking."
