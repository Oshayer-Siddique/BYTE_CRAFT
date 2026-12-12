mod gif;
pub use gif::{GifFramesResult, GifLoop, create_gif, extract_gif_frames};
mod svg;
pub use svg::{SvgConversion, SvgPreview, convert_svg, is_svg, preview_svg};
mod metadata;
pub use metadata::{ImageMetadata, clean_metadata, inspect_metadata};
mod edit;
pub use edit::{CropRect, OrientationEdit, Rotation, crop, rotate_flip};
mod target;
mod watermark;
pub use target::{ImageTarget, TargetEncoding, TargetResult, compress_to_target};
pub use watermark::{ImageWatermark, WatermarkContent, watermark};

use crate::{
    format::{FileFormat, detect},
    output::StagedOutput,
};
use image::{
    DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits,
    codecs::{
        jpeg::JpegEncoder,
        png::{CompressionType, FilterType, PngEncoder},
        webp::WebPEncoder,
    },
    imageops::FilterType::Lanczos3,
};
use std::{
    fmt,
    fs::{self, File},
    io::{self, BufWriter, Cursor, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp", "tif", "tiff", "gif"];
const MAX_SOURCE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_OUTPUT_BYTES: u64 = 128 * 1024 * 1024;
const MAX_SIDE: u32 = 16_384;
const MAX_PIXELS: u64 = 16_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RasterImageFormat {
    Gif,
    Jpeg,
    Png,
    WebP,
    Bmp,
    Tiff,
}

impl RasterImageFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::WebP => "webp",
            Self::Bmp => "bmp",
            Self::Tiff => "tiff",
            Self::Gif => "gif",
        }
    }

    pub fn file_extensions(self) -> &'static [&'static str] {
        match self {
            Self::Jpeg => &["jpg", "jpeg"],
            Self::Png => &["png"],
            Self::WebP => &["webp"],
            Self::Bmp => &["bmp"],
            Self::Tiff => &["tif", "tiff"],
            Self::Gif => &["gif"],
        }
    }

    fn codec(self) -> ImageFormat {
        match self {
            Self::Jpeg => ImageFormat::Jpeg,
            Self::Png => ImageFormat::Png,
            Self::WebP => ImageFormat::WebP,
            Self::Bmp => ImageFormat::Bmp,
            Self::Tiff => ImageFormat::Tiff,
            Self::Gif => ImageFormat::Gif,
        }
    }

    fn detect(bytes: &[u8]) -> Result<Self, ImageJobError> {
        match detect(bytes, None)?.format {
            Some(FileFormat::Jpeg) => Ok(Self::Jpeg),
            Some(FileFormat::Png) => Ok(Self::Png),
            Some(FileFormat::WebP) => Ok(Self::WebP),
            Some(FileFormat::Bmp) => Ok(Self::Bmp),
            Some(FileFormat::Tiff) => Ok(Self::Tiff),
            Some(FileFormat::Gif) => Ok(Self::Gif),
            _ => Err(ImageJobError::Invalid(
                "Choose a JPEG, PNG, WebP, BMP, TIFF, or GIF image.",
            )),
        }
    }
}

#[derive(Debug)]
pub enum ImageJobError {
    Io(io::Error),
    Codec(image::ImageError),
    Browser(String),
    Invalid(&'static str),
    Cancelled,
    Timeout,
}

impl fmt::Display for ImageJobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Codec(error) => {
                write!(f, "Image codec could not read or write this file. {error}")
            }
            Self::Browser(message) => f.write_str(message),
            Self::Invalid(message) => f.write_str(message),
            Self::Cancelled => f.write_str("Image job cancelled."),
            Self::Timeout => f.write_str("Image job timed out."),
        }
    }
}

impl std::error::Error for ImageJobError {}

impl From<io::Error> for ImageJobError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<image::ImageError> for ImageJobError {
    fn from(error: image::ImageError) -> Self {
        Self::Codec(error)
    }
}

#[derive(Debug)]
pub struct ImagePreview {
    pub format: RasterImageFormat,
    pub width: u32,
    pub height: u32,
    pub png: Vec<u8>,
}

