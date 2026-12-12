use super::*;
use crate::output::StagedDirectory;
use std::io::Seek;
use zip::{read::Config, unstable::read::ZipIterable};

const MAX_TAR_METADATA: u64 = 16 * 1024;
const MAX_DECODER_MEMORY: u64 = 64 * 1024 * 1024;

pub struct ArchiveEntry {
    pub path: String,
    pub directory: bool,
    pub bytes: Option<u64>,
    pub compressed_bytes: Option<u64>,
    pub modified: Option<String>,
    pub method: String,
    pub encrypted: bool,
}

pub struct ArchiveReport {
    pub format: &'static str,
    pub input_bytes: u64,
    pub entries: Vec<ArchiveEntry>,
}

#[derive(Clone, Copy)]
pub(super) enum Codec {
    Gzip,
    Bzip2,
    Xz,
    Zstd,
}

impl Codec {
    fn label(self) -> &'static str {
        match self {
            Self::Gzip => "GZIP",
            Self::Bzip2 => "BZIP2",
            Self::Xz => "XZ",
            Self::Zstd => "Zstandard",
        }
    }

    pub(super) fn decode(self, input: impl Read + 'static) -> io::Result<Box<dyn Read>> {
        Ok(match self {
            Self::Gzip => Box::new(flate2::read::MultiGzDecoder::new(input)),
            Self::Bzip2 => Box::new(bzip2::read::MultiBzDecoder::new(input)),
            Self::Xz => Box::new(xz2::read::XzDecoder::new_stream(
                input,
                xz2::stream::Stream::new_stream_decoder(
                    MAX_DECODER_MEMORY,
                    xz2::stream::CONCATENATED,
                )?,
            )),
            Self::Zstd => {
                let mut decoder = zstd::stream::read::Decoder::new(input)?;
                decoder.window_log_max(26)?;
                Box::new(decoder)
            }
        })
    }
}

pub(super) fn checked_path(path: &str, directory: bool) -> io::Result<String> {
    let path = path.strip_prefix("./").unwrap_or(path);
    let path = if directory {
        path.strip_suffix('/').unwrap_or(path)
    } else {
        path
    };
    if path.len() > 4096 || path.split('/').count() > 33 {
        return Err(invalid(
            "An archive path exceeds the length or folder depth limit.",
        ));
    }
    for component in path.split('/') {
        check_component(component)?;
    }
    Ok(path.into())
}

fn copy_data(
    input: &mut dyn Read,
    output: &mut dyn Write,
    limit: u64,
    cancelled: &impl Fn() -> bool,
) -> io::Result<u64> {
    let input = Cancellable { input, cancelled };
    let mut bounded = input.take(limit + 1);
    // Write at most the budget. Read once more to detect excess and force checksum validation.
    let copied = io::copy(&mut bounded.by_ref().take(limit), output)?;
    if bounded.read(&mut [0])? != 0 {
        return Err(invalid(
            "The archive exceeds its declared size or the 2 GiB extraction limit.",
        ));
    }
    Ok(copied)
}

fn zip_entries(
    mut input: BufReader<File>,
    read_data: bool,
    password: Option<&str>,
    visit: &mut impl FnMut(ArchiveEntry, Option<&mut dyn Read>) -> io::Result<()>,
    cancelled: &impl Fn() -> bool,
) -> io::Result<()> {
    let preflight = ZipIterable::try_new(&mut input, Config::default())?;
    if preflight.len() > MAX_ARCHIVE_ENTRIES {
        return Err(invalid("Archives support at most 4,096 entries."));
    }
    input.rewind()?;
    let mut archive = ZipArchive::new(input)?;
    if archive.has_duplicate_names() || archive.has_overlapping_entries()? {
        return Err(invalid(
            "The ZIP contains duplicate or overlapping entries.",
        ));
    }
    for i in 0..archive.len() {
        ensure_running(cancelled)?;
        let info = archive.by_index_data(i)?;
        let mode = info.unix_mode().unwrap_or_default() & 0o170000;
        if info.is_symlink() || !matches!(mode, 0 | 0o100000 | 0o040000) {
            return Err(invalid("The ZIP contains a link or special file."));
        }
        let directory = info.is_dir();
        let metadata = ArchiveEntry {
            path: checked_path(&info.name()?, directory)?,
            directory,
            bytes: Some(info.size()),
            compressed_bytes: Some(info.compressed_size()),
            modified: info.last_modified().map(|value| value.to_string()),
            method: format!("{:?}", info.compression()),
            encrypted: info.encrypted(),
        };
        if read_data && !directory {
            let mut entry = archive.by_index_with_options(
                i,
                zip::ZipReadOptions::new()
                    .password(password.map(str::as_bytes))
                    .enforce_header_consistency(true),
            )?;
            visit(metadata, Some(&mut entry))?;
        } else {
            if directory && metadata.bytes != Some(0) {
                return Err(invalid("A ZIP folder contains unexpected data."));
            }
            visit(metadata, None)?;
        }
    }
    Ok(())
}

