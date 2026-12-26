use crate::process::{Control, Event};
use crate::{ai, lock, private_dir, App, Failure, Reply};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ChildStdin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

const LIMITS: [&str; 3] = [
    "usageLimitExceeded",
    "rateLimitExceeded",
    "sessionBudgetExceeded",
];
const IDLE: Duration = Duration::from_secs(600);

static IDS: AtomicU64 = AtomicU64::new(1);

pub struct Codex {
    pub control: Control,
    pipe: Mutex<Option<ChildStdin>>,
    inbox: Mutex<Inbox>,
}

struct Inbox {
    open: bool,
    answers: HashMap<u64, Sender<Value>>,
    turns: HashMap<String, Sender<Value>>,
    used: Instant,
}

#[derive(Clone)]
pub struct Thread {
    pub codex: Arc<Codex>,
    pub id: String,
    pub model: String,
}

pub fn stopped() -> Failure {
    Failure::new("stopped", "Stopped.")
}

pub fn gone() -> Failure {
    Failure::new("ai_error", "Codex stopped. Try again.")
}

fn outdated() -> Failure {
    Failure::new("ai_error", "Update Codex, then try again.")
}

fn silent() -> Failure {
    Failure::new(
        "ai_error",
        "Codex didn't answer. If a message asks for access to a folder, answer it, then try again.",
    )
}

fn signed_out() -> Failure {
    Failure::new("ai_failed", "Sign in to Codex first.")
}

impl Codex {
    pub fn open(&self) -> bool {
        lock(&self.inbox).open
    }

    fn send(&self, message: Value) -> bool {
        match lock(&self.pipe).as_mut() {
            Some(pipe) => writeln!(pipe, "{message}").is_ok(),
            None => false,
        }
    }

    fn call(&self, method: &str, params: Value) -> Reply<Value> {
        let id = IDS.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        {
            let mut inbox = lock(&self.inbox);
            if !inbox.open {
                return Err(gone());
            }
            inbox.answers.insert(id, tx);
            inbox.used = Instant::now();
        }
        let answer = if self.send(json!({"id": id, "method": method, "params": params})) {
            rx.recv_timeout(Duration::from_secs(60))
        } else {
            Err(RecvTimeoutError::Disconnected)
        };
        lock(&self.inbox).answers.remove(&id);
        match answer {
            Ok(mut m) => m.get_mut("result").map(Value::take).ok_or_else(outdated),
            Err(RecvTimeoutError::Timeout) => Err(silent()),
            Err(RecvTimeoutError::Disconnected) => Err(gone()),
        }
    }

    fn line(&self, text: &str) {
        let Ok(message) = serde_json::from_str::<Value>(text) else {
            return;
        };
        let id = message.get("id").cloned();
        if message.get("method").is_some() {
            if let Some(id) = id {
                self.send(json!({"id": id, "error": {"code": -32601, "message": "not supported"}}));
                return;
            }
            let mut inbox = lock(&self.inbox);
            let thread = message["params"]["threadId"].as_str().unwrap_or("");
            if let Some(turn) = inbox.turns.get(thread).cloned() {
                inbox.used = Instant::now();
                let _ = turn.send(message);
            }
        } else if let Some(answer) = id
            .and_then(|id| id.as_u64())
            .and_then(|id| lock(&self.inbox).answers.remove(&id))
        {
            let _ = answer.send(message);
        }
    }

    pub fn close(&self) {
        {
            let mut inbox = lock(&self.inbox);
            inbox.open = false;
            inbox.used = Instant::now();
        }
        lock(&self.pipe).take();
    }

    fn tick(&self) -> crate::Result<()> {
        let idle = {
            let inbox = lock(&self.inbox);
            if !inbox.open && inbox.used.elapsed() > Duration::from_secs(5) {
                return Err("codex didn't end".into());
            }
            inbox.open
                && inbox.turns.is_empty()
                && inbox.answers.is_empty()
                && inbox.used.elapsed() > IDLE
        };
        if idle {
            self.close();
        }
        Ok(())
    }
}

pub fn close(app: &App) {
    let codex = lock(&app.codex).take();
    if let Some(codex) = codex {
        codex.close();
    }
}

