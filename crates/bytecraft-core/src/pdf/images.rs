use super::{Operation, PdfError, PdfResult, Qpdf, StagedOutput};
use crate::format::{FileFormat, PDF_IMAGE_FORMATS, detect};
use flate2::{Compression, write::ZlibEncoder};
use image::{
    DynamicImage, GenericImageView, ImageDecoder, ImageFormat, ImageReader, Limits,
    metadata::Orientation,
};
use std::{
    fs::{self, File},
    io::{self, BufWriter, Cursor, Read, Seek, Write},
    path::{Path, PathBuf},
};

pub const MAX_IMAGES_PER_PDF: usize = 128;
const MAX_IMAGE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_BATCH_BYTES: u64 = 512 * 1024 * 1024;
const MAX_PIXELS: u64 = 16_000_000;
const MAX_DIMENSION: u32 = 16_384;
const MAX_PDF_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy)]
pub enum ImageLayout {
    Fit,
    Fill,
}

#[derive(Debug, Clone, Copy)]
pub struct ImagePageOptions {
    pub width_points: f64,
    pub height_points: f64,
    pub margin_points: f64,
    pub layout: ImageLayout,
}

impl Qpdf {
    /// Convert the first frame of each source image into one PDF page, in input order.
    pub fn images_to_pdf(
        &self,
        sources: &[PathBuf],
        settings: ImagePageOptions,
        target: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        if sources.is_empty() || sources.len() > MAX_IMAGES_PER_PDF {
            return Err(PdfError::InvalidInput("Select between 1 and 128 images"));
        }
        let ImagePageOptions {
            width_points,
            height_points,
            margin_points,
            ..
        } = settings;
        if ![width_points, height_points]
            .iter()
            .all(|value| (3.0..=14400.0).contains(value))
            || !margin_points.is_finite()
            || margin_points < 0.0
            || width_points.min(height_points) - 2.0 * margin_points < 1.0
        {
            return Err(PdfError::InvalidInput(
                "Choose valid page dimensions and leave at least one point inside the margins",
            ));
        }
        let operation = self.operation(&cancelled)?;
        operation.check_active()?;
        let staged = StagedOutput::new(target)?;
        let mut writer = ImagePdf::new(staged.path())?;
        let mut remaining = MAX_BATCH_BYTES;

        for (index, source) in sources.iter().enumerate() {
            write_page(&operation, &mut writer, source, settings, &mut remaining).map_err(
                |error| match error {
                    PdfError::Cancelled | PdfError::Timeout => error,
                    source => PdfError::InputFailed {
                        input: index + 1,
                        source: Box::new(source),
                    },
                },
            )?;
        }
        writer.finish()?;
        operation.publish(staged, sources.len() as u32)
    }
}

