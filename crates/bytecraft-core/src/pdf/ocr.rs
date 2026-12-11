use super::{
    CAPTURE_LIMIT, PdfError, PdfResult, Qpdf, StagedOutput,
    geometry::PageObjects,
    normalized_ranges,
    overlay::compose_layers,
    qpdf_path,
    raster::{check_size, decode_image},
};
use image::{ImageFormat, Rgb};
use std::{ffi::OsString, fs, io, ops::RangeInclusive, path::Path, process::Command};

#[derive(Clone, Copy)]
pub enum OcrLanguage {
    English,
    Bangla,
    EnglishBangla,
}

impl OcrLanguage {
    fn code(self) -> &'static str {
        match self {
            Self::English => "eng",
            Self::Bangla => "ben",
            Self::EnglishBangla => "eng+ben",
        }
    }
}

pub struct OcrOptions<'a> {
    pub ranges: Option<&'a [RangeInclusive<u32>]>,
    pub dpi: u16,
    pub language: OcrLanguage,
}

pub struct OcrEngines<'a> {
    pub renderer: &'a Path,
    pub extractor: &'a Path,
    pub tesseract: &'a Path,
}

impl Qpdf {
    pub fn searchable_pdf(
        &self,
        input: &Path,
        options: OcrOptions<'_>,
        engines: OcrEngines<'_>,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        if !(100..=400).contains(&options.dpi) {
            return Err(PdfError::InvalidInput(
                "Choose an OCR resolution from 100 to 400 DPI",
            ));
        }
        let operation = self.operation(&cancelled)?;
        let output = StagedOutput::new(destination)?;
        let (source, total) = operation.prepare_edit(input, &output)?;
        let ranges = options
            .ranges
            .map(|ranges| normalized_ranges(ranges, total))
            .transpose()?
            .unwrap_or_else(|| vec![(1, total)]);
        if ranges
            .iter()
            .map(|(start, end)| u64::from(end - start) + 1)
            .sum::<u64>()
            > 100
        {
            return Err(PdfError::InvalidInput("Choose up to 100 pages per OCR job"));
        }
        let tesseract = engines.tesseract.canonicalize()?;
        let renderer = engines.renderer.canonicalize()?;
        let extractor = engines.extractor.canonicalize()?;
        let document = PageObjects::read(&operation, &source, total)?;
        let work = tempfile::tempdir_in(output.path().parent().expect("staging directory"))?;
        let prefix = work.path().join("page");
        let png = prefix.with_extension("png");
        let mut recognized = Vec::new();
        let mut patched = Vec::new();
        for (start, end) in ranges {
            for page in start..=end {
                operation.check_active()?;
                let range = page.to_string();
                let mut extract = Command::new(&extractor);
                extract
                    .args(["-f", &range, "-l", &range])
                    .arg(qpdf_path(&source)?)
                    .arg("-");
                let (status, text) = operation.run_command(&mut extract, 64 * 1024)?;
                if !status.success() {
                    return Err(PdfError::ExternalFailed {
                        engine: "PDF text extractor",
                        status,
                    });
                }
                if String::from_utf8_lossy(&text)
                    .chars()
                    .any(|ch| !ch.is_whitespace() && !ch.is_control())
                {
                    continue;
                }
                let geometry = document.overlay(page)?;
                let px = |points: f64| (points * f64::from(options.dpi) / 72.).ceil() as u32;
                check_size(px(geometry.width), px(geometry.height))?;
                let dpi = options.dpi.to_string();
                let mut render = Command::new(&renderer);
                render
                    .args([
                        "-png",
                        "-singlefile",
                        "-r",
                        &dpi,
                        "-f",
                        &range,
                        "-l",
                        &range,
                    ])
                    .arg(qpdf_path(&source)?)
                    .arg(qpdf_path(&prefix)?);
                let (status, _) = operation.run_command(&mut render, CAPTURE_LIMIT)?;
                if !status.success() {
                    return Err(PdfError::ExternalFailed {
                        engine: "PDF page renderer",
                        status,
                    });
                }
                let [left, top, width, height] = geometry.visible;
                if left != 0. || top != 0. || width != geometry.width || height != geometry.height {
                    let mut image = decode_image(&png, ImageFormat::Png)?.into_rgb8();
                    let (pixel_width, pixel_height) = image.dimensions();
                    let sx = f64::from(pixel_width) / geometry.width;
                    let sy = f64::from(pixel_height) / geometry.height;
                    let (x0, x1) = (
                        (left * sx).ceil() as u32,
                        ((left + width) * sx).floor() as u32,
                    );
                    let (y0, y1) = (
                        (top * sy).ceil() as u32,
                        ((top + height) * sy).floor() as u32,
                    );
                    for (x, y, pixel) in image.enumerate_pixels_mut() {
                        if x < x0 || x >= x1 || y < y0 || y >= y1 {
                            *pixel = Rgb([255; 3]);
                        }
                    }
                    image.save(&png).map_err(io::Error::other)?;
                }
                let result = work.path().join(format!("text-{page}"));
                let mut ocr = Command::new(&tesseract);
                ocr.arg(qpdf_path(&png)?)
                    .arg(qpdf_path(&result)?)
                    .args([
                        "--dpi",
                        &dpi,
                        "-l",
                        options.language.code(),
                        "-c",
                        "textonly_pdf=1",
                    ])
                    .env("OMP_THREAD_LIMIT", "2");
                if let Some(data) = tesseract
                    .parent()
                    .map(|path| path.join("tessdata"))
                    .filter(|path| path.is_dir())
                {
                    ocr.arg("--tessdata-dir").arg(qpdf_path(&data)?);
                }
                ocr.args(["pdf", "txt"]);
                let (status, _) = operation.run_command(&mut ocr, CAPTURE_LIMIT)?;
                if !status.success() {
                    return Err(PdfError::InvalidInput(
                        "Tesseract could not read the page. Check that the selected language data is installed.",
                    ));
                }
                fs::remove_file(&png)?;
                let text_path = result.with_extension("txt");
                if fs::metadata(&text_path)?.len() > 1024 * 1024 {
                    return Err(PdfError::InvalidOutput(
                        "OCR returned too much text for one page",
                    ));
                }
                let text = fs::read_to_string(&text_path)?;
                if text.trim().is_empty() {
                    continue;
                }
                let layer = result.with_extension("pdf");
                operation.validate_pages(&layer, 1)?;
                recognized.push((page, layer));
                if geometry.needs_trim_patch {
                    patched.push((page, geometry.media_box, geometry.trim_box));
                }
            }
        }
        if recognized.is_empty() {
            return Err(PdfError::InvalidInput(
                "No new text was recognized on the selected pages",
            ));
        }
        let layers = work.path().join("layers.pdf");
        let mut args = vec![OsString::from("--empty"), OsString::from("--pages")];
        for (_, layer) in &recognized {
            args.extend([qpdf_path(layer)?.to_owned(), OsString::from("1")]);
        }
        args.extend([OsString::from("--"), qpdf_path(&layers)?.to_owned()]);
        operation.expect_success(args.iter().map(OsString::as_os_str))?;
        operation.validate_pages(&layers, recognized.len() as u32)?;
        let selected: Vec<_> = recognized.iter().map(|(page, _)| (*page, *page)).collect();
        compose_layers(
            &operation, &source, total, &layers, &selected, patched, output,
        )
    }
}
