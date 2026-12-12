use super::*;
use std::num::NonZeroU64;

#[derive(Clone, Copy)]
pub enum TargetEncoding<'a> {
    Jpeg,
    WebP(&'a Path),
}

impl TargetEncoding<'_> {
    pub fn format(self) -> RasterImageFormat {
        match self {
            Self::Jpeg => RasterImageFormat::Jpeg,
            Self::WebP(_) => RasterImageFormat::WebP,
        }
    }
}

pub struct ImageTarget<'a> {
    pub bytes: NonZeroU64,
    pub minimum_quality: u8,
    pub allow_resize: bool,
    pub encoding: TargetEncoding<'a>,
}

pub enum TargetResult {
    Saved {
        image: ImageResult,
        target: u64,
        quality: u8,
    },
    Original {
        input_bytes: u64,
        target: u64,
        smallest_candidate: Option<u64>,
    },
}

pub fn compress_to_target(
    source: &Path,
    destination: &Path,
    settings: ImageTarget<'_>,
    cancelled: impl Fn() -> bool,
) -> Result<TargetResult, ImageJobError> {
    if !(1..=100).contains(&settings.minimum_quality) {
        return Err(ImageJobError::Invalid(
            "Choose a minimum quality from 1 to 100.",
        ));
    }
    let job = ImageJob::new(cancelled);
    let input = job.read(source, MAX_SOURCE_BYTES)?;
    let input_bytes = input.len() as u64;
    let target = settings.bytes.get();
    let (source_format, image) = decode(&input)?;
    drop(input);
    job.check()?;
    let output_format = settings.encoding.format();
    if source_format == output_format && input_bytes <= target {
        return Ok(TargetResult::Original {
            input_bytes,
            target,
            smallest_candidate: None,
        });
    }
    check_extension(destination, output_format)?;
    let staged = StagedOutput::new(destination)?;
    let scratch = staged.path().with_file_name("candidate");
    let scales: &[u32] = if settings.allow_resize {
        &[100, 75, 50, 25]
    } else {
        &[100]
    };
    let mut best: Option<(u64, u8, (u32, u32))> = None;
    let mut previous_size = (0, 0);
    for &scale in scales {
        let dimensions = (
            (image.width() * scale / 100).max(1),
            (image.height() * scale / 100).max(1),
        );
        if previous_size == dimensions {
            continue;
        }
        previous_size = dimensions;
        let resized;
        let input_image = if scale == 100 {
            &image
        } else {
            job.check()?;
            resized = resample(image.clone(), dimensions.0, dimensions.1);
            &resized
        };
        let mut qualities = [
            100,
            92,
            84,
            76,
            68,
            60,
            48,
            36,
            24,
            12,
            settings.minimum_quality,
        ];
        qualities.sort_unstable_by(|a, b| b.cmp(a));
        let mut previous_quality = 0;
        for quality in qualities
            .into_iter()
            .filter(|quality| *quality >= settings.minimum_quality)
        {
            if quality == previous_quality {
                continue;
            }
            previous_quality = quality;
            job.check()?;
            match settings.encoding {
                TargetEncoding::Jpeg => {
                    let mut file = BufWriter::new(File::create(&scratch)?);
                    encode(
                        input_image,
                        &mut file,
                        RasterImageFormat::Jpeg,
                        quality,
                        CompressionType::Default,
                    )?;
                    file.flush()?;
                }
                TargetEncoding::WebP(executable) => {
                    encode_webp(&job, input_image, &scratch, executable, quality)?
                }
            }
            let bytes = fs::metadata(&scratch)?.len();
            if bytes <= target || best.is_none_or(|(size, ..)| bytes < size) {
                validate_candidate(&job, &scratch, output_format, dimensions)?;
                fs::copy(&scratch, staged.path())?;
                best = Some((bytes, quality, dimensions));
            }
            if bytes <= target {
                break;
            }
        }
        if best.is_some_and(|(size, ..)| size <= target) {
            break;
        }
    }
    job.check()?;
    let (output_bytes, quality, (width, height)) = best.ok_or(ImageJobError::Invalid(
        "No encoded image candidate was available.",
    ))?;
    if output_bytes >= input_bytes && output_bytes > target {
        return Ok(TargetResult::Original {
            input_bytes,
            target,
            smallest_candidate: Some(output_bytes),
        });
    }
    let output = ImageResult {
        path: destination.to_path_buf(),
        input_bytes,
        output_bytes,
        width,
        height,
    };
    let image = save_image(&job, staged, output)?;
    Ok(TargetResult::Saved {
        image,
        target,
        quality,
    })
}
