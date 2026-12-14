use super::*;
use serde::Serialize;

const FORMATS: &str = "mp3,wav,flac,aac,mov,m4a,ogg,aiff";
const OUTPUT_LIMIT: u64 = 4 * 1024 * 1024 * 1024;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioStudioFormat {
    Mp3,
    Wav,
    Flac,
    Aac,
    M4a,
    Ogg,
    Opus,
    Aiff,
}

impl AudioStudioFormat {
    pub fn extension(self) -> &'static str {
        self.settings().0
    }

    fn settings(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::Mp3 => ("mp3", "mp3", "libmp3lame", "mp3"),
            Self::Wav => ("wav", "wav", "pcm_s24le", "pcm_s24le"),
            Self::Flac => ("flac", "flac", "flac", "flac"),
            Self::Aac => ("aac", "adts", "aac", "aac"),
            Self::M4a => ("m4a", "ipod", "aac", "aac"),
            Self::Ogg => ("ogg", "ogg", "libvorbis", "vorbis"),
            Self::Opus => ("opus", "opus", "libopus", "opus"),
            Self::Aiff => ("aiff", "aiff", "pcm_s24be", "pcm_s24be"),
        }
    }

    fn lossy(self) -> bool {
        matches!(
            self,
            Self::Mp3 | Self::Aac | Self::M4a | Self::Ogg | Self::Opus
        )
    }
}

#[derive(Clone, Copy, Deserialize)]
pub struct AudioCompressionSettings {
    pub format: AudioStudioFormat,
    pub kbps: u16,
    pub rate: Option<u32>,
    pub channels: Option<u8>,
}

impl AudioCompressionSettings {
    fn apply(self, command: &mut Command) -> io::Result<()> {
        if !self.format.lossy()
            || !(32..=320).contains(&self.kbps)
            || matches!(self.format, AudioStudioFormat::Opus) && self.kbps > 256
        {
            return Err(invalid(
                "Choose a compressed format and 32–320 kb/s, up to 256 kb/s for Opus.",
            ));
        }
        if let Some(rate) = self.rate {
            if !matches!(rate, 24000 | 44100 | 48000)
                || matches!(self.format, AudioStudioFormat::Opus) && rate != 48000
            {
                return Err(invalid("Choose 24, 44.1, or 48 kHz. Opus uses 48 kHz."));
            }
            command.arg("-ar").arg(rate.to_string());
        }
        if let Some(channels) = self.channels {
            if !matches!(channels, 1 | 2) {
                return Err(invalid("Choose mono or stereo."));
            }
            command.arg("-ac").arg(channels.to_string());
        }
        Ok(())
    }
}

pub struct AudioComparison {
    pub original: Vec<u8>,
    pub compressed: Vec<u8>,
    pub sample_bytes: u64,
    pub estimated_bytes: u64,
    pub seconds: f64,
}

#[derive(Clone, Default, Deserialize, Serialize)]
pub struct AudioTags {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub track: String,
    pub date: String,
    pub genre: String,
}

