use super::{Operation, PdfError, PdfResult, Qpdf, StagedOutput, qpdf_path};
use std::{
    ffi::{OsStr, OsString},
    fs,
    path::Path,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompressionMode {
    Lossless,
    Balanced,
    Strong,
    Custom { jpeg_quality: u8 },
}

impl CompressionMode {
    fn jpeg_quality(self) -> Result<Option<u8>, PdfError> {
        match self {
            Self::Lossless => Ok(None),
            Self::Balanced => Ok(Some(85)),
            Self::Strong => Ok(Some(55)),
            Self::Custom { jpeg_quality } if (1..=100).contains(&jpeg_quality) => {
                Ok(Some(jpeg_quality))
            }
            Self::Custom { .. } => Err(PdfError::InvalidInput(
                "JPEG quality must be between 1 and 100",
            )),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum CompressionResult {
    Compressed {
        pdf: PdfResult,
        input_bytes: u64,
        output_bytes: u64,
        jpeg_quality: Option<u8>,
    },
    NoSavings {
        input_bytes: u64,
        candidate_bytes: u64,
    },
}

impl Qpdf {
    pub fn compress_lossless(
        &self,
        input: &Path,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<CompressionResult, PdfError> {
        self.compress(input, CompressionMode::Lossless, destination, cancelled)
    }

    /// Compare lossless compression with an optional JPEG candidate made from the original.
    pub fn compress(
        &self,
        input: &Path,
        mode: CompressionMode,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<CompressionResult, PdfError> {
        let quality = mode.jpeg_quality()?;
        let operation = self.operation(&cancelled)?;
        if quality.is_some() {
            operation.require_jpeg_quality()?;
        }
        let output = StagedOutput::new(destination)?;
        let (source, input_bytes) = operation.snapshot_input(input, output.path())?;
        let (input, pages) = operation.inspect_input(&source, 1)?;
        operation.reject_signatures(&input)?;
        let lossless_size =
            operation.write_compression_candidate(&input, None, output.path(), pages)?;
        let (output, candidate_bytes, jpeg_quality) = if let Some(quality) = quality {
            let alternative = StagedOutput::new(destination)?;
            let jpeg_size = operation.write_compression_candidate(
                &input,
                Some(quality),
                alternative.path(),
                pages,
            )?;
            if jpeg_size < lossless_size {
                (alternative, jpeg_size, Some(quality))
            } else {
                (output, lossless_size, None)
            }
        } else {
            (output, lossless_size, None)
        };
        if candidate_bytes >= input_bytes {
            return Ok(CompressionResult::NoSavings {
                input_bytes,
                candidate_bytes,
            });
        }
        let (path, ()) = output.validate_and_publish(|_| operation.check_active())?;
        Ok(CompressionResult::Compressed {
            pdf: PdfResult {
                path,
                pages,
                output_bytes: candidate_bytes,
            },
            input_bytes,
            output_bytes: candidate_bytes,
            jpeg_quality,
        })
    }
}

impl Operation<'_> {
    fn require_jpeg_quality(&self) -> Result<(), PdfError> {
        let (status, _) = self.run([OsStr::new("--help=--jpeg-quality")])?;
        if !status.success() {
            return Err(PdfError::InvalidInput(
                "Image compression requires QPDF 12.1 or later. Choose Lossless with this QPDF installation.",
            ));
        }
        Ok(())
    }

    fn write_compression_candidate(
        &self,
        input: &Path,
        quality: Option<u8>,
        output: &Path,
        pages: u32,
    ) -> Result<u64, PdfError> {
        let mut args = vec![
            OsString::from("--object-streams=generate"),
            OsString::from("--recompress-flate"),
            OsString::from("--compression-level=9"),
        ];
        if let Some(quality) = quality {
            args.extend([
                OsString::from("--optimize-images"),
                OsString::from("--keep-inline-images"),
                OsString::from(format!("--jpeg-quality={quality}")),
            ]);
        }
        args.extend([qpdf_path(input)?.to_owned(), qpdf_path(output)?.to_owned()]);
        self.expect_success(args.iter().map(OsString::as_os_str))?;
        self.validate_pages(output, pages)?;
        Ok(fs::metadata(output)?.len())
    }
}
