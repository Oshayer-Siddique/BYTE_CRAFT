use super::{
    CAPTURE_LIMIT, PdfError, Qpdf, StagedDirectory, geometry::PageObjects, normalized_ranges,
    qpdf_path,
};
use image::{DynamicImage, ImageFormat, ImageReader, Limits};
use std::{
    fs, io,
    ops::RangeInclusive,
    path::{Path, PathBuf},
    process::Command,
};

const MAX_OUTPUT: u64 = 512 * 1024 * 1024;
const MAX_PAGES: usize = 200;
const MAX_PIXELS: u64 = 16_000_000;
const MAX_SIDE: u32 = 16_384;

#[derive(Debug, Clone)]
pub enum RasterFormat {
    Jpeg {
        quality: u8,
    },
    Png {
        transparent: bool,
    },
    Webp {
        quality: u8,
        lossless: bool,
        transparent: bool,
        encoder: PathBuf,
    },
}

impl RasterFormat {
    fn extension(&self) -> &'static str {
        match self {
            Self::Jpeg { .. } => "jpg",
            Self::Png { .. } => "png",
            Self::Webp { .. } => "webp",
        }
    }

    fn image_format(&self) -> ImageFormat {
        match self {
            Self::Jpeg { .. } => ImageFormat::Jpeg,
            Self::Png { .. } => ImageFormat::Png,
            Self::Webp { .. } => ImageFormat::WebP,
        }
    }
}

pub struct RasterExport<'a> {
    pub ranges: Option<&'a [RangeInclusive<u32>]>,
    pub dpi: u16,
    pub format: RasterFormat,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ExportedFiles {
    pub directory: PathBuf,
    pub files: usize,
    pub output_bytes: u64,
}

impl Qpdf {
    pub fn render_pages(
        &self,
        input: &Path,
        options: RasterExport<'_>,
        pdftocairo: &Path,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<ExportedFiles, PdfError> {
        if !(36..=600).contains(&options.dpi) {
            return Err(PdfError::InvalidInput(
                "Choose a resolution between 36 and 600 DPI",
            ));
        }
        if let RasterFormat::Jpeg { quality } | RasterFormat::Webp { quality, .. } = &options.format
            && !(1..=100).contains(quality)
        {
            return Err(PdfError::InvalidInput(
                "Choose an image quality between 1 and 100",
            ));
        }
        let operation = self.operation(&cancelled)?;
        let output = StagedDirectory::new(destination)?;
        let executable = pdftocairo.canonicalize()?;
        let webp_encoder = match &options.format {
            RasterFormat::Webp { encoder, .. } => Some(encoder.canonicalize()?),
            _ => None,
        };
        let (source, total_pages) =
            operation.prepare_export(input, &output.path().join("input.pdf"))?;
        let ranges = options
            .ranges
            .map(|ranges| normalized_ranges(ranges, total_pages))
            .transpose()?
            .unwrap_or_else(|| vec![(1, total_pages)]);
        let count: u64 = ranges
            .iter()
            .map(|(first, last)| u64::from(last - first) + 1)
            .sum();
        if count > MAX_PAGES as u64 {
            return Err(PdfError::InvalidInput("Export up to 200 pages per job"));
        }
        let document = PageObjects::read(&operation, &source, total_pages)?;
        let mut output_bytes = 0;
        for (first, last) in ranges {
            for page in first..=last {
                operation.check_active()?;
                let (width, height) = document.visible_dimensions(page)?;
                let pixels =
                    |points: f64| (points * f64::from(options.dpi) / 72.0_f64).ceil() as u32;
                check_size(pixels(width), pixels(height))?;
                let prefix = output.path().join(format!("page-{page:04}"));
                let file = prefix.with_extension(options.format.extension());
                let page = page.to_string();
                let mut render = Command::new(&executable);
                render.args([
                    "-singlefile",
                    "-cropbox",
                    "-r",
                    &options.dpi.to_string(),
                    "-f",
                    &page,
                    "-l",
                    &page,
                ]);
                match &options.format {
                    RasterFormat::Jpeg { quality } => {
                        render.args(["-jpeg", "-jpegopt", &format!("quality={quality}")]);
                    }
                    RasterFormat::Png { transparent } | RasterFormat::Webp { transparent, .. } => {
                        render.arg("-png");
                        if *transparent {
                            render.arg("-transp");
                        }
                    }
                }
                render.arg(qpdf_path(&source)?).arg(qpdf_path(&prefix)?);
                let (status, _) = operation.run_command(&mut render, CAPTURE_LIMIT)?;
                if !status.success() {
                    return Err(PdfError::ExternalFailed {
                        engine: "Poppler page renderer",
                        status,
                    });
                }
                if let RasterFormat::Webp {
                    quality, lossless, ..
                } = &options.format
                {
                    let png = prefix.with_extension("png");
                    validate_image(&png, ImageFormat::Png)?;
                    operation.check_active()?;
                    let mut encoder =
                        Command::new(webp_encoder.as_ref().expect("WebP encoder checked"));
                    encoder.arg("-quiet");
                    if *lossless {
                        encoder.args(["-z", "6", "-exact"]);
                    } else {
                        encoder.args(["-q", &quality.to_string()]);
                    }
                    encoder
                        .arg(qpdf_path(&png)?)
                        .arg("-o")
                        .arg(qpdf_path(&file)?);
                    let (status, _) = operation.run_command(&mut encoder, CAPTURE_LIMIT)?;
                    if !status.success() {
                        return Err(PdfError::ExternalFailed {
                            engine: "WebP encoder",
                            status,
                        });
                    }
                    fs::remove_file(png)?;
                }
                let metadata = fs::symlink_metadata(&file)?;
                if !metadata.is_file()
                    || metadata.len() == 0
                    || metadata.len() > MAX_OUTPUT - output_bytes
                {
                    return Err(PdfError::InvalidOutput(
                        "The image export exceeded its output limit or produced an invalid file",
                    ));
                }
                validate_image(&file, options.format.image_format())?;
                output_bytes += metadata.len();
            }
        }
        drop(source);
        operation.check_active()?;
        Ok(ExportedFiles {
            directory: output.publish()?,
            files: count as usize,
            output_bytes,
        })
    }
}

pub(super) fn check_size(width: u32, height: u32) -> Result<(), PdfError> {
    if width == 0
        || height == 0
        || width.max(height) > MAX_SIDE
        || u64::from(width) * u64::from(height) > MAX_PIXELS
    {
        return Err(PdfError::InvalidInput(
            "A page exceeds 16 megapixels or 16,384 pixels per edge. Lower the DPI.",
        ));
    }
    Ok(())
}

pub(super) fn validate_image(path: &Path, expected: ImageFormat) -> Result<(), PdfError> {
    decode_image(path, expected).map(drop)
}

pub(super) fn decode_image(path: &Path, expected: ImageFormat) -> Result<DynamicImage, PdfError> {
    let mut reader = ImageReader::open(path)?.with_guessed_format()?;
    if reader.format() != Some(expected) {
        return Err(PdfError::InvalidOutput(
            "The converter returned the wrong image format",
        ));
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().map_err(io::Error::other)?;
    check_size(image.width(), image.height())?;
    Ok(image)
}
