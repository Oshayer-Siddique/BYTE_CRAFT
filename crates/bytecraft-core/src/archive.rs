mod edit;
pub use edit::{ZipChange, edit_zip};
mod batch;
pub use batch::{BatchItem, MAX_BATCH_ARCHIVES, extract_batch};
mod reader;
use crate::output::StagedOutput;
use flate2::{Compression, write::GzEncoder};
pub use reader::{
    ArchiveEntry, ArchiveReport, EntryPreview, extract_archive, inspect_archive, preview_entry,
};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

pub const MAX_ARCHIVE_ENTRIES: usize = 4096;
const MAX_SOURCE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Clone, Copy)]
pub enum ArchiveFormat {
    Zip,
    Tar,
    TarGz,
    TarBz2,
    TarXz,
    TarZst,
    SevenZip,
}

impl ArchiveFormat {
    pub fn suffix(self) -> &'static str {
        match self {
            Self::Zip => "zip",
            Self::Tar => "tar",
            Self::TarGz => "tar.gz",
            Self::TarBz2 => "tar.bz2",
            Self::TarXz => "tar.xz",
            Self::TarZst => "tar.zst",
            Self::SevenZip => "7z",
        }
    }
}

pub struct CreatedArchive {
    pub path: PathBuf,
    pub entries: usize,
    pub input_bytes: u64,
    pub output_bytes: u64,
}

struct Source {
    path: PathBuf,
    name: String,
    size: u64,
    directory: bool,
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

fn ensure_running(cancelled: &impl Fn() -> bool) -> io::Result<()> {
    if cancelled() {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Archive job cancelled.",
        ));
    }
    Ok(())
}

fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Reparse points include junctions as well as ordinary symbolic links.
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.is_symlink()
    }
}

fn portable_name(path: &Path) -> io::Result<&str> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| invalid("An input name cannot be stored as UTF-8."))?;
    check_component(name)?;
    Ok(name)
}

