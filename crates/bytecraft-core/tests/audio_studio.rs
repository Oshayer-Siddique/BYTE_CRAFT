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
