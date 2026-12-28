use crate::process::{Control, Event};
use crate::{lock, new_id, strings, valid_quality, App, Failure, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::{AppHandle, Manager};

const MP3_STAGE: &str = ".cut.mp3";

#[derive(Clone, Copy, Serialize)]
pub struct Target {
    pub id: &'static str,
    label: &'static str,
    kind: &'static str,
    seconds: u32,
    min: u32,
}

pub const TARGETS: &[Target] = &[
    Target {
        id: "flova",
        label: "Flova upload · parts up to 8 min",
        kind: "upload",
        seconds: 478,
        min: 0,
    },
    Target {
        id: "kling3",
        label: "Kling 3.0 Omni reference · up to 8 s",
        kind: "ref",
        seconds: 8,
        min: 3,
    },
    Target {
        id: "gemini",
        label: "Gemini Omni Flash reference · up to 10 s",
        kind: "ref",
        seconds: 10,
        min: 0,
    },
    Target {
        id: "wan3",
        label: "Wan 3.0 reference · up to 15 s",
        kind: "ref",
        seconds: 15,
        min: 0,
    },
    Target {
        id: "minimax",
        label: "MiniMax H3 reference · up to 15 s",
        kind: "ref",
        seconds: 15,
        min: 0,
    },
    Target {
        id: "seedance2",
        label: "Seedance 2.0 reference · up to 16 s",
        kind: "ref",
        seconds: 16,
        min: 0,
    },
    Target {
        id: "seedance25",
        label: "Seedance 2.5 reference · up to 30 s",
        kind: "ref",
        seconds: 30,
        min: 0,
    },
    Target {
        id: "kling4",
        label: "Kling 4.0 reference · up to 30 s",
        kind: "ref",
        seconds: 30,
        min: 0,
    },
    Target {
        id: "mp3",
        label: "MP3",
        kind: "song",
        seconds: 0,
        min: 0,
    },
];

fn find_target(id: &str) -> Option<Target> {
    TARGETS.iter().copied().find(|t| t.id == id)
}

pub fn video_target(id: &str) -> bool {
    find_target(id).is_some_and(|t| t.kind != "song")
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Request {
    url: String,
    target: String,
    mode: String,
    start: String,
    quality: String,
}

#[derive(Clone, Serialize)]
pub struct Part {
    pub name: String,
    start: f64,
    end: f64,
    seconds: f64,
    bytes: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: String,
    #[serde(flatten)]
    request: Request,
    phase: &'static str,
    percent: u32,
    eta_seconds: i64,
    parts_done: usize,
    parts_total: usize,
    title: String,
    duration: f64,
    pub folder: PathBuf,
    thumbs: PathBuf,
    height: u64,
    pub files: Vec<Part>,
    error: Option<Failure>,
}

pub struct Task {
    pub view: Mutex<Job>,
    pub control: Control,
    work: PathBuf,
    output_dir: PathBuf,
    encoder: &'static str,
    target: Target,
    start: f64,
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn parse_start(mut s: &str, query: bool) -> f64 {
    if query && digits(s) {
        return s.parse().unwrap_or(-1.0);
    }
    let mut n = 0.0;
    if query && !s.is_empty() {
        for unit in ['h', 'm', 's'] {
            n *= 60.0;
            if let Some((value, rest)) = s.split_once(unit) {
                if !digits(value) {
                    return -1.0;
                }
                n += value.parse::<f64>().unwrap_or(f64::INFINITY);
                s = rest;
            }
        }
        return if s.is_empty() { n } else { -1.0 };
    }
    let units: Vec<_> = s.split(':').collect();
    if !(2..=3).contains(&units.len()) || !digits(units[0]) {
        return -1.0;
    }
    for (i, unit) in units.iter().enumerate() {
        if i > 0 && (!digits(unit) || unit.len() != 2 || unit.as_bytes()[0] > b'5') {
            return -1.0;
        }
        n = n * 60.0 + unit.parse::<f64>().unwrap_or(f64::INFINITY);
    }
    n
}

fn youtube_link(raw: &str) -> std::result::Result<tauri::Url, Failure> {
    let not_link = || Failure::new("not_link", "This isn't a YouTube video link.");
    let url = tauri::Url::parse(raw).map_err(|_| not_link())?;
    let (scheme, rest) = raw.split_once("://").ok_or_else(not_link)?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = url.host_str().ok_or_else(not_link)?;
    if !scheme.eq_ignore_ascii_case(url.scheme())
        || !authority.eq_ignore_ascii_case(host)
        || !matches!(url.scheme(), "http" | "https")
        || !matches!(
            host,
            "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com" | "youtu.be"
        )
    {
        return Err(not_link());
    }
    Ok(url)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Lookup {
    url: String,
}

#[tauri::command]
pub async fn lookup(app: AppHandle, body: Value) -> std::result::Result<Value, Failure> {
    let request: Lookup = serde_json::from_value(body).map_err(|_| Failure::failed())?;
    let raw = request.url.trim().to_owned();
    youtube_link(&raw)?;
    tauri::async_runtime::spawn_blocking(move || {
        let backend = app.state::<App>();
        if !lock(&backend.inner).tools.ready {
            return Err(Failure::failed());
        }
        let args = backend.yt_args(&["--ignore-config", "--no-playlist", "-J", "--", &raw]);
        let info = backend
            .output(&backend.background, "yt-dlp", &args)
            .and_then(|text| Ok(serde_json::from_str::<Value>(&text)?))
            .map_err(|e| match e.downcast_ref::<Failure>() {
                Some(failure) => failure.clone(),
                None => {
                    backend.log(&e);
                    Failure::new("unavailable", "This video isn't available.")
                }
            })?;
        if !info["duration"].as_f64().is_some_and(|n| n > 0.0) {
            return Err(Failure::new(
                "unavailable",
                "This video has no fixed length, so it can't be cut.",
            ));
        }
        Ok(serde_json::json!({
            "url": raw, "title": info["title"], "duration": info["duration"], "thumbnail": info["thumbnail"]
        }))
    })
    .await
    .map_err(|_| Failure::failed())?
}

#[tauri::command]
pub fn start(app: AppHandle, body: Value) -> std::result::Result<Job, Failure> {
    let backend = app.state::<App>();
    let mut inner = lock(&backend.inner);
    if inner.closing || inner.confirming || !inner.tools.ready || crate::updating(&inner) {
        return Err(Failure::failed());
    }
    if body["target"] == "mp3"
        && ["mode", "start", "quality"]
            .iter()
            .any(|key| body.get(*key).is_some())
    {
        return Err(Failure::failed());
    }
    let mut request: Request = serde_json::from_value(body).map_err(|_| Failure::failed())?;
    let raw = request.url.trim();
    let url = youtube_link(raw)?;
    request.url = raw.to_owned();
    let target = find_target(&request.target).ok_or_else(Failure::failed)?;
    let mut start = 0.0;
    if target.kind == "upload" {
        if !valid_quality(&request.quality) || !request.mode.is_empty() || !request.start.is_empty()
        {
            return Err(Failure::failed());
        }
    } else if target.kind == "ref" {
        if !request.quality.is_empty()
            || !matches!(request.mode.as_str(), "whole" | "one")
            || (request.mode != "one" && !request.start.is_empty())
        {
            return Err(Failure::failed());
        }
        if request.mode == "one" {
            start = url.query_pairs().find(|(k, _)| k == "t").map_or_else(
                || parse_start(&request.start, false),
                |(_, v)| parse_start(&v, true),
            );
        }
    }
    let id = new_id();
    let task = Arc::new(Task {
        work: backend.cache.join("work").join(&id),
        output_dir: inner.settings.output_dir.clone(),
        encoder: inner.encoder,
        target,
        start,
        control: Control::default(),
        view: Mutex::new(Job {
            thumbs: backend.cache.join("thumbs").join(&id),
            id,
            request,
            phase: "probe",
            percent: 0,
            eta_seconds: -1,
            parts_done: 0,
            parts_total: 0,
            title: String::new(),
            duration: 0.0,
            folder: PathBuf::new(),
            height: 0,
            files: Vec::new(),
            error: None,
        }),
    });
    let initial = lock(&task.view).clone();
    let worker = task.clone();
    let handle = app.clone();
    inner.workers.retain(|w| !w.is_finished());
    inner
        .workers
        .push(std::thread::spawn(move || worker.execute(handle)));
    inner.jobs.push(task);
    Ok(initial)
}

impl Task {
    pub fn running(&self) -> bool {
        matches!(lock(&self.view).phase, "probe" | "download" | "cut")
    }

    fn execute(&self, handle: AppHandle) {
        let app = handle.state::<App>();
        let mut result = self.process(&handle, &app);
        if let Err(e) = crate::remove_dir(&self.work) {
            app.log(&e);
            if result.is_ok() {
                result = Err(e.into());
            }
        }
        let mut job = lock(&self.view);
        if self.target.kind == "song" && job.files.is_empty() && !job.folder.as_os_str().is_empty()
        {
            let _ = fs::remove_dir(&job.folder);
        }
        if self.control.stopped() {
            job.phase = "stopped";
        } else if let Err(err) = result {
            app.log(&err);
            job.error = Some(
                err.downcast_ref::<Failure>()
                    .cloned()
                    .unwrap_or_else(Failure::failed),
            );
            job.phase = "error";
        } else {
            job.phase = "done";
            job.percent = 100;
            job.parts_total = job.parts_done;
        }
        job.eta_seconds = 0;
    }

    fn progress(&self, done: f64, total: f64, since: Instant) {
        if total <= 0.0 || done < 0.0 {
            return;
        }
        let mut job = lock(&self.view);
        job.percent = job.percent.max((100.0 * done / total).min(100.0) as u32);
        if done > 0.0 {
            job.eta_seconds =
                ((total - done).max(0.0) * since.elapsed().as_secs_f64() / done).ceil() as i64;
        }
    }

    fn process(&self, handle: &AppHandle, app: &App) -> Result<()> {
        let request = lock(&self.view).request.clone();
        let fast = request.quality == "fast";
        let single = request.mode == "one";
        let song = self.target.kind == "song";
        let (format, container) = if song {
            ("ba[ext=m4a]/ba/b", "")
        } else if fast {
            (
                "bv*[vcodec^=avc1][height<=1080]+ba[ext=m4a]/b[ext=mp4]",
                "mp4",
            )
        } else {
            (
                "bv*[vcodec~='^vp0?9'][height<=1080]+ba/bv*[vcodec^=avc1][height<=1080]+ba/b",
                "mkv",
            )
        };
        let mut args = app.yt_args(&[
            "--ignore-config",
            "--no-playlist",
            "-f",
            format,
            "-S",
            "proto",
        ]);
        if !song {
            args.extend(strings(&["--merge-output-format", container]));
        }
        let mut probe = args.clone();
        probe.extend(strings(&["-J", "--", &request.url]));
        let info: Value = serde_json::from_str(&app.output(&self.control, "yt-dlp", &probe)?)?;
        let duration = info["duration"]
            .as_f64()
            .filter(|n| *n > 0.0)
            .ok_or("missing video duration")?;
        let title = info["title"].as_str().unwrap_or("");
        let clip = if song {
            duration
        } else if self.target.kind == "ref" {
            f64::from(self.target.seconds) - 0.1
        } else if fast {
            470.0
        } else {
            f64::from(self.target.seconds)
        };
        {
            let mut job = lock(&self.view);
            job.title = title.into();
            job.duration = duration;
        }
        if single && (self.start < 0.0 || self.start + clip > duration) {
            let n = duration as u64;
            return Err(Failure::new(
                "start_past_end",
                format!(
                    "The video is only {}:{:02}:{:02} long.",
                    n / 3600,
                    n / 60 % 60,
                    n % 60
                ),
            )
            .into());
        }
        if self.control.stopped() {
            return Err("stopped".into());
        }
        let length = if single { clip } else { duration };
        let (from, to) = if single {
            (
                (self.start - 2.0).max(0.0),
                (self.start + clip + 2.0).min(duration),
            )
        } else {
            (0.0, duration)
        };
        let download_size = download_bytes(&info);
        crate::private_dir(&self.work)?;
        fs::create_dir_all(&self.output_dir)?;
        if download_size > 0 {
            let working = if single {
                (download_size as f64 * (to - from) / duration).ceil() as u64
            } else {
                download_size
            };
            let output = if song {
                (192_000.0 * length / 8.0).ceil() as u64
            } else if fast {
                working
            } else {
                (4_200_000.0 * length / 8.0).ceil() as u64
            };
            let needed = working.saturating_add(output);
            let free = fs4::available_space(&self.output_dir)?;
            let cache_free = fs4::available_space(&self.work)?;
            if free < needed || cache_free < working {
                return Err(Failure::new(
                    "no_space",
                    format!(
                        "Not enough free space. This video needs about {:.1} GB.",
                        (needed as f64 / 1e8).ceil() / 10.0
                    ),
                )
                .into());
            }
        }
        let folder = create_output(&self.output_dir, title)?;
        if !song {
            let thumbs = lock(&self.view).thumbs.clone();
            crate::private_dir(&thumbs)?;
        }
        handle
            .asset_protocol_scope()
            .allow_directory(&folder, false)?;
        {
            let mut job = lock(&self.view);
            job.folder = folder;
            job.phase = "download";
            job.parts_total = (length / clip).ceil() as usize;
        }
        args.extend(strings(&[
            "--newline",
            "--progress",
            "--progress-template",
            "download:%(progress.downloaded_bytes)s/%(progress.total_bytes_estimate)s",
            "--print",
            "after_move:filepath",
            "--no-simulate",
            "-o",
            &self.work.join("source.%(ext)s").to_string_lossy(),
        ]));
        if single {
            args.extend(strings(&["--download-sections", &format!("*{from}-{to}")]));
        }
        args.extend(strings(&["--", &request.url]));
        let source = self.download(app, &args, download_size)?;
        let meta = probe_file(app, &self.control, &source, song)?;
        {
            let mut job = lock(&self.view);
            job.phase = "cut";
            job.percent = 0;
            job.eta_seconds = -1;
        }
        self.cut(app, &source, meta, clip, length, self.start - from)
    }

    fn download(&self, app: &App, args: &[String], size: u64) -> Result<PathBuf> {
        for attempt in 1..=3 {
            let since = Instant::now();
            let (mut previous, mut finished) = (0u64, 0u64);
            let mut source = None;
            let mut forbidden = false;
            let result = app.run(&self.control, None, "yt-dlp", args, |event| {
                if let Event::Line {
                    text,
                    stderr,
                    complete,
                } = event
                {
                    forbidden |= stderr && text.contains("HTTP Error 403");
                    if !complete {
                        return Ok(());
                    }
                    let path = Path::new(text);
                    if path.parent() == Some(&self.work)
                        && path
                            .file_name()
                            .is_some_and(|n| n.to_string_lossy().starts_with("source."))
                    {
                        source = Some(path.to_owned());
                    } else if let Some((n, est)) = text.split_once('/') {
                        if let Ok(n) = n.parse::<u64>() {
                            if n < previous {
                                finished = finished.saturating_add(previous);
                            }
                            previous = n;
                            let total = est
                                .parse::<f64>()
                                .map_or(size, |v| size.max(finished.saturating_add(v as u64)));
                            self.progress(finished.saturating_add(n) as f64, total as f64, since);
                        }
                    }
                }
                Ok(())
            });
            match result {
                Ok(()) => return source.ok_or_else(|| "missing downloaded file path".into()),
                Err(e) if attempt == 3 || !forbidden || self.control.stopped() => return Err(e),
                Err(_) => {
                    fs::remove_dir_all(&self.work)?;
                    crate::private_dir(&self.work)?;
                    app.log(format!(
                        "retrying download after HTTP Error 403 (attempt {} of 3)",
                        attempt + 1
                    ));
                    let mut job = lock(&self.view);
                    job.percent = 0;
                    job.eta_seconds = -1;
                }
            }
        }
        unreachable!()
    }
}

fn download_bytes(info: &Value) -> u64 {
    fn size(v: &Value) -> Option<u64> {
        ["filesize", "filesize_approx"]
            .iter()
            .find_map(|k| v[k].as_u64().filter(|n| *n > 0))
    }
    size(info)
        .or_else(|| {
            info["requested_formats"]
                .as_array()?
                .iter()
                .try_fold(0u64, |sum, v| sum.checked_add(size(v)?))
        })
        .unwrap_or(0)
}

pub(crate) fn create_output(parent: &Path, title: &str) -> io::Result<PathBuf> {
    let cleaned: String = title
        .chars()
        .filter(|c| !c.is_control() && !r#"\/:*?"<>|"#.contains(*c))
        .collect();
    let truncated: String = cleaned.trim().chars().take(80).collect();
    let mut base = truncated.trim().trim_end_matches(['.', ' ']).to_owned();
    if base.is_empty() {
        base = "Video".into();
    }
    #[cfg(windows)]
    {
        let stem = base
            .split('.')
            .next()
            .unwrap_or("")
            .trim_end_matches(' ')
            .to_ascii_uppercase();
        let reserved = matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|n| {
                matches!(
                    n,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            });
        if reserved {
            base.insert(0, '_');
        }
    }
    for n in 1u64.. {
        let path = if n == 1 {
            parent.join(&base)
        } else {
            parent.join(format!("{base} ({n})"))
        };
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

struct Media {
    duration: f64,
    fps: f64,
    height: u64,
}

fn probe_file(app: &App, control: &Control, path: &Path, song: bool) -> Result<Media> {
    let args = strings(&[
        "-v",
        "error",
        "-select_streams",
        "v:0",
        "-show_entries",
        "format=duration:stream=height,avg_frame_rate,r_frame_rate",
        "-of",
        "json",
        &path.to_string_lossy(),
    ]);
    let info: Value = serde_json::from_str(&app.output(control, "ffprobe", &args)?)?;
    let invalid = "missing video stream or duration";
    let duration = info["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|n| n.is_finite() && *n > 0.0)
        .ok_or(invalid)?;
    let stream = &info["streams"][0];
    if !song && stream.is_null() {
        return Err(invalid.into());
    }
    let fps = ["avg_frame_rate", "r_frame_rate"]
        .iter()
        .find_map(|k| {
            let (n, d) = stream[k].as_str()?.split_once('/')?;
            let (n, d) = (n.parse::<f64>().ok()?, d.parse::<f64>().ok()?);
            (n > 0.0 && d > 0.0).then_some(n / d)
        })
        .unwrap_or(0.0);
    Ok(Media {
        duration,
        fps,
        height: stream["height"].as_u64().unwrap_or(0),
    })
}

fn encode_args(encoder: &str, fps: f64) -> Vec<String> {
    let mut args = strings(&[
        "-vf",
        "scale=-2:'min(1080,ih)'",
        "-pix_fmt",
        "yuv420p",
        "-c:v",
        encoder,
    ]);
    if encoder == "libx264" {
        args.extend(strings(&["-preset", "veryfast"]));
    }
    args.extend(strings(&[
        "-profile:v",
        "high",
        "-b:v",
        "4M",
        "-maxrate",
        "5M",
        "-bufsize",
        "8M",
        "-g",
        &((2.0 * fps).round() as u64).max(1).to_string(),
        "-c:a",
        "aac",
        "-b:a",
        "192k",
    ]));
    args
}

struct Parts<'a> {
    app: &'a App,
    task: &'a Task,
    folder: PathBuf,
    prefix: &'static str,
    width: usize,
    index: usize,
    timeline: f64,
    whole: bool,
}

impl Parts<'_> {
    fn name(&self, index: usize) -> String {
        format!("{}-{:0width$}.mp4", self.prefix, index, width = self.width)
    }

    fn stage(&self, index: usize) -> PathBuf {
        self.folder.join(format!(".cut-{}", self.name(index)))
    }

    fn publish(&mut self, last: bool) -> Result<()> {
        let song = self.task.target.kind == "song";
        let path = if song {
            self.folder.join(MP3_STAGE)
        } else {
            self.stage(self.index)
        };
        let part = probe_file(self.app, &self.app.background, &path, song)?;
        if song {
            let name = format!(
                "{}.mp3",
                self.folder
                    .file_name()
                    .ok_or("missing folder name")?
                    .to_string_lossy()
            );
            if self.task.control.stopped() {
                return Err("stopped".into());
            }
            return self.finish(&path, name, part);
        }
        let reference = self.task.target.kind == "ref";
        let max = if reference {
            f64::from(self.task.target.seconds)
        } else {
            480.0
        };
        if part.duration > max {
            let message = if reference {
                "A clip came out longer than the model allows. Try again."
            } else {
                "A part came out longer than 8 minutes. Use Best quality for this video."
            };
            return Err(Failure::new("part_too_long", message).into());
        }
        if last && self.whole && part.duration < f64::from(self.task.target.min) {
            fs::remove_file(path)?;
            return Ok(());
        }
        let name = self.name(self.index + 1);
        let thumb = lock(&self.task.view).thumbs.join(format!("{name}.jpg"));
        let args = strings(&[
            "-hide_banner",
            "-nostdin",
            "-ss",
            &(part.duration / 2.0).to_string(),
            "-i",
            &path.to_string_lossy(),
            "-frames:v",
            "1",
            "-vf",
            "scale=320:-2",
            "-q:v",
            "5",
            "-update",
            "1",
            &thumb.to_string_lossy(),
        ]);
        self.app
            .run(&self.app.background, None, "ffmpeg", &args, |_| Ok(()))?;
        self.finish(&path, name, part)
    }

    fn finish(&mut self, path: &Path, name: String, part: Media) -> Result<()> {
        let bytes = fs::metadata(path)?.len();
        fs::rename(path, self.folder.join(&name))?;
        let end = self.timeline + part.duration;
        let mut job = lock(&self.task.view);
        job.files.push(Part {
            name,
            start: self.timeline,
            end,
            seconds: part.duration,
            bytes,
        });
        job.parts_done = job.files.len();
        job.parts_total = job.parts_total.max(job.parts_done);
        job.height = part.height;
        self.timeline = end;
        self.index += 1;
        Ok(())
    }

    fn collect(&mut self) -> Result<()> {
        if self.task.target.kind == "song" {
            return Ok(());
        }
        while self.stage(self.index + 1).try_exists()? {
            self.publish(false)?;
        }
        Ok(())
    }
}

impl Drop for Parts<'_> {
    fn drop(&mut self) {
        if self.task.target.kind == "song" {
            if self.index == 0 {
                if let Err(e) = crate::remove_file(&self.folder.join(MP3_STAGE)) {
                    self.app.log(e);
                }
            }
            return;
        }
        for i in self.index.. {
            match fs::remove_file(self.stage(i)) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => break,
                Err(e) => {
                    self.app.log(e);
                    break;
                }
            }
        }
    }
}

impl Task {
    fn cut(
        &self,
        app: &App,
        source: &Path,
        meta: Media,
        clip: f64,
        length: f64,
        offset: f64,
    ) -> Result<()> {
        let job = lock(&self.view);
        let single = job.request.mode == "one";
        let fast = job.request.quality == "fast";
        let song = self.target.kind == "song";
        let title = job.title.clone();
        let mut parts = Parts {
            app,
            task: self,
            folder: job.folder.clone(),
            prefix: if self.target.kind == "ref" {
                "clip"
            } else {
                "part"
            },
            width: if job.parts_total >= 100 || single {
                3
            } else {
                2
            },
            index: 0,
            timeline: self.start,
            whole: job.request.mode == "whole",
        };
        drop(job);
        let mut args = strings(&[
            "-hide_banner",
            "-nostdin",
            "-progress",
            "pipe:1",
            "-nostats",
        ]);
        if single {
            args.extend(strings(&["-ss", &offset.to_string()]));
        }
        args.extend(strings(&["-i", &source.to_string_lossy()]));
        if single {
            args.extend(strings(&["-t", &clip.to_string()]));
        }
        if song {
            args.extend(strings(&[
                "-map",
                "0:a:0",
                "-map_metadata",
                "-1",
                "-metadata",
                &format!("title={title}"),
                "-c:a",
                "libmp3lame",
                "-b:a",
                "192k",
                MP3_STAGE,
            ]));
        } else {
            args.extend(strings(&["-map", "0:v:0", "-map", "0:a:0"]));
            if fast {
                args.extend(strings(&["-c", "copy"]));
            } else {
                if meta.fps <= 0.0 {
                    return Err("missing frame rate".into());
                }
                args.extend(encode_args(self.encoder, meta.fps));
            }
            if single {
                args.extend(strings(&[
                    "-movflags",
                    "+faststart",
                    &format!(".cut-{}", parts.name(0)),
                ]));
            } else {
                if self.target.kind == "ref" {
                    args.extend(strings(&[
                        "-force_key_frames",
                        &format!("expr:gte(t,n_forced*{clip})"),
                    ]));
                }
                args.extend(strings(&[
                    "-f",
                    "segment",
                    "-segment_time",
                    &clip.to_string(),
                    "-reset_timestamps",
                    "1",
                    "-segment_format_options",
                    "movflags=+faststart",
                    &format!(".cut-{}-%0{}d.mp4", parts.prefix, parts.width),
                ]));
            }
        }
        let since = Instant::now();
        let dir = parts.folder.clone();
        let mut collect_failed = false;
        let result = app.run(&self.control, Some(&dir), "ffmpeg", &args, |event| {
            match event {
                Event::Tick => {
                    let result = parts.collect();
                    collect_failed = result.is_err();
                    result?;
                }
                Event::Line {
                    text,
                    stderr: false,
                    complete: true,
                } => {
                    if let Some(us) = text
                        .strip_prefix("out_time_us=")
                        .and_then(|n| n.parse::<i64>().ok())
                    {
                        self.progress(us as f64 / 1e6, length, since);
                    }
                }
                _ => {}
            }
            Ok(())
        });
        if !collect_failed {
            parts.collect()?;
        }
        result?;
        parts.publish(true)
    }
}
