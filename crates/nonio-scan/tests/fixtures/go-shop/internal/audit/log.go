package audit

type Log struct {
	lines []string
}

func (l *Log) Record(line string) {
	l.lines = append(l.lines, line)
	Save(l)
}

// Decoy: a function named like orders.Repo.Save.
func Save(l *Log) {}

// Decoy: a top-level function named like the method.
func Record(line string) {}
