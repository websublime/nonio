use super::Order;

pub fn validate(o: &Order) -> Result<(), String> {
    if !o.valid() {
        return Err("invalid".into());
    }
    Ok(())
}
