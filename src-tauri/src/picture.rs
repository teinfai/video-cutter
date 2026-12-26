use crate::draw::{self, Part};
use crate::process::{Control, Event};
use crate::youtube::{Upload, UploadBody, UploadView};
use crate::{
    lock, new_id, private_dir, remove_dir, remove_file, strings, App, Failure, Inner, Reply,
    Result, TempFile,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

pub const IMAGES: [&str; 7] = ["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff"];
const VIDEOS: [&str; 6] = ["mp4", "mov", "m4v", "mkv", "webm", "avi"];
pub const SOUND: [&[&str]; 2] = [
    &[
        "mp3", "m4a", "m4b", "aac", "wav", "aif", "aiff", "flac", "opus", "ogg", "oga", "wma",
        "caf",
    ],
    &VIDEOS,
];
fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub fn usable(path: &Path, lists: &[&[&str]]) -> bool {
    let ext = extension(path);
    path.is_absolute() && path.is_file() && lists.iter().any(|l| l.contains(&ext.as_str()))
}

pub fn parse<T: serde::de::DeserializeOwned>(body: Value) -> Reply<T> {
    serde_json::from_value(body).map_err(|_| Failure::failed())
}

pub async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Reply<T> + Send + 'static,
) -> Reply<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|_| Failure::failed())?
}

pub fn ready(app: &App) -> Reply<&'static str> {
    let inner = lock(&app.inner);
    if inner.tools.ready {
        Ok(inner.encoder)
    } else {
        Err(Failure::new(
            "not_ready",
            "Video tools are still getting ready.",
        ))
    }
}

pub fn session_dir(app: &App, session: &str) -> Reply<PathBuf> {
    if session.len() != 32 || !session.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Failure::failed());
    }
    let dir = app.cache.join("thumbs").join(format!("pic-{session}"));
    if dir.is_dir() {
        Ok(dir)
    } else {
        Err(Failure::failed())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PickBody {
    kind: String,
}

#[tauri::command]
pub async fn pick_files(app: AppHandle, body: Value) -> Reply<Vec<String>> {
    let request: PickBody = parse(body)?;
    let (title, lists): (&str, Vec<&[&str]>) = match request.kind.as_str() {
        "picture" => ("Pictures and videos", vec![&IMAGES, &VIDEOS]),
        "song" => ("Music and videos", SOUND.to_vec()),
        "video" => ("Videos", vec![&VIDEOS]),
        "shots" => ("Pictures", vec![&IMAGES]),
        _ => return Err(Failure::failed()),
    };
    let extensions: Vec<&str> = lists.concat();
    let handle = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let picker = handle.dialog().file().add_filter(title, &extensions);
        if request.kind != "shots" {
            picker.blocking_pick_file().map(|file| vec![file])
        } else {
            picker.blocking_pick_files()
        }
    })
    .await
    .map_err(|_| Failure::failed())?;
    Ok(picked
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| p.into_path().ok())
        .map(|p| p.to_string_lossy().into_owned())
        .collect())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PathBody {
    path: String,
}