#[derive(Debug)]
pub struct ImageResult {
    pub path: PathBuf,
    pub input_bytes: u64,
    pub output_bytes: u64,
    pub width: u32,
    pub height: u32,
}

struct ImageJob<C> {
    cancelled: C,
    deadline: Instant,
}

impl<C: Fn() -> bool> ImageJob<C> {
    fn new(cancelled: C) -> Self {
        Self {
            cancelled,
            deadline: Instant::now() + Duration::from_secs(45),
        }
    }

    fn check(&self) -> Result<(), ImageJobError> {
        if (self.cancelled)() {
            return Err(ImageJobError::Cancelled);
        }
        if Instant::now() >= self.deadline {
            return Err(ImageJobError::Timeout);
        }
        Ok(())
    }

    fn read(&self, source: &Path, limit: u64) -> Result<Vec<u8>, ImageJobError> {
        self.check()?;
        let source = source.canonicalize()?;
        let metadata = fs::metadata(&source)?;
        if !metadata.is_file() || metadata.len() > limit {
            return Err(ImageJobError::Invalid(
                "Choose a regular image file within the job size limit.",
            ));
        }
        let mut file = File::open(source)?.take(limit + 1);
        let mut bytes = Vec::new();
        let mut chunk = [0; 64 * 1024];
        loop {
            self.check()?;
            let count = file.read(&mut chunk)?;
            if count == 0 {
                break;
            }
            bytes.extend_from_slice(&chunk[..count]);
        }
        if bytes.len() as u64 > limit {
            return Err(ImageJobError::Invalid("Image exceeds the job size limit."));
        }
        Ok(bytes)
    }
}

fn decode(bytes: &[u8]) -> Result<(RasterImageFormat, DynamicImage), ImageJobError> {
    let format = RasterImageFormat::detect(bytes)?;
    let reader = ImageReader::with_format(Cursor::new(bytes), format.codec());
    let mut decoder = reader.into_decoder()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(192 * 1024 * 1024);
    decoder.set_limits(limits)?;
    let (width, height) = decoder.dimensions();
    check_dimensions(width, height)?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok((format, image))
}

fn check_dimensions(width: u32, height: u32) -> Result<(), ImageJobError> {
    if width == 0
        || height == 0
        || width > MAX_SIDE
        || height > MAX_SIDE
        || u64::from(width) * u64::from(height) > MAX_PIXELS
    {
        return Err(ImageJobError::Invalid(
            "Images must fit within 16 megapixels and 16,384 pixels per side.",
        ));
    }
    Ok(())
}

pub fn preview(source: &Path, cancelled: impl Fn() -> bool) -> Result<ImagePreview, ImageJobError> {
    let job = ImageJob::new(cancelled);
    let (format, image) = decode(&job.read(source, MAX_SOURCE_BYTES)?)?;
    job.check()?;
    let (width, height) = (image.width(), image.height());
    let thumbnail = if width > 1000 || height > 850 {
        image.thumbnail(1000, 850).into_rgba8()
    } else {
        image.into_rgba8()
    };
    let mut png = Vec::new();
    thumbnail.write_with_encoder(PngEncoder::new(&mut png))?;
    job.check()?;
    Ok(ImagePreview {
        format,
        width,
        height,
        png,
    })
}

#[derive(Clone, Copy)]
pub enum ImageCompression<'a> {
    Png,
    Jpeg { quality: u8 },
    LosslessWebP,
    LossyWebP { quality: u8, executable: &'a Path },
}

impl ImageCompression<'_> {
    pub fn format(self) -> RasterImageFormat {
        match self {
            Self::Png => RasterImageFormat::Png,
            Self::Jpeg { .. } => RasterImageFormat::Jpeg,
            Self::LosslessWebP | Self::LossyWebP { .. } => RasterImageFormat::WebP,
        }
    }
}

#[derive(Debug)]
pub enum ImageCompressionResult {
    Saved(ImageResult),
    NoSavings {
        input_bytes: u64,
        candidate_bytes: u64,
    },
}

