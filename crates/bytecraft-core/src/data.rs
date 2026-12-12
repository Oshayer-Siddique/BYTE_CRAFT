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

mod structured;
mod table;
pub use structured::{StructuredFormat, convert_structured};
mod value;
pub use table::{TableFormat, TableOptions, convert_table};

use crate::output::StagedOutput;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const MAX_INPUT: u64 = 16 * 1024 * 1024;
const MAX_OUTPUT: u64 = 32 * 1024 * 1024;

pub struct Conversion {
    pub path: PathBuf,
    pub bytes: u64,
    pub note: Option<&'static str>,
}

#[derive(Default)]
struct OutputBuffer(Vec<u8>);

impl Write for OutputBuffer {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if data.len() as u64 > MAX_OUTPUT - self.0.len() as u64 {
            return Err(invalid(
                "The converted file exceeds the 32 MiB output limit.",
            ));
        }
        self.0.write(data)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn read_text(path: &Path, limit: u64, cancelled: &impl Fn() -> bool) -> io::Result<String> {
    let metadata = path.symlink_metadata()?;
    if !metadata.is_file() || metadata.len() > limit {
        return Err(invalid(format!(
            "Choose a regular UTF-8 file up to {} MiB.",
            limit / (1024 * 1024)
        )));
    }
    let file = File::open(path)?;
    let mut file = file.take(limit + 1);
    let mut data = Vec::new();
    let mut chunk = [0; 64 * 1024];
    loop {
        ensure_running(cancelled)?;
        let read = file.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        data.extend_from_slice(&chunk[..read]);
    }
    if data.len() as u64 > limit {
        return Err(invalid("The file exceeds the size limit."));
    }
    let text = String::from_utf8(data).map_err(|_| invalid("Data Studio requires UTF-8 input."))?;
    let mut text = text;
    if text.starts_with('\u{feff}') {
        text.drain(..3);
    }
    Ok(text)
}

fn publish(
    destination: &Path,
    extension: &str,
    output: &[u8],
    note: Option<&'static str>,
    verify: impl FnOnce(&str) -> io::Result<()>,
    cancelled: &impl Fn() -> bool,
) -> io::Result<Conversion> {
    if !destination
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
    {
        return Err(invalid(format!(
            "Choose a filename ending in .{extension}."
        )));
    }
    if output.len() as u64 > MAX_OUTPUT {
        return Err(invalid(
            "The converted file exceeds the 32 MiB output limit.",
        ));
    }
    let staged = StagedOutput::new(destination)?;
    let mut file = File::create(staged.path())?;
    for chunk in output.chunks(64 * 1024) {
        ensure_running(cancelled)?;
        file.write_all(chunk)?;
    }
    file.flush()?;
    drop(file);
    let (path, bytes) = staged.validate_and_publish(|candidate| {
        verify(&read_text(candidate, MAX_OUTPUT, cancelled)?)?;
        ensure_running(cancelled)?;
        Ok::<_, io::Error>(output.len() as u64)
    })?;
    Ok(Conversion { path, bytes, note })
}
