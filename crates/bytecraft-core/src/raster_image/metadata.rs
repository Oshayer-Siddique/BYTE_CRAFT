use super::*;

pub struct ImageMetadata {
    pub orientation: u8,
    pub exif: bool,
    pub gps: bool,
    pub iptc: bool,
    pub xmp: bool,
    pub color_profile: bool,
    pub camera: Option<String>,
    pub captured: Option<String>,
}

pub fn inspect_metadata(
    source: &Path,
    cancelled: impl Fn() -> bool,
) -> Result<ImageMetadata, ImageJobError> {
    let job = ImageJob::new(cancelled);
    let bytes = job.read(source, MAX_SOURCE_BYTES)?;
    let format = RasterImageFormat::detect(&bytes)?;
    let mut decoder =
        ImageReader::with_format(Cursor::new(bytes), format.codec()).into_decoder()?;
    let (width, height) = decoder.dimensions();
    check_dimensions(width, height)?;
    let exif = decoder.exif_metadata()?;
    let details = exif.as_deref().and_then(Exif::parse);
    let metadata = ImageMetadata {
        orientation: decoder.orientation()?.to_exif(),
        exif: exif.is_some(),
        gps: details
            .as_ref()
            .and_then(|data| data.directory(0x8825))
            .is_some(),
        iptc: decoder.iptc_metadata()?.is_some(),
        xmp: decoder.xmp_metadata()?.is_some(),
        color_profile: decoder.icc_profile()?.is_some(),
        camera: details
            .as_ref()
            .and_then(|data| data.text(0x0110).or_else(|| data.text(0x010f))),
        captured: details.as_ref().and_then(|data| {
            data.directory(0x8769)
                .and_then(|directory| directory.text(0x9003))
                .or_else(|| data.text(0x0132))
        }),
    };
    job.check()?;
    Ok(metadata)
}

pub fn clean_metadata(
    source: &Path,
    destination: &Path,
    cancelled: impl Fn() -> bool,
) -> Result<ImageResult, ImageJobError> {
    // Re-encoding the oriented pixels as PNG retains their precision while
    // excluding the original metadata containers.
    convert(source, destination, RasterImageFormat::Png, 95, cancelled)
}

struct Exif<'a> {
    bytes: &'a [u8],
    directory: usize,
    big_endian: bool,
}

impl<'a> Exif<'a> {
    fn parse(bytes: &'a [u8]) -> Option<Self> {
        let bytes = bytes.strip_prefix(b"Exif\0\0").unwrap_or(bytes);
        let big_endian = match bytes.get(..4)? {
            b"MM\0*" => true,
            b"II*\0" => false,
            _ => return None,
        };
        let mut result = Self {
            bytes,
            directory: 0,
            big_endian,
        };
        result.directory = result.u32(bytes.get(4..8)?)? as usize;
        Some(result)
    }

    fn u16(&self, bytes: &[u8]) -> Option<u16> {
        let bytes = bytes.try_into().ok()?;
        Some(if self.big_endian {
            u16::from_be_bytes(bytes)
        } else {
            u16::from_le_bytes(bytes)
        })
    }

    fn u32(&self, bytes: &[u8]) -> Option<u32> {
        let bytes = bytes.try_into().ok()?;
        Some(if self.big_endian {
            u32::from_be_bytes(bytes)
        } else {
            u32::from_le_bytes(bytes)
        })
    }

    fn entry(&self, tag: u16) -> Option<&'a [u8]> {
        let entries = self.bytes.get(self.directory..)?;
        let count = usize::from(self.u16(entries.get(..2)?)?).min(512);
        entries[2..]
            .as_chunks::<12>()
            .0
            .iter()
            .take(count)
            .find(|entry| self.u16(&entry[..2]) == Some(tag))
            .map(|entry| entry.as_slice())
    }

    fn directory(&self, tag: u16) -> Option<Self> {
        let entry = self.entry(tag)?;
        if self.u16(&entry[2..4])? != 4 || self.u32(&entry[4..8])? != 1 {
            return None;
        }
        let directory = self.u32(&entry[8..12])? as usize;
        if directory < 8 || self.bytes.get(directory..)?.len() < 2 {
            return None;
        }
        Some(Self {
            bytes: self.bytes,
            directory,
            big_endian: self.big_endian,
        })
    }

    fn text(&self, tag: u16) -> Option<String> {
        let entry = self.entry(tag)?;
        if self.u16(&entry[2..4])? != 2 {
            return None;
        }
        let length = self.u32(&entry[4..8])? as usize;
        let length = if (1..=512).contains(&length) {
            length
        } else {
            return None;
        };
        let bytes = if length <= 4 {
            &entry[8..8 + length]
        } else {
            let offset = self.u32(&entry[8..12])? as usize;
            self.bytes.get(offset..)?.get(..length)?
        };
        let value = String::from_utf8_lossy(bytes);
        let value: String = value
            .trim()
            .chars()
            .filter(|ch| !ch.is_control())
            .take(120)
            .collect();
        (!value.is_empty()).then_some(value)
    }
}
