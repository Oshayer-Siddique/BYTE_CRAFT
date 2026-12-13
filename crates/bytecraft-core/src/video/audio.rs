use super::{encode::publish, *};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioFormat {
    M4a,
    Mp3,
    Wav,
    Flac,
    Opus,
}

impl AudioFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::M4a => "m4a",
            Self::Mp3 => "mp3",
            Self::Wav => "wav",
            Self::Flac => "flac",
            Self::Opus => "opus",
        }
    }

    fn arguments(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::M4a => ("aac", "aac", "ipod"),
            Self::Mp3 => ("libmp3lame", "mp3", "mp3"),
            Self::Wav => ("pcm_f32le", "pcm_f32le", "wav"),
            Self::Flac => ("flac", "flac", "flac"),
            Self::Opus => ("libopus", "opus", "opus"),
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
pub struct AudioExport {
    pub track: u8,
    pub format: AudioFormat,
    pub copy: bool,
    pub kbps: u16,
}

impl VideoEngine {
    pub fn extract_audio(
        &self,
        input: &Path,
        destination: &Path,
        options: AudioExport,
        cancelled: impl Fn() -> bool,
        progress: impl Fn(&'static str),
    ) -> io::Result<ExportResult> {
        let AudioExport {
            track,
            format,
            copy,
            kbps,
        } = options;
        require_extension(destination, format.extension())?;
        let input = local_input(input)?;
        let snapshot = input.metadata()?;
        let job = Job::new(&cancelled);
        let info = self.probe(&input, &job)?;
        let audio = info
            .audios()
            .nth(usize::from(track))
            .ok_or_else(|| invalid("The selected audio track is unavailable."))?;
        let (encoder, codec, muxer) = format.arguments();
        if copy
            && (!matches!(format, AudioFormat::M4a) || audio.codec_name.as_deref() != Some("aac"))
        {
            return Err(invalid(
                "Audio copy is available for AAC tracks saved as M4A.",
            ));
        }
        let staged = StagedOutput::new(destination)?;
        let mut command = self.seek_command(&input, None);
        command.arg("-map").arg(format!("0:a:{track}")).args([
            "-vn",
            "-sn",
            "-dn",
            "-map_chapters",
            "-1",
            "-c:a",
            if copy { "copy" } else { encoder },
        ]);
        if !copy
            && matches!(
                format,
                AudioFormat::M4a | AudioFormat::Mp3 | AudioFormat::Opus
            )
        {
            if !(32..=320).contains(&kbps) {
                return Err(invalid("Choose an audio bitrate from 32 to 320 kb/s."));
            }
            command.arg("-b:a").arg(format!("{kbps}k"));
        }
        if matches!(format, AudioFormat::Flac) {
            command.args(["-sample_fmt", "s32", "-bits_per_raw_sample", "24"]);
        }
        progress("Extracting the selected audio track");
        command.args(["-f", muxer, "-y"]).arg(staged.path());
        self.timed_output(&job, &mut command, staged.path(), info.seconds()?)?;
        let output = self.probe_media(staged.path(), &job, "mov,m4a,mp3,wav,flac,ogg")?;
        if output.streams.len() != 1
            || output.audios().next().and_then(|s| s.codec_name.as_deref()) != Some(codec)
        {
            return Err(invalid(
                "The extracted file did not contain the expected audio codec.",
            ));
        }
        let expected_duration = audio
            .duration
            .as_deref()
            .and_then(|value| value.parse::<f64>().ok())
            .unwrap_or(info.seconds()?);
        output.same_duration(expected_duration, 0.15)?;
        publish(
            staged,
            &input,
            &snapshot,
            &job,
            if copy {
                "Original AAC audio"
            } else {
                "Audio extraction"
            },
            None,
        )
    }
}
