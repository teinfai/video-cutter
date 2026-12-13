use crate::process::{Control, Event};
use crate::{
    lock, new_id, private_dir, remove_dir, remove_file, strings, App, Failure, Reply, Result,
    TempFile,
};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{json, Value};
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

const IMAGES: [&str; 7] = ["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff"];
const VIDEOS: [&str; 6] = ["mp4", "mov", "m4v", "mkv", "webm", "avi"];
const SONGS: [&str; 13] = [
    "mp3", "m4a", "m4b", "aac", "wav", "aif", "aiff", "flac", "opus", "ogg", "oga", "wma", "caf",
];
const MOVES: [&str; 7] = [
    "spin", "glow", "flicker", "steam", "breathe", "sway", "ripple",
];
const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

const TEXTURES: [(&str, &[u8]); 7] = [
    ("motes_far", include_bytes!("../textures/motes_far.png")),
    ("motes_near", include_bytes!("../textures/motes_near.png")),
    ("rain_far", include_bytes!("../textures/rain_far.png")),
    ("rain_near", include_bytes!("../textures/rain_near.png")),
    ("steam_mask", include_bytes!("../textures/steam_mask.png")),
    ("steam_tex", include_bytes!("../textures/steam_tex.png")),
    ("water_raw", include_bytes!("../textures/water_raw.png")),
];

const SCHEMA: &str = r#"{"type":"object","additionalProperties":false,"required":["reply","spots","dust","zoom","rain"],"properties":{"reply":{"type":"string"},"spots":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["name","move","box"],"properties":{"name":{"type":"string"},"move":{"type":"string","enum":["spin","glow","flicker","steam","breathe","sway","ripple"]},"box":{"type":"array","items":{"type":"integer"}}}}},"dust":{"type":"boolean"},"zoom":{"type":"boolean"},"rain":{"type":"boolean"}}}"#;

const PROMPT: &str = r#"You help turn one still picture into a calm looping video. The picture is <WHERE>. It is 1920x1080 pixels.

Mark the few parts that would gently move in real life. Use only these moves:
- spin: a round thing that turns, like a record label. Box only the turning part, tightly.
- glow: a lamp or light that gets softly brighter and dimmer.
- flicker: a candle, fire, neon sign or screen that blinks softly.
- steam: steam or smoke rising from a cup, pot or chimney. The box is the air above it; steam starts at the box's bottom edge.
- breathe: a sleeping person or animal whose body rises and falls.
- sway: leaves, plants, curtains, hair or flags moving in a breeze.
- ripple: water or a wet floor with small rings.
Whole-picture moves: dust (floating specks, good for most indoor pictures), zoom (a very slow zoom, good for most pictures), rain (only when it is raining in the picture).

Rules:
- A box is [width, height, x, y] in pixels of the 1920x1080 picture; x and y are its top-left corner. The box must be inside the picture.
- Keep each box tight around its part. At most 12 spots.
- Only mark things that are really in the picture. Things that stay still in real life (a tonearm while a record plays, furniture, walls) stay still.
- "reply" is one or two short, simple sentences for the user that say what you marked.

Answer only with JSON in this shape:
{"reply": "...", "spots": [{"name": "...", "move": "...", "box": [w, h, x, y]}], "dust": true, "zoom": true, "rain": false}
"#;

static PREVIEWS: AtomicUsize = AtomicUsize::new(0);

fn whole<S: Serializer>(area: &[f64; 4], s: S) -> std::result::Result<S::Ok, S::Error> {
    area.map(|v| v.round() as i64).serialize(s)
}

fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Spot {
    name: String,
    #[serde(rename = "move")]
    kind: String,
    #[serde(rename = "box", serialize_with = "whole")]
    area: [f64; 4],
    #[serde(default, skip_serializing_if = "is_false")]
    off: bool,
}

#[derive(Clone, Deserialize, Serialize)]
struct Scene {
    #[serde(default)]
    spots: Vec<Spot>,
    #[serde(default)]
    dust: bool,
    #[serde(default)]
    zoom: bool,
    #[serde(default)]
    rain: bool,
}

#[derive(Serialize)]
pub struct Answer {
    reply: String,
    spots: Vec<Spot>,
    dust: bool,
    zoom: bool,
    rain: bool,
}

fn valid_spot(spot: &Spot) -> bool {
    let [w, h, x, y] = spot.area.map(f64::round);
    !spot.name.is_empty()
        && MOVES.contains(&spot.kind.as_str())
        && w >= 8.0
        && h >= 8.0
        && x >= 0.0
        && y >= 0.0
        && x + w <= 1920.0
        && y + h <= 1080.0
}

fn valid_scene(scene: &Scene) -> Reply<()> {
    if scene.spots.len() <= 12 && scene.spots.iter().all(valid_spot) {
        Ok(())
    } else {
        Err(Failure::failed())
    }
}

