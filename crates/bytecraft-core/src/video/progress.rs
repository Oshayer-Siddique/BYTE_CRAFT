use super::*;
use std::io::{BufRead, BufReader};

#[derive(Clone, Debug, Serialize)]
pub struct ProgressUpdate {
    pub percent: u8,
    pub processed_seconds: f64,
    pub duration_seconds: f64,
    pub eta_seconds: Option<u64>,
}

type ProgressObserver = dyn Fn(ProgressUpdate) + Send + Sync;

#[derive(Clone, Copy)]
pub(super) struct ProgressMeter<'a> {
    duration: f64,
    frame_rate: Option<f64>,
    observer: &'a ProgressObserver,
}

impl VideoEngine {
    pub fn with_progress(
        mut self,
        observe: impl Fn(ProgressUpdate) + Send + Sync + 'static,
    ) -> Self {
        self.progress = Some(Box::new(observe));
        self
    }

    pub(super) fn run_media(
        &self,
        job: &Job<'_>,
        command: &mut Command,
        candidate: Option<(&Path, u64)>,
        duration: f64,
    ) -> io::Result<bool> {
        self.run_media_with_frames(job, command, candidate, duration, None)
    }

    pub(super) fn run_media_with_frames(
        &self,
        job: &Job<'_>,
        command: &mut Command,
        candidate: Option<(&Path, u64)>,
        duration: f64,
        frame_rate: Option<f64>,
    ) -> io::Result<bool> {
        let meter = self
            .progress
            .as_deref()
            .filter(|_| duration.is_finite() && duration > 0.0)
            .map(|observer| ProgressMeter {
                duration,
                frame_rate,
                observer,
            });
        if meter.is_some() {
            command.args(["-nostats", "-stats_period", "0.5", "-progress", "pipe:1"]);
        }
        Ok(job.run_inner(command, 1024, candidate, meter)?.is_some())
    }

    pub(super) fn timed_output(
        &self,
        job: &Job<'_>,
        command: &mut Command,
        path: &Path,
        duration: f64,
    ) -> io::Result<()> {
        if self.run_media(job, command, Some((path, MAX_INPUT)), duration)? {
            Ok(())
        } else {
            Err(invalid("The output exceeded the 16 GiB limit."))
        }
    }
}

impl ProgressMeter<'_> {
    pub(super) fn read(&self, input: impl Read) -> io::Result<Vec<u8>> {
        let mut input = BufReader::new(input);
        let started = Instant::now();
        let mut seconds = 0.0_f64;
        let mut speed = None;
        let mut frames = 0_u64;
        let mut line = Vec::new();
        loop {
            line.clear();
            let count = input.by_ref().take(2048).read_until(b'\n', &mut line)?;
            if count == 0 {
                break;
            }
            if !line.ends_with(b"\n") {
                loop {
                    line.clear();
                    if input.by_ref().take(2048).read_until(b'\n', &mut line)? == 0
                        || line.ends_with(b"\n")
                    {
                        break;
                    }
                }
                continue;
            }
            let Ok(record) = std::str::from_utf8(&line) else {
                continue;
            };
            let Some((field, value)) = record.trim().split_once('=') else {
                continue;
            };
            match field {
                "frame" => {
                    if let Ok(frame) = value.trim().parse::<u64>() {
                        frames = frame;
                    }
                }
                "out_time_us" => {
                    if let Ok(us) = value.parse::<i64>() {
                        seconds = seconds.max((us as f64 / 1_000_000.0).clamp(0.0, self.duration));
                    }
                }
                "speed" => {
                    speed = value
                        .strip_suffix('x')
                        .and_then(|value| value.trim().parse::<f64>().ok())
                        .filter(|value| value.is_finite() && *value > 0.0)
                }
                "progress" => {
                    let frame_time = self.frame_rate.map_or(0.0, |fps| frames as f64 / fps);
                    let processed = if seconds > 0.0 {
                        seconds
                    } else {
                        frame_time.min(self.duration)
                    };
                    let elapsed = started.elapsed().as_secs_f64();
                    let rate = speed.or_else(|| {
                        (elapsed >= 2.0 && processed > 0.0).then_some(processed / elapsed)
                    });
                    let eta_seconds = rate
                        .filter(|_| elapsed >= 2.0 && processed > 0.0 && processed < self.duration)
                        .map(|rate| ((self.duration - processed) / rate).ceil() as u64)
                        .filter(|seconds| *seconds <= 24 * 60 * 60);
                    if processed > 0.0 || value == "end" {
                        (self.observer)(ProgressUpdate {
                            percent: ((processed / self.duration) * 100.0)
                                .floor()
                                .clamp(0.0, 99.0) as u8,
                            processed_seconds: processed,
                            duration_seconds: self.duration,
                            eta_seconds,
                        });
                    }
                }
                _ => {}
            }
        }
        Ok(Vec::new())
    }
}

impl VideoInfo {
    pub(super) fn approximate_fps(&self) -> Option<f64> {
        let rate = self
            .streams
            .iter()
            .find(|stream| stream.codec_type == "video")?
            .avg_frame_rate
            .as_deref()?;
        let (numerator, denominator) = rate.split_once('/')?;
        let fps = numerator.parse::<f64>().ok()? / denominator.parse::<f64>().ok()?;
        (fps.is_finite() && fps > 0.0 && fps <= 1000.0).then_some(fps)
    }
}
