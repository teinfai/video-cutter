use crate::picture::{blocking, parse, raw_body, ready, session_dir, usable};
use crate::process::Event;
use crate::{lock, new_id, private_dir, remove_file, strings, App, Failure, Reply, Result};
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

const SCHEMA: &str = r#"{"type":"object","additionalProperties":false,"required":["reply","ideas","parts","camera","words","title","description","tags","side"],"properties":{"reply":{"type":"string"},"ideas":{"type":"array","items":{"type":"string"}},"parts":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["name","zh","move","box","shape","on","amount","speed"],"properties":{"name":{"type":"string"},"zh":{"type":"string"},"move":{"type":"string","enum":["spin","glow","flicker","steam","breathe","sway","ripple","snow","rain","dust"]},"box":{"type":"array","items":{"type":"integer"}},"shape":{"type":"array","items":{"type":"array","items":{"type":"integer"}}},"on":{"type":"boolean"},"amount":{"type":"integer"},"speed":{"type":"integer"}}}},"camera":{"type":"object","additionalProperties":false,"required":["move","amount"],"properties":{"move":{"type":"string","enum":["none","in","out","left","right","up","down","sway"]},"amount":{"type":"integer"}}},"words":{"type":"object","additionalProperties":false,"required":["genre","genreZh","use","scene","sceneZh","line","lineZh","tags"],"properties":{"genre":{"type":"string"},"genreZh":{"type":"string"},"use":{"type":"string","enum":["Sleep","Work & Study","Cafe","Relaxing","Reading"]},"scene":{"type":"string"},"sceneZh":{"type":"string"},"line":{"type":"string"},"lineZh":{"type":"string"},"tags":{"type":"string"}}},"title":{"type":"string"},"description":{"type":"string"},"tags":{"type":"string"},"side":{"type":"string","enum":["left","right"]}}}"#;

const DRAW_SCHEMA: &str = r#"{"type":"object","additionalProperties":false,"required":["svg","why"],"properties":{"svg":{"type":"string"},"why":{"type":"string"}}}"#;

const QUESTION: &str = r#"You help make a long music video from one still picture and one song. The picture loops calmly while the song plays. The picture is <WHERE>. It is 1920x1080 pixels.

The song: "<SONG>", <LENGTH>. Tags: <TAGS>. You cannot hear it. song.png is its spectrogram: time runs left to right, low notes are at the bottom, brighter means louder. Use it and the song's name to judge the pace and the mood. Never say you heard the song.

Mark every part that would move in real life, the clearest one first, 3 to 7 parts. Use only these moves:
- spin: a round thing that turns, like a record label. Box only the turning part, tightly.
- glow: a lamp or light that gets softly brighter and dimmer.
- flicker: a candle, fire, neon sign or screen that blinks softly.
- steam: steam or smoke rising from a cup, pot or chimney. The box is the air above it; steam starts at the box's bottom edge.
- breathe: a sleeping person or animal whose body rises and falls.
- sway: leaves, plants, curtains, hair or flags moving in a breeze. Never an animal.
- ripple: water or a wet floor with small rings.
- snow, rain, dust: falling snow, falling rain, or specks floating in light. Only where it would really be: the sky, the window glass or the beam of light.

Each part has:
- name: 1 to 3 English words, like "Window rain". zh: the same in Chinese.
- box: [width, height, x, y] in pixels of the 1920x1080 picture; x and y are its top-left corner. Inside the picture, tight, whole numbers, at least 8 wide and high.
- shape: for snow, rain, dust, sway and ripple, 4 to 40 points [x, y] that trace the outline of the area where it shows, in order, going around everything that stands in front of it, such as animals, people, plants and window frames. For the other moves an empty list.
- on: true for the parts that suit the song and the picture. false for parts that could move but are better still.
- amount: 100 is normal, 30 is faint, 160 is strong. The movement must be easy to see on a phone, so start at 100 or more. speed: 100 is normal, 50 is half, 200 is double.

camera: "none" unless the user asks for the whole picture to move. in, out, left, right, up, down and sway are slow camera moves. amount as above.

