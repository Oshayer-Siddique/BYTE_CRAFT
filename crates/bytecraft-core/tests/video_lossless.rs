use bytecraft_core::video::{LosslessResult, VideoEngine};
use std::{fs, io, process::Command};

#[test]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
fn compresses_real_video_and_preserves_audio() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let input = dir.path().join("capture.avi");
    let output = dir.path().join("capture-lossless.mkv");
    let status = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=320x240:rate=25",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=880:sample_rate=48000",
            "-t",
            "2",
            "-c:v",
            "rawvideo",
            "-threads:v",
            "1",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "pcm_s16le",
        ])
        .arg(&input)
        .status()?;
    assert!(status.success());
    let original = fs::read(&input)?;
    let engine = VideoEngine::default();
    let result = engine.compress_lossless(&input, &output, || false, |_| {})?;
    let LosslessResult::Saved {
        output_bytes,
        method,
        ..
    } = result
    else {
        panic!("expected a smaller verified file");
    };
    assert_eq!(method, "FFV1");
    assert!(output_bytes < original.len() as u64 / 2);
    assert_eq!(fs::metadata(&output)?.len(), output_bytes);
    assert_eq!(fs::read(&input)?, original);
    assert_eq!(engine.inspect(&output)?.streams.len(), 2);
    assert_eq!(
        engine
            .compress_lossless(&input, &output, || false, |_| {})
            .err()
            .unwrap()
            .kind(),
        io::ErrorKind::AlreadyExists
    );
    let cancelled = dir.path().join("cancelled.mkv");
    assert_eq!(
        engine
            .compress_lossless(&input, &cancelled, || true, |_| {})
            .err()
            .unwrap()
            .kind(),
        io::ErrorKind::Interrupted
    );
    assert!(!cancelled.exists());
    Ok(())
}
