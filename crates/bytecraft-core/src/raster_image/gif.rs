use super::*;
use crate::output::StagedDirectory;
use image::{
    AnimationDecoder, Delay, Frame, Frames,
    codecs::gif::{GifDecoder, GifEncoder, Repeat},
};

const MAX_FRAMES: usize = 120;
const MAX_FRAME_PIXELS: u64 = 64_000_000;
const MAX_TOTAL_SOURCE: u64 = 512 * 1024 * 1024;

pub enum GifLoop {
    Once,
    Forever,
    Additional(u16),
}

pub struct GifFramesResult {
    pub directory: PathBuf,
    pub frames: usize,
    pub bytes: u64,
    pub input_bytes: u64,
    pub width: u32,
    pub height: u32,
}

fn frames(bytes: &[u8]) -> Result<(Frames<'_>, (u32, u32)), ImageJobError> {
    if RasterImageFormat::detect(bytes)? != RasterImageFormat::Gif {
        return Err(ImageJobError::Invalid("Choose a GIF animation."));
    }
    let mut decoder = GifDecoder::new(Cursor::new(bytes))?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(192 * 1024 * 1024);
    decoder.set_limits(limits)?;
    let dimensions = decoder.dimensions();
    check_dimensions(dimensions.0, dimensions.1)?;
    Ok((decoder.into_frames(), dimensions))
}

fn check_frames(count: usize, width: u32, height: u32) -> Result<(), ImageJobError> {
    if count > MAX_FRAMES || count as u64 * u64::from(width) * u64::from(height) > MAX_FRAME_PIXELS
    {
        return Err(ImageJobError::Invalid(
            "GIF jobs support at most 120 frames and 64 megapixels across all frames.",
        ));
    }
    Ok(())
}

pub fn create_gif(
    sources: &[PathBuf],
    destination: &Path,
    delay_ms: u16,
    repeat: GifLoop,
    cancelled: impl Fn() -> bool,
) -> Result<ImageResult, ImageJobError> {
    if !(2..=MAX_FRAMES).contains(&sources.len())
        || !(20..=10_000).contains(&delay_ms)
        || !delay_ms.is_multiple_of(10)
    {
        return Err(ImageJobError::Invalid(
            "Choose 2–120 images and a duration of 20–10,000 ms in 10 ms steps.",
        ));
    }
    check_extension(destination, RasterImageFormat::Gif)?;
    let job = ImageJob::new(cancelled);
    let staged = StagedOutput::new(destination)?;
    let mut input_bytes = 0;
    let mut dimensions = None;
    {
        let mut file = BufWriter::new(File::create(staged.path())?);
        let mut encoder = GifEncoder::new_with_speed(&mut file, 8);
        match repeat {
            GifLoop::Once => {}
            GifLoop::Forever => encoder.set_repeat(Repeat::Infinite)?,
            GifLoop::Additional(count) if count > 0 => encoder.set_repeat(Repeat::Finite(count))?,
            GifLoop::Additional(_) => {
                return Err(ImageJobError::Invalid(
                    "Use at least one additional repeat.",
                ));
            }
        }
        for (index, source) in sources.iter().enumerate() {
            let input = job.read(
                source,
                (MAX_TOTAL_SOURCE - input_bytes).min(MAX_SOURCE_BYTES),
            )?;
            input_bytes += input.len() as u64;
            let image = decode(&input)?.1.into_rgba8();
            let (width, height) = image.dimensions();
            if dimensions.is_some_and(|size| size != (width, height)) {
                return Err(ImageJobError::Invalid(
                    "All GIF input images must have the same dimensions.",
                ));
            }
            dimensions = Some((width, height));
            check_frames(sources.len(), width, height)?;
            job.check()?;
            encoder.encode_frame(Frame::from_parts(
                image,
                0,
                0,
                Delay::from_numer_denom_ms(u32::from(delay_ms), 1),
            ))?;
            if index + 1 < sources.len() {
                job.check()?;
            }
        }
        drop(encoder);
        file.flush()?;
    }
    let encoded = job.read(staged.path(), MAX_SOURCE_BYTES)?;
    let (decoded, size) = frames(&encoded)?;
    let mut count = 0;
    for frame in decoded {
        job.check()?;
        frame?;
        count += 1;
        check_frames(count, size.0, size.1)?;
    }
    if Some(size) != dimensions || count != sources.len() {
        return Err(ImageJobError::Invalid(
            "The saved GIF did not match the requested animation.",
        ));
    }
    save_image(
        &job,
        staged,
        ImageResult {
            path: destination.to_path_buf(),
            input_bytes,
            output_bytes: encoded.len() as u64,
            width: size.0,
            height: size.1,
        },
    )
}

pub fn extract_gif_frames(
    source: &Path,
    destination: &Path,
    cancelled: impl Fn() -> bool,
) -> Result<GifFramesResult, ImageJobError> {
    let job = ImageJob::new(cancelled);
    let input = job.read(source, MAX_SOURCE_BYTES)?;
    let (frames, (width, height)) = frames(&input)?;
    let output = StagedDirectory::new(destination)?;
    let mut count = 0;
    let mut bytes = 0;
    for (index, frame) in frames.enumerate() {
        job.check()?;
        check_frames(index + 1, width, height)?;
        let frame = frame?.into_buffer();
        let path = output.path().join(format!("frame-{:03}.png", index + 1));
        {
            let mut file = BufWriter::new(File::create(&path)?);
            frame.write_with_encoder(PngEncoder::new(&mut file))?;
            file.flush()?;
        }
        bytes += validate_candidate(&job, &path, RasterImageFormat::Png, (width, height))?;
        if bytes > 256 * 1024 * 1024 {
            return Err(ImageJobError::Invalid(
                "Extracted GIF frames exceed the 256 MiB output limit.",
            ));
        }
        count += 1;
    }
    if count == 0 {
        return Err(ImageJobError::Invalid("The GIF contains no frames."));
    }
    job.check()?;
    Ok(GifFramesResult {
        directory: output.publish()?,
        frames: count,
        bytes,
        input_bytes: input.len() as u64,
        width,
        height,
    })
}
