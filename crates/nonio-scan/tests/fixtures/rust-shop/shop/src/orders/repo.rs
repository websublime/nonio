use super::Order;

struct Db;

impl Db {
    fn exec(&self, _query: &str) {}
}

pub struct Repo {
    db: Db,
    // A vendor type: `len` below is not a function of the repo.
    seen: Vec<String>,
}

impl Repo {
    pub fn new() -> Self {
        Repo { db: Db, seen: Vec::new() }
    }

    pub fn save(&self, o: &Order) {
        self.db.exec("insert into orders (id) values (?)");
        let _ = self.seen.len();
        let _ = o.total;
    }

    pub fn find(&self, id: &str) -> Order {
        Order { id: id.to_string(), total: 0 }
    }

    // With `Consume::take` below, `r.take()` on a `Repo` is the trait's (it takes `self`), not this one.
    pub fn take(&self) {}
}

pub trait Consume {
    fn take(self);
}

impl Consume for Repo {
    fn take(self) {}
}

pub fn consume(r: Repo) {
    r.take();
}

// Decoys: functions named like methods.
pub fn exec(_query: &str) {}

pub fn len() -> usize {
    0
}
