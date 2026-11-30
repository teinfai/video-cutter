#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod job;
mod process;
mod tools;

use job::{find_target, Task, TARGETS};
use process::Control;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{async_runtime, AppHandle, Manager, RunEvent, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::UpdaterExt;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
type Reply<T> = std::result::Result<T, Failure>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| (*s).to_owned()).collect()
}
fn valid_quality(s: &str) -> bool {
    matches!(s, "best" | "fast")
}

fn new_id() -> String {
    let seed = RandomState::new();
    format!("{:016x}{:016x}", seed.hash_one(0u8), seed.hash_one(1u8))
}

fn remove_dir(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn private_dir(path: &Path) -> io::Result<()> {
    let mut dir = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        dir.mode(0o700);
    }
    dir.recursive(true).create(path)
}

fn private_file() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
}

struct TempFile(PathBuf);
impl TempFile {
    fn create(dir: &Path, prefix: &str) -> io::Result<(Self, File)> {
        loop {
            let path = dir.join(format!(".{prefix}-{}", new_id()));
            match private_file().create_new(true).open(&path) {
                Ok(f) => return Ok((Self(path), f)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
    }
}
impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Failure {
    code: &'static str,
    message: String,
}
impl Failure {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
    fn failed() -> Self {
        Self::new("failed", "Something went wrong. Try again.")
    }
}
impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.message.fmt(f)
    }
}
impl std::error::Error for Failure {}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    target: String,
    quality: String,
    output_dir: PathBuf,
}

#[derive(Default, Serialize)]
struct Tools {
    ready: bool,
    percent: u32,
    error: String,
}

#[derive(Default, Serialize)]
struct UpdateState {
    state: &'static str,
    version: String,
}

struct Inner {
    settings: Settings,
    tools: Tools,
    encoder: &'static str,
    update: UpdateState,
    ready_version: String,
    #[cfg(windows)]
    pending: Option<(tauri_plugin_updater::Update, Vec<u8>)>,
    jobs: Vec<Arc<Task>>,
    workers: Vec<std::thread::JoinHandle<()>>,
    prepare: Option<async_runtime::JoinHandle<()>>,
    checking: Option<async_runtime::JoinHandle<()>>,
    closing: bool,
    confirming: bool,
}
impl Inner {
    fn running(&self) -> bool {
        self.jobs.iter().any(|j| j.running())
    }
    fn find(&self, id: &str) -> Reply<Arc<Task>> {
        self.jobs
            .iter()
            .find(|j| lock(&j.view).id == id)
            .cloned()
            .ok_or_else(Failure::failed)
    }
}

struct App {
    data: PathBuf,
    cache: PathBuf,
    log_file: Mutex<File>,
    inner: Mutex<Inner>,
    background: Control,
}

impl App {
    fn log(&self, message: impl fmt::Display) {
        let _ = writeln!(lock(&self.log_file), "{message}");
    }
    fn fail(&self, err: impl fmt::Display) -> Failure {
        self.log(err);
        Failure::failed()
    }

