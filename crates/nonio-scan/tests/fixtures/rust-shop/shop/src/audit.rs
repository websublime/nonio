pub struct Log;

impl Log {
    pub fn record(&self, line: &str) {
        save(line);
    }
}

// Decoy: a function named like orders::Repo::save.
pub fn save(_line: &str) {}

// Decoy: a function named like the method.
pub fn record(_line: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records() {
        save("x");
        let log = Log;
        log.record("y");
    }
}
