use crate::store::{Store, Video};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs,
    io::{BufRead, BufReader, ErrorKind},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub const QUALITIES: [u16; 3] = [360, 480, 720];

pub fn download(
    store: Option<&Store>,
    directory: &Path,
    video: &Video,
    quality: u16,
    progress: impl Fn(String),
) -> Result<String> {
    crate::config::validate_download_directory(directory)?;
    let staging = tempfile::tempdir_in(directory)?;
    let format = format!(
        "b[ext=mp4][height<={quality}]/b[ext=mp4][width<={quality}]/\
         bv[ext=mp4][height<={quality}]+ba[ext=m4a]/bv[ext=mp4][width<={quality}]+ba[ext=m4a]"
    );
    let error_log = staging.path().join("errors.log");
    let mut command = Command::new("yt-dlp");
    #[cfg(target_os = "macos")]
    {
        let mut paths: Vec<_> = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect();
        paths.extend([PathBuf::from("/opt/homebrew/bin"), PathBuf::from("/usr/local/bin")]);
        command.env("PATH", std::env::join_paths(paths)?);
    }
    if store.is_none() {
        command.args([
            "--no-simulate",
            "--print",
            "before_dl:TUI_TITLE:%(title)S",
            "--print",
            "before_dl:TUI_CHANNEL:%(channel,uploader)S",
        ]);
    }
    let mut child = command.args([
            "--ignore-config",
            "--no-playlist",
            "--newline",
            "--progress",
            "--progress-delta",
            "0.2",
            "--progress-template",
            "download:TUI:%(progress._percent_str)s|%(progress._downloaded_bytes_str)s|%(progress._speed_str)s|%(progress._eta_str)s",
            "--progress-template",
            "postprocess:TUI_POSTPROCESS",
            "--merge-output-format",
            "mp4",
            "-f",
            &format,
            "-o",
        ])
        .arg(staging.path().join("video.%(ext)s"))
        .arg("--")
        .arg(format!("https://www.youtube.com/watch?v={}", video.id))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(fs::File::create(&error_log)?)
        .spawn()
        .context("Could not start yt-dlp. Check your PATH")?;

    let stdout = child
        .stdout
        .take()
        .context("yt-dlp output unavailable")?;
    let mut video = video.clone();
    for line in BufReader::new(stdout).split(b'\n').map_while(Result::ok) {
        let line = String::from_utf8_lossy(&line);
        if let Some(details) = line.trim().strip_prefix("TUI:") {
            let values = details
                .split('|')
                .map(str::trim)
                .zip(["", " ricevuti", "", " rimanenti"])
                .filter(|(value, _)| !value.is_empty() && *value != "Unknown" && *value != "NA")
                .map(|(value, suffix)| format!("{value}{suffix}"))
                .collect::<Vec<_>>();
            let message = if values.is_empty() {
                "Downloading…".into()
            } else {
                format!("Downloading · {}", values.join(" · "))
            };
            progress(message);
        } else if let Some(title) = line
            .trim()
            .strip_prefix("TUI_TITLE:")
            .filter(|value| !value.is_empty() && *value != "NA")
        {
            video.title = title.into();
        } else if let Some(channel) = line
            .trim()
            .strip_prefix("TUI_CHANNEL:")
            .filter(|value| !value.is_empty() && *value != "NA")
        {
            video.channel = channel.into();
        } else if line.trim() == "TUI_POSTPROCESS" {
            progress("Processing file…".into());
        }
    }
    if !child.wait()?.success() {
        let stderr = fs::read(&error_log)?;
        let stderr = String::from_utf8_lossy(&stderr);
        let message = stderr.lines().rev().find(|line| !line.trim().is_empty());
        bail!("{}", message.unwrap_or("yt-dlp stopped the download"));
    }

    progress("Saving MP4…".into());
    let candidate = staging.path().join("video.mp4");
    ensure!(
        fs::metadata(&candidate).is_ok_and(|file| file.is_file() && file.len() > 0),
        "yt-dlp did not produce an MP4"
    );
    let destination = publish(&candidate, directory, &video)?;
    let result = (|| -> Result<()> {
        let Some(store) = store else {
            return Ok(());
        };
        let saved_path = destination
            .to_str()
            .context("Invalid video path")?;
        ensure!(
            store.complete_download(&video.id, saved_path)?,
            "The video is no longer pending"
        );
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&destination);
    }
    result?;
    Ok(format!("Downloaded · {}", destination.display()))
}

fn publish(candidate: &Path, directory: &Path, video: &Video) -> Result<PathBuf> {
    let stem = format!(
        "{} - {}",
        filename_part(&video.channel, 70),
        filename_part(&video.title, 120)
    );
    for attempt in 0.. {
        let suffix = match attempt {
            0 => String::new(),
            1 => format!(" [{}]", video.id),
            _ => format!(" [{}] ({attempt})", video.id),
        };
        let destination = directory.join(format!("{stem}{suffix}.mp4"));
        match fs::hard_link(candidate, &destination) {
            Ok(()) => return Ok(destination),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    }
    unreachable!()
}

fn filename_part(text: &str, max_bytes: usize) -> String {
    let mut clean = String::new();
    for ch in text.trim().chars() {
        let safe = if ch.is_control() || "/\\:*?\"<>|".contains(ch) {
            '_'
        } else {
            ch
        };
        if clean.len() + safe.len_utf8() > max_bytes {
            break;
        }
        clean.push(safe);
    }
    let clean = clean.trim_matches(|ch: char| ch == '.' || ch.is_whitespace());
    if clean.is_empty() {
        "Untitled".into()
    } else {
        clean.into()
    }
}
