use crate::picture::{blocking, parse};
use crate::process::Control;
use crate::{lock, new_id, App, Failure, Reply, Result, TempFile};
use reqwest::header::HeaderMap;
use reqwest::{redirect::Policy, Client, Method, RequestBuilder};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, Url};
use tauri_plugin_opener::OpenerExt;

const AUTH: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN: &str = "https://oauth2.googleapis.com/token";
const API: &str = "https://www.googleapis.com/youtube/v3/";
const UPLOAD: &str = "https://www.googleapis.com/upload/youtube/v3/";
const CHUNK: u64 = 8 * 1024 * 1024;

fn client_id() -> Option<&'static str> {
    option_env!("YOUTUBE_CLIENT_ID").filter(|s| !s.is_empty())
}

fn client_secret() -> &'static str {
    option_env!("YOUTUBE_CLIENT_SECRET").unwrap_or("")
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Playlist {
    id: String,
    name: String,
    count: Option<u64>,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Channel {
    id: String,
    name: String,
    image: String,
    refresh: String,
    expired: bool,
    playlists: Vec<Playlist>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Store {
    synced_at: u64,
    channels: Vec<Channel>,
}

impl Store {
    pub fn load(data: &Path) -> Self {
        fs::read(data.join("youtube.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn save(&self, data: &Path) -> Result<()> {
        let (tmp, mut file) = TempFile::create(data, "youtube")?;
        serde_json::to_writer(&mut file, self)?;
        file.flush()?;
        drop(file);
        fs::rename(&tmp.0, data.join("youtube.json"))?;
        Ok(())
    }
}

fn change<T>(app: &App, edit: impl FnOnce(&mut Store) -> T) -> Result<T> {
    let mut store = lock(&app.youtube);
    let out = edit(&mut store);
    store.save(&app.data)?;
    Ok(out)
}

fn answer(app: &App) -> Value {
    let store = lock(&app.youtube);
    let available = client_id().is_some();
    let channels: Vec<Value> = store
        .channels
        .iter()
        .filter(|_| available)
        .map(|c| {
            json!({"id": c.id, "name": c.name, "image": c.image, "expired": c.expired, "playlists": c.playlists})
        })
        .collect();
    json!({"available": available, "syncedAt": store.synced_at, "channels": channels})
}

fn client() -> Result<Client> {
    Ok(Client::builder()
        .connect_timeout(Duration::from_secs(30))
        .timeout(Duration::from_secs(600))
        .redirect(Policy::none())
        .https_only(true)
        .build()?)
}

struct Got {
    status: u16,
    headers: HeaderMap,
    body: Vec<u8>,
}

fn send(control: &Control, request: RequestBuilder) -> Result<Got> {
    if control.stopped() {
        return Err("stopped".into());
    }
    let (tx, rx) = mpsc::channel();
    let task = tauri::async_runtime::spawn(async move {
        let answer = async {
            let response = request.send().await?;
            let status = response.status().as_u16();
            let headers = response.headers().clone();
            let body = response.bytes().await?.to_vec();
            Ok::<_, reqwest::Error>(Got {
                status,
                headers,
                body,
            })
        };
        let _ = tx.send(answer.await);
    });
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(got) => return got.map_err(|e| e.without_url().into()),
            Err(mpsc::RecvTimeoutError::Timeout) if !control.stopped() => {}
            Err(_) => {
                task.abort();
                return Err("stopped".into());
            }
        }
    }
}

fn form(pairs: &[(&str, &str)]) -> Result<String> {
    let url = Url::parse_with_params("https://form.invalid", pairs)?;
    Ok(url.query().unwrap_or("").to_owned())
}

fn base64url(bytes: &[u8]) -> String {
    const SET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut buffer = [0u8; 4];
        buffer[1..=chunk.len()].copy_from_slice(chunk);
        let number = u32::from_be_bytes(buffer);
        for i in 0..=chunk.len() {
            out.push(SET[(number >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

fn refusal(got: &Got) -> Failure {
    let body: Value = serde_json::from_slice(&got.body).unwrap_or_default();
    let reason = body["error"]["errors"][0]["reason"]
        .as_str()
        .or(body["error"].as_str())
        .unwrap_or("");
    match reason {
        "uploadLimitExceeded" | "quotaExceeded" | "rateLimitExceeded" => {
            Failure::new("upload_limit", "YouTube's daily limit reached. File kept.")
        }
        "invalid_grant" => Failure::new(
            "signed_out",
            "YouTube signed you out. Connect again in Profile.",
        ),
        _ => {
            let message = body["error"]["message"]
                .as_str()
                .or(body["error_description"].as_str())
                .map_or_else(|| format!("HTTP {}", got.status), str::to_owned);
            Failure::new("google", message.chars().take(300).collect::<String>())
        }
    }
}

fn token(client: &Client, control: &Control, pairs: &[(&str, &str)]) -> Result<Value> {
    let got = send(
        control,
        client
            .post(TOKEN)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(form(pairs)?),
    )?;
    if got.status != 200 {
        return Err(refusal(&got).into());
    }
    Ok(serde_json::from_slice(&got.body)?)
}

fn ours(url: &str) -> bool {
    Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https" && u.host_str().is_some_and(|h| h.ends_with(".googleapis.com"))
    })
}

struct Google<'a> {
    client: Client,
    control: &'a Control,
    refresh: String,
    access: String,
}

impl<'a> Google<'a> {
    fn open(control: &'a Control, refresh: String) -> Result<Self> {
        let mut google = Self {
            client: client()?,
            control,
            refresh,
            access: String::new(),
        };
        google.renew()?;
        Ok(google)
    }

    fn renew(&mut self) -> Result<()> {
        let id = client_id().ok_or("no YouTube client")?;
        let got = token(
            &self.client,
            self.control,
            &[
                ("client_id", id),
                ("client_secret", client_secret()),
                ("refresh_token", &self.refresh),
                ("grant_type", "refresh_token"),
            ],
        )?;
        self.access = got["access_token"]
            .as_str()
            .ok_or("missing access token")?
            .to_owned();
        Ok(())
    }

    fn request(
        &mut self,
        method: Method,
        url: &str,
        headers: &[(&str, String)],
        body: Vec<u8>,
    ) -> Result<Got> {
        if !ours(url) {
            return Err("unexpected address".into());
        }
        let mut renewed = false;
        loop {
            let mut request = self
                .client
                .request(method.clone(), url)
                .bearer_auth(&self.access)
                .header("Content-Length", body.len())
                .body(body.clone());
            for (name, value) in headers {
                request = request.header(*name, value);
            }
            let got = send(self.control, request)?;
            if got.status != 401 || renewed {
                return Ok(got);
            }
            renewed = true;
            self.renew()?;
        }
    }

    fn json(&mut self, method: Method, url: &str, body: Option<Value>) -> Result<Value> {
        let headers = [("Content-Type", "application/json; charset=UTF-8".to_owned())];
        let body = body.map(|b| b.to_string().into_bytes()).unwrap_or_default();
        let got = self.request(method, url, &headers, body)?;
        if !(200..300).contains(&got.status) {
            return Err(refusal(&got).into());
        }
        Ok(serde_json::from_slice(&got.body)?)
    }

    fn channel(&mut self) -> Result<Channel> {
        let found = self.json(
            Method::GET,
            &format!("{API}channels?part=snippet&mine=true"),
            None,
        )?;
        let item = &found["items"][0];
        let id = item["id"]
            .as_str()
            .ok_or_else(|| Failure::new("google", "This Google account has no YouTube channel."))?;
        let mut channel = Channel {
            id: id.to_owned(),
            name: item["snippet"]["title"].as_str().unwrap_or(id).to_owned(),
            image: item["snippet"]["thumbnails"]["default"]["url"]
                .as_str()
                .unwrap_or("")
                .to_owned(),
            refresh: self.refresh.clone(),
            expired: false,
            playlists: Vec::new(),
        };
        let mut page = String::new();
        loop {
            let found = self.json(
                Method::GET,
                &format!(
                    "{API}playlists?part=snippet,contentDetails&mine=true&maxResults=50{page}"
                ),
                None,
            )?;
            for item in found["items"].as_array().into_iter().flatten() {
                channel.playlists.push(Playlist {
                    id: item["id"].as_str().unwrap_or("").to_owned(),
                    name: item["snippet"]["title"].as_str().unwrap_or("").to_owned(),
                    count: item["contentDetails"]["itemCount"].as_u64(),
                });
            }
            match found["nextPageToken"].as_str() {
                Some(next) => page = format!("&{}", form(&[("pageToken", next)])?),
                None => break,
            }
        }
        Ok(channel)
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn unfinished() -> Failure {
    Failure::new("sign_in", "Sign-in didn't finish.")
}

fn reply(stream: &mut TcpStream, status: &str, text: &str) {
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
        text.len()
    );
}

fn wait_for_code(
    app: &App,
    listener: &TcpListener,
    control: &Control,
    state: &str,
) -> Result<String> {
    let deadline = Instant::now() + Duration::from_secs(300);
    loop {
        if control.stopped() || Instant::now() > deadline {
            return Err(unfinished().into());
        }
        let mut stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut line = String::new();
        if BufReader::new((&stream).take(8192))
            .read_line(&mut line)
            .is_err()
        {
            continue;
        }
        let path = line.split_whitespace().nth(1).unwrap_or("/");
        let Ok(url) = Url::parse(&format!("http://127.0.0.1{path}")) else {
            continue;
        };
        let value = |key: &str| {
            url.query_pairs()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.into_owned())
        };
        if value("state").as_deref() != Some(state) {
            reply(&mut stream, "404 Not Found", "");
            continue;
        }
        reply(
            &mut stream,
            "200 OK",
            app.language().pick(
                "You can close this page and go back to Video Cutter.",
                "现在可以关掉这个网页，回到 Video Cutter。",
            ),
        );
        return value("code").ok_or_else(|| unfinished().into());
    }
}

fn sign_in(handle: &AppHandle, app: &App, control: &Control) -> Result<()> {
    let id = client_id().ok_or("no YouTube client")?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let redirect = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
    let verifier = format!("{}{}", new_id(), new_id());
    let challenge = base64url(&Sha256::digest(verifier.as_bytes()));
    let state = new_id();
    let url = Url::parse_with_params(
        AUTH,
        &[
            ("client_id", id),
            ("redirect_uri", &redirect),
            ("response_type", "code"),
            ("scope", "https://www.googleapis.com/auth/youtube"),
            ("access_type", "offline"),
            ("prompt", "consent select_account"),
            ("state", &state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
        ],
    )?;
    handle.opener().open_url(url.as_str(), None::<&str>)?;
    let code = wait_for_code(app, &listener, control, &state)?;
    let got = token(
        &client()?,
        control,
        &[
            ("client_id", id),
            ("client_secret", client_secret()),
            ("code", &code),
            ("code_verifier", &verifier),
            ("grant_type", "authorization_code"),
            ("redirect_uri", &redirect),
        ],
    )?;
    let refresh = got["refresh_token"]
        .as_str()
        .ok_or("missing refresh token")?;
    let channel = Google::open(control, refresh.to_owned())?.channel()?;
    change(app, |store| {
        store.synced_at = now();
        match store.channels.iter_mut().find(|c| c.id == channel.id) {
            Some(old) => *old = channel,
            None => store.channels.push(channel),
        }
    })
}

fn failure(app: &App, e: Box<dyn std::error::Error + Send + Sync>) -> Failure {
    match e.downcast_ref::<Failure>() {
        Some(f) if f.code == "google" => Failure::new("google", format!("YouTube: {f}")),
        Some(f) => f.clone(),
        None => {
            app.log(e);
            Failure::new("google", "YouTube did not answer. Try again.")
        }
    }
}

#[tauri::command]
pub fn youtube_state(app: AppHandle) -> Value {
    answer(&app.state::<App>())
}

#[tauri::command]
pub async fn youtube_connect(app: AppHandle) -> Reply<Value> {
    let control = app.state::<App>().new_sign_in();
    blocking(move || {
        let backend = app.state::<App>();
        sign_in(&app, &backend, &control).map_err(|e| {
            if control.stopped() {
                unfinished()
            } else {
                failure(&backend, e)
            }
        })?;
        Ok(answer(&backend))
    })
    .await
}

#[tauri::command]
pub async fn youtube_sync(app: AppHandle) -> Reply<Value> {
    blocking(move || {
        let backend = app.state::<App>();
        let known: Vec<(String, String)> = lock(&backend.youtube)
            .channels
            .iter()
            .map(|c| (c.id.clone(), c.refresh.clone()))
            .collect();
        if known.is_empty() || client_id().is_none() {
            return Ok(answer(&backend));
        }
        let control = &backend.background;
        let found: Vec<_> = std::thread::scope(|scope| {
            let jobs: Vec<_> = known
                .into_iter()
                .map(|(id, refresh)| {
                    let job = scope.spawn(move || Google::open(control, refresh)?.channel());
                    (id, job)
                })
                .collect();
            jobs.into_iter()
                .map(|(id, job)| {
                    let result = job.join().unwrap_or_else(|_| Err("sync stopped".into()));
                    (id, result)
                })
                .collect()
        });
        let mut problem = None;
        change(&backend, |store| {
            for (id, result) in found {
                let Some(old) = store.channels.iter_mut().find(|c| c.id == id) else {
                    continue;
                };
                match result {
                    Ok(channel) if channel.id == id => *old = channel,
                    Ok(_) => problem = Some("YouTube answered for another channel.".into()),
                    Err(e)
                        if e.downcast_ref::<Failure>()
                            .is_some_and(|f| f.code == "signed_out") =>
                    {
                        old.expired = true
                    }
                    Err(e) => problem = Some(e),
                }
            }
            if problem.is_none() {
                store.synced_at = now();
            }
        })
        .map_err(|e| backend.fail(e))?;
        match problem {
            Some(e) => Err(failure(&backend, e)),
            None => Ok(answer(&backend)),
        }
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IdBody {
    id: String,
}

#[tauri::command]
pub fn youtube_disconnect(app: AppHandle, body: Value) -> Reply<Value> {
    let IdBody { id } = parse(body)?;
    let backend = app.state::<App>();
    change(&backend, |store| store.channels.retain(|c| c.id != id)).map_err(|e| backend.fail(e))?;
    Ok(answer(&backend))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct UploadBody {
    channel: String,
    playlists: Vec<String>,
    new_playlists: Vec<String>,
    publish_at: String,
    delete_after: bool,
    title: String,
    description: String,
    tags: Vec<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadView {
    channel_name: String,
    lists: Vec<String>,
    publish_at: String,
    video_id: String,
    pub deleted: bool,
    note: String,
}

pub struct Upload {
    channel: String,
    channel_name: String,
    playlists: Vec<(String, String)>,
    new: Vec<String>,
    publish_at: String,
    pub delete_after: bool,
    title: String,
    description: String,
    tags: Vec<String>,
    thumbnail: Vec<u8>,
    session: Option<String>,
    video: Option<String>,
    added: Vec<String>,
    notes: Vec<&'static str>,
}

fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, '<' | '>'))
        .collect::<String>()
        .trim()
        .to_owned()
}

fn fitting(tags: &[String]) -> Vec<String> {
    let mut used = 0;
    tags.iter()
        .map(|t| clean(t).replace(',', " "))
        .filter(|t| !t.is_empty())
        .take_while(|t| {
            used += t.chars().count() + if t.contains(' ') { 3 } else { 1 };
            used <= 500
        })
        .collect()
}

impl Upload {
    pub fn new(app: &App, body: UploadBody, thumbnail: Vec<u8>) -> Reply<(Self, UploadView)> {
        let store = lock(&app.youtube);
        let channel = store
            .channels
            .iter()
            .find(|c| c.id == body.channel)
            .ok_or_else(Failure::failed)?;
        let title: String = clean(&body.title).chars().take(100).collect();
        let mut description = clean(&body.description);
        while description.len() > 5000 {
            description.pop();
        }
        if title.is_empty()
            || body.publish_at.is_empty()
            || body.publish_at.len() > 40
            || client_id().is_none()
        {
            return Err(Failure::failed());
        }
        let playlists = channel
            .playlists
            .iter()
            .filter(|p| body.playlists.contains(&p.id))
            .map(|p| (p.id.clone(), p.name.clone()))
            .collect();
        let upload = Self {
            channel: channel.id.clone(),
            channel_name: channel.name.clone(),
            playlists,
            new: body
                .new_playlists
                .iter()
                .map(|n| clean(n).chars().take(150).collect::<String>())
                .filter(|n| !n.is_empty())
                .take(10)
                .collect(),
            publish_at: body.publish_at,
            delete_after: body.delete_after,
            title,
            description,
            tags: fitting(&body.tags),
            thumbnail,
            session: None,
            video: None,
            added: Vec::new(),
            notes: Vec::new(),
        };
        let view = upload.view();
        Ok((upload, view))
    }

    pub fn view(&self) -> UploadView {
        UploadView {
            channel_name: self.channel_name.clone(),
            lists: self
                .playlists
                .iter()
                .map(|p| p.1.clone())
                .chain(self.new.iter().cloned())
                .collect(),
            publish_at: self.publish_at.clone(),
            video_id: self.video.clone().unwrap_or_default(),
            deleted: false,
            note: self.notes.join(" "),
        }
    }

    fn create_lists(&mut self, app: &App, google: &mut Google) -> Result<()> {
        while let Some(name) = self.new.first().cloned() {
            let made = google.json(
                Method::POST,
                &format!("{API}playlists?part=snippet,status"),
                Some(json!({"snippet": {"title": name}, "status": {"privacyStatus": "public"}})),
            )?;
            let id = made["id"].as_str().ok_or("missing playlist id")?.to_owned();
            self.description = self
                .description
                .replacen("list=NEW", &format!("list={id}"), 1);
            self.new.remove(0);
            self.playlists.push((id.clone(), name.clone()));
            change(app, |store| {
                if let Some(channel) = store.channels.iter_mut().find(|c| c.id == self.channel) {
                    channel.playlists.push(Playlist {
                        id,
                        name,
                        count: Some(0),
                    });
                }
            })?;
        }
        Ok(())
    }

    fn start(&self, google: &mut Google, size: u64) -> Result<String> {
        let body = json!({
            "snippet": {
                "title": self.title, "description": self.description, "tags": self.tags,
                "categoryId": "10", "defaultLanguage": "en"
            },
            "status": {
                "privacyStatus": "private", "publishAt": self.publish_at,
                "selfDeclaredMadeForKids": false, "containsSyntheticMedia": false
            }
        });
        let headers = [
            ("Content-Type", "application/json; charset=UTF-8".to_owned()),
            ("X-Upload-Content-Length", size.to_string()),
            ("X-Upload-Content-Type", "video/mp4".to_owned()),
        ];
        let got = google.request(
            Method::POST,
            &format!("{UPLOAD}videos?uploadType=resumable&part=snippet,status"),
            &headers,
            body.to_string().into_bytes(),
        )?;
        if got.status != 200 {
            return Err(refusal(&got).into());
        }
        got.headers
            .get("location")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
            .ok_or("missing upload address".into())
    }

    fn transfer(
        &mut self,
        google: &mut Google,
        path: &Path,
        progress: &mut impl FnMut(&'static str, u32),
    ) -> Result<String> {
        let mut file = File::open(path)?;
        let size = file.metadata()?.len();
        let mut ask = self.session.is_some();
        let mut restarted = false;
        let (mut position, mut tries) = (0u64, 0u32);
        loop {
            let address = match &self.session {
                Some(address) => address.clone(),
                None => {
                    let address = self.start(google, size)?;
                    self.session = Some(address.clone());
                    (position, ask) = (0, false);
                    address
                }
            };
            let mut chunk = Vec::new();
            let range = if ask {
                format!("bytes */{size}")
            } else {
                file.seek(SeekFrom::Start(position))?;
                (&mut file).take(CHUNK).read_to_end(&mut chunk)?;
                if chunk.is_empty() {
                    return Err("the video file changed".into());
                }
                format!(
                    "bytes {position}-{}/{size}",
                    position + chunk.len() as u64 - 1
                )
            };
            let problem: Box<dyn std::error::Error + Send + Sync> =
                match google.request(Method::PUT, &address, &[("Content-Range", range)], chunk) {
                    Ok(got) => match got.status {
                        200 | 201 => {
                            let made: Value = serde_json::from_slice(&got.body)?;
                            let id = made["id"].as_str().ok_or("missing video id")?;
                            return Ok(id.to_owned());
                        }
                        308 => {
                            let next = got
                                .headers
                                .get("range")
                                .and_then(|v| v.to_str().ok())
                                .and_then(|v| v.rsplit_once('-'))
                                .and_then(|(_, end)| end.parse::<u64>().ok())
                                .map_or(0, |end| end + 1);
                            if next > position {
                                tries = 0;
                            } else if !ask {
                                tries += 1;
                                if tries > 5 {
                                    return Err("YouTube takes no more data".into());
                                }
                            }
                            (position, ask) = (next, false);
                            progress("upload", (position * 100 / size.max(1)) as u32);
                            continue;
                        }
                        404 if !restarted => {
                            restarted = true;
                            self.session = None;
                            continue;
                        }
                        500 | 502 | 503 | 504 => refusal(&got).into(),
                        _ => return Err(refusal(&got).into()),
                    },
                    Err(e) if e.is::<reqwest::Error>() => e,
                    Err(e) => return Err(e),
                };
            if tries >= 5 {
                return Err(problem);
            }
            let resume = Instant::now() + Duration::from_secs(1 << tries);
            while Instant::now() < resume {
                if google.control.stopped() {
                    return Err("stopped".into());
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            tries += 1;
            ask = true;
        }
    }

    fn run(
        &mut self,
        app: &App,
        control: &Control,
        file: &Path,
        mut progress: impl FnMut(&'static str, u32),
    ) -> Result<()> {
        let refresh = lock(&app.youtube)
            .channels
            .iter()
            .find(|c| c.id == self.channel)
            .map(|c| c.refresh.clone())
            .ok_or_else(|| {
                Failure::new(
                    "signed_out",
                    "YouTube signed you out. Connect again in Profile.",
                )
            })?;
        let google = &mut Google::open(control, refresh)?;
        self.notes.clear();
        self.create_lists(app, google)?;
        let id = match &self.video {
            Some(id) => id.clone(),
            None => {
                let id = self.transfer(google, file, &mut progress)?;
                self.session = None;
                self.video = Some(id.clone());
                id
            }
        };
        progress("confirm", 100);
        let got = google.request(
            Method::POST,
            &format!("{UPLOAD}thumbnails/set?videoId={id}&uploadType=media"),
            &[("Content-Type", "image/jpeg".to_owned())],
            self.thumbnail.clone(),
        );
        if !got.as_ref().is_ok_and(|g| g.status == 200) {
            if let Err(e) = got {
                app.log(e);
            }
            self.notes
                .push("YouTube did not take the thumbnail. Add it in YouTube Studio.");
        }
        let mut missed = false;
        for (list, _) in &self.playlists {
            if self.added.contains(list) {
                continue;
            }
            let item = json!({"snippet": {"playlistId": list, "resourceId": {"kind": "youtube#video", "videoId": id}}});
            match google.json(
                Method::POST,
                &format!("{API}playlistItems?part=snippet"),
                Some(item),
            ) {
                Ok(_) => self.added.push(list.clone()),
                Err(e) => {
                    app.log(e);
                    missed = true;
                }
            }
        }
        if missed {
            self.notes
                .push("Not added to every playlist. Add it in YouTube Studio.");
        }
        let found = google.json(
            Method::GET,
            &format!("{API}videos?part=status&id={id}"),
            None,
        )?;
        let status = found["items"][0]["status"]["uploadStatus"]
            .as_str()
            .unwrap_or("missing");
        if !matches!(status, "uploaded" | "processed") {
            return Err(Failure::new("google", format!("YouTube says: {status}.")).into());
        }
        Ok(())
    }
}

pub fn publish(
    app: &App,
    control: &Control,
    upload: &mut Upload,
    file: &Path,
    progress: impl FnMut(&'static str, u32),
) -> Result<()> {
    upload.run(app, control, file, progress).map_err(|e| {
        app.log(&e);
        let message = match e.downcast_ref::<Failure>() {
            Some(f) if f.code == "signed_out" => {
                if let Err(e) = change(app, |store| {
                    if let Some(c) = store.channels.iter_mut().find(|c| c.id == upload.channel) {
                        c.expired = true;
                    }
                }) {
                    app.log(e);
                }
                return e;
            }
            Some(f) if f.code != "google" => return e,
            Some(f) => f.to_string(),
            None => e.to_string(),
        };
        Failure::new(
            "upload_failed",
            format!("The upload failed. The file is kept. {message}"),
        )
        .into()
    })
}
