use super::{
    watermark::{browser_check, browser_error},
    *,
};
use crate::pdf::capture_svg;

const MAX_SVG_BYTES: u64 = 4 * 1024 * 1024;

pub fn is_svg(path: &Path) -> bool {
    if !path
        .extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case("svg"))
    {
        return false;
    }
    let mut prefix = Vec::new();
    File::open(path)
        .and_then(|file| file.take(64 * 1024).read_to_end(&mut prefix))
        .is_ok()
        && prefix
            .windows(5)
            .any(|part| &part[..4] == b"<svg" && (part[4].is_ascii_whitespace() || part[4] == b'>'))
}

fn svg_input<C: Fn() -> bool>(job: &ImageJob<C>, source: &Path) -> Result<Vec<u8>, ImageJobError> {
    if !is_svg(source) {
        return Err(ImageJobError::Invalid("Choose a valid SVG file."));
    }
    let input = job.read(source, MAX_SVG_BYTES)?;
    if std::str::from_utf8(&input).is_err() {
        return Err(ImageJobError::Invalid(
            "SVG conversion supports UTF-8 source files.",
        ));
    }
    Ok(input)
}

pub struct SvgPreview {
    pub width: u32,
    pub height: u32,
    pub png: Vec<u8>,
}

pub fn preview_svg(
    source: &Path,
    browser: &Path,
    cancelled: impl Fn() -> bool,
) -> Result<SvgPreview, ImageJobError> {
    let job = ImageJob::new(cancelled);
    let input = svg_input(&job, source)?;
    let image = capture_svg(browser, &input, Some((520, 420)), &|| browser_check(&job))
        .map_err(browser_error)?;
    decode(&image.png)?;
    Ok(SvgPreview {
        width: image.natural_size.0,
        height: image.natural_size.1,
        png: image.png,
    })
}

pub struct SvgConversion<'a> {
    pub browser: &'a Path,
    pub format: RasterImageFormat,
    pub size: Option<(u32, u32)>,
    pub quality: u8,
}

pub fn convert_svg(
    source: &Path,
    destination: &Path,
    options: SvgConversion<'_>,
    cancelled: impl Fn() -> bool,
) -> Result<ImageResult, ImageJobError> {
    let SvgConversion {
        browser,
        format,
        size,
        quality,
    } = options;
    if !matches!(
        format,
        RasterImageFormat::Png | RasterImageFormat::Jpeg | RasterImageFormat::WebP
    ) {
        return Err(ImageJobError::Invalid(
            "Choose PNG, JPEG, or WebP output for an SVG.",
        ));
    }
    if let Some((width, height)) = size {
        check_dimensions(width, height)?;
    }
    let job = ImageJob::new(cancelled);
    let input = svg_input(&job, source)?;
    let input_bytes = input.len() as u64;
    let image =
        capture_svg(browser, &input, size, &|| browser_check(&job)).map_err(browser_error)?;
    let dimensions = size.unwrap_or(image.natural_size);
    let folder = tempfile::Builder::new()
        .prefix("bytecraft-svg-")
        .tempdir()?;
    let rendered = folder.path().join("rendered.png");
    fs::write(&rendered, image.png)?;
    validate_candidate(&job, &rendered, RasterImageFormat::Png, dimensions)?;
    let encoding = ImageEncoding {
        format,
        quality,
        compression: None,
    };
    let (staged, mut result) = candidate(&job, &rendered, destination, encoding, Ok)?;
    result.input_bytes = input_bytes;
    save_image(&job, staged, result)
}
