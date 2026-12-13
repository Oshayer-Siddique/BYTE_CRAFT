use super::{
    encode::{mp4, publish},
    *,
};

impl VideoEngine {
    pub fn compress_to_size(
        &self,
        input: &Path,
        destination: &Path,
        options: EncodeOptions,
        target_bytes: u64,
        cancelled: impl Fn() -> bool,
        progress: impl Fn(&'static str),
    ) -> io::Result<ExportResult> {
        require_extension(destination, "mp4")?;
        let input = local_input(input)?;
        let snapshot = input.metadata()?;
        let input_bytes = snapshot.len();
        let target = Some(target_bytes);
        if !(64 * 1024..=MAX_INPUT).contains(&target_bytes) {
            return Err(invalid("Choose a target from 64 KiB to 16 GiB."));
        }
        if input_bytes <= target_bytes {
            return Ok(ExportResult::NoSavings {
                input_bytes,
                target_bytes: target,
            });
        }
        let job = Job::new(&cancelled);
        let original = self.probe(&input, &job)?;
        options.check(&original)?;
        let duration = original.seconds()?;
        let (mut rate, audio_kbps) = target_budget(&original, options, target_bytes)?;
        let mut best = None;
        for round in 0..3 {
            let staged = StagedOutput::new(destination)?;
            let stats = tempfile::Builder::new()
                .prefix("bytecraft-video-pass-")
                .tempdir()?;
            let mut analysis = self.encode_command(&input, options);
            analysis
                .current_dir(stats.path())
                .args(["-an", "-b:v"])
                .arg(format!("{rate}k"));
            pass(&mut analysis, options.codec, 1);
            analysis.args(["-f", "null", "-"]);
            progress(match round {
                1 => "Attempt 2 · Pass 1 of 2 · Analyzing",
                2 => "Attempt 3 · Pass 1 of 2 · Analyzing",
                _ => "Pass 1 of 2 · Analyzing the video",
            });
            self.run_media(&job, &mut analysis, None, duration)?;
            let mut encode = self.encode_command(&input, options);
            encode
                .current_dir(stats.path())
                .arg("-b:v")
                .arg(format!("{rate}k"));
            pass(&mut encode, options.codec, 2);
            options.audio_args(&mut encode);
            mp4(&mut encode, staged.path(), options.codec);
            progress(match round {
                1 => "Attempt 2 · Pass 2 of 2 · Encoding",
                2 => "Attempt 3 · Pass 2 of 2 · Encoding",
                _ => "Pass 2 of 2 · Encoding to the target size",
            });
            let measured = self.run_media(
                &job,
                &mut encode,
                Some((staged.path(), input_bytes)),
                duration,
            )?;
            let bytes = staged.path().metadata()?.len();
            if measured && bytes > 0 && bytes < input_bytes {
                progress("Verifying the compressed copy");
                self.validate_encode(staged.path(), &original, options, &job)?;
                let better = best.as_ref().is_none_or(|(_, previous)| {
                    if bytes <= target_bytes {
                        *previous > target_bytes || bytes > *previous
                    } else {
                        *previous > target_bytes && bytes < *previous
                    }
                });
                if better {
                    best = Some((staged, bytes));
                }
                // Small undershoots are useful headroom for muxing and bitrate variation.
                if bytes <= target_bytes && bytes as f64 >= target_bytes as f64 * 0.90 {
                    break;
                }
            }
            if bytes == 0 {
                break;
            }
            let audio_bytes = audio_kbps * 1000.0 * duration / 8.0;
            let ratio = ((target_bytes as f64 * 0.97 - audio_bytes)
                / (bytes as f64 - audio_bytes).max(1.0))
            .clamp(0.35, 1.55);
            let next = (f64::from(rate) * ratio).round().clamp(48.0, 200_000.0) as u32;
            if next.abs_diff(rate) < 2 {
                break;
            }
            rate = next;
        }
        match best {
            Some((stage, _)) => publish(
                stage,
                &input,
                &snapshot,
                &job,
                "Two-pass target size",
                target,
            ),
            None => Ok(ExportResult::NoSavings {
                input_bytes,
                target_bytes: target,
            }),
        }
    }
}

pub(super) fn target_budget(
    original: &VideoInfo,
    options: EncodeOptions,
    target_bytes: u64,
) -> io::Result<(u32, f64)> {
    if !(64 * 1024..=MAX_INPUT).contains(&target_bytes) {
        return Err(invalid("Choose a target from 64 KiB to 16 GiB."));
    }
    let duration = original.seconds()?;
    let audio_kbps = match options.audio {
            AudioMode::Remove => 0.0,
            AudioMode::Aac { kbps } => f64::from(kbps) * original.audios().count() as f64,
            AudioMode::Copy => original.audios().try_fold(0.0, |total, stream| {
                stream.bit_rate.as_deref().and_then(|s| s.parse::<u64>().ok()).filter(|v| *v > 0)
                    .map(|v| total + v as f64 / 1000.0)
                    .ok_or_else(|| invalid("The original audio bitrate is unavailable. Choose an AAC bitrate or remove audio."))
            })?,
        };
    let budget = target_bytes as f64 * 0.965 * 8.0 / (duration * 1000.0);
    if budget - audio_kbps < 48.0 {
        return Err(invalid(
            "This target leaves too little room for video. Increase the size or lower the audio bitrate.",
        ));
    }
    let rate = (budget - audio_kbps).floor().clamp(48.0, 200_000.0) as u32;
    Ok((rate, audio_kbps))
}

pub(super) fn pass(command: &mut Command, codec: VideoCodec, number: u8) {
    match codec {
        VideoCodec::H264 => {
            command
                .arg("-pass")
                .arg(number.to_string())
                .args(["-passlogfile", "bytecraft-pass"]);
        }
        VideoCodec::Hevc => {
            command.arg("-x265-params").arg(format!(
                "pass={number}:stats=bytecraft-pass:pools=4:frame-threads=2"
            ));
        }
    }
}