fn video_duration(backend: &App, control: &Control, path: &str) -> Result<f64> {
    let probe = strings(&[
        "-v",
        "error",
        "-show_entries",
        "format=duration",
        "-of",
        "json",
        path,
    ]);
    let info: Value = serde_json::from_str(&backend.output(control, "ffprobe", &probe)?)?;
    info["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|n| n.is_finite() && *n > 0.0)
        .ok_or("missing video duration".into())
}

pub fn example(app: &AppHandle, control: &Control, dir: &Path, source: &str) -> Reply<PathBuf> {
    let backend = app.state::<App>();
    let bad = || Failure::new("bad_video", "This video can't be opened.");
    let path = Path::new(source);
    let duration = if path.is_absolute() {
        if !usable(path, &[&VIDEOS]) {
            return Err(bad());
        }
        None
    } else {
        let info = tauri::async_runtime::block_on(crate::job::lookup(
            app.clone(),
            json!({"url": source}),
        ))?;
        Some(info["duration"].as_f64().ok_or_else(bad)?)
    };
    let build = || -> Result<PathBuf> {
        let download = TempFile(dir.join(format!("{}.mp4", new_id())));
        let mut start = 0.0;
        let input = if let Some(seconds) = duration {
            let from = (seconds / 2.0 - 2.0).max(0.0);
            let args = backend.yt_args(&[
                "--ignore-config",
                "--no-playlist",
                "--no-part",
                "--force-overwrites",
                "-f",
                "bv[height<=480]",
                "-S",
                "proto",
                "--download-sections",
                &format!("*{from}-{}", from + 4.0),
                "-o",
                &download.0.to_string_lossy(),
                "--",
                source.trim(),
            ]);
            for attempt in 1..=3 {
                let mut forbidden = false;
                let result = backend.run(control, None, "yt-dlp", &args, |event| {
                    if let Event::Line {
                        text, stderr: true, ..
                    } = event
                    {
                        forbidden |= text.contains("HTTP Error 403");
                    }
                    Ok(())
                });
                if result.is_ok() || !forbidden || attempt == 3 {
                    result?;
                    break;
                }
            }
            download.0.as_path()
        } else {
            start = (video_duration(&backend, control, source)? / 2.0 - 2.0).max(0.0);
            path
        };
        let image = dir.join("example.jpg");
        let args = strings(&[
            "-hide_banner",
            "-nostdin",
            "-y",
            "-ss",
            &start.to_string(),
            "-t",
            "4",
            "-i",
            &input.to_string_lossy(),
            "-vf",
            "fps=2,scale=480:270:force_original_aspect_ratio=decrease,pad=480:270:(ow-iw)/2:(oh-ih)/2:black,tile=4x2",
            "-frames:v",
            "1",
            "-update",
            "1",
            &image.to_string_lossy(),
        ]);
        remove_file(&image)?;
        backend.run(control, None, "ffmpeg", &args, |_| Ok(()))?;
        if !image.is_file() {
            return Err(bad().into());
        }
        Ok(image)
    };
    build().map_err(|e| {
        backend.log(&e);
        e.downcast_ref::<Failure>().cloned().unwrap_or_else(bad)
    })
}

#[tauri::command]
pub async fn load_picture(app: AppHandle, body: Value) -> Reply<Value> {
    let request: PathBody = parse(body)?;
    blocking(move || {
        let backend = app.state::<App>();
        let path = PathBuf::from(&request.path);
        let ext = extension(&path);
        if ext == "m4p" {
            return Err(Failure::new(
                "protected",
                "This file is protected and can't be used.",
            ));
        }
        if !usable(&path, &[&IMAGES, &VIDEOS]) {
            return Err(Failure::failed());
        }
        ready(&backend)?;
        let video = VIDEOS.contains(&ext.as_str());
        let session = new_id();
        let dir = backend.cache.join("thumbs").join(format!("pic-{session}"));
        private_dir(&dir).map_err(|e| backend.fail(e))?;
        let built = || -> Result<()> {
            let mut args = strings(&["-hide_banner", "-nostdin", "-y"]);
            if video {
                let duration = video_duration(&backend, &backend.background, &request.path)?;
                args.extend(strings(&["-ss", &(duration / 2.0).to_string()]));
            }
            args.extend(strings(&[
                "-i",
                &request.path,
                "-vf",
                "scale=1920:1080:force_original_aspect_ratio=increase:flags=lanczos,crop=1920:1080,setsar=1",
                "-frames:v",
                "1",
                "-update",
                "1",
                &dir.join("picture.png").to_string_lossy(),
            ]));
            backend.run(&backend.background, None, "ffmpeg", &args, |_| Ok(()))
        };
        if let Err(e) = built() {
            backend.log(&e);
            let _ = remove_dir(&dir);
            return Err(Failure::new(
                "bad_picture",
                if video {
                    "Can't take a picture from this video."
                } else {
                    "This picture can't be opened."
                },
            ));
        }
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok(json!({
            "session": session, "name": name,
            "picture": dir.join("picture.png"), "fromVideo": video
        }))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PathsBody {
    paths: Vec<String>,
}

#[tauri::command]
pub async fn media_info(app: AppHandle, body: Value) -> Reply<Vec<Value>> {
    let request: PathsBody = parse(body)?;
    if request.paths.len() > 200 {
        return Err(Failure::failed());
    }
    blocking(move || {
        let backend = app.state::<App>();
        ready(&backend)?;
        let mut list = Vec::new();
        for raw in &request.paths {
            let path = PathBuf::from(raw);
            if !usable(&path, &SOUND) {
                continue;
            }
            let args = strings(&[
                "-v",
                "error",
                "-show_entries",
                "format=duration:format_tags:stream=codec_type",
                "-of",
                "json",
                raw,
            ]);
            let info = backend
                .output(&backend.background, "ffprobe", &args)
                .and_then(|text| Ok(serde_json::from_str::<Value>(&text)?));
            let info = match info {
                Ok(info) => info,
                Err(e) => {
                    backend.log(e);
                    continue;
                }
            };
            let Some(seconds) = info["format"]["duration"]
                .as_str()
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|n| n.is_finite())
            else {
                continue;
            };
            let sound = info["streams"]
                .as_array()
                .is_some_and(|s| s.iter().any(|v| v["codec_type"] == "audio"));
            let found = info["format"]["tags"].as_object();
            let tags: Vec<&str> = ["title", "artist", "genre"]
                .iter()
                .filter_map(|key| {
                    found?
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case(key))?
                        .1
                        .as_str()
                })
                .collect();
            list.push(json!({
                "path": raw,
                "name": path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                "seconds": seconds, "sound": sound, "tags": tags.join(", ")
            }));
        }
        Ok(list)
    })
    .await
}

fn next_shot(dir: &Path) -> Reply<usize> {
    let used: Vec<String> = fs::read_dir(dir)
        .map_err(|_| Failure::failed())?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    (1..=20)
        .find(|n| {
            let prefix = format!("shot-{n}.");
            !used.iter().any(|u| u.starts_with(&prefix))
        })
        .ok_or_else(|| Failure::new("too_many", "That's enough screenshots for one picture."))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShotBody {
    session: String,
    path: String,
}

#[tauri::command]
pub fn add_shot(app: AppHandle, body: Value) -> Reply<Value> {
    let request: ShotBody = parse(body)?;
    let backend = app.state::<App>();
    let dir = session_dir(&backend, &request.session)?;
    let source = PathBuf::from(&request.path);
    if !usable(&source, &[&IMAGES]) {
        return Err(Failure::failed());
    }
    let name = format!("shot-{}.{}", next_shot(&dir)?, extension(&source));
    fs::copy(&source, dir.join(&name)).map_err(|e| backend.fail(e))?;
    Ok(json!({"name": name, "path": dir.join(&name)}))
}

pub fn raw_body<'a>(
    request: &'a tauri::ipc::Request<'_>,
    header: &str,
) -> Reply<(&'a [u8], &'a str)> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(Failure::failed());
    };
    let value = request
        .headers()
        .get(header)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    Ok((bytes, value))
}

