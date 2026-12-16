package orders_test

import (
	"testing"

	"example.com/shop/internal/orders"
)

// An external test package in the same directory, with its own `validate`.
func validate(o orders.Order) bool { return o.Valid() }

func TestCreate(t *testing.T) {
	if !validate(orders.Order{ID: "1"}) {
		t.Fatal("invalid")
	}
	_ = orders.NewRepo()
}