struct ImageEncoding<'a> {
    format: RasterImageFormat,
    quality: u8,
    compression: Option<ImageCompression<'a>>,
}

pub fn convert(
    source: &Path,
    destination: &Path,
    format: RasterImageFormat,
    jpeg_quality: u8,
    cancelled: impl Fn() -> bool,
) -> Result<ImageResult, ImageJobError> {
    let job = ImageJob::new(cancelled);
    let encoding = ImageEncoding {
        format,
        quality: jpeg_quality,
        compression: None,
    };
    let (staged, result) = candidate(&job, source, destination, encoding, Ok)?;
    save_image(&job, staged, result)
}

pub fn compress(
    source: &Path,
    destination: &Path,
    settings: ImageCompression<'_>,
    cancelled: impl Fn() -> bool,
) -> Result<ImageCompressionResult, ImageJobError> {
    let job = ImageJob::new(cancelled);
    let quality = match settings {
        ImageCompression::Jpeg { quality } | ImageCompression::LossyWebP { quality, .. } => quality,
        _ => 90,
    };
    let encoding = ImageEncoding {
        format: settings.format(),
        quality,
        compression: Some(settings),
    };
    let (staged, result) = candidate(&job, source, destination, encoding, Ok)?;
    if result.output_bytes >= result.input_bytes {
        return Ok(ImageCompressionResult::NoSavings {
            input_bytes: result.input_bytes,
            candidate_bytes: result.output_bytes,
        });
    }
    Ok(ImageCompressionResult::Saved(save_image(
        &job, staged, result,
    )?))
}

#[derive(Clone, Copy)]
pub enum ResizeMode {
    Exact,
    Fit,
    Fill,
}

#[derive(Clone, Copy)]
pub enum ImageSize {
    Pixels {
        width: u32,
        height: u32,
        mode: ResizeMode,
    },
    Percent(u16),
}

pub fn resize(
    source: &Path,
    destination: &Path,
    format: RasterImageFormat,
    quality: u8,
    size: ImageSize,
    cancelled: impl Fn() -> bool,
) -> Result<ImageResult, ImageJobError> {
    let job = ImageJob::new(cancelled);
    let encoding = ImageEncoding {
        format,
        quality,
        compression: None,
    };
    let (staged, result) = candidate(&job, source, destination, encoding, |mut image| {
        let (source_width, source_height) = (image.width(), image.height());
        let (width, height) = match size {
            ImageSize::Percent(percent) => {
                if !(1..=1000).contains(&percent) {
                    return Err(ImageJobError::Invalid(
                        "Enter a scale between 1 and 1,000 percent.",
                    ));
                }
                let scaled = |value: u32| ((value * u32::from(percent) + 50) / 100).max(1);
                (scaled(source_width), scaled(source_height))
            }
            ImageSize::Pixels {
                width,
                height,
                mode,
            } => {
                if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
                    return Err(ImageJobError::Invalid(
                        "Enter width and height from 1 to 16,384 pixels.",
                    ));
                }
                match mode {
                    ResizeMode::Fit => {
                        let scale = (f64::from(width) / f64::from(source_width))
                            .min(f64::from(height) / f64::from(source_height));
                        let fitted = |value: u32| (f64::from(value) * scale).round().max(1.) as u32;
                        (fitted(source_width), fitted(source_height))
                    }
                    ResizeMode::Fill => {
                        let crop_width = ((u64::from(source_height) * u64::from(width)
                            / u64::from(height))
                        .clamp(1, u64::from(source_width)))
                            as u32;
                        let crop_height = ((u64::from(source_width) * u64::from(height)
                            / u64::from(width))
                        .clamp(1, u64::from(source_height)))
                            as u32;
                        if (crop_width, crop_height) != (source_width, source_height) {
                            image = image.crop_imm(
                                (source_width - crop_width) / 2,
                                (source_height - crop_height) / 2,
                                crop_width,
                                crop_height,
                            );
                        }
                        (width, height)
                    }
                    ResizeMode::Exact => (width, height),
                }
            }
        };
        check_dimensions(width, height)?;
        job.check()?;
        Ok(resample(image, width, height))
    })?;
    save_image(&job, staged, result)
}