fn image_kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        Some("png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else {
        None
    }
}

#[tauri::command]
pub fn paste_shot(app: AppHandle, request: tauri::ipc::Request<'_>) -> Reply<Value> {
    let backend = app.state::<App>();
    let (bytes, session) = raw_body(&request, "session")?;
    let dir = session_dir(&backend, session)?;
    let ext = image_kind(bytes).ok_or_else(Failure::failed)?;
    if bytes.len() > 20_000_000 {
        return Err(Failure::failed());
    }
    let name = format!("shot-{}.{ext}", next_shot(&dir)?);
    fs::write(dir.join(&name), bytes).map_err(|e| backend.fail(e))?;
    Ok(json!({"name": name, "path": dir.join(&name)}))
}

#[tauri::command]
pub fn save_thumbnail(app: AppHandle, request: tauri::ipc::Request<'_>) -> Reply<()> {
    let backend = app.state::<App>();
    let (bytes, session) = raw_body(&request, "session")?;
    let dir = session_dir(&backend, session)?;
    if image_kind(bytes) != Some("jpg") || bytes.len() > 20_000_000 {
        return Err(Failure::failed());
    }
    fs::write(dir.join("thumbnail.jpg"), bytes).map_err(|e| backend.fail(e))
}

#[derive(Debug)]
pub struct Faults(pub Vec<(String, String)>);
impl std::fmt::Display for Faults {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (_, text) in &self.0 {
            writeln!(f, "{text}")?;
        }
        Ok(())
    }
}
impl std::error::Error for Faults {}

