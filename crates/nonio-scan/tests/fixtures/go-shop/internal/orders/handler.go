package orders

import (
	"net/http"

	pay "example.com/shop/pkg/billing"
)

// Handler embeds the service: `h.Create` is the promoted method.
type Handler struct {
	*Service
}

func (h Handler) Post(w http.ResponseWriter, r *http.Request) {
	o := Order{ID: r.URL.Query().Get("id")}
	if err := h.Create(o); err != nil {
		http.Error(w, err.Error(), 400)
		return
	}
	// The other package named `billing`, under an alias.
	pay.Charge(o.Total)
	w.WriteHeader(openStatus())
}