fn check(raw: &Value) -> Option<Answer> {
    let list = raw.get("spots")?.as_array()?;
    if list.len() > 12 {
        return None;
    }
    let mut spots = Vec::new();
    for item in list {
        let name: String = item
            .get("name")?
            .as_str()?
            .trim()
            .chars()
            .take(40)
            .collect();
        let kind = item.get("move")?.as_str()?.to_owned();
        let numbers = item.get("box")?.as_array()?;
        if numbers.len() != 4 {
            return None;
        }
        let mut area = [0.0; 4];
        for (slot, n) in area.iter_mut().zip(numbers) {
            *slot = n.as_f64()?.round();
        }
        let spot = Spot {
            name: name.trim().to_owned(),
            kind,
            area,
            off: false,
        };
        if !valid_spot(&spot) {
            return None;
        }
        spots.push(spot);
    }
    let flag = |key: &str, default: bool| raw.get(key).and_then(Value::as_bool).unwrap_or(default);
    Some(Answer {
        reply: raw
            .get("reply")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .chars()
            .take(600)
            .collect(),
        spots,
        dust: flag("dust", true),
        zoom: flag("zoom", true),
        rain: flag("rain", false),
    })
}

fn braces(text: &str) -> Option<&str> {
    let (a, b) = (text.find('{')?, text.rfind('}')?);
    (a < b).then(|| &text[a..=b])
}

fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn usable(path: &Path, lists: &[&[&str]]) -> bool {
    let ext = extension(path);
    path.is_absolute() && path.is_file() && lists.iter().any(|l| l.contains(&ext.as_str()))
}

fn user(app: &App, e: Box<dyn std::error::Error + Send + Sync>) -> Failure {
    match e.downcast_ref::<Failure>() {
        Some(failure) => failure.clone(),
        None => app.fail(e),
    }
}

fn parse<T: serde::de::DeserializeOwned>(body: Value) -> Reply<T> {
    serde_json::from_value(body).map_err(|_| Failure::failed())
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Reply<T> + Send + 'static) -> Reply<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|_| Failure::failed())?
}

fn ready(app: &App) -> Reply<&'static str> {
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

fn session_dir(app: &App, session: &str) -> Reply<PathBuf> {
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
        "media" => ("Pictures, videos and music", vec![&IMAGES, &VIDEOS, &SONGS]),
        "music" => ("Music and videos", vec![&SONGS, &VIDEOS]),
        "shots" => ("Pictures", vec![&IMAGES]),
        _ => return Err(Failure::failed()),
    };
    let extensions: Vec<&str> = lists.concat();
    let handle = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        handle
            .dialog()
            .file()
            .add_filter(title, &extensions)
            .blocking_pick_files()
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
                let probe = strings(&[
                    "-v",
                    "error",
                    "-show_entries",
                    "format=duration",
                    "-of",
                    "json",
                    &request.path,
                ]);
                let info: Value =
                    serde_json::from_str(&backend.output(&backend.background, "ffprobe", &probe)?)?;
                let duration = info["format"]["duration"]
                    .as_str()
                    .and_then(|s| s.parse::<f64>().ok())
                    .filter(|n| n.is_finite() && *n > 0.0)
                    .ok_or("missing video duration")?;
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
        fs::write(dir.join("name.txt"), &name).map_err(|e| backend.fail(e))?;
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
            if !usable(&path, &[&SONGS, &VIDEOS]) {
                continue;
            }
            let args = strings(&[
                "-v",
                "error",
                "-show_entries",
                "format=duration:stream=codec_type",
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
            list.push(json!({
                "path": raw,
                "name": path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                "seconds": seconds, "sound": sound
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

#[tauri::command]
pub fn paste_shot(app: AppHandle, request: tauri::ipc::Request<'_>) -> Reply<Value> {
    let backend = app.state::<App>();
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(Failure::failed());
    };
    let session = request
        .headers()
        .get("session")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let dir = session_dir(&backend, session)?;
    let ext = if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        "png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "jpg"
    } else {
        return Err(Failure::failed());
    };
    if bytes.len() > 20_000_000 {
        return Err(Failure::failed());
    }
    let name = format!("shot-{}.{ext}", next_shot(&dir)?);
    fs::write(dir.join(&name), bytes).map_err(|e| backend.fail(e))?;
    Ok(json!({"name": name, "path": dir.join(&name)}))
}

fn find_ai(name: &str) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if let Some(home) = dirs::home_dir() {
        for sub in [".local/bin", ".npm-global/bin", ".bun/bin", ".volta/bin"] {
            dirs.push(home.join(sub));
        }
        if let Ok(versions) = fs::read_dir(home.join(".nvm/versions/node")) {
            dirs.extend(
                versions
                    .filter_map(|v| v.ok())
                    .map(|v| v.path().join("bin")),
            );
        }
    }
    dirs.splice(
        0..0,
        ["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from),
    );
    if cfg!(windows) {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            dirs.push(PathBuf::from(appdata).join("npm"));
        }
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            dirs.push(PathBuf::from(profile).join(".local").join("bin"));
        }
    }
    let names = if cfg!(windows) {
        vec![format!("{name}.exe"), format!("{name}.cmd")]
    } else {
        vec![name.to_owned()]
    };
    dirs.iter()
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
}

fn codex_models() -> Value {
    let home = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".codex")))
        .unwrap_or_default();
    let config = fs::read_to_string(home.join("config.toml")).unwrap_or_default();
    let setting = |key: &str| {
        config
            .lines()
            .take_while(|l| !l.trim_start().starts_with('['))
            .find_map(|l| {
                let (k, v) = l.split_once('=')?;
                let v = v.trim().strip_prefix('"')?;
                (k.trim() == key).then(|| v.split('"').next().unwrap_or("").to_owned())
            })
            .unwrap_or_default()
    };
    let cache: Value = fs::read(home.join("models_cache.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let list: Vec<Value> = cache["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| {
            m["visibility"] == "list"
                && m["input_modalities"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|x| x == "image"))
        })
        .filter_map(|m| {
            let efforts: Vec<&str> = m["supported_reasoning_levels"]
                .as_array()?
                .iter()
                .filter_map(|l| l["effort"].as_str())
                .filter(|e| EFFORTS.contains(e))
                .collect();
            let id = m["slug"].as_str()?;
            Some(json!({
                "id": id, "name": m["display_name"].as_str().unwrap_or(id),
                "efforts": efforts, "effort": m["default_reasoning_level"]
            }))
        })
        .collect();
    json!({"model": setting("model"), "effort": setting("model_reasoning_effort"), "list": list})
}