impl AudioTags {
    fn fields(&self) -> [(&'static str, &str); 6] {
        [
            ("title", &self.title),
            ("artist", &self.artist),
            ("album", &self.album),
            ("track", &self.track),
            ("date", &self.date),
            ("genre", &self.genre),
        ]
    }
}

#[derive(Serialize)]
pub struct AudioSourceInfo {
    pub seconds: f64,
    pub codec: String,
    pub sample_rate: u32,
    pub channels: u32,
    pub tags: AudioTags,
    pub cover: bool,
    pub tag_format: Option<AudioStudioFormat>,
    pub copy_trim: bool,
    pub lossless_eligible: bool,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlacEffort {
    Fast,
    #[default]
    Maximum,
}

#[derive(Deserialize)]
#[serde(tag = "tool", rename_all = "snake_case")]
pub enum AudioJob {
    Lossless {
        #[serde(default)]
        effort: FlacEffort,
    },
    Polish {
        start: f64,
        end: f64,
        fade_in: f64,
        fade_out: f64,
    },
    Convert {
        format: AudioStudioFormat,
    },
    Compress {
        format: AudioStudioFormat,
        kbps: u16,
        rate: Option<u32>,
        channels: Option<u8>,
    },
    Trim {
        start: f64,
        end: f64,
        copy: bool,
    },
    Merge {
        format: AudioStudioFormat,
        order: Vec<usize>,
    },
    Normalize {
        lufs: i8,
    },
    Speed {
        speed: f64,
    },
    Metadata {
        tags: AudioTags,
        remove_cover: bool,
    },
}

impl AudioJob {
    pub fn output(
        &self,
        source: &AudioSourceInfo,
    ) -> io::Result<(&'static str, AudioStudioFormat)> {
        Ok(match self {
            Self::Polish { .. } => ("polished", AudioStudioFormat::Wav),
            Self::Lossless { .. } => ("lossless", AudioStudioFormat::Flac),
            Self::Convert { format } => ("converted", *format),
            Self::Compress { format, .. } if format.lossy() => ("compressed", *format),
            Self::Compress { .. } => return Err(invalid("Choose a compressed audio format.")),
            Self::Trim { copy: true, .. } if source.copy_trim => {
                ("trimmed", AudioStudioFormat::Mp3)
            }
            Self::Trim { copy: true, .. } => {
                return Err(invalid("Packet copy is available for MP3 input."));
            }
            Self::Trim { .. } => ("trimmed", AudioStudioFormat::Wav),
            Self::Merge { format, .. } => ("merged", *format),
            Self::Normalize { .. } => ("normalized", AudioStudioFormat::Wav),
            Self::Speed { .. } => ("speed", AudioStudioFormat::Wav),
            Self::Metadata { .. } => (
                "tags",
                source
                    .tag_format
                    .ok_or_else(|| invalid("Tag editing supports MP3, M4A, and FLAC files."))?,
            ),
        })
    }
}

impl VideoEngine {
    fn audio_probe(&self, path: &Path, job: &Job<'_>) -> io::Result<AudioSourceInfo> {
        let info = self.probe_media(path, job, FORMATS)?;
        let mut tracks = info.audios();
        let audio = tracks
            .next()
            .ok_or_else(|| invalid("Choose a file containing audio."))?;
        if tracks.next().is_some()
            || info.streams.iter().any(|track| {
                track.codec_type != "audio"
                    && !(track.codec_type == "video" && track.disposition["attached_pic"] == 1)
            })
        {
            return Err(invalid(
                "Choose an audio file with one audio track. Embedded cover art is supported.",
            ));
        }
        let tags = &info.format.tags;
        let stream_tags = &audio.tags;
        let get = |name: &str| {
            tags.iter()
                .chain(stream_tags)
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, value)| value.chars().take(512).collect())
                .unwrap_or_default()
        };
        let codec = audio.codec_name.clone().unwrap_or_default();
        let extension = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let tag_format = match (extension.as_str(), codec.as_str()) {
            ("mp3", "mp3") => Some(AudioStudioFormat::Mp3),
            ("m4a", "aac" | "alac") => Some(AudioStudioFormat::M4a),
            ("flac", "flac") => Some(AudioStudioFormat::Flac),
            _ => None,
        };
        Ok(AudioSourceInfo {
            seconds: info.seconds()?,
            sample_rate: audio
                .sample_rate
                .as_deref()
                .and_then(|value| value.parse().ok())
                .unwrap_or_default(),
            channels: audio.channels.unwrap_or_default(),
            copy_trim: codec == "mp3",
            lossless_eligible: matches!(
                codec.as_str(),
                "pcm_u8"
                    | "pcm_s8"
                    | "pcm_s16le"
                    | "pcm_s16be"
                    | "pcm_s24le"
                    | "pcm_s24be"
                    | "flac"
                    | "alac"
            ),
            codec,
            tags: AudioTags {
                title: get("title"),
                artist: get("artist"),
                album: get("album"),
                track: get("track"),
                date: get("date"),
                genre: get("genre"),
            },
            cover: info
                .streams
                .iter()
                .any(|track| track.disposition["attached_pic"] == 1),
            tag_format,
        })
    }