fn tar_entries(
    input: impl Read,
    method: &str,
    visit: &mut impl FnMut(ArchiveEntry, Option<&mut dyn Read>) -> io::Result<()>,
    cancelled: &impl Fn() -> bool,
) -> io::Result<()> {
    let input = Cancellable { input, cancelled };
    let mut archive = tar::Archive::new(input);
    let mut long_name = None;
    let mut total = 0u64;
    for (index, item) in archive.entries()?.raw(true).enumerate() {
        ensure_running(cancelled)?;
        if index >= MAX_ARCHIVE_ENTRIES * 2 {
            return Err(invalid("The TAR contains too many headers."));
        }
        let mut entry = item?;
        let kind = entry.header().entry_type();
        if kind.is_gnu_longname()
            || kind.is_pax_local_extensions()
            || kind.is_pax_global_extensions()
        {
            if entry.size() > MAX_TAR_METADATA {
                return Err(invalid("TAR metadata exceeds the size limit."));
            }
            if kind.is_gnu_longname() {
                let mut name = Vec::new();
                entry.read_to_end(&mut name)?;
                long_name = Some(
                    String::from_utf8(name)
                        .map_err(io::Error::other)?
                        .trim_end_matches('\0')
                        .to_owned(),
                );
            } else {
                let Some(extensions) = entry.pax_extensions()? else {
                    continue;
                };
                for extension in extensions {
                    let extension = extension?;
                    let key = extension.key_bytes();
                    if key.starts_with(b"GNU.sparse")
                        || matches!(key, b"size" | b"linkpath")
                        || (kind.is_pax_global_extensions() && key == b"path")
                    {
                        return Err(invalid("The TAR contains unsupported extended metadata."));
                    }
                    if key == b"path" {
                        long_name = Some(extension.value().map_err(io::Error::other)?.to_owned());
                    }
                }
            }
            continue;
        }
        let directory = kind.is_dir();
        if !directory && !kind.is_file() || directory && entry.size() != 0 {
            return Err(invalid("The TAR contains a link or special file."));
        }
        total = total
            .checked_add(entry.size())
            .filter(|n| *n <= MAX_SOURCE_BYTES)
            .ok_or_else(|| invalid("The TAR exceeds the 2 GiB expansion limit."))?;
        let name = match long_name.take() {
            Some(name) => name,
            None => std::str::from_utf8(&entry.path_bytes())
                .map_err(io::Error::other)?
                .to_owned(),
        };
        if directory && matches!(name.as_str(), "." | "./") {
            continue;
        }
        let metadata = ArchiveEntry {
            path: checked_path(&name, directory)?,
            directory,
            bytes: Some(entry.size()),
            compressed_bytes: None,
            modified: entry
                .header()
                .mtime()
                .ok()
                .filter(|n| *n != 0)
                .map(|n| format!("unix:{n}")),
            method: method.to_owned(),
            encrypted: false,
        };
        visit(metadata, if directory { None } else { Some(&mut entry) })?;
    }
    if long_name.is_some() {
        return Err(invalid("An extended TAR header has no matching entry."));
    }
    // Drive compressed readers through the footer and bound trailing TAR padding.
    let mut input = archive.into_inner();
    let mut padding = Vec::new();
    input
        .by_ref()
        .take(64 * 1024 + 1)
        .read_to_end(&mut padding)?;
    if padding.len() > 64 * 1024 || padding.iter().any(|byte| *byte != 0) {
        return Err(invalid("Unexpected data after the TAR end marker."));
    }
    Ok(())
}