    fn load(handle: &AppHandle) -> Result<Self> {
        let data = dirs::config_dir()
            .ok_or("missing config directory")?
            .join("VideoCutter");
        let cache = dirs::cache_dir()
            .ok_or("missing cache directory")?
            .join("VideoCutter");
        private_dir(&data)?;
        let mut log_file = private_file()
            .create(true)
            .truncate(true)
            .open(data.join("log.txt"))?;
        for dir in ["work", "thumbs"] {
            remove_dir(&cache.join(dir))?;
        }
        private_dir(&cache.join("bin"))?;
        handle
            .asset_protocol_scope()
            .allow_directory(cache.join("thumbs"), true)?;
        let mut settings = Settings {
            target: "flova".into(),
            quality: "best".into(),
            output_dir: dirs::home_dir()
                .ok_or("missing home directory")?
                .join("Downloads"),
        };
        match fs::read(data.join("config.json")) {
            Ok(bytes) => {
                let parsed = serde_json::from_slice::<Value>(&bytes).and_then(|value| {
                    let mut base = serde_json::to_value(&settings)?;
                    if let Some(fields) = value.as_object() {
                        for (k, v) in fields.iter().filter(|(_, v)| !v.is_null()) {
                            base[k] = v.clone();
                        }
                        serde_json::from_value::<Settings>(base)
                    } else {
                        serde_json::from_value(value)
                    }
                });
                match parsed {
                    Ok(saved)
                        if find_target(&saved.target).is_some()
                            && valid_quality(&saved.quality)
                            && saved.output_dir.is_absolute() =>
                    {
                        settings = saved
                    }
                    Ok(_) => {
                        writeln!(log_file, "invalid config.json")?;
                    }
                    Err(e) => {
                        writeln!(log_file, "invalid config.json: {e}")?;
                    }
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        Ok(Self {
            data,
            cache,
            log_file: Mutex::new(log_file),
            background: Control::default(),
            inner: Mutex::new(Inner {
                settings,
                tools: Tools::default(),
                encoder: "",
                update: UpdateState::default(),
                ready_version: String::new(),
                #[cfg(windows)]
                pending: None,
                jobs: Vec::new(),
                workers: Vec::new(),
                prepare: None,
                checking: None,
                closing: false,
                confirming: false,
            }),
        })
    }

    fn save(&self, inner: &mut Inner, settings: Settings) -> Reply<Settings> {
        let write = || -> Result<()> {
            let (tmp, mut f) = TempFile::create(&self.data, "save")?;
            serde_json::to_writer(&mut f, &settings)?;
            f.write_all(b"\n")?;
            f.flush()?;
            drop(f);
            fs::rename(&tmp.0, self.data.join("config.json"))?;
            Ok(())
        };
        write().map_err(|e| self.fail(e))?;
        inner.settings = settings.clone();
        Ok(settings)
    }
}

#[tauri::command]
fn state(app: AppHandle) -> Value {
    let backend = app.state::<App>();
    let inner = lock(&backend.inner);
    json!({
        "version":app.package_info().version.to_string(), "update":inner.update,
        "tools":inner.tools, "settings":inner.settings, "os":if cfg!(windows) { "windows" } else { "mac" },
        "jobs":inner.jobs.iter().map(|j| &j.view).collect::<Vec<_>>(), "targets":TARGETS
    })
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct JobRequest {
    id: String,
    file: String,
}

fn job_request(body: Value) -> Reply<JobRequest> {
    serde_json::from_value(body).map_err(|_| Failure::failed())
}

#[tauri::command]
fn stop(app: tauri::State<'_, App>, body: Value) -> Reply<()> {
    let request = job_request(body)?;
    let job = lock(&app.inner).find(&request.id)?;
    job.control.stop(&app);
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsChange {
    target: String,
    quality: String,
}

#[tauri::command]
fn settings(app: tauri::State<'_, App>, body: Value) -> Reply<Settings> {
    let change: SettingsChange = serde_json::from_value(body).map_err(|_| Failure::failed())?;
    if find_target(&change.target).is_none() || !valid_quality(&change.quality) {
        return Err(Failure::failed());
    }
    let mut inner = lock(&app.inner);
    let cfg = Settings {
        target: change.target,
        quality: change.quality,
        ..inner.settings.clone()
    };
    app.save(&mut inner, cfg)
}

#[tauri::command]
async fn choose_folder(app: AppHandle) -> Reply<Settings> {
    let handle = app.clone();
    let picked = async_runtime::spawn_blocking(move || {
        handle
            .dialog()
            .file()
            .set_title("Choose where to save")
            .blocking_pick_folder()
    })
    .await
    .map_err(|_| Failure::failed())?;
    let backend = app.state::<App>();
    let mut inner = lock(&backend.inner);
    let Some(folder) = picked else {
        return Ok(inner.settings.clone());
    };
    let dir = folder.into_path().map_err(|e| backend.fail(e))?;
    if !dir.is_absolute() || !dir.is_dir() {
        return Err(Failure::failed());
    }
    let cfg = Settings {
        output_dir: dir,
        ..inner.settings.clone()
    };
    backend.save(&mut inner, cfg)
}

#[tauri::command]
fn open(app: AppHandle, body: Value) -> Reply<()> {
    let request = job_request(body)?;
    let backend = app.state::<App>();
    let task = lock(&backend.inner).find(&request.id)?;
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

async fn fetch_update(handle: &AppHandle) -> Result<()> {
    let backend = handle.state::<App>();
    let Some(update) = handle.updater()?.check().await? else {
        lock(&backend.inner).update = UpdateState {
            state: "latest",
            version: String::new(),
        };
        return Ok(());
    };
    let version = update.version.clone();
    {
        let mut inner = lock(&backend.inner);
        if version == inner.ready_version {
            inner.update = UpdateState {
                state: "ready",
                version,
            };
            return Ok(());
        }
        inner.update = UpdateState {
            state: "downloading",
            version: version.clone(),
        };
    }
    let bytes = update.download(|_, _| {}, || {}).await?;
    #[cfg(not(windows))]
    update.install(bytes)?;
    let mut inner = lock(&backend.inner);
    #[cfg(windows)]
    {
        inner.pending = Some((update, bytes));
    }
    inner.ready_version.clone_from(&version);
    inner.update = UpdateState {
        state: "ready",
        version,
    };
    Ok(())
}

#[tauri::command]
fn check_update(app: AppHandle) -> Value {
    let backend = app.state::<App>();
    let mut inner = lock(&backend.inner);
    if !inner.closing && !matches!(inner.update.state, "checking" | "downloading") {
        inner.update = UpdateState {
            state: "checking",
            version: String::new(),
        };
        let handle = app.clone();
        inner.checking = Some(async_runtime::spawn(async move {
            if let Err(e) = fetch_update(&handle).await {
                let backend = handle.state::<App>();
                backend.log(format!("update: {e}"));
                lock(&backend.inner).update = UpdateState {
                    state: "failed",
                    version: String::new(),
                };
            }
        }));
    }
    json!({})
}

fn quit(handle: AppHandle) {
    let backend = handle.state::<App>();
    let mut inner = lock(&backend.inner);
    if inner.closing {
        return;
    }
    inner.closing = true;
    let jobs = inner.jobs.clone();
    let workers = std::mem::take(&mut inner.workers);
    let handles = [inner.prepare.take(), inner.checking.take()];
    drop(inner);
    std::thread::spawn(move || {
        let backend = handle.state::<App>();
        for job in &jobs {
            job.control.stop(&backend);
        }
        backend.background.stop(&backend);
        for task in handles.into_iter().flatten() {
            task.abort();
            let _ = async_runtime::block_on(task);
        }
        for worker in workers {
            let _ = worker.join();
        }
        #[cfg(windows)]
        {
            let pending = lock(&backend.inner).pending.take();
            if let Some((update, bytes)) = pending {
                if let Err(e) = update.install(bytes) {
                    backend.log(format!("update: {e}"));
                    lock(&backend.inner).update = UpdateState {
                        state: "failed",
                        version: String::new(),
                    };
                }
            }
        }
        handle.exit(0);
    });
}

fn request_close(handle: &AppHandle) {
    let backend = handle.state::<App>();
    let mut inner = lock(&backend.inner);
    if inner.closing || inner.confirming {
        return;
    }
    inner.confirming = true;
    let running = inner.running();
    drop(inner);
    if running {
        let app = handle.clone();
        handle
            .dialog()
            .message("Stop all cuts and quit?")
            .buttons(MessageDialogButtons::YesNo)
            .show(move |yes| {
                if yes {
                    quit(app);
                } else {
                    lock(&app.state::<App>().inner).confirming = false;
                }
            });
    } else {
        quit(handle.clone());
    }
}

fn focus_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn main() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            focus_window(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            state,
            job::start,
            job::lookup,
            stop,
            settings,
            choose_folder,
            open,
            check_update
        ])
        .setup(|app| {
            app.manage(App::load(app.handle()).map_err(|e| -> Box<dyn std::error::Error> { e })?);
            tools::start_prepare(app.handle());
            check_update(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!());
    match app {
        Ok(app) => app.run(|handle, event| match event {
            #[cfg(target_os = "macos")]
            RunEvent::Reopen { .. } => focus_window(handle),
            RunEvent::WindowEvent {
                event: WindowEvent::CloseRequested { api, .. },
                ..
            } => {
                api.prevent_close();
                request_close(handle);
            }
            RunEvent::ExitRequested {
                code: None, api, ..
            } => {
                api.prevent_exit();
                request_close(handle);
            }
            _ => {}
        }),
        Err(e) => eprintln!("{e}"),
    }
}
