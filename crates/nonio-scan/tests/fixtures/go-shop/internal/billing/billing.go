package billing

func Charge(amount int) {
	validate(amount)
}

// Decoy: the same name as orders.validate.
func validate(amount int) {}

// Decoys: the same names as orders.Repo and its methods.
type Repo struct{}

func (r *Repo) Save(amount int) error { return nil }

func (r *Repo) Find(id string) int { return 0 }