fn resample(mut image: DynamicImage, width: u32, height: u32) -> DynamicImage {
    if (image.width(), image.height()) == (width, height) {
        return image;
    }
    let color = image.color();
    if color.has_alpha() {
        let mut premultiplied = image.into_rgba32f();
        for pixel in premultiplied.pixels_mut() {
            let [r, g, b, alpha] = pixel.0;
            pixel.0 = [r * alpha, g * alpha, b * alpha, alpha];
        }
        image = DynamicImage::ImageRgba32F(premultiplied);
    }
    // The resize implementation filters vertically first. Rotating this pass
    // caps its work buffer for unusually wide to unusually tall conversions.
    let mut resized = if u64::from(image.width()) * u64::from(height) > MAX_PIXELS {
        image
            .rotate90()
            .resize_exact(height, width, Lanczos3)
            .rotate270()
    } else {
        image.resize_exact(width, height, Lanczos3)
    };
    if let Some(rgba) = resized.as_mut_rgba32f().filter(|_| color.has_alpha()) {
        for pixel in rgba.pixels_mut() {
            let [r, g, b, alpha] = pixel.0;
            pixel.0 = if alpha > 0.000001 {
                [
                    (r / alpha).clamp(0., 1.),
                    (g / alpha).clamp(0., 1.),
                    (b / alpha).clamp(0., 1.),
                    alpha.min(1.),
                ]
            } else {
                [0.; 4]
            };
        }
        resized = match color.bits_per_pixel() / u16::from(color.channel_count()) {
            8 => DynamicImage::ImageRgba8(resized.into_rgba8()),
            16 => DynamicImage::ImageRgba16(resized.into_rgba16()),
            _ => resized,
        };
    }
    resized
}

fn save_image<C: Fn() -> bool>(
    job: &ImageJob<C>,
    staged: StagedOutput,
    mut result: ImageResult,
) -> Result<ImageResult, ImageJobError> {
    result.path = staged.validate_and_publish(|_| job.check())?.0;
    Ok(result)
}

fn candidate<C: Fn() -> bool>(
    job: &ImageJob<C>,
    source: &Path,
    destination: &Path,
    encoding: ImageEncoding<'_>,
    transform: impl FnOnce(DynamicImage) -> Result<DynamicImage, ImageJobError>,
) -> Result<(StagedOutput, ImageResult), ImageJobError> {
    let ImageEncoding {
        format,
        quality,
        compression,
    } = encoding;
    if !(1..=100).contains(&quality) {
        return Err(ImageJobError::Invalid(
            "Image quality must be between 1 and 100.",
        ));
    }
    check_extension(destination, format)?;
    let staged = StagedOutput::new(destination)?;
    let source = job.read(source, MAX_SOURCE_BYTES)?;
    let input_bytes = source.len() as u64;
    let (_, image) = decode(&source)?;
    drop(source);
    job.check()?;
    let image = transform(image)?;
    job.check()?;
    let dimensions = (image.width(), image.height());
    if matches!(compression, Some(ImageCompression::LosslessWebP))
        && image.color().bits_per_pixel() / u16::from(image.color().channel_count()) > 8
    {
        return Err(ImageJobError::Invalid(
            "Use PNG to compress images with more than 8 bits per channel without reducing color depth.",
        ));
    }
    if let Some(ImageCompression::LossyWebP { executable, .. }) = compression {
        encode_webp(job, &image, staged.path(), executable, quality)?;
    } else {
        let mut output = BufWriter::new(File::create(staged.path())?);
        let png_compression = if matches!(compression, Some(ImageCompression::Png)) {
            CompressionType::Best
        } else {
            CompressionType::Default
        };
        encode(&image, &mut output, format, quality, png_compression)?;
        output.flush()?;
    }
    drop(image);
    let output_bytes = validate_candidate(job, staged.path(), format, dimensions)?;
    let result = ImageResult {
        path: destination.to_path_buf(),
        input_bytes,
        output_bytes,
        width: dimensions.0,
        height: dimensions.1,
    };
    Ok((staged, result))
}