fn start(handle: &AppHandle) -> Reply<Arc<Codex>> {
    let app = handle.state::<App>();
    let tool =
        ai::find_ai("codex").ok_or_else(|| Failure::new("no_ai", "Codex isn't installed."))?;
    let dir = app.cache.join("thumbs");
    private_dir(&dir).map_err(|e| app.fail(e))?;
    let codex = Arc::new(Codex {
        control: Control::default(),
        pipe: Mutex::new(None),
        inbox: Mutex::new(Inbox {
            open: true,
            answers: HashMap::new(),
            turns: HashMap::new(),
            used: Instant::now(),
        }),
    });
    let (ready, started) = mpsc::channel();
    let link = codex.clone();
    let owner = handle.clone();
    let worker = move || {
        let app = owner.state::<App>();
        let pipe = link.clone();
        let result = app.run_with(
            &link.control,
            Some(&dir),
            ai::ai_command(&tool, &["app-server"]),
            "codex",
            Some(Box::new(move |stdin| {
                *lock(&pipe.pipe) = Some(stdin);
                let _ = ready.send(());
            })),
            |event| {
                match event {
                    Event::Line {
                        text,
                        stderr: false,
                        complete: true,
                    } => link.line(text),
                    Event::Tick if lock(&app.inner).closing => return Err("closing".into()),
                    Event::Tick => link.tick()?,
                    _ => {}
                }
                Ok(())
            },
        );
        {
            let mut inbox = lock(&link.inbox);
            inbox.open = false;
            inbox.answers.clear();
            inbox.turns.clear();
        }
        lock(&link.pipe).take();
        if let Err(e) = result {
            app.log(e);
        }
    };
    {
        let mut inner = lock(&app.inner);
        if inner.closing {
            return Err(stopped());
        }
        inner.workers.retain(|w| !w.is_finished());
        inner.workers.push(std::thread::spawn(worker));
    }
    started
        .recv_timeout(Duration::from_secs(60))
        .map_err(|_| outdated())?;
    let hello = codex.call(
        "initialize",
        json!({"clientInfo": {
            "name": "video-cutter", "title": "Video Cutter",
            "version": handle.package_info().version.to_string()
        }}),
    );
    if let Err(e) = hello {
        codex.close();
        return Err(e);
    }
    codex.send(json!({"method": "initialized"}));
    Ok(codex)
}

fn codex(handle: &AppHandle) -> Reply<Arc<Codex>> {
    let app = handle.state::<App>();
    let running = lock(&app.codex).clone();
    if let Some(codex) = running.filter(|c| c.open()) {
        return Ok(codex);
    }
    let started = start(handle)?;
    let mut slot = lock(&app.codex);
    let current = slot.clone().filter(|c| c.open());
    let codex = current.unwrap_or_else(|| {
        *slot = Some(started.clone());
        started.clone()
    });
    drop(slot);
    if !Arc::ptr_eq(&codex, &started) {
        started.close();
    }
    Ok(codex)
}

pub fn thread(handle: &AppHandle, dir: &Path, write: bool, model: &str) -> Reply<Thread> {
    let codex = codex(handle)?;
    let account = codex.call("account/read", json!({}))?;
    if account["account"].is_null() && account["requiresOpenaiAuth"] != false {
        return Err(signed_out());
    }
    let config = codex
        .call("config/read", json!({"includeLayers": false}))
        .unwrap_or_default();
    let servers: Map<String, Value> = config["config"]["mcp_servers"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, _)| (name.clone(), json!({"enabled": false})))
        .collect();
    let mut params = json!({
        "config": {"features": {"plugins": false, "apps": false}, "mcp_servers": servers},
        "ephemeral": true, "approvalPolicy": "never",
        "sandbox": if write { "workspace-write" } else { "read-only" },
        "cwd": dir
    });
    if !model.is_empty() {
        params["model"] = model.into();
    }
    let started = codex.call("thread/start", params)?;
    let id = started["thread"]["id"].as_str().ok_or_else(outdated)?;
    Ok(Thread {
        id: id.to_owned(),
        model: started["model"].as_str().unwrap_or(model).to_owned(),
        codex,
    })
}

fn failure(app: &App, error: &Value) -> Failure {
    let info = &error["codexErrorInfo"];
    let message = error["message"].as_str().unwrap_or("");
    let nested: Value = serde_json::from_str(message).unwrap_or_default();
    let shown = nested["error"]["message"].as_str().unwrap_or(message);
    let denied = info
        .as_object()
        .is_some_and(|o| o.values().any(|v| v["httpStatusCode"] == 401));
    if info.as_str().is_some_and(|i| LIMITS.contains(&i)) || ai::over_limit(message) {
        Failure::new("ai_limit", "Codex reached its limit. Your work is kept.")
    } else if info == "unauthorized" || denied {
        close(app);
        signed_out()
    } else if message.is_empty() {
        gone()
    } else {
        let short: String = shown.chars().take(300).collect();
        Failure::new("ai_error", format!("Codex: {short}"))
    }
}

