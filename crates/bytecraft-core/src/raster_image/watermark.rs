use super::*;
use crate::pdf::{PdfError, capture_svg};

pub enum WatermarkContent<'a> {
    Text {
        text: &'a str,
        color: [u8; 3],
        browser: &'a Path,
    },
    Logo(&'a [u8]),
}

pub struct ImageWatermark<'a> {
    pub content: WatermarkContent<'a>,
    pub x_percent: f64,
    pub y_percent: f64,
    pub width_percent: f64,
    pub opacity: u8,
}

pub fn watermark(
    source: &Path,
    destination: &Path,
    format: RasterImageFormat,
    settings: ImageWatermark<'_>,
    cancelled: impl Fn() -> bool,
) -> Result<ImageResult, ImageJobError> {
    if !(0.0..=100.0).contains(&settings.x_percent)
        || !(0.0..=100.0).contains(&settings.y_percent)
        || !(1.0..=100.0).contains(&settings.width_percent)
        || !(1..=100).contains(&settings.opacity)
    {
        return Err(ImageJobError::Invalid(
            "Choose a valid watermark position, width, and opacity.",
        ));
    }
    let job = ImageJob::new(cancelled);
    let encoding = ImageEncoding {
        format,
        quality: 95,
        compression: None,
    };
    let (staged, result) = candidate(&job, source, destination, encoding, |image| {
        let stamp = match settings.content {
            WatermarkContent::Logo(bytes) if bytes.len() <= 8 * 1024 * 1024 => decode(bytes)?.1,
            WatermarkContent::Logo(_) => {
                return Err(ImageJobError::Invalid("Choose a logo up to 8 MiB."));
            }
            WatermarkContent::Text {
                text,
                color,
                browser,
            } => {
                if text.trim().is_empty()
                    || text.chars().count() > 100
                    || text.chars().any(char::is_control)
                {
                    return Err(ImageJobError::Invalid(
                        "Enter one line of watermark text, up to 100 characters.",
                    ));
                }
                let escaped = text
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;");
                let width = (text.chars().count() as u32 * 68 + 30).min(6900);
                let [r, g, b] = color;
                let svg = format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="140" viewBox="0 0 {width} 140">
                    <text x="50%" y="52%" dominant-baseline="middle" text-anchor="middle" font-family="sans-serif" font-weight="600" font-size="95" fill="rgb({r},{g},{b})">{escaped}</text>
                    </svg>"#
                );
                let png = capture_svg(browser, svg.as_bytes(), None, &|| browser_check(&job))
                    .map_err(browser_error)?;
                let stamp = decode(&png.png)?.1;
                if (stamp.width(), stamp.height()) != png.natural_size {
                    return Err(ImageJobError::Invalid(
                        "Watermark renderer returned unexpected dimensions.",
                    ));
                }
                stamp
            }
        };
        let width = (f64::from(image.width()) * settings.width_percent / 100.)
            .round()
            .max(1.) as u32;
        let height = (f64::from(stamp.height()) * f64::from(width) / f64::from(stamp.width()))
            .round()
            .max(1.) as u32;
        check_dimensions(width, height)?;
        job.check()?;
        let mut stamp = resample(stamp, width, height).into_rgba16();
        for pixel in stamp.pixels_mut() {
            pixel.0[3] = (u32::from(pixel.0[3]) * u32::from(settings.opacity) / 100) as u16;
        }
        let x = (f64::from(image.width()) * settings.x_percent / 100. - f64::from(width) / 2.)
            .round() as i64;
        let y = (f64::from(image.height()) * settings.y_percent / 100. - f64::from(height) / 2.)
            .round() as i64;
        let depth = image.color().bits_per_pixel() / u16::from(image.color().channel_count());
        let mut image = image.into_rgba16();
        image::imageops::overlay(&mut image, &stamp, x, y);
        let image = DynamicImage::ImageRgba16(image);
        Ok(if depth <= 8 {
            DynamicImage::ImageRgba8(image.into_rgba8())
        } else {
            image
        })
    })?;
    save_image(&job, staged, result)
}

pub(super) fn browser_check<C: Fn() -> bool>(job: &ImageJob<C>) -> Result<(), PdfError> {
    job.check().map_err(|error| match error {
        ImageJobError::Cancelled => PdfError::Cancelled,
        _ => PdfError::Timeout,
    })
}

pub(super) fn browser_error(error: PdfError) -> ImageJobError {
    match error {
        PdfError::Cancelled => ImageJobError::Cancelled,
        PdfError::Timeout => ImageJobError::Timeout,
        error => ImageJobError::Browser(error.to_string()),
    }
}
