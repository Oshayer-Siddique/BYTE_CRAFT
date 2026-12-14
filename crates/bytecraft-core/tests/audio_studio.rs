use bytecraft_core::video::{AudioJob, AudioStudioFormat, AudioTags, ExportResult, VideoEngine};
use std::{env, fs, io, path::Path, process::Command};

fn fixture(path: &Path, frequency: u16) -> io::Result<()> {
    let ffmpeg = env::var_os("BYTECRAFT_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
    let status = Command::new(ffmpeg)
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            &format!("sine=frequency={frequency}:sample_rate=44100:duration=3"),
            "-c:a",
            "pcm_s16le",
        ])
        .arg(path)
        .status()?;
    assert!(status.success());
    Ok(())
}

#[test]
#[ignore = "requires FFmpeg and FFprobe with the Audio Studio codecs"]
fn audio_tools_create_verified_outputs() -> Result<(), Box<dyn std::error::Error>> {
    let directory = tempfile::tempdir()?;
    let source = directory.path().join("tone.wav");
    let second = directory.path().join("second.wav");
    fixture(&source, 440)?;
    fixture(&second, 660)?;
    let original = fs::read(&source)?;
    let engine = VideoEngine::default();
    let export = |inputs: &[std::path::PathBuf], name: &str, action, cover: Option<&Path>| {
        let destination = directory.path().join(name);
        let result =
            engine.export_audio_studio(inputs, &destination, action, cover, || false, |_| {})?;
        assert!(matches!(result, ExportResult::Saved { .. }), "{name}");
        Ok::<_, io::Error>(destination)
    };
    let input = std::slice::from_ref(&source);
    for (extension, format) in [
        ("flac", AudioStudioFormat::Flac),
        ("mp3", AudioStudioFormat::Mp3),
        ("m4a", AudioStudioFormat::M4a),
        ("aac", AudioStudioFormat::Aac),
        ("ogg", AudioStudioFormat::Ogg),
        ("opus", AudioStudioFormat::Opus),
        ("aiff", AudioStudioFormat::Aiff),
        ("wav", AudioStudioFormat::Wav),
    ] {
        export(
            input,
            &format!("converted.{extension}"),
            AudioJob::Convert { format },
            None,
        )?;
    }
    let mp3 = export(
        input,
        "smaller.mp3",
        AudioJob::Compress {
            format: AudioStudioFormat::Mp3,
            kbps: 64,
            rate: Some(24000),
            channels: Some(1),
        },
        None,
    )?;
    let compressed = engine.inspect_audio(&mp3)?;
    assert_eq!((compressed.sample_rate, compressed.channels), (24000, 1));
    assert!(fs::metadata(&mp3)?.len() < original.len() as u64);

    let trimmed = export(
        input,
        "trimmed.wav",
        AudioJob::Trim {
            start: 0.5,
            end: 2.0,
            copy: false,
        },
        None,
    )?;
    assert!((engine.inspect_audio(&trimmed)?.seconds - 1.5).abs() < 0.001);
    export(
        std::slice::from_ref(&mp3),
        "copied.mp3",
        AudioJob::Trim {
            start: 0.5,
            end: 2.0,
            copy: true,
        },
        None,
    )?;
    let merged = export(
        &[second, source.clone()],
        "merged.wav",
        AudioJob::Merge {
            format: AudioStudioFormat::Wav,
            order: vec![1, 0],
        },
        None,
    )?;
    assert!((engine.inspect_audio(&merged)?.seconds - 6.0).abs() < 0.001);
    export(
        input,
        "normalized.wav",
        AudioJob::Normalize { lufs: -16 },
        None,
    )?;
    let faster = export(input, "faster.wav", AudioJob::Speed { speed: 1.5 }, None)?;
    assert!((engine.inspect_audio(&faster)?.seconds - 2.0).abs() < 0.15);

    // A small, independently generated PNG exercises attached cover mapping.
    let cover = directory.path().join("cover.png");
    image::RgbImage::from_pixel(16, 16, image::Rgb([28, 105, 93])).save(&cover)?;
    let tagged = export(
        std::slice::from_ref(&mp3),
        "tagged.mp3",
        AudioJob::Metadata {
            tags: AudioTags {
                title: "Test tone".into(),
                artist: "ByteCraft".into(),
                ..AudioTags::default()
            },
            remove_cover: false,
        },
        Some(&cover),
    )?;
    let info = engine.inspect_audio(&tagged)?;
    assert_eq!(info.tags.title, "Test tone");
    assert!(info.cover);
    let clean = export(
        &[tagged],
        "clean.mp3",
        AudioJob::Metadata {
            tags: AudioTags::default(),
            remove_cover: true,
        },
        None,
    )?;
    let info = engine.inspect_audio(&clean)?;
    assert!(info.tags.title.is_empty() && !info.cover);
    for extension in ["m4a", "flac"] {
        let original = directory.path().join(format!("converted.{extension}"));
        let tagged = export(
            &[original],
            &format!("tagged.{extension}"),
            AudioJob::Metadata {
                tags: AudioTags {
                    title: "Test tone".into(),
                    ..AudioTags::default()
                },
                remove_cover: false,
            },
            Some(&cover),
        )?;
        let info = engine.inspect_audio(&tagged)?;
        assert_eq!(info.tags.title, "Test tone");
        assert!(info.cover);
    }
    assert_eq!(engine.preview_audio(&source, 1.0, || false)?.len(), 96000);
    assert!(
        engine
            .export_audio_studio(
                input,
                &trimmed,
                AudioJob::Convert {
                    format: AudioStudioFormat::Wav
                },
                None,
                || false,
                |_| {}
            )
            .is_err()
    );
    let cancelled = directory.path().join("cancelled.wav");
    assert!(
        engine
            .export_audio_studio(
                input,
                &cancelled,
                AudioJob::Convert {
                    format: AudioStudioFormat::Wav
                },
                None,
                || true,
                |_| {}
            )
            .is_err()
    );
    assert!(!cancelled.exists());
    assert_eq!(fs::read(&source)?, original);
    Ok(())
}

