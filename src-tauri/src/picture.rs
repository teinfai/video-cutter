use crate::process::{Control, Event};
use crate::youtube::{Upload, UploadBody, UploadView};
use crate::{
    lock, new_id, private_dir, remove_dir, remove_file, strings, App, Failure, Inner, Reply,
    Result, TempFile,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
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
const MOVES: [&str; 10] = [
    "spin", "glow", "flicker", "steam", "breathe", "sway", "ripple", "snow", "rain", "dust",
];
const WEATHER: [&str; 3] = ["snow", "rain", "dust"];
const CAMERA: [&str; 8] = ["none", "in", "out", "left", "right", "up", "down", "sway"];
const MASK: (usize, usize) = (480, 270);

const TEXTURES: [(&str, &[u8]); 9] = [
    ("motes_far", include_bytes!("../textures/motes_far.png")),
    ("motes_near", include_bytes!("../textures/motes_near.png")),
    ("rain_far", include_bytes!("../textures/rain_far.png")),
    ("rain_near", include_bytes!("../textures/rain_near.png")),
    ("snow_far", include_bytes!("../textures/snow_far.png")),
    ("snow_near", include_bytes!("../textures/snow_near.png")),
    ("steam_mask", include_bytes!("../textures/steam_mask.png")),
    ("steam_tex", include_bytes!("../textures/steam_tex.png")),
    ("water_raw", include_bytes!("../textures/water_raw.png")),
];

static PREVIEWS: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Serialize)]
pub struct Part {
    name: String,
    zh: String,
    #[serde(rename = "move")]
    kind: &'static str,
    #[serde(rename = "box")]
    area: [i64; 4],
    shape: Vec<[i64; 2]>,
    on: bool,
    amount: i64,
    speed: i64,
}

#[derive(Clone, Serialize)]
pub struct Camera {
    #[serde(rename = "move")]
    kind: &'static str,
    amount: i64,
}

#[derive(Clone, Serialize)]
pub struct Scene {
    pub parts: Vec<Part>,
    pub camera: Camera,
}

impl Scene {
    fn still(&self) -> bool {
        self.camera.kind == "none" && !self.parts.iter().any(|p| p.on)
    }
}

fn name_of(value: &Value) -> String {
    value
        .as_str()
        .unwrap_or("")
        .trim()
        .chars()
        .take(40)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn number(value: &Value, default: i64, low: i64, high: i64) -> i64 {
    value
        .as_f64()
        .filter(|n| n.is_finite())
        .map_or(default, |n| n.round() as i64)
        .clamp(low, high)
}

fn span(at: i64, size: i64, limit: i64) -> (i64, i64) {
    let low = at.clamp(0, limit);
    let length = (at.saturating_add(size).clamp(0, limit) - low).max(8);
    (low.min(limit - length), length)
}

fn tidy_part(raw: &Value) -> Option<Part> {
    let name = name_of(&raw["name"]);
    let kind = MOVES.into_iter().find(|m| raw["move"] == *m)?;
    let area = raw["box"]
        .as_array()?
        .iter()
        .map(|v| {
            v.as_f64()
                .filter(|n| n.is_finite())
                .map(|n| n.round() as i64)
        })
        .collect::<Option<Vec<_>>>()?;
    let [w, h, x, y] = area[..] else {
        return None;
    };
    let (x, w) = span(x, w, 1920);
    let (y, h) = span(y, h, 1080);
    let mut shape: Vec<[i64; 2]> = raw["shape"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            Some([
                (p.get(0)?.as_f64()?.round() as i64).clamp(0, 1920),
                (p.get(1)?.as_f64()?.round() as i64).clamp(0, 1080),
            ])
        })
        .take(60)
        .collect();
    if shape.len() < 3 {
        shape.clear();
    }
    (!name.is_empty()).then(|| Part {
        name,
        zh: name_of(&raw["zh"]),
        kind,
        area: [w, h, x, y],
        shape,
        on: raw["on"].as_bool().unwrap_or(true),
        amount: number(&raw["amount"], 100, 30, 160),
        speed: number(&raw["speed"], 100, 25, 300),
    })
}

