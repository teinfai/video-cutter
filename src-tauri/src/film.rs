use crate::process::{Control, Event};
use crate::{lock, picture, strings, App};
use serde::Deserialize;
use std::collections::{HashSet, VecDeque};
use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const COPIES: u32 = 6;
static TURN: Mutex<()> = Mutex::new(());

#[derive(Clone, Deserialize)]
pub struct Part {
    pub name: String,
    #[serde(default)]
    pub zh: String,
    #[serde(rename = "box")]
    pub area: [f64; 4],
}

fn parts(line: &str) -> Result<Vec<Part>, String> {
    let mut parts: Vec<Part> = serde_json::from_str(line).map_err(|e| format!("parts: {e}"))?;
    let mut names = HashSet::new();
    for part in &mut parts {
        if part.name.trim().is_empty() {
            return Err("a part has no name".into());
        }
        if !names.insert(&part.name) {
            return Err(format!("two parts have the name \"{}\"", part.name));
        }
        if part.zh.trim().is_empty() {
            part.zh.clone_from(&part.name);
        }
        let [x, y, w, h] = part.area;
        let (left, top) = (x.max(0.0), y.max(0.0));
        let width = (x + w).min(1920.0) - left;
        let height = (y + h).min(1080.0) - top;
        if width < 2.0 || height < 2.0 {
            return Err(format!(
                "part \"{}\": box must be at least 2 by 2 pixels inside the picture",
                part.name
            ));
        }
        part.area = [left, top, width, height];
    }
    Ok(parts)
}

pub fn copy(from: &Path, to: &Path) -> io::Result<()> {
    if !from.symlink_metadata()?.is_dir() {
        return Err(io::Error::other("expected an animation folder"));
    }
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let dest = to.join(entry.file_name());
        if kind.is_dir() {
            copy(&entry.path(), &dest)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}

pub fn command(run: &Path, folder: &Path) -> Vec<String> {
    let read = |path: &Path| path.to_string_lossy().replace(',', ",,");
    strings(&[
        "run",
        "--quiet",
        "--no-prompt",
        "--no-remote",
        "--no-npm",
        "--no-config",
        "--no-lock",
        &format!("--allow-read={},{}", read(folder), read(run)),
        &run.to_string_lossy(),
        &folder.join("film.js").to_string_lossy(),
    ])
}

#[derive(Debug)]
pub enum Unfinished {
    Fault(String),
    Failed,
}

#[allow(clippy::too_many_arguments)]
pub fn film(
    app: &App,
    control: &Control,
    run: &Path,
    folder: &Path,
    off: &[String],
    encoder: &str,
    out: &Path,
    preview: bool,
    mut percent: impl FnMut(u32) + Send,
) -> Result<Vec<Part>, Unfinished> {
    let _turn = lock(&TURN);
    let count = if preview { 312 } else { 1440 };
    let mut deno = Command::new(app.bin("deno"));
    deno.env("NO_COLOR", "1")
        .args(command(run, folder))
        .arg("0")
        .arg(count.to_string())
        .arg(COPIES.to_string())
        .args(off);
    let mut ffmpeg = Command::new(app.bin("ffmpeg"));
    ffmpeg.args([
        "-hide_banner",
        "-y",
        "-nostats",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgb24",
        "-s",
        "1920x1080",
        "-r",
        "24",
        "-i",
        "-",
    ]);
    ffmpeg.args(if preview {
        [
            "-filter_complex",
            "scale=960:540,format=yuv420p,split[p0][p1];[p0]trim=start_frame=24:end_frame=312,setpts=PTS-STARTPTS[a];[p1]trim=end_frame=24,setpts=PTS-STARTPTS[b];[a][b]xfade=duration=1:offset=11",
        ]
    } else {
        ["-vf", "format=yuv420p"]
    });
    ffmpeg
        .args(picture::encode(
            encoder,
            if preview { "preview" } else { "moving" },
        ))
        .args(["-an", "-movflags", "+faststart"])
        .arg(out);

    let mut found = None;
    let mut lines = VecDeque::new();
    let mut timeout = false;
    let mut frames = 0;
    let mut last = Instant::now();
    let progress = |event: Event<'_>| -> crate::Result<()> {
        match event {
            Event::Line { text, .. } => {
                last = Instant::now();
                if let Some(line) = text.strip_prefix("PARTS ").filter(|_| found.is_none()) {
                    found = Some(parts(line));
                    if matches!(found, Some(Err(_))) {
                        return Err("invalid parts".into());
                    }
                } else if let Some(n) = text
                    .strip_prefix("FRAME ")
                    .and_then(|s| s.parse::<u32>().ok())
                {
                    frames = n;
                    percent(n.min(count) * 100 / count);
                } else {
                    if lines.len() == 30 {
                        lines.pop_front();
                    }
                    lines.push_back(text.to_owned());
                }
            }
            Event::Tick if last.elapsed() >= Duration::from_secs(120) => {
                timeout = true;
                return Err("no frame came for 120 seconds".into());
            }
            _ => {}
        }
        Ok(())
    };
    let mut drawn = None;
    let encoded = app.run_with(
        control,
        None,
        ffmpeg,
        "ffmpeg",
        Some(Box::new(|stdin| {
            drawn = Some(app.run_with(
                control,
                Some(folder),
                deno,
                "deno",
                None,
                Some(Stdio::from(stdin)),
                progress,
            ));
        })),
        None,
        |_| Ok(()),
    );
    let fault = |why: &str| {
        let mut text = why.to_owned();
        for path in [folder, run] {
            if let Ok(url) = tauri::Url::from_file_path(path) {
                text = text.replace(url.as_str(), "");
            }
            text = text.replace(&*path.to_string_lossy(), "");
        }
        Unfinished::Fault(text.chars().take(2000).collect())
    };
    if let Err(e) = &encoded {
        app.log(e);
    }
    if control.stopped() || drawn.is_none() {
        return Err(Unfinished::Failed);
    }
    if timeout {
        return Err(fault("no frame came for 120 seconds"));
    }
    let parts = found.transpose().map_err(|why| fault(&why))?;
    if let Some(Err(e)) = drawn {
        app.log(&e);
        let why = lines.make_contiguous().join("\n");
        if e.is::<io::Error>() || why.contains("BrokenPipe") || why.contains("Broken pipe") {
            return Err(Unfinished::Failed);
        }
        return Err(fault(if why.is_empty() {
            "film.js stopped without reporting a reason"
        } else {
            &why
        }));
    }
    if frames != count {
        return Err(fault("film.js ended without drawing all frames"));
    }
    if encoded.is_err() {
        return Err(Unfinished::Failed);
    }
    parts.ok_or_else(|| fault("film.js did not report parts"))
}