pub enum Said<'a> {
    Text(&'a str),
    Painting,
    Painted(Option<&'a Path>),
}

pub fn turn(
    app: &App,
    control: &Control,
    thread: &Thread,
    input: Vec<Value>,
    effort: &str,
    limit: Option<Duration>,
    mut on: impl FnMut(Said),
) -> Reply<Vec<String>> {
    let codex = &thread.codex;
    let (tx, events) = mpsc::channel();
    {
        let mut inbox = lock(&codex.inbox);
        if !inbox.open {
            return Err(gone());
        }
        inbox.turns.insert(thread.id.clone(), tx);
        inbox.used = Instant::now();
    }
    let mut painted: Vec<PathBuf> = Vec::new();
    let mut run = || -> Reply<Vec<String>> {
        if control.stopped() {
            return Err(stopped());
        }
        let effort = if effort.is_empty() { "medium" } else { effort };
        let started = codex.call(
            "turn/start",
            json!({"threadId": thread.id, "input": input, "effort": effort}),
        )?;
        let turn = started["turn"]["id"].as_str().ok_or_else(outdated)?;
        let interrupt = || {
            codex.send(json!({
                "id": IDS.fetch_add(1, Ordering::Relaxed), "method": "turn/interrupt",
                "params": {"threadId": thread.id, "turnId": turn}
            }));
        };
        let since = Instant::now();
        let mut texts: Vec<(String, String)> = Vec::new();
        let slot = |texts: &mut Vec<(String, String)>, id: &str| {
            texts.iter().position(|t| t.0 == id).unwrap_or_else(|| {
                texts.push((id.to_owned(), String::new()));
                texts.len() - 1
            })
        };
        loop {
            if control.stopped() {
                interrupt();
                return Err(stopped());
            }
            if limit.is_some_and(|l| since.elapsed() > l) {
                interrupt();
                return Err(Failure::new(
                    "ai_error",
                    "Codex took more than 5 minutes, so it was stopped. Try again.",
                ));
            }
            let message = match events.recv_timeout(Duration::from_millis(100)) {
                Ok(message) => message,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Err(gone()),
            };
            let params = &message["params"];
            match message["method"].as_str().unwrap_or("") {
                "item/agentMessage/delta" if params["turnId"] == turn => {
                    let at = slot(&mut texts, params["itemId"].as_str().unwrap_or(""));
                    texts[at].1.push_str(params["delta"].as_str().unwrap_or(""));
                    let all: Vec<&str> = texts.iter().map(|t| t.1.as_str()).collect();
                    on(Said::Text(&all.join("\n")));
                }
                "item/started"
                    if params["turnId"] == turn && params["item"]["type"] == "imageGeneration" =>
                {
                    on(Said::Painting);
                }
                "item/completed"
                    if params["turnId"] == turn && params["item"]["type"] == "imageGeneration" =>
                {
                    let path = params["item"]["savedPath"].as_str().map(Path::new);
                    on(Said::Painted(path));
                    painted.extend(path.map(Path::to_path_buf));
                }
                "item/completed"
                    if params["turnId"] == turn && params["item"]["type"] == "agentMessage" =>
                {
                    let at = slot(&mut texts, params["item"]["id"].as_str().unwrap_or(""));
                    texts[at].1 = params["item"]["text"].as_str().unwrap_or("").to_owned();
                }
                "turn/completed" if params["turn"]["id"] == turn => {
                    if params["turn"]["status"] != "completed" {
                        return Err(failure(app, &params["turn"]["error"]));
                    }
                    return Ok(texts.into_iter().map(|t| t.1).collect());
                }
                _ => {}
            }
        }
    };
    let result = run();
    let own = |folder: &&Path| folder.file_name().is_some_and(|n| n == thread.id.as_str());
    for path in &painted {
        if let Some(folder) = path.parent().filter(own) {
            let _ = fs::remove_file(path);
            let _ = fs::remove_dir(folder);
        }
    }
    let mut inbox = lock(&codex.inbox);
    inbox.turns.remove(&thread.id);
    inbox.used = Instant::now();
    result
}
