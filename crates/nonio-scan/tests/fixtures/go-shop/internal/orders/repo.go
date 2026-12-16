package orders

import "database/sql"

type Repo struct {
	db *sql.DB
}

func NewRepo() *Repo {
	return &Repo{}
}

func (r *Repo) Save(o Order) error {
	// A vendor receiver: `Exec` and `Close` below are not the package functions of the same name.
	_, err := r.db.Exec("insert into orders (id) values (?)", o.ID)
	r.db.Close()
	return err
}

func (r *Repo) Find(id string) (Order, error) {
	return Order{ID: id}, nil
}

// Decoys: package functions named like methods of vendor types.
func Exec(q string) {}

func Close() {}
