use super::*;

#[derive(Serialize)]
pub struct CompressionAdvice {
    pub video_bytes: Option<u64>,
    pub audio_bytes: Option<u64>,
    pub removable_video_fraction: Option<f64>,
    pub samples: u8,
    pub recommended: &'static str,
}

impl VideoEngine {
    pub fn compression_advice(&self, input: &Path) -> io::Result<CompressionAdvice> {
        let input = local_input(input)?;
        let job = Job {
            deadline: Instant::now() + Duration::from_secs(15),
            cancelled: &|| false,
        };
        let media = self.probe(&input, &job)?;
        let duration = media.seconds()?;
        let bytes = |stream: &Stream| {
            let rate = stream.bit_rate.as_deref()?.parse::<u64>().ok()?;
            let time = stream
                .duration
                .as_deref()
                .and_then(|d| d.parse::<f64>().ok())
                .filter(|d| d.is_finite() && *d > 0.0)
                .unwrap_or(duration);
            Some((rate as f64 * time / 8.0).round() as u64)
        };
        let video_bytes = media
            .streams
            .iter()
            .filter(|s| s.codec_type == "video" && s.disposition["attached_pic"] != 1)
            .try_fold(0u64, |sum, s| {
                bytes(s).and_then(|size| sum.checked_add(size))
            });
        let audio_bytes = media.audios().try_fold(0u64, |sum, s| {
            bytes(s).and_then(|size| sum.checked_add(size))
        });
        let mut samples = 0;
        let mut total = 0u64;
        let mut stripped = 0u64;
        if media.supports_padding_removal(&input) {
            let length = duration.min(2.0);
            let positions: &[f64] = if duration < 8.0 {
                &[0.25]
            } else {
                &[0.15, 0.50, 0.80]
            };
            for &position in positions {
                let seek = (duration - length) * position;
                let measured = (|| -> io::Result<(u64, u64)> {
                    Ok((
                        self.sample_h264_size(&input, seek, length, false, &job)?,
                        self.sample_h264_size(&input, seek, length, true, &job)?,
                    ))
                })();
                if let Ok((before, after)) = measured
                    && before > 0
                    && after > 0
                {
                    samples += 1;
                    total += before;
                    stripped += after;
                }
                if job.check().is_err() {
                    break;
                }
            }
        }
        let removable_video_fraction =
            (total > 0).then(|| total.saturating_sub(stripped) as f64 / total as f64);
        let recommended = if removable_video_fraction.is_some_and(|fraction| fraction >= 0.05) {
            "padding"
        } else if media.lossless_video().is_ok_and(|video| {
            matches!(
                video.codec_name.as_deref(),
                Some("rawvideo" | "ffv1" | "huffyuv" | "utvideo" | "prores" | "dnxhd")
            )
        }) {
            "lossless"
        } else if media.lossless_video().is_ok() && media.chapters.is_empty() {
            "target"
        } else {
            "inspect"
        };
        Ok(CompressionAdvice {
            video_bytes,
            audio_bytes,
            removable_video_fraction,
            samples,
            recommended,
        })
    }

    fn sample_h264_size(
        &self,
        input: &Path,
        start: f64,
        duration: f64,
        filtered: bool,
        job: &Job<'_>,
    ) -> io::Result<u64> {
        let mut command = self.seek_command(input, Some(start));
        command
            .args(["-map", "0:v:0", "-an", "-c:v", "copy", "-t"])
            .arg(format!("{duration:.6}"));
        if filtered {
            command.args(["-bsf:v:0", padding::FILTER]);
        }
        command.args(["-f", "h264", "pipe:1"]);
        Ok(job
            .run(&mut command, 12 * 1024 * 1024, None)?
            .expect("no candidate limit")
            .len() as u64)
    }
}
