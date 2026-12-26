use crate::ai::{self, check_song, fill, Song};
use crate::codex::{self, gone, stopped, Said, Thread};
use crate::draw::{self, Painted, Part};
use crate::picture::{self, parse, ready, session_dir, Faults};
use crate::process::Control;
use crate::{lock, new_id, private_dir, remove_file, strings, App, Failure, Reply};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;
use tauri::{AppHandle, Manager};

const TEXT: &str = include_str!("check.txt");
const MARKS: [&str; 3] = ["SCENE", "WORDS", "IDEAS"];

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
    wide: f64,
}

impl Pick {
    pub fn checked(mut self) -> Reply<Self> {
        if !ai::valid_pick(&self.model, &self.effort) {
            return Err(Failure::failed());
        }
        self.wide = self.wide.round().clamp(300.0, 1920.0);
        Ok(self)
    }
}

pub struct Sound {
    pub said: &'static str,
    pub attachment: Option<Value>,
    heard: bool,
}

fn made(
    app: &App,
    control: &Control,
    dir: &Path,
    name: &str,
    song: &Song,
    args: &[&str],
    input: &[&str],
) -> bool {
    let out = dir.join(name);
    let marker = dir.join(format!("{name}.from"));
    if out.is_file() && fs::read_to_string(&marker).is_ok_and(|s| s == song.path) {
        return true;
    }
    let mut all = strings(&["-hide_banner", "-nostdin", "-y"]);
    all.extend(strings(input));
    all.extend(strings(&["-i", &song.path]));
    all.extend(strings(args));
    all.push(out.to_string_lossy().into_owned());
    let result = remove_file(&marker)
        .and_then(|()| remove_file(&out))
        .map_err(Into::into)
        .and_then(|()| app.run(control, None, "ffmpeg", &all, |_| Ok(())))
        .and_then(|()| Ok(fs::write(&marker, &song.path)?));
    if let Err(e) = result {
        app.log(e);
        return false;
    }
    true
}

pub fn sound(app: &App, control: &Control, dir: &Path, song: &Song, hears: bool) -> Sound {
    let from = |length: f64| (song.seconds / 2.0 - length / 2.0).max(0.0).to_string();
    if hears
        && made(
            app,
            control,
            dir,
            "song.mp3",
            song,
            &["-vn", "-map_metadata", "-1", "-ac", "1", "-b:a", "96k"],
            &["-ss", &from(60.0), "-t", "60"],
        )
    {
        return Sound {
            said: prompt("HEAR"),
            attachment: Some(json!({"type": "localAudio", "path": dir.join("song.mp3")})),
            heard: true,
        };
    }
    let drawn = made(
        app,
        control,
        dir,
        "song.png",
        song,
        &[
            "-lavfi",
            "showspectrumpic=s=1200x500:legend=1:scale=log:fscale=log",
            "-frames:v",
            "1",
            "-update",
            "1",
        ],
        &["-ss", &from(240.0), "-t", "240"],
    );
    Sound {
        said: if drawn { prompt("SPECTRUM") } else { "" },
        attachment: drawn.then(|| image(&dir.join("song.png"))),
        heard: false,
    }
}

#[derive(Clone, Default, Serialize)]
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
    sheet: PathBuf,
    measured: String,
    phase: &'static str,
}

