use super::{encode::publish, *};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoFormat {
    Mp4,
    Mkv,
    Mov,
    Webm,
    Avi,
}

impl VideoFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Mkv => "mkv",
            Self::Mov => "mov",
            Self::Webm => "webm",
            Self::Avi => "avi",
        }
    }

    fn muxer(self) -> &'static str {
        if matches!(self, Self::Mkv) {
            "matroska"
        } else {
            self.extension()
        }
    }

    pub(super) fn can_copy(self, info: &VideoInfo, video: &Stream) -> bool {
        let codec = video.codec_name.as_deref();
        match self {
            Self::Mkv => true,
            Self::Mp4 | Self::Mov => {
                matches!(codec, Some("h264" | "hevc" | "av1" | "mpeg4"))
                    && info
                        .audios()
                        .all(|stream| matches!(stream.codec_name.as_deref(), Some("aac" | "mp3")))
            }
            Self::Webm => {
                matches!(codec, Some("vp8" | "vp9" | "av1"))
                    && info.audios().all(|stream| {
                        matches!(stream.codec_name.as_deref(), Some("opus" | "vorbis"))
                    })
            }
            Self::Avi => {
                matches!(codec, Some("mpeg4" | "mjpeg" | "rawvideo"))
                    && info.audios().all(|stream| {
                        matches!(stream.codec_name.as_deref(), Some("mp3" | "pcm_s16le"))
                    })
            }
        }
    }

    pub(super) fn transcode(self, command: &mut Command) -> &'static str {
        command.args([
            "-map",
            "0:v:0",
            "-map",
            "0:a?",
            "-pix_fmt",
            "yuv420p",
            "-threads:v",
            "4",
            "-fps_mode",
            "passthrough",
        ]);
        match self {
            Self::Webm => {
                command.args([
                    "-c:v",
                    "libvpx-vp9",
                    "-crf",
                    "25",
                    "-b:v",
                    "0",
                    "-deadline",
                    "good",
                    "-cpu-used",
                    "3",
                    "-c:a",
                    "libopus",
                    "-b:a",
                    "128k",
                ]);
                "vp9"
            }
            Self::Avi => {
                command.args(["-c:v", "mpeg4", "-q:v", "3", "-c:a", "pcm_s16le"]);
                "mpeg4"
            }
            Self::Mp4 | Self::Mov | Self::Mkv => {
                command.args([
                    "-c:v", "libx264", "-preset", "medium", "-crf", "18", "-c:a", "aac", "-b:a",
                    "160k",
                ]);
                "h264"
            }
        }
    }

    pub(super) fn output(self, command: &mut Command, path: &Path) {
        if matches!(self, Self::Mp4 | Self::Mov) {
            command.args(["-movflags", "+faststart"]);
        }
        command.args(["-f", self.muxer(), "-y"]).arg(path);
    }
}

impl VideoEngine {
    pub fn convert_video(
        &self,
        source: &Path,
        destination: &Path,
        format: VideoFormat,
        copy: bool,
        cancelled: impl Fn() -> bool,
        progress: impl Fn(&'static str),
    ) -> io::Result<ExportResult> {
        require_extension(destination, format.extension())?;
        let source = local_input(source)?;
        let snapshot = source.metadata()?;
        let job = Job::new(&cancelled);
        let input = self.probe(&source, &job)?;
        let video = input.lossless_video()?;
        if !input.chapters.is_empty() {
            return Err(invalid(
                "This conversion currently supports one video, audio tracks, and no chapters.",
            ));
        }
        if copy && !format.can_copy(&input, video) {
            return Err(invalid(
                "This container does not support the selected tracks. Choose another format or allow re-encoding.",
            ));
        }
        let output = StagedOutput::new(destination)?;
        let mut command = self.command(&source);
        command.args(["-map_metadata", "0"]);
        let expected = if copy {
            command.args(["-map", "0", "-c", "copy"]);
            video
                .codec_name
                .as_deref()
                .ok_or_else(|| invalid("The input codec is unknown."))?
        } else {
            command.args(["-start_at_zero", "-map_chapters", "-1"]);
            format.transcode(&mut command)
        };
        format.output(&mut command, output.path());
        progress(if copy {
            "Copying tracks into the new format"
        } else {
            "Encoding the new video format"
        });
        self.timed_output(&job, &mut command, output.path(), input.seconds()?)?;
        progress("Verifying the converted file");
        let result = self.probe(output.path(), &job)?;
        let output_video = result.lossless_video()?;
        if output_video.codec_name.as_deref() != Some(expected)
            || result.audios().count() != input.audios().count()
            || output_video.width != video.width
            || output_video.height != video.height
            || (copy && !input.matches(&result))
        {
            return Err(invalid(
                "The converted file did not preserve the expected tracks or video properties.",
            ));
        }
        result.same_duration(input.seconds()?, 0.15)?;
        if copy {
            let pixels = video
                .pix_fmt
                .as_deref()
                .ok_or_else(|| invalid("The pixel format is unknown."))?;
            if !fingerprints_match(
                &self.fingerprint(&source, &format!("+{pixels}"), &job)?,
                &self.fingerprint(output.path(), &format!("+{pixels}"), &job)?,
            ) {
                return Err(invalid(
                    "Could not verify that the new container preserved all frame and audio timing.",
                ));
            }
        } else {
            self.verify_video_decodes(output.path(), &job)?;
        }
        publish(
            output,
            &source,
            &snapshot,
            &job,
            if copy {
                "Stream copy"
            } else {
                "Video format conversion"
            },
            None,
        )
    }
}

pub(super) fn run_output(job: &Job<'_>, command: &mut Command, path: &Path) -> io::Result<()> {
    if job.run(command, 1024, Some((path, MAX_INPUT)))?.is_some() {
        Ok(())
    } else {
        Err(invalid("The output exceeded the 16 GiB limit."))
    }
}