words, for YouTube:
- genre: the kind of music in exactly 2 English words, like "Cozy Jazz". genreZh: the same in Chinese.
- use: what the song suits best.
- scene: a title for the picture in 2 to 4 English words. sceneZh: the same in Chinese.
- line: one simple English sentence that says what the picture shows. lineZh: the same in Chinese.
- tags: 3 English search words about the picture, separated by commas.
title, description, tags: "" unless the user asked for their own text; then exactly that text.
side: left or right, the side of the picture that is quieter, where the thumbnail text covers no face.

reply: one or two short, simple sentences for the user that say what moves now. Use the user's language, English or Chinese; English when they have not written anything.
ideas: 3 short things the user could ask for next, at most 5 words each, in the same language.
"#;

const SHAPE: &str = r#"
Answer only with JSON in this shape:
{"reply":"...","ideas":["...","...","..."],"parts":[{"name":"...","zh":"...","move":"rain","box":[w,h,x,y],"shape":[[x,y]],"on":true,"amount":100,"speed":100}],"camera":{"move":"none","amount":100},"words":{"genre":"...","genreZh":"...","use":"...","scene":"...","sceneZh":"...","line":"...","lineZh":"...","tags":"..."},"title":"","description":"","tags":"","side":"left"}
"#;

const DRAWING: &str = r#"Draw one new picture for a long, calm music video. The song is "<SONG>", <LENGTH> long. Tags: <TAGS>. You cannot hear it; song.png is its spectrogram (time left to right, low notes at the bottom, brighter is louder). Use it and the name to judge the mood.
The picture: one small, warm story moment, landscape 16:9, painted and cozy, bright enough to read on a phone. Fill the whole picture with the scene, and keep the left or right third calmer, for a title. Include 2 or 3 things that could move gently: a window with weather, a lamp, steam, a candle, water, leaves or a record. No text, no letters, no logo, no watermark, no people.
"#;

const WITH_CODEX: &str = "Make it with your image generation tool, not with code. Save it as drawn.png in the current folder. Then answer with one short sentence of at most 15 words that says what it shows and why it suits the song.\n";

const WITH_CLAUDE: &str = r#"Draw it as one SVG with viewBox="0 0 1920 1080", at most 12000 characters, using only shapes, paths, gradients and blur filters inside the file: no script, no links, no images, no fonts. Work in layers from back to front with soft light and shadow, so that it looks painted, not flat. "why" is one short sentence of at most 15 words that says what it shows and why it suits the song.
"#;

fn label(name: &str) -> Reply<&'static str> {
    match name {
        "codex" => Ok("Codex"),
        "claude" => Ok("Claude Code"),
        _ => Err(Failure::failed()),
    }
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

