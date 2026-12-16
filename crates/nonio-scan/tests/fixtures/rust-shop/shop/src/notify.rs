pub trait Mailer {
    fn send(&self, to: &str);
}

pub struct Smtp {
    host: String,
}

impl Smtp {
    pub fn new(host: &str) -> Self {
        Smtp { host: host.to_string() }
    }
}

impl Mailer for Smtp {
    fn send(&self, _to: &str) {
        dial(&self.host);
    }
}

pub struct Sms;

// Decoy: another implementation of `send`.
impl Mailer for Sms {
    fn send(&self, _to: &str) {}
}

fn dial(_host: &str) {}
