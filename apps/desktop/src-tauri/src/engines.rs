use std::{env, path::PathBuf};

use bytecraft_core::video::VideoEngine;

pub fn executable(
    key: Option<&str>,
    name: &str,
    #[cfg_attr(not(windows), allow(unused_variables))] managed_bin: &str,
    install_hint: &str,
) -> Result<PathBuf, String> {
    if let Some((key, path)) =
        key.and_then(|key| env::var_os(key).map(|path| (key, PathBuf::from(path))))
    {
        return if path.is_absolute() && path.is_file() {
            Ok(path)
        } else {
            Err(format!(
                "Set {key} to the absolute path of an installed {name} executable."
            ))
        };
    }
    let filename = format!("{name}{}", env::consts::EXE_SUFFIX);
    #[cfg(windows)]
    if let Some(root) = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
    {
        let candidate = root
            .join("ByteCraft")
            .join("beta-engines")
            .join(managed_bin)
            .join(&filename);
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    let paths = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&paths)
        .filter(|path| path.is_absolute())
        .map(|path| path.join(&filename))
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| missing_engine_message(name, install_hint))
}

#[cfg(windows)]
fn missing_engine_message(name: &str, _install_hint: &str) -> String {
    format!(
        "This tool needs {name}, which is not set up yet. Run the ByteCraft installer again \
         while connected to the Internet to download it."
    )
}

#[cfg(not(windows))]
fn missing_engine_message(_name: &str, install_hint: &str) -> String {
    install_hint.to_owned()
}

pub fn video_engine() -> Result<VideoEngine, String> {
    let hint = "Install FFmpeg and FFprobe using the ByteCraft installation guide.";
    Ok(VideoEngine::new(
        executable(Some("BYTECRAFT_FFMPEG"), "ffmpeg", "ffmpeg-9.0.2/bin", hint)?,
        executable(
            Some("BYTECRAFT_FFPROBE"),
            "ffprobe",
            "ffmpeg-9.0.2/bin",
            hint,
        )?,
    ))
}
