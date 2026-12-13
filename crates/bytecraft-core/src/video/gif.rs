use super::{convert::run_output, encode::publish, *};

#[derive(Clone, Copy, Deserialize)]
pub struct GifOptions {
    pub range: ClipRange,
    pub width: u16,
    pub fps: u8,
}

impl VideoEngine {
    pub fn create_gif(
        &self,
        input: &Path,
        destination: &Path,
        options: GifOptions,
        cancelled: impl Fn() -> bool,
        progress: impl Fn(&'static str),
    ) -> io::Result<ExportResult> {
        require_extension(destination, "gif")?;
        let input = local_input(input)?;
        let before = input.metadata()?;
        let job = Job::new(&cancelled);
        let info = self.probe(&input, &job)?;
        let length = options.range.duration(&info)?;
        let video = info.lossless_video()?;
        if !(64..=960).contains(&options.width)
            || !(2..=24).contains(&options.fps)
            || !(0.1..=30.0).contains(&length)
            || length * f64::from(options.fps) > 480.0
            || f64::from(options.width) * f64::from(video.height.unwrap_or_default())
                / f64::from(video.width.unwrap_or_default())
                > 1600.0
        {
            return Err(invalid(
                "Use 0.1–30 seconds, up to 480 frames, and a width of 64–960 pixels. Very tall clips need a smaller width.",
            ));
        }
        let stage = StagedOutput::new(destination)?;
        let palette = stage.path().with_file_name("palette.png");
        let base = format!(
            "trim=duration={length:.6},setpts=PTS-STARTPTS,fps={},scale={}:-1:flags=lanczos",
            options.fps, options.width
        );
        let mut analysis = self.seek_command(&input, Some(options.range.start));
        analysis
            .args(["-map", "0:v:0", "-an", "-filter_threads", "2", "-vf"])
            .arg(format!("{base},palettegen=stats_mode=diff"))
            .args([
                "-frames:v",
                "1",
                "-update",
                "1",
                "-threads:v",
                "1",
                "-f",
                "image2",
                "-y",
            ])
            .arg(&palette);
        progress("Building the GIF palette");
        run_output(&job, &mut analysis, &palette)?;
        let mut command = self.seek_command(&input, Some(options.range.start));
        command
            .args(["-protocol_whitelist", "file", "-f", "image2", "-i"])
            .arg(&palette)
            .args(["-filter_complex_threads", "2", "-filter_complex"])
            .arg(format!(
                "[0:v:0]{base}[v];[v][1:v:0]paletteuse=dither=sierra2_4a:diff_mode=rectangle[out]"
            ))
            .args(["-map", "[out]", "-an", "-loop", "0", "-f", "gif", "-y"])
            .arg(stage.path());
        progress("Encoding the GIF");
        self.timed_output(&job, &mut command, stage.path(), length)?;
        let output = self.probe_media(stage.path(), &job, "gif")?;
        let stream = output
            .streams
            .first()
            .ok_or_else(|| invalid("GIF contains no image frames."))?;
        if stream.codec_name.as_deref() != Some("gif")
            || stream.width != Some(u32::from(options.width))
        {
            return Err(invalid("The GIF did not have the requested dimensions."));
        }
        output.same_duration(length, (1.0 / f64::from(options.fps)) + 0.04)?;
        publish(stage, &input, &before, &job, "Animated GIF", None)
    }
}