fn claude_models() -> Value {
    let list: Vec<Value> = [
        ("fable", "Fable"),
        ("opus", "Opus"),
        ("sonnet", "Sonnet"),
        ("haiku", "Haiku"),
    ]
    .iter()
    .map(|(id, name)| json!({"id": id, "name": name, "efforts": EFFORTS, "effort": ""}))
    .collect();
    json!({"model": "", "effort": "", "list": list})
}

#[tauri::command]
pub async fn ai_tools() -> Value {
    json!({
        "codex": find_ai("codex").is_some(), "claude": find_ai("claude").is_some(),
        "models": {"codex": codex_models(), "claude": claude_models()}
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Turn {
    role: String,
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AskBody {
    session: String,
    #[serde(default)]
    ai: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    history: Vec<Turn>,
    #[serde(default)]
    current: Option<Scene>,
    #[serde(default)]
    pins: Vec<[f64; 2]>,
    #[serde(default)]
    shots: Vec<String>,
    #[serde(default)]
    model: String,
    #[serde(default)]
    effort: String,
}

fn prompt(request: &AskBody, attached: bool) -> String {
    let place = if attached {
        "attached"
    } else {
        "the file picture.png in the current folder"
    };
    let mut text = PROMPT.replace("<WHERE>", place);
    if request.message.is_empty() && request.current.is_none() {
        return text;
    }
    text.push_str("\nThe current answer is:\n");
    text.push_str(
        &request
            .current
            .as_ref()
            .and_then(|c| serde_json::to_string(c).ok())
            .unwrap_or_else(|| "none".into()),
    );
    text.push('\n');
    if !request.history.is_empty() {
        text.push_str("\nThe chat so far:\n");
        let skip = request.history.len().saturating_sub(10);
        for turn in &request.history[skip..] {
            let who = if turn.role == "user" { "User" } else { "AI" };
            text.push_str(&format!("{who}: {}\n", turn.text));
        }
    }
    text.push_str(&format!("\nThe user now says: {}\n", request.message));
    if !request.pins.is_empty() {
        let pins: Vec<String> = request
            .pins
            .iter()
            .take(3)
            .enumerate()
            .map(|(i, p)| format!("Spot {} at ({}, {})", i + 1, p[0].round(), p[1].round()))
            .collect();
        text.push_str(&format!(
            "The user pointed at these places on the picture: {}.\n",
            pins.join(", ")
        ));
    }
    if !request.shots.is_empty() {
        text.push_str(&format!(
            "The user added these screenshots: {}. Look at them; they show the part they mean or an example.\n",
            request.shots.join(", ")
        ));
    }
    text.push_str("\nChange the current answer to do what the user asks and return the whole new answer. Keep everything the user did not ask to change, including parts that are switched off. If they ask for a move that is not in the list, say so in \"reply\" and use the closest move. Pointed places are pixel positions on the 1920x1080 picture; box the real part around each point.\n");
    text
}

fn checked_request(backend: &App, body: Value) -> Reply<(AskBody, PathBuf)> {
    let request: AskBody = parse(body)?;
    let dir = session_dir(backend, &request.session)?;
    if request.shots.len() > 4
        || request.pins.len() > 3
        || request
            .current
            .as_ref()
            .is_some_and(|c| valid_scene(c).is_err())
        || !request.shots.iter().all(|s| {
            s.starts_with("shot-")
                && Path::new(s).file_name().is_some_and(|n| n == s.as_str())
                && dir.join(s).is_file()
        })
        || !(request.model.is_empty()
            || (request.model.len() <= 64
                && !request.model.starts_with('-')
                && request
                    .model
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c))))
        || !(request.effort.is_empty() || EFFORTS.contains(&request.effort.as_str()))
    {
        return Err(Failure::failed());
    }
    Ok((request, dir))
}

fn ai_path(tool: &Path) -> OsString {
    let mut dirs: Vec<PathBuf> = tool.parent().map(|p| p.to_path_buf()).into_iter().collect();
    if cfg!(unix) {
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    }
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

fn tool_error(errors: &[String], out: &str) -> Option<String> {
    let text = match errors.first() {
        Some(first) => match serde_json::from_str::<Value>(first) {
            Ok(v) => v["error"]["message"]
                .as_str()
                .or(v["message"].as_str())?
                .to_owned(),
            Err(_) => first.clone(),
        },
        None => {
            let v: Value = serde_json::from_str(out.trim()).ok()?;
            if v["is_error"] != true {
                return None;
            }
            v["result"].as_str()?.to_owned()
        }
    };
    let text = text.trim();
    (!text.is_empty()).then(|| text.chars().take(300).collect())
}

fn run_ai(backend: &App, dir: &Path, request: &AskBody) -> Reply<Value> {
    let (label, name) = match request.ai.as_str() {
        "codex" => ("Codex", "codex"),
        "claude" => ("Claude Code", "claude"),
        _ => return Err(Failure::failed()),
    };
    let tool = find_ai(name).ok_or_else(|| {
        Failure::new(
            "no_ai",
            format!("{label} isn't installed. Choose Other AI."),
        )
    })?;
    let ai_failed = || {
        Failure::new(
            "ai_failed",
            "The AI didn't answer. Check that it is signed in, then press Ask Again.",
        )
    };
    let text = prompt(request, false);
    let mut cmd = Command::new(&tool);
    cmd.env("PATH", ai_path(&tool));
    if name == "codex" {
        fs::write(dir.join("schema.json"), SCHEMA).map_err(|e| backend.fail(e))?;
        remove_file(&dir.join("answer.json")).map_err(|e| backend.fail(e))?;
        cmd.args([
            "exec",
            "--skip-git-repo-check",
            "--ephemeral",
            "--color",
            "never",
            "-s",
            "read-only",
            "--output-schema",
            "schema.json",
            "-o",
            "answer.json",
            "-i",
            "picture.png",
        ]);
        for shot in &request.shots {
            cmd.args(["-i", shot]);
        }
        if !request.model.is_empty() {
            cmd.args(["-m", &request.model]);
        }
        if !request.effort.is_empty() {
            cmd.arg("-c")
                .arg(format!("model_reasoning_effort=\"{}\"", request.effort));
        }
    } else {
        cmd.args([
            "-p",
            "--output-format",
            "json",
            "--no-session-persistence",
            "--allowedTools",
            "Read",
            "--json-schema",
            SCHEMA,
        ]);
        if !request.model.is_empty() {
            cmd.args(["--model", &request.model]);
        }
        if !request.effort.is_empty() {
            cmd.args(["--effort", &request.effort]);
        }
    }
    let mut out = String::new();
    let mut errors: Vec<String> = Vec::new();
    let mut open = false;
    let mut timed_out = false;
    let started = Instant::now();
    let result = backend.run_with(
        &backend.background,
        Some(dir),
        cmd,
        name,
        Some(text.as_bytes()),
        |event| match event {
            Event::Line { text, stderr, .. } => {
                if !stderr {
                    out.push_str(text);
                }
                if let Some(rest) = text
                    .strip_prefix("ERROR:")
                    .or_else(|| text.strip_prefix("error:"))
                {
                    let rest = rest.trim();
                    open = rest.starts_with('{') && serde_json::from_str::<Value>(rest).is_err();
                    errors.push(rest.to_owned());
                } else if open {
                    if let Some(last) = errors.last_mut() {
                        last.push('\n');
                        last.push_str(text);
                        open = serde_json::from_str::<Value>(last).is_err();
                    }
                }
                Ok(())
            }
            Event::Tick if started.elapsed() > Duration::from_secs(180) => {
                timed_out = true;
                Err("the AI took too long".into())
            }
            _ => Ok(()),
        },
    );
    let said = || match tool_error(&errors, &out) {
        Some(text) => Failure::new("ai_failed", format!("{label}: {text}")),
        None => ai_failed(),
    };
    if let Err(e) = result {
        backend.log(&e);
        return Err(if timed_out {
            Failure::new(
                "ai_failed",
                format!("{label} took more than 3 minutes, so it was stopped. Press Ask Again."),
            )
        } else {
            said()
        });
    }
    let raw: Value = if name == "codex" {
        fs::read(dir.join("answer.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
    } else {
        serde_json::from_str::<Value>(out.trim())
            .ok()
            .filter(|v| v["is_error"].as_bool() != Some(true))
            .and_then(|v| {
                if v["structured_output"].is_object() {
                    Some(v["structured_output"].clone())
                } else {
                    serde_json::from_str(braces(v["result"].as_str()?)?).ok()
                }
            })
    }
    .ok_or_else(said)?;
    Ok(raw)
}

#[tauri::command]
pub async fn ask(app: AppHandle, body: Value) -> Reply<Answer> {
    blocking(move || {
        let backend = app.state::<App>();
        let (request, dir) = checked_request(&backend, body)?;
        let raw = run_ai(&backend, &dir, &request)?;
        check(&raw).ok_or_else(|| {
            Failure::new(
                "bad_answer",
                "The AI's answer didn't make sense. Ask again.",
            )
        })
    })
    .await
}

#[tauri::command]
pub fn question(app: AppHandle, body: Value) -> Reply<String> {
    let backend = app.state::<App>();
    let (request, _) = checked_request(&backend, body)?;
    Ok(prompt(&request, true))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TextBody {
    text: String,
}

#[tauri::command]
pub fn check_answer(body: Value) -> Reply<Answer> {
    let request: TextBody = parse(body)?;
    braces(&request.text)
        .and_then(|t| serde_json::from_str::<Value>(t).ok())
        .and_then(|v| check(&v))
        .ok_or_else(|| {
            Failure::new(
                "bad_answer",
                "This doesn't look like the AI's answer. Copy all of it and try again.",
            )
        })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SessionBody {
    session: String,
}

#[tauri::command]
pub fn reveal_picture(app: AppHandle, body: Value) -> Reply<()> {
    let request: SessionBody = parse(body)?;
    let backend = app.state::<App>();
    let dir = session_dir(&backend, &request.session)?;
    app.opener()
        .reveal_item_in_dir(dir.join("picture.png"))
        .map_err(|e| backend.fail(e))
}

fn edge(p: u32) -> String {
    format!("a='255*min(1,min(min(X,W-X),min(Y,H-Y))/{p})'")
}

fn graph(scene: &Scene, preview: bool) -> (String, Vec<&'static str>) {
    let spots: Vec<&Spot> = scene.spots.iter().filter(|s| !s.off).collect();
    let mut names: Vec<&'static str> = Vec::new();
    let mut add = |name: &'static str| -> usize {
        names.push(name);
        names.len()
    };
    let mut lines: Vec<String> = Vec::new();
    let copies = spots
        .iter()
        .filter(|s| matches!(s.kind.as_str(), "spin" | "breathe" | "sway" | "ripple"))
        .count();
    lines.push(format!(
        "[0]format=rgba,split={}[b0]{};",
        copies + 1,
        (0..copies).map(|k| format!("[s{k}]")).collect::<String>()
    ));
    let mut k = 0;
    for (i, spot) in spots.iter().enumerate() {
        let [w, h, x, y] = spot.area.map(|v| v.round() as i64);
        let (mut ox, mut oy) = (x, y);
        let source = format!("[s{k}]crop={w}:{h}:{x}:{y}");
        match spot.kind.as_str() {
            "spin" => {
                let r = "hypot((X-W/2)/(W/2),(Y-H/2)/(H/2))";
                lines.push(format!(
                    "{source},scale={w}:{w},rotate=a='2*PI*33*t/60':c=none,scale={w}:{h},geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':a='255*clip((1-{r})/0.04,0,1)*clip(({r}-0.1)/0.03,0,1)'[l{i}];"
                ));
                k += 1;
            }
            "breathe" => {
                let b = "(1+0.022*(0.5+0.5*sin(2*PI*T/4)))";
                lines.push(format!(
                    "{source},geq=r='r(X,H-(H-Y)/{b})':g='g(X,H-(H-Y)/{b})':b='b(X,H-(H-Y)/{b})':a='255*min(1,min(X,W-X)/25)*min(1,min(Y,H-Y)/18)'[l{i}];"
                ));
                k += 1;
            }
            "sway" => {
                let s = "clip(X+6*sin(2*PI*T/3+Y/30),0,W-1)";
                lines.push(format!(
                    "{source},geq=r='r({s},Y)':g='g({s},Y)':b='b({s},Y)':{}[l{i}];",
                    edge(30)
                ));
                k += 1;
            }
            "ripple" => {
                let n = add("water_raw");
                lines.push(format!(
                    "{source},format=gbrp[wb{i}];[{n}]format=gray,scale={w}:{h},split=2[wx{i}][wy{i}];[wx{i}]scroll=horizontal=0.002083333,lut=c0='clip(128+(val-125)*0.06,0,255)',format=gbrp[xm{i}];[wy{i}]scroll=vertical=0.001388889,lut=c0='clip(128+(val-125)*0.03,0,255)',format=gbrp[ym{i}];[wb{i}][xm{i}][ym{i}]displace=edge=smear,format=rgba,geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':{}[l{i}];",
                    edge(40)
                ));
                k += 1;
            }
            "glow" | "flicker" => {
                let big = w.max(h);
                let (r, a, m) = if spot.kind == "glow" {
                    (
                        big,
                        110,
                        format!("(0.75+0.25*sin(2*PI*T/2.5+{:.1}))", 2.1 * i as f64),
                    )
                } else {
                    (
                        (0.75 * big as f64).round() as i64,
                        130,
                        "(0.6+0.25*sin(2*PI*T*3)+0.15*sin(2*PI*T*7+1))".to_owned(),
                    )
                };
                ox = (x as f64 + w as f64 / 2.0 - r as f64).round() as i64;
                oy = (y as f64 + h as f64 / 2.0 - r as f64).round() as i64;
                let d = 2 * r;
                lines.push(format!(
                    "color=black:s={d}x{d}:r=24,format=rgba,geq=r=255:g=212:b=145:a='{a}*pow(max(0,1-hypot(X-{r},Y-{r})/{r}),2)*{m}'[l{i}];"
                ));
            }
            _ => {
                let t = add("steam_tex");
                let m = add("steam_mask");
                lines.push(format!(
                    "[{t}]format=gray,scroll=vertical=0.0104166667,crop=120:150:0:0[st{i}];[{m}]format=gray[sm{i}];[st{i}][sm{i}]blend=all_mode=multiply,lut=c0='val*0.75'[sa{i}];color=white:s=120x150:r=24,format=rgba[sw{i}];[sw{i}][sa{i}]alphamerge,scale={w}:{h}[l{i}];"
                ));
            }
        }
        lines.push(format!(
            "[b{i}][l{i}]overlay=x={ox}:y={oy}:format=auto[b{}];",
            i + 1
        ));
    }
    let base = spots.len();
    lines.push(if scene.zoom {
        format!("[b{base}]format=yuv420p,scale=3840:2160:flags=lanczos,zoompan=z='1+0.03*(1-cos(2*PI*on/1440))/2':x='iw/2-(iw/zoom/2)':y='ih/2-(ih/zoom/2)':d=1:s=1920x1080:fps=24,format=gbrp[z0];")
    } else {
        format!("[b{base}]format=gbrp[z0];")
    });
    let mut layer = 0;
    let mut overlays: Vec<(&'static str, &'static str, &str, &str, &str, &str)> = Vec::new();
    if scene.dust {
        overlays.push((
            "motes_far",
            "motes_near",
            "scroll=horizontal=-0.000694444:vertical=-0.001388889,format=gbrp,colorchannelmixer=bb=0.75:gg=0.95",
            "scroll=horizontal=-0.001388889:vertical=-0.002777778,format=gbrp,colorchannelmixer=bb=0.7:gg=0.93",
            "0.35",
            "0.4",
        ));
    }
    if scene.rain {
        overlays.push((
            "rain_far",
            "rain_near",
            "scroll=vertical=-0.020833333,format=gbrp,colorchannelmixer=rr=0.85:gg=0.92",
            "scroll=vertical=-0.041666667,format=gbrp,colorchannelmixer=rr=0.85:gg=0.92",
            "0.28",
            "0.38",
        ));
    }
    for (far, near, far_filter, near_filter, far_opacity, near_opacity) in overlays {
        let (f, n) = (add(far), add(near));
        lines.push(format!(
            "[{f}]{far_filter}[f{layer}];[{n}]{near_filter}[n{layer}];[z{layer}][f{layer}]blend=all_mode=screen:all_opacity={far_opacity}[z{}];[z{}][n{layer}]blend=all_mode=screen:all_opacity={near_opacity}[z{}];",
            layer + 1,
            layer + 1,
            layer + 2
        ));
        layer += 2;
    }
    lines.push(format!(
        "[z{layer}]format=yuv420p{}[out]",
        if preview { ",scale=960:540" } else { "" }
    ));
    (lines.join("\n"), names)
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
    graph_file: &Path,
    scene: &Scene,
    preview: bool,
    encoder: &str,
    out: &Path,
) -> Result<Vec<String>> {
    let tex_dir = textures(app)?;
    let (text, names) = graph(scene, preview);
    fs::write(graph_file, text)?;
    let mut args = strings(&["-hide_banner", "-nostdin", "-y"]);
    if !preview {
        args.extend(strings(&["-progress", "pipe:1", "-nostats"]));
    }
    let inputs = std::iter::once(picture.to_path_buf())
        .chain(names.iter().map(|n| tex_dir.join(format!("{n}.png"))));
    for path in inputs {
        args.extend(strings(&[
            "-loop",
            "1",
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
        if preview { "48" } else { "1440" },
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
    scene: Scene,
}

#[tauri::command]
pub async fn preview(app: AppHandle, body: Value) -> Reply<String> {
    let request: PreviewBody = parse(body)?;
    blocking(move || {
        let backend = app.state::<App>();
        let encoder = ready(&backend)?;
        let dir = session_dir(&backend, &request.session)?;
        valid_scene(&request.scene)?;
        let n = PREVIEWS.fetch_add(1, Ordering::Relaxed) + 1;
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.filter_map(|e| e.ok()) {
                let name = entry.file_name().to_string_lossy().into_owned();
                let old = name
                    .strip_prefix("preview-")
                    .and_then(|s| s.strip_suffix(".mp4"))
                    .and_then(|s| s.parse::<usize>().ok());
                if old.is_some_and(|o| o < n) {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        let out = dir.join(format!("preview-{n}.mp4"));
        let graph_file = dir.join(format!("graph-{n}.txt"));
        let run = || -> Result<()> {
            let args = render_args(
                &backend,
                &dir.join("picture.png"),
                &graph_file,
                &request.scene,
                true,
                encoder,
                &out,
            )?;
            backend.run(&backend.background, None, "ffmpeg", &args, |_| Ok(()))
        };
        let result = run();
        let _ = fs::remove_file(&graph_file);
        result.map_err(|e| user(&backend, e))?;
        Ok(out.to_string_lossy().into_owned())
    })
    .await
}

#[derive(Clone, Serialize)]
struct Song {
    name: String,
    seconds: f64,
    bytes: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PictureJob {
    id: String,
    kind: String,
    name: String,
    picture: PathBuf,
    phase: &'static str,
    percent: u32,
    songs_total: usize,
    songs_done: usize,
    folder: PathBuf,
    files: Vec<Song>,
    error: Option<Failure>,
}

pub struct PictureTask {
    pub view: Mutex<PictureJob>,
    pub control: Control,
    work: PathBuf,
    session: PathBuf,
    scene: Scene,
    songs: Vec<PathBuf>,
    encoder: &'static str,
    output_dir: PathBuf,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StartBody {
    session: String,
    kind: String,
    #[serde(default)]
    scene: Option<Scene>,
    songs: Vec<String>,
}

#[tauri::command]
pub fn start_picture(app: AppHandle, body: Value) -> Reply<PictureJob> {
    let backend = app.state::<App>();
    let mut inner = lock(&backend.inner);
    if inner.closing || inner.confirming || !inner.tools.ready || crate::updating(&inner) {
        return Err(Failure::failed());
    }
    let request: StartBody = parse(body)?;
    let moving = match request.kind.as_str() {
        "moving" => true,
        "still" => false,
        _ => return Err(Failure::failed()),
    };
    let scene = match (moving, request.scene) {
        (true, Some(scene)) => {
            valid_scene(&scene)?;
            scene
        }
        (true, None) => return Err(Failure::failed()),
        (false, _) => Scene {
            spots: Vec::new(),
            dust: false,
            zoom: false,
            rain: false,
        },
    };
    let session = session_dir(&backend, &request.session)?;
    let songs: Vec<PathBuf> = request.songs.iter().map(PathBuf::from).collect();
    if songs.is_empty() || songs.len() > 200 || !songs.iter().all(|s| usable(s, &[&SONGS, &VIDEOS]))
    {
        return Err(Failure::failed());
    }
    let id = new_id();
    let task = Arc::new(PictureTask {
        work: backend.cache.join("work").join(&id),
        session: session.clone(),
        scene,
        encoder: inner.encoder,
        output_dir: inner.settings.output_dir.clone(),
        control: Control::default(),
        view: Mutex::new(PictureJob {
            id,
            kind: request.kind,
            name: fs::read_to_string(session.join("name.txt")).unwrap_or_default(),
            picture: session.join("picture.png"),
            phase: "loop",
            percent: 0,
            songs_total: songs.len(),
            songs_done: 0,
            folder: PathBuf::new(),
            files: Vec::new(),
            error: None,
        }),
        songs,
    });
    let initial = lock(&task.view).clone();
    let worker = task.clone();
    let handle = app.clone();
    inner.workers.retain(|w| !w.is_finished());
    inner
        .workers
        .push(std::thread::spawn(move || worker.execute(handle)));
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
        matches!(lock(&self.view).phase, "loop" | "join")
    }

    fn execute(&self, handle: AppHandle) {
        let app = handle.state::<App>();
        let mut result = self.process(&handle, &app);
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

    fn percent(&self, value: f64) {
        lock(&self.view).percent = (value * 100.0).clamp(0.0, 100.0) as u32;
    }

    fn probe_song(&self, app: &App, path: &Path) -> Result<(f64, String)> {
        let args = strings(&[
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=codec_name:format=duration",
            "-of",
            "json",
            &path.to_string_lossy(),
        ]);
        let info: Value = serde_json::from_str(&app.output(&self.control, "ffprobe", &args)?)?;
        let file = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let codec = info["streams"]
            .get(0)
            .and_then(|s| s["codec_name"].as_str())
            .ok_or_else(|| Failure::new("no_sound", format!("{file} has no sound.")))?;
        let seconds = info["format"]["duration"]
            .as_str()
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|n| n.is_finite() && *n > 0.0)
            .ok_or("missing song duration")?;
        Ok((seconds, codec.to_owned()))
    }

    fn process(&self, handle: &AppHandle, app: &App) -> Result<()> {
        let (kind, name) = {
            let job = lock(&self.view);
            (job.kind.clone(), job.name.clone())
        };
        let mut songs = Vec::new();
        for song in &self.songs {
            songs.push(self.probe_song(app, song)?);
        }
        private_dir(&self.work)?;
        fs::create_dir_all(&self.output_dir)?;
        let folder = crate::job::create_output(&self.output_dir, &name)?;
        handle
            .asset_protocol_scope()
            .allow_directory(&folder, false)?;
        lock(&self.view).folder = folder.clone();
        let looped = self.work.join("loop.mp4");
        let picture = self.session.join("picture.png");
        let args = if kind == "moving" {
            render_args(
                app,
                &picture,
                &self.work.join("graph.txt"),
                &self.scene,
                false,
                self.encoder,
                &looped,
            )?
        } else {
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
        };
        app.run(&self.control, None, "ffmpeg", &args, |event| {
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
                    self.percent(us / 60e6);
                }
            }
            Ok(())
        })?;
        let loop_bytes = fs::metadata(&looped)?.len();
        let per_second = loop_bytes as f64 / 60.0 + 24_000.0;
        let needed = (songs.iter().map(|(s, _)| s).sum::<f64>() * per_second).ceil() as u64;
        if fs4::available_space(&self.output_dir)? < needed {
            return Err(Failure::new(
                "no_space",
                format!(
                    "Not enough free space. These videos need about {:.1} GB.",
                    (needed as f64 / 1e8).ceil() / 10.0
                ),
            )
            .into());
        }
        {
            let mut job = lock(&self.view);
            job.phase = "join";
            job.percent = 0;
        }
        let total = songs.len() as f64;
        for (i, (path, (seconds, codec))) in self.songs.iter().zip(&songs).enumerate() {
            let stem = clean_name(
                &path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            );
            let mut target = format!("{stem}.mp4");
            let mut n = 2;
            while folder.join(&target).exists() {
                target = format!("{stem} ({n}).mp4");
                n += 1;
            }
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
                &path.to_string_lossy(),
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
            app.run(&self.control, Some(&folder), "ffmpeg", &args, |event| {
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
                        self.percent((i as f64 + (us / 1e6 / seconds).min(1.0)) / total);
                    }
                }
                Ok(())
            })?;
            fs::rename(folder.join(&staged), folder.join(&target))?;
            let bytes = fs::metadata(folder.join(&target))?.len();
            let mut job = lock(&self.view);
            job.files.push(Song {
                name: target,
                seconds: *seconds,
                bytes,
            });
            job.songs_done = job.files.len();
        }
        Ok(())
    }
}

fn find_picture(app: &AppHandle, id: &str) -> Reply<Arc<PictureTask>> {
    let backend = app.state::<App>();
    let found = lock(&backend.inner)
        .pictures
        .iter()
        .find(|p| lock(&p.view).id == id)
        .cloned();
    found.ok_or_else(Failure::failed)
}

#[tauri::command]
pub fn stop_picture(app: AppHandle, body: Value) -> Reply<()> {
    let request = crate::job_request(body)?;
    let task = find_picture(&app, &request.id)?;
    task.control.stop(&app.state::<App>());
    Ok(())
}

#[tauri::command]
pub fn open_picture(app: AppHandle, body: Value) -> Reply<()> {
    let request = crate::job_request(body)?;
    let backend = app.state::<App>();
    let task = find_picture(&app, &request.id)?;
    let folder = {
        let job = lock(&task.view);
        if job.folder.as_os_str().is_empty()
            || (!request.file.is_empty() && !job.files.iter().any(|f| f.name == request.file))
        {
            return Err(Failure::failed());
        }
        job.folder.clone()
    };
    if request.file.is_empty() {
        app.opener()
            .open_path(folder.to_string_lossy(), None::<&str>)
    } else {
        app.opener().reveal_item_in_dir(folder.join(request.file))
    }
    .map_err(|e| backend.fail(e))
}