impl Take {
    fn set(&mut self, parts: Vec<Part>, clip: PathBuf, sheet: PathBuf, measured: String) {
        self.measured = measured;
        self.parts = parts;
        self.clip = clip;
        self.sheet = sheet;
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
    fn new(n: u32, title: &str, zh: &str) -> Self {
        let mut take = Self {
            n,
            name: format!("Animation {n}"),
            zh: String::new(),
            parts: Vec::new(),
            clip: PathBuf::new(),
            sheet: PathBuf::new(),
            measured: String::new(),
            phase: "ready",
        };
        take.rename(title, zh);
        take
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
    zh: bool,
    text: String,
    shots: Vec<PathBuf>,
    tags: Vec<String>,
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
}

#[derive(Clone)]
struct Conversation {
    thread: Thread,
    picked: String,
}

#[derive(Default)]
struct Seen {
    scenes: HashMap<u32, String>,
    numbered: HashSet<u32>,
    chosen: u32,
}

#[derive(Default)]
struct State {
    phase: &'static str,
    step: u8,
    steps: u8,
    percent: u32,
    since: Option<Instant>,
    messages: Vec<Message>,
    takes: Vec<Take>,
    chosen: u32,
    next: u32,
    words: Words,
    history: Vec<Snapshot>,
    error: Option<Value>,
    conversation: Option<Conversation>,
    seen: Seen,
    heard: bool,
    job: Option<Job>,
    painting: HashSet<String>,
}

impl State {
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
            .retain(|m| m.user || m.notice || !m.text.is_empty());
    }

    fn keep(&mut self, job: &Job) -> bool {
        let old = |t: &Take| job.before.takes.iter().any(|b| b.n == t.n);
        self.takes
            .retain(|t| old(t) || !t.clip.as_os_str().is_empty());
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

    fn stop(&mut self) -> Option<Arc<Control>> {
        let job = self.job.take()?;
        self.conversation = None;
        self.settle();
        let ready = match job.kind {
            Kind::Look => {
                self.messages.retain(|m| m.id <= job.mark);
                false
            }
            Kind::Several => {
                let kept = self.keep(&job);
                if !kept {
                    self.messages.retain(|m| m.id <= job.mark);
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
        self.step = 0;
        self.since = None;
        Some(job.control)
    }
}

pub struct Check {
    session: String,
    dir: PathBuf,
    song: Song,
    state: Mutex<State>,
}

fn scene(parts: &[Part]) -> String {
    let parts: Vec<Value> = parts.iter().map(plain).collect();
    json!({"parts": parts}).to_string()
}

fn plain(part: &Part) -> Value {
    let mut value = json!(part);
    if let Some(fields) = value.as_object_mut() {
        fields.remove("id");
    }
    value
}

fn visible(raw: &str, done: bool) -> String {
    let mut end = raw.len();
    let mut at = 0;
    for line in raw.split_inclusive('\n') {
        if MARKS.contains(&line.trim_end()) {
            end = at;
            break;
        }
        at += line.len();
    }
    let mut reply = &raw[..end];
    if end == raw.len() && !done {
        let start = reply.rfind('\n').map_or(0, |i| i + 1);
        let last = reply[start..].trim();
        if !last.is_empty() && MARKS.iter().any(|m| m.starts_with(last)) {
            reply = &reply[..start];
        }
    }
    let reply = reply.trim();
    if reply == "READY" || !done && "READY".starts_with(reply) {
        return String::new();
    }
    reply.into()
}

fn block<'a>(raw: &'a str, mark: &str) -> Option<&'a str> {
    let mut start = None;
    let mut at = 0;
    for line in raw.split_inclusive('\n') {
        let word = line.trim_end();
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

fn numbers<const N: usize>(value: &Value) -> Result<[f32; N], String> {
    let found: Option<Vec<f32>> = value.as_array().and_then(|list| {
        list.iter()
            .map(|v| v.as_f64().map(|n| n as f32).filter(|n| n.is_finite()))
            .collect()
    });
    found
        .and_then(|list| list.try_into().ok())
        .ok_or_else(|| format!("needs {N} numbers"))
}

fn painted(part: &Value, art: &Path) -> Result<Option<Painted>, String> {
    let given = part["picture"].as_str().unwrap_or("").trim();
    if given.is_empty() {
        return Ok(None);
    }
    let picture = Path::new(given)
        .file_name()
        .filter(|n| art.join(n).is_file())
        .ok_or_else(|| format!("there is no painted picture \"{given}\""))?
        .to_string_lossy()
        .into_owned();
    let at: [f32; 4] = numbers(&part["at"]).map_err(|e| format!("at {e}"))?;
    let [left, top, w, h] = at;
    if w.min(h) < 1.0 || w.max(h) > 4000.0 || left.abs().max(top.abs()) > 4000.0 {
        return Err(format!(
            "at {left},{top},{w},{h} is out of range (at is left, top, width, height; width and height 1 to 4000, left and top -4000 to 4000)"
        ));
    }
    let show = one_line(&part["show"]);
    let show = if show.is_empty() { "1".into() } else { show };
    Ok(Some(Painted { picture, at, show }))
}

fn tidy(part: &Value, art: &Path) -> Result<Part, String> {
    let name = one_line(&part["name"]);
    if name.is_empty() {
        return Err("a part has no name".into());
    }
    let read = || -> Result<Part, String> {
        let area: [f32; 4] = numbers(&part["box"])?;
        let [x, y, w, h] = area;
        let shape = match &part["shape"] {
            Value::Null => Vec::new(),
            Value::Array(points) => points.iter().map(numbers).collect::<Result<_, _>>()?,
            _ => return Err("the shape is not a list".into()),
        };
        if w.min(h) < 2.0 || x.min(y) < -2.0 || x + w > 1922.0 || y + h > 1082.0 {
            return Err(format!(
                "the box {x},{y},{w},{h} goes outside the picture (box is left, top, width, height)"
            ));
        }
        if shape.iter().any(|&[px, py]: &[f32; 2]| {
            !(x - 4.0 <= px && px <= x + w + 4.0 && y - 4.0 <= py && py <= y + h + 4.0)
        }) {
            return Err("the shape goes outside its box (box is left, top, width, height)".into());
        }
        let formula = |key: &str| {
            let found = one_line(&part[key]);
            if found.is_empty() {
                "0".into()
            } else {
                found
            }
        };
        let color = match &part["color"] {
            Value::Null => [1.0; 3],
            found => numbers::<3>(found)?.map(|v| v.clamp(0.0, 1.0)),
        };
        let zh = one_line(&part["zh"]);
        Ok(Part {
            id: format!("p{}", next_id()),
            name: name.clone(),
            zh: if zh.is_empty() { name.clone() } else { zh },
            area,
            shape,
            on: part["on"].as_bool().unwrap_or(true),
            dx: formula("dx"),
            dy: formula("dy"),
            light: formula("light"),
            color,
            painted: painted(part, art)?,
        })
    };
    read().map_err(|e| format!("part \"{name}\": {e}"))
}

type Slots = Vec<(String, Option<Part>)>;
type Wrong = Vec<(String, String)>;

fn slots(parts: &[Part]) -> Slots {
    parts
        .iter()
        .map(|p| (p.name.clone(), Some(p.clone())))
        .collect()
}

fn present(slots: &Slots) -> Vec<Part> {
    slots.iter().filter_map(|s| s.1.clone()).collect()
}

fn borrowed(new: &Value, takes: &[Take]) -> Result<Value, String> {
    let name = one_line(&new["name"]);
    let source = takes
        .iter()
        .find(|t| Some(u64::from(t.n)) == new["from"].as_u64())
        .and_then(|t| t.parts.iter().find(|p| p.name == name))
        .ok_or_else(|| {
            format!(
                "part \"{name}\": number {} has no part with this name",
                new["from"]
            )
        })?;
    let mut value = plain(source);
    if let (Some(fields), Some(given)) = (value.as_object_mut(), new.as_object()) {
        for (key, v) in given.iter().filter(|(k, _)| *k != "from") {
            fields.insert(key.clone(), v.clone());
        }
    }
    Ok(value)
}

fn merge(
    slots: &mut Slots,
    found: &Value,
    takes: &[Take],
    wrong: &mut Wrong,
    art: &Path,
) -> Result<(), String> {
    let list = |key: &str| match &found[key] {
        Value::Null => Ok(Vec::new()),
        Value::Array(list) => Ok(list.clone()),
        _ => Err(format!("{key} is not a list")),
    };
    let (gone, new) = (list("remove")?, list("parts")?);
    wrong.retain(|w| !w.0.is_empty());
    for name in gone.iter().map(one_line) {
        slots.retain(|s| s.0 != name);
        wrong.retain(|w| w.0 != name);
    }
    for value in new {
        let name = one_line(&value["name"]);
        let read = if value.get("from").is_some() {
            borrowed(&value, takes).and_then(|v| tidy(&v, art))
        } else {
            tidy(&value, art)
        };
        wrong.retain(|w| name.is_empty() || w.0 != name);
        let at = slots.iter().position(|s| s.0 == name);
        match read {
            Ok(mut part) => match at {
                Some(at) => {
                    if let Some(old) = &slots[at].1 {
                        part.id = old.id.clone();
                    }
                    slots[at].1 = Some(part);
                }
                None => slots.push((name, Some(part))),
            },
            Err(e) => {
                if at.is_none() && !name.is_empty() {
                    slots.push((name.clone(), None));
                }
                wrong.push((name, e));
            }
        }
    }
    Ok(())
}

fn sheet(app: &App, control: &Control, clip: &Path, parts: &[Part]) -> Reply<PathBuf> {
    let shown: Vec<&Part> = parts.iter().filter(|p| p.on).collect();
    let rows = shown.len() + 1;
    let names = |letter: &str| {
        (0..rows)
            .map(|i| format!("[{letter}{i}]"))
            .collect::<String>()
    };
    let select = |frames: [usize; 6]| {
        let wanted = frames.map(|n| format!("eq(n,{n})")).join("+");
        format!("select='{wanted}'")
    };
    let normal = select(draw::MOMENTS);
    let mut graph = vec![
        format!("[0:v]split={}{}[b]", rows + 1, names("s")),
        format!("[b]{normal},tile=2x3[big]"),
        format!("[s0]{normal},scale=312:176,tile=6x1[r0]"),
    ];
    for (i, part) in shown.iter().enumerate() {
        let i = i + 1;
        let [x, y, w, h] = part.area.map(|v| v / 2.0);
        let (cw, ch) = ((w * 1.2).clamp(8.0, 960.0), (h * 1.2).clamp(8.0, 540.0));
        let cx = (x + w / 2.0 - cw / 2.0).min(960.0 - cw).max(0.0);
        let cy = (y + h / 2.0 - ch / 2.0).min(540.0 - ch).max(0.0);
        graph.push(format!(
            "[s{i}]{},crop={}:{}:{}:{},scale=312:176:force_original_aspect_ratio=decrease,pad=312:176:(ow-iw)/2:(oh-ih)/2:white,tile=6x1:color=white[r{i}]",
            select(draw::moments(part)), cw as u32, ch as u32, cx as u32, cy as u32
        ));
    }
    if rows > 1 {
        graph.push(format!("{}vstack=inputs={rows}[out]", names("r")));
    }
    let out = clip.with_extension("png");
    let args = strings(&[
        "-v",
        "error",
        "-y",
        "-i",
        &clip.to_string_lossy(),
        "-filter_complex",
        &graph.join(";"),
        "-map",
        if rows > 1 { "[out]" } else { "[r0]" },
        "-frames:v",
        "1",
        "-update",
        "1",
        &out.to_string_lossy(),
        "-map",
        "[big]",
        "-frames:v",
        "1",
        "-update",
        "1",
        "-q:v",
        "2",
        &out.with_extension("jpg").to_string_lossy(),
    ]);
    app.run(control, None, "ffmpeg", &args, |_| Ok(()))
        .map_err(|e| {
            app.log(e);
            Failure::new("ai_error", "The preview couldn't be checked. Try again.")
        })?;
    Ok(out)
}

fn pictures(sheet: &Path) -> [Value; 2] {
    [image(&sheet.with_extension("jpg")), image(sheet)]
}

fn rows(app: &App, control: &Control, dir: &Path, takes: &[Take]) -> Reply<PathBuf> {
    let mut args = strings(&["-v", "error", "-y"]);
    let mut graph = String::new();
    for (i, take) in takes.iter().enumerate() {
        args.extend(strings(&["-i", &take.sheet.to_string_lossy()]));
        graph.push_str(&format!("[{i}:v]crop=1872:176:0:0[a{i}];"));
    }
    for i in 0..takes.len() {
        graph.push_str(&format!("[a{i}]"));
    }
    graph.push_str(&format!("vstack=inputs={}[out]", takes.len()));
    let out = dir.join(format!("takes-{}.png", new_id()));
    args.extend(strings(&[
        "-filter_complex",
        &graph,
        "-map",
        "[out]",
        "-frames:v",
        "1",
        "-update",
        "1",
        &out.to_string_lossy(),
    ]));
    app.run(control, None, "ffmpeg", &args, |_| Ok(()))
        .map_err(|e| {
            app.log(e);
            Failure::failed()
        })?;
    Ok(out)
}

struct Want {
    items: Vec<Value>,
    catch: Option<bool>,
    first: bool,
    show: bool,
    message: Option<u32>,
    need: bool,
    parts: Vec<Part>,
    number: u32,
    numbers: bool,
    keep_words: bool,
    step: u8,
}

impl Default for Want {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            catch: None,
            first: false,
            show: true,
            message: None,
            need: false,
            parts: Vec::new(),
            number: 0,
            numbers: false,
            keep_words: false,
            step: 0,
        }
    }
}

#[derive(Default)]
struct Thought {
    message: Option<u32>,
    reply: String,
    parts: Option<Vec<Part>>,
    words: Option<Words>,
    clip: PathBuf,
    number: u32,
    title: String,
    zh: String,
}

enum Unfinished {
    Faults(Vec<(String, String)>),
    Failed(Failure),
}

struct Talk {
    app: AppHandle,
    check: Arc<Check>,
    control: Arc<Control>,
    pick: Pick,
    conversation: Option<Conversation>,
    worker: bool,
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

    fn art(&self) -> PathBuf {
        self.check.dir.join("art")
    }

    fn keep_painting(&self, path: &Path) {
        let Some(name) = path.file_name() else {
            return;
        };
        let art = self.art();
        let kept = private_dir(&art).and_then(|()| fs::copy(path, art.join(name)));
        if let Err(e) = kept {
            self.app.state::<App>().log(e);
        }
    }

    fn phase(&self, phase: &'static str, step: u8) -> Reply<()> {
        if self.worker {
            return Ok(());
        }
        self.with(|s| {
            s.phase = phase;
            s.step = step;
            s.percent = 0;
        })
    }

    fn beginning(&self, sound: Option<&Sound>, first: bool) -> Reply<String> {
        let wide = self.pick.wide as u32;
        let mut base = fill(prompt("BASE"), &self.check.song)
            .replace("<SOUND>", sound.map_or("", |s| s.said))
            .replace("<WIDE>", &wide.to_string())
            .replace("<TEN>", &((wide * 10 + 960) / 1920).to_string())
            .replace("<FOLDER>", &self.art().to_string_lossy());
        base.push_str("\n\n");
        if first {
            base.push_str(prompt("FIRST"));
            return Ok(base);
        }
        let (parts, words, chat) = self.with(|s| {
            let mark = s.job.as_ref().map_or(0, |j| j.mark);
            let mut chat: Vec<String> = s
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
            let base = if self.worker {
                s.takes.first()
            } else {
                s.chosen()
            };
            let parts = base.map(|t| t.parts.clone()).unwrap_or_default();
            (parts, json!(s.words).to_string(), chat.join("\n"))
        })?;
        base.push_str(
            &prompt("BACK")
                .replace("<SCENE>", &scene(&parts))
                .replace("<WORDS>", &words)
                .replace("<LAST 10 MESSAGES>", &chat),
        );
        Ok(base)
    }

    fn catch_up(&self, now: bool) -> Reply<Vec<Value>> {
        let app = self.app.state::<App>();
        let (takes, chosen) = self.with(|s| {
            let mut takes = s.takes.clone();
            takes.retain(|t| !t.clip.as_os_str().is_empty());
            (takes, s.chosen)
        })?;
        let (unseen, moved) = self.with(|s| {
            let unseen = takes.iter().any(|t| {
                (takes.len() > 1 && !s.seen.numbered.contains(&t.n))
                    || s.seen.scenes.get(&t.n) != Some(&scene(&t.parts))
            });
            (unseen, s.seen.chosen != chosen)
        })?;
        let mut items = Vec::new();
        if unseen && takes.len() > 1 {
            let list: Vec<String> = takes
                .iter()
                .map(|t| {
                    format!(
                        "Number {}, \"{}\" {}: {}",
                        t.n,
                        t.name,
                        t.zh,
                        scene(&t.parts)
                    )
                })
                .collect();
            let picture = rows(&app, &self.control, &self.check.dir, &takes)?;
            items.push(text(
                &prompt("TAKES")
                    .replace("<CHOSEN>", &chosen.to_string())
                    .replace("<LIST>", &list.join("\n")),
            ));
            items.push(image(&picture));
        } else if unseen && now {
            for take in &takes {
                items.push(text(&prompt("NOW").replace("<PARTS>", &take.measured)));
                items.extend(pictures(&take.sheet));
            }
        } else if moved && takes.len() > 1 {
            items.push(text(
                &prompt("CHOSEN").replace("<CHOSEN>", &chosen.to_string()),
            ));
        }
        self.with(|s| {
            for take in &takes {
                s.seen.scenes.insert(take.n, scene(&take.parts));
                if takes.len() > 1 {
                    s.seen.numbered.insert(take.n);
                }
            }
            s.seen.chosen = chosen;
        })?;
        Ok(items)
    }

    fn ask(
        &mut self,
        mut items: Vec<Value>,
        catch: Option<bool>,
        first: bool,
        show: bool,
        mut message: Option<u32>,
    ) -> Reply<(String, Option<u32>)> {
        let app = self.app.state::<App>();
        if self.control.stopped() {
            return Err(stopped());
        }
        let kept = self
            .conversation
            .clone()
            .filter(|c| c.thread.codex.open() && c.picked == self.pick.model);
        let conversation = match kept {
            Some(conversation) => {
                if first {
                    items = vec![text(prompt("FIRST"))];
                }
                conversation
            }
            None => {
                let thread = codex::thread(&self.app, &self.check.dir, false, &self.pick.model)?;
                let conversation = Conversation {
                    thread,
                    picked: self.pick.model.clone(),
                };
                let sound = (!self.worker).then(|| {
                    sound(
                        &app,
                        &self.control,
                        &self.check.dir,
                        &self.check.song,
                        ai::hears(&conversation.thread.model),
                    )
                });
                if !self.worker {
                    let heard = sound.as_ref().is_some_and(|s| s.heard);
                    self.with(|s| {
                        s.seen = Seen::default();
                        s.heard = heard;
                        s.conversation = Some(conversation.clone());
                    })?;
                }
                let mut intro = vec![
                    text(&self.beginning(sound.as_ref(), first)?),
                    image(&self.picture()),
                ];
                intro.extend(sound.and_then(|s| s.attachment));
                if !first {
                    intro.append(&mut items);
                }
                items = intro;
                conversation
            }
        };
        self.conversation = Some(conversation.clone());
        if let Some(now) = catch {
            items.extend(self.catch_up(now)?);
        }
        let show = show && !self.worker;
        let said = codex::turn(
            &app,
            &self.control,
            &conversation.thread,
            items,
            &self.pick.effort,
            None,
            |said| match said {
                Said::Text(raw) => {
                    let reply = visible(raw, false);
                    if show && !reply.is_empty() {
                        let _ = self.with(|s| {
                            if message.is_none() {
                                message = Some(s.add(Message {
                                    writing: true,
                                    ..Message::default()
                                }));
                            }
                            if let Some(m) = s.message(message) {
                                m.text = reply;
                            }
                        });
                    }
                }
                Said::Painting => {
                    let _ = self.with(|s| s.painting.insert(conversation.thread.id.clone()));
                }
                Said::Painted(path) => {
                    if let Some(path) = path {
                        self.keep_painting(path);
                    }
                    lock(&self.check.state)
                        .painting
                        .remove(&conversation.thread.id);
                }
            },
        );
        lock(&self.check.state)
            .painting
            .remove(&conversation.thread.id);
        let said = said?;
        let raw = said.join("\n");
        let reply = visible(&raw, true);
        if !self.worker {
            self.with(|s| {
                if show && !reply.is_empty() && message.is_none() {
                    message = Some(s.add(Message::default()));
                }
                if reply.is_empty() {
                    s.messages.retain(|m| Some(m.id) != message);
                    message = None;
                } else if let Some(m) = s.message(message) {
                    m.writing = false;
                    m.zh = reply
                        .chars()
                        .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
                    m.text = reply;
                }
            })?;
        }
        Ok((raw, message))
    }

    fn draw(&self, parts: &[Part], step: u8) -> Result<PathBuf, Unfinished> {
        let app = self.app.state::<App>();
        self.phase("preview", step).map_err(Unfinished::Failed)?;
        let encoder = lock(&app.inner).encoder;
        let out = self.check.dir.join(format!("clip-{}.mp4", new_id()));
        let drawn = picture::film(
            &app,
            &self.control,
            &self.picture(),
            &self.check.dir,
            parts,
            encoder,
            &out,
            true,
            |percent| {
                if !self.worker {
                    let _ = self.with(|s| s.percent = percent);
                }
            },
        );
        match drawn {
            Ok(()) => Ok(out),
            Err(_) if self.control.stopped() => Err(Unfinished::Failed(stopped())),
            Err(e) => Err(match e.downcast::<Faults>() {
                Ok(faults) => Unfinished::Faults(faults.0),
                Err(e) => {
                    app.log(e);
                    Unfinished::Failed(Failure::new(
                        "ai_error",
                        "The preview couldn't be made. Try again.",
                    ))
                }
            }),
        }
    }

    fn sheet(&self, clip: &Path, parts: &[Part]) -> Reply<PathBuf> {
        sheet(&self.app.state::<App>(), &self.control, clip, parts)
    }

    fn think(&mut self, want: Want) -> Reply<Thought> {
        let takes = self.with(|s| s.takes.clone())?;
        let (mut raw, message) =
            self.ask(want.items, want.catch, want.first, want.show, want.message)?;
        let mut thought = Thought {
            message,
            reply: visible(&raw, true),
            number: want.number,
            ..Thought::default()
        };
        let mut before = want.parts;
        let mut parts = slots(&before);
        let mut wrong = Wrong::new();
        let (mut got, mut need) = (false, want.need);
        let (phase, step) = self.with(|s| (s.phase, s.step))?;
        for attempt in 0..3 {
            let last = attempt == 2;
            let mut why = Vec::new();
            if let Some(piece) = block(&raw, "WORDS") {
                match read_json(piece, '{') {
                    Ok(found) => thought.words = Some(Words::read(&found)),
                    Err(e) => why.push(format!(
                        "the WORDS JSON cannot be read ({e}), so the words were not kept"
                    )),
                }
            }
            if let Some(piece) = block(&raw, "SCENE") {
                let read = read_json(piece, '{').and_then(|found| {
                    let number = found["number"].as_u64().filter(|_| want.numbers);
                    let mut unknown = None;
                    if let Some(n) = number.filter(|&n| n != u64::from(thought.number)) {
                        match takes.iter().find(|t| u64::from(t.n) == n) {
                            Some(take) => {
                                thought.number = take.n;
                                before = take.parts.clone();
                                parts = slots(&before);
                                wrong.clear();
                            }
                            None => unknown = Some(format!("there is no number {n}")),
                        }
                    }
                    if let Some(unknown) = unknown {
                        return Err(unknown);
                    }
                    merge(&mut parts, &found, &takes, &mut wrong, &self.art())?;
                    let title = one_line(&found["title"]);
                    if !title.is_empty() {
                        thought.title = title;
                        thought.zh = one_line(&found["zh"]);
                    }
                    Ok(())
                });
                match read {
                    Ok(()) => got = true,
                    Err(e) => {
                        need = true;
                        why.push(format!(
                            "the SCENE JSON cannot be read ({e}), so nothing from it was kept"
                        ));
                    }
                }
            } else if need && !got {
                why.push("there is no SCENE".into());
            }
            why.extend(wrong.iter().map(|w| w.1.clone()));
            if why.is_empty() && !got {
                return Ok(thought);
            }
            if why.is_empty() || last {
                let mut out: Vec<String> = wrong.iter().map(|w| w.0.clone()).collect();
                let mut now = present(&parts);
                while (got || !need) && (!now.is_empty() || wrong.is_empty()) {
                    if last && now == before {
                        break;
                    }
                    let mut clip = PathBuf::new();
                    if got {
                        match self.draw(&now, want.step) {
                            Ok(made) => clip = made,
                            Err(Unfinished::Failed(e)) => return Err(e),
                            Err(Unfinished::Faults(faults)) => {
                                if !last {
                                    why.extend(faults.into_iter().map(|f| f.1));
                                    break;
                                }
                                let mut names: Vec<String> =
                                    faults.into_iter().map(|f| f.0).collect();
                                names.dedup();
                                let kept: Vec<Part> = now
                                    .iter()
                                    .filter_map(|p| {
                                        if names.contains(&p.name) {
                                            before.iter().find(|b| b.name == p.name).cloned()
                                        } else {
                                            Some(p.clone())
                                        }
                                    })
                                    .collect();
                                if kept == now {
                                    now.clear();
                                    break;
                                }
                                now = kept;
                                for name in names {
                                    wrong.push((name.clone(), String::new()));
                                    out.push(name);
                                }
                                continue;
                            }
                        }
                    }
                    self.leave_out(&out)?;
                    thought.clip = clip;
                    thought.parts = got.then_some(now);
                    return Ok(thought);
                }
                if last {
                    if got && !now.is_empty() && now == before {
                        self.leave_out(&out)?;
                        return Ok(thought);
                    }
                    if let Some(words) = thought.words.filter(|_| want.keep_words) {
                        self.with(|s| s.commit(None, |s| s.words = words))?;
                    }
                    return Err(nonsense());
                }
            }
            if !self.worker {
                self.with(|s| {
                    s.phase = phase;
                    s.step = if step == 2 { 1 } else { step };
                })?;
            }
            let bad = prompt("BAD").replace("<WHY>", &why.join("; "));
            raw = self.ask(vec![text(&bad)], None, false, false, None)?.0;
        }
        Err(nonsense())
    }

    fn leave_out(&self, names: &[String]) -> Reply<()> {
        self.with(|s| {
            for name in names {
                let name = if name.is_empty() {
                    "a part with no name"
                } else {
                    name
                };
                s.note(format!("Left out: {name}"));
            }
        })
    }

    fn animate(&mut self) -> Reply<()> {
        let current = self.with(|s| {
            s.steps = 3;
            s.chosen().cloned()
        })?;
        let first = current.is_none();
        let mut want = Want {
            first,
            need: first,
            keep_words: true,
            step: 2,
            ..Want::default()
        };
        if let Some(take) = &current {
            want.items = vec![
                text(&prompt("AGAIN").replace("<PARTS>", &take.measured)),
                image(&self.picture()),
            ];
            want.items.extend(pictures(&take.sheet));
            want.catch = Some(false);
            want.parts = take.parts.clone();
            want.number = take.n;
        }
        let thought = self.think(want)?;
        let mut words = thought.words;
        let Some(parts) = thought.parts else {
            if let Some(words) = words {
                self.with(|s| s.commit(thought.message, |s| s.words = words))?;
            }
            return Ok(());
        };
        let n = self.with(|s| s.next + 1)?;
        let mut take = Take::new(n, &thought.title, &thought.zh);
        let sheet = self.sheet(&thought.clip, &parts)?;
        let measured = draw::measure(&parts);
        take.set(parts, thought.clip, sheet, measured);
        self.with(|s| {
            s.phase = "qc";
            s.step = 3;
            s.seen.scenes.insert(n, scene(&take.parts));
        })?;
        if let Err(e) = self.see(&mut take, &mut words, true) {
            self.with(|s| {
                s.settle();
                s.conversation = None;
                s.note(format!("Codex could not check the result. {e}"));
            })?;
        }
        self.with(|s| {
            s.commit(thought.message, |s| {
                if let Some(words) = words {
                    s.words = words;
                }
                s.takes = current.into_iter().chain([take]).collect();
                s.chosen = n;
                s.next = n;
                s.seen.chosen = n;
            })
        })
    }

    fn see(&mut self, take: &mut Take, words: &mut Option<Words>, show: bool) -> Reply<()> {
        let mut items = vec![text(&prompt("SEE").replace("<PARTS>", &take.measured))];
        items.extend(pictures(&take.sheet));
        let checked = self.think(Want {
            items,
            show,
            parts: take.parts.clone(),
            step: 3,
            ..Want::default()
        })?;
        if checked.words.is_some() {
            *words = checked.words;
        }
        if let Some(parts) = checked.parts {
            let sheet = self.sheet(&checked.clip, &parts)?;
            let measured = draw::measure(&parts);
            take.set(parts, checked.clip, sheet, measured);
            take.rename(&checked.title, &checked.zh);
            if !self.worker {
                self.with(|s| s.seen.scenes.insert(take.n, scene(&take.parts)))?;
            }
        }
        Ok(())
    }

    fn several(&mut self, count: usize) -> Reply<()> {
        let Some(current) = self.with(|s| s.chosen().cloned())? else {
            return self.animate();
        };
        self.with(|s| {
            s.steps = 2;
            if let Some(job) = &mut s.job {
                job.kind = Kind::Several;
            }
        })?;
        let mut items = vec![
            text(
                &prompt("IDEAS")
                    .replace("<N>", &count.to_string())
                    .replace("<PARTS>", &current.measured),
            ),
            image(&self.picture()),
        ];
        items.extend(pictures(&current.sheet));
        let mut ideas = Vec::new();
        for attempt in 0..3 {
            let (raw, message) = self.ask(items, Some(false), false, attempt == 0, None)?;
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
                    ideas = found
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
                        .take(count)
                        .collect();
                    "no idea has a name and an idea".to_owned()
                }
                Err(e) => format!("the IDEAS JSON cannot be read ({e})"),
            };
            if !ideas.is_empty() {
                break;
            }
            if attempt == 2 {
                return Err(nonsense());
            }
            items = vec![text(&prompt("BAD").replace("<WHY>", &why))];
        }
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
                    take
                })
                .collect();
            s.takes = std::iter::once(current.clone())
                .chain(takes.iter().cloned())
                .collect();
            s.phase = "make";
            s.step = 2;
            s.percent = 0;
            takes
        })?;
        let total = takes.len();
        let done = AtomicU32::new(0);
        let fatal = Mutex::new(None);
        thread::scope(|scope| {
            for (i, (take, idea)) in takes.into_iter().zip(&ideas).enumerate() {
                let make = prompt("MAKE")
                    .replace("<N>", &total.to_string())
                    .replace("<IDEAS>", &all)
                    .replace("<I>", &(i + 1).to_string())
                    .replace("<NAME>", &idea.0)
                    .replace("<IDEA>", &idea.2);
                let mut talk = Talk {
                    app: self.app.clone(),
                    check: self.check.clone(),
                    control: self.control.clone(),
                    pick: self.pick.clone(),
                    conversation: None,
                    worker: true,
                };
                let parts = current.parts.clone();
                let (done, fatal) = (&done, &fatal);
                scope.spawn(move || {
                    let n = take.n;
                    let name = take.name.clone();
                    if let Err(e) = talk.make(take, make, parts) {
                        let app = talk.app.state::<App>();
                        app.log(&e);
                        let ends = e.code() == "ai_limit"
                            || e.code() == "ai_failed"
                            || e.to_string() == gone().to_string();
                        if ends {
                            lock(fatal).get_or_insert(e);
                        }
                        let _ = talk.with(|s| {
                            s.takes
                                .retain(|t| t.n != n || !t.clip.as_os_str().is_empty());
                            if !ends {
                                s.note(format!("Couldn't make {name}."));
                            }
                        });
                    }
                    let finished = done.fetch_add(1, Ordering::Relaxed) + 1;
                    let _ = talk.with(|s| s.percent = finished * 100 / total as u32);
                });
            }
        });
        let fatal = lock(&fatal).take();
        fatal.map_or(Ok(()), Err)
    }

    fn make(&mut self, mut take: Take, make: String, parts: Vec<Part>) -> Reply<()> {
        let thought = self.think(Want {
            items: vec![text(&make)],
            need: true,
            parts,
            ..Want::default()
        })?;
        let parts = thought.parts.ok_or_else(nonsense)?;
        take.rename(&thought.title, &thought.zh);
        let sheet = self.sheet(&thought.clip, &parts)?;
        let measured = draw::measure(&parts);
        take.set(parts, thought.clip, sheet, measured);
        take.phase = "checking";
        self.replace(&take)?;
        let mut words = None;
        if let Err(e) = self.see(&mut take, &mut words, false) {
            if self.control.stopped() {
                return Err(e);
            }
            self.with(|s| s.note(format!("Codex could not check {}. {e}", take.name)))?;
        }
        take.phase = "ready";
        self.replace(&take)?;
        self.with(|s| {
            if !thought.reply.is_empty() {
                s.add(Message {
                    text: thought.reply,
                    tags: vec![take.label()],
                    ..Message::default()
                });
            }
        })
    }

    fn replace(&self, take: &Take) -> Reply<()> {
        self.with(|s| {
            if let Some(old) = s.takes.iter_mut().find(|t| t.n == take.n) {
                *old = take.clone();
            }
        })
    }

    fn chat(&mut self, items: Vec<Value>, message: Option<u32>) -> Reply<()> {
        let (number, parts) = self.with(|s| {
            let parts = s.chosen().map(|t| t.parts.clone());
            (s.chosen, parts.unwrap_or_default())
        })?;
        let thought = self.think(Want {
            items,
            catch: Some(true),
            message,
            parts,
            number,
            numbers: true,
            keep_words: true,
            ..Want::default()
        })?;
        let words = thought.words;
        let Some(parts) = thought.parts else {
            if let Some(words) = words {
                self.with(|s| s.commit(thought.message, |s| s.words = words))?;
            }
            return Ok(());
        };
        let sheet = self.sheet(&thought.clip, &parts)?;
        let measured = draw::measure(&parts);
        self.with(|s| {
            s.commit(thought.message, |s| {
                if let Some(words) = words {
                    s.words = words;
                }
                let at = s.takes.iter().position(|t| t.n == thought.number);
                let at = at.unwrap_or_else(|| {
                    s.next += 1;
                    s.takes.push(Take::new(s.next, "", ""));
                    s.takes.len() - 1
                });
                let take = &mut s.takes[at];
                take.set(parts, thought.clip, sheet, measured);
                take.rename(&thought.title, &thought.zh);
                let (n, seen) = (take.n, scene(&take.parts));
                s.chosen = n;
                s.seen.chosen = n;
                s.seen.scenes.insert(n, seen);
            })
        })
    }

    fn turn_part(&mut self, id: &str, on: bool) -> Reply<()> {
        let Some(take) = self.with(|s| s.chosen().cloned())? else {
            return Ok(());
        };
        let mut parts = take.parts;
        let Some(part) = parts.iter_mut().find(|p| p.id == id) else {
            return Ok(());
        };
        part.on = on;
        let name = part.name.clone();
        let clip = self.draw(&parts, 0).map_err(|e| match e {
            Unfinished::Failed(e) => e,
            Unfinished::Faults(_) => Failure::failed(),
        })?;
        let sheet = self.sheet(&clip, &parts)?;
        let measured = draw::measure(&parts);
        self.with(|s| {
            let note = s.note(format!("{name} turned {}.", if on { "on" } else { "off" }));
            s.commit(Some(note), |s| {
                if let Some(t) = s.takes.iter_mut().find(|t| t.n == take.n) {
                    t.set(parts, clip, sheet, measured);
                }
                s.conversation = None;
            })
        })
    }
}