    pub fn inspect_audio(&self, source: &Path) -> io::Result<AudioSourceInfo> {
        let deadline = Instant::now() + Duration::from_secs(20);
        self.audio_probe(
            &local_input(source)?,
            &Job {
                deadline,
                cancelled: &|| false,
            },
        )
    }

    fn audio_input(command: &mut Command, input: &Path, seek: Option<f64>) {
        command.args([
            "-threads",
            "4",
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            FORMATS,
        ]);
        if let Some(seconds) = seek {
            command.arg("-ss").arg(format!("{seconds:.6}"));
        }
        command.arg("-i").arg(input);
    }

    fn audio_command(&self) -> Command {
        let mut command = Command::new(&self.ffmpeg);
        command.args([
            "-hide_banner",
            "-nostdin",
            "-v",
            "error",
            "-xerror",
            "-max_alloc",
            "268435456",
            "-filter_threads",
            "2",
            "-filter_complex_threads",
            "2",
        ]);
        command
    }

    pub fn preview_audio(
        &self,
        source: &Path,
        start: f64,
        cancelled: impl Fn() -> bool,
    ) -> io::Result<Vec<u8>> {
        let input = local_input(source)?;
        let job = Job {
            deadline: Instant::now() + Duration::from_secs(20),
            cancelled: &cancelled,
        };
        let info = self.audio_probe(&input, &job)?;
        if !start.is_finite() || start < 0.0 || start >= info.seconds {
            return Err(invalid("Choose a listening position inside the file."));
        }
        let mut command = self.audio_command();
        Self::audio_input(&mut command, &input, Some(start));
        command.args([
            "-t",
            "12",
            "-map",
            "0:a:0",
            "-ac",
            "1",
            "-ar",
            "24000",
            "-c:a",
            "pcm_s16le",
            "-f",
            "s16le",
            "pipe:1",
        ]);
        job.run(&mut command, 600_000, None)?
            .filter(|bytes| !bytes.is_empty() && bytes.len() % 2 == 0)
            .ok_or_else(|| invalid("The preview contains no audio."))
    }

    pub fn detect_audio_edges(
        &self,
        source: &Path,
        threshold: i8,
        cancelled: impl Fn() -> bool,
    ) -> io::Result<ClipRange> {
        if !(-70..=-20).contains(&threshold) {
            return Err(invalid(
                "Choose a silence threshold between −70 and −20 dB.",
            ));
        }
        let input = local_input(source)?;
        let job = Job {
            deadline: Instant::now() + Duration::from_secs(45),
            cancelled: &cancelled,
        };
        let info = self.audio_probe(&input, &job)?;
        let mut command = self.audio_command();
        Self::audio_input(&mut command, &input, None);
        let filter =
            format!("silencedetect=noise={threshold}dB:d=0.2,ametadata=print:file='pipe\\:1'");
        command.args(["-map", "0:a:0", "-af", &filter, "-f", "null", "-"]);
        let bytes = job
            .run(&mut command, 512 * 1024, None)?
            .ok_or_else(|| invalid("Could not analyze silence."))?;
        let text = String::from_utf8_lossy(&bytes);
        let mut silence_start = None;
        let mut leading_end: f64 = 0.0;
        let mut trailing_start = info.seconds;
        for line in text.lines().map(str::trim) {
            if let Some(start) = line
                .strip_prefix("lavfi.silence_start=")
                .and_then(|value| value.parse::<f64>().ok())
            {
                silence_start = Some(start);
            } else if let Some(end) = line
                .strip_prefix("lavfi.silence_end=")
                .and_then(|value| value.parse::<f64>().ok())
                && let Some(start) = silence_start.take()
            {
                if start <= 0.001 {
                    leading_end = end;
                }
                if end >= info.seconds - 0.02 {
                    trailing_start = start;
                }
            }
        }
        if let Some(start) = silence_start {
            trailing_start = start;
        }
        let start = leading_end.clamp(0.0, info.seconds);
        let end = trailing_start.clamp(0.0, info.seconds);
        if end - start < 0.02 {
            return Err(invalid("No audio above the silence threshold was found."));
        }
        Ok(ClipRange { start, end })
    }