pub fn tidy(raw: &Value) -> Scene {
    Scene {
        parts: raw["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(tidy_part)
            .take(10)
            .collect(),
        camera: Camera {
            kind: CAMERA
                .into_iter()
                .find(|m| raw["camera"]["move"] == *m)
                .unwrap_or("none"),
            amount: number(&raw["camera"]["amount"], 100, 30, 160),
        },
    }
}

fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub fn usable(path: &Path, lists: &[&[&str]]) -> bool {
    let ext = extension(path);
    path.is_absolute() && path.is_file() && lists.iter().any(|l| l.contains(&ext.as_str()))
}

fn user(app: &App, e: Box<dyn std::error::Error + Send + Sync>) -> Failure {
    match e.downcast_ref::<Failure>() {
        Some(failure) => failure.clone(),
        None => app.fail(e),
    }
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

fn textures(app: &App) -> Result<PathBuf> {
    let dir = app.cache.join("textures");
    private_dir(&dir)?;
    for (name, bytes) in TEXTURES {
        let path = dir.join(format!("{name}.png"));
        if fs::metadata(&path).ok().map(|m| m.len()) != Some(bytes.len() as u64) {
            let (tmp, mut file) = TempFile::create(&dir, "texture")?;
            file.write_all(bytes)?;
            file.flush()?;
            drop(file);
            fs::rename(&tmp.0, &path)?;
        }
    }
    Ok(dir)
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

fn video_duration(backend: &App, path: &str) -> Result<f64> {
    let probe = strings(&[
        "-v",
        "error",
        "-show_entries",
        "format=duration",
        "-of",
        "json",
        path,
    ]);
    let info: Value =
        serde_json::from_str(&backend.output(&backend.background, "ffprobe", &probe)?)?;
    info["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|n| n.is_finite() && *n > 0.0)
        .ok_or("missing video duration".into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExampleBody {
    session: String,
    source: String,
}

#[tauri::command]
pub async fn load_example(app: AppHandle, body: Value) -> Reply<PathBuf> {
    let ExampleBody { session, source } = parse(body)?;
    let backend = app.state::<App>();
    ready(&backend)?;
    let dir = session_dir(&backend, &session)?;
    let bad = || Failure::new("bad_video", "This video can't be opened.");
    let path = Path::new(&source);
    let duration = if path.is_absolute() {
        if !usable(path, &[&VIDEOS]) {
            return Err(bad());
        }
        None
    } else {
        let info = crate::job::lookup(app.clone(), json!({"url": source})).await?;
        Some(info["duration"].as_f64().ok_or_else(bad)?)
    };
    blocking(move || {
        let backend = app.state::<App>();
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
                    let result = backend.run(&backend.background, None, "yt-dlp", &args, |event| {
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
                start = (video_duration(&backend, &source)? / 2.0 - 2.0).max(0.0);
                Path::new(&source)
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
            backend.run(&backend.background, None, "ffmpeg", &args, |_| Ok(()))?;
            if !image.is_file() {
                return Err(bad().into());
            }
            Ok(image)
        };
        build().map_err(|e| {
            backend.log(&e);
            e.downcast_ref::<Failure>().cloned().unwrap_or_else(bad)
        })
    })
    .await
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
                let duration = video_duration(&backend, &request.path)?;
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

fn mask(part: &Part) -> Vec<u8> {
    let [w, h, x, y] = part.area;
    let corners = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
    let shape: &[[i64; 2]] = if part.shape.is_empty() {
        &corners
    } else {
        &part.shape
    };
    let mut pixels = format!("P5\n{} {}\n255\n", MASK.0, MASK.1).into_bytes();
    for row in 0..MASK.1 {
        let py = (row * 4 + 2) as f64;
        for column in 0..MASK.0 {
            let px = (column * 4 + 2) as f64;
            let mut inside = false;
            let mut last = shape[shape.len() - 1];
            for &point in shape {
                let [xi, yi] = point.map(|v| v as f64);
                let [xj, yj] = last.map(|v| v as f64);
                if (yi > py) != (yj > py) && px < (xj - xi) * (py - yi) / (yj - yi) + xi {
                    inside = !inside;
                }
                last = point;
            }
            pixels.push(if inside { 255 } else { 0 });
        }
    }
    pixels
}

fn graph(
    scene: &Scene,
    half: bool,
    textures: &Path,
    masks: &Path,
    n: usize,
) -> Result<(String, Vec<PathBuf>)> {
    let size = if half { 0.5 } else { 1.0 };
    let px = |v: i64| (v as f64 * size).round() as i64;
    let (width, height) = (px(1920), px(1080));
    let soft = format!("format=gray,boxblur=2:2,scale={width}:{height}");
    let mut inputs: Vec<PathBuf> = Vec::new();
    let mut texture = |name: &str| -> usize {
        inputs.push(textures.join(format!("{name}.png")));
        inputs.len()
    };
    let parts: Vec<(usize, &Part)> = scene.parts.iter().enumerate().filter(|p| p.1.on).collect();
    let normal: Vec<_> = parts
        .iter()
        .filter(|p| !WEATHER.contains(&p.1.kind))
        .collect();
    let copies = normal
        .iter()
        .filter(|p| matches!(p.1.kind, "spin" | "breathe" | "sway" | "ripple"))
        .count();
    let mut lines = vec![format!(
        "[0]scale={width}:{height},format=rgba,loop=-1:1:0,split={}[b0]{};",
        copies + 1,
        (0..copies).map(|k| format!("[s{k}]")).collect::<String>()
    )];
    let mut masked: Vec<(usize, usize, &Part)> = Vec::new();
    let mut copy = 0;
    for (j, &&(i, part)) in normal.iter().enumerate() {
        let [w, h, x, y] = part.area.map(px);
        let (mut ox, mut oy) = (x, y);
        let strength = part.amount as f64 / 100.0;
        let speed = part.speed as f64 / 100.0;
        let cycles = |base: f64| 5.0 * (base * speed / 5.0).round().max(1.0);
        let source = if matches!(part.kind, "spin" | "breathe" | "sway" | "ripple") {
            copy += 1;
            format!("[s{}]crop={w}:{h}:{x}:{y}", copy - 1)
        } else {
            String::new()
        };
        match part.kind {
            "spin" => {
                let r = "hypot((X-W/2)/(W/2),(Y-H/2)/(H/2))";
                let turns = cycles(33.0);
                lines.push(format!(
                    "{source},scale={w}:{w},rotate=a='2*PI*{turns}*t/60':c=none,scale={w}:{h},geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':a='255*clip((1-{r})/0.04,0,1)*clip(({r}-0.1)/0.03,0,1)'[l{j}];"
                ));
            }
            "breathe" => {
                let b = format!(
                    "(1+{:.4}*(0.5+0.5*sin(2*PI*{}*T/60)))",
                    0.022 * strength,
                    cycles(15.0)
                );
                let (fx, fy) = (25.0 * size, 18.0 * size);
                lines.push(format!(
                    "{source},geq=r='r(X,H-(H-Y)/{b})':g='g(X,H-(H-Y)/{b})':b='b(X,H-(H-Y)/{b})':a='255*min(1,min(X,W-X)/{fx})*min(1,min(Y,H-Y)/{fy})'[l{j}];"
                ));
            }
            "sway" => {
                let shifted = format!(
                    "clip(X+{:.3}*sin(2*PI*{}*T/60+Y/{}),0,W-1)",
                    6.0 * strength * size,
                    cycles(20.0),
                    30.0 * size
                );
                let m = texture("");
                masked.push((m, i, part));
                lines.push(format!(
                    "{source},geq=r='r({shifted},Y)':g='g({shifted},Y)':b='b({shifted},Y)':a=255[sw{j}];[{m}]{soft},crop={w}:{h}:{x}:{y},loop=-1:1:0[mk{j}];[sw{j}][mk{j}]alphamerge[l{j}];"
                ));
            }
            "ripple" => {
                let water = texture("water_raw");
                let m = texture("");
                masked.push((m, i, part));
                let across = (3.0 * speed).round().max(1.0) / 1440.0;
                let down = (2.0 * speed).round().max(1.0) / 1440.0;
                let (push_x, push_y) = (0.06 * strength * size, 0.03 * strength * size);
                lines.push(format!(
                    "{source},format=gbrp,extractplanes=r+g+b[r{j}][g{j}][bl{j}];[{water}]format=gray,scale={w}:{h},loop=-1:1:0,split=2[wx{j}][wy{j}];[wx{j}]scroll=horizontal={across:.9},lut=c0='clip(128+(val-125)*{push_x:.4},0,255)',split=3[x0x{j}][x1x{j}][x2x{j}];[wy{j}]scroll=vertical={down:.9},lut=c0='clip(128+(val-125)*{push_y:.4},0,255)',split=3[y0x{j}][y1x{j}][y2x{j}];[g{j}][x0x{j}][y0x{j}]displace=edge=smear[dg{j}];[bl{j}][x1x{j}][y1x{j}]displace=edge=smear[db{j}];[r{j}][x2x{j}][y2x{j}]displace=edge=smear[dr{j}];[dg{j}][db{j}][dr{j}]mergeplanes=0x001020:gbrp,format=rgba[rp{j}];[{m}]{soft},crop={w}:{h}:{x}:{y},loop=-1:1:0[mk{j}];[rp{j}][mk{j}]alphamerge[l{j}];"
                ));
            }
            "glow" | "flicker" => {
                let big = w.max(h);
                let (r, alpha, wave) = if part.kind == "glow" {
                    (
                        big,
                        110.0,
                        format!(
                            "(0.75+0.25*sin(2*PI*{}*T/60+{:.1}))",
                            cycles(24.0),
                            2.1 * i as f64
                        ),
                    )
                } else {
                    (
                        (0.75 * big as f64).round() as i64,
                        130.0,
                        format!(
                            "(0.6+0.25*sin(2*PI*{}*T/60)+0.15*sin(2*PI*{}*T/60+1))",
                            cycles(180.0),
                            cycles(420.0)
                        ),
                    )
                };
                ox = (x as f64 + w as f64 / 2.0 - r as f64).round() as i64;
                oy = (y as f64 + h as f64 / 2.0 - r as f64).round() as i64;
                let full = 2 * r;
                let small = (full / 4).max(2);
                let alpha = (alpha * strength).min(255.0);
                lines.push(format!(
                    "color=black:s={small}x{small}:r=24,format=rgba,geq=r=255:g=212:b=145:a='{alpha:.1}*pow(max(0,1-hypot(X-W/2,Y-H/2)/(W/2)),2)*{wave}',scale={full}:{full}[l{j}];"
                ));
            }
            _ => {
                let t = texture("steam_tex");
                let m = texture("steam_mask");
                let rise = cycles(15.0) / 1440.0;
                let thick = (0.75 * strength).min(1.0);
                lines.push(format!(
                    "[{t}]format=gray,loop=-1:1:0,scroll=vertical={rise:.9},crop=120:150:0:0[st{j}];[{m}]format=gray,loop=-1:1:0[sm{j}];[st{j}][sm{j}]blend=all_mode=multiply,lut=c0='val*{thick:.4}'[sa{j}];color=white:s=120x150:r=24,format=rgba[sf{j}];[sf{j}][sa{j}]alphamerge,scale={w}:{h}[l{j}];"
                ));
            }
        }
        lines.push(format!(
            "[b{j}][l{j}]overlay=x={ox}:y={oy}:format=auto[b{}];",
            j + 1
        ));
    }
    lines.push(format!("[b{}]format=gbrp[z0];", normal.len()));
    let mut layer = 0;
    for kind in WEATHER {
        for &(i, part) in parts.iter().filter(|p| p.1.kind == kind) {
            let strength = part.amount as f64 / 100.0;
            let speed = part.speed as f64 / 100.0;
            let cycles = |base: f64| 5.0 * (base * speed / 5.0).round().max(1.0);
            let whole = |base: f64| (base * speed).round().max(1.0);
            let (names, down, across, mix, opacity) = match kind {
                "rain" => (
                    ["rain_far", "rain_near"],
                    [cycles(30.0), cycles(60.0)],
                    [0.0, 0.0],
                    [",colorchannelmixer=rr=0.85:gg=0.92"; 2],
                    [0.5, 0.7],
                ),
                "snow" => (
                    ["snow_far", "snow_near"],
                    [cycles(5.0), cycles(10.0)],
                    [whole(1.0), -whole(2.0)],
                    [""; 2],
                    [0.8, 0.95],
                ),
                _ => (
                    ["motes_far", "motes_near"],
                    [whole(2.0), whole(4.0)],
                    [-whole(1.0), -whole(2.0)],
                    [
                        ",colorchannelmixer=bb=0.75:gg=0.95",
                        ",colorchannelmixer=bb=0.7:gg=0.93",
                    ],
                    [0.35, 0.4],
                ),
            };
            let textures = names.map(&mut texture);
            let m = texture("");
            masked.push((m, i, part));
            let j = layer;
            lines.push(format!(
                "[{m}]{soft},format=gbrp,loop=-1:1:0,split[m0x{j}][m1x{j}];"
            ));
            for (k, side) in textures.iter().enumerate() {
                lines.push(format!(
                    "[{side}]scale={width}:{height},loop=-1:1:0,scroll=vertical={:.9}:horizontal={:.9},format=gbrp{}[t{k}x{j}];[t{k}x{j}][m{k}x{j}]blend=all_mode=multiply[c{k}x{j}];",
                    -down[k] / 1440.0,
                    across[k] / 1440.0,
                    mix[k],
                ));
            }
            let [far, near] = opacity.map(|o| (o * strength).min(1.0));
            lines.push(format!(
                "[z{j}][c0x{j}]blend=all_mode=screen:all_opacity={far:.3}[y{j}];[y{j}][c1x{j}]blend=all_mode=screen:all_opacity={near:.3}[z{}];",
                j + 1
            ));
            layer += 1;
        }
    }
    let k = scene.camera.amount as f64 / 100.0;
    let c = "2*PI*5*on/1440";
    let (mx, my) = ("(iw-iw/zoom)/2", "(ih-ih/zoom)/2");
    let (mut x, mut y) = (mx.to_owned(), my.to_owned());
    let zoom = match scene.camera.kind {
        "in" => Some(format!("1+{:.4}*(1-cos({c}))/2", 0.15 * k)),
        "out" => Some(format!("1+{:.4}*(1+cos({c}))/2", 0.15 * k)),
        "left" | "right" => {
            let sign = if scene.camera.kind == "left" {
                "+"
            } else {
                "-"
            };
            x = format!("{mx}*(1{sign}0.95*cos({c}))");
            Some(format!("{:.4}", 1.0 + 0.1 * k))
        }
        "up" | "down" => {
            let sign = if scene.camera.kind == "up" { "+" } else { "-" };
            y = format!("{my}*(1{sign}0.95*cos({c}))");
            Some(format!("{:.4}", 1.0 + 0.1 * k))
        }
        "sway" => {
            x = format!("{mx}*(1+0.7*sin({c}))");
            y = format!("{my}*(1+0.3*sin(2*{c}))");
            Some(format!("{:.4}", 1.0 + 0.08 * k))
        }
        _ => None,
    };
    lines.push(match zoom {
        Some(z) => format!(
            "[z{layer}]format=yuv420p,scale={}:{}:flags=lanczos,zoompan=z='{z}':x='{x}':y='{y}':d=1:s={width}x{height}:fps=24,format=yuv420p[out]",
            width * 2,
            height * 2
        ),
        None => format!("[z{layer}]format=yuv420p[out]"),
    });
    if half {
        if let Some(last) = lines.last_mut() {
            *last = last.replace("[out]", "[p]");
        }
        lines.push(
            ";[p]split[p0][p1];[p0]trim=start_frame=24:end_frame=312,setpts=PTS-STARTPTS[a];[p1]trim=end_frame=24,setpts=PTS-STARTPTS[b];[a][b]xfade=duration=1:offset=11[out]".into(),
        );
    }
    for (input, i, part) in masked {
        let path = masks.join(format!("mask-{n}-{i}.pgm"));
        fs::write(&path, mask(part))?;
        inputs[input - 1] = path;
    }
    Ok((lines.join("\n"), inputs))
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
            "-c:v", "libx264", "-preset", "veryfast", "-crf", "28", "-pix_fmt", "yuv420p",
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

fn render_args(
    app: &App,
    picture: &Path,
    dir: &Path,
    n: usize,
    scene: &Scene,
    encoder: &str,
    out: &Path,
) -> Result<Vec<String>> {
    let preview = n > 0;
    let graph_file = dir.join(format!("graph-{n}.txt"));
    let (text, inputs) = graph(scene, preview, &textures(app)?, dir, n)?;
    fs::write(&graph_file, text)?;
    let mut args = strings(&["-hide_banner", "-nostdin", "-y"]);
    if !preview {
        args.extend(strings(&["-progress", "pipe:1", "-nostats"]));
    }
    for path in std::iter::once(picture.to_path_buf()).chain(inputs) {
        args.extend(strings(&[
            "-framerate",
            "24",
            "-i",
            &path.to_string_lossy(),
        ]));
    }
    args.extend(strings(&[
        "-filter_complex_script",
        &graph_file.to_string_lossy(),
        "-map",
        "[out]",
        "-frames:v",
        if preview { "288" } else { "1440" },
    ]));
    args.extend(encode(encoder, if preview { "preview" } else { "moving" }));
    args.extend(strings(&[
        "-an",
        "-movflags",
        "+faststart",
        &out.to_string_lossy(),
    ]));
    Ok(args)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewBody {
    session: String,
    scene: Value,
}

#[tauri::command]
pub async fn preview(app: AppHandle, body: Value) -> Reply<String> {
    let request: PreviewBody = parse(body)?;
    blocking(move || {
        let backend = app.state::<App>();
        let encoder = ready(&backend)?;
        let dir = session_dir(&backend, &request.session)?;
        let scene = tidy(&request.scene);
        if scene.still() {
            return Ok(String::new());
        }
        let n = PREVIEWS.fetch_add(1, Ordering::Relaxed) + 1;
        let out = dir.join(format!("preview-{n}.mp4"));
        let run = || -> Result<()> {
            let args = render_args(
                &backend,
                &dir.join("picture.png"),
                &dir,
                n,
                &scene,
                encoder,
                &out,
            )?;
            backend.run(&backend.background, None, "ffmpeg", &args, |_| Ok(()))
        };
        run().map_err(|e| user(&backend, e))?;
        Ok(out.to_string_lossy().into_owned())
    })
    .await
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
    scene: Scene,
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
    scene: Value,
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
        scene: tidy(&request.scene),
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
    Ok(initial)
}

fn clean_name(stem: &str) -> String {
    let cleaned: String = stem
        .chars()
        .filter(|c| !c.is_control() && !r#"\/:*?"<>|"#.contains(*c))
        .collect();
    let truncated: String = cleaned.trim().chars().take(80).collect();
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
        let args = if self.scene.still() {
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
            args
        } else {
            render_args(
                app,
                &picture,
                &self.work,
                0,
                &self.scene,
                self.encoder,
                &looped,
            )?
        };
        self.ffmpeg(app, None, &args, 60.0)?;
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
