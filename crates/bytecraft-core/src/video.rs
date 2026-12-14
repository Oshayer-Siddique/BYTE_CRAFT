use crate::output::StagedOutput;
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

mod advice;
mod comparison;
pub use comparison::{CompressionSample, SampleGoal};
mod audio;
mod audio_studio;
pub use advice::CompressionAdvice;
pub use audio_studio::{
    AudioComparison, AudioCompressionSettings, AudioJob, AudioSourceInfo, AudioStudioFormat,
    AudioTags, FlacEffort,
};
mod convert;
mod encode;
mod frames;
mod gif;
pub use audio::{AudioExport, AudioFormat};
pub use convert::VideoFormat;
pub use frames::FrameOptions;
pub use gif::GifOptions;
mod merge;
mod padding;
mod progress;
pub use progress::ProgressUpdate;
mod target;
mod timeline;
pub use timeline::{PlaybackInfo, TrimKeyframes};
mod trim;
pub use encode::{AudioMode, EncodeOptions, ExportResult, VideoCodec, VideoRate};
pub use trim::ClipRange;

const INPUT_FORMATS: &str = "mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,avi,mpegts";
const MAX_INPUT: u64 = 16 * 1024 * 1024 * 1024;
const MAX_CAPTURE: u64 = 48 * 1024 * 1024;

pub struct VideoEngine {
    ffmpeg: PathBuf,
    ffprobe: PathBuf,
    progress: Option<Box<dyn Fn(ProgressUpdate) + Send + Sync>>,
}

#[derive(Deserialize, Serialize)]
pub struct VideoInfo {
    pub streams: Vec<Stream>,
    pub format: Container,
    #[serde(default)]
    chapters: Vec<serde_json::Value>,
}

#[derive(Deserialize, Serialize)]
pub struct Container {
    start_time: Option<String>,
    pub duration: Option<String>,
    #[serde(default)]
    tags: std::collections::BTreeMap<String, String>,
}

#[derive(Deserialize, Serialize)]
pub struct Stream {
    pub codec_type: String,
    pub codec_name: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    bit_rate: Option<String>,
    duration: Option<String>,
    #[serde(default)]
    tags: std::collections::BTreeMap<String, String>,
    avg_frame_rate: Option<String>,
    time_base: Option<String>,
    sample_rate: Option<String>,
    channels: Option<u32>,
    extradata_hash: Option<String>,
    pix_fmt: Option<String>,
    sample_aspect_ratio: Option<String>,
    color_range: Option<String>,
    color_space: Option<String>,
    color_transfer: Option<String>,
    color_primaries: Option<String>,
    chroma_location: Option<String>,
    field_order: Option<String>,
    #[serde(default)]
    side_data_list: Vec<serde_json::Value>,
    #[serde(default)]
    disposition: serde_json::Value,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LosslessResult {
    Saved {
        path: PathBuf,
        input_bytes: u64,
        output_bytes: u64,
        method: &'static str,
    },
    NoSavings {
        input_bytes: u64,
    },
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

struct Job<'a> {
    deadline: Instant,
    cancelled: &'a dyn Fn() -> bool,
}

impl<'a> Job<'a> {
    fn new(cancelled: &'a dyn Fn() -> bool) -> Self {
        Self {
            deadline: Instant::now() + Duration::from_secs(30 * 60),
            cancelled,
        }
    }

