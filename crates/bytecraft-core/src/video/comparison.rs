use super::{
    encode::mp4,
    target::{pass, target_budget},
    *,
};

pub(super) const PREVIEW_BYTES: u64 = 14 * 1024 * 1024;

#[derive(Clone, Copy, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SampleGoal {
    Quality { rate: VideoRate },
    Target { bytes: u64 },
}

#[derive(Serialize)]
pub struct SampleEstimate {
    pub start: f64,
    pub seconds: f64,
    pub sample_bytes: u64,
    pub estimated_bytes: u64,
}

pub struct CompressionSample {
    pub estimate: SampleEstimate,
    pub original: Vec<u8>,
    pub compressed: Vec<u8>,
}

impl VideoEngine {
    pub fn compression_sample(
        &self,
        input: &Path,
        options: EncodeOptions,
        goal: SampleGoal,
        start: f64,
        cancelled: impl Fn() -> bool,
        progress: impl Fn(&'static str),
    ) -> io::Result<CompressionSample> {
        let input = local_input(input)?;
        let snapshot = input.metadata()?;
        let job = Job {
            deadline: Instant::now() + Duration::from_secs(90),
            cancelled: &cancelled,
        };
        let info = self.probe(&input, &job)?;
        options.check(&info)?;
        let duration = info.seconds()?;
        if !start.is_finite() || start < 0.0 || duration - start < 0.2 {
            return Err(invalid(
                "Choose a sample start at least 0.2 seconds before the end.",
            ));
        }
        let seconds = (duration - start).min(5.0);
        let work = tempfile::Builder::new()
            .prefix("bytecraft-comparison-")
            .tempdir()?;
        let encoded = work.path().join("sample.mp4");
        let encode = || {
            let mut command = self.seek_command(&input, Some(start));
            command
                .current_dir(work.path())
                .args(["-filter_threads", "2", "-t"])
                .arg(format!("{seconds:.6}"));
            options.video_args(&mut command);
            command
        };
        let mut output = encode();
        options.audio_args(&mut output);
        match goal {
            SampleGoal::Quality { rate } => rate.apply(&mut output)?,
            SampleGoal::Target { bytes } => {
                let (bitrate, _) = target_budget(&info, options, bytes)?;
                let rate = format!("{bitrate}k");
                let mut analysis = encode();
                analysis.args(["-an", "-b:v", &rate]);
                pass(&mut analysis, options.codec, 1);
                analysis.args(["-f", "null", "-"]);
                progress("Analyzing the sample · pass 1");
                job.run(&mut analysis, 1024, None)?;
                output.args(["-b:v", &rate]);
                pass(&mut output, options.codec, 2);
            }
        }
        progress("Encoding the comparison sample");
        mp4(&mut output, &encoded, options.codec);
        if job
            .run(&mut output, 1024, Some((&encoded, 64 * 1024 * 1024)))?
            .is_none()
        {
            return Err(invalid("The encoded comparison sample is too large."));
        }
        let measured = self.probe(&encoded, &job)?.seconds()?.min(seconds);
        let sample_bytes = encoded.metadata()?.len();
        let original_preview = work.path().join("original.webm");
        let compressed_preview = work.path().join("compressed.webm");
        progress("Preparing synchronized picture previews");
        self.comparison_preview(&input, &original_preview, start, measured, &job)?;
        self.comparison_preview(&encoded, &compressed_preview, 0.0, measured, &job)?;
        job.check()?;
        verify_source(&input, &snapshot)?;
        Ok(CompressionSample {
            estimate: SampleEstimate {
                start,
                seconds: measured,
                sample_bytes,
                estimated_bytes: (sample_bytes as f64 * duration / measured).round() as u64,
            },
            original: fs::read(original_preview)?,
            compressed: fs::read(compressed_preview)?,
        })
    }

    fn comparison_preview(
        &self,
        input: &Path,
        output: &Path,
        start: f64,
        seconds: f64,
        job: &Job<'_>,
    ) -> io::Result<()> {
        // Realtime mode preserves the same preview pixels at a much lower CPU cost.
        // Fall back to the denser encoder settings only when the fast proxy hits the size cap.
        for (deadline, speed) in [("realtime", "6"), ("good", "4")] {
            let mut command = self.seek_command(input, Some(start));
            command
                .args(["-map", "0:v:0", "-an", "-t"])
                .arg(format!("{seconds:.6}"))
                .args([
                    "-vf",
                    "scale=640:640:force_original_aspect_ratio=decrease:force_divisible_by=2",
                    "-filter_threads",
                    "2",
                    "-c:v",
                    "libvpx-vp9",
                    "-lossless",
                    "1",
                    "-pix_fmt",
                    "yuv420p",
                    "-deadline",
                    deadline,
                    "-cpu-used",
                    speed,
                    "-threads:v",
                    "4",
                    "-row-mt",
                    "1",
                    "-fps_mode",
                    "passthrough",
                    "-f",
                    "webm",
                    "-y",
                ])
                .arg(output);
            if job
                .run(&mut command, 1024, Some((output, PREVIEW_BYTES)))?
                .is_some()
                && output.metadata()?.len() != 0
            {
                return Ok(());
            }
        }
        Err(invalid(
            "The preview is too large. Choose a different point in the video.",
        ))
    }
}
