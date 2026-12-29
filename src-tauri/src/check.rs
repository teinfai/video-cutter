use crate::ai::{self, check_song, fill, Song};
use crate::codex::{self, gone, stopped, Said, Thread};
use crate::film::{self, Part, Unfinished};
use crate::picture::{self, parse, ready, session_dir};
use crate::process::Control;
use crate::{lock, new_id, private_dir, remove_file, strings, App, Failure, Reply};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use std::{fs, io};
use tauri::{AppHandle, Manager};

const TEXT: &str = include_str!("check.txt");
const MARKS: [&str; 4] = ["SCENE", "WORDS", "IDEAS", "STEPS"];
const STAGES: [&str; 3] = ["look", "make", "qc"];
const KEPT: &str = "Stopped. The animation is kept as it was before the check.";

static WORK: Mutex<()> = Mutex::new(());
static LAST_SONG: Mutex<Option<(String, String)>> = Mutex::new(None);
static IDS: AtomicU32 = AtomicU32::new(1);

fn next_id() -> u32 {
    IDS.fetch_add(1, Ordering::Relaxed)
}

pub fn prompt(name: &str) -> &'static str {
    TEXT.split("=== ")
        .filter_map(|s| s.split_once('\n'))
        .find(|(n, _)| n.trim() == name)
        .map_or("", |(_, body)| body.trim())
}

pub fn text(value: &str) -> Value {
    json!({"type": "text", "text": value})
}

fn image(path: &Path) -> Value {
    json!({"type": "localImage", "path": path})
}

fn nonsense() -> Failure {
    Failure::new("ai_error", "The AI's answer didn't make sense. Try again.")
}

#[derive(Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Pick {
    pub model: String,
    pub effort: String,
    pub speed: String,
    wide: f64,
}

impl Pick {
    pub fn effort(&self) -> &str {
        if self.effort.is_empty() {
            "high"
        } else {
            &self.effort
        }
    }

    pub fn checked(mut self) -> Reply<Self> {
        if !ai::valid_pick(&self.model, &self.effort, &self.speed) {
            return Err(Failure::failed());
        }
        self.wide = self.wide.round().clamp(300.0, 1920.0);
        Ok(self)
    }
}

pub struct Sound {
    pub said: String,
    pub attachment: Option<Value>,
}

pub fn known(song: &Song) -> Option<String> {
    lock(&LAST_SONG)
        .as_ref()
        .filter(|(path, _)| *path == song.path)
        .map(|(_, said)| said.clone())
}

fn song_clip(app: &App, control: &Control, dir: &Path, song: &Song) -> crate::Result<Value> {
    let out = dir.join("song.mp3");
    let marker = dir.join("song.mp3.from");
    if !out.is_file() || !fs::read_to_string(&marker).is_ok_and(|s| s == song.path) {
        let args = strings(&[
            "-hide_banner",
            "-nostdin",
            "-y",
            "-ss",
            &(song.seconds / 2.0 - 30.0).max(0.0).to_string(),
            "-t",
            "60",
            "-i",
            &song.path,
            "-vn",
            "-map_metadata",
            "-1",
            "-ac",
            "1",
            "-b:a",
            "96k",
            &out.to_string_lossy(),
        ]);
        remove_file(&marker)?;
        remove_file(&out)?;
        app.run(control, None, "ffmpeg", &args, |_| Ok(()))?;
        fs::write(marker, &song.path)?;
    }
    Ok(json!({"type": "localAudio", "path": out}))
}

fn unheard() -> Failure {
    Failure::new("ai_error", "Codex couldn't listen to your song. Try again.")
}

pub fn listen_error(e: Failure) -> Failure {
    match e.code() {
        "stopped" | "ai_limit" | "ai_failed" | "no_ai" => e,
        _ => unheard(),
    }
}

pub fn sound(
    handle: &AppHandle,
    control: &Control,
    dir: &Path,
    song: &Song,
    model: &str,
    pick: &Pick,
) -> Reply<Sound> {
    if control.stopped() {
        return Err(stopped());
    }
    let app = handle.state::<App>();
    let audio = || {
        let clip = song_clip(&app, control, dir, song);
        if control.stopped() {
            return Err(stopped());
        }
        clip.map_err(|e| {
            app.log(e);
            unheard()
        })
    };
    if ai::hears(model) {
        return Ok(Sound {
            said: prompt("HEAR").to_owned(),
            attachment: Some(audio()?),
        });
    }
    let listener = ai::listener().ok_or_else(|| {
        Failure::new(
            "ai_error",
            "Your Codex has no model that can listen to a song.",
        )
    })?;
    if let Some(said) = known(song) {
        return Ok(Sound {
            said,
            attachment: None,
        });
    }
    let clip = audio()?;
    let thread = codex::thread(handle, dir, &listener).map_err(listen_error)?;
    let answers = codex::turn(
        &app,
        control,
        &thread,
        vec![text(prompt("LISTEN")), clip],
        &Pick {
            effort: "low".to_owned(),
            speed: pick.speed.clone(),
            ..Pick::default()
        },
        Some(Duration::from_secs(60)),
        |_| {},
    )
    .map_err(listen_error)?;
    let words = answers.last().map_or("", |s| s.trim());
    if words.is_empty() {
        return Err(unheard());
    }
    let said = prompt("HEARD").replace("<HEARD>", words);
    *lock(&LAST_SONG) = Some((song.path.clone(), said.clone()));
    Ok(Sound {
        said,
        attachment: None,
    })
}

#[derive(Clone, Default, PartialEq, Serialize)]
struct Words {
    file: String,
    title: String,
    description: String,
    tags: String,
    label: String,
    top: String,
    bottom: String,
    line: String,
    side: String,
}

impl Words {
    fn read(found: &Value) -> Self {
        let get = |key: &str, most: usize| -> String {
            found[key]
                .as_str()
                .unwrap_or("")
                .trim()
                .chars()
                .take(most)
                .collect()
        };
        let side = if found["side"] == "right" {
            "right"
        } else {
            "left"
        };
        Self {
            file: get("file", 200),
            title: get("title", 100),
            description: get("description", 5000),
            tags: get("tags", 500),
            label: get("label", 200),
            top: get("top", 200),
            bottom: get("bottom", 200),
            line: get("line", 200),
            side: side.into(),
        }
    }
}

#[derive(Clone)]
struct Take {
    n: u32,
    name: String,
    zh: String,
    parts: Vec<Part>,
    clip: PathBuf,
    folder: PathBuf,
    off: Vec<String>,
    phase: &'static str,
}

impl Take {
    fn part(&self, id: &str) -> Option<&Part> {
        self.parts.get(id.strip_prefix('p')?.parse::<usize>().ok()?)
    }
    fn rename(&mut self, title: &str, zh: &str) {
        if !title.is_empty() {
            self.name = title.into();
            self.zh = zh.into();
        }
    }
    fn label(&self) -> String {
        format!("{} · {}", self.n, self.name)
    }
    fn tag(&self) -> Value {
        json!({"n": self.n, "name": self.name, "zh": self.zh})
    }
    fn new(n: u32, title: &str, zh: &str) -> Self {
        let mut take = Self {
            n,
            name: format!("Animation {n}"),
            zh: format!("动画 {n}"),
            parts: Vec::new(),
            clip: PathBuf::new(),
            folder: PathBuf::new(),
            off: Vec::new(),
            phase: "ready",
        };
        take.rename(title, zh);
        take
    }
}

