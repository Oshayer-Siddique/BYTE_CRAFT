use super::{convert::run_output, encode::publish, *};

#[derive(Clone, Copy, Deserialize)]
pub struct ClipRange {
    pub start: f64,
    pub end: f64,
}

impl ClipRange {
    pub(super) fn duration(self, info: &VideoInfo) -> io::Result<f64> {
        if !self.start.is_finite()
            || !self.end.is_finite()
            || self.start < 0.0
            || self.end <= self.start
            || self.end > info.seconds()? + 0.000_001
        {
            return Err(invalid(
                "Choose a start and end inside the source duration.",
            ));
        }
        Ok(self.end - self.start)
    }
}

impl VideoEngine {
    pub fn trim_video(
        &self,
        input: &Path,
        destination: &Path,
        range: ClipRange,
        fast: bool,
        cancelled: impl Fn() -> bool,
        progress: impl Fn(&'static str),
    ) -> io::Result<ExportResult> {
        require_extension(destination, "mp4")?;
        let input = local_input(input)?;
        let snapshot = input.metadata()?;
        let job = Job::new(&cancelled);
        let info = self.probe(&input, &job)?;
        let duration = range.duration(&info)?;
        let video = info.lossless_video()?;
        if fast
            && (!VideoFormat::Mp4.can_copy(&info, video)
                || !self.has_start_keyframe(&input, range.start, &job)?)
        {
            return Err(invalid(
                "Fast trim needs MP4-compatible tracks and a start on a keyframe. Choose Accurate trim for this range.",
            ));
        }
        if !info.chapters.is_empty() {
            return Err(invalid("Trimming videos with chapters is unsupported."));
        }
        let staged = StagedOutput::new(destination)?;
        let mut command = self.seek_command(&input, Some(range.start));
        command.arg("-t").arg(format!("{duration:.6}")).args([
            "-map_metadata",
            "0",
            "-map_chapters",
            "-1",
        ]);
        if fast {
            command.args(["-map", "0", "-c", "copy"]);
        } else {
            VideoFormat::Mp4.transcode(&mut command);
        }
        VideoFormat::Mp4.output(&mut command, staged.path());
        progress(if fast {
            "Copying the selected clip"
        } else {
            "Encoding the selected clip"
        });
        run_output(&job, &mut command, staged.path())?;
        let trimmed = self.probe(staged.path(), &job)?;
        trimmed.same_duration(duration, 0.15)?;
        if trimmed.audios().count() != info.audios().count() {
            return Err(invalid("An expected audio track is missing from the clip."));
        }
        self.verify_video_decodes(staged.path(), &job)?;
        publish(
            staged,
            &input,
            &snapshot,
            &job,
            if fast { "Fast trim" } else { "Accurate trim" },
            None,
        )
    }

    fn has_start_keyframe(&self, input: &Path, start: f64, job: &Job<'_>) -> io::Result<bool> {
        let mut command = Command::new(&self.ffprobe);
        command
            .args([
                "-v",
                "error",
                "-protocol_whitelist",
                "file",
                "-format_whitelist",
                INPUT_FORMATS,
                "-select_streams",
                "v:0",
                "-show_packets",
                "-read_intervals",
            ])
            .arg(format!("{start:.6}%+#12"))
            .args([
                "-show_entries",
                "packet=pts_time,flags",
                "-of",
                "json",
                "-i",
            ])
            .arg(input);
        let bytes = job
            .run(&mut command, 64 * 1024, None)?
            .expect("no candidate limit");
        let value: serde_json::Value = serde_json::from_slice(&bytes)?;
        let packet = &value["packets"][0];
        let pts = packet["pts_time"]
            .as_str()
            .and_then(|p| p.parse::<f64>().ok());
        Ok(pts.is_some_and(|p| (p - start).abs() < 0.001)
            && packet["flags"]
                .as_str()
                .is_some_and(|flags| flags.starts_with('K')))
    }
}