fn pixels(
    app: &App,
    control: &Control,
    source: &Path,
    filter: &str,
    format: &str,
    size: usize,
    kept: &Path,
) -> Result<Vec<u8>> {
    if fs::metadata(kept).map_or(true, |m| m.len() != size as u64) {
        let made = TempFile(kept.with_file_name(format!(".still-{}", new_id())));
        let args = strings(&[
            "-hide_banner",
            "-nostdin",
            "-y",
            "-i",
            &source.to_string_lossy(),
            "-vf",
            filter,
            "-frames:v",
            "1",
            "-f",
            "rawvideo",
            "-pix_fmt",
            format,
            &made.0.to_string_lossy(),
        ]);
        app.run(control, None, "ffmpeg", &args, |_| Ok(()))?;
        fs::rename(&made.0, kept)?;
    }
    let found = fs::read(kept)?;
    if found.len() != size {
        return Err("bad still".into());
    }
    Ok(found)
}

#[allow(clippy::too_many_arguments)]
pub fn film(
    app: &App,
    control: &Control,
    picture: &Path,
    dir: &Path,
    parts: &[Part],
    encoder: &str,
    out: &Path,
    preview: bool,
    mut percent: impl FnMut(u32),
) -> Result<()> {
    let (width, height, count) = if preview {
        (960, 540, 312)
    } else {
        (1920, 1080, 1440)
    };
    let still = pixels(
        app,
        control,
        picture,
        &format!("scale={width}:{height}"),
        "rgb24",
        width * height * 3,
        &dir.join(format!("still-{width}.rgb")),
    )?;
    let art = picture.with_file_name("art");
    let ready = draw::prepare(parts, width, height, |painted, w, h| {
        pixels(
            app,
            control,
            &art.join(&painted.picture),
            &format!("format=gbrap,premultiply=inplace=1,scale={w}:{h}"),
            "rgba",
            w * h * 4,
            &dir.join(format!("{}-{w}x{h}.rgba", painted.picture)),
        )
        .map_err(|e| app.log(e))
        .ok()
    })
    .map_err(Faults)?;
    let mut args = strings(&[
        "-hide_banner",
        "-y",
        "-progress",
        "pipe:1",
        "-nostats",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgb24",
        "-s",
        &format!("{width}x{height}"),
        "-r",
        "24",
        "-i",
        "-",
    ]);
    args.extend(strings(&if preview {
        [
            "-filter_complex",
            "format=yuv420p,split[p0][p1];[p0]trim=start_frame=24:end_frame=312,setpts=PTS-STARTPTS[a];[p1]trim=end_frame=24,setpts=PTS-STARTPTS[b];[a][b]xfade=duration=1:offset=11",
        ]
    } else {
        ["-vf", "format=yuv420p"]
    }));
    args.extend(encode(encoder, if preview { "preview" } else { "moving" }));
    args.extend(strings(&[
        "-an",
        "-movflags",
        "+faststart",
        &out.to_string_lossy(),
    ]));
    let mut command = std::process::Command::new(app.bin("ffmpeg"));
    command.args(args);
    let seconds = if preview { 12.0 } else { 60.0 };
    let mut wrote = Ok(());
    app.run_with(
        control,
        None,
        command,
        "ffmpeg",
        Some(Box::new(|stdin| {
            wrote = draw::frames(&still, width, height, &ready, count, stdin);
        })),
        |event| {
            if let Event::Line {
                text,
                stderr: false,
                complete: true,
            } = event
            {
                if let Some(us) = text
                    .strip_prefix("out_time_us=")
                    .and_then(|n| n.parse::<f64>().ok())
                {
                    percent((us / 1e4 / seconds).clamp(0.0, 100.0) as u32);
                }
            }
            Ok(())
        },
    )?;
    Ok(wrote?)
}

