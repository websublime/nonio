//! One definition per operating system: a call of `open_status` is not settled by reading.

#[cfg(unix)]
fn open_status() -> u16 {
    201
}

#[cfg(not(unix))]
fn open_status() -> u16 {
    200
}

pub fn current() -> u16 {
    open_status()
}
