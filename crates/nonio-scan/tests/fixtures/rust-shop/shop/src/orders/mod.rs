mod repo;
mod service;
mod validate;

pub use repo::Repo;
pub use service::Service;

pub struct Order {
    pub id: String,
    pub total: i64,
}

impl Order {
    pub fn valid(&self) -> bool {
        !self.id.is_empty()
    }
}
