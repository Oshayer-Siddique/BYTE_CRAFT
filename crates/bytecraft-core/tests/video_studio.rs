use bytecraft_core::video::{
    AudioExport, AudioFormat, AudioMode, ClipRange, EncodeOptions, ExportResult, FrameOptions,
    GifOptions, LosslessResult, SampleGoal, VideoCodec, VideoEngine, VideoFormat, VideoRate,
};
use std::{fs, io, path::Path, process::Command};

fn fixture(path: &Path, size: &str, audio: bool, padded: bool) -> io::Result<()> {
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg.args([
        "-nostdin",
        "-v",
        "error",
        "-f",
        "lavfi",
        "-i",
        &format!("testsrc2=size={size}:rate=25"),
    ]);
    if audio {
        ffmpeg.args(["-f", "lavfi", "-i", "sine=sample_rate=48000", "-c:a", "aac"]);
    }
    ffmpeg.args([
        "-t",
        "4",
        "-c:v",
        "libx264",
        "-threads:v",
        "2",
        "-g",
        "25",
        "-pix_fmt",
        "yuv420p",
        "-preset",
        "fast",
    ]);
    if padded {
        ffmpeg.args([
            "-b:v",
            "4500k",
            "-minrate",
            "4500k",
            "-maxrate",
            "4500k",
            "-bufsize",
            "9000k",
            "-x264-params",
            "nal-hrd=cbr:scenecut=0",
        ]);
    }
    let status = ffmpeg.arg(path).status()?;
    assert!(
        status.success(),
        "FFmpeg could not create the source fixture"
    );
    Ok(())
}

fn saved(result: ExportResult) -> (u64, Option<u64>) {
    match result {
        ExportResult::Saved {
            output_bytes,
            target_bytes,
            ..
        } => (output_bytes, target_bytes),
        ExportResult::NoSavings { .. } => panic!("expected a saved output"),
    }
}

#[test]
#[ignore = "requires FFmpeg and FFprobe with the named encoders"]
fn compresses_verifies_and_hits_target_on_real_media() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let input = dir.join("padded.mp4");
    fixture(&input, "320x240", true, true)?;
    let original = fs::read(&input)?;
    let progress = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let observed = progress.clone();
    let engine =
        VideoEngine::default().with_progress(move |event| observed.lock().unwrap().push(event));
    let advice = engine.compression_advice(&input)?;
    assert_eq!(advice.recommended, "padding");
    assert!(advice.video_bytes.unwrap_or_default() > advice.audio_bytes.unwrap_or_default());
    let LosslessResult::Saved { output_bytes, .. } =
        engine.remove_h264_padding(&input, &dir.join("optimized.mp4"), || false, |_| {})?
    else {
        panic!("expected padding reduction")
    };
    assert!(output_bytes < original.len() as u64 / 2);
    let options = EncodeOptions {
        codec: VideoCodec::H264,
        height: None,
        fps: None,
        audio: AudioMode::Aac { kbps: 64 },
    };
    let output = saved(engine.compress_video(
        &input,
        &dir.join("quality.mp4"),
        options,
        VideoRate::Quality { crf: 23 },
        || false,
        |_| {},
    )?);
    assert!(output.0 < original.len() as u64);
    let target_bytes = 300_000;
    let target = saved(engine.compress_to_size(
        &input,
        &dir.join("target.mp4"),
        options,
        target_bytes,
        || false,
        |_| {},
    )?);
    assert_eq!(target.1, Some(target_bytes));
    assert!(
        target.0 <= target_bytes,
        "target was {} bytes, output was {}",
        target_bytes,
        target.0
    );
    let hevc = saved(engine.compress_to_size(
        &input,
        &dir.join("target-hevc.mp4"),
        EncodeOptions {
            codec: VideoCodec::Hevc,
            ..options
        },
        target_bytes,
        || false,
        |_| {},
    )?);
    assert!(hevc.0 <= target_bytes);
    println!(
        "{} bytes input, {} bytes padding removal, target {} bytes: H.264 {} bytes, HEVC {} bytes",
        original.len(),
        output_bytes,
        target_bytes,
        target.0,
        hevc.0
    );
    for goal in [
        SampleGoal::Quality {
            rate: VideoRate::Quality { crf: 23 },
        },
        SampleGoal::Target {
            bytes: target_bytes,
        },
    ] {
        let sample = engine.compression_sample(&input, options, goal, 1.0, || false, |_| {})?;
        assert_eq!(sample.estimate.start, 1.0);
        assert!((2.8..=3.0).contains(&sample.estimate.seconds));
        assert!(sample.estimate.estimated_bytes > sample.estimate.sample_bytes);
        for bytes in [&sample.original, &sample.compressed] {
            assert!(bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]));
        }
    }
    let progress = progress.lock().unwrap();
    assert!(
        progress
            .iter()
            .any(|item| item.percent >= 90 && item.percent < 100),
        "progress records: {progress:?}"
    );
    assert!(
        progress
            .iter()
            .all(|item| item.processed_seconds <= item.duration_seconds)
    );
    assert_eq!(fs::read(&input)?, original);
    Ok(())
}

