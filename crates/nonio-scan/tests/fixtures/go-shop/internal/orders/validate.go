package orders

import "errors"

func validate(o Order) error {
	if !o.Valid() {
		return errors.New("invalid")
	}
	return nil
}