#[derive(Clone, Deserialize, Serialize)]
struct Step {
    name: String,
    #[serde(default)]
    zh: String,
    state: String,
    #[serde(default)]
    fault: bool,
}

impl Step {
    fn read(value: Value) -> Option<Self> {
        let mut step: Self = serde_json::from_value(value).ok()?;
        if !matches!(step.state.as_str(), "done" | "now" | "next") || step.name.trim().is_empty() {
            return None;
        }
        let short = |s: &str| {
            s.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(80)
                .collect()
        };
        step.name = short(&step.name);
        step.zh = short(&step.zh);
        if step.zh.is_empty() {
            step.zh.clone_from(&step.name);
        }
        Some(step)
    }
}

#[derive(Clone, Default, Serialize)]
struct Message {
    id: u32,
    user: bool,
    notice: bool,
    writing: bool,
    changed: bool,
    undone: bool,
    subject: Value,
    text: String,
    steps: Vec<Step>,
    shots: Vec<PathBuf>,
    tags: Vec<Value>,
    #[serde(skip)]
    worker: Option<u32>,
}

impl Message {
    fn present(&self) -> Option<&Step> {
        self.steps
            .iter()
            .find(|step| self.writing && step.state == "now")
    }
}

#[derive(Clone, Default)]
struct Snapshot {
    takes: Vec<Take>,
    chosen: u32,
    words: Words,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Look,
    Several,
    Chat,
    Part,
}

struct Job {
    control: Arc<Control>,
    kind: Kind,
    mark: u32,
    before: Snapshot,
    reply: Option<u32>,
    pending: Option<(Take, Option<Words>)>,
    since: Instant,
    stages: &'static [&'static str],
    stage: usize,
    started: Instant,
    failed: bool,
    key: String,
    times: HashMap<String, HashMap<String, u64>>,
}

impl Job {
    fn left(&self) -> Option<u64> {
        let times = self.times.get(&self.key)?;
        let (current, later) = self.stages.get(self.stage..)?.split_first()?;
        let left = times
            .get(*current)?
            .saturating_sub(self.started.elapsed().as_secs());
        later
            .iter()
            .try_fold(left, |sum, stage| sum.checked_add(*times.get(*stage)?))
    }

    fn advance(&mut self, app: &App) {
        let Some(stage) = self.stages.get(self.stage) else {
            return;
        };
        let seconds = self.started.elapsed().as_secs();
        self.started = Instant::now();
        self.stage += 1;
        if self.key.is_empty() || self.failed {
            return;
        }
        self.times
            .entry(self.key.clone())
            .or_default()
            .insert(stage.to_string(), seconds);
        let save = || -> crate::Result<()> {
            let (tmp, mut file) = crate::TempFile::create(&app.data, "times")?;
            serde_json::to_writer(&mut file, &self.times)?;
            file.flush()?;
            drop(file);
            fs::rename(&tmp.0, app.data.join("times.json"))?;
            Ok(())
        };
        if let Err(e) = save() {
            app.log(e);
        }
    }
}

#[derive(Clone)]
struct Conversation {
    thread: Thread,
    picked: String,
}

#[derive(Default)]
struct State {
    phase: &'static str,
    percent: Option<u32>,
    messages: Vec<Message>,
    takes: Vec<Take>,
    chosen: u32,
    next: u32,
    words: Words,
    history: Vec<Snapshot>,
    error: Option<Value>,
    conversation: Option<Conversation>,
    job: Option<Job>,
    painting: HashSet<String>,
}

impl State {
    fn batch_progress(&mut self, app: &App, failed: bool) {
        let Some(job) = &mut self.job else { return };
        job.failed |= failed;
        if self.phase == "make" && !self.takes.iter().any(|t| t.phase == "making") {
            self.phase = "qc";
            job.advance(app);
        }
        if self.takes.iter().all(|t| t.phase == "ready") {
            job.advance(app);
        }
    }

    fn chat(&self, mark: u32) -> String {
        let mut chat: Vec<String> = self
            .messages
            .iter()
            .rev()
            .filter(|m| m.id <= mark && !m.text.is_empty())
            .take(10)
            .map(|m| {
                let who = if m.user {
                    "User"
                } else if m.notice {
                    "App"
                } else {
                    "You"
                };
                format!("{who}: {}", m.text)
            })
            .collect();
        chat.reverse();
        chat.join("\n")
    }

