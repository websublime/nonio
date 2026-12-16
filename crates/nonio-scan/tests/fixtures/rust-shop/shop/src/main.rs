mod audit;
mod notify;
mod orders;
mod status;

use orders::{Order, Repo, Service};

fn main() {
    let repo = Repo::new();
    let svc = Service::new(repo, notify::Smtp::new("localhost"));
    run(&svc);
    println!("{}", banner());
    let _ = status::current();
}

fn banner() -> &'static str {
    "shop"
}

fn run(svc: &Service) {
    let _ = svc.create(Order { id: "1".into(), total: 10 });
}