    fn check(&self) -> io::Result<()> {
        if (self.cancelled)() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Video job cancelled.",
            ));
        }
        if Instant::now() >= self.deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Video job reached its time limit.",
            ));
        }
        Ok(())
    }

    fn run(
        &self,
        command: &mut Command,
        limit: u64,
        candidate: Option<(&Path, u64)>,
    ) -> io::Result<Option<Vec<u8>>> {
        self.run_inner(command, limit, candidate, None)
    }

    fn run_inner(
        &self,
        command: &mut Command,
        limit: u64,
        candidate: Option<(&Path, u64)>,
        meter: Option<progress::ProgressMeter<'_>>,
    ) -> io::Result<Option<Vec<u8>>> {
        self.check()?;
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut child = command.spawn().map_err(|e| {
            io::Error::new(
                e.kind(),
                format!(
                    "Could not start {}: {e}",
                    command.get_program().to_string_lossy()
                ),
            )
        })?;
        thread::scope(|scope| {
            let stdout = child.stdout.take().expect("piped stdout");
            let stderr = child.stderr.take().expect("piped stderr");
            let output = scope.spawn(move || match meter {
                Some(meter) => meter.read(stdout),
                None => capture(stdout, limit),
            });
            let errors = scope.spawn(move || capture(stderr, 32_768));
            let status = loop {
                if let Err(e) = self.check() {
                    break Err(e);
                }
                if let Some((path, input_bytes)) = candidate
                    && fs::metadata(path).is_ok_and(|m| m.len() >= input_bytes)
                {
                    break Ok(None);
                }
                match child.try_wait() {
                    Ok(Some(status)) => break Ok(Some(status)),
                    Ok(None) => thread::sleep(Duration::from_millis(50)),
                    Err(e) => break Err(e),
                }
            };
            if !matches!(status, Ok(Some(_))) {
                let _ = child.kill();
                let _ = child.wait();
            }
            let output = output
                .join()
                .map_err(|_| io::Error::other("Video output reader failed."))?;
            let errors = errors
                .join()
                .map_err(|_| io::Error::other("Video error reader failed."))?;
            match status? {
                None => Ok(None),
                Some(status) if status.success() => output.map(Some),
                Some(_) => {
                    let errors = errors.unwrap_or_default();
                    let message = String::from_utf8_lossy(&errors);
                    Err(invalid(format!(
                        "FFmpeg media operation failed. {}",
                        message.chars().take(800).collect::<String>()
                    )))
                }
            }
        })
    }
}

fn capture(mut input: impl Read, limit: u64) -> io::Result<Vec<u8>> {
    let mut buffer = Vec::new();
    input.by_ref().take(limit + 1).read_to_end(&mut buffer)?;
    if buffer.len() as u64 > limit {
        // Drain the pipe so the subprocess can exit and be reaped.
        io::copy(&mut input, &mut io::sink())?;
        return Err(invalid("The media tool exceeded its output limit."));
    }
    Ok(buffer)
}

fn local_input(path: &Path) -> io::Result<PathBuf> {
    let metadata = path.symlink_metadata()?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_INPUT {
        return Err(invalid(
            "Choose a regular video file between 1 byte and 16 GiB.",
        ));
    }
    // Some Windows builds cannot open the extended-length paths returned by canonicalize.
    std::path::absolute(path)
}

impl Default for VideoEngine {
    fn default() -> Self {
        let binary = |key, fallback| {
            env::var_os(key)
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(fallback))
        };
        Self {
            ffmpeg: binary("BYTECRAFT_FFMPEG", "ffmpeg"),
            ffprobe: binary("BYTECRAFT_FFPROBE", "ffprobe"),
            progress: None,
        }
    }
}

impl VideoEngine {
    pub fn new(ffmpeg: PathBuf, ffprobe: PathBuf) -> Self {
        Self {
            ffmpeg,
            ffprobe,
            progress: None,
        }
    }

    pub fn inspect(&self, path: &Path) -> io::Result<VideoInfo> {
        self.probe(
            &local_input(path)?,
            &Job {
                deadline: Instant::now() + Duration::from_secs(30),
                cancelled: &|| false,
            },
        )
    }

    fn probe(&self, path: &Path, job: &Job<'_>) -> io::Result<VideoInfo> {
        let info = self.probe_media(path, job, INPUT_FORMATS)?;
        if !info
            .streams
            .iter()
            .any(|s| s.codec_type == "video" && s.disposition["attached_pic"] != 1)
        {
            return Err(invalid("The file has no playable video track."));
        }
        Ok(info)
    }

