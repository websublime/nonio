package billing

import (
	// A vendor package named like a directory of this repo.
	"github.com/acme/orders"
)

type Order struct{}

func (o Order) Valid() bool { return true }

// A type parameter named like a type of the package: `o.Valid()` is not Order.Valid.
func Check[Order interface{ Valid() bool }](o Order) bool {
	return o.Valid()
}

func Import() {
	_ = orders.NewRepo()
}

type node struct {
	next *node
}

func (n *node) Next() *node { return n.next }

func walk(n *node) {
	for n != nil {
		n := n.Next()
		_ = n
	}
}
