package notify

type Mailer interface {
	Send(to string) error
}

type SMTP struct {
	host string
}

func NewSMTP(host string) *SMTP {
	return &SMTP{host: host}
}

func (s *SMTP) Send(to string) error {
	return dial(s.host)
}

type SMS struct{}

// Decoy: another implementation of Send.
func (s SMS) Send(to string) error {
	return nil
}

func dial(host string) error { return nil }