pub(super) fn seven_entries(
    input: impl Read + Seek,
    read_data: bool,
    password: Option<&str>,
    visit: &mut impl FnMut(ArchiveEntry, Option<&mut dyn Read>) -> io::Result<()>,
    cancelled: &impl Fn() -> bool,
) -> io::Result<()> {
    use sevenz_rust2::{ArchiveReader, EncoderMethod, Password};
    let mut archive = ArchiveReader::new_with_memory_limit(
        input,
        password.map(Password::new).unwrap_or_default(),
        (MAX_DECODER_MEMORY / 1024) as usize,
    )
    .map_err(io::Error::other)?;
    let metadata = archive.archive();
    if metadata.files.len() > MAX_ARCHIVE_ENTRIES {
        return Err(invalid("Archives support at most 4,096 entries."));
    }
    let mut expanded = 0u64;
    for block in &metadata.blocks {
        expanded = expanded
            .checked_add(block.get_unpack_size())
            .filter(|bytes| *bytes <= MAX_SOURCE_BYTES)
            .ok_or_else(|| invalid("The 7Z archive exceeds the 2 GiB expansion limit."))?;
    }
    let mut entries = std::collections::HashMap::new();
    for (index, entry) in metadata.files.iter().enumerate() {
        ensure_running(cancelled)?;
        let attributes = entry.windows_attributes;
        let mode = (attributes >> 16) & 0o170000;
        if entry.is_anti_item
            || attributes & 0x400 != 0
            || !matches!(mode, 0 | 0o100000 | 0o040000)
            || entry.is_directory && entry.size != 0
        {
            return Err(invalid(
                "The 7Z archive contains a link, special file, or deletion entry.",
            ));
        }
        let path = checked_path(&entry.name, entry.is_directory)?;
        let methods: Vec<_> = metadata
            .stream_map
            .file_block_index
            .get(index)
            .copied()
            .flatten()
            .and_then(|block| metadata.blocks.get(block))
            .into_iter()
            .flat_map(|block| &block.coders)
            .map(|coder| {
                EncoderMethod::by_id(coder.encoder_method_id())
                    .map_or("Unknown", |method| method.name())
            })
            .collect();
        let info = ArchiveEntry {
            path,
            directory: entry.is_directory,
            bytes: Some(entry.size),
            compressed_bytes: (entry.compressed_size > 0 || !entry.has_stream)
                .then_some(entry.compressed_size),
            modified: entry.has_last_modified_date.then(|| {
                let epoch = i128::from(u64::from(sevenz_rust2::NtTime::UNIX_EPOCH));
                let ticks = i128::from(u64::from(entry.last_modified_date));
                format!("unix:{}", (ticks - epoch).div_euclid(10_000_000))
            }),
            encrypted: methods.iter().any(|name| name.contains("AES")),
            method: if methods.is_empty() {
                "Stored".to_owned()
            } else {
                methods.join(" + ")
            },
        };
        if read_data {
            if entries.insert(entry.name.clone(), info).is_some() {
                return Err(invalid("The 7Z archive contains duplicate paths."));
            }
        } else {
            visit(info, None)?;
        }
    }
    if read_data {
        archive
            .for_each_entries(|entry, input| {
                ensure_running(cancelled)?;
                let info = entries
                    .remove(&entry.name)
                    .ok_or_else(|| invalid("Unexpected 7Z entry."))?;
                let directory = info.directory;
                visit(info, (!directory).then_some(input))?;
                Ok(true)
            })
            .map_err(io::Error::other)?;
        if !entries.is_empty() {
            return Err(invalid("A 7Z entry could not be read."));
        }
    }
    Ok(())
}

fn codec_from_header(header: &[u8]) -> Option<Codec> {
    match header {
        [0x1f, 0x8b, ..] => Some(Codec::Gzip),
        [b'B', b'Z', b'h', ..] => Some(Codec::Bzip2),
        [0xfd, b'7', b'z', b'X', b'Z', 0, ..] => Some(Codec::Xz),
        [0x28, 0xb5, 0x2f, 0xfd, ..] => Some(Codec::Zstd),
        _ => None,
    }
}