fn encode(encoder: &str, kind: &str) -> Vec<String> {
    let software = encoder == "libx264";
    strings(match (kind, software) {
        ("moving", true) => &[
            "-c:v",
            "libx264",
            "-preset",
            "slower",
            "-tune",
            "animation",
            "-crf",
            "27",
            "-g",
            "48",
            "-pix_fmt",
            "yuv420p",
        ],
        ("moving", false) => &[
            "-c:v",
            "h264_videotoolbox",
            "-b:v",
            "2M",
            "-g",
            "48",
            "-pix_fmt",
            "yuv420p",
        ],
        ("still", true) => &[
            "-c:v",
            "libx264",
            "-preset",
            "slower",
            "-tune",
            "stillimage",
            "-crf",
            "27",
            "-g",
            "240",
            "-pix_fmt",
            "yuv420p",
        ],
        ("still", false) => &[
            "-c:v",
            "h264_videotoolbox",
            "-b:v",
            "1M",
            "-g",
            "240",
            "-pix_fmt",
            "yuv420p",
        ],
        (_, true) => &[
            "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-pix_fmt", "yuv420p",
        ],
        (_, false) => &[
            "-c:v",
            "h264_videotoolbox",
            "-b:v",
            "3M",
            "-pix_fmt",
            "yuv420p",
        ],
    })
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoJob {
    id: String,
    name: String,
    phase: &'static str,
    percent: u32,
    folder: PathBuf,
    file: String,
    seconds: f64,
    bytes: u64,
    upload: Option<UploadView>,
    error: Option<Failure>,
}

pub struct PictureTask {
    pub view: Mutex<VideoJob>,
    pub control: Control,
    work: PathBuf,
    session: PathBuf,
    parts: Vec<Part>,
    song: PathBuf,
    upload: Mutex<Option<Upload>>,
    encoder: &'static str,
    output_dir: PathBuf,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StartBody {
    session: String,
    song: String,
    name: String,
    animated: bool,
    upload: Option<UploadBody>,
}

fn spawn(inner: &mut Inner, app: &AppHandle, task: Arc<PictureTask>, again: bool) {
    let handle = app.clone();
    inner.workers.retain(|w| !w.is_finished());
    inner
        .workers
        .push(std::thread::spawn(move || task.execute(handle, again)));
}

fn open_for_work(inner: &Inner) -> bool {
    !inner.closing && !inner.confirming && inner.tools.ready && !crate::updating(inner)
}

#[tauri::command]
pub fn start_video(app: AppHandle, body: Value) -> Reply<VideoJob> {
    let backend = app.state::<App>();
    let request: StartBody = parse(body)?;
    let session = session_dir(&backend, &request.session)?;
    let song = PathBuf::from(&request.song);
    if !usable(&song, &SOUND) {
        return Err(Failure::failed());
    }
    let parts = if request.animated {
        crate::check::chosen(&backend, &request.session)?
    } else {
        Vec::new()
    };
    let name = clean_name(&request.name);
    let upload = match request.upload {
        Some(body) => {
            let thumbnail = fs::read(session.join("thumbnail.jpg")).map_err(|e| backend.fail(e))?;
            Some(Upload::new(&backend, body, thumbnail)?)
        }
        None => None,
    };
    let (upload, view) = upload.unzip();
    let mut inner = lock(&backend.inner);
    if !open_for_work(&inner) {
        return Err(Failure::failed());
    }
    let id = new_id();
    let task = Arc::new(PictureTask {
        work: backend.cache.join("work").join(&id),
        session,
        parts,
        song,
        upload: Mutex::new(upload),
        encoder: inner.encoder,
        output_dir: inner.settings.output_dir.clone(),
        control: Control::default(),
        view: Mutex::new(VideoJob {
            id,
            name,
            phase: "loop",
            percent: 0,
            folder: PathBuf::new(),
            file: String::new(),
            seconds: 0.0,
            bytes: 0,
            upload: view,
            error: None,
        }),
    });
    let initial = lock(&task.view).clone();
    spawn(&mut inner, &app, task.clone(), false);
    inner.pictures.push(task);
    drop(inner);
    crate::check::stop(&backend);
    Ok(initial)
}

fn clean_name(stem: &str) -> String {
    let cleaned: String = stem
        .chars()
        .filter(|c| !c.is_control() && !r#"\/:*?"<>|"#.contains(*c))
        .collect();
    let whole = cleaned.trim();
    let stem = match whole.to_ascii_lowercase().strip_suffix(".mp4") {
        Some(rest) => &whole[..rest.len()],
        None => whole,
    };
    let truncated: String = stem.chars().take(80).collect();
    let mut base = truncated.trim().trim_end_matches(['.', ' ']).to_owned();
    if base.is_empty() {
        base = "Song".into();
    }
    if cfg!(windows) {
        let head = base.split('.').next().unwrap_or("").to_ascii_uppercase();
        let numbered = head
            .strip_prefix("COM")
            .or_else(|| head.strip_prefix("LPT"))
            .is_some_and(|n| matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9"));
        if numbered || matches!(head.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
            base.insert(0, '_');
        }
    }
    base
}

impl PictureTask {
    pub fn running(&self) -> bool {
        matches!(
            lock(&self.view).phase,
            "loop" | "join" | "check" | "upload" | "confirm"
        )
    }

    fn execute(&self, handle: AppHandle, again: bool) {
        let app = handle.state::<App>();
        let mut result = if again {
            self.send(&app)
        } else {
            self.process(&app).and_then(|()| self.send(&app))
        };
        if let Err(e) = remove_dir(&self.work) {
            app.log(&e);
            if result.is_ok() {
                result = Err(e.into());
            }
        }
        let folder = lock(&self.view).folder.clone();
        if let Ok(entries) = fs::read_dir(&folder) {
            for entry in entries.filter_map(|e| e.ok()) {
                if entry.file_name().to_string_lossy().starts_with(".make-") {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        let mut job = lock(&self.view);
        if fs::remove_dir(&job.folder).is_ok() {
            job.folder = PathBuf::new();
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
        }
    }

    fn phase(&self, phase: &'static str, percent: u32) {
        let mut job = lock(&self.view);
        job.phase = phase;
        job.percent = percent.min(100);
    }

    fn ffmpeg(&self, app: &App, dir: Option<&Path>, args: &[String], total: f64) -> Result<()> {
        app.run(&self.control, dir, "ffmpeg", args, |event| {
            if let Event::Line {
                text,
                stderr: false,
                complete: true,
            } = event
            {
                if let Some(us) = text
                    .strip_prefix("out_time_us=")
                    .and_then(|n| n.parse::<f64>().ok())
                {
                    lock(&self.view).percent = (us / 1e4 / total).clamp(0.0, 100.0) as u32;
                }
            }
            Ok(())
        })
    }

    fn probe(&self, app: &App, path: &Path) -> Result<(Vec<(String, String)>, f64)> {
        let args = strings(&[
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,codec_name:format=duration",
            "-of",
            "json",
            &path.to_string_lossy(),
        ]);
        let info: Value = serde_json::from_str(&app.output(&self.control, "ffprobe", &args)?)?;
        let streams = info["streams"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|s| {
                let text = |key: &str| s[key].as_str().unwrap_or("").to_owned();
                (text("codec_type"), text("codec_name"))
            })
            .collect();
        let seconds = info["format"]["duration"]
            .as_str()
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|n| n.is_finite() && *n > 0.0)
            .ok_or("missing duration")?;
        Ok((streams, seconds))
    }

    fn process(&self, app: &App) -> Result<()> {
        let name = lock(&self.view).name.clone();
        let (streams, seconds) = self.probe(app, &self.song)?;
        let codec = streams
            .iter()
            .find(|s| s.0 == "audio")
            .map(|s| s.1.clone())
            .ok_or_else(|| Failure::new("no_sound", "The song has no sound."))?;
        private_dir(&self.work)?;
        fs::create_dir_all(&self.output_dir)?;
        let folder = crate::job::create_output(&self.output_dir, &name)?;
        {
            let mut job = lock(&self.view);
            job.folder = folder.clone();
            job.seconds = seconds;
        }
        let looped = self.work.join("loop.mp4");
        let picture = self.session.join("picture.png");
        if self.parts.is_empty() {
            let mut args = strings(&[
                "-hide_banner",
                "-nostdin",
                "-y",
                "-progress",
                "pipe:1",
                "-nostats",
                "-loop",
                "1",
                "-framerate",
                "24",
                "-i",
                &picture.to_string_lossy(),
                "-frames:v",
                "1440",
                "-vf",
                "format=yuv420p",
            ]);
            args.extend(encode(self.encoder, "still"));
            args.extend(strings(&[
                "-an",
                "-movflags",
                "+faststart",
                &looped.to_string_lossy(),
            ]));
            self.ffmpeg(app, None, &args, 60.0)?;
        } else {
            film(
                app,
                &self.control,
                &picture,
                &self.work,
                &self.parts,
                self.encoder,
                &looped,
                false,
                |percent| lock(&self.view).percent = percent,
            )?;
        }
        let per_second = fs::metadata(&looped)?.len() as f64 / 60.0 + 24_000.0;
        let needed = (seconds * per_second).ceil() as u64;
        if fs4::available_space(&self.output_dir)? < needed {
            return Err(Failure::new(
                "no_space",
                format!(
                    "Not enough free space. This video needs about {:.1} GB.",
                    (needed as f64 / 1e8).ceil() / 10.0
                ),
            )
            .into());
        }
        self.phase("join", 0);
        let target = format!("{name}.mp4");
        let staged = format!(".make-{target}");
        let mut args = strings(&[
            "-hide_banner",
            "-nostdin",
            "-progress",
            "pipe:1",
            "-nostats",
            "-stream_loop",
            "-1",
            "-i",
            &looped.to_string_lossy(),
            "-i",
            &self.song.to_string_lossy(),
            "-map",
            "0:v:0",
            "-map",
            "1:a:0",
            "-c:v",
            "copy",
        ]);
        if codec == "aac" {
            args.extend(strings(&["-c:a", "copy"]));
        } else {
            args.extend(strings(&["-c:a", "aac", "-b:a", "192k"]));
        }
        args.extend(strings(&[
            "-t",
            &seconds.to_string(),
            "-movflags",
            "+faststart",
            "-f",
            "mp4",
            &staged,
        ]));
        self.ffmpeg(app, Some(&folder), &args, seconds)?;
        self.phase("check", 0);
        let complete = self
            .probe(app, &folder.join(&staged))
            .is_ok_and(|(streams, made)| {
                let count = |kind: &str| streams.iter().filter(|s| s.0 == kind).count();
                count("video") == 1 && count("audio") == 1 && (made - seconds).abs() <= 1.0
            });
        if !complete {
            remove_file(&folder.join(&staged))?;
            return Err(
                Failure::new("check_failed", "Check failed. The video is not complete.").into(),
            );
        }
        fs::rename(folder.join(&staged), folder.join(&target))?;
        let bytes = fs::metadata(folder.join(&target))?.len();
        let mut job = lock(&self.view);
        job.file = target;
        job.bytes = bytes;
        Ok(())
    }

    fn send(&self, app: &App) -> Result<()> {
        let mut upload = lock(&self.upload);
        let Some(upload) = upload.as_mut() else {
            return Ok(());
        };
        let (folder, file) = {
            let job = lock(&self.view);
            (job.folder.clone(), job.folder.join(&job.file))
        };
        self.phase("upload", 0);
        let result =
            crate::youtube::publish(app, &self.control, upload, &file, |phase, percent| {
                self.phase(phase, percent)
            });
        let mut view = upload.view();
        if result.is_ok() && upload.delete_after {
            match fs::remove_file(&file) {
                Ok(()) => {
                    view.deleted = true;
                    let _ = fs::remove_dir(&folder);
                }
                Err(e) => app.log(e),
            }
        }
        lock(&self.view).upload = Some(view);
        result
    }
}

fn find_video(app: &AppHandle, id: &str) -> Reply<Arc<PictureTask>> {
    let backend = app.state::<App>();
    let found = lock(&backend.inner)
        .pictures
        .iter()
        .find(|p| lock(&p.view).id == id)
        .cloned();
    found.ok_or_else(Failure::failed)
}

#[tauri::command]
pub fn upload_again(app: AppHandle, body: Value) -> Reply<()> {
    let request = crate::job_request(body)?;
    let task = find_video(&app, &request.id)?;
    let backend = app.state::<App>();
    let mut inner = lock(&backend.inner);
    if !open_for_work(&inner) {
        return Err(Failure::failed());
    }
    {
        let mut job = lock(&task.view);
        if job.phase != "error"
            || job.upload.is_none()
            || job.file.is_empty()
            || !job.folder.join(&job.file).is_file()
        {
            return Err(Failure::failed());
        }
        job.phase = "upload";
        job.percent = 0;
        job.error = None;
    }
    spawn(&mut inner, &app, task, true);
    Ok(())
}

#[tauri::command]
pub fn stop_video(app: AppHandle, body: Value) -> Reply<()> {
    let request = crate::job_request(body)?;
    let task = find_video(&app, &request.id)?;
    task.control.stop(&app.state::<App>());
    Ok(())
}

#[tauri::command]
pub fn open_video(app: AppHandle, body: Value) -> Reply<()> {
    let request = crate::job_request(body)?;
    let backend = app.state::<App>();
    let task = find_video(&app, &request.id)?;
    let (folder, file) = {
        let job = lock(&task.view);
        if job.folder.as_os_str().is_empty() {
            return Err(Failure::failed());
        }
        (job.folder.clone(), job.folder.join(&job.file))
    };
    if file.is_file() {
        app.opener().reveal_item_in_dir(file)
    } else {
        app.opener()
            .open_path(folder.to_string_lossy(), None::<&str>)
    }
    .map_err(|e| backend.fail(e))
}
