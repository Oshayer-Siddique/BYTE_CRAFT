use super::{convert::run_output, encode::publish, *};
use std::io::Write;

impl VideoEngine {
    pub fn merge_videos(
        &self,
        inputs: &[PathBuf],
        destination: &Path,
        copy: bool,
        cancelled: impl Fn() -> bool,
        progress: impl Fn(&'static str),
    ) -> io::Result<ExportResult> {
        require_extension(destination, "mp4")?;
        if !(2..=8).contains(&inputs.len()) {
            return Err(invalid("Choose between two and eight clips."));
        }
        let job = Job::new(&cancelled);
        let sources = inputs
            .iter()
            .map(|path| {
                let path = local_input(path)?;
                let before = path.metadata()?;
                let info = self.probe(&path, &job)?;
                info.lossless_video()?;
                if info.audios().count() > 1 || !info.chapters.is_empty() {
                    return Err(invalid(
                        "Merge supports clips with up to one audio track and no chapters.",
                    ));
                }
                Ok((path, before, info))
            })
            .collect::<io::Result<Vec<_>>>()?;
        let bytes: u64 = sources.iter().map(|(_, before, _)| before.len()).sum();
        if bytes > MAX_INPUT {
            return Err(invalid("The clips together must be smaller than 16 GiB."));
        }
        let duration = sources.iter().try_fold(0.0, |sum, (_, _, info)| {
            Ok::<_, io::Error>(sum + info.seconds()?)
        })?;
        let with_audio = sources
            .iter()
            .any(|(_, _, info)| info.audios().next().is_some());
        let first = &sources[0].2;
        if copy
            && sources.iter().any(|(_, _, info)| {
                !first.matches(info)
                    || !info
                        .lossless_video()
                        .is_ok_and(|video| VideoFormat::Mp4.can_copy(info, video))
                    || !first.streams.iter().zip(&info.streams).all(|(a, b)| {
                        a.codec_name == b.codec_name
                            && a.avg_frame_rate == b.avg_frame_rate
                            && a.time_base == b.time_base
                            && a.sample_rate == b.sample_rate
                            && a.channels == b.channels
                            && a.extradata_hash == b.extradata_hash
                    })
            })
        {
            return Err(invalid(
                "The clips have different track settings. Choose Match clips and re-encode.",
            ));
        }
        let staged = StagedOutput::new(destination)?;
        let work = tempfile::Builder::new().prefix("merge-").tempdir_in(
            staged
                .path()
                .parent()
                .ok_or_else(|| invalid("No destination folder."))?,
        )?;
        let mut manifest = String::from("ffconcat version 1.0\n");
        let mut workspace_bytes = 0;
        for (index, (path, _, info)) in sources.iter().enumerate() {
            let name = format!("clip-{index}.{}", if copy { "mp4" } else { "mkv" });
            let clip = work.path().join(&name);
            if copy {
                progress("Preparing compatible clips");
                if fs::hard_link(path, &clip).is_err() {
                    let mut reader = fs::File::open(path)?;
                    let mut writer = fs::File::create_new(&clip)?;
                    let mut buffer = vec![0; 1024 * 1024];
                    loop {
                        job.check()?;
                        let bytes = reader.read(&mut buffer)?;
                        if bytes == 0 {
                            break;
                        }
                        writer.write_all(&buffer[..bytes])?;
                    }
                }
            } else {
                progress("Matching clip dimensions, frame rate, and audio");
                let mut command = self.seek_command(path, None);
                let silent = info.audios().next().is_none();
                if with_audio && silent {
                    command.args(["-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo"]);
                }
                command.args(["-map", "0:v:0", "-vf", "scale=1280:720:force_original_aspect_ratio=decrease:force_divisible_by=2,pad=1280:720:(ow-iw)/2:(oh-ih)/2,setsar=1,fps=30",
                    "-c:v", "libx264", "-preset", "fast", "-crf", "18", "-pix_fmt", "yuv420p", "-threads:v", "4", "-filter_threads", "2"]);
                if with_audio {
                    command.args([
                        "-map",
                        if silent { "1:a:0" } else { "0:a:0" },
                        "-af",
                        "apad",
                        "-c:a",
                        "pcm_s16le",
                        "-ar",
                        "48000",
                        "-ac",
                        "2",
                    ]);
                }
                command.arg("-t").arg(info.seconds()?.to_string()).args([
                    "-map_chapters",
                    "-1",
                    "-map_metadata",
                    "-1",
                ]);
                VideoFormat::Mkv.output(&mut command, &clip);
                run_output(&job, &mut command, &clip)?;
            }
            workspace_bytes += clip.metadata()?.len();
            if workspace_bytes > MAX_INPUT {
                return Err(invalid("The merge workspace exceeded 16 GiB."));
            }
            manifest.push_str(&format!("file {name}\n"));
        }
        fs::write(work.path().join("clips.ffconcat"), manifest)?;
        let mut command = Command::new(&self.ffmpeg);
        command
            .current_dir(work.path())
            .args([
                "-v",
                "error",
                "-nostdin",
                "-xerror",
                "-max_alloc",
                "536870912",
                "-protocol_whitelist",
                "file",
                "-f",
                "concat",
                "-safe",
                "1",
                "-i",
            ])
            .arg("clips.ffconcat")
            .args(["-map", "0", "-c", "copy"]);
        if !copy && with_audio {
            command.args(["-c:a", "aac", "-b:a", "160k"]);
        }
        VideoFormat::Mp4.output(&mut command, staged.path());
        progress("Joining clips in order");
        if let Err(error) = self.timed_output(&job, &mut command, staged.path(), duration) {
            if copy && error.kind() == io::ErrorKind::InvalidData {
                return Err(invalid(format!(
                    "Could not join these track timestamps safely. Choose Match clips and re-encode. {error}"
                )));
            }
            return Err(error);
        }
        let merged = self.probe(staged.path(), &job)?;
        merged.same_duration(duration, 0.15 + inputs.len() as f64 * 0.07)?;
        if merged.audios().count() != usize::from(with_audio) {
            return Err(invalid("The merged file is missing its audio track."));
        }
        self.verify_video_decodes(staged.path(), &job)?;
        for (source, before, _) in &sources {
            verify_source(source, before)?;
        }
        let mut result = publish(
            staged,
            &sources[0].0,
            &sources[0].1,
            &job,
            if copy {
                "Fast merge"
            } else {
                "Merge and re-encode"
            },
            None,
        )?;
        if let ExportResult::Saved { input_bytes, .. } = &mut result {
            *input_bytes = bytes;
        }
        Ok(result)
    }
}
