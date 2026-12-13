use super::*;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoCodec {
    H264,
    Hevc,
}

impl VideoCodec {
    pub(super) fn encoder(self) -> &'static str {
        match self {
            Self::H264 => "libx264",
            Self::Hevc => "libx265",
        }
    }

    fn codec(self) -> &'static str {
        match self {
            Self::H264 => "h264",
            Self::Hevc => "hevc",
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case", tag = "mode")]
pub enum AudioMode {
    Copy,
    Aac { kbps: u16 },
    Remove,
}

#[derive(Clone, Copy, Deserialize)]
pub struct EncodeOptions {
    pub codec: VideoCodec,
    pub height: Option<u32>,
    pub fps: Option<u32>,
    pub audio: AudioMode,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case", tag = "mode")]
pub enum VideoRate {
    Quality { crf: u8 },
    Bitrate { kbps: u32 },
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum ExportResult {
    Saved {
        path: PathBuf,
        input_bytes: u64,
        output_bytes: u64,
        method: &'static str,
        target_bytes: Option<u64>,
    },
    NoSavings {
        input_bytes: u64,
        target_bytes: Option<u64>,
    },
}

impl VideoRate {
    pub(super) fn apply(self, command: &mut Command) -> io::Result<()> {
        match self {
            VideoRate::Quality { crf } if (14..=40).contains(&crf) => {
                command.arg("-crf").arg(crf.to_string());
            }
            VideoRate::Bitrate { kbps } if (64..=200_000).contains(&kbps) => {
                command.arg("-b:v").arg(format!("{kbps}k"));
            }
            _ => return Err(invalid("Choose a supported quality or bitrate.")),
        }
        Ok(())
    }
}

impl VideoInfo {
    pub(super) fn audios(&self) -> impl Iterator<Item = &Stream> {
        self.streams.iter().filter(|s| s.codec_type == "audio")
    }

    pub(super) fn same_duration(&self, duration: f64, tolerance: f64) -> io::Result<()> {
        if (self.seconds()? - duration).abs() <= tolerance {
            Ok(())
        } else {
            Err(invalid(
                "The saved file did not match the expected duration.",
            ))
        }
    }
}

impl EncodeOptions {
    pub(super) fn check(self, info: &VideoInfo) -> io::Result<()> {
        let video = info.lossless_video()?;
        if !info.chapters.is_empty() {
            return Err(invalid(
                "This encoder does not support videos with chapters yet.",
            ));
        }
        if let Some(height) = self.height
            && (!(144..=4320).contains(&height)
                || height % 2 != 0
                || height > video.height.unwrap_or_default())
        {
            return Err(invalid(
                "Choose an even height up to the original video height.",
            ));
        }
        if self.fps.is_some_and(|fps| !(1..=120).contains(&fps)) {
            return Err(invalid("Choose a frame rate between 1 and 120."));
        }
        match self.audio {
            AudioMode::Aac { kbps } if !(32..=320).contains(&kbps) => {
                Err(invalid("Choose an audio bitrate from 32 to 320 kb/s."))
            }
            AudioMode::Copy
                if !info
                    .audios()
                    .all(|s| s.codec_name.as_deref() == Some("aac")) =>
            {
                Err(invalid(
                    "MP4 audio copy here requires AAC tracks. Choose AAC encoding or remove audio.",
                ))
            }
            _ => Ok(()),
        }
    }

    pub(super) fn video_args(self, command: &mut Command) {
        command.args([
            "-map",
            "0:v:0",
            "-c:v",
            self.codec.encoder(),
            "-preset",
            "medium",
            "-threads:v",
            "4",
            "-pix_fmt",
            "yuv420p",
        ]);
        let mut filters = Vec::new();
        if let Some(height) = self.height {
            filters.push(format!("scale=-2:{height}"));
        }
        if let Some(fps) = self.fps {
            filters.push(format!("fps={fps}"));
        }
        if !filters.is_empty() {
            command.arg("-vf").arg(filters.join(","));
        }
        command.args(["-fps_mode", "passthrough"]);
    }

    pub(super) fn audio_args(self, command: &mut Command) {
        match self.audio {
            AudioMode::Remove => {
                command.arg("-an");
            }
            AudioMode::Copy => {
                command.args(["-map", "0:a?", "-c:a", "copy"]);
            }
            AudioMode::Aac { kbps } => {
                command
                    .args(["-map", "0:a?", "-c:a", "aac", "-b:a"])
                    .arg(format!("{kbps}k"));
            }
        }
    }
}

impl VideoEngine {
    pub fn compress_video(
        &self,
        input: &Path,
        destination: &Path,
        options: EncodeOptions,
        rate: VideoRate,
        cancelled: impl Fn() -> bool,
        progress: impl Fn(&'static str),
    ) -> io::Result<ExportResult> {
        let input = local_input(input)?;
        let job = Job::new(&cancelled);
        let original = self.probe(&input, &job)?;
        options.check(&original)?;
        let snapshot = input.metadata()?;
        require_extension(destination, "mp4")?;
        let staged = StagedOutput::new(destination)?;
        let mut command = self.encode_command(&input, options);
        options.audio_args(&mut command);
        rate.apply(&mut command)?;
        progress("Compressing video");
        mp4(&mut command, staged.path(), options.codec);
        if !self.run_media(
            &job,
            &mut command,
            Some((staged.path(), snapshot.len())),
            original.seconds()?,
        )? {
            return Ok(ExportResult::NoSavings {
                input_bytes: snapshot.len(),
                target_bytes: None,
            });
        }
        let bytes = staged.path().metadata()?.len();
        if bytes >= snapshot.len() {
            return Ok(ExportResult::NoSavings {
                input_bytes: snapshot.len(),
                target_bytes: None,
            });
        }
        progress("Checking the saved video");
        self.validate_encode(staged.path(), &original, options, &job)?;
        publish(staged, &input, &snapshot, &job, "Video compression", None)
    }

    pub(super) fn encode_command(&self, input: &Path, options: EncodeOptions) -> Command {
        let mut command = self.seek_command(input, None);
        command.args([
            "-map_metadata",
            "0",
            "-map_chapters",
            "-1",
            "-filter_threads",
            "2",
        ]);
        options.video_args(&mut command);
        command
    }

    pub(super) fn validate_encode(
        &self,
        path: &Path,
        original: &VideoInfo,
        options: EncodeOptions,
        job: &Job<'_>,
    ) -> io::Result<()> {
        let candidate = self.probe(path, job)?;
        let source = original.lossless_video()?;
        let video = candidate.lossless_video()?;
        let audio_count = if matches!(options.audio, AudioMode::Remove) {
            0
        } else {
            original.audios().count()
        };
        if candidate.audios().count() != audio_count
            || video.codec_name.as_deref() != Some(options.codec.codec())
            || video.height != options.height.or(source.height)
            || (options.height.is_none() && video.width != source.width)
        {
            return Err(invalid(
                "The output did not contain the expected video and audio tracks.",
            ));
        }
        candidate.same_duration(
            original.seconds()?,
            0.15_f64.max(1.0 / f64::from(options.fps.unwrap_or(30))),
        )?;
        self.verify_video_decodes(path, job)
    }

    pub(super) fn verify_video_decodes(&self, path: &Path, job: &Job<'_>) -> io::Result<()> {
        let mut command = self.command(path);
        command.args(["-map", "0:v:0", "-an", "-frames:v", "1", "-f", "null", "-"]);
        job.run(&mut command, 1024, None)?;
        Ok(())
    }
}

pub(super) fn mp4(command: &mut Command, path: &Path, codec: VideoCodec) {
    if matches!(codec, VideoCodec::Hevc) {
        command.args(["-tag:v", "hvc1"]);
    }
    command
        .args(["-movflags", "+faststart", "-f", "mp4", "-y"])
        .arg(path);
}

pub(super) fn publish(
    staged: StagedOutput,
    input: &Path,
    before: &fs::Metadata,
    job: &Job<'_>,
    method: &'static str,
    target_bytes: Option<u64>,
) -> io::Result<ExportResult> {
    let (path, output_bytes) = staged.validate_and_publish(|candidate| {
        job.check()?;
        verify_source(input, before)?;
        let size = candidate.metadata()?.len();
        if size == 0 {
            return Err(invalid("The media encoder produced an empty file."));
        }
        Ok(size)
    })?;
    Ok(ExportResult::Saved {
        path,
        input_bytes: before.len(),
        output_bytes,
        method,
        target_bytes,
    })
}