    fn seen(&self, song: &Song) -> String {
        let list = self
            .takes
            .iter()
            .map(|t| {
                let chosen = if t.n == self.chosen { " Chosen." } else { "" };
                let parts = t
                    .parts
                    .iter()
                    .map(|part| {
                        if t.off.contains(&part.name) {
                            format!("{} (off)", part.name)
                        } else {
                            part.name.clone()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{} {}.{chosen} Parts: {parts}", t.label(), t.zh)
            })
            .collect::<Vec<_>>()
            .join("\n");
        fill(prompt("SEEN"), song)
            .replace("<LIST>", if list.is_empty() { "None yet." } else { &list })
            .replace("<LAST 10 MESSAGES>", &self.chat(u32::MAX))
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            takes: self.takes.clone(),
            chosen: self.chosen,
            words: self.words.clone(),
        }
    }

    fn chosen(&self) -> Option<&Take> {
        self.takes.iter().find(|t| t.n == self.chosen)
    }

    fn add(&mut self, mut message: Message) -> u32 {
        message.id = next_id();
        let id = message.id;
        self.messages.push(message);
        id
    }

    fn note(&mut self, text: impl Into<String>) -> u32 {
        self.add(Message {
            notice: true,
            text: text.into(),
            ..Message::default()
        })
    }

    fn named_note(&mut self, pattern: &str, name: &str, zh: &str) -> u32 {
        self.add(Message {
            notice: true,
            text: pattern.replacen("{}", name, 1),
            subject: json!({"pattern": pattern, "name": name, "zh": zh}),
            ..Message::default()
        })
    }

    fn message(&mut self, id: Option<u32>) -> Option<&mut Message> {
        self.messages.iter_mut().find(|m| Some(m.id) == id)
    }

    fn commit(&mut self, message: Option<u32>, apply: impl FnOnce(&mut Self)) {
        if !self.takes.is_empty() {
            let before = self.snapshot();
            self.history.push(before);
            if let Some(m) = self.message(message) {
                m.changed = true;
            }
        }
        apply(self);
    }

    fn settle(&mut self) {
        for m in &mut self.messages {
            if m.writing {
                m.writing = false;
            }
        }
        self.messages
            .retain(|m| m.user || m.notice || !m.text.is_empty() || !m.steps.is_empty());
    }

    fn keep(&mut self, job: &Job) -> bool {
        let old = |t: &Take| job.before.takes.iter().any(|b| b.n == t.n);
        self.takes
            .retain(|t| old(t) || !t.clip.as_os_str().is_empty());
        self.messages.retain(|m| {
            m.id <= job.mark
                || !m.steps.is_empty()
                || m.worker.is_none_or(|n| self.takes.iter().any(|t| t.n == n))
        });
        for take in &mut self.takes {
            take.phase = "ready";
        }
        if self.takes.iter().all(old) {
            self.takes = job.before.takes.clone();
            self.chosen = job.before.chosen;
            return false;
        }
        self.history.push(job.before.clone());
        if let Some(m) = self.message(job.reply) {
            m.changed = true;
        }
        true
    }

    fn add_animation(&mut self, message: Option<u32>, take: Take, words: Option<Words>) {
        self.commit(message, |s| {
            if let Some(words) = words {
                s.words = words;
            }
            s.takes.retain(|t| t.n == s.chosen);
            s.chosen = take.n;
            s.next = take.n;
            s.takes.push(take);
        });
    }

    fn stop(&mut self) -> Option<Arc<Control>> {
        let job = self.job.take()?;
        self.conversation = None;
        self.painting.clear();
        self.settle();
        let ready = match job.kind {
            Kind::Look => {
                if let Some((take, words)) = job.pending {
                    self.add_animation(job.reply, take, words);
                    self.note(KEPT);
                    true
                } else {
                    self.messages
                        .retain(|m| m.id <= job.mark || !m.steps.is_empty());
                    false
                }
            }
            Kind::Several => {
                let checking = self.takes.iter().any(|t| t.phase == "checking");
                let kept = self.keep(&job);
                if checking {
                    self.note(KEPT);
                } else if !kept {
                    self.messages
                        .retain(|m| m.id <= job.mark || !m.steps.is_empty());
                }
                kept
            }
            Kind::Chat | Kind::Part => {
                self.note(if self.phase == "preview" {
                    "Stopped. Nothing changed."
                } else {
                    "Stopped."
                });
                !self.takes.is_empty()
            }
        };
        self.phase = if ready { "ready" } else { "stopped" };
        self.percent = None;
        Some(job.control)
    }
}

pub struct Check {
    session: String,
    dir: PathBuf,
    song: Song,
    state: Mutex<State>,
}

fn visible(mut raw: &str, done: bool) -> (String, Option<Vec<Step>>) {
    let mut reply = String::new();
    let mut steps = None;
    let mut hidden = false;
    while let Some(line) = raw.split_inclusive('\n').next() {
        raw = &raw[line.len()..];
        let word = line.trim();
        if word == "STEPS" {
            hidden = false;
            raw = raw.trim_start();
            let mut stream = serde_json::Deserializer::from_str(raw).into_iter::<Value>();
            match stream.next() {
                Some(Ok(value)) => {
                    raw = raw[stream.byte_offset()..].trim_start_matches(['\r', '\n']);
                    if let Value::Array(list) = value {
                        let empty = list.is_empty();
                        let found: Vec<_> = list.into_iter().filter_map(Step::read).collect();
                        if empty || !found.is_empty() {
                            steps = Some(found);
                        }
                    }
                }
                Some(Err(e)) if e.is_eof() => break,
                _ => {
                    let array = raw.starts_with('[');
                    for part in raw.split_inclusive('\n') {
                        if MARKS.contains(&part.trim()) {
                            break;
                        }
                        raw = &raw[part.len()..];
                        if !array || part.trim_end().ends_with(']') {
                            break;
                        }
                    }
                }
            }
        } else if MARKS.contains(&word) {
            hidden = true;
        } else if !hidden && (done || !raw.is_empty() || !MARKS.iter().any(|m| m.starts_with(word)))
        {
            reply.push_str(line);
        }
    }
    let reply = reply.trim();
    if reply == "READY" || !done && "READY".starts_with(reply) {
        return (String::new(), steps);
    }
    (reply.into(), steps)
}

fn block<'a>(raw: &'a str, mark: &str) -> Option<&'a str> {
    let mut start = None;
    let mut at = 0;
    for line in raw.split_inclusive('\n') {
        let word = line.trim();
        if start.is_some() && MARKS.contains(&word) {
            return start.map(|s| &raw[s..at]);
        }
        at += line.len();
        if word == mark {
            start = Some(at);
        }
    }
    start.map(|s| &raw[s..])
}

fn read_json(piece: &str, open: char) -> Result<Value, String> {
    let start = piece.find(open).ok_or("there is no JSON after the line")?;
    serde_json::Deserializer::from_str(&piece[start..])
        .into_iter::<Value>()
        .next()
        .ok_or("there is no JSON after the line")?
        .map_err(|e| e.to_string())
}

fn one_line(value: &Value) -> String {
    let raw = match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    };
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Default)]
struct Thought {
    message: Option<u32>,
    take: Option<Take>,
    words: Option<Words>,
}

struct Talk {
    app: AppHandle,
    check: Arc<Check>,
    control: Arc<Control>,
    pick: Pick,
    conversation: Option<Conversation>,
    worker: Option<u32>,
}

impl Talk {
    fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> Reply<R> {
        let mut state = lock(&self.check.state);
        let current = state
            .job
            .as_ref()
            .is_some_and(|j| Arc::ptr_eq(&j.control, &self.control));
        if current && !self.control.stopped() {
            Ok(f(&mut state))
        } else {
            Err(stopped())
        }
    }

    fn picture(&self) -> PathBuf {
        self.check.dir.join("picture.png")
    }

    fn make_dir(&self) -> PathBuf {
        self.check.dir.join("make")
    }

    fn folder(&self, n: u32) -> PathBuf {
        self.make_dir().join(n.to_string())
    }

    fn lay_out(&self) -> Reply<()> {
        let (takes, next) = self.with(|s| (s.takes.clone(), s.next + 1))?;
        let dir = self.make_dir();
        let prepare = || -> io::Result<()> {
            private_dir(&dir)?;
            if !dir.symlink_metadata()?.is_dir() {
                return Err(io::Error::other("invalid work folder"));
            }
            for entry in fs::read_dir(&dir)? {
                let entry = entry?;
                if entry.file_type()?.is_dir() {
                    fs::remove_dir_all(entry.path())?;
                } else {
                    fs::remove_file(entry.path())?;
                }
            }
            private_dir(&self.check.dir.join("kept"))?;
            if takes.is_empty() {
                fs::create_dir(self.folder(next))?;
            }
            for take in takes {
                if self.control.stopped() {
                    break;
                }
                film::copy(&take.folder, &self.folder(take.n))?;
            }
            Ok(())
        };
        prepare().map_err(|e| self.app.state::<App>().fail(e))?;
        self.with(|_| ())
    }

    fn phase(&self, phase: &'static str) -> Reply<()> {
        if self.worker.is_some() {
            return Ok(());
        }
        self.with(|s| {
            s.phase = phase;
            s.percent = None;
        })
    }

    fn beginning(&self, sound: Option<&Sound>, first: bool) -> Reply<String> {
        let app = self.app.state::<App>();
        let wide = self.pick.wide as u32;
        let copies = if self.worker.is_some() {
            2
        } else {
            film::COPIES
        };
        let dir = self.make_dir();
        let args = film::command(&self.check.dir.join("run.js"), &dir.join("NUMBER"));
        let command = std::iter::once(app.bin("deno").to_string_lossy().into_owned())
            .chain(args)
            .map(|arg| format!("\"{arg}\""))
            .collect::<Vec<_>>()
            .join(" ");
        let mut base = fill(prompt("BASE"), &self.check.song)
            .replace("<LANGUAGE>", app.language().name())
            .replace("<SOUND>", sound.map_or("", |s| &s.said))
            .replace("<PICTURE>", &self.picture().to_string_lossy())
            .replace("<FOLDER>", &dir.to_string_lossy())
            .replace("<COPIES>", &copies.to_string())
            .replace("<COMMAND>", &command)
            .replace("<FFMPEG>", &app.bin("ffmpeg").to_string_lossy())
            .replace("<WIDE>", &wide.to_string())
            .replace("<TEN>", &((wide * 10 + 960) / 1920).to_string());
        if !first {
            let chat = self.with(|s| s.chat(s.job.as_ref().map_or(0, |j| j.mark)))?;
            base.push_str("\n\n");
            base.push_str(&prompt("BACK").replace("<LAST 10 MESSAGES>", &chat));
        }
        Ok(base)
    }