    fn probe_media(&self, path: &Path, job: &Job<'_>, formats: &str) -> io::Result<VideoInfo> {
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
                formats,
                "-show_streams",
                "-show_data_hash",
                "sha256",
                "-show_format",
                "-show_chapters",
                "-of",
                "json",
                "-i",
            ])
            .arg(path);
        let bytes = job
            .run(&mut command, 2 * 1024 * 1024, None)?
            .expect("unlimited candidate");
        Ok(serde_json::from_slice(&bytes)?)
    }

    fn command(&self, path: &Path) -> Command {
        self.command_input(path, None, true)
    }

    fn seek_command(&self, path: &Path, seek: Option<f64>) -> Command {
        self.command_input(path, seek, false)
    }

    fn command_input(&self, path: &Path, seek: Option<f64>, keep_times: bool) -> Command {
        let mut command = Command::new(&self.ffmpeg);
        command.args([
            "-hide_banner",
            "-nostdin",
            "-v",
            "error",
            "-xerror",
            "-max_alloc",
            "536870912",
            "-threads",
            "4",
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            INPUT_FORMATS,
            "-noautorotate",
        ]);
        if keep_times {
            command.arg("-copyts");
        }
        if let Some(seconds) = seek {
            command.arg("-ss").arg(format!("{seconds:.6}"));
        }
        command.arg("-i").arg(path);
        command
    }

    pub fn compress_lossless(
        &self,
        input: &Path,
        destination: &Path,
        cancelled: impl Fn() -> bool,
        progress: impl Fn(&'static str),
    ) -> io::Result<LosslessResult> {
        if !destination
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("mkv"))
        {
            return Err(invalid("Save the lossless copy with an .mkv extension."));
        }
        let input = local_input(input)?;
        let snapshot = input.metadata()?;
        let input_bytes = snapshot.len();
        let job = Job {
            deadline: Instant::now() + Duration::from_secs(30 * 60),
            cancelled: &cancelled,
        };
        let original = self.probe(&input, &job)?;
        let video = original.lossless_video()?;
        let pixels = video
            .pix_fmt
            .as_deref()
            .filter(|v| v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
            .ok_or_else(|| invalid("The video pixel format could not be verified."))?;
        let pixel_option = format!("+{pixels}");
        let mut best = None;
        let mut input_fingerprint = None;
        let mut checked_candidate = false;
        let mut last_failure = None;
        for (method, codec) in [("Stream copy", "copy"), ("FFV1", "ffv1")] {
            progress(method);
            let stage = StagedOutput::new(destination)?;
            let mut command = self.command(&input);
            command.args([
                "-map",
                "0",
                "-map_metadata",
                "0",
                "-map_chapters",
                "0",
                "-c",
                "copy",
            ]);
            if codec == "ffv1" {
                command.args([
                    "-c:v",
                    "ffv1",
                    "-level",
                    "3",
                    "-coder",
                    "range_def",
                    "-slicecrc",
                    "1",
                    "-threads:v",
                    "4",
                    "-pix_fmt",
                    &pixel_option,
                    "-fps_mode",
                    "passthrough",
                ]);
            }
            command
                .args(["-avoid_negative_ts", "disabled", "-f", "matroska", "-y"])
                .arg(stage.path());
            let bound = best.as_ref().map_or(input_bytes, |(_, bytes, _)| *bytes);
            let attempt = self.run_media_with_frames(
                &job,
                &mut command,
                Some((stage.path(), bound)),
                original.seconds().unwrap_or(0.0),
                original.approximate_fps(),
            );
            job.check()?;
            match attempt {
                Ok(false) => {
                    checked_candidate = true;
                    continue;
                }
                Err(error) => {
                    last_failure = Some(error);
                    continue;
                }
                Ok(true) => {}
            }
            let bytes = stage.path().metadata()?.len();
            if bytes >= bound {
                checked_candidate = true;
                continue;
            }
            if bytes == 0 {
                continue;
            }
            progress("Verifying frames and audio");
            let verified = (|| {
                let output = self.probe(stage.path(), &job)?;
                if !original.matches(&output)
                    || (video.field_order != output.lossless_video()?.field_order
                        && !self.is_progressive(&input, &job)?)
                {
                    return Err(invalid(
                        "The candidate changed a video property, track, or chapter.",
                    ));
                }
                if input_fingerprint.is_none() {
                    input_fingerprint = Some(self.fingerprint(&input, &pixel_option, &job)?);
                }
                let output_fingerprint = self.fingerprint(stage.path(), &pixel_option, &job)?;
                if !fingerprints_match(
                    input_fingerprint
                        .as_deref()
                        .expect("fingerprint calculated"),
                    &output_fingerprint,
                ) {
                    return Err(invalid(
                        "The candidate changed frame samples, packet data, or timing.",
                    ));
                }
                Ok(())
            })();
            job.check()?;
            match verified {
                Ok(()) => best = Some((stage, bytes, method)),
                Err(error) => last_failure = Some(error),
            }
        }
        if let Some((stage, output_bytes, method)) = best {
            let (path, ()) = stage.validate_and_publish(|_| {
                job.check()?;
                let after = input.metadata()?;
                if after.len() != input_bytes || after.modified()? != snapshot.modified()? {
                    return Err(invalid("The source changed during compression."));
                }
                Ok(())
            })?;
            return Ok(LosslessResult::Saved {
                path,
                input_bytes,
                output_bytes,
                method,
            });
        }
        if checked_candidate {
            Ok(LosslessResult::NoSavings { input_bytes })
        } else {
            Err(last_failure.unwrap_or_else(|| invalid("No lossless candidate could be verified.")))
        }
    }

    fn is_progressive(&self, source: &Path, job: &Job<'_>) -> io::Result<bool> {
        let mut command = Command::new(&self.ffprobe);
        command
            .args([
                "-v",
                "error",
                "-max_alloc",
                "536870912",
                "-threads",
                "4",
                "-protocol_whitelist",
                "file",
                "-format_whitelist",
                INPUT_FORMATS,
                "-select_streams",
                "v:0",
                "-show_frames",
                "-show_entries",
                "frame=interlaced_frame",
                "-of",
                "flat",
                "-i",
            ])
            .arg(source);
        let data = job
            .run(&mut command, MAX_CAPTURE, None)?
            .expect("unlimited candidate");
        let mut frames = std::str::from_utf8(&data)
            .map_err(|_| invalid("Invalid scan information."))?
            .lines()
            .filter(|line| line.contains(".interlaced_frame="))
            .peekable();
        Ok(frames.peek().is_some() && frames.all(|line| line.ends_with("=0")))
    }

    fn fingerprint(&self, source: &Path, pixels: &str, job: &Job<'_>) -> io::Result<Vec<u8>> {
        let mut command = self.command(source);
        command.args([
            "-map",
            "0:v:0",
            "-map",
            "0:a?",
            "-c:a",
            "copy",
            "-c:v",
            "rawvideo",
            "-threads:v",
            "1",
            "-pix_fmt",
            pixels,
            "-fps_mode",
            "passthrough",
            "-enc_time_base:v",
            "1:1000000",
            "-hash",
            "sha256",
            "-f",
            "framehash",
            "pipe:1",
        ]);
        Ok(job
            .run(&mut command, MAX_CAPTURE, None)?
            .expect("unlimited candidate"))
    }
}

