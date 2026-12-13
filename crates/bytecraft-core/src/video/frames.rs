use super::{convert::run_output, encode::publish, *};
use crate::output::StagedDirectory;

#[derive(Clone, Copy, Deserialize)]
pub struct FrameOptions {
    pub start: f64,
    pub end: f64,
    pub interval: f64,
    pub width: Option<u16>,
}

impl VideoEngine {
    pub fn preview_frame(&self, input: &Path, time: f64) -> io::Result<Vec<u8>> {
        let input = local_input(input)?;
        let job = Job {
            deadline: Instant::now() + Duration::from_secs(20),
            cancelled: &|| false,
        };
        let info = self.probe(&input, &job)?;
        let video = info.lossless_video()?;
        if !time.is_finite() || time < 0.0 || time >= info.seconds()? {
            return Err(invalid("Choose a timestamp inside the clip."));
        }
        let width = video.width.unwrap_or_default().min(480);
        let height = video.height.unwrap_or_default();
        let width = width
            .min((1280u64 * u64::from(video.width.unwrap_or_default()) / u64::from(height)) as u32)
            .max(1);
        let work = tempfile::Builder::new()
            .prefix("bytecraft-preview-")
            .tempdir()?;
        let path = work.path().join("preview.png");
        self.png_frame(&input, &path, time, Some(width as u16), &job)?;
        if path.metadata()?.len() > 3 * 1024 * 1024 {
            return Err(invalid("The preview exceeded its size limit."));
        }
        fs::read(path)
    }

    pub fn extract_frames(
        &self,
        input: &Path,
        destination: &Path,
        options: FrameOptions,
        cancelled: impl Fn() -> bool,
        progress: impl Fn(&'static str),
    ) -> io::Result<ExportResult> {
        let input = local_input(input)?;
        let before = input.metadata()?;
        let job = Job::new(&cancelled);
        let info = self.probe(&input, &job)?;
        let video = info.lossless_video()?;
        let duration = info.seconds()?;
        if !options.start.is_finite()
            || options.start < 0.0
            || options.start >= duration
            || options.width.is_some_and(|w| {
                !(64..=1920).contains(&w) || u32::from(w) > video.width.unwrap_or_default()
            })
        {
            return Err(invalid(
                "Choose a timestamp inside the clip and a thumbnail width no larger than the source.",
            ));
        }
        progress("Extracting and verifying PNG frames");
        if options.interval == 0.0 {
            require_extension(destination, "png")?;
            let stage = StagedOutput::new(destination)?;
            self.png_frame(&input, stage.path(), options.start, options.width, &job)?;
            return publish(stage, &input, &before, &job, "PNG frame", None);
        }
        if !options.interval.is_finite()
            || options.interval < 0.1
            || !options.end.is_finite()
            || options.end <= options.start
            || options.end > duration + 0.000_001
        {
            return Err(invalid(
                "Choose a valid range and an interval of at least 0.1 seconds.",
            ));
        }
        let count = ((options.end - options.start) / options.interval).ceil();
        if count > 60.0 {
            return Err(invalid(
                "Choose a larger interval to export at most 60 frames.",
            ));
        }
        let stage = StagedDirectory::new(destination)?;
        let mut output_bytes = 0;
        for index in 0..count as u32 {
            let time = options.start + f64::from(index) * options.interval;
            if time >= options.end {
                break;
            }
            let frame = stage.path().join(format!("frame-{:03}.png", index + 1));
            self.png_frame(&input, &frame, time, options.width, &job)?;
            output_bytes += frame.metadata()?.len();
            if output_bytes > 512 * 1024 * 1024 {
                return Err(invalid("The frame export exceeded 512 MiB."));
            }
        }
        if output_bytes == 0 {
            return Err(invalid("The range did not contain an exportable frame."));
        }
        job.check()?;
        verify_source(&input, &before)?;
        Ok(ExportResult::Saved {
            path: stage.publish()?,
            input_bytes: before.len(),
            output_bytes,
            method: "PNG frame sequence",
            target_bytes: None,
        })
    }

    fn png_frame(
        &self,
        input: &Path,
        output: &Path,
        time: f64,
        width: Option<u16>,
        job: &Job<'_>,
    ) -> io::Result<()> {
        let mut command = self.seek_command(input, Some(time));
        command.args(["-map", "0:v:0", "-an", "-frames:v", "1", "-threads:v", "2"]);
        if let Some(width) = width {
            command
                .arg("-vf")
                .arg(format!("scale={width}:-1:flags=lanczos"));
        }
        command
            .args(["-c:v", "png", "-f", "image2", "-update", "1", "-y"])
            .arg(output);
        run_output(job, &mut command, output)?;
        let file = fs::File::open(output)?;
        let image =
            image::ImageReader::with_format(std::io::BufReader::new(file), image::ImageFormat::Png)
                .decode()
                .map_err(|error| invalid(format!("Invalid PNG frame: {error}")))?;
        if width.is_some_and(|width| image.width() != u32::from(width)) {
            return Err(invalid("The thumbnail did not match the requested width."));
        }
        Ok(())
    }
}