    fn now(&self, checking: Option<&Take>) -> Reply<Value> {
        let language = self.app.state::<App>().language();
        self.with(|s| {
            let mut list = Vec::new();
            for t in s.takes.iter().chain(checking) {
                let mut line = format!(
                    "Number {}, \"{}\" {}, preview {}.",
                    t.n,
                    t.name,
                    t.zh,
                    t.clip.display()
                );
                if t.n == s.chosen || (s.takes.is_empty() && checking.is_some()) {
                    line.push_str(" Chosen.");
                }
                if !t.off.is_empty() {
                    line.push_str(&format!(" Switched off by the user: {}.", t.off.join(", ")));
                }
                list.push(line);
            }
            if list.is_empty() {
                list.push(format!(
                    "None. The first one is number {}; its folder is empty.",
                    s.next + 1
                ));
            }
            text(
                &prompt("NOW")
                    .replace("<LANGUAGE>", language.name())
                    .replace("<LIST>", &list.join("\n"))
                    .replace("<WORDS>", &json!(s.words).to_string()),
            )
        })
    }

    fn ask(
        &mut self,
        mut items: Vec<Value>,
        kind: &str,
        checking: Option<&Take>,
        message: &mut Option<u32>,
    ) -> Reply<String> {
        let app = self.app.state::<App>();
        if self.control.stopped() {
            return Err(stopped());
        }
        if self.worker.is_none() && !matches!(kind, "FIRST" | "START") {
            items.insert(0, self.now(checking)?);
        }
        let kept = self
            .conversation
            .clone()
            .filter(|c| c.thread.codex.open() && c.picked == self.pick.model);
        let conversation = match kept {
            Some(conversation) => conversation,
            None => {
                let dir = self
                    .worker
                    .map_or_else(|| self.make_dir(), |n| self.folder(n));
                let thread = codex::thread(&self.app, &dir, &self.pick.model)?;
                let conversation = Conversation {
                    thread,
                    picked: self.pick.model.clone(),
                };
                let sound = if self.worker.is_none() {
                    let sound = match sound(
                        &self.app,
                        &self.control,
                        &self.check.dir,
                        &self.check.song,
                        &conversation.thread.model,
                        &self.pick,
                    ) {
                        Ok(sound) => Some(sound),
                        Err(e) if e.code() == "ai_error" => {
                            self.with(|s| s.note(e.message))?;
                            None
                        }
                        Err(e) => return Err(e),
                    };
                    self.with(|s| s.conversation = Some(conversation.clone()))?;
                    sound
                } else {
                    None
                };
                let mut intro = vec![
                    text(&self.beginning(sound.as_ref(), kind == "FIRST")?),
                    image(&self.picture()),
                ];
                intro.extend(sound.and_then(|s| s.attachment));
                intro.append(&mut items);
                items = intro;
                conversation
            }
        };
        if kind != "CHAT" {
            let last = self.with(|s| {
                s.messages
                    .iter()
                    .rfind(|m| m.user && !m.text.is_empty())
                    .map(|m| m.text.chars().take(300).collect::<String>())
            })?;
            items.push(text(&match last {
                Some(last) => prompt("ANSWER").replace("<LAST>", &json!(last).to_string()),
                None => prompt("SPEAK").replace("<LANGUAGE>", app.language().name()),
            }));
        }
        self.conversation = Some(conversation.clone());
        let model = &conversation.thread.model;
        self.with(|s| {
            if let Some(job) = &mut s.job {
                let key = format!("{model}/{}/{}", self.pick.effort(), self.pick.speed);
                if model.is_empty() || self.worker.is_some() && job.key != key {
                    job.key.clear();
                } else {
                    job.key = key;
                }
            }
        })?;
        let mut show = |raw: &str, writing: bool| {
            let (reply, steps) = visible(raw, !writing);
            if reply.is_empty() && steps.is_none() && (writing || message.is_none()) {
                return Ok(());
            }
            self.with(|s| {
                let id = *message.get_or_insert_with(|| {
                    let tags = s
                        .takes
                        .iter()
                        .filter(|t| Some(t.n) == self.worker)
                        .map(Take::tag)
                        .collect();
                    s.add(Message {
                        tags,
                        worker: self.worker,
                        ..Message::default()
                    })
                });
                if let Some(m) = s.message(Some(id)) {
                    m.writing = writing;
                    if let Some(steps) = steps {
                        m.steps = steps;
                    }
                    if !writing {
                        for step in m.steps.iter_mut().filter(|step| !step.fault) {
                            step.state = "done".into();
                        }
                    }
                    if !reply.is_empty() {
                        m.text = reply;
                    }
                }
            })
        };
        let said = codex::turn(
            &app,
            &self.control,
            &conversation.thread,
            items,
            &self.pick,
            None,
            |said| match said {
                Said::Text(raw) => {
                    let _ = show(raw, true);
                }
                Said::Painting => {
                    let _ = self.with(|s| s.painting.insert(conversation.thread.id.clone()));
                }
                Said::Painted => {
                    lock(&self.check.state)
                        .painting
                        .remove(&conversation.thread.id);
                }
            },
        );
        lock(&self.check.state)
            .painting
            .remove(&conversation.thread.id);
        let raw = said?.join("\n");
        show(&raw, false)?;
        Ok(raw)
    }

    fn draw(&self, take: &mut Take) -> Result<(), Unfinished> {
        let app = self.app.state::<App>();
        let encoder = lock(&app.inner).encoder;
        if self.worker.is_none() {
            self.with(|s| {
                s.phase = "preview";
                s.percent = Some(0);
            })
            .map_err(|_| Unfinished::Failed)?;
        }
        let out = self.check.dir.join(format!("clip-{}.mp4", new_id()));
        let parts = film::film(
            &app,
            &self.control,
            &self.check.dir.join("run.js"),
            &take.folder,
            &take.off,
            encoder,
            &out,
            true,
            |percent| {
                if self.worker.is_none() {
                    let _ = self.with(|s| s.percent = Some(percent));
                }
            },
        );
        if parts.is_err() {
            let _ = remove_file(&out);
        }
        take.parts = parts?;
        take.off
            .retain(|name| take.parts.iter().any(|p| &p.name == name));
        take.clip = out;
        Ok(())
    }

    fn preview_error(&self) -> Failure {
        if self.control.stopped() {
            stopped()
        } else {
            Failure::new("ai_error", "The preview couldn't be made. Try again.")
        }
    }