impl Stream {
    fn matches_range(&self, output: &Self) -> bool {
        if self.color_range == output.color_range {
            return true;
        }
        // New builds of FFV1 write the implicit limited-range default of raw
        // yuv420p explicitly. A specified full range must always survive.
        self.codec_name.as_deref() == Some("rawvideo")
            && self.pix_fmt.as_deref() == Some("yuv420p")
            && self
                .color_range
                .as_deref()
                .is_none_or(|range| range == "unknown")
            && output.codec_name.as_deref() == Some("ffv1")
            && output.color_range.as_deref() == Some("tv")
    }
}

fn require_extension(path: &Path, extension: &str) -> io::Result<()> {
    if path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case(extension))
    {
        Ok(())
    } else {
        Err(invalid(format!(
            "Save this output with an .{extension} extension."
        )))
    }
}

fn verify_source(path: &Path, before: &fs::Metadata) -> io::Result<()> {
    let after = path.metadata()?;
    if after.len() == before.len() && after.modified()? == before.modified()? {
        Ok(())
    } else {
        Err(invalid("The source changed during processing."))
    }
}

impl VideoInfo {
    fn seconds(&self) -> io::Result<f64> {
        self.format
            .duration
            .as_deref()
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
            .ok_or_else(|| invalid("The media duration could not be determined."))
    }

