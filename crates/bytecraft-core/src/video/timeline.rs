use super::{comparison::PREVIEW_BYTES, *};

#[derive(Serialize)]
pub struct PlaybackInfo {
    pub start: f64,
    pub seconds: f64,
    pub duration: f64,
}

#[derive(Serialize)]
pub struct TrimKeyframes {
    pub previous: Option<f64>,
    pub next: Option<f64>,
}

impl VideoEngine {
    pub fn playback_segment(
        &self,
        input: &Path,
        start: f64,
        cancelled: impl Fn() -> bool,
    ) -> io::Result<(PlaybackInfo, Vec<u8>)> {
        let input = local_input(input)?;
        let snapshot = input.metadata()?;
        let job = Job {
            deadline: Instant::now() + Duration::from_secs(25),
            cancelled: &cancelled,
        };
        let media = self.probe(&input, &job)?;
        media.lossless_video()?;
        let duration = media.seconds()?;
        if !start.is_finite() || start < 0.0 || start >= duration {
            return Err(invalid("Choose a point inside the video."));
        }
        let requested = (duration - start).min(12.0);
        let work = tempfile::Builder::new()
            .prefix("bytecraft-playback-")
            .tempdir()?;
        let output = work.path().join("segment.webm");
        let mut command = self.seek_command(&input, Some(start));
        command
            .args(["-map", "0:v:0", "-map", "0:a:0?", "-t"])
            .arg(format!("{requested:.6}"))
            .args([
                "-vf",
                "scale=640:640:force_original_aspect_ratio=decrease:force_divisible_by=2",
                "-filter_threads",
                "2",
                "-c:v",
                "libvpx",
                "-deadline",
                "realtime",
                "-cpu-used",
                "8",
                "-threads:v",
                "4",
                "-pix_fmt",
                "yuv420p",
                "-b:v",
                "850k",
                "-c:a",
                "libopus",
                "-ac",
                "2",
                "-b:a",
                "72k",
                "-f",
                "webm",
                "-y",
            ])
            .arg(&output);
        if job
            .run(&mut command, 1024, Some((&output, PREVIEW_BYTES)))?
            .is_none()
        {
            return Err(invalid("The playback segment exceeded its size limit."));
        }
        let inspected = self.probe(&output, &job)?;
        let seconds = inspected.seconds()?.min(requested);
        if seconds <= 0.0 {
            return Err(invalid("There is no playable frame at this point."));
        }
        job.check()?;
        verify_source(&input, &snapshot)?;
        Ok((
            PlaybackInfo {
                start,
                seconds,
                duration,
            },
            fs::read(output)?,
        ))
    }

    pub fn trim_keyframes(&self, input: &Path, time: f64) -> io::Result<TrimKeyframes> {
        let input = local_input(input)?;
        let job = Job {
            deadline: Instant::now() + Duration::from_secs(8),
            cancelled: &|| false,
        };
        let info = self.probe(&input, &job)?;
        if !time.is_finite() || time < 0.0 || time >= info.seconds()? {
            return Err(invalid("Choose a start inside the video."));
        }
        let origin = info
            .format
            .start_time
            .as_deref()
            .and_then(|value| value.parse::<f64>().ok())
            .filter(|value| value.is_finite())
            .unwrap_or(0.0);
        self.find_keyframes(&input, time, origin, &job)
    }

    pub(super) fn find_keyframes(
        &self,
        input: &Path,
        time: f64,
        origin: f64,
        job: &Job<'_>,
    ) -> io::Result<TrimKeyframes> {
        let mut command = Command::new(&self.ffprobe);
        command
            .args([
                "-v",
                "error",
                "-max_alloc",
                "536870912",
                "-protocol_whitelist",
                "file",
                "-format_whitelist",
                INPUT_FORMATS,
                "-select_streams",
                "v:0",
                "-show_packets",
                "-read_intervals",
            ])
            .arg(format!("{:.6}%+#480", (time + origin).max(0.0)))
            .args([
                "-show_entries",
                "packet=pts_time,flags",
                "-of",
                "json",
                "-i",
            ])
            .arg(input);
        let bytes = job
            .run(&mut command, 512 * 1024, None)?
            .expect("no candidate limit");
        let payload: serde_json::Value = serde_json::from_slice(&bytes)?;
        let mut previous: Option<f64> = None;
        let mut next: Option<f64> = None;
        for packet in payload["packets"].as_array().into_iter().flatten() {
            if !packet["flags"]
                .as_str()
                .is_some_and(|flags| flags.starts_with('K'))
            {
                continue;
            }
            let Some(pts) = packet["pts_time"]
                .as_str()
                .and_then(|p| p.parse::<f64>().ok())
            else {
                continue;
            };
            let seconds = pts - origin;
            if !seconds.is_finite() || seconds < -0.001 {
                continue;
            }
            let seconds = seconds.max(0.0);
            if seconds <= time + 0.000_001 && previous.is_none_or(|prior| seconds > prior) {
                previous = Some(seconds);
            }
            if seconds >= time - 0.000_001 && next.is_none_or(|later| seconds < later) {
                next = Some(seconds);
            }
        }
        Ok(TrimKeyframes { previous, next })
    }
}
