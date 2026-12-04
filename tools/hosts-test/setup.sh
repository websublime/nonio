#!/bin/sh
# Makes the repo the host check asks about (docs/hosts-test.md): a copy of the `shop` fixture with two commits, the
# second adding an order cancel endpoint, so "what did the last commit change?" has one answer. The fixture has what
# every check in that guide needs: Vue, React, Next and Nuxt screens, a Spring and a Kotlin backend, a Spring Cloud
# Gateway, a Java WebClient, Spring Data, and a docker-compose.yml with Postgres and Redis. This adds one HTML page,
# for screens.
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
# A page nonio_screens can list and nonio_capture can shoot with `file` (no app has to run).
cat > web/index.html <<'HTML'
<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>Shop</title></head>
<body>
  <h1>Orders</h1>
  <ul id="orders"><li>Order 7 <a href="#detail">Details</a></li></ul>
  <section id="detail">
    <h2>Invoice 7</h2>
    <button id="pay">Pay</button>
  </section>
</body>
</html>
HTML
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