    fn lossless_video(&self) -> io::Result<&Stream> {
        let mut video = self.streams.iter().filter(|s| s.codec_type == "video");
        let first = video
            .next()
            .ok_or_else(|| invalid("Choose a video file."))?;
        if video.next().is_some()
            || first.disposition["attached_pic"] == 1
            || self.streams.len() > 9
            || self
                .streams
                .iter()
                .any(|s| !matches!(s.codec_type.as_str(), "video" | "audio"))
        {
            return Err(invalid(
                "This lossless preset supports one video track and up to eight audio tracks. It cannot preserve other track types yet.",
            ));
        }
        if first.width.unwrap_or(0) == 0
            || first.height.unwrap_or(0) == 0
            || u64::from(first.width.unwrap_or(0)) * u64::from(first.height.unwrap_or(0))
                > 40_000_000
            || matches!(
                first.color_transfer.as_deref(),
                Some("smpte2084" | "arib-std-b67")
            )
            || !first.side_data_list.is_empty()
        {
            return Err(invalid(
                "This lossless preset cannot yet verify this video’s dimensions, HDR, or display metadata.",
            ));
        }
        Ok(first)
    }

    fn matches(&self, output: &Self) -> bool {
        self.chapters.is_empty()
            && output.chapters.is_empty()
            && self.streams.len() == output.streams.len()
            && self.streams.iter().zip(&output.streams).all(|(a, b)| {
                a.codec_type == b.codec_type
                    && a.width == b.width
                    && a.height == b.height
                    && a.pix_fmt == b.pix_fmt
                    && a.sample_aspect_ratio == b.sample_aspect_ratio
                    && a.matches_range(b)
                    && a.color_space == b.color_space
                    && a.color_transfer == b.color_transfer
                    && a.color_primaries == b.color_primaries
                    && a.chroma_location == b.chroma_location
                    && (a.field_order == b.field_order
                        || (a
                            .field_order
                            .as_deref()
                            .is_none_or(|order| order == "unknown")
                            && b.field_order.as_deref() == Some("progressive")))
                    && a.side_data_list == b.side_data_list
                    && (a.codec_type != "audio" || a.codec_name == b.codec_name)
            })
    }
}

#[derive(PartialEq)]
struct Sample<'a> {
    bytes: u64,
    hash: &'a str,
    dts: f64,
    pts: f64,
    duration: f64,
    side_data: Option<&'a str>,
}

fn samples(bytes: &[u8]) -> Option<Vec<Vec<Sample<'_>>>> {
    let mut bases = Vec::new();
    let mut tracks: Vec<Vec<Sample<'_>>> = Vec::new();
    for line in std::str::from_utf8(bytes).ok()?.lines() {
        if let Some(header) = line.strip_prefix("#tb ") {
            let (index, rate) = header.split_once(": ")?;
            if index.parse::<usize>().ok()? != bases.len() || bases.len() >= 9 {
                return None;
            }
            let (n, d) = rate.split_once('/')?;
            let base = n.parse::<u32>().ok()? as f64 / d.parse::<u32>().ok()? as f64;
            if base <= 0.0 || !base.is_finite() {
                return None;
            }
            bases.push(base);
            tracks.push(Vec::new());
        } else if !line.starts_with('#') {
            let mut fields = line.split(',').map(str::trim);
            let index = fields.next()?.parse::<usize>().ok()?;
            let base = *bases.get(index)?;
            let dts = fields.next()?.parse::<i64>().ok()? as f64 * base;
            let pts = fields.next()?.parse::<i64>().ok()? as f64 * base;
            let duration = fields.next()?.parse::<u64>().ok()? as f64 * base;
            let bytes = fields.next()?.parse().ok()?;
            let hash = fields.next()?;
            let side_data = line.splitn(7, ',').nth(6).map(str::trim);
            if hash.len() != 64 {
                return None;
            }
            tracks.get_mut(index)?.push(Sample {
                bytes,
                hash,
                dts,
                pts,
                duration,
                side_data,
            });
        }
    }
    (!tracks.is_empty() && tracks.iter().all(|track| !track.is_empty())).then_some(tracks)
}

fn fingerprints_match(left: &[u8], right: &[u8]) -> bool {
    let (Some(left), Some(right)) = (samples(left), samples(right)) else {
        return false;
    };
    left.len() == right.len()
        && left.iter().zip(&right).all(|(a, b)| {
            a.len() == b.len()
                && a.iter().zip(b).all(|(a, b)| {
                    a.bytes == b.bytes
                        && a.hash == b.hash
                        && a.side_data == b.side_data
                        && (a.pts - b.pts).abs() <= 0.001001
                        && (a.duration - b.duration).abs() <= 0.001001
                })
        })
}