    pub fn audio_waveform(
        &self,
        source: &Path,
        cancelled: impl Fn() -> bool,
    ) -> io::Result<Vec<u8>> {
        let input = local_input(source)?;
        let job = Job {
            deadline: Instant::now() + Duration::from_secs(45),
            cancelled: &cancelled,
        };
        let info = self.audio_probe(&input, &job)?;
        let samples = (info.seconds * f64::from(info.sample_rate) / 2048.0)
            .ceil()
            .max(1.0);
        if info.sample_rate == 0 || samples > f64::from(i32::MAX) {
            return Err(invalid("This file cannot be summarized on the timeline."));
        }
        let filter = format!(
            "asetnsamples=n={samples:.0}:p=0,astats=metadata=1:reset=1:measure_perchannel=none:measure_overall=Peak_level,ametadata=print:key=lavfi.astats.Overall.Peak_level:file='pipe\\:1'"
        );
        let mut command = self.audio_command();
        Self::audio_input(&mut command, &input, None);
        command.args(["-map", "0:a:0", "-af", &filter, "-f", "null", "-"]);
        let bytes = job
            .run(&mut command, 512 * 1024, None)?
            .ok_or_else(|| invalid("Waveform is unavailable."))?;
        let text = String::from_utf8_lossy(&bytes);
        let peaks: Vec<_> = text
            .lines()
            .filter_map(|line| line.trim().strip_prefix("lavfi.astats.Overall.Peak_level="))
            .filter_map(|peak| peak.parse::<f32>().ok())
            .map(|db| {
                if db.is_finite() {
                    (255.0 * 10.0_f32.powf(db / 20.0)).round().clamp(0.0, 255.0) as u8
                } else {
                    0
                }
            })
            .collect();
        if peaks.is_empty() || peaks.len() > 4096 {
            return Err(invalid("The file did not produce a bounded waveform."));
        }
        Ok(peaks)
    }