#[test]
#[ignore = "requires FFmpeg and FFprobe with the named encoders"]
fn converts_trims_merges_and_exports_real_media() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let first = dir.join("first.mp4");
    let second = dir.join("second.mp4");
    fixture(&first, "320x240", true, false)?;
    fixture(&second, "480x272", false, false)?;
    let engine = VideoEngine::default();
    saved(engine.convert_video(
        &first,
        &dir.join("tracks.mov"),
        VideoFormat::Mov,
        true,
        || false,
        |_| {},
    )?);
    saved(engine.convert_video(
        &first,
        &dir.join("converted.webm"),
        VideoFormat::Webm,
        false,
        || false,
        |_| {},
    )?);
    saved(engine.trim_video(
        &first,
        &dir.join("trim.mp4"),
        ClipRange {
            start: 0.4,
            end: 2.0,
        },
        false,
        || false,
        |_| {},
    )?);
    saved(
        engine
            .trim_video(
                &second,
                &dir.join("fast-trim.mp4"),
                ClipRange {
                    start: 1.0,
                    end: 3.0,
                },
                true,
                || false,
                |_| {},
            )
            .map_err(|error| io::Error::other(format!("fast-trim.mp4: {error}")))?,
    );
    let identical = [second.clone(), second.clone()];
    saved(
        engine
            .merge_videos(
                &identical,
                &dir.join("fast-merge.mp4"),
                true,
                || false,
                |_| {},
            )
            .map_err(|error| io::Error::other(format!("fast-merge.mp4: {error}")))?,
    );
    saved(
        engine
            .merge_videos(
                &[first.clone(), second],
                &dir.join("merged.mp4"),
                false,
                || false,
                |_| {},
            )
            .map_err(|error| io::Error::other(format!("merged.mp4: {error}")))?,
    );
    saved(
        engine
            .extract_audio(
                &first,
                &dir.join("audio.m4a"),
                AudioExport {
                    track: 0,
                    format: AudioFormat::M4a,
                    copy: true,
                    kbps: 160,
                },
                || false,
                |_| {},
            )
            .map_err(|error| io::Error::other(format!("audio.m4a: {error}")))?,
    );
    saved(engine.extract_audio(
        &first,
        &dir.join("audio.flac"),
        AudioExport {
            track: 0,
            format: AudioFormat::Flac,
            copy: false,
            kbps: 160,
        },
        || false,
        |_| {},
    )?);
    saved(
        engine
            .create_gif(
                &first,
                &dir.join("animated.gif"),
                GifOptions {
                    range: ClipRange {
                        start: 0.5,
                        end: 2.0,
                    },
                    width: 160,
                    fps: 10,
                },
                || false,
                |_| {},
            )
            .map_err(|error| io::Error::other(format!("animated.gif: {error}")))?,
    );
    let keys = engine.trim_keyframes(&first, 1.4)?;
    assert_eq!(keys.previous, Some(1.0));
    assert_eq!(keys.next, Some(2.0));
    let (playback, bytes) = engine.playback_segment(&first, 1.4, || false)?;
    assert_eq!(playback.start, 1.4);
    assert_eq!(playback.duration, 4.0);
    assert!((2.4..=2.6).contains(&playback.seconds));
    assert!(bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]));
    let preview = engine.preview_frame(&first, 0.5)?;
    assert_eq!(
        image::load_from_memory(&preview)
            .expect("valid preview")
            .width(),
        320
    );
    let thumb = dir.join("thumbnail.png");
    saved(engine.extract_frames(
        &first,
        &thumb,
        FrameOptions {
            start: 0.5,
            end: 0.0,
            interval: 0.0,
            width: Some(160),
        },
        || false,
        |_| {},
    )?);
    assert_eq!(image::open(thumb).expect("valid thumbnail").width(), 160);
    let frames = dir.join("frames");
    saved(engine.extract_frames(
        &first,
        &frames,
        FrameOptions {
            start: 0.25,
            end: 3.0,
            interval: 1.0,
            width: None,
        },
        || false,
        |_| {},
    )?);
    assert_eq!(fs::read_dir(frames)?.count(), 3);
    Ok(())
}