#[test]
#[ignore = "requires FFmpeg and FFprobe with the Audio Studio codecs"]
fn verifies_lossless_samples_and_previews_before_polishing()
-> Result<(), Box<dyn std::error::Error>> {
    use bytecraft_core::video::{AudioCompressionSettings, FlacEffort};
    let directory = tempfile::tempdir()?;
    let source = directory.path().join("padded.wav");
    let ffmpeg = env::var_os("BYTECRAFT_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
    let status = Command::new(&ffmpeg)
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=44100:duration=2",
            "-af",
            "adelay=1000,apad=pad_dur=1",
            "-c:a",
            "pcm_s24le",
        ])
        .arg(&source)
        .status()?;
    assert!(status.success());
    let original = fs::read(&source)?;
    let engine = VideoEngine::default();
    let peaks = engine.audio_waveform(&source, || false)?;
    assert!(
        peaks.len() >= 1800 && peaks.first() == Some(&0) && peaks.iter().any(|peak| *peak > 20)
    );
    let lossless = directory.path().join("verified.flac");
    let result = engine.compress_audio_lossless(&source, &lossless, || false, |_| {})?;
    assert!(
        matches!(result, ExportResult::Saved { output_bytes, input_bytes, .. } if output_bytes < input_bytes)
    );
    let decode = |path: &Path| -> io::Result<Vec<u8>> {
        let output = Command::new(&ffmpeg)
            .args(["-v", "error", "-i"])
            .arg(path)
            .args([
                "-map",
                "0:a:0",
                "-c:a",
                "pcm_s32le",
                "-f",
                "s32le",
                "pipe:1",
            ])
            .output()?;
        assert!(output.status.success());
        Ok(output.stdout)
    };
    assert_eq!(decode(&source)?, decode(&lossless)?);
    let fast = directory.path().join("fast.flac");
    let fast_result = engine.export_audio_studio(
        std::slice::from_ref(&source),
        &fast,
        AudioJob::Lossless {
            effort: FlacEffort::Fast,
        },
        None,
        || false,
        |_| {},
    )?;
    assert!(matches!(fast_result, ExportResult::Saved { .. }));
    assert_eq!(decode(&source)?, decode(&fast)?);
    assert!(fs::metadata(&lossless)?.len() <= fs::metadata(&fast)?.len());

    let comparison = engine.compare_audio_sample(
        &source,
        0.5,
        AudioCompressionSettings {
            format: AudioStudioFormat::Opus,
            kbps: 64,
            rate: Some(48000),
            channels: Some(1),
        },
        || false,
    )?;
    assert_eq!(comparison.seconds, 3.5);
    assert!(comparison.estimated_bytes >= comparison.sample_bytes);
    assert_eq!(comparison.original.len(), 672000);
    assert_ne!(comparison.original, comparison.compressed);
    let keep = engine.detect_audio_edges(&source, -45, || false)?;
    assert!((keep.start - 1.0).abs() <= 0.01 && (keep.end - 3.0).abs() <= 0.01);
    let polished = directory.path().join("polished.wav");
    engine.export_audio_studio(
        std::slice::from_ref(&source),
        &polished,
        AudioJob::Polish {
            start: keep.start,
            end: keep.end,
            fade_in: 0.3,
            fade_out: 0.3,
        },
        None,
        || false,
        |_| {},
    )?;
    let pcm = decode(&polished)?;
    assert!((engine.inspect_audio(&polished)?.seconds - 2.0).abs() <= 0.01);
    let peak = |bytes: &[u8]| {
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|v| i32::from_le_bytes(*v).unsigned_abs())
            .max()
            .unwrap()
    };
    assert!(peak(&pcm[..4096]) < peak(&pcm[44_000..48_000]) / 4);
    assert!(peak(&pcm[pcm.len() - 4096..]) < peak(&pcm[44_000..48_000]) / 4);
    let cancelled = directory.path().join("cancelled.flac");
    assert!(
        engine
            .compress_audio_lossless(&source, &cancelled, || true, |_| {})
            .is_err()
    );
    assert!(!cancelled.exists());
    assert_eq!(fs::read(&source)?, original);
    Ok(())
}
