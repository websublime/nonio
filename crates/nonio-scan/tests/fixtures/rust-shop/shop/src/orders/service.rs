use std::sync::Arc;

use super::validate::validate;
use super::{Order, Repo};
use crate::audit::Log;
use crate::notify::{Mailer, Smtp};
use shop_pay as pay;
use shop_pay::Gateway;

pub struct Service {
    repo: Repo,
    mailer: Box<dyn Mailer>,
    smtp: Smtp,
    log: Arc<Log>,
    hook: fn(&Order),
}

impl Service {
    pub fn new(repo: Repo, smtp: Smtp) -> Self {
        Service { repo, mailer: Box::new(crate::notify::Sms), smtp, log: Arc::new(Log), hook }
    }

    pub fn create(&self, o: Order) -> Result<(), String> {
        validate(&o)?;
        self.repo.save(&o);
        self.record(&o);
        // A field of function type, next to the function `hook`.
        (self.hook)(&o);
        pay::charge(o.total);
        // A trait object: which `send` runs is not written here.
        self.mailer.send(&o.id);
        self.smtp.send(&o.id);
        Ok(())
    }

    fn record(&self, o: &Order) {
        self.log.record(&o.id);
    }

    // A parameter named like the crate's alias: `pay.charge` is a method of its type.
    pub fn refund(&self, pay: &Gateway, o: &Order) {
        pay.charge(-o.total);
    }

    // A local named like an imported function.
    pub fn check(&self, o: &Order) -> bool {
        let validate = |_: &Order| true;
        validate(o)
    }

    pub fn reload(&self, id: &str) -> Order {
        let r = Repo::new();
        r.find(id)
    }

    // A type parameter named like a type of the crate.
    pub fn any<Repo: Finder>(&self, r: Repo) -> Order {
        r.find("x")
    }

    // A variable bound by a pattern has no written type.
    pub fn maybe(&self, r: Option<Repo>, o: &Order) {
        if let Some(repo) = r {
            repo.save(o);
        }
    }
}

fn hook(_o: &Order) {}

pub trait Finder {
    fn find(&self, id: &str) -> Order;
}

// A type parameter of a struct named like a type of the crate.
pub struct Wrap<Repo> {
    inner: Repo,
}

impl<Repo: Finder> Wrap<Repo> {
    pub fn go(&self) -> Order {
        self.inner.find("x")
    }
}
