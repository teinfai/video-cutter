#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod ai;
mod check;
mod codex;
mod film;
mod job;
mod picture;
mod process;
mod tools;
mod youtube;

use job::{video_target, Task, TARGETS};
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

fn remove_file(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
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
    fn code(&self) -> &'static str {
        self.code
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

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Language {
    En,
    Zh,
}

impl Language {
    fn pick(self, en: &'static str, zh: &'static str) -> &'static str {
        match self {
            Self::En => en,
            Self::Zh => zh,
        }
    }

    fn name(self) -> &'static str {
        self.pick("English", "Simplified Chinese")
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    language: Language,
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
    percent: u32,
}

impl UpdateState {
    fn new(state: &'static str, version: impl Into<String>) -> Self {
        Self {
            state,
            version: version.into(),
            percent: 0,
        }
    }
}

struct Inner {
    settings: Settings,
    tools: Tools,
    encoder: &'static str,
    update: UpdateState,
    available: Option<tauri_plugin_updater::Update>,
    #[cfg(windows)]
    pending: Option<(tauri_plugin_updater::Update, Vec<u8>)>,
    jobs: Vec<Arc<Task>>,
    pictures: Vec<Arc<picture::PictureTask>>,
    workers: Vec<std::thread::JoinHandle<()>>,
    prepare: Option<async_runtime::JoinHandle<()>>,
    checking: Option<async_runtime::JoinHandle<()>>,
    closing: bool,
    tools_stopped: bool,
    confirming: bool,
}
impl Inner {
    fn running(&self) -> bool {
        self.jobs.iter().any(|j| j.running()) || self.pictures.iter().any(|p| p.running())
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
    signing: Mutex<Arc<Control>>,
    youtube: Mutex<youtube::Store>,
    check: Mutex<Option<Arc<check::Check>>>,
    codex: Mutex<Option<Arc<codex::Codex>>>,
    voice: Mutex<Option<codex::Voice>>,
}

impl App {
    fn language(&self) -> Language {
        lock(&self.inner).settings.language
    }

