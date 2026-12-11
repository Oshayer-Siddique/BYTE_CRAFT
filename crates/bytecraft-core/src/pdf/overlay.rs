use super::{
    Operation, PdfError, PdfResult, Qpdf, StagedOutput,
    document::chromium,
    format_ranges,
    geometry::{overlay_page, patch_trim_box, patch_trim_boxes},
    qpdf_path,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{ImageFormat, ImageReader};
use std::{ffi::OsStr, io::Cursor, num::NonZeroU32, path::Path};

pub const MAX_OVERLAY_IMAGE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Copy)]
pub struct OverlayPosition {
    pub page: NonZeroU32,
    /// Center of the overlay, measured from the visible top-left as fractions of page size.
    pub x: f64,
    pub y: f64,
    pub degrees: f64,
}

#[derive(Debug, Clone, Copy)]
pub enum OverlayFont {
    Sans,
    Serif,
    Mono,
}

impl OverlayFont {
    pub fn css(self) -> &'static str {
        match self {
            Self::Sans => "sans-serif",
            Self::Serif => "serif",
            Self::Mono => "monospace",
        }
    }
}

pub struct TextOverlay<'a> {
    pub text: &'a str,
    pub font: OverlayFont,
    pub size_points: f64,
    pub color: [u8; 3],
}

pub struct ImageOverlay<'a> {
    pub bytes: &'a [u8],
    /// Relative to the visible page width before rotation.
    pub width_fraction: f64,
}

impl Qpdf {
    pub fn add_text(
        &self,
        input: &Path,
        position: OverlayPosition,
        text: TextOverlay<'_>,
        browser: &Path,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        let fragment = text_fragment(&text)?;
        let operation = self.operation(&cancelled)?;
        apply_overlay(
            &operation,
            input,
            position,
            |_| fragment.replacen("<span ", "<span id=\"placement\" ", 1),
            browser,
            destination,
        )
    }

    pub fn add_image(
        &self,
        input: &Path,
        position: OverlayPosition,
        image: ImageOverlay<'_>,
        browser: &Path,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        let operation = self.operation(&cancelled)?;
        operation.check_active()?;
        let data_uri = image_data_uri(&image)?;
        apply_overlay(
            &operation,
            input,
            position,
            |page_width| {
                let width = page_width * image.width_fraction;
                format!(
                    r#"<img id="placement" style="width:{width:.6}pt;height:auto" src="{data_uri}" alt="">"#
                )
            },
            browser,
            destination,
        )
    }
}

pub(super) fn image_data_uri(image: &ImageOverlay<'_>) -> Result<String, PdfError> {
    if image.bytes.len() > MAX_OVERLAY_IMAGE_BYTES || !(0.01..=1.0).contains(&image.width_fraction)
    {
        return Err(PdfError::InvalidInput(
            "Choose an image up to 8 MiB and a width between 1% and 100%",
        ));
    }
    let (format, mime) = match image::guess_format(image.bytes) {
        Ok(ImageFormat::Png) => (ImageFormat::Png, "image/png"),
        Ok(ImageFormat::Jpeg) => (ImageFormat::Jpeg, "image/jpeg"),
        Ok(ImageFormat::WebP) => (ImageFormat::WebP, "image/webp"),
        _ => return Err(PdfError::InvalidInput("Choose a PNG, JPEG, or WebP image")),
    };
    let (width, height) = ImageReader::with_format(Cursor::new(image.bytes), format)
        .into_dimensions()
        .map_err(|_| PdfError::InvalidInput("The image could not be read"))?;
    if width == 0
        || height == 0
        || width.max(height) > 16_384
        || u64::from(width) * u64::from(height) > 16_000_000
    {
        return Err(PdfError::InvalidInput(
            "Images must fit within 16 megapixels and 16,384 pixels per side",
        ));
    }

    Ok(format!(
        "data:{mime};base64,{}",
        STANDARD.encode(image.bytes)
    ))
}

pub(super) fn text_fragment(text: &TextOverlay<'_>) -> Result<String, PdfError> {
    if text.text.trim().is_empty()
        || text.text.len() > 8_000
        || text
            .text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        || !(6.0..=144.0).contains(&text.size_points)
    {
        return Err(PdfError::InvalidInput(
            "Enter some text and choose a font size between 6 and 144 pt",
        ));
    }

    let [r, g, b] = text.color;
    let escaped = text
        .text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    Ok(format!(
        r#"<span style="font-family:{};font-size:{}pt;line-height:1.2;color:#{r:02x}{g:02x}{b:02x};white-space:pre">{escaped}</span>"#,
        text.font.css(),
        text.size_points,
    ))
}

