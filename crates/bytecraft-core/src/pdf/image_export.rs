use super::{
    CAPTURE_LIMIT, ExportedFiles, PdfError, Qpdf, StagedDirectory, qpdf_path,
    raster::{check_size, validate_image},
};
use image::ImageFormat;
use std::{fs, path::Path, process::Command};

const MAX_IMAGES: usize = 256;
const MAX_PIXELS: u64 = 64_000_000;
const MAX_OUTPUT_BYTES: u64 = 512 * 1024 * 1024;
const MAX_REPORT: u64 = 64 * 1024;
const MAX_PAGES: u32 = 2_000;

impl Qpdf {
    /// Extract embedded images at their original pixel dimensions. JPEG streams
    /// are passed through when Poppler can extract them directly.
    pub fn extract_images(
        &self,
        input: &Path,
        pdfimages: &Path,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<ExportedFiles, PdfError> {
        let operation = self.operation(&cancelled)?;
        let output = StagedDirectory::new(destination)?;
        let (source, pages) = operation.prepare_export(input, &output.path().join("source.pdf"))?;
        if pages > MAX_PAGES {
            return Err(PdfError::InvalidInput(
                "Image extraction supports up to 2,000 PDF pages",
            ));
        }
        let executable = pdfimages.canonicalize()?;
        let mut list = Command::new(&executable);
        list.arg("-list")
            .arg(qpdf_path(&source)?)
            .env("LC_ALL", "C");
        let (status, report) = operation.run_command(&mut list, MAX_REPORT + 1)?;
        if !status.success() {
            return Err(PdfError::ExternalFailed {
                engine: "Poppler image inspector",
                status,
            });
        }
        let expected = count_images(&report)?;
        let mut extract = Command::new(&executable);
        extract
            .args(["-png", "-j", "-p"])
            .arg(qpdf_path(&source)?)
            .arg(qpdf_path(&output.path().join("image"))?);
        let (status, _) = operation.run_command(&mut extract, CAPTURE_LIMIT)?;
        if !status.success() {
            return Err(PdfError::ExternalFailed {
                engine: "Poppler image extractor",
                status,
            });
        }
        drop(source);

        let mut files = 0;
        let mut output_bytes = 0;
        for entry in fs::read_dir(output.path())? {
            operation.check_active()?;
            let entry = entry?;
            let file = entry.path();
            let format = match file.extension().and_then(|extension| extension.to_str()) {
                Some("png") => ImageFormat::Png,
                Some("jpg") => ImageFormat::Jpeg,
                _ => {
                    return Err(PdfError::InvalidOutput(
                        "The extractor returned an unexpected file format",
                    ));
                }
            };
            let metadata = fs::symlink_metadata(&file)?;
            if !metadata.is_file()
                || metadata.len() == 0
                || metadata.len() > MAX_OUTPUT_BYTES - output_bytes
            {
                return Err(PdfError::InvalidOutput(
                    "The extracted images exceeded the output limit or produced an invalid file",
                ));
            }
            validate_image(&file, format)?;
            files += 1;
            output_bytes += metadata.len();
        }
        if files != expected {
            return Err(PdfError::InvalidOutput(
                "The extracted image count did not match the PDF",
            ));
        }
        operation.check_active()?;
        Ok(ExportedFiles {
            directory: output.publish()?,
            files,
            output_bytes,
        })
    }
}

fn count_images(report: &[u8]) -> Result<usize, PdfError> {
    let limit = PdfError::InvalidInput("Extract up to 256 images and 64 megapixels total per job");
    if report.len() as u64 > MAX_REPORT {
        return Err(limit);
    }
    let invalid = || PdfError::InvalidOutput("Poppler returned an invalid image inventory");
    let report = std::str::from_utf8(report).map_err(|_| invalid())?;
    let mut lines = report.lines();
    let header = lines.next().ok_or_else(invalid)?;
    if !header.contains("width") || !header.contains("height") || lines.next().is_none() {
        return Err(invalid());
    }
    let mut count = 0;
    let mut pixels = 0;
    for line in lines.filter(|line| !line.trim().is_empty()) {
        let mut columns = line.split_whitespace().skip(3);
        let parse = |value: Option<&str>| {
            value
                .and_then(|value| value.parse::<u32>().ok())
                .ok_or_else(invalid)
        };
        let width = parse(columns.next())?;
        let height = parse(columns.next())?;
        check_size(width, height)?;
        pixels += u64::from(width) * u64::from(height);
        count += 1;
        if count > MAX_IMAGES || pixels > MAX_PIXELS {
            return Err(limit);
        }
    }
    if count == 0 {
        return Err(PdfError::InvalidInput(
            "This PDF has no embedded raster images",
        ));
    }
    Ok(count)
}