    fn new_sign_in(&self) -> Arc<Control> {
        let control = Arc::new(Control::default());
        std::mem::replace(&mut *lock(&self.signing), control.clone()).stop(self);
        control
    }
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
        for dir in ["work", "thumbs", "textures"] {
            remove_dir(&cache.join(dir))?;
        }
        private_dir(&cache.join("bin"))?;
        handle
            .asset_protocol_scope()
            .allow_directory(cache.join("thumbs"), true)?;
        let mut settings = Settings {
            language: Language::En,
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
                        if video_target(&saved.target)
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
        let version = handle.package_info().version.to_string();
        let marker = data.join("updated");
        let updated = fs::read_to_string(&marker).is_ok_and(|v| v.trim() == version);
        remove_file(&marker)?;
        Ok(Self {
            youtube: Mutex::new(youtube::Store::load(&data)),
            signing: Mutex::default(),
            check: Mutex::default(),
            codex: Mutex::default(),
            voice: Mutex::default(),
            data,
            cache,
            log_file: Mutex::new(log_file),
            background: Control::default(),
            inner: Mutex::new(Inner {
                settings,
                tools: Tools::default(),
                encoder: "",
                update: if updated {
                    UpdateState::new("updated", version)
                } else {
                    UpdateState::default()
                },
                available: None,
                #[cfg(windows)]
                pending: None,
                jobs: Vec::new(),
                pictures: Vec::new(),
                workers: Vec::new(),
                prepare: None,
                checking: None,
                closing: false,
                tools_stopped: false,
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
    let check = check::view(&backend);
    let inner = lock(&backend.inner);
    json!({
        "version":app.package_info().version.to_string(), "update":inner.update,
        "tools":inner.tools, "settings":inner.settings, "os":if cfg!(windows) { "windows" } else { "mac" },
        "jobs":inner.jobs.iter().map(|j| &j.view).collect::<Vec<_>>(), "targets":TARGETS,
        "pictures":inner.pictures.iter().map(|p| lock(&p.view).clone()).collect::<Vec<_>>(),
        "check":check, "voice":lock(&backend.voice).is_some()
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
    language: Language,
    target: String,
    quality: String,
}

#[tauri::command]
fn settings(app: tauri::State<'_, App>, body: Value) -> Reply<Settings> {
    let change: SettingsChange = serde_json::from_value(body).map_err(|_| Failure::failed())?;
    if !video_target(&change.target) || !valid_quality(&change.quality) {
        return Err(Failure::failed());
    }
    let mut inner = lock(&app.inner);
    let cfg = Settings {
        language: change.language,
        target: change.target,
        quality: change.quality,
        ..inner.settings.clone()
    };
    app.save(&mut inner, cfg)
}

#[tauri::command]
async fn choose_folder(app: AppHandle) -> Reply<Settings> {
    let handle = app.clone();
    let language = app.state::<App>().language();
    let picked = async_runtime::spawn_blocking(move || {
        handle
            .dialog()
            .file()
            .set_title(language.pick("Choose where to save", "选择保存位置"))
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
    let update = handle.updater()?.check().await?;
    let mut inner = lock(&backend.inner);
    inner.update = match &update {
        Some(found) => UpdateState::new("available", found.version.clone()),
        None => UpdateState::new("latest", ""),
    };
    inner.available = update;
    Ok(())
}

fn updating(inner: &Inner) -> bool {
    matches!(
        inner.update.state,
        "checking" | "downloading" | "installing"
    )
}

#[tauri::command]
fn check_update(app: AppHandle) -> Value {
    let backend = app.state::<App>();
    let mut inner = lock(&backend.inner);
    if !inner.closing && !updating(&inner) {
        inner.update = UpdateState::new("checking", "");
        let handle = app.clone();
        inner.checking = Some(async_runtime::spawn(async move {
            if let Err(e) = fetch_update(&handle).await {
                let backend = handle.state::<App>();
                backend.log(format!("update: {e}"));
                lock(&backend.inner).update = UpdateState::new("failed", "");
            }
        }));
    }
    json!({})
}

async fn download_update(handle: &AppHandle, update: tauri_plugin_updater::Update) -> Result<()> {
    let backend = handle.state::<App>();
    let mut received = 0u64;
    let bytes = update
        .download(
            |chunk, total| {
                received = received.saturating_add(chunk as u64);
                if let Some(total) = total.filter(|n| *n > 0) {
                    lock(&backend.inner).update.percent =
                        (received.saturating_mul(100) / total).min(100) as u32;
                }
            },
            || {},
        )
        .await?;
    lock(&backend.inner).update.state = "installing";
    fs::write(backend.data.join("updated"), &update.version)?;
    #[cfg(not(windows))]
    update.install(bytes)?;
    #[cfg(windows)]
    {
        lock(&backend.inner).pending = Some((update, bytes));
    }
    quit(handle.clone(), true);
    Ok(())
}

fn start_update(app: AppHandle) {
    let backend = app.state::<App>();
    let mut inner = lock(&backend.inner);
    if inner.closing || !matches!(inner.update.state, "available" | "retry") {
        return;
    }
    let Some(update) = inner.available.clone() else {
        return;
    };
    inner.update = UpdateState::new("downloading", update.version.clone());
    let handle = app.clone();
    inner.checking = Some(async_runtime::spawn(async move {
        let version = update.version.clone();
        if let Err(e) = download_update(&handle, update).await {
            let backend = handle.state::<App>();
            backend.log(format!("update: {e}"));
            let _ = remove_file(&backend.data.join("updated"));
            lock(&backend.inner).update = UpdateState::new("retry", version);
        }
    }));
}

#[tauri::command]
fn install_update(app: AppHandle) {
    start_update(app);
}

fn stop_all(backend: &App) {
    let inner = lock(&backend.inner);
    if inner.tools_stopped {
        return;
    }
    let jobs = inner.jobs.clone();
    let pictures = inner.pictures.clone();
    drop(inner);
    for job in jobs {
        job.control.stop(backend);
    }
    for picture in pictures {
        picture.control.stop(backend);
    }
    backend.background.stop(backend);
    codex::end_voice(backend);
    check::stop(backend);
    let codex = lock(&backend.codex).clone();
    if let Some(codex) = codex {
        codex.control.stop(backend);
    }
    let signing = lock(&backend.signing).clone();
    signing.stop(backend);
    lock(&backend.inner).tools_stopped = true;
}

fn quit(handle: AppHandle, restart: bool) {
    let backend = handle.state::<App>();
    let mut inner = lock(&backend.inner);
    if inner.closing {
        return;
    }
    inner.closing = true;
    let workers = std::mem::take(&mut inner.workers);
    let handles = [inner.prepare.take(), inner.checking.take()];
    drop(inner);
    std::thread::spawn(move || {
        let backend = handle.state::<App>();
        stop_all(&backend);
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
                }
            }
        }
        if restart {
            handle.request_restart();
        } else {
            handle.exit(0);
        }
    });
}

fn request_close(handle: &AppHandle) {
    let backend = handle.state::<App>();
    let working = check::working(&backend);
    let mut inner = lock(&backend.inner);
    if inner.closing || inner.confirming {
        return;
    }
    inner.confirming = true;
    let running = working || inner.running();
    let language = inner.settings.language;
    drop(inner);
    if running {
        let app = handle.clone();
        handle
            .dialog()
            .message(language.pick("Stop everything and quit?", "要停止所有任务并退出吗？"))
            .buttons(MessageDialogButtons::OkCancelCustom(
                language.pick("Yes", "停止并退出").into(),
                language.pick("No", "取消").into(),
            ))
            .show(move |yes| {
                if yes {
                    quit(app, false);
                } else {
                    lock(&app.state::<App>().inner).confirming = false;
                }
            });
    } else {
        quit(handle.clone(), false);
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
    let context = tauri::generate_context!();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("/usr/bin/defaults")
        .args(["write", &context.config().identifier, "NSAppSleepDisabled"])
        .args(["-bool", "YES"])
        .output();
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
            check_update,
            install_update,
            picture::pick_files,
            picture::load_picture,
            picture::media_info,
            picture::add_shot,
            picture::paste_shot,
            picture::save_thumbnail,
            picture::start_video,
            picture::upload_again,
            picture::stop_video,
            picture::open_video,
            ai::ai_state,
            ai::ai_usage,
            ai::ai_sign_in,
            ai::cancel_sign_in,
            ai::get_ai,
            ai::listen,
            ai::draw,
            check::check_open,
            check::check_again,
            check::check_say,
            check::check_part,
            check::check_choose,
            check::check_copy,
            check::check_undo,
            check::check_stop,
            check::voice_start,
            check::voice_tell,
            check::voice_stop,
            youtube::youtube_state,
            youtube::youtube_connect,
            youtube::youtube_sync,
            youtube::youtube_disconnect
        ])
        .setup(|app| {
            app.manage(App::load(app.handle()).map_err(|e| -> Box<dyn std::error::Error> { e })?);
            #[cfg(target_os = "macos")]
            {
                use tauri::menu::{MenuItem, MenuItemKind};
                let menu = app.menu().ok_or("Missing default menu")?;
                let Some(MenuItemKind::Submenu(submenu)) = menu.items()?.into_iter().next() else {
                    return Err("Missing app menu".into());
                };
                let Some(MenuItemKind::Predefined(quit)) = submenu.items()?.pop() else {
                    return Err("Missing Quit item".into());
                };
                let item = MenuItem::with_id(app, "quit", quit.text()?, true, Some("Cmd+Q"))?;
                submenu.remove(&quit)?;
                submenu.append(&item)?;
            }
            tools::start_prepare(app.handle());
            if lock(&app.state::<App>().inner).update.state == "updated" {
                focus_window(app.handle());
                #[cfg(target_os = "macos")]
                if let Some(bundle) = std::env::current_exe()?.ancestors().nth(3) {
                    let _ = std::process::Command::new("/usr/bin/open")
                        .arg(bundle)
                        .spawn();
                }
            } else {
                check_update(app.handle().clone());
            }
            Ok(())
        })
        .build(context);
    match app {
        Ok(app) => app.run(|handle, event| match event {
            #[cfg(target_os = "macos")]
            RunEvent::Reopen { .. } => focus_window(handle),
            #[cfg(target_os = "macos")]
            RunEvent::MenuEvent(event) if event.id() == "quit" => request_close(handle),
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
            RunEvent::Exit => {
                let backend = handle.state::<App>();
                lock(&backend.inner).closing = true;
                stop_all(&backend);
            }
            _ => {}
        }),
        Err(e) => eprintln!("{e}"),
    }
}