    fn save_preview(&self, take: &mut Take) -> Result<(), Unfinished> {
        let source = self.folder(take.n);
        if !source.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Err(Unfinished::Fault(format!(
                "number {} has no folder",
                take.n
            )));
        }
        take.folder = self.check.dir.join("kept").join(new_id());
        let result = film::copy(&source, &take.folder)
            .map_err(|e| {
                self.app.state::<App>().log(e);
                Unfinished::Failed
            })
            .and_then(|()| self.draw(take));
        if result.is_err() {
            let _ = crate::remove_dir(&take.folder);
        }
        result
    }

    fn think(
        &mut self,
        kind: &str,
        mut items: Vec<Value>,
        target: &Take,
        message: Option<u32>,
    ) -> Reply<Thought> {
        let mut thought = Thought {
            message,
            ..Thought::default()
        };
        let mut need_scene = matches!(kind, "START" | "MAKE" | "AGAIN");
        let mut need_words = false;
        let phase = self.with(|s| s.phase)?;
        let mut error = nonsense();
        for attempt in 0..3 {
            self.phase(phase)?;
            let asked = self.ask(
                items,
                if attempt == 0 { kind } else { "BAD" },
                (kind == "SEE").then_some(target),
                &mut thought.message,
            );
            let raw = match asked {
                Ok(raw) => raw,
                Err(e) => {
                    error = e;
                    break;
                }
            };
            let mut why = Vec::new();
            if let Some(piece) = block(&raw, "WORDS") {
                match read_json(piece, '{') {
                    Ok(value)
                        if ["label", "top", "bottom", "line"].iter().any(|k| {
                            value[*k].as_str().is_some_and(|s| {
                                s.chars().any(|c| c > '\u{024f}' && c.is_alphabetic())
                            })
                        }) =>
                    {
                        need_words = true;
                        why.push("the thumbnail text has to be English".into());
                    }
                    Ok(value) => {
                        thought.words = Some(Words::read(&value));
                        need_words = false;
                    }
                    Err(e) => {
                        need_words = true;
                        why.push(format!("the WORDS JSON cannot be read ({e})"));
                    }
                }
            } else if need_words {
                why.push("there is no WORDS".into());
            }
            if let Some(piece) = block(&raw, "SCENE").filter(|_| kind != "FIRST") {
                need_scene = true;
                let read = read_json(piece, '{').and_then(|value| {
                    let number = value
                        .get("number")
                        .filter(|n| kind == "CHAT" && n.as_u64() != Some(u64::from(target.n)));
                    let mut take = if let Some(n) = number {
                        lock(&self.check.state)
                            .takes
                            .iter()
                            .find(|t| Some(u64::from(t.n)) == n.as_u64())
                            .cloned()
                            .ok_or_else(|| format!("there is no number {n}"))?
                    } else {
                        target.clone()
                    };
                    take.rename(&one_line(&value["title"]), &one_line(&value["zh"]));
                    Ok(take)
                });
                match read {
                    Ok(take) => thought.take = Some(take),
                    Err(e) => {
                        thought.take = None;
                        why.push(format!("the SCENE JSON cannot be read ({e})"));
                    }
                }
            } else if need_scene && thought.take.is_none() {
                why.push("there is no SCENE".into());
            }
            if raw.trim().is_empty() && kind != "FIRST" && why.is_empty() {
                why.push("the reply is empty".into());
            }
            if why.is_empty() {
                let Some(take) = &mut thought.take else {
                    return Ok(thought);
                };
                match self.save_preview(take) {
                    Ok(()) => return Ok(thought),
                    Err(Unfinished::Fault(reason)) => {
                        thought.take = None;
                        why.push(reason);
                    }
                    Err(Unfinished::Failed) => {
                        error = self.preview_error();
                        break;
                    }
                }
            }
            items = vec![text(&prompt("BAD").replace("<WHY>", &why.join("; ")))];
        }
        if let Some(words) = thought.words.filter(|_| self.worker.is_none()) {
            self.with(|s| s.commit(thought.message, |s| s.words = words))?;
        }
        Err(error)
    }

    fn animate(&mut self) -> Reply<()> {
        let (current, n, first) =
            self.with(|s| (s.chosen().cloned(), s.next + 1, s.words == Words::default()))?;
        let mut take = Take::new(n, "", "");
        let (kind, old) = if let Some(old) = &current {
            film::copy(&old.folder, &self.folder(n))
                .map_err(|e| self.app.state::<App>().fail(e))?;
            take.off = old.off.clone();
            ("AGAIN", old.n)
        } else {
            if first {
                let thought = self.think("FIRST", vec![text(prompt("FIRST"))], &take, None)?;
                self.with(|s| {
                    if let Some(words) = thought.words {
                        s.words = words;
                    }
                    if let Some(job) = &mut s.job {
                        job.advance(&self.app.state::<App>());
                    }
                })?;
            }
            ("START", 0)
        };
        self.phase("make")?;
        let mut items = vec![text(
            &prompt(kind)
                .replace("<OLD>", &old.to_string())
                .replace("<NUMBER>", &n.to_string())
                .replace("<FOLDER>", &self.make_dir().to_string_lossy()),
        )];
        if current.is_some() {
            items.push(image(&self.picture()));
        }
        let thought = self.think(kind, items, &take, None)?;
        let mut take = thought.take.ok_or_else(nonsense)?;
        let mut words = thought.words;
        self.with(|s| {
            s.phase = "qc";
            s.percent = None;
            if let Some(job) = &mut s.job {
                job.advance(&self.app.state::<App>());
                job.pending = Some((take.clone(), words.clone()));
                job.reply = thought.message;
            }
        })?;
        let checked = self.see(&mut take, &mut words, None);
        self.with(|s| {
            if let Some(job) = &mut s.job {
                job.pending = None;
                job.reply = None;
                if checked.is_ok() {
                    job.advance(&self.app.state::<App>());
                }
            }
            if let Err(e) = checked {
                s.settle();
                s.conversation = None;
                s.note(format!("Codex could not check the result. {e}"));
            }
            s.add_animation(thought.message, take, words);
        })
    }

    fn see(
        &mut self,
        take: &mut Take,
        words: &mut Option<Words>,
        message: Option<u32>,
    ) -> Reply<()> {
        let see = prompt("SEE")
            .replace("<NUMBER>", &take.n.to_string())
            .replace("<CLIP>", &take.clip.to_string_lossy());
        let checked = self.think("SEE", vec![text(&see)], take, message)?;
        if checked.words.is_some() {
            *words = checked.words;
        }
        if let Some(fixed) = checked.take {
            *take = fixed;
        }
        Ok(())
    }

    fn several(&mut self, count: usize) -> Reply<()> {
        let (current, count) = match self.with(|s| s.chosen().cloned())? {
            Some(current) => (current, count),
            None => {
                self.animate()?;
                let first = self
                    .with(|s| {
                        let before = s.snapshot();
                        if let Some(job) = &mut s.job {
                            job.before = before;
                            job.mark = next_id();
                        }
                        s.chosen().cloned()
                    })?
                    .ok_or_else(nonsense)?;
                (first, count - 1)
            }
        };
        self.with(|s| {
            s.phase = "make";
            s.percent = None;
            if let Some(job) = &mut s.job {
                job.kind = Kind::Several;
                job.stages = &STAGES[1..];
                job.stage = 0;
                job.started = Instant::now();
            }
        })?;
        let mut message = None;
        let mut items = vec![
            text(
                &prompt("IDEAS")
                    .replace("<N>", &count.to_string())
                    .replace("<OLD>", &current.n.to_string()),
            ),
            image(&self.picture()),
        ];
        let mut ideas = Vec::new();
        for attempt in 0..3 {
            let raw = self.ask(
                items,
                if attempt == 0 { "IDEAS" } else { "BAD" },
                None,
                &mut message,
            )?;
            self.with(|s| {
                if let Some(job) = &mut s.job {
                    job.reply = job.reply.or(message);
                }
            })?;
            let read = block(&raw, "IDEAS")
                .ok_or_else(|| "there are no IDEAS".to_owned())
                .and_then(|piece| read_json(piece, '['));
            let why = match read {
                Ok(found) => {
                    let found = found
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|i| {
                            (
                                one_line(&i["name"]),
                                one_line(&i["zh"]),
                                one_line(&i["idea"]),
                            )
                        })
                        .filter(|i| !i.0.is_empty() && !i.2.is_empty())
                        .take(count);
                    for idea in found {
                        if !ideas.contains(&idea) {
                            ideas.push(idea);
                            if ideas.len() == count {
                                break;
                            }
                        }
                    }
                    format!("{} of the {count} ideas are missing", count - ideas.len())
                }
                Err(e) => format!("the IDEAS JSON cannot be read ({e})"),
            };
            if ideas.len() == count {
                break;
            }
            items = vec![text(&prompt("BAD").replace("<WHY>", &why))];
        }
        ideas.resize_with(count, || {
            (
                String::new(),
                String::new(),
                "Your own, clearly different from the others".into(),
            )
        });
        let all = json!(ideas
            .iter()
            .map(|i| json!({"name": i.0, "zh": i.1, "idea": i.2}))
            .collect::<Vec<_>>())
        .to_string();
        let takes = self.with(|s| {
            let takes: Vec<Take> = ideas
                .iter()
                .map(|idea| {
                    s.next += 1;
                    let mut take = Take::new(s.next, &idea.0, &idea.1);
                    take.phase = "making";
                    take.off = current.off.clone();
                    take
                })
                .collect();
            s.takes = std::iter::once(current.clone())
                .chain(takes.iter().cloned())
                .collect();
            s.phase = "make";
            s.percent = Some(0);
            takes
        })?;
        let total = takes.len();
        let done = AtomicU32::new(0);
        let fatal = Mutex::new(None);
        thread::scope(|scope| {
            for (take, idea) in takes.into_iter().zip(&ideas) {
                let make = prompt("MAKE")
                    .replace("<N>", &total.to_string())
                    .replace("<IDEAS>", &all)
                    .replace("<NUMBER>", &take.n.to_string())
                    .replace("<FOLDER>", &self.make_dir().to_string_lossy())
                    .replace("<OLD>", &current.n.to_string())
                    .replace("<CLIP>", &current.clip.to_string_lossy())
                    .replace("<NAME>", &idea.0)
                    .replace("<IDEA>", &idea.2);
                let mut talk = Talk {
                    app: self.app.clone(),
                    check: self.check.clone(),
                    control: self.control.clone(),
                    pick: self.pick.clone(),
                    conversation: None,
                    worker: Some(take.n),
                };
                let from = &current.folder;
                let (done, fatal) = (&done, &fatal);
                scope.spawn(move || {
                    let n = take.n;
                    let ends = |e: &Failure| {
                        matches!(e.code(), "ai_limit" | "ai_failed" | "no_ai" | "stopped")
                            || e.message == gone().message
                    };
                    let result = talk.make(&take, &make, from).or_else(|e| {
                        if ends(&e) {
                            return Err(e);
                        }
                        talk.with(|s| s.messages.retain(|m| m.worker != Some(n)))?;
                        talk.conversation = None;
                        crate::remove_dir(&talk.folder(n))
                            .map_err(|e| talk.app.state::<App>().fail(e))?;
                        talk.make(&take, &make, from)
                    });
                    if let Err(e) = result {
                        let ends = ends(&e);
                        if ends {
                            lock(fatal).get_or_insert(e);
                        }
                        let _ = talk.with(|s| {
                            s.takes
                                .retain(|t| t.n != n || !t.clip.as_os_str().is_empty());
                            s.messages.retain(|m| m.worker != Some(n));
                            s.batch_progress(&talk.app.state::<App>(), true);
                            if !ends {
                                s.named_note("Couldn't make {}.", &take.name, &take.zh);
                            }
                        });
                    }
                    let _ = talk.with(|s| {
                        let finished = done.fetch_add(1, Ordering::Relaxed) + 1;
                        s.percent = Some(finished * 100 / total as u32);
                    });
                });
            }
        });
        let fatal = lock(&fatal).take();
        fatal.map_or(Ok(()), Err)
    }

    fn make(&mut self, take: &Take, make: &str, from: &Path) -> Reply<()> {
        film::copy(from, &self.folder(take.n)).map_err(|e| self.app.state::<App>().fail(e))?;
        let thought = self.think("MAKE", vec![text(make)], take, None)?;
        let mut take = thought.take.ok_or_else(nonsense)?;
        take.phase = "checking";
        self.replace(&take, false)?;
        let checked = self.see(&mut take, &mut None, thought.message);
        let failed = checked.is_err();
        if let Err(e) = checked {
            if self.control.stopped() {
                return Err(e);
            }
            self.with(|s| {
                s.named_note(
                    &format!("Codex could not check {{}}. {e}"),
                    &take.name,
                    &take.zh,
                )
            })?;
        }
        take.phase = "ready";
        self.replace(&take, failed)
    }

    fn replace(&self, take: &Take, failed: bool) -> Reply<()> {
        self.with(|s| {
            if let Some(old) = s.takes.iter_mut().find(|t| t.n == take.n) {
                *old = take.clone();
            }
            if let Some(m) = s.messages.iter_mut().find(|m| m.worker == Some(take.n)) {
                m.tags = vec![take.tag()];
                m.writing = false;
            }
            s.batch_progress(&self.app.state::<App>(), failed);
        })
    }

    fn chat(&mut self, items: Vec<Value>, message: Option<u32>) -> Reply<()> {
        let target = self.with(|s| {
            s.chosen()
                .cloned()
                .unwrap_or_else(|| Take::new(s.next + 1, "", ""))
        })?;
        let thought = self.think("CHAT", items, &target, message)?;
        if thought.take.is_none() && thought.words.is_none() {
            return Ok(());
        }
        self.with(|s| {
            s.commit(thought.message, |s| {
                if let Some(words) = thought.words {
                    s.words = words;
                }
                if let Some(take) = thought.take {
                    s.chosen = take.n;
                    if let Some(old) = s.takes.iter_mut().find(|t| t.n == take.n) {
                        *old = take;
                    } else {
                        s.next = take.n;
                        s.takes.push(take);
                    }
                }
            })
        })
    }

    fn turn_part(&self, name: String, zh: String, on: bool) -> Reply<()> {
        let Some(mut take) = self.with(|s| s.chosen().cloned())? else {
            return Ok(());
        };
        if on {
            take.off.retain(|n| n != &name);
        } else {
            take.off.push(name.clone());
        }
        self.draw(&mut take).map_err(|_| self.preview_error())?;
        self.with(|s| {
            let pattern = if on {
                "{} turned on."
            } else {
                "{} turned off."
            };
            let note = s.named_note(pattern, &name, &zh);
            s.commit(Some(note), |s| {
                if let Some(old) = s.takes.iter_mut().find(|t| t.n == take.n) {
                    *old = take;
                }
            })
        })
    }
}