fn check_component(name: &str) -> io::Result<()> {
    let basename = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let reserved = matches!(
        basename.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        basename.strip_prefix(prefix).is_some_and(|number| {
            matches!(
                number,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    if name.is_empty()
        || name.len() > 255
        || name.ends_with(['.', ' '])
        || name
            .chars()
            .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
        || reserved
    {
        return Err(invalid(format!(
            "The name {name} cannot be stored safely on Windows and Linux."
        )));
    }
    Ok(())
}

fn collect_sources(
    paths: &[PathBuf],
    cancelled: &impl Fn() -> bool,
) -> io::Result<(Vec<Source>, u64)> {
    if paths.len() > MAX_ARCHIVE_ENTRIES {
        return Err(invalid("Choose between 1 and 4,096 files or folders."));
    }
    let mut pending: Vec<_> = paths
        .iter()
        .rev()
        .map(|path| (path.clone(), String::new(), 0))
        .collect();
    let mut sources = Vec::new();
    let mut names = HashSet::new();
    let mut bytes = 0;
    while let Some((path, parent, depth)) = pending.pop() {
        ensure_running(cancelled)?;
        if sources.len() == MAX_ARCHIVE_ENTRIES || depth > 32 {
            return Err(invalid(
                "Archives support up to 4,096 entries and 32 levels of folders.",
            ));
        }
        let name = format!("{parent}{}", portable_name(&path)?);
        if !names.insert(name.to_lowercase()) {
            return Err(invalid(format!(
                "Two inputs have the same archive path: {name}"
            )));
        }
        let metadata = fs::symlink_metadata(&path)?;
        if is_link(&metadata) || !(metadata.is_file() || metadata.is_dir()) {
            return Err(invalid(format!(
                "Only regular files and folders are supported: {name}"
            )));
        }
        let directory = metadata.is_dir();
        let size = if directory { 0 } else { metadata.len() };
        if size > MAX_SOURCE_BYTES - bytes {
            return Err(invalid("Archive inputs exceed the 2 GiB total size limit."));
        }
        bytes += size;
        if directory {
            let mut children = Vec::new();
            for item in fs::read_dir(&path)? {
                ensure_running(cancelled)?;
                if sources.len() + pending.len() + children.len() + 1 >= MAX_ARCHIVE_ENTRIES {
                    return Err(invalid("Archives support up to 4,096 entries."));
                }
                children.push(item?.path());
            }
            children.sort_unstable();
            pending.extend(
                children
                    .into_iter()
                    .rev()
                    .map(|child| (child, format!("{name}/"), depth + 1)),
            );
        }
        sources.push(Source {
            path,
            name,
            size,
            directory,
        });
    }
    Ok((sources, bytes))
}

impl Source {
    fn reader(&self) -> io::Result<BufReader<File>> {
        let metadata = fs::symlink_metadata(&self.path)?;
        if is_link(&metadata) || !metadata.is_file() || metadata.len() != self.size {
            return Err(invalid(format!(
                "An input changed during archive creation: {}",
                self.name
            )));
        }
        let file = File::open(&self.path)?;
        if !file.metadata()?.is_file() || file.metadata()?.len() != self.size {
            return Err(invalid(format!(
                "An input changed during archive creation: {}",
                self.name
            )));
        }
        Ok(BufReader::new(file))
    }
}

struct Cancellable<'a, R, F> {
    input: R,
    cancelled: &'a F,
}

impl<R: Read, F: Fn() -> bool> Read for Cancellable<'_, R, F> {
    fn read(&mut self, data: &mut [u8]) -> io::Result<usize> {
        // Read::read_exact and io::copy retry Interrupted. A cancelled read must terminate.
        if (self.cancelled)() {
            return Err(io::Error::other("Archive job cancelled."));
        }
        let limit = data.len().min(64 * 1024);
        self.input.read(&mut data[..limit])
    }
}

fn write_tar<W: Write>(
    output: W,
    sources: &[Source],
    cancelled: &impl Fn() -> bool,
) -> io::Result<W> {
    let mut archive = tar::Builder::new(output);
    for source in sources {
        ensure_running(cancelled)?;
        let mut header = tar::Header::new_gnu();
        header.set_size(source.size);
        if source.directory {
            header.set_entry_type(tar::EntryType::Directory);
            header.set_mode(0o755);
            archive.append_data(&mut header, &source.name, io::empty())?;
        } else {
            header.set_entry_type(tar::EntryType::Regular);
            header.set_mode(0o644);
            let reader = Cancellable {
                input: source.reader()?.take(source.size),
                cancelled,
            };
            archive.append_data(&mut header, &source.name, reader)?;
        }
    }
    archive.into_inner()
}

fn verify_entry(
    mut entry: impl Read,
    source: &Source,
    cancelled: &impl Fn() -> bool,
) -> io::Result<()> {
    let mut input = source.reader()?;
    let mut expected = [0; 32 * 1024];
    let mut actual = [0; 32 * 1024];
    let mut remaining = source.size;
    while remaining > 0 {
        ensure_running(cancelled)?;
        let length = remaining.min(expected.len() as u64) as usize;
        input.read_exact(&mut expected[..length])?;
        entry.read_exact(&mut actual[..length])?;
        if expected[..length] != actual[..length] {
            return Err(invalid(format!(
                "Archive verification failed for {}",
                source.name
            )));
        }
        remaining -= length as u64;
    }
    if entry.read(&mut actual[..1])? != 0 || input.read(&mut expected[..1])? != 0 {
        return Err(invalid(format!(
            "Unexpected archive entry size for {}",
            source.name
        )));
    }
    Ok(())
}

fn verify_tar<R: Read>(
    input: R,
    sources: &[Source],
    cancelled: &impl Fn() -> bool,
) -> io::Result<R> {
    let mut archive = tar::Archive::new(input);
    let mut entries = archive.entries()?;
    for source in sources {
        ensure_running(cancelled)?;
        let entry = entries
            .next()
            .transpose()?
            .ok_or_else(|| invalid("A TAR entry is missing."))?;
        let kind = entry.header().entry_type();
        if entry.path_bytes().as_ref() != source.name.as_bytes()
            || entry.size() != source.size
            || if source.directory {
                !kind.is_dir()
            } else {
                !kind.is_file()
            }
        {
            return Err(invalid("The saved TAR entry does not match its source."));
        }
        if !source.directory {
            verify_entry(entry, source, cancelled)?;
        }
    }
    if entries.next().is_some() {
        return Err(invalid("Unexpected TAR entry."));
    }
    Ok(archive.into_inner())
}

pub fn convert_archive(
    source: &Path,
    destination: &Path,
    format: ArchiveFormat,
    password: Option<&str>,
    cancelled: impl Fn() -> bool,
) -> io::Result<CreatedArchive> {
    let parent = destination
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let workspace = tempfile::Builder::new()
        .prefix(".bytecraft-convert-")
        .tempdir_in(parent)?;
    let unpacked = workspace.path().join("contents");
    let extraction = extract_archive(source, &unpacked, password, &cancelled)?;
    let mut paths: Vec<_> = fs::read_dir(&unpacked)?
        .map(|item| item.map(|entry| entry.path()))
        .collect::<io::Result<_>>()?;
    paths.sort_unstable();
    let mut result = create_archive_from_paths(&paths, destination, format, None, &cancelled)?;
    result.input_bytes = extraction.input_bytes;
    Ok(result)
}

pub fn create_archive(
    paths: &[PathBuf],
    destination: &Path,
    format: ArchiveFormat,
    cancelled: impl Fn() -> bool,
) -> io::Result<CreatedArchive> {
    if paths.is_empty() {
        return Err(invalid("Choose files or folders to archive."));
    }
    create_archive_from_paths(paths, destination, format, None, cancelled)
}

pub fn create_protected_archive(
    paths: &[PathBuf],
    destination: &Path,
    format: ArchiveFormat,
    password: &str,
    cancelled: impl Fn() -> bool,
) -> io::Result<CreatedArchive> {
    if paths.is_empty() || !(8..=256).contains(&password.chars().count()) {
        return Err(invalid(
            "Choose files and a password containing 8 to 256 characters.",
        ));
    }
    if !matches!(format, ArchiveFormat::Zip | ArchiveFormat::SevenZip) {
        return Err(invalid("Choose ZIP or 7Z for AES-256 encryption."));
    }
    create_archive_from_paths(paths, destination, format, Some(password), cancelled)
}

fn create_archive_from_paths(
    paths: &[PathBuf],
    destination: &Path,
    format: ArchiveFormat,
    password: Option<&str>,
    cancelled: impl Fn() -> bool,
) -> io::Result<CreatedArchive> {
    let suffix = format!(".{}", format.suffix());
    if !destination
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.to_ascii_lowercase().ends_with(&suffix))
    {
        return Err(invalid(format!(
            "Choose an output name ending in {suffix}."
        )));
    }
    let (sources, input_bytes) = collect_sources(paths, &cancelled)?;
    let staged = StagedOutput::new(destination)?;
    let output = BufWriter::new(File::create(staged.path())?);
    match format {
        ArchiveFormat::Zip => {
            let mut archive = ZipWriter::new(output);
            let options =
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            for source in &sources {
                ensure_running(&cancelled)?;
                if source.directory {
                    archive.add_directory(format!("{}/", source.name), options)?;
                } else {
                    let options = match password {
                        Some(password) => {
                            options.with_aes_encryption(zip::AesMode::Aes256, password)
                        }
                        None => options,
                    };
                    archive.start_file(&source.name, options)?;
                    let mut reader = Cancellable {
                        input: source.reader()?.take(source.size),
                        cancelled: &cancelled,
                    };
                    if io::copy(&mut reader, &mut archive)? != source.size {
                        return Err(invalid("A source file changed during archive creation."));
                    }
                }
            }
            archive.finish()?.flush()?;
        }
        ArchiveFormat::SevenZip => {
            use sevenz_rust2::{ArchiveEntry, ArchiveWriter};
            let mut archive = ArchiveWriter::new(output).map_err(io::Error::other)?;
            if let Some(password) = password {
                use sevenz_rust2::{EncoderMethod, Password, encoder_options::AesEncoderOptions};
                archive.set_content_methods(vec![
                    AesEncoderOptions::new(Password::new(password)).into(),
                    EncoderMethod::LZMA2.into(),
                ]);
            }
            for source in &sources {
                ensure_running(&cancelled)?;
                if source.directory {
                    archive
                        .push_archive_entry(
                            ArchiveEntry::new_directory(&source.name),
                            None::<io::Empty>,
                        )
                        .map_err(io::Error::other)?;
                } else {
                    let reader = Cancellable {
                        input: source.reader()?.take(source.size),
                        cancelled: &cancelled,
                    };
                    archive
                        .push_archive_entry(ArchiveEntry::new_file(&source.name), Some(reader))
                        .map_err(io::Error::other)?;
                }
            }
            archive.finish()?.flush()?;
        }
        ArchiveFormat::Tar => write_tar(output, &sources, &cancelled)?.flush()?,
        ArchiveFormat::TarGz => write_tar(
            GzEncoder::new(output, Compression::default()),
            &sources,
            &cancelled,
        )?
        .finish()?
        .flush()?,
        ArchiveFormat::TarBz2 => write_tar(
            bzip2::write::BzEncoder::new(output, bzip2::Compression::default()),
            &sources,
            &cancelled,
        )?
        .finish()?
        .flush()?,
        ArchiveFormat::TarXz => {
            write_tar(xz2::write::XzEncoder::new(output, 3), &sources, &cancelled)?
                .finish()?
                .flush()?
        }
        ArchiveFormat::TarZst => write_tar(
            zstd::stream::write::Encoder::new(output, 3)?,
            &sources,
            &cancelled,
        )?
        .finish()?
        .flush()?,
    }
    let (path, output_bytes) = staged.validate_and_publish(|candidate| {
        let file = File::open(candidate)?;
        let bytes = file.metadata()?.len();
        let input = BufReader::new(file);
        match format {
            ArchiveFormat::Zip => {
                let mut archive = ZipArchive::new(input)?;
                if archive.len() != sources.len() {
                    return Err(invalid(
                        "The saved ZIP entry count does not match its inputs.",
                    ));
                }
                for (index, source) in sources.iter().enumerate() {
                    ensure_running(&cancelled)?;
                    let entry = archive.by_index_with_options(
                        index,
                        zip::ZipReadOptions::new().password(password.map(str::as_bytes)),
                    )?;
                    if !source.directory && entry.encrypted() != password.is_some() {
                        return Err(invalid(
                            "The saved ZIP does not match the requested encryption.",
                        ));
                    }
                    if entry.name()?.trim_end_matches('/') != source.name
                        || entry.is_dir() != source.directory
                        || entry.size() != source.size
                    {
                        return Err(invalid("The saved ZIP entry does not match its source."));
                    }
                    if !source.directory {
                        verify_entry(entry, source, &cancelled)?;
                    }
                }
            }
            ArchiveFormat::SevenZip => {
                let mut expected: std::collections::HashMap<_, _> = sources
                    .iter()
                    .map(|source| (source.name.as_str(), source))
                    .collect();
                reader::seven_entries(
                    input,
                    true,
                    password,
                    &mut |entry, contents| {
                        let source = expected
                            .remove(entry.path.as_str())
                            .ok_or_else(|| invalid("Unexpected 7Z entry."))?;
                        if entry.bytes != Some(source.size)
                            || entry.directory != source.directory
                            || !source.directory
                                && source.size > 0
                                && entry.encrypted != password.is_some()
                        {
                            return Err(invalid("The 7Z entry does not match its source."));
                        }
                        if let Some(contents) = contents {
                            verify_entry(contents, source, &cancelled)?;
                        }
                        Ok(())
                    },
                    &cancelled,
                )?;
                if !expected.is_empty() {
                    return Err(invalid("Missing archive entries."));
                }
            }
            ArchiveFormat::Tar => {
                verify_tar(input, &sources, &cancelled)?;
            }
            format => {
                let codec = match format {
                    ArchiveFormat::TarGz => reader::Codec::Gzip,
                    ArchiveFormat::TarBz2 => reader::Codec::Bzip2,
                    ArchiveFormat::TarXz => reader::Codec::Xz,
                    ArchiveFormat::TarZst => reader::Codec::Zstd,
                    _ => unreachable!(),
                };
                let decoder = verify_tar(codec.decode(input)?, &sources, &cancelled)?;
                let mut padding = Vec::new();
                decoder.take(1024).read_to_end(&mut padding)?;
                if padding.len() > 512 || padding.iter().any(|byte| *byte != 0) {
                    return Err(invalid(
                        "Unexpected data at the end of the compressed TAR stream.",
                    ));
                }
            }
        }
        ensure_running(&cancelled)?;
        Ok(bytes)
    })?;
    Ok(CreatedArchive {
        path,
        entries: sources.len(),
        input_bytes,
        output_bytes,
    })
}