fn apply_overlay(
    operation: &Operation<'_>,
    input: &Path,
    position: OverlayPosition,
    fragment: impl FnOnce(f64) -> String,
    browser: &Path,
    destination: &Path,
) -> Result<PdfResult, PdfError> {
    if ![position.x, position.y]
        .iter()
        .all(|x| (0.0..=1.0).contains(x))
        || !(-180.0..=180.0).contains(&position.degrees)
    {
        return Err(PdfError::InvalidInput(
            "Choose a valid position and rotation on the page",
        ));
    }
    let output = StagedOutput::new(destination)?;
    let (source, pages) = operation.prepare_edit(input, &output)?;
    let number = position.page.get();
    if number > pages {
        return Err(PdfError::InvalidInput(
            "The selected page is outside the PDF",
        ));
    }
    let page = overlay_page(operation, &source, pages, number)?;
    let (width, height) = (page.width, page.height);
    if ![width, height]
        .iter()
        .all(|size| (3.0..=3456.0).contains(size))
    {
        return Err(PdfError::InvalidInput(
            "Placement supports PDF pages from 3 to 3,456 points per side",
        ));
    }
    let [left, top, visible_width, visible_height] = page.visible;
    let fragment = fragment(visible_width);
    let x = left + visible_width * position.x;
    let y = top + visible_height * position.y;
    let degrees = position.degrees;
    let html = format!(
        r#"<!doctype html><html><head><meta charset="utf-8">
      <meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'">
      <style>
        @page {{ size: {width:.6}pt {height:.6}pt; margin: 0 }}
        html, body {{ margin: 0; padding: 0 }}
        #placement {{ position: absolute; left: {x:.6}pt; top: {y:.6}pt;
          transform: translate(-50%, -50%) rotate({degrees:.6}deg); width: max-content }}
      </style></head><body>{fragment}</body></html>"#
    );
    let layout = format!(
        r#"(async () => {{
          const element = document.getElementById('placement');
          await document.fonts.ready;
          if (element instanceof HTMLImageElement) {{
            try {{ await element.decode(); }}
            catch {{ throw new Error('The image could not be decoded. Choose a valid PNG, JPEG, or WebP file.'); }}
          }}
          const scale = 4 / 3;
          const box = element.getBoundingClientRect();
          if (box.left < {left} * scale - 0.05 || box.top < {top} * scale - 0.05 ||
              box.right > ({left} + {visible_width}) * scale + 0.05 ||
              box.bottom > ({top} + {visible_height}) * scale + 0.05) {{
            throw new Error('The item extends past the page edge. Move it inward or make it smaller.');
          }}
          return 'ready';
        }})()"#,
    );
    let directory = output
        .path()
        .parent()
        .expect("staged output has a directory");
    let stamp = tempfile::NamedTempFile::new_in(directory)?.into_temp_path();
    let profile = tempfile::Builder::new()
        .prefix("bytecraft-browser-")
        .tempdir()?;
    chromium::render(
        operation,
        browser,
        profile.path(),
        &html,
        &layout,
        None,
        &stamp,
    )?;
    operation.validate_pages(&stamp, 1)?;

    // QPDF positions overlays in the trim box. Using the full media box during
    // composition preserves the original page's coordinates and hidden content.
    let full_page = tempfile::NamedTempFile::new_in(directory)?.into_temp_path();
    let composite = tempfile::NamedTempFile::new_in(directory)?.into_temp_path();
    let (base, target) = if page.needs_trim_patch {
        patch_trim_box(
            operation,
            &source,
            pages,
            number,
            Some(page.media_box),
            &full_page,
        )?;
        (full_page.as_ref(), composite.as_ref())
    } else {
        (source.as_ref(), output.path())
    };
    let selection = format!("--to={number}");
    operation.expect_success([
        qpdf_path(base)?,
        OsStr::new("--overlay"),
        qpdf_path(&stamp)?,
        OsStr::new(&selection),
        OsStr::new("--"),
        qpdf_path(target)?,
    ])?;
    if page.needs_trim_patch {
        patch_trim_box(
            operation,
            &composite,
            pages,
            number,
            page.trim_box,
            output.path(),
        )?;
    }
    operation.publish(output, pages)
}

type TrimPatch = (u32, [f64; 4], Option<[f64; 4]>);

pub(super) fn compose_layers(
    operation: &Operation<'_>,
    source: &Path,
    total: u32,
    stamp: &Path,
    ranges: &[(u32, u32)],
    patched: Vec<TrimPatch>,
    output: StagedOutput,
) -> Result<PdfResult, PdfError> {
    let directory = output
        .path()
        .parent()
        .expect("staged output has a directory");
    let full_page = tempfile::NamedTempFile::new_in(directory)?.into_temp_path();
    let composite = tempfile::NamedTempFile::new_in(directory)?.into_temp_path();
    let (base, target) = if patched.is_empty() {
        (source, output.path())
    } else {
        patch_trim_boxes(
            operation,
            source,
            total,
            patched
                .iter()
                .map(|(number, media, _)| (*number, Some(*media))),
            &full_page,
        )?;
        (full_page.as_ref(), composite.as_ref())
    };
    let selection = format!("--to={}", format_ranges(ranges));
    operation.expect_success([
        qpdf_path(base)?,
        OsStr::new("--overlay"),
        qpdf_path(stamp)?,
        OsStr::new(&selection),
        OsStr::new("--"),
        qpdf_path(target)?,
    ])?;
    if !patched.is_empty() {
        patch_trim_boxes(
            operation,
            &composite,
            total,
            patched.into_iter().map(|(number, _, trim)| (number, trim)),
            output.path(),
        )?;
    }
    operation.publish(output, total)
}
