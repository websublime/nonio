package orders

type Order struct {
	ID    string
	Total int
}

func (o Order) Valid() bool {
	return o.ID != ""
}