struct Start {
    kind: Kind,
    phase: &'static str,
    retry: Value,
}

fn start(
    handle: &AppHandle,
    check: Arc<Check>,
    pick: Pick,
    how: Start,
    prepare: impl FnOnce(&mut State),
    work: impl FnOnce(&mut Talk) -> Reply<()> + Send + 'static,
) {
    let app = handle.state::<App>();
    let control = Arc::new(Control::default());
    let conversation = {
        let mut state = lock(&check.state);
        if state.job.is_some() {
            return;
        }
        let before = state.snapshot();
        let stages = if how.kind != Kind::Look {
            &STAGES[..0]
        } else if state.takes.is_empty() && state.words == Words::default() {
            &STAGES[..]
        } else {
            &STAGES[1..]
        };
        let since = Instant::now();
        state.job = Some(Job {
            control: control.clone(),
            kind: how.kind,
            mark: next_id(),
            before,
            reply: None,
            pending: None,
            since,
            stages,
            stage: 0,
            started: since,
            failed: false,
            key: String::new(),
            times: HashMap::new(),
        });
        state.phase = stages.first().copied().unwrap_or(how.phase);
        state.percent = (how.phase == "preview").then_some(0);
        state.error = None;
        state.painting.clear();
        prepare(&mut state);
        state.conversation.clone()
    };
    let mut talk = Talk {
        app: handle.clone(),
        check,
        control,
        pick,
        conversation,
        worker: None,
    };
    let retry = how.retry;
    let mut inner = lock(&app.inner);
    if inner.closing {
        return;
    }
    inner.workers.retain(|w| !w.is_finished());
    inner.workers.push(thread::spawn(move || {
        let _work = lock(&WORK);
        #[cfg(target_os = "macos")]
        let _awake = crate::process::keep_awake();
        if how.kind == Kind::Look {
            let times = fs::read(talk.app.state::<App>().data.join("times.json"))
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default();
            let _ = talk.with(|s| {
                if let Some(job) = &mut s.job {
                    job.times = times;
                }
            });
        }
        let result = talk.lay_out().and_then(|()| work(&mut talk));
        let _ = talk.with(|s| {
            let Some(job) = s.job.take() else {
                return;
            };
            s.settle();
            if job.kind == Kind::Several {
                s.keep(&job);
            }
            s.percent = None;
            match result {
                Ok(()) => {
                    s.phase = if s.takes.is_empty() {
                        "stopped"
                    } else {
                        "ready"
                    }
                }
                Err(e) => {
                    s.conversation = None;
                    s.phase = "error";
                    s.error = Some(json!({
                        "code": e.code(), "message": e.to_string(), "retry": retry
                    }));
                }
            }
        });
    }));
}