fn check_extension(destination: &Path, format: RasterImageFormat) -> Result<(), ImageJobError> {
    if !destination
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|extension| {
            format
                .file_extensions()
                .iter()
                .any(|name| extension.eq_ignore_ascii_case(name))
        })
    {
        return Err(ImageJobError::Invalid(
            "Choose a file extension that matches the output format.",
        ));
    }
    Ok(())
}

fn validate_candidate<C: Fn() -> bool>(
    job: &ImageJob<C>,
    path: &Path,
    format: RasterImageFormat,
    dimensions: (u32, u32),
) -> Result<u64, ImageJobError> {
    let bytes = job.read(path, MAX_OUTPUT_BYTES)?;
    let (actual, check) = decode(&bytes)?;
    if actual != format || (check.width(), check.height()) != dimensions {
        return Err(ImageJobError::Invalid(
            "The encoded image did not match the requested output.",
        ));
    }
    job.check()?;
    Ok(bytes.len() as u64)
}

fn encode_webp<C: Fn() -> bool>(
    job: &ImageJob<C>,
    image: &DynamicImage,
    target: &Path,
    executable: &Path,
    quality: u8,
) -> Result<(), ImageJobError> {
    if !executable.is_absolute() || !executable.is_file() {
        return Err(ImageJobError::Invalid(
            "Configure the cwebp executable to use lossy WebP.",
        ));
    }
    let directory = target.parent().ok_or(ImageJobError::Invalid(
        "Image staging folder is unavailable.",
    ))?;
    let source = directory.join("source.png");
    {
        let mut file = BufWriter::new(File::create(&source)?);
        image
            .to_rgba8()
            .write_with_encoder(PngEncoder::new(&mut file))?;
        file.flush()?;
    }
    job.check()?;
    #[cfg(windows)]
    let (source, target) = (dunce::simplified(&source), dunce::simplified(target));
    #[cfg(not(windows))]
    let source = source.as_path();
    let mut command = Command::new(executable);
    command
        .args([
            "-quiet",
            "-metadata",
            "none",
            "-q",
            &quality.to_string(),
            "-o",
        ])
        .arg(target)
        .arg("--")
        .arg(source)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command.spawn()?;
    let result = loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break Ok(()),
            Ok(Some(_)) => break Err(ImageJobError::Invalid("cwebp could not encode this image.")),
            Ok(None) => {
                if let Err(error) = job.check() {
                    break Err(error);
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(error) => break Err(error.into()),
        }
    };
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

fn encode(
    image: &DynamicImage,
    output: &mut BufWriter<File>,
    format: RasterImageFormat,
    quality: u8,
    png_compression: CompressionType,
) -> Result<(), ImageJobError> {
    match format {
        RasterImageFormat::Jpeg => {
            let rgb =
                if image.color().has_alpha() {
                    let rgba = image.to_rgba8();
                    image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
                        let [r, g, b, alpha] = rgba.get_pixel(x, y).0.map(u16::from);
                        image::Rgb([r, g, b].map(|channel| {
                            ((channel * alpha + 255 * (255 - alpha) + 127) / 255) as u8
                        }))
                    })
                } else {
                    image.to_rgb8()
                };
            rgb.write_with_encoder(JpegEncoder::new_with_quality(output, quality))?;
        }
        RasterImageFormat::Png => image.write_with_encoder(PngEncoder::new_with_quality(
            output,
            png_compression,
            FilterType::Adaptive,
        ))?,
        RasterImageFormat::WebP => image
            .to_rgba8()
            .write_with_encoder(WebPEncoder::new_lossless(output))?,
        RasterImageFormat::Bmp => image.to_rgba8().write_to(output, ImageFormat::Bmp)?,
        RasterImageFormat::Tiff => image.write_to(output, ImageFormat::Tiff)?,
        RasterImageFormat::Gif => image.to_rgba8().write_to(output, ImageFormat::Gif)?,
    }
    Ok(())
}
