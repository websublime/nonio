//! The payments crate, used by `shop` as `shop_pay`.

pub fn charge(amount: i64) {
    validate(amount);
}

// Decoy: the same name as shop's orders::validate::validate.
fn validate(_amount: i64) {}

pub struct Gateway;

impl Gateway {
    pub fn charge(&self, amount: i64) {
        charge(amount);
    }
}

pub mod audit {
    // Decoy: the same name as shop's audit::record.
    pub fn record(_line: &str) {}
}
