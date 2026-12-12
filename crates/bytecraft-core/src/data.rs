mod checksum;
pub use checksum::{Algorithm, Checksum, checksum};

use std::io;

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn ensure_running(cancelled: &impl Fn() -> bool) -> io::Result<()> {
    if cancelled() {
        return Err(io::Error::other("The data job was cancelled."));
    }
    Ok(())
}
