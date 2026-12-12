use super::{
    CAPTURE_LIMIT, PdfError, PdfResult, Qpdf, StagedOutput,
    geometry::PageObjects,
    images::ImagePdf,
    qpdf_path,
    raster::{check_size, decode_image},
};
use image::{ImageFormat, Rgb};
use std::{num::NonZeroU32, path::Path, process::Command};

/// Region relative to the visible, rotated page, measured from the top-left.
#[derive(Clone, Copy)]
pub struct RedactionArea {
    pub page: NonZeroU32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Qpdf {
    /// Rebuild the complete document from newly written RGB page images.
    pub fn redact(
        &self,
        input: &Path,
        areas: &[RedactionArea],
        pdftocairo: &Path,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        if areas.is_empty()
            || areas.len() > 500
            || areas.iter().any(|area| {
                !(0.0..1.0).contains(&area.x)
                    || !(0.0..1.0).contains(&area.y)
                    || !(0.0001..=1.0).contains(&area.width)
                    || !(0.0001..=1.0).contains(&area.height)
                    || area.x + area.width > 1.0000001
                    || area.y + area.height > 1.0000001
            })
        {
            return Err(PdfError::InvalidInput(
                "Mark between 1 and 500 valid regions inside the pages",
            ));
        }
        let operation = self.operation(&cancelled)?;
        let output = StagedOutput::new(destination)?;
        let (source, pages) = operation.prepare_edit(input, &output)?;
        if pages > 128 || areas.iter().any(|area| area.page.get() > pages) {
            return Err(PdfError::InvalidInput(
                "Redaction supports PDFs up to 128 pages and regions on existing pages",
            ));
        }
        let geometry = PageObjects::read(&operation, &source, pages)?;
        let renderer = pdftocairo.canonicalize()?;
        let job = tempfile::tempdir_in(output.path().parent().expect("staging directory"))?;
        let prefix = job.path().join("raster");
        let path = prefix.with_extension("png");
        let mut pdf = ImagePdf::new(output.path())?;
        for page in 1..=pages {
            operation.check_active()?;
            let (width_points, height_points) = geometry.visible_dimensions(page)?;
            let dpi = (16_000_000f64 / (width_points * height_points)).sqrt() * 72.;
            let dpi = dpi
                .min(300.)
                .min(16_384. * 72. / width_points.max(height_points))
                .floor() as u32;
            if dpi < 120 {
                return Err(PdfError::InvalidInput(
                    "A page is too large to redact at a readable resolution",
                ));
            }
            check_size(
                (width_points * f64::from(dpi) / 72.).ceil() as u32,
                (height_points * f64::from(dpi) / 72.).ceil() as u32,
            )?;
            let number = page.to_string();
            let mut command = Command::new(&renderer);
            command
                .args([
                    "-png",
                    "-singlefile",
                    "-cropbox",
                    "-r",
                    &dpi.to_string(),
                    "-f",
                    &number,
                    "-l",
                    &number,
                ])
                .arg(qpdf_path(&source)?)
                .arg(qpdf_path(&prefix)?);
            let (status, _) = operation.run_command(&mut command, CAPTURE_LIMIT)?;
            if !status.success() {
                return Err(PdfError::ExternalFailed {
                    engine: "PDF page renderer",
                    status,
                });
            }
            let mut image = decode_image(&path, ImageFormat::Png)?.into_rgb8();
            std::fs::remove_file(&path)?;
            let (width, height) = image.dimensions();
            for area in areas.iter().filter(|area| area.page.get() == page) {
                let x0 = ((area.x * f64::from(width)).floor() as u32).saturating_sub(1);
                let y0 = ((area.y * f64::from(height)).floor() as u32).saturating_sub(1);
                let x1 = (((area.x + area.width) * f64::from(width)).ceil() as u32 + 1).min(width);
                let y1 =
                    (((area.y + area.height) * f64::from(height)).ceil() as u32 + 1).min(height);
                for y in y0..y1 {
                    operation.check_active()?;
                    for x in x0..x1 {
                        image.put_pixel(x, y, Rgb([0; 3]));
                    }
                }
            }
            pdf.raster_page(&operation, image, width_points, height_points)?;
        }
        pdf.finish()?;
        operation.publish(output, pages)
    }
}
