use super::*;

pub(super) const FILTER: &str = "filter_units=remove_types=12";
const PACKET_CAPTURE: u64 = 96 * 1024 * 1024;

impl VideoEngine {
    pub fn remove_h264_padding(
        &self,
        input: &Path,
        destination: &Path,
        cancelled: impl Fn() -> bool,
        progress: impl Fn(&'static str),
    ) -> io::Result<LosslessResult> {
        require_extension(destination, "mp4")?;
        let input = local_input(input)?;
        let snapshot = input.metadata()?;
        let input_bytes = snapshot.len();
        let job = Job::new(&cancelled);
        let original = self.probe(&input, &job)?;
        if !original.supports_padding_removal(&input) {
            return Err(invalid(
                "Padding removal supports H.264 MP4 files with compatible AAC audio and no chapters.",
            ));
        }
        let staged = StagedOutput::new(destination)?;
        progress("Removing H.264 bitrate padding");
        let mut command = self.command(&input);
        command
            .args([
                "-map",
                "0",
                "-map_metadata",
                "0",
                "-c",
                "copy",
                "-bsf:v:0",
                FILTER,
                "-movflags",
                "+faststart",
                "-f",
                "mp4",
                "-y",
            ])
            .arg(staged.path());
        if !self.run_media_with_frames(
            &job,
            &mut command,
            Some((staged.path(), input_bytes)),
            original.seconds()?,
            original.approximate_fps(),
        )? {
            return Ok(LosslessResult::NoSavings { input_bytes });
        }
        let output_bytes = staged.path().metadata()?.len();
        if output_bytes >= input_bytes {
            return Ok(LosslessResult::NoSavings { input_bytes });
        }
        progress("Verifying every video and audio packet");
        let output = self.probe(staged.path(), &job)?;
        if !original.matches(&output) || original.seconds()? != output.seconds()? {
            return Err(invalid("Padding removal changed the clip properties."));
        }
        let source = self.packet_hashes(&input, Some(FILTER), &job)?;
        let result = self.packet_hashes(staged.path(), Some(FILTER), &job)?;
        if !packet_hashes_match(&source, &result) {
            return Err(invalid(
                "Padding removal could not verify all packet data and timing.",
            ));
        }
        let (path, ()) = staged.validate_and_publish(|_| {
            job.check()?;
            verify_source(&input, &snapshot)
        })?;
        Ok(LosslessResult::Saved {
            path,
            input_bytes,
            output_bytes,
            method: "H.264 padding removal",
        })
    }

    pub(super) fn packet_hashes(
        &self,
        path: &Path,
        filter: Option<&str>,
        job: &Job<'_>,
    ) -> io::Result<Vec<u8>> {
        let mut command = self.command(path);
        command.args(["-map", "0", "-c", "copy"]);
        if let Some(filter) = filter {
            command.args(["-bsf:v:0", filter]);
        }
        command.args(["-hash", "sha256", "-f", "framehash", "pipe:1"]);
        Ok(job
            .run(&mut command, PACKET_CAPTURE, None)?
            .expect("no candidate limit"))
    }
}

pub(super) fn packet_hashes_match(left: &[u8], right: &[u8]) -> bool {
    fn metadata(bytes: &[u8]) -> Option<Vec<&str>> {
        Some(
            std::str::from_utf8(bytes)
                .ok()?
                .lines()
                .filter(|line| line.starts_with('#') && !line.starts_with("#tb "))
                .collect(),
        )
    }
    let (Some(left_samples), Some(right_samples)) = (samples(left), samples(right)) else {
        return false;
    };
    metadata(left) == metadata(right)
        && left_samples.len() == right_samples.len()
        && left_samples.iter().zip(&right_samples).all(|(a, b)| {
            a.len() == b.len()
                && a.iter().zip(b).all(|(a, b)| {
                    a.bytes == b.bytes
                        && a.hash == b.hash
                        && a.side_data == b.side_data
                        && (a.pts - b.pts).abs() < 0.000_001
                        && (a.dts - b.dts).abs() < 0.000_001
                        && (a.duration - b.duration).abs() < 0.000_001
                })
        })
}

impl VideoInfo {
    pub fn supports_padding_removal(&self, path: &Path) -> bool {
        self.chapters.is_empty()
            && self
                .lossless_video()
                .is_ok_and(|video| video.codec_name.as_deref() == Some("h264"))
            && self
                .audios()
                .all(|audio| audio.codec_name.as_deref() == Some("aac"))
            && path
                .extension()
                .and_then(|value| value.to_str())
                .is_some_and(|value| value.eq_ignore_ascii_case("mp4"))
    }
}
