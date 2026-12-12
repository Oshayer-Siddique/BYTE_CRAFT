use super::{ensure_running, invalid};
use sha2::{Digest, Sha256, Sha512};
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

#[derive(Clone, Copy)]
pub enum Algorithm {
    Sha256,
    Sha512,
    Blake3,
    Md5,
}

pub struct Checksum {
    pub value: String,
    pub bytes: u64,
    pub matches: Option<bool>,
}

fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        text.push(DIGITS[usize::from(byte >> 4)] as char);
        text.push(DIGITS[usize::from(byte & 15)] as char);
    }
    text
}

pub fn checksum(
    source: &Path,
    algorithm: Algorithm,
    expected: Option<&str>,
    cancelled: impl Fn() -> bool,
) -> io::Result<Checksum> {
    let length = match algorithm {
        Algorithm::Sha256 | Algorithm::Blake3 => 64,
        Algorithm::Sha512 => 128,
        Algorithm::Md5 => 32,
    };
    let expected = expected.map(str::trim);
    if expected
        .is_some_and(|value| value.len() != length || !value.bytes().all(|c| c.is_ascii_hexdigit()))
    {
        return Err(invalid(format!(
            "Enter a checksum with exactly {length} hexadecimal characters."
        )));
    }
    ensure_running(&cancelled)?;
    if !source.symlink_metadata()?.is_file() {
        return Err(invalid("Choose a regular file."));
    }
    let mut file = File::open(source)?;
    let initial = file.metadata()?;
    if !initial.is_file() {
        return Err(invalid("Choose a regular file."));
    }
    let bytes = initial.len();
    let mut read = |update: &mut dyn FnMut(&[u8])| -> io::Result<()> {
        let mut chunk = [0; 64 * 1024];
        let mut remaining = bytes;
        while remaining != 0 {
            ensure_running(&cancelled)?;
            let length = remaining.min(chunk.len() as u64) as usize;
            file.read_exact(&mut chunk[..length])?;
            update(&chunk[..length]);
            remaining -= length as u64;
        }
        if file.read(&mut chunk[..1])? != 0 || file.metadata()?.modified()? != initial.modified()? {
            return Err(invalid("The input changed while calculating its checksum."));
        }
        ensure_running(&cancelled)
    };
    let value = match algorithm {
        Algorithm::Sha256 => {
            let mut hasher = Sha256::new();
            read(&mut |bytes| hasher.update(bytes))?;
            hex(hasher.finalize().as_ref())
        }
        Algorithm::Sha512 => {
            let mut hasher = Sha512::new();
            read(&mut |bytes| hasher.update(bytes))?;
            hex(hasher.finalize().as_ref())
        }
        Algorithm::Blake3 => {
            let mut hasher = blake3::Hasher::new();
            read(&mut |bytes| {
                hasher.update(bytes);
            })?;
            hasher.finalize().to_hex().to_string()
        }
        Algorithm::Md5 => {
            let mut hasher = md5::Md5::new();
            read(&mut |bytes| hasher.update(bytes))?;
            hex(hasher.finalize().as_ref())
        }
    };
    Ok(Checksum {
        matches: expected.map(|expected| value.eq_ignore_ascii_case(expected)),
        value,
        bytes,
    })
}
