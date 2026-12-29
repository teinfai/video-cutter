use crate::check::{self, Pick};
use crate::codex;
use crate::picture::{blocking, parse, ready, usable};
use crate::process::Event;
use crate::{lock, new_id, private_dir, strings, App, Failure, Reply, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

pub fn find_ai(name: &str) -> Option<PathBuf> {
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

pub fn ai_command(tool: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(tool);
    cmd.env("PATH", ai_path(tool)).args(args);
    cmd
}

fn codex_home() -> PathBuf {
    std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".codex")))
        .unwrap_or_default()
}

fn cached_models() -> Vec<Value> {
    fs::read(codex_home().join("models_cache.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|cache| cache["models"].as_array().cloned())
        .unwrap_or_default()
}

fn takes(model: &Value, input: &str) -> bool {
    model["input_modalities"]
        .as_array()
        .is_some_and(|a| a.iter().any(|x| x == input))
}

pub fn hears(model: &str) -> bool {
    cached_models()
        .iter()
        .any(|m| m["visibility"] == "list" && m["slug"] == model && takes(m, "audio"))
}

pub fn listener() -> Option<String> {
    cached_models()
        .iter()
        .filter(|m| m["visibility"] == "list" && takes(m, "audio"))
        .find_map(|m| m["slug"].as_str().map(str::to_owned))
}

fn codex_models() -> Value {
    let home = codex_home();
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
    let list: Vec<Value> = cached_models()
        .iter()
        .filter(|m| m["visibility"] == "list" && takes(m, "image"))
        .filter_map(|m| {
            let efforts: Vec<&str> = m["supported_reasoning_levels"]
                .as_array()?
                .iter()
                .filter_map(|l| l["effort"].as_str())
                .filter(|e| EFFORTS.contains(e))
                .collect();
            let id = m["slug"].as_str()?;
            let speeds: Vec<Value> = m["service_tiers"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|tier| {
                    let id = tier["id"].as_str()?;
                    let name = tier["name"].as_str()?;
                    Some(json!({"id": id, "name": name, "about": tier["description"].as_str().unwrap_or("")}))
                })
                .collect();
            Some(json!({
                "id": id, "name": m["display_name"].as_str().unwrap_or(id),
                "efforts": efforts, "effort": m["default_reasoning_level"],
                "audio": takes(m, "audio"), "speeds": speeds
            }))
        })
        .collect();
    json!({"model": setting("model"), "effort": setting("model_reasoning_effort"), "speed": setting("service_tier"), "list": list})
}

fn limited(seconds: u64) -> impl FnMut(Event) -> Result<()> {
    let started = Instant::now();
    move |event| match event {
        Event::Tick if started.elapsed() > Duration::from_secs(seconds) => Err("too long".into()),
        _ => Ok(()),
    }
}

fn state(app: &App) -> Value {
    let codex = match find_ai("codex") {
        Some(tool) => {
            let signed_in = app
                .run_with(
                    &app.background,
                    None,
                    ai_command(&tool, &["login", "status"]),
                    "codex",
                    None,
                    None,
                    limited(15),
                )
                .is_ok();
            json!({"installed": true, "signedIn": signed_in})
        }
        None => json!({"installed": false, "signedIn": false}),
    };
    json!({"codex": codex, "models": {"codex": codex_models()}})
}

#[tauri::command]
pub async fn ai_state(app: AppHandle) -> Reply<Value> {
    blocking(move || Ok(state(&app.state::<App>()))).await
}

#[tauri::command]
pub async fn ai_usage(app: AppHandle) -> Value {
    blocking(move || {
        let codex = codex::codex(&app)?;
        let account = codex.call("account/read", json!({})).unwrap_or_default();
        let account = &account["account"];
        let answer = codex
            .call("account/rateLimits/read", json!({}))
            .unwrap_or_default();
        let limits: Vec<_> = ["primary", "secondary"]
            .iter()
            .filter_map(|key| {
                let limit = &answer["rateLimits"][*key];
                let left = 100u64.saturating_sub(limit["usedPercent"].as_u64()?);
                Some(json!({
                    "left": left, "minutes": limit["windowDurationMins"].as_u64(),
                    "resetsAt": limit["resetsAt"].as_i64()
                }))
            })
            .collect();
        Ok(json!({
            "email": account["email"].as_str(), "workspaceName": account["workspaceName"].as_str(),
            "limits": limits
        }))
    })
    .await
    .unwrap_or_default()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NameBody {
    name: String,
}

fn codex_only(body: Value) -> Reply<()> {
    let NameBody { name } = parse(body)?;
    if name == "codex" {
        Ok(())
    } else {
        Err(Failure::failed())
    }
}

#[tauri::command]
pub async fn ai_sign_in(app: AppHandle, body: Value) -> Reply<Value> {
    codex_only(body)?;
    let control = app.state::<App>().new_sign_in();
    blocking(move || {
        let backend = app.state::<App>();
        let tool = find_ai("codex").ok_or_else(Failure::failed)?;
        if let Err(e) = backend.run_with(
            &control,
            None,
            ai_command(&tool, &["login"]),
            "codex",
            None,
            None,
            limited(300),
        ) {
            backend.log(e);
        }
        let state = state(&backend);
        if state["codex"]["signedIn"] == true {
            codex::close(&backend);
            Ok(state)
        } else {
            Err(Failure::new("sign_in", "Sign-in didn't finish."))
        }
    })
    .await
}

#[tauri::command]
pub fn cancel_sign_in(app: AppHandle) {
    let backend = app.state::<App>();
    let control = lock(&backend.signing).clone();
    control.stop(&backend);
}

#[tauri::command]
pub fn get_ai(app: AppHandle, body: Value) -> Reply<()> {
    codex_only(body)?;
    app.opener()
        .open_url("https://learn.chatgpt.com/docs/codex/cli", None::<&str>)
        .map_err(|e| app.state::<App>().fail(e))
}

pub fn valid_pick(model: &str, effort: &str, speed: &str) -> bool {
    (model.is_empty()
        || (model.len() <= 64
            && !model.starts_with('-')
            && model
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c))))
        && (effort.is_empty() || EFFORTS.contains(&effort))
        && speed.len() <= 32
        && speed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
}

pub fn over_limit(text: &str) -> bool {
    let text = text.to_lowercase();
    [
        "usage limit",
        "out of extra usage",
        "out of usage",
        "out of credits",
    ]
    .iter()
    .any(|s| text.contains(s))
        || (text.contains("hit your") && text.contains("limit"))
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Song {
    pub path: String,
    pub name: String,
    pub seconds: f64,
    #[serde(default)]
    pub tags: String,
}

pub fn fill(template: &str, song: &Song) -> String {
    let total = song.seconds.max(0.0).round() as u64;
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    let length = if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    };
    let name = Path::new(&song.name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tags = if song.tags.is_empty() {
        "none"
    } else {
        &song.tags
    };
    template
        .replace("<LENGTH>", &length)
        .replace("<TAGS>", &tags.chars().take(300).collect::<String>())
        .replace("<SONG>", &name.chars().take(120).collect::<String>())
}

pub fn check_song(song: &Song) -> Reply<()> {
    if usable(Path::new(&song.path), &crate::picture::SOUND) && song.seconds.is_finite() {
        Ok(())
    } else {
        Err(Failure::failed())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DrawBody {
    pick: Pick,
    song: Song,
    #[serde(default)]
    reference: String,
    #[serde(default)]
    avoid: Vec<String>,
}

fn draw_request(app: &App, body: Value) -> Reply<DrawBody> {
    ready(app)?;
    let mut request: DrawBody = parse(body)?;
    check_song(&request.song)?;
    request.pick = request.pick.checked()?;
    Ok(request)
}

fn draw_dir(app: &App) -> Reply<PathBuf> {
    let dir = app.cache.join("thumbs").join(format!("draw-{}", new_id()));
    private_dir(&dir).map_err(|e| app.fail(e))?;
    Ok(dir)
}

#[tauri::command]
pub async fn listen(app: AppHandle, body: Value) -> Reply<()> {
    blocking(move || {
        let backend = app.state::<App>();
        let DrawBody { mut pick, song, .. } = draw_request(&backend, body)?;
        if hears(&pick.model) || check::known(&song).is_some() && listener().is_some() {
            return Ok(());
        }
        let dir = draw_dir(&backend)?;
        if pick.model.is_empty() {
            pick.model = codex::thread(&app, &dir, "")
                .map_err(check::listen_error)?
                .model;
            if hears(&pick.model) {
                return Ok(());
            }
        }
        check::sound(&app, &backend.background, &dir, &song, &pick.model, &pick)?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn draw(app: AppHandle, body: Value) -> Reply<Value> {
    blocking(move || {
        let backend = app.state::<App>();
        let request = draw_request(&backend, body)?;
        let pick = request.pick;
        let dir = draw_dir(&backend)?;
        let mut images = Vec::new();
        let look = if !request.reference.is_empty() {
            let source = Path::new(&request.reference);
            if !usable(source, &[&crate::picture::IMAGES]) {
                return Err(Failure::failed());
            }
            let small = dir.join("reference.png");
            let args = strings(&[
                "-hide_banner",
                "-nostdin",
                "-y",
                "-i",
                &request.reference,
                "-vf",
                "scale=1280:-2",
                "-frames:v",
                "1",
                "-update",
                "1",
                &small.to_string_lossy(),
            ]);
            if let Err(e) = backend.run(&backend.background, None, "ffmpeg", &args, |_| Ok(())) {
                backend.log(e);
                return Err(Failure::new("bad_picture", "This picture can't be opened."));
            }
            images.push(json!({"type": "localImage", "path": small}));
            check::prompt("REFERENCE").to_owned()
        } else {
            let mut look = check::prompt("FREE").to_owned();
            if !request.avoid.is_empty() {
                let shown: Vec<String> = request
                    .avoid
                    .iter()
                    .rev()
                    .take(20)
                    .map(|s| s.chars().take(200).collect())
                    .collect();
                look.push('\n');
                look.push_str(&check::prompt("SHOWN").replace("<WHYS>", &shown.join(" | ")));
            }
            look
        };
        let thread = codex::thread(&app, &dir, &pick.model)?;
        let song = check::sound(
            &app,
            &backend.background,
            &dir,
            &request.song,
            &thread.model,
            &pick,
        )?;
        let text = fill(check::prompt("DRAW"), &request.song)
            .replace("<LANGUAGE>", backend.language().name())
            .replace("<SOUND>", &song.said)
            .replace("<LOOK>", &look);
        let mut input = vec![check::text(&text)];
        input.append(&mut images);
        input.extend(song.attachment);
        let said = codex::turn(
            &backend,
            &backend.background,
            &thread,
            input,
            &pick,
            Some(Duration::from_secs(300)),
            |_| {},
        )?;
        let path = dir.join("drawn.png");
        if !path.is_file() {
            return Err(Failure::new(
                "ai_failed",
                "Codex didn't make a picture. Try again.",
            ));
        }
        let why = said
            .last()
            .map(|s| {
                s.trim()
                    .replace(&format!("[drawn.png]({})", path.display()), "the picture")
                    .replace("`drawn.png`", "the picture")
                    .replace("drawn.png", "the picture")
            })
            .unwrap_or_default();
        Ok(json!({"why": why, "path": path}))
    })
    .await
}