struct Start {
    kind: Kind,
    phase: &'static str,
    step: u8,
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
        state.job = Some(Job {
            control: control.clone(),
            kind: how.kind,
            mark: next_id(),
            before,
            reply: None,
        });
        state.phase = how.phase;
        state.step = how.step;
        state.steps = 3;
        state.percent = 0;
        state.since = Some(Instant::now());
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
        worker: false,
    };
    let retry = how.retry;
    let mut inner = lock(&app.inner);
    if inner.closing {
        return;
    }
    inner.workers.retain(|w| !w.is_finished());
    inner.workers.push(thread::spawn(move || {
        let result = work(&mut talk);
        let app = talk.app.state::<App>();
        let _ = talk.with(|s| {
            let Some(job) = s.job.take() else {
                return;
            };
            s.settle();
            if job.kind == Kind::Several {
                s.keep(&job);
            }
            s.step = 0;
            s.since = None;
            match result {
                Ok(()) => {
                    s.phase = if s.takes.is_empty() {
                        "stopped"
                    } else {
                        "ready"
                    }
                }
                Err(e) => {
                    app.log(&e);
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

pub fn chosen(app: &App, session: &str) -> Reply<Vec<Part>> {
    current(app)
        .filter(|c| c.session == session)
        .and_then(|c| {
            let state = lock(&c.state);
            state
                .chosen()
                .map(|t| t.parts.iter().filter(|p| p.on).cloned().collect())
        })
        .ok_or_else(Failure::failed)
}

pub fn view(app: &App) -> Value {
    let Some(check) = current(app) else {
        return Value::Null;
    };
    let s = lock(&check.state);
    let takes: Vec<Value> = s
        .takes
        .iter()
        .map(|t| json!({"n": t.n, "name": t.name, "zh": t.zh, "clip": t.clip, "phase": t.phase}))
        .collect();
    let chosen = s.chosen();
    let parts: Vec<Value> = chosen
        .into_iter()
        .flat_map(|t| &t.parts)
        .map(|p| {
            json!({
                "id": p.id, "name": p.name, "zh": p.zh,
                "box": p.area, "shape": p.shape, "on": p.on
            })
        })
        .collect();
    json!({
        "session": check.session, "phase": s.phase, "step": s.step, "steps": s.steps,
        "percent": s.percent, "seconds": s.since.map_or(0, |t| t.elapsed().as_secs()),
        "messages": s.messages, "takes": takes, "chosen": s.chosen, "parts": parts,
        "clip": chosen.map_or_else(PathBuf::new, |t| t.clip.clone()),
        "canUndo": !s.history.is_empty(), "words": s.words, "heard": s.heard, "error": s.error,
        "painting": !s.painting.is_empty()
    })
}

fn look(handle: &AppHandle, check: Arc<Check>, pick: Pick, count: usize) {
    let how = Start {
        kind: Kind::Look,
        phase: "look",
        step: 1,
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
    stop(&backend);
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
        "See my screenshot."
    } else {
        &said
    })];
    let mut label = String::new();
    let tags: Vec<String>;
    {
        let state = lock(&check.state);
        let picked: Vec<&Take> = request
            .takes
            .iter()
            .filter_map(|n| state.takes.iter().find(|t| t.n == *n))
            .collect();
        tags = picked.iter().map(|t| t.label()).collect();
        if !picked.is_empty() {
            let numbers: Vec<String> = picked.iter().map(|t| t.n.to_string()).collect();
            items.push(text(
                &prompt("TAG").replace("<NUMBERS>", &numbers.join(", ")),
            ));
        }
        let part = state
            .chosen()
            .and_then(|t| t.parts.iter().find(|p| p.id == request.part));
        if let Some(part) = part {
            label = format!("{} · ", part.name);
            items.push(text(&format!("[About the part \"{}\"]", part.name)));
        } else if let Some([x, y]) = request.pin {
            label = "This spot · ".into();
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
    let shown = format!("{label}{said}");
    let how = Start {
        kind: Kind::Chat,
        phase: "chat",
        step: 0,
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
    let found = lock(&check.state)
        .chosen()
        .and_then(|t| t.parts.iter().find(|p| p.id == request.part))
        .map(|p| (p.name.clone(), p.on));
    let Some((name, on)) = found else {
        return Ok(());
    };
    match request.act.as_str() {
        act @ ("on" | "off") => {
            let wanted = act == "on";
            if on != wanted {
                let how = Start {
                    kind: Kind::Part,
                    phase: "preview",
                    step: 0,
                    retry,
                };
                start(
                    &app,
                    check,
                    pick,
                    how,
                    |_| {},
                    move |talk| talk.turn_part(&request.part, wanted),
                );
            }
        }
        act @ ("more" | "less") => {
            let how = Start {
                kind: Kind::Chat,
                phase: "chat",
                step: 0,
                retry,
            };
            let note = format!("{} · {name}", if act == "more" { "More" } else { "Less" });
            let press = prompt("PRESS")
                .replace("<MORE or LESS>", &act.to_uppercase())
                .replace("<PART>", &name);
            start(
                &app,
                check,
                pick,
                how,
                |s| {
                    s.note(note);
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
        step: 0,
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
            s.note(format!("Copy Motion · {name}"));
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
    s.conversation = None;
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