fn visit_archive(
    path: &Path,
    read_data: bool,
    password: Option<&str>,
    mut visit: impl FnMut(ArchiveEntry, Option<&mut dyn Read>) -> io::Result<()>,
    cancelled: &impl Fn() -> bool,
) -> io::Result<(&'static str, u64)> {
    ensure_running(cancelled)?;
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() || is_link(&metadata) || metadata.len() > MAX_SOURCE_BYTES {
        return Err(invalid(
            "Choose a regular archive file no larger than 2 GiB.",
        ));
    }
    let file = File::open(path)?;
    let mut input = BufReader::new(file);
    let mut header = [0; 6];
    input.read_exact(&mut header)?;
    input.rewind()?;
    let name = portable_name(path)?;
    let lower = name.to_ascii_lowercase();
    if header.starts_with(b"PK\x03\x04")
        || header.starts_with(b"PK\x05\x06")
        || lower.ends_with(".zip")
    {
        zip_entries(input, read_data, password, &mut visit, cancelled)?;
        return Ok(("ZIP", metadata.len()));
    }
    if header == [b'7', b'z', 0xbc, 0xaf, 0x27, 0x1c] {
        seven_entries(input, read_data, password, &mut visit, cancelled)?;
        return Ok(("7Z", metadata.len()));
    }
    if let Some(codec) = codec_from_header(&header) {
        let mut decoder = codec.decode(input)?;
        let archive_type = match codec {
            Codec::Gzip => "TAR.GZ",
            Codec::Bzip2 => "TAR.BZ2",
            Codec::Xz => "TAR.XZ",
            Codec::Zstd => "TAR.ZST",
        };
        if lower.ends_with(&format!(".{}", archive_type.to_ascii_lowercase()))
            || [".tgz", ".tbz2", ".txz", ".tzst"]
                .iter()
                .any(|suffix| lower.ends_with(suffix))
        {
            tar_entries(decoder, codec.label(), &mut visit, cancelled)?;
            return Ok((archive_type, metadata.len()));
        }
        let name = name.rsplit_once('.').map_or("contents", |(stem, _)| stem);
        visit(
            ArchiveEntry {
                path: checked_path(name, false)?,
                directory: false,
                bytes: None,
                compressed_bytes: Some(metadata.len()),
                modified: None,
                method: codec.label().into(),
                encrypted: false,
            },
            Some(&mut decoder),
        )?;
        return Ok((codec.label(), metadata.len()));
    }
    if lower.ends_with(".tar") {
        tar_entries(input, "Stored", &mut visit, cancelled)?;
        return Ok(("TAR", metadata.len()));
    }
    Err(invalid(
        "Choose a supported ZIP, TAR, or compressed stream.",
    ))
}

pub fn extract_archive(
    source: &Path,
    destination: &Path,
    password: Option<&str>,
    cancelled: impl Fn() -> bool,
) -> io::Result<CreatedArchive> {
    extract_with_budget(source, destination, password, MAX_SOURCE_BYTES, cancelled)
}

pub(super) fn extract_with_budget(
    source: &Path,
    destination: &Path,
    password: Option<&str>,
    budget: u64,
    cancelled: impl Fn() -> bool,
) -> io::Result<CreatedArchive> {
    let staged = StagedDirectory::new(destination)?;
    let mut names = HashSet::new();
    let mut output_bytes = 0;
    let (_, input_bytes) = visit_archive(
        source,
        true,
        password,
        |entry, data| {
            if names.len() == MAX_ARCHIVE_ENTRIES || !names.insert(entry.path.to_lowercase()) {
                return Err(invalid(
                    "The archive has too many entries or duplicate paths.",
                ));
            }
            let path = staged.path().join(&entry.path);
            if entry.directory {
                fs::create_dir_all(path)?;
            } else if let Some(data) = data {
                let limit = budget - output_bytes;
                if entry.bytes.is_some_and(|bytes| bytes > limit) {
                    return Err(invalid("The archive exceeds the extraction size limit."));
                }
                fs::create_dir_all(path.parent().expect("validated path has a parent"))?;
                let mut output = BufWriter::new(File::create_new(path)?);
                let copied =
                    copy_data(data, &mut output, entry.bytes.unwrap_or(limit), &cancelled)?;
                if entry.bytes.is_some_and(|bytes| bytes != copied) {
                    return Err(invalid("An archive entry ended early."));
                }
                output.flush()?;
                output_bytes += copied;
            }
            Ok(())
        },
        &cancelled,
    )?;
    ensure_running(&cancelled)?;
    Ok(CreatedArchive {
        path: staged.publish()?,
        entries: names.len(),
        input_bytes,
        output_bytes,
    })
}