fn current(app: &App) -> Option<Arc<Check>> {
    lock(&app.check).clone()
}

fn open(app: &App) -> Reply<Arc<Check>> {
    ready(app)?;
    current(app).ok_or_else(Failure::failed)
}

pub fn stop(app: &App) {
    let control = current(app).and_then(|check| lock(&check.state).stop());
    if let Some(control) = control {
        control.stop(app);
    }
}

pub fn working(app: &App) -> bool {
    current(app).is_some_and(|c| lock(&c.state).job.is_some())
}

pub fn chosen(app: &App, session: &str) -> Reply<(PathBuf, Vec<String>)> {
    current(app)
        .filter(|c| c.session == session)
        .and_then(|c| {
            let state = lock(&c.state);
            state.chosen().map(|t| (t.folder.clone(), t.off.clone()))
        })
        .ok_or_else(Failure::failed)
}

pub fn view(app: &App) -> Value {
    let Some(check) = current(app) else {
        return Value::Null;
    };
    let s = lock(&check.state);
    let job = s.job.as_ref();
    let present = |worker| {
        s.messages
            .iter()
            .rev()
            .filter(|m| m.worker == worker)
            .find_map(Message::present)
    };
    let takes: Vec<Value> = s
        .takes
        .iter()
        .map(|t| {
            json!({"n": t.n, "name": t.name, "zh": t.zh, "clip": t.clip, "phase": t.phase,
            "present": present(Some(t.n))})
        })
        .collect();
    let chosen = s.chosen();
    let parts: Vec<Value> = chosen
        .into_iter()
        .flat_map(|t| {
            t.parts.iter().enumerate().map(|(i, p)| {
                json!({
                    "id": format!("p{i}"), "name": p.name, "zh": p.zh,
                    "box": p.area, "on": !t.off.contains(&p.name)
                })
            })
        })
        .collect();
    json!({
        "session": check.session, "song": check.song.path, "phase": s.phase,
        "jobMark": job.map(|j| j.mark), "stages": job.map_or(&[][..], |j| j.stages),
        "stage": job.map(|j| j.stage), "secondsLeft": job.and_then(Job::left),
        "present": present(Some(s.chosen)).or_else(|| s.messages.iter().rev().find_map(Message::present)),
        "percent": s.percent, "seconds": job.map_or(0, |j| j.since.elapsed().as_secs()),
        "messages": s.messages, "takes": takes, "chosen": s.chosen, "parts": parts,
        "clip": chosen.map_or_else(PathBuf::new, |t| t.clip.clone()),
        "canUndo": !s.history.is_empty(), "words": s.words, "error": s.error,
        "painting": !s.painting.is_empty()
    })
}