    pub fn compare_audio_sample(
        &self,
        source: &Path,
        start: f64,
        settings: AudioCompressionSettings,
        cancelled: impl Fn() -> bool,
    ) -> io::Result<AudioComparison> {
        let input = local_input(source)?;
        let snapshot = input.metadata()?;
        let job = Job {
            deadline: Instant::now() + Duration::from_secs(45),
            cancelled: &cancelled,
        };
        let info = self.audio_probe(&input, &job)?;
        if !start.is_finite() || start < 0.0 || info.seconds - start < 0.1 {
            return Err(invalid(
                "Choose a position with at least 0.1 seconds of audio remaining.",
            ));
        }
        let seconds = (info.seconds - start).min(8.0);
        let sample = tempfile::NamedTempFile::new()?;
        let (_, muxer, encoder, _) = settings.format.settings();
        let mut command = self.audio_command();
        Self::audio_input(&mut command, &input, Some(start));
        command.args([
            "-t",
            &format!("{seconds:.6}"),
            "-map",
            "0:a:0",
            "-map_metadata",
            "-1",
            "-c:a",
            encoder,
            "-b:a",
            &format!("{}k", settings.kbps),
        ]);
        settings.apply(&mut command)?;
        if matches!(settings.format, AudioStudioFormat::Opus) && settings.rate.is_none() {
            command.args(["-ar", "48000"]);
        }
        command
            .args(["-fs", "2097152", "-f", muxer, "-y"])
            .arg(sample.path());
        job.run(&mut command, 4096, None)?;
        let sample_bytes = sample.path().metadata()?.len();
        if sample_bytes == 0 || sample_bytes >= 2 * 1024 * 1024 {
            return Err(invalid("The comparison sample exceeded its size limit."));
        }
        let decode = |path: &Path, seek| -> io::Result<Vec<u8>> {
            let mut command = self.audio_command();
            Self::audio_input(&mut command, path, seek);
            command.args([
                "-t",
                &format!("{seconds:.6}"),
                "-map",
                "0:a:0",
                "-ac",
                "2",
                "-ar",
                "48000",
                "-c:a",
                "pcm_s16le",
                "-f",
                "s16le",
                "pipe:1",
            ]);
            job.run(&mut command, 1_600_000, None)?
                .filter(|pcm| !pcm.is_empty() && pcm.len() % 4 == 0)
                .ok_or_else(|| invalid("Could not decode the listening sample."))
        };
        let original = decode(&input, Some(start))?;
        let compressed = decode(sample.path(), None)?;
        verify_source(&input, &snapshot)?;
        Ok(AudioComparison {
            original,
            compressed,
            sample_bytes,
            estimated_bytes: (sample_bytes as f64 * info.seconds / seconds).round() as u64,
            seconds,
        })
    }