pub fn inspect_archive(
    source: &Path,
    password: Option<&str>,
    integrity: bool,
    cancelled: impl Fn() -> bool,
) -> io::Result<ArchiveReport> {
    let mut names = HashSet::new();
    let mut entries = Vec::new();
    let mut expanded = 0;
    let (format, input_bytes) = visit_archive(
        source,
        integrity,
        password,
        |mut entry, contents| {
            if entries.len() == MAX_ARCHIVE_ENTRIES || !names.insert(entry.path.to_lowercase()) {
                return Err(invalid(
                    "The archive has too many entries or duplicate paths.",
                ));
            }
            let limit = MAX_SOURCE_BYTES - expanded;
            if entry.bytes.is_some_and(|bytes| bytes > limit) {
                return Err(invalid("The archive exceeds the 2 GiB expansion limit."));
            }
            if integrity && let Some(contents) = contents {
                let bytes = copy_data(
                    contents,
                    &mut io::sink(),
                    entry.bytes.unwrap_or(limit),
                    &cancelled,
                )?;
                if entry.bytes.is_some_and(|declared| declared != bytes) {
                    return Err(invalid("An archive entry ended early."));
                }
                entry.bytes = Some(bytes);
            }
            expanded += entry.bytes.unwrap_or_default();
            entries.push(entry);
            Ok(())
        },
        &cancelled,
    )?;
    ensure_running(&cancelled)?;
    Ok(ArchiveReport {
        format,
        input_bytes,
        entries,
    })
}

pub enum EntryPreview {
    Text(String),
    Image(crate::raster_image::ImagePreview),
}

pub fn preview_entry(
    source: &Path,
    path: &str,
    password: Option<&str>,
    cancelled: impl Fn() -> bool,
) -> io::Result<EntryPreview> {
    let path = checked_path(path, false)?;
    let extension = Path::new(&path)
        .extension()
        .and_then(|part| part.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let text = matches!(
        extension.as_str(),
        "txt" | "md" | "csv" | "tsv" | "json" | "log"
    );
    if !text && !crate::raster_image::IMAGE_EXTENSIONS.contains(&extension.as_str()) {
        return Err(invalid(
            "Preview supports UTF-8 text and common image formats.",
        ));
    }
    let limit = if text { 256 * 1024 } else { 12 * 1024 * 1024 };
    let mut bytes = None;
    visit_archive(
        source,
        true,
        password,
        |entry, data| {
            if entry.path != path {
                return Ok(());
            }
            if bytes.is_some() {
                return Err(invalid("The archive has duplicate entries for this path."));
            }
            let data = data.ok_or_else(|| invalid("Choose a file to preview."))?;
            if entry.bytes.is_some_and(|size| size > limit) {
                return Err(invalid("This file exceeds the preview size limit."));
            }
            let mut preview = Vec::new();
            let actual = copy_data(data, &mut preview, limit, &cancelled)?;
            if entry.bytes.is_some_and(|expected| expected != actual) {
                return Err(invalid("The archive entry ended early."));
            }
            bytes = Some(preview);
            Ok(())
        },
        &cancelled,
    )?;
    let bytes = bytes.ok_or_else(|| invalid("The entry was not found in the archive."))?;
    ensure_running(&cancelled)?;
    if text {
        let text = String::from_utf8(bytes).map_err(|_| invalid("Text previews require UTF-8."))?;
        return Ok(EntryPreview::Text(text));
    }
    let mut temporary = tempfile::NamedTempFile::new()?;
    temporary.write_all(&bytes)?;
    temporary.flush()?;
    crate::raster_image::preview(temporary.path(), cancelled)
        .map(EntryPreview::Image)
        .map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::checked_path;

    #[test]
    fn archive_paths_must_be_portable_relative_paths() {
        for path in [
            "",
            ".",
            "..",
            "/absolute",
            "C:/absolute",
            "one/../two",
            "one//two",
            "COM1.txt",
            "one/trailing.",
        ] {
            assert!(checked_path(path, false).is_err(), "{path}");
        }
        assert_eq!(
            checked_path("./folder/বাংলা.txt", false).unwrap(),
            "folder/বাংলা.txt"
        );
        assert_eq!(checked_path("empty/", true).unwrap(), "empty");
    }
}
