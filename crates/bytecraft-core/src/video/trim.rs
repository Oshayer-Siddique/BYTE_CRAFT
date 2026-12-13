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
        let origin = info
            .format
            .start_time
            .as_deref()
            .and_then(|value| value.parse::<f64>().ok())
            .filter(|value| value.is_finite())
            .unwrap_or(0.0);
        if fast
            && (!VideoFormat::Mp4.can_copy(&info, video)
                || !self
                    .find_keyframes(&input, range.start, origin, &job)?
                    .previous
                    .is_some_and(|time| (time - range.start).abs() < 0.001))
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
}