    pub fn export_audio_studio(
        &self,
        sources: &[PathBuf],
        destination: &Path,
        action: AudioJob,
        cover: Option<&Path>,
        cancelled: impl Fn() -> bool,
        stage: impl Fn(&'static str),
    ) -> io::Result<ExportResult> {
        if let AudioJob::Lossless { effort } = action {
            let [source] = sources else {
                return Err(invalid("Choose one source for lossless compression."));
            };
            return self.compress_audio_flac(source, destination, effort, cancelled, stage);
        }
        let merging = matches!(action, AudioJob::Merge { .. });
        if (merging && !(2..=8).contains(&sources.len())) || (!merging && sources.len() != 1) {
            return Err(invalid("Choose one audio file, or 2–8 files for Merge."));
        }
        let mut files = Vec::with_capacity(sources.len());
        let job = Job::new(&cancelled);
        stage("Checking source audio");
        for source in sources {
            let path = local_input(source)?;
            let metadata = path.metadata()?;
            let info = self.audio_probe(&path, &job)?;
            files.push((path, metadata, info));
        }
        let (input, _, source) = &files[0];
        let (_, format) = action.output(source)?;
        let (extension, muxer, encoder, codec) = format.settings();
        require_extension(destination, extension)?;
        let staged = StagedOutput::new(destination)?;
        let mut command = self.audio_command();
        let mut expected = source.seconds;
        let mut copy = false;
        let mut kbps = 160;
        let mut artwork = false;
        let mut expected_channels = None;
        let mut expected_rate = None;
        let metadata = matches!(action, AudioJob::Metadata { .. });
        let cut = match &action {
            AudioJob::Trim {
                start,
                end,
                copy: packet_copy,
            } => {
                copy = *packet_copy;
                Some((*start, *end))
            }
            AudioJob::Polish { start, end, .. } => Some((*start, *end)),
            _ => None,
        };
        if let Some((start, end)) = cut {
            if !start.is_finite()
                || !end.is_finite()
                || start < 0.0
                || end - start < 0.02
                || end > source.seconds + 0.000001
            {
                return Err(invalid(
                    "Choose a range of at least 20 ms inside the source.",
                ));
            }
            expected = end - start;
            Self::audio_input(&mut command, input, Some(start));
            command.arg("-t").arg(format!("{expected:.6}"));
        } else {
            for (path, _, _) in &files {
                Self::audio_input(&mut command, path, None);
            }
        }
        if metadata && let Some(cover) = cover {
            let cover = local_input(cover)?;
            if cover.metadata()?.len() > 8 * 1024 * 1024 {
                return Err(invalid("Choose a JPEG or PNG cover up to 8 MiB."));
            }
            let detection = crate::format::detect(fs::File::open(&cover)?, Some(&cover))?;
            let demuxer = match detection.format {
                Some(crate::format::FileFormat::Jpeg) => "jpeg_pipe",
                Some(crate::format::FileFormat::Png) => "png_pipe",
                _ => return Err(invalid("Choose a JPEG or PNG cover.")),
            };
            command
                .args(["-protocol_whitelist", "file", "-f", demuxer, "-i"])
                .arg(cover);
        }
        if merging {
            expected = files.iter().map(|(_, _, info)| info.seconds).sum();
            let mut graph = String::new();
            for index in 0..files.len() {
                graph.push_str(&format!("[{index}:a:0]aresample=48000,aformat=channel_layouts=stereo,asetpts=PTS-STARTPTS[a{index}];"));
            }
            for index in 0..files.len() {
                graph.push_str(&format!("[a{index}]"));
            }
            graph.push_str(&format!("concat=n={}:v=0:a=1[out]", files.len()));
            command.args([
                "-filter_complex",
                &graph,
                "-map",
                "[out]",
                "-map_metadata",
                "-1",
            ]);
            expected_channels = Some(2);
            expected_rate = Some(48000);
        } else {
            command.args(["-map", "0:a:0", "-map_metadata", "0"]);
        }
        match &action {
            AudioJob::Compress {
                kbps: bitrate,
                rate,
                channels,
                ..
            } => {
                AudioCompressionSettings {
                    format,
                    kbps: *bitrate,
                    rate: *rate,
                    channels: *channels,
                }
                .apply(&mut command)?;
                kbps = *bitrate;
                expected_rate = *rate;
                expected_channels = channels.map(u32::from);
            }
            AudioJob::Polish {
                fade_in, fade_out, ..
            } => {
                if !fade_in.is_finite()
                    || !fade_out.is_finite()
                    || *fade_in < 0.0
                    || *fade_out < 0.0
                    || fade_in + fade_out > expected + 0.000001
                {
                    return Err(invalid("The fade lengths must fit inside the kept range."));
                }
                let mut filters = Vec::new();
                if *fade_in > 0.0 {
                    filters.push(format!("afade=t=in:st=0:d={fade_in:.6}"));
                }
                if *fade_out > 0.0 {
                    filters.push(format!(
                        "afade=t=out:st={:.6}:d={fade_out:.6}",
                        expected - fade_out
                    ));
                }
                if !filters.is_empty() {
                    command.arg("-af").arg(filters.join(","));
                }
            }
            AudioJob::Normalize { lufs } => {
                if !(-24..=-10).contains(lufs) {
                    return Err(invalid(
                        "Choose a loudness target between −24 and −10 LUFS.",
                    ));
                }
                command.args([
                    "-af",
                    &format!("loudnorm=I={lufs}:TP=-1.5:LRA=11"),
                    "-ar",
                    "48000",
                ]);
            }
            AudioJob::Speed { speed } => {
                if !speed.is_finite() || !(0.5..=2.0).contains(speed) {
                    return Err(invalid("Choose a speed from 0.5× to 2×."));
                }
                expected /= speed;
                command.args(["-af", &format!("atempo={speed:.6}")]);
            }
            AudioJob::Metadata { tags, remove_cover } => {
                copy = true;
                if cover.is_some() {
                    command.args(["-map", "1:v:0"]);
                    artwork = true;
                } else if source.cover && !remove_cover {
                    command.args(["-map", "0:v:0"]);
                    artwork = true;
                }
                if artwork {
                    command.args(["-c:v", "copy", "-disposition:v:0", "attached_pic"]);
                }
                for (key, value) in tags.fields() {
                    if value.len() > 2048 || value.chars().any(char::is_control) {
                        return Err(invalid("Use short tags without control characters."));
                    }
                    if key == "track"
                        && !value.is_empty()
                        && (value.len() > 11
                            || value.split('/').count() > 2
                            || value.split('/').any(|part| part.parse::<u16>().is_err()))
                    {
                        return Err(invalid("Enter a track number such as 3 or 3/12."));
                    }
                    command.arg("-metadata").arg(format!("{key}={value}"));
                }
            }
            _ => {}
        }
        command.args([
            "-map_chapters",
            "-1",
            "-threads:a",
            "4",
            "-c:a",
            if copy { "copy" } else { encoder },
        ]);
        if !copy && format.lossy() {
            command.arg("-b:a").arg(format!("{kbps}k"));
        }
        if matches!(format, AudioStudioFormat::Opus) && expected_rate.is_none() {
            command.args(["-ar", "48000"]);
        }
        command
            .args(["-fs", &OUTPUT_LIMIT.to_string(), "-f", muxer, "-y"])
            .arg(staged.path());
        stage("Processing audio");
        self.timed_output(&job, &mut command, staged.path(), expected)?;
        stage("Checking the output");
        let output = self.audio_probe(staged.path(), &job)?;
        let expected_codec = if copy { &source.codec } else { codec };
        let tolerance = if matches!(action, AudioJob::Speed { .. }) {
            (expected * 0.02).max(0.15)
        } else if merging {
            0.4
        } else {
            0.15
        };
        if output.codec != expected_codec
            || (output.seconds - expected).abs() > tolerance
            || expected_rate.is_some_and(|rate| rate != output.sample_rate)
            || expected_channels.is_some_and(|channels| channels != output.channels)
            || (metadata && output.cover != artwork)
        {
            return Err(invalid(
                "Output audio did not match the expected codec, duration, or track settings.",
            ));
        }
        if metadata
            && self.audio_fingerprint(input, &job)?
                != self.audio_fingerprint(staged.path(), &job)?
        {
            return Err(invalid("Metadata editing changed the audio packets."));
        }
        let bytes = staged.path().metadata()?.len();
        let input_bytes = files
            .iter()
            .map(|(_, metadata, _)| metadata.len())
            .sum::<u64>();
        for (path, before, _) in &files {
            verify_source(path, before)?;
        }
        if matches!(action, AudioJob::Compress { .. }) && bytes >= input_bytes {
            return Ok(ExportResult::NoSavings {
                input_bytes,
                target_bytes: None,
            });
        }
        let (path, output_bytes) = staged.validate_and_publish(|file| {
            job.check()?;
            let bytes = file.metadata()?.len();
            if bytes == 0 || bytes >= OUTPUT_LIMIT {
                return Err(invalid("Audio output exceeded its size limit."));
            }
            Ok(bytes)
        })?;
        Ok(ExportResult::Saved {
            path,
            input_bytes,
            output_bytes,
            method: "Audio Studio",
            target_bytes: None,
        })
    }

    fn decoded_audio_hash(&self, path: &Path, job: &Job<'_>) -> io::Result<Vec<u8>> {
        let mut command = self.audio_command();
        Self::audio_input(&mut command, path, None);
        command.args([
            "-map",
            "0:a:0",
            "-c:a",
            "pcm_s32le",
            "-f",
            "hash",
            "-hash",
            "sha256",
            "pipe:1",
        ]);
        job.run(&mut command, 256, None)?
            .ok_or_else(|| invalid("Could not verify decoded audio."))
    }

    pub fn compress_audio_lossless(
        &self,
        source: &Path,
        destination: &Path,
        cancelled: impl Fn() -> bool,
        stage: impl Fn(&'static str),
    ) -> io::Result<ExportResult> {
        self.compress_audio_flac(source, destination, FlacEffort::Maximum, cancelled, stage)
    }

    fn compress_audio_flac(
        &self,
        source: &Path,
        destination: &Path,
        effort: FlacEffort,
        cancelled: impl Fn() -> bool,
        stage: impl Fn(&'static str),
    ) -> io::Result<ExportResult> {
        require_extension(destination, "flac")?;
        let input = local_input(source)?;
        let snapshot = input.metadata()?;
        let input_bytes = snapshot.len();
        let job = Job::new(&cancelled);
        let info = self.audio_probe(&input, &job)?;
        if !info.lossless_eligible || !(1..=8).contains(&info.channels) || info.sample_rate == 0 {
            return Err(invalid(
                "Maximum Lossless accepts compatible integer PCM, FLAC, or ALAC audio.",
            ));
        }
        stage("Reading original audio samples");
        let expected = self.decoded_audio_hash(&input, &job)?;
        let levels: &[(&str, &str)] = match effort {
            FlacEffort::Fast => &[("8", "Encoding FLAC")],
            FlacEffort::Maximum => &[
                ("12", "Trying FLAC level 12"),
                ("8", "Trying FLAC level 8"),
                ("5", "Trying FLAC level 5"),
            ],
        };
        let mut best: Option<(StagedOutput, u64)> = None;
        let mut encode_error = None;
        for &(level, label) in levels {
            let candidate = StagedOutput::new(destination)?;
            let mut command = self.audio_command();
            Self::audio_input(&mut command, &input, None);
            command
                .args([
                    "-map",
                    "0:a:0",
                    "-map",
                    "0:v?",
                    "-map_metadata",
                    "0",
                    "-map_chapters",
                    "-1",
                    "-c:a",
                    "flac",
                    "-c:v",
                    "copy",
                    "-disposition:v",
                    "attached_pic",
                    "-compression_level",
                    level,
                    "-fs",
                    &OUTPUT_LIMIT.to_string(),
                    "-f",
                    "flac",
                    "-y",
                ])
                .arg(candidate.path());
            stage(label);
            if let Err(error) =
                self.timed_output(&job, &mut command, candidate.path(), info.seconds)
            {
                job.check()?;
                encode_error = Some(error);
                continue;
            }
            let bytes = candidate.path().metadata()?.len();
            if bytes == 0
                || bytes >= OUTPUT_LIMIT
                || best.as_ref().is_some_and(|(_, size)| bytes >= *size)
            {
                continue;
            }
            stage("Verifying decoded audio samples");
            let verified = (|| -> io::Result<bool> {
                let output = self.audio_probe(candidate.path(), &job)?;
                Ok(output.codec == "flac"
                    && output.channels == info.channels
                    && output.sample_rate == info.sample_rate
                    && output.cover == info.cover
                    && self.decoded_audio_hash(candidate.path(), &job)? == expected)
            })();
            job.check()?;
            if matches!(verified, Ok(true)) {
                best = Some((candidate, bytes));
            }
        }
        verify_source(&input, &snapshot)?;
        let Some((best, output_bytes)) = best else {
            return Err(encode_error
                .unwrap_or_else(|| invalid("No candidate preserved all decoded audio samples.")));
        };
        if output_bytes >= input_bytes {
            return Ok(ExportResult::NoSavings {
                input_bytes,
                target_bytes: None,
            });
        }
        let (path, ()) = best.validate_and_publish(|_| job.check())?;
        Ok(ExportResult::Saved {
            path,
            input_bytes,
            output_bytes,
            method: "FLAC · decoded samples verified",
            target_bytes: None,
        })
    }

    fn audio_fingerprint(&self, path: &Path, job: &Job<'_>) -> io::Result<Vec<u8>> {
        let mut command = self.audio_command();
        Self::audio_input(&mut command, path, None);
        command.args([
            "-map", "0:a:0", "-c:a", "copy", "-f", "hash", "-hash", "sha256", "pipe:1",
        ]);
        job.run(&mut command, 256, None)?
            .ok_or_else(|| invalid("Could not verify audio packets."))
    }
}
