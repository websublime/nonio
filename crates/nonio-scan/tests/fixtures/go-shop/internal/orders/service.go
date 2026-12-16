package orders

import (
	"example.com/shop/internal/audit"
	"example.com/shop/internal/billing"
	"example.com/shop/internal/notify"
)

type Service struct {
	repo   *Repo
	mailer notify.Mailer
	log    *audit.Log
	hook   func(Order)
}

func NewService(repo *Repo, mailer notify.Mailer, log *audit.Log) *Service {
	return &Service{repo: repo, mailer: mailer, log: log}
}

func (s *Service) Create(o Order) error {
	if err := validate(o); err != nil {
		return err
	}
	if err := s.repo.Save(o); err != nil {
		return err
	}
	s.record(o)
	// A field of function type, next to the package function `hook`.
	s.hook(o)
	billing.Charge(o.Total)
	return s.mailer.Send(o.ID)
}

func (s *Service) record(o Order) {
	s.log.Record("created " + o.ID)
}

// A parameter named like an imported package: `billing.Charge` here is a method of the parameter's type.
func (s *Service) Refund(billing Gateway, o Order) {
	billing.Charge(-o.Total)
}

// A local named like a package function.
func (s *Service) Check(o Order) error {
	validate := func(o Order) error { return nil }
	return validate(o)
}

func (s *Service) Audit(l *audit.Log, o Order) {
	l.Record(o.ID)
}

func (s *Service) Reload(id string) (Order, error) {
	r := NewRepo()
	return r.Find(id)
}

func hook(o Order) {}

type Gateway interface {
	Charge(amount int)
}
