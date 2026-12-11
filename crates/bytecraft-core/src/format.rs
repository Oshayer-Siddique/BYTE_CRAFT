use std::io::{self, Read};
use std::path::Path;

/// Formats that can be identified from a bounded file signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileFormat {
    Pdf,
    Png,
    Jpeg,
    Gif,
    WebP,
    Bmp,
    Tiff,
    Wave,
    Flac,
    ZipContainer,
}

pub const PDF_IMAGE_FORMATS: &[FileFormat] = &[
    FileFormat::Jpeg,
    FileFormat::Png,
    FileFormat::WebP,
    FileFormat::Bmp,
    FileFormat::Tiff,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Detection {
    /// A signature match is a format hint. Engines must still validate the file.
    pub format: Option<FileFormat>,
    pub extension_conflict: bool,
}

/// Sniff a reader from its current position. This consumes at most 12 bytes.
/// The optional name supplies a hint and is never opened by this function.
pub fn detect(reader: impl Read, name: Option<&Path>) -> io::Result<Detection> {
    let mut header = Vec::with_capacity(12);
    reader.take(12).read_to_end(&mut header)?;
    let format = identify(&header);
    let extension_hint = name
        .and_then(Path::extension)
        .and_then(|value| value.to_str())
        .and_then(extension_format);

    Ok(Detection {
        format,
        extension_conflict: matches!((format, extension_hint), (Some(found), Some(hint)) if found != hint),
    })
}

fn identify(header: &[u8]) -> Option<FileFormat> {
    use FileFormat::*;

    match header {
        [
            b'%',
            b'P',
            b'D',
            b'F',
            b'-',
            b'1' | b'2',
            b'.',
            b'0'..=b'9',
            ..,
        ] => Some(Pdf),
        [137, b'P', b'N', b'G', 13, 10, 26, 10, ..] => Some(Png),
        [0xff, 0xd8, 0xff, ..] => Some(Jpeg),
        [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => Some(Gif),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some(WebP),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'A',
            b'V',
            b'E',
            ..,
        ] => Some(Wave),
        [b'B', b'M', _, _, _, _, _, _, _, _, _, _, ..] => Some(Bmp),
        [b'I', b'I', 42 | 43, 0, ..] | [b'M', b'M', 0, 42 | 43, ..] => Some(Tiff),
        [b'f', b'L', b'a', b'C', ..] => Some(Flac),
        [b'P', b'K', 3, 4, ..] | [b'P', b'K', 5, 6, ..] => Some(ZipContainer),
        _ => None,
    }
}

fn extension_format(extension: &str) -> Option<FileFormat> {
    use FileFormat::*;

    match extension.to_ascii_lowercase().as_str() {
        "pdf" => Some(Pdf),
        "png" => Some(Png),
        "jpg" | "jpeg" => Some(Jpeg),
        "gif" => Some(Gif),
        "webp" => Some(WebP),
        "bmp" => Some(Bmp),
        "tif" | "tiff" => Some(Tiff),
        "wav" => Some(Wave),
        "flac" => Some(Flac),
        "zip" | "docx" | "xlsx" | "pptx" | "odt" | "ods" | "odp" => Some(ZipContainer),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_signatures_without_a_filename() -> io::Result<()> {
        let cases: &[(&[u8], FileFormat)] = &[
            (b"%PDF-1.7\n", FileFormat::Pdf),
            (b"\x89PNG\r\n\x1a\n", FileFormat::Png),
            (b"\xff\xd8\xff", FileFormat::Jpeg),
            (b"GIF89a", FileFormat::Gif),
            (b"RIFF\x00\x00\x00\x00WEBP", FileFormat::WebP),
            (b"RIFF\x00\x00\x00\x00WAVE", FileFormat::Wave),
            (b"fLaC", FileFormat::Flac),
            (b"PK\x03\x04", FileFormat::ZipContainer),
        ];

        for &(header, format) in cases {
            assert_eq!(detect(header, None)?.format, Some(format));
        }
        Ok(())
    }

    #[test]
    fn reports_conflicting_extensions_and_requires_a_signature() -> io::Result<()> {
        let name = Some(Path::new("invoice.PDF"));
        let renamed = detect(&b"GIF87a"[..], name)?;
        assert_eq!(renamed.format, Some(FileFormat::Gif));
        assert!(renamed.extension_conflict);

        for invalid in [&b""[..], &b"%PDF-1."[..], &b"ordinary text"[..]] {
            assert_eq!(detect(invalid, name)?.format, None);
        }
        Ok(())
    }

    #[test]
    fn does_not_identify_office_documents_from_zip_magic_alone() -> io::Result<()> {
        let detection = detect(&b"PK\x03\x04"[..], Some(Path::new("report.docx")))?;
        assert_eq!(detection.format, Some(FileFormat::ZipContainer));
        assert!(!detection.extension_conflict);
        Ok(())
    }

    #[test]
    fn reads_only_a_bounded_prefix() -> io::Result<()> {
        let mut input = io::repeat(b'x');
        assert_eq!(detect(&mut input, None)?.format, None);

        let mut bytes = &b"%PDF-2.0\nabcdata"[..];
        assert_eq!(detect(&mut bytes, None)?.format, Some(FileFormat::Pdf));
        assert_eq!(bytes, b"data");
        Ok(())
    }
}