fn look(handle: &AppHandle, check: Arc<Check>, pick: Pick, count: usize) {
    let how = Start {
        kind: Kind::Look,
        phase: "look",
        retry: json!({"cmd": "check_again", "body": {"count": count}}),
    };
    start(
        handle,
        check,
        pick,
        how,
        |_| {},
        move |talk| {
            if count == 1 {
                talk.animate()
            } else {
                talk.several(count)
            }
        },
    );
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OpenBody {
    session: String,
    song: Song,
    pick: Pick,
}

#[tauri::command]
pub fn check_open(app: AppHandle, body: Value) -> Reply<()> {
    let request: OpenBody = parse(body)?;
    let backend = app.state::<App>();
    ready(&backend)?;
    let dir = session_dir(&backend, &request.session)?;
    check_song(&request.song)?;
    let pick = request.pick.checked()?;
    let same = current(&backend)
        .filter(|c| c.session == request.session && c.song.path == request.song.path);
    if let Some(check) = same {
        let denied = lock(&check.state)
            .error
            .as_ref()
            .is_some_and(|e| e["code"] == "ai_failed");
        if denied {
            look(&app, check, pick, 1);
        }
        return Ok(());
    }
    codex::end_voice(&backend);
    stop(&backend);
    let run = dir.join("run.js");
    let script = include_str!("run.js");
    if !fs::read_to_string(&run).is_ok_and(|s| s == script) {
        fs::write(run, script).map_err(|e| backend.fail(e))?;
    }
    let check = Arc::new(Check {
        session: request.session,
        dir,
        song: request.song,
        state: Mutex::default(),
    });
    *lock(&backend.check) = Some(check.clone());
    look(&app, check, pick, 1);
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AgainBody {
    pick: Pick,
    count: usize,
}

#[tauri::command]
pub fn check_again(app: AppHandle, body: Value) -> Reply<()> {
    let request: AgainBody = parse(body)?;
    let pick = request.pick.checked()?;
    if !(1..=5).contains(&request.count) {
        return Err(Failure::failed());
    }
    let check = open(&app.state::<App>())?;
    look(&app, check, pick, request.count);
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SayBody {
    text: String,
    part: String,
    pin: Option<[f64; 2]>,
    shots: Vec<String>,
    takes: Vec<u32>,
    pick: Pick,
}

#[tauri::command]
pub fn check_say(app: AppHandle, body: Value) -> Reply<()> {
    let retry = json!({"cmd": "check_say", "body": body});
    let request: SayBody = parse(body)?;
    let pick = request.pick.checked()?;
    let check = open(&app.state::<App>())?;
    let shots: Vec<PathBuf> = request.shots.iter().map(|s| check.dir.join(s)).collect();
    if shots.len() > 4
        || !request.shots.iter().all(|s| {
            s.starts_with("shot-")
                && Path::new(s).file_name().is_some_and(|n| n == s.as_str())
                && check.dir.join(s).is_file()
        })
    {
        return Err(Failure::failed());
    }
    let said: String = request.text.trim().chars().take(4000).collect();
    let mut items = vec![text(if said.is_empty() {
        "[The user sent this without words]"
    } else {
        &said
    })];
    let mut subject = Value::Null;
    let tags: Vec<Value>;
    {
        let state = lock(&check.state);
        let picked: Vec<&Take> = request
            .takes
            .iter()
            .filter_map(|n| state.takes.iter().find(|t| t.n == *n))
            .collect();
        tags = picked.iter().map(|t| t.tag()).collect();
        if !picked.is_empty() {
            let numbers: Vec<String> = picked.iter().map(|t| t.n.to_string()).collect();
            items.push(text(
                &prompt("TAG").replace("<NUMBERS>", &numbers.join(", ")),
            ));
        }
        let part = state.chosen().and_then(|t| t.part(&request.part));
        if let Some(part) = part {
            subject = json!({"name": part.name, "zh": part.zh});
            items.push(text(&format!("[About the part \"{}\"]", part.name)));
        } else if let Some([x, y]) = request.pin {
            subject = json!({"name": "This spot"});
            items.push(text(&format!(
                "[About the spot at x={}, y={} in picture pixels]",
                x as i64, y as i64
            )));
        }
    }
    if !shots.is_empty() {
        items.push(text("[The user attached this screenshot]"));
        items.extend(shots.iter().map(|s| image(s)));
    }
    let shown = match subject["name"].as_str() {
        Some(name) => format!("{name} · {said}"),
        None => said,
    };
    let how = Start {
        kind: Kind::Chat,
        phase: "chat",
        retry,
    };
    let again = {
        let state = lock(&check.state);
        state.error.is_some()
            && state
                .messages
                .iter()
                .rev()
                .find(|m| !m.notice)
                .is_some_and(|m| m.user && m.text == shown)
    };
    start(
        &app,
        check,
        pick,
        how,
        |s| {
            if !again {
                s.add(Message {
                    user: true,
                    subject,
                    text: shown,
                    shots,
                    tags,
                    ..Message::default()
                });
            }
        },
        move |talk| {
            let message = talk.with(|s| {
                s.add(Message {
                    writing: true,
                    ..Message::default()
                })
            })?;
            talk.chat(items, Some(message))
        },
    );
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PartBody {
    part: String,
    act: String,
    pick: Pick,
}

#[tauri::command]
pub fn check_part(app: AppHandle, body: Value) -> Reply<()> {
    let retry = json!({"cmd": "check_part", "body": body});
    let request: PartBody = parse(body)?;
    let pick = request.pick.checked()?;
    let check = open(&app.state::<App>())?;
    let found = lock(&check.state).chosen().and_then(|t| {
        t.part(&request.part)
            .map(|p| (p.name.clone(), p.zh.clone(), !t.off.contains(&p.name)))
    });
    let Some((name, zh, on)) = found else {
        return Ok(());
    };
    match request.act.as_str() {
        act @ ("on" | "off") => {
            let wanted = act == "on";
            if on != wanted {
                let how = Start {
                    kind: Kind::Part,
                    phase: "preview",
                    retry,
                };
                start(
                    &app,
                    check,
                    pick,
                    how,
                    |_| {},
                    move |talk| talk.turn_part(name, zh, wanted),
                );
            }
        }
        act @ ("more" | "less") => {
            let how = Start {
                kind: Kind::Chat,
                phase: "chat",
                retry,
            };
            let note = if act == "more" {
                "More · {}"
            } else {
                "Less · {}"
            };
            let press = prompt("PRESS")
                .replace("<MORE or LESS>", &act.to_uppercase())
                .replace("<PART>", &name);
            start(
                &app,
                check,
                pick,
                how,
                |s| {
                    s.named_note(note, &name, &zh);
                },
                move |talk| talk.chat(vec![text(&press)], None),
            );
        }
        _ => return Err(Failure::failed()),
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChooseBody {
    n: u32,
}

#[tauri::command]
pub fn check_choose(app: AppHandle, body: Value) -> Reply<()> {
    let ChooseBody { n } = parse(body)?;
    let check = open(&app.state::<App>())?;
    let mut s = lock(&check.state);
    let free = s.job.as_ref().is_none_or(|j| j.kind == Kind::Several);
    if free
        && s.takes
            .iter()
            .any(|t| t.n == n && !t.clip.as_os_str().is_empty())
    {
        s.chosen = n;
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CopyBody {
    source: String,
    pick: Pick,
}

#[tauri::command]
pub fn check_copy(app: AppHandle, body: Value) -> Reply<()> {
    let retry = json!({"cmd": "check_copy", "body": body});
    let CopyBody { source, pick } = parse(body)?;
    let pick = pick.checked()?;
    let check = open(&app.state::<App>())?;
    let name = if source.starts_with("http") {
        "YouTube video".into()
    } else {
        Path::new(&source)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let how = Start {
        kind: Kind::Chat,
        phase: "chat",
        retry,
    };
    let handle = app.clone();
    let dir = check.dir.clone();
    start(
        &app,
        check,
        pick,
        how,
        |s| {
            if name == "YouTube video" {
                s.note("Copy Motion · YouTube video");
            } else {
                s.named_note("Copy Motion · {}", &name, &name);
            }
        },
        move |talk| {
            let example = picture::example(&handle, &talk.control, &dir, &source)?;
            talk.chat(vec![text(prompt("EXAMPLE")), image(&example)], None)
        },
    );
    Ok(())
}

#[tauri::command]
pub fn check_undo(app: AppHandle) -> Reply<()> {
    let check = open(&app.state::<App>())?;
    let mut s = lock(&check.state);
    if s.job.is_some() {
        return Ok(());
    }
    let Some(old) = s.history.pop() else {
        return Ok(());
    };
    s.takes = old.takes;
    s.chosen = old.chosen;
    s.words = old.words;
    if let Some(m) = s.messages.iter_mut().rev().find(|m| m.changed && !m.undone) {
        m.undone = true;
    }
    s.error = None;
    s.phase = if s.takes.is_empty() {
        "stopped"
    } else {
        "ready"
    };
    s.note("Undone.");
    Ok(())
}

#[tauri::command]
pub fn check_stop(app: AppHandle) {
    stop(&app.state::<App>());
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VoiceBody {
    session: String,
    sdp: String,
}

#[tauri::command]
pub async fn voice_start(app: AppHandle, body: Value) -> Reply<String> {
    let VoiceBody { session, sdp } = parse(body)?;
    let check = open(&app.state::<App>())?;
    if check.session != session {
        return Err(Failure::failed());
    }
    let seen = lock(&check.state).seen(&check.song);
    let answer = codex::voice(&app, check.dir.clone(), sdp, seen)?;
    picture::blocking(move || {
        answer
            .recv_timeout(std::time::Duration::from_secs(20))
            .map_err(|_| gone())?
    })
    .await
}

#[tauri::command]
pub fn voice_tell(app: AppHandle, body: Value) -> Reply<()> {
    let message = body["text"].as_str().ok_or_else(Failure::failed)?;
    codex::tell(&app.state::<App>(), message)
}

#[tauri::command]
pub fn voice_stop(app: AppHandle) {
    codex::end_voice(&app.state::<App>());
}