fn write_page(
    operation: &Operation<'_>,
    pdf: &mut ImagePdf,
    path: &Path,
    settings: ImagePageOptions,
    remaining: &mut u64,
) -> Result<(), PdfError> {
    operation.check_active()?;
    let path = path.canonicalize()?;
    let metadata = fs::metadata(&path)?;
    if !metadata.is_file() {
        return Err(PdfError::InvalidInput("Image input must be a regular file"));
    }
    let limit = (*remaining).min(MAX_IMAGE_BYTES);
    let too_large =
        PdfError::InvalidInput("Image input exceeds 64 MiB per file or 512 MiB per job");
    if metadata.len() > limit {
        return Err(too_large);
    }
    let mut input = File::open(path)?.take(limit + 1);
    let mut bytes = Vec::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        operation.check_active()?;
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..count]);
    }
    if bytes.len() as u64 > limit {
        return Err(too_large);
    }
    *remaining -= bytes.len() as u64;

    let format = match detect(bytes.as_slice(), None)?.format {
        Some(format) if PDF_IMAGE_FORMATS.contains(&format) => match format {
            FileFormat::Jpeg => ImageFormat::Jpeg,
            FileFormat::Png => ImageFormat::Png,
            FileFormat::WebP => ImageFormat::WebP,
            FileFormat::Bmp => ImageFormat::Bmp,
            FileFormat::Tiff => ImageFormat::Tiff,
            _ => unreachable!("PDF image format list and decoder formats must match"),
        },
        _ => {
            return Err(PdfError::InvalidInput(
                "Choose JPEG, PNG, WebP, BMP, or TIFF images",
            ));
        }
    };
    let mut reader = ImageReader::with_format(Cursor::new(&bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(io::Error::other)?;
    let (width, height) = decoder.dimensions();
    if width == 0
        || height == 0
        || width > MAX_DIMENSION
        || height > MAX_DIMENSION
        || u64::from(width) * u64::from(height) > MAX_PIXELS
        || decoder.total_bytes() > 128 * 1024 * 1024
    {
        return Err(PdfError::InvalidInput(
            "Image exceeds the 16 megapixel or 16,384 pixel edge limit",
        ));
    }
    let orientation = decoder.orientation().map_err(io::Error::other)?;
    let profile = decoder.icc_profile().map_err(io::Error::other)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(io::Error::other)?;
    operation.check_active()?;

    if format == ImageFormat::Jpeg
        && orientation == Orientation::NoTransforms
        && let Some(components) = jpeg_components(&bytes)
    {
        let color = pdf.color_space(components, profile.as_deref())?;
        let object = pdf.image_stream((width, height), 8, &color, "/DCTDecode", None, &bytes)?;
        pdf.page(settings, width, height, object)?;
    } else {
        drop(bytes);
        image.apply_orientation(orientation);
        let (width, height) = image.dimensions();
        let color_type = image.color();
        let components = if color_type.has_color() { 3 } else { 1 };
        let alpha = color_type.has_alpha();
        let channels = components + usize::from(alpha);
        let bytes_per_sample = usize::from(color_type.bytes_per_pixel()) / channels;
        if !matches!(bytes_per_sample, 1 | 2) {
            return Err(PdfError::InvalidInput(
                "This image sample depth is unsupported",
            ));
        }
        let bits = bytes_per_sample * 8;
        let raster = image.into_bytes();
        let specs = RasterLayout {
            width: width as usize,
            channels,
            bytes_per_sample,
        };
        let color = pdf.color_space(components, profile.as_deref())?;
        let mask = if alpha {
            let encoded = deflate_samples(operation, &raster, specs, components, 1)?;
            Some(pdf.image_stream(
                (width, height),
                bits,
                "/DeviceGray",
                "/FlateDecode",
                None,
                &encoded,
            )?)
        } else {
            None
        };
        let encoded = deflate_samples(operation, &raster, specs, 0, components)?;
        let object = pdf.image_stream(
            (width, height),
            bits,
            &color,
            "/FlateDecode",
            mask,
            &encoded,
        )?;
        pdf.page(settings, width, height, object)?;
    }
    if pdf.file.stream_position()? > MAX_PDF_BYTES {
        return Err(PdfError::InvalidOutput(
            "PDF exceeds the 1 GiB output limit",
        ));
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct RasterLayout {
    width: usize,
    channels: usize,
    bytes_per_sample: usize,
}

fn deflate_samples(
    operation: &Operation<'_>,
    raster: &[u8],
    layout: RasterLayout,
    first_channel: usize,
    count: usize,
) -> Result<Vec<u8>, PdfError> {
    let RasterLayout {
        width,
        channels,
        bytes_per_sample,
    } = layout;
    let pixel_size = channels * bytes_per_sample;
    let mut compressed = ZlibEncoder::new(Vec::new(), Compression::default());
    let mut line = Vec::with_capacity(width * count * bytes_per_sample);
    if !raster.len().is_multiple_of(width * pixel_size) {
        return Err(PdfError::InvalidInput(
            "Image sample data does not match its dimensions",
        ));
    }
    for row in raster.chunks_exact(width * pixel_size) {
        operation.check_active()?;
        line.clear();
        for pixel in row.chunks_exact(pixel_size) {
            for channel in first_channel..first_channel + count {
                let offset = channel * bytes_per_sample;
                if bytes_per_sample == 1 {
                    line.push(pixel[offset]);
                } else {
                    line.extend_from_slice(
                        &u16::from_ne_bytes([pixel[offset], pixel[offset + 1]]).to_be_bytes(),
                    );
                }
            }
        }
        compressed.write_all(&line)?;
    }
    Ok(compressed.finish()?)
}

/// Determine whether the JPEG codestream can be embedded in a PDF image directly.
fn jpeg_components(bytes: &[u8]) -> Option<usize> {
    let mut rest = bytes.strip_prefix(&[0xff, 0xd8])?;
    loop {
        rest = rest.strip_prefix(&[0xff])?;
        while rest.first() == Some(&0xff) {
            rest = &rest[1..];
        }
        let (&marker, tail) = rest.split_first()?;
        if matches!(marker, 0xda | 0xd9) {
            return None;
        }
        let length = u16::from_be_bytes(tail.get(..2)?.try_into().ok()?) as usize;
        let segment = tail.get(2..length)?;
        if matches!(marker, 0xc0..=0xc2) && segment.first() == Some(&8) {
            return match segment.get(5) {
                Some(1) => Some(1),
                Some(3) => Some(3),
                _ => None,
            };
        }
        rest = tail.get(length..)?;
    }
}

pub(super) struct ImagePdf {
    file: BufWriter<File>,
    offsets: Vec<u64>,
    pages: Vec<usize>,
}

impl ImagePdf {
    pub(super) fn new(path: &Path) -> io::Result<Self> {
        let mut file = BufWriter::new(File::create(path)?);
        file.write_all(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n")?;
        let mut pdf = Self {
            file,
            offsets: vec![0; 3],
            pages: Vec::new(),
        };
        pdf.start_object(1)?;
        pdf.file
            .write_all(b"<< /Type /Catalog /Pages 2 0 R >>\nendobj\n")?;
        Ok(pdf)
    }

    fn start_object(&mut self, id: usize) -> io::Result<()> {
        let offset = self.file.stream_position()?;
        if id == self.offsets.len() {
            self.offsets.push(offset);
        } else {
            self.offsets[id] = offset;
        }
        writeln!(self.file, "{id} 0 obj")
    }

    fn stream(&mut self, dictionary: &str, data: &[u8]) -> io::Result<usize> {
        let id = self.offsets.len();
        self.start_object(id)?;
        writeln!(
            self.file,
            "<< {dictionary} /Length {} >>\nstream",
            data.len()
        )?;
        self.file.write_all(data)?;
        self.file.write_all(b"\nendstream\nendobj\n")?;
        Ok(id)
    }

    fn image_stream(
        &mut self,
        (width, height): (u32, u32),
        bits: usize,
        color: &str,
        filter: &str,
        mask: Option<usize>,
        data: &[u8],
    ) -> io::Result<usize> {
        let mut dictionary = format!(
            "/Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace {color} /BitsPerComponent {bits} /Filter {filter}"
        );
        if let Some(mask) = mask {
            dictionary.push_str(&format!(" /SMask {mask} 0 R"));
        }
        self.stream(&dictionary, data)
    }

    fn color_space(&mut self, components: usize, profile: Option<&[u8]>) -> io::Result<String> {
        let (device, signature) = if components == 1 {
            ("/DeviceGray", b"GRAY")
        } else {
            ("/DeviceRGB", b"RGB ")
        };
        let Some(profile) = profile.filter(|value| {
            (128..=4 * 1024 * 1024).contains(&value.len())
                && value.get(16..20) == Some(signature)
                && value.get(36..40) == Some(b"acsp")
        }) else {
            return Ok(device.to_owned());
        };
        let id = self.stream(&format!("/N {components} /Alternate {device}"), profile)?;
        Ok(format!("[/ICCBased {id} 0 R]"))
    }

    fn page(
        &mut self,
        settings: ImagePageOptions,
        width: u32,
        height: u32,
        image: usize,
    ) -> io::Result<()> {
        let ImagePageOptions {
            width_points: page_width,
            height_points: page_height,
            margin_points: margin,
            layout,
        } = settings;
        let inner_width = page_width - 2.0 * margin;
        let inner_height = page_height - 2.0 * margin;
        let x_scale = inner_width / f64::from(width);
        let y_scale = inner_height / f64::from(height);
        let scale = match layout {
            ImageLayout::Fit => x_scale.min(y_scale),
            ImageLayout::Fill => x_scale.max(y_scale),
        };
        let (w, h) = (f64::from(width) * scale, f64::from(height) * scale);
        let (x, y) = ((page_width - w) / 2.0, (page_height - h) / 2.0);
        let commands = format!(
            "q\n{margin:.6} {margin:.6} {inner_width:.6} {inner_height:.6} re W n\n{w:.6} 0 0 {h:.6} {x:.6} {y:.6} cm\n/Im Do\nQ\n"
        );
        let content = self.stream("", commands.as_bytes())?;
        let id = self.offsets.len();
        self.start_object(id)?;
        self.pages.push(id);
        writeln!(
            self.file,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_width:.6} {page_height:.6}] /Resources << /XObject << /Im {image} 0 R >> >> /Contents {content} 0 R >>\nendobj"
        )
    }

    pub(super) fn raster_page(
        &mut self,
        operation: &Operation<'_>,
        image: image::RgbImage,
        width_points: f64,
        height_points: f64,
    ) -> Result<(), PdfError> {
        let (width, height) = image.dimensions();
        let layout = RasterLayout {
            width: width as usize,
            channels: 3,
            bytes_per_sample: 1,
        };
        let encoded = deflate_samples(operation, image.as_raw(), layout, 0, 3)?;
        let object = self.image_stream(
            (width, height),
            8,
            "/DeviceRGB",
            "/FlateDecode",
            None,
            &encoded,
        )?;
        self.page(
            ImagePageOptions {
                width_points,
                height_points,
                margin_points: 0.,
                layout: ImageLayout::Fit,
            },
            width,
            height,
            object,
        )?;
        if self.file.stream_position()? > 512 * 1024 * 1024 {
            return Err(PdfError::InvalidOutput("The redacted PDF exceeds 512 MiB"));
        }
        Ok(())
    }

    pub(super) fn finish(mut self) -> io::Result<()> {
        self.start_object(2)?;
        write!(
            self.file,
            "<< /Type /Pages /Count {} /Kids [",
            self.pages.len()
        )?;
        for page in &self.pages {
            write!(self.file, "{page} 0 R ")?;
        }
        self.file.write_all(b"] >>\nendobj\n")?;
        let xref = self.file.stream_position()?;
        writeln!(
            self.file,
            "xref\n0 {}\n0000000000 65535 f ",
            self.offsets.len()
        )?;
        for offset in self.offsets.iter().skip(1) {
            writeln!(self.file, "{offset:010} 00000 n ")?;
        }
        writeln!(
            self.file,
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF",
            self.offsets.len()
        )?;
        self.file.flush()
    }
}