fn ai_command(tool: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(tool);
    cmd.env("PATH", ai_path(tool)).args(args);
    cmd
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

fn limited(seconds: u64) -> impl FnMut(Event) -> Result<()> {
    let started = Instant::now();
    move |event| match event {
        Event::Tick if started.elapsed() > Duration::from_secs(seconds) => Err("too long".into()),
        _ => Ok(()),
    }
}

fn status(app: &App, name: &str) -> Value {
    let Some(tool) = find_ai(name) else {
        return json!({"installed": false, "signedIn": false});
    };
    let args: &[&str] = if name == "codex" {
        &["login", "status"]
    } else {
        &["auth", "status"]
    };
    let signed_in = app
        .run_with(
            &app.background,
            None,
            ai_command(&tool, args),
            name,
            None,
            limited(15),
        )
        .is_ok();
    json!({"installed": true, "signedIn": signed_in})
}

fn state(app: &App) -> Value {
    let (codex, claude) = std::thread::scope(|scope| {
        let codex = scope.spawn(|| status(app, "codex"));
        let claude = status(app, "claude");
        (codex.join().unwrap_or_default(), claude)
    });
    json!({
        "codex": codex, "claude": claude,
        "models": {"codex": codex_models(), "claude": claude_models()}
    })
}

#[tauri::command]
pub async fn ai_state(app: AppHandle) -> Reply<Value> {
    blocking(move || Ok(state(&app.state::<App>()))).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NameBody {
    name: String,
}

#[tauri::command]
pub async fn ai_sign_in(app: AppHandle, body: Value) -> Reply<Value> {
    let NameBody { name } = parse(body)?;
    label(&name)?;
    let control = app.state::<App>().new_sign_in();
    blocking(move || {
        let backend = app.state::<App>();
        let tool = find_ai(&name).ok_or_else(Failure::failed)?;
        let args: &[&str] = if name == "codex" {
            &["login"]
        } else {
            &["auth", "login"]
        };
        if let Err(e) = backend.run_with(
            &control,
            None,
            ai_command(&tool, args),
            &name,
            None,
            limited(300),
        ) {
            backend.log(e);
        }
        let state = state(&backend);
        if state[name.as_str()]["signedIn"] == true {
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
    let NameBody { name } = parse(body)?;
    let url = match name.as_str() {
        "codex" => "https://learn.chatgpt.com/docs/codex/cli",
        "claude" => "https://code.claude.com/docs/en/setup",
        _ => return Err(Failure::failed()),
    };
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| app.state::<App>().fail(e))
}

struct Run<'a> {
    ai: &'a str,
    model: &'a str,
    effort: &'a str,
    prompt: String,
    schema: Option<&'a str>,
    images: Vec<String>,
    write: bool,
    seconds: u64,
}

fn valid_pick(model: &str, effort: &str) -> bool {
    (model.is_empty()
        || (model.len() <= 64
            && !model.starts_with('-')
            && model
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c))))
        && (effort.is_empty() || EFFORTS.contains(&effort))
}

fn error_text(raw: &str) -> String {
    serde_json::from_str::<Value>(raw)
        .ok()
        .and_then(|v| {
            v["error"]["message"]
                .as_str()
                .or(v["message"].as_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| raw.to_owned())
        .trim()
        .to_owned()
}

fn over_limit(text: &str) -> bool {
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

fn braces(text: &str) -> Option<&str> {
    let (a, b) = (text.find('{')?, text.rfind('}')?);
    (a < b).then(|| &text[a..=b])
}

fn run(app: &App, dir: &Path, request: Run) -> Reply<Value> {
    let label = label(request.ai)?;
    if !valid_pick(request.model, request.effort) {
        return Err(Failure::failed());
    }
    let tool = find_ai(request.ai)
        .ok_or_else(|| Failure::new("no_ai", format!("{label} isn't installed.")))?;
    let codex = request.ai == "codex";
    let output = if request.schema.is_some() {
        "answer.json"
    } else {
        "said.txt"
    };
    let mut cmd = ai_command(&tool, &[]);
    if codex {
        remove_file(&dir.join(output)).map_err(|e| app.fail(e))?;
        cmd.args([
            "exec",
            "--skip-git-repo-check",
            "--ephemeral",
            "--color",
            "never",
            "--json",
            "-s",
            if request.write {
                "workspace-write"
            } else {
                "read-only"
            },
        ]);
        if let Some(schema) = request.schema {
            fs::write(dir.join("schema.json"), schema).map_err(|e| app.fail(e))?;
            cmd.args(["--output-schema", "schema.json"]);
        }
        cmd.args(["-o", output]);
        for image in &request.images {
            cmd.args(["-i", image]);
        }
        if !request.model.is_empty() {
            cmd.args(["-m", request.model]);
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
        ]);
        if let Some(schema) = request.schema {
            cmd.args(["--json-schema", schema]);
        }
        if !request.model.is_empty() {
            cmd.args(["--model", request.model]);
        }
        let effort = if request.effort.is_empty() && request.write {
            "low"
        } else {
            request.effort
        };
        if !effort.is_empty() {
            cmd.args(["--effort", effort]);
        }
    }
    let mut out = String::new();
    let mut errors: Vec<String> = Vec::new();
    let mut failed_turn = None;
    let mut timed_out = false;
    let started = Instant::now();
    let result = app.run_with(
        &app.background,
        Some(dir),
        cmd,
        request.ai,
        Some(request.prompt.as_bytes()),
        |event| match event {
            Event::Line { text, stderr, .. } => {
                if let Some(rest) = ["ERROR:", "Error:", "error:"]
                    .iter()
                    .find_map(|p| text.strip_prefix(p))
                {
                    errors.push(rest.trim().to_owned());
                } else if !stderr && codex {
                    if let Ok(v) = serde_json::from_str::<Value>(text) {
                        match v["type"].as_str() {
                            Some("error") => {
                                errors.extend(v["message"].as_str().map(str::to_owned))
                            }
                            Some("turn.failed") => {
                                failed_turn = v["error"]["message"].as_str().map(str::to_owned)
                            }
                            _ => {}
                        }
                    }
                } else if !stderr {
                    out.push_str(text);
                }
                Ok(())
            }
            Event::Tick if started.elapsed() > Duration::from_secs(request.seconds) => {
                timed_out = true;
                Err("the AI took too long".into())
            }
            _ => Ok(()),
        },
    );
    let parsed: Value = serde_json::from_str(out.trim()).unwrap_or_default();
    let said = || {
        let text = failed_turn
            .clone()
            .or_else(|| errors.last().cloned())
            .or_else(|| {
                (parsed["is_error"] == true)
                    .then(|| parsed["result"].as_str().map(str::to_owned))
                    .flatten()
            })
            .map(|t| error_text(&t))
            .filter(|t| !t.is_empty());
        match text {
            Some(text) => {
                let code = if over_limit(&text) {
                    "ai_limit"
                } else {
                    "ai_failed"
                };
                let short: String = text.chars().take(300).collect();
                Failure::new(code, format!("{label}: {short}"))
            }
            None => Failure::new(
                "ai_failed",
                "The AI didn't answer. Check that it is signed in, then try again.",
            ),
        }
    };
    if let Err(e) = result {
        app.log(&e);
        return Err(if timed_out {
            Failure::new(
                "ai_failed",
                format!(
                    "{label} took more than {} minutes, so it was stopped. Try again.",
                    request.seconds / 60
                ),
            )
        } else {
            said()
        });
    }
    let answer = if codex {
        fs::read_to_string(dir.join(output)).ok().and_then(|text| {
            if request.schema.is_some() {
                serde_json::from_str(&text).ok()
            } else {
                Some(Value::String(text.trim().to_owned()))
            }
        })
    } else if parsed["is_error"] == true {
        None
    } else if parsed["structured_output"].is_object() {
        Some(parsed["structured_output"].clone())
    } else {
        parsed["result"]
            .as_str()
            .and_then(braces)
            .and_then(|t| serde_json::from_str(t).ok())
    };
    answer.ok_or_else(said)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Song {
    path: String,
    name: String,
    seconds: f64,
    #[serde(default)]
    tags: String,
}

fn fill(template: &str, song: &Song) -> String {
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

fn spectrogram(app: &App, dir: &Path, song: &Song) {
    let image = dir.join("song.png");
    let marker = dir.join("song.txt");
    if image.is_file() && fs::read_to_string(&marker).is_ok_and(|s| s == song.path) {
        return;
    }
    let start = (song.seconds / 2.0 - 120.0).max(0.0);
    let args = strings(&[
        "-hide_banner",
        "-nostdin",
        "-y",
        "-ss",
        &start.to_string(),
        "-t",
        "240",
        "-i",
        &song.path,
        "-lavfi",
        "showspectrumpic=s=1200x500:legend=1:scale=log:fscale=log",
        "-frames:v",
        "1",
        "-update",
        "1",
        &image.to_string_lossy(),
    ]);
    let made = remove_file(&image)
        .map_err(Into::into)
        .and_then(|()| app.run(&app.background, None, "ffmpeg", &args, |_| Ok(())))
        .and_then(|()| Ok(fs::write(&marker, &song.path)?));
    if let Err(e) = made {
        app.log(e);
    }
}

fn check_song(song: &Song) -> Reply<()> {
    if usable(Path::new(&song.path), &crate::picture::SOUND) && song.seconds.is_finite() {
        Ok(())
    } else {
        Err(Failure::failed())
    }
}

fn text(value: &Value, max: usize) -> String {
    value
        .as_str()
        .unwrap_or("")
        .trim()
        .chars()
        .take(max)
        .collect()
}

fn answer(raw: &Value) -> Option<Value> {
    raw.get("parts")?.as_array()?;
    let scene = crate::picture::tidy(raw);
    let words = &raw["words"];
    let word = |key: &str| text(&words[key], 200);
    let used = word("use");
    let used = ["Sleep", "Work & Study", "Cafe", "Relaxing", "Reading"]
        .into_iter()
        .find(|u| *u == used)
        .unwrap_or("Relaxing");
    let ideas: Vec<String> = raw["ideas"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|i| text(i, 60))
        .filter(|i| !i.is_empty())
        .take(3)
        .collect();
    Some(json!({
        "reply": text(&raw["reply"], 600),
        "ideas": ideas,
        "parts": scene.parts,
        "camera": scene.camera,
        "words": {
            "genre": word("genre"), "genreZh": word("genreZh"), "use": used,
            "scene": word("scene"), "sceneZh": word("sceneZh"),
            "line": word("line"), "lineZh": word("lineZh"), "tags": word("tags")
        },
        "title": text(&raw["title"], 100),
        "description": text(&raw["description"], 5000),
        "tags": text(&raw["tags"], 500),
        "side": if raw["side"] == "right" { "right" } else { "left" }
    }))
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
    ai: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    effort: String,
    song: Song,
    #[serde(default)]
    message: String,
    #[serde(default)]
    history: Vec<Turn>,
    #[serde(default)]
    current: Option<Value>,
    #[serde(default)]
    pins: Vec<[f64; 2]>,
    #[serde(default)]
    shots: Vec<String>,
    #[serde(default)]
    example: bool,
}

fn question(request: &AskBody) -> String {
    let mut out = fill(QUESTION, &request.song)
        .replace("<WHERE>", "the file picture.png in the current folder");
    if request.example {
        out.push_str("\nexample.jpg shows 8 frames, 0.5 s apart, from a video the user likes. Make the parts copy the motion in the example, even if the picture itself does not show it (for example, turn on rain if the example has rain). Use only the moves above.\n");
    }
    if !request.message.is_empty() {
        let current = request
            .current
            .as_ref()
            .and_then(answer)
            .map(|mut c| {
                if let Some(map) = c.as_object_mut() {
                    map.remove("reply");
                    map.remove("ideas");
                }
                c.to_string()
            })
            .unwrap_or_else(|| "none".into());
        out.push_str(&format!(
            "\nThis is what you gave before, with the user's own changes:\n{current}\n"
        ));
        if !request.history.is_empty() {
            out.push_str("\nThe chat so far:\n");
            let skip = request.history.len().saturating_sub(10);
            for turn in &request.history[skip..] {
                let who = if turn.role == "user" { "User" } else { "AI" };
                let said: String = turn.text.chars().take(2000).collect();
                out.push_str(&format!("{who}: {said}\n"));
            }
        }
        let message: String = request.message.chars().take(4000).collect();
        out.push_str(&format!("\nThe user now says: {message}\n"));
        if !request.pins.is_empty() {
            let pins: Vec<String> = request
                .pins
                .iter()
                .enumerate()
                .map(|(i, p)| format!("Spot {} at ({}, {})", i + 1, p[0].round(), p[1].round()))
                .collect();
            out.push_str(&format!(
                "The user pointed at these places on the picture: {}. Pointed places are pixel positions on the 1920x1080 picture; box the real part around each point.\n",
                pins.join(", ")
            ));
        }
        if !request.shots.is_empty() {
            out.push_str(&format!(
                "The user added these screenshots: {}. Look at them; they show the part they mean or an example.\n",
                request.shots.join(", ")
            ));
        }
        out.push_str("\nReturn everything again with the requested change. Keep everything the user did not ask to change, including parts that are off. If they only ask a question, change nothing and answer it in reply. If they ask for something these moves cannot do, say so in reply and suggest the closest move. One video is made at a time.\n");
    }
    out.push_str(SHAPE);
    out
}

#[tauri::command]
pub async fn ask(app: AppHandle, body: Value) -> Reply<Value> {
    blocking(move || {
        let backend = app.state::<App>();
        ready(&backend)?;
        let mut request: AskBody = parse(body)?;
        let dir = session_dir(&backend, &request.session)?;
        check_song(&request.song)?;
        if request.shots.len() > 4
            || request.pins.len() > 3
            || !request.shots.iter().all(|s| {
                s.starts_with("shot-")
                    && Path::new(s).file_name().is_some_and(|n| n == s.as_str())
                    && dir.join(s).is_file()
            })
        {
            return Err(Failure::failed());
        }
        request.example = request.example && dir.join("example.jpg").is_file();
        spectrogram(&backend, &dir, &request.song);
        let mut images = vec!["picture.png".to_owned()];
        if dir.join("song.png").is_file() {
            images.push("song.png".into());
        }
        if request.example {
            images.push("example.jpg".into());
        }
        images.extend(request.shots.iter().cloned());
        let raw = run(
            &backend,
            &dir,
            Run {
                ai: &request.ai,
                model: &request.model,
                effort: &request.effort,
                prompt: question(&request),
                schema: Some(SCHEMA),
                images,
                write: false,
                seconds: 180,
            },
        )?;
        answer(&raw).ok_or_else(|| {
            Failure::new(
                "bad_answer",
                "The AI's answer didn't make sense. Ask again.",
            )
        })
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DrawBody {
    ai: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    effort: String,
    song: Song,
    #[serde(default)]
    reference: String,
    #[serde(default)]
    avoid: Vec<String>,
}

fn draw_dir(app: &App, id: &str) -> PathBuf {
    app.cache.join("thumbs").join(format!("draw-{id}"))
}

#[tauri::command]
pub async fn draw(app: AppHandle, body: Value) -> Reply<Value> {
    blocking(move || {
        let backend = app.state::<App>();
        ready(&backend)?;
        let request: DrawBody = parse(body)?;
        check_song(&request.song)?;
        label(&request.ai)?;
        let codex = request.ai == "codex";
        let id = new_id();
        let dir = draw_dir(&backend, &id);
        private_dir(&dir).map_err(|e| backend.fail(e))?;
        spectrogram(&backend, &dir, &request.song);
        let mut prompt = fill(DRAWING, &request.song);
        let mut images = Vec::new();
        if dir.join("song.png").is_file() {
            images.push("song.png".to_owned());
        }
        if !request.reference.is_empty() {
            let source = Path::new(&request.reference);
            if !usable(source, &[&crate::picture::IMAGES]) {
                return Err(Failure::failed());
            }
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
                &dir.join("reference.png").to_string_lossy(),
            ]);
            if let Err(e) = backend.run(&backend.background, None, "ffmpeg", &args, |_| Ok(())) {
                backend.log(e);
                return Err(Failure::new("bad_picture", "This picture can't be opened."));
            }
            images.push("reference.png".into());
            prompt.push_str("reference.png shows the style and direction the user likes. Follow its style, light and mood, and any characters in it. Make a new scene, not a copy.\n");
        }
        if !request.avoid.is_empty() {
            let shown: Vec<String> = request
                .avoid
                .iter()
                .rev()
                .take(20)
                .map(|s| s.chars().take(200).collect())
                .collect();
            prompt.push_str(&format!(
                "These were shown before. Make something clearly different: {}\n",
                shown.join(" | ")
            ));
        }
        prompt.push_str(if codex { WITH_CODEX } else { WITH_CLAUDE });
        let raw = run(
            &backend,
            &dir,
            Run {
                ai: &request.ai,
                model: &request.model,
                effort: &request.effort,
                prompt,
                schema: (!codex).then_some(DRAW_SCHEMA),
                images,
                write: true,
                seconds: 300,
            },
        )?;
        let none = || {
            Failure::new(
                "ai_failed",
                format!(
                    "{} didn't make a picture. Try again.",
                    if codex { "Codex" } else { "Claude Code" }
                ),
            )
        };
        if codex {
            let path = dir.join("drawn.png");
            if !path.is_file() {
                return Err(none());
            }
            Ok(json!({"why": text(&raw, 200), "path": path}))
        } else {
            let svg = raw["svg"]
                .as_str()
                .filter(|s| s.contains("<svg") && s.len() <= 200_000)
                .ok_or_else(none)?;
            Ok(json!({"why": text(&raw["why"], 200), "svg": svg, "folder": id}))
        }
    })
    .await
}

#[tauri::command]
pub fn save_drawing(app: AppHandle, request: tauri::ipc::Request<'_>) -> Reply<Value> {
    let backend = app.state::<App>();
    let (bytes, id) = raw_body(&request, "folder")?;
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Failure::failed());
    }
    let dir = draw_dir(&backend, id);
    if !dir.is_dir() || !bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) || bytes.len() > 30_000_000 {
        return Err(Failure::failed());
    }
    let path = dir.join("drawn.png");
    fs::write(&path, bytes).map_err(|e| backend.fail(e))?;
    Ok(json!({"path": path}))
}
