# Plan: Build Moving Picture and Still Picture (one phase)

Status: approved by owner on 2026-12-13 ("create a plan … assign to Sonnet … push to main")
Design: `261212-plan-moving-picture.md` (decisions M1-M14). Look: `tmp/private/moving-picture-mock.html` (git-ignored, on disk).
Version: 2.3.0

## Rules for this build

- No comments in source. No tests, no test files, no test modules.
- Only the crates already in `src-tauri/Cargo.toml`. No npm, no frontend build.
- Pass tools an argument list. Never build a shell string.
- **Do not change the update feature.** See "Do not touch" below. Nothing about checking, downloading, installing, the `updated` marker, the update note or the reopen may change.
- The Cut YouTube flow must keep working exactly as today.

## Do not touch

These must stay byte-identical:

- `src-tauri/src/main.rs`:
  - `fetch_update`, `updating`, `check_update`, `download_update`, `start_update`, `install_update`, `request_close`, `focus_window`
  - `UpdateState`, `App::load`'s marker and version logic, `App::save`
  - the commands `state`, `stop`, `settings`, `choose_folder`, `open` (state only gains one key, see below)
  - the plugin list in `main()` and the order `App::load` → `tools::start_prepare` → `check_update`
- `src-tauri/src/tools.rs`: the whole file.
- `src-tauri/src/job.rs`: everything except making `create_output` `pub(crate)`.
- `src-tauri/tauri.conf.json`: everything except the main window's `width` (see below). `plugins.updater` and `bundle` stay as they are.
- `.github/workflows/release.yml`.
- `web/index.html`:
  - every existing `id`, the update note markup (`#check-update`, `#update-note`, `#update-icon`, `#update-text`, `#update-now`, `#update-meter`)
  - the existing functions, except the two small edits listed below

## What changes

| File | Change |
|---|---|
| `src-tauri/Cargo.toml` | `version = "2.3.0"`. Nothing else. `Cargo.lock` follows by itself. |
| `src-tauri/tauri.conf.json` | Main window `"width": 1120`. Nothing else. |
| `src-tauri/capabilities/default.json` | `"permissions": ["core:event:default"]`, so the page can hear Tauri's file-drop event. |
| `src-tauri/textures/*.png` | Already added: `motes_far`, `motes_near`, `rain_far`, `rain_near`, `steam_mask`, `steam_tex`, `water_raw` (from `make_loop.py`). |
| `web/guide.jpg` | Already added: the turntable picture, 320x180, for the Guide. |
| `src-tauri/src/process.rs` | Split `App::run` into `run` + `run_with` (below). Behaviour of `run` and `output` stays the same. |
| `src-tauri/src/job.rs` | `fn create_output` → `pub(crate) fn create_output`. Nothing else. |
| `src-tauri/src/main.rs` | `mod picture;`, `Inner.pictures`, `Inner::running`, `state` key, `quit` stops pictures, new commands in `generate_handler!`. Exact edits below. |
| `src-tauri/src/picture.rs` | New. Everything for the two picture tabs. |
| `web/index.html` | Tabs, the two new tabs, the chat, the Guide, the picture job list. Existing Cut YouTube card unchanged. |
| `CLAUDE.md` | Add this plan and `261212-plan-moving-picture.md` to the plan list; add the picture facts (below). |

### `process.rs`

`run` keeps its signature. Its body becomes:

```rust
let mut cmd = Command::new(self.bin(name));
cmd.args(args);
self.run_with(control, dir, cmd, name, None, event)
```

`pub fn run_with(&self, control: &Control, dir: Option<&Path>, mut cmd: Command, name: &str, input: Option<&[u8]>, event: impl FnMut(Event) -> Result<()>) -> Result<()>` holds today's body. It has three differences:

1. It does not call `Command::new` or `.args`; the caller already did.
2. stdin is `Stdio::piped()` when `input` is `Some`, else `Stdio::null()`.
3. Inside the existing `thread::scope`, when there is input, spawn one more scoped thread that writes it to `child.stdin.take()` and then drops the pipe. Ignore write errors.

Logging, process group, Windows flags, control registration, the kill on error, the `denied` check and the final error text stay exactly as now.

### `main.rs` (exact edits, nothing more)

1. `mod picture;` next to the other `mod` lines.
2. In `Inner`, add a field `pictures: Vec<Arc<picture::PictureTask>>`, and set `pictures: Vec::new()` in `App::load`.
3. `Inner::running`:
   `self.jobs.iter().any(|j| j.running()) || self.pictures.iter().any(|p| p.running())`.
   This keeps today's update dialog ("Updating stops your downloads…") and close dialog correct while a picture job runs.
4. `state`: add the key `"pictures"`, built the same way as `"jobs"` (each `lock(&p.view).clone()`). Every other key stays.
5. `quit`: next to `let jobs = inner.jobs.clone();`, add `let pictures = inner.pictures.clone();`. In the spawned thread, right after the `for job in &jobs` loop, add `for picture in &pictures { picture.control.stop(&backend); }`. Nothing else in `quit` changes.
6. `generate_handler!`: append the picture commands listed below after `install_update`.

## `picture.rs`

### Constants

- `IMAGES = ["png","jpg","jpeg","webp","bmp","tif","tiff"]`
- `VIDEOS = ["mp4","mov","m4v","mkv","webm","avi"]`
- `SONGS = ["mp3","m4a","m4b","aac","wav","aif","aiff","flac","opus","ogg","oga","wma","caf"]`

Extensions are compared lowercase.

`MOVES = ["spin","glow","flicker","steam","breathe","sway","ripple"]`.

`TEXTURES: [(&str, &[u8]); 7]` uses `include_bytes!("../textures/<name>.png")`. Before any render, each texture is written to `<cache>/textures/<name>.png` if that file is missing or its size differs.

### Sessions

A session is one chosen picture.

- Folder: `<cache>/thumbs/pic-<id>/`. `<cache>/thumbs` is already readable by the page (`App::load` grants it) and is cleared at start.
- `<id>` comes from `crate::new_id()`. Every command that takes `session` checks that it is 32 hex characters and that the folder exists; otherwise `Failure::failed()`.
- Files in it:
  - `picture.png`: always 1920x1080
  - `name.txt`: the original file name without extension
  - `shot-N.<ext>`: screenshots
  - `preview-N.mp4`: preview clips
  - `schema.json`, `answer.json`, `prompt.txt`: AI files

### Data (serde, camelCase to the page)

```rust
struct Spot { name: String, #[serde(rename = "move")] kind: String, #[serde(rename = "box")] area: [f64; 4], #[serde(default)] off: bool }
struct Scene { #[serde(default)] spots: Vec<Spot>, #[serde(default)] dust: bool, #[serde(default)] zoom: bool, #[serde(default)] rain: bool }
struct Answer { reply: String, spots: Vec<Spot>, dust: bool, zoom: bool, rain: bool }
```

Spots serialise `box` as whole numbers and leave out `off` when it is false.

`fn check(raw: &Value) -> Option<Answer>` reads leniently (extra keys are fine) and returns `None` when:
- `spots` is missing or holds more than 12 items
- a spot has an empty `name` or a `move` not in `MOVES`
- a `box` is not 4 numbers
- a rounded box has `w < 8`, `h < 8`, `x < 0`, `y < 0`, `x + w > 1920` or `y + h > 1080`

Names are trimmed to 40 characters and `reply` to 600. `dust` and `zoom` default to true and `rain` to false when missing.

### Commands

The page calls them through the existing `api()` helper, so each takes `body: Value` with `#[serde(deny_unknown_fields)]`. The one exception is `paste_shot`.

Use `tauri::async_runtime::spawn_blocking` for anything that runs a tool, like `job::lookup`. Every ffmpeg/ffprobe call uses `app.background`.

When `!inner.tools.ready`, a command that runs ffmpeg returns `Failure::new("not_ready", "Video tools are still getting ready.")`.

| Command | Body | Returns | Does |
|---|---|---|---|
| `pick_files` | `{kind}`: `"media"`, `"music"` or `"shots"` | `Vec<String>`, empty when cancelled | `app.dialog().file().add_filter(..).blocking_pick_files()` in `spawn_blocking`, like `choose_folder`. media = images + videos + songs, music = songs + videos, shots = images. |
| `load_picture` | `{path}` | `{session, name, picture, fromVideo}` | Check the path is absolute, a file, with an image or video extension. `.m4p` → `Failure::new("protected","This file is protected and can't be used.")`. Make the session folder. For a video: ffprobe `format=duration`, then ffmpeg `-ss <duration/2>` before `-i`. Then `-vf scale=1920:1080:force_original_aspect_ratio=increase:flags=lanczos,crop=1920:1080,setsar=1 -frames:v 1 -update 1 picture.png`. If ffmpeg fails: `Failure::new("bad_picture","This picture can't be opened.")` (videos: "Can't take a picture from this video."). Write `name.txt`. `picture` is the full path of `picture.png`. |
| `media_info` | `{paths}`, at most 200 | `[{path, name, seconds, sound}]` | Per path: absolute file with a song or video extension, else skip it. ffprobe `-v error -show_entries format=duration:stream=codec_type -of json`. `sound` = any stream is `audio`. `name` = file name. |
| `add_shot` | `{session, path}` | `{name, path}` | Image extension only. Copy to `shot-N.<ext>` (N = next number, at most 20 per session). |
| `paste_shot` | raw bytes, header `session` | `{name, path}` | `fn paste_shot(app: AppHandle, request: tauri::ipc::Request<'_>)`. The body must be `InvokeBody::Raw`, at most 20 MB, and start with the PNG (`89 50 4E 47`) or JPEG (`FF D8 FF`) magic bytes. Saved like `add_shot`. |
| `ai_tools` | none | `{codex: bool, claude: bool}` | `find_ai("codex")`, `find_ai("claude")`. |
| `ask` | `{session, ai, message, history, current, pins, shots}` | `Answer` | See "AI runner". |
| `question` | same as `ask` without `ai` | `String` | The prompt for any AI (`attached = true`). |
| `check_answer` | `{text}` | `Answer` | Take the text from the first `{` to the last `}`, parse it, then `check`. Failure: `Failure::new("bad_answer","This doesn't look like the AI's answer. Copy all of it and try again.")`. |
| `reveal_picture` | `{session}` | `()` | `app.opener().reveal_item_in_dir(<session>/picture.png)`. |
| `preview` | `{session, scene}` | `String`, the mp4 path | Delete older `preview-*.mp4` files in the session, render a new `preview-N.mp4` (see "Render"). |
| `start_picture` | `{session, kind, scene, songs}` | `PictureJob` | See "Jobs". |
| `stop_picture` | `{id}` | `()` | Find in `inner.pictures`, `control.stop(&app)`. |
| `open_picture` | `{id, file}` (`file` optional) | `()` | Same rules as `open`, on a picture job: the folder, or reveal one of its listed files. |

Body field types:
- `history`: `[{role: "user"|"ai", text}]`, at most the last 10 are used.
- `current`: `Scene` or null.
- `pins`: `[[x, y]]` in 1920x1080 pixels, at most 3.
- `shots`: `shot-N.<ext>` names in the session folder, at most 4. Check each is a plain file name in the session folder.

### AI runner

`find_ai(name) -> Option<PathBuf>`:
- Where to look, in order:
  - every directory in `PATH`
  - `/opt/homebrew/bin`, `/usr/local/bin`, `~/.local/bin`, `~/.npm-global/bin`, `~/.bun/bin`, `~/.volta/bin`
  - every `~/.nvm/versions/node/*/bin`
  - on Windows: `%APPDATA%\npm` and `%USERPROFILE%\.local\bin`
- File names: `name` (Unix); `name.exe`, then `name.cmd` (Windows).
- Return the first one that is a file.

The command's `PATH` env is:
- the tool's own folder,
- then `/opt/homebrew/bin:/usr/local/bin` (Unix only),
- then the app's `PATH`.

This lets npm-installed tools find `node` when the app was opened from Finder.

Run in the session folder with `run_with`, with the prompt as stdin. In the event callback, return an error after 180 s on a `Tick`; this kills the tool.

- **Codex**: `codex exec --skip-git-repo-check --ephemeral --color never -s read-only --output-schema schema.json -o answer.json -i picture.png [-i shot-N.png …] -`. Read `answer.json`.
- **Claude Code**: `claude -p --output-format json --no-session-persistence --allowedTools Read --json-schema <schema.json text>`. Parse stdout as JSON. Use `structured_output` when it is an object; otherwise parse `result` as JSON. `is_error: true` is a failure.

Results:
- Tool not found: `Failure::new("no_ai","<Codex|Claude Code> isn't installed. Choose Other AI.")`.
- Run fails or times out: `Failure::new("ai_failed","The AI didn't answer. Check that it is signed in, then press Ask Again.")`.
- `check` fails: `Failure::new("bad_answer","The AI's answer didn't make sense. Ask again.")`.
- Log the tool's stderr through the normal log, as `run_with` already does.

`schema.json` (tested with both tools on 2026-12-13):

```json
{"type":"object","additionalProperties":false,"required":["reply","spots","dust","zoom","rain"],"properties":{"reply":{"type":"string"},"spots":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["name","move","box"],"properties":{"name":{"type":"string"},"move":{"type":"string","enum":["spin","glow","flicker","steam","breathe","sway","ripple"]},"box":{"type":"array","items":{"type":"integer"}}}}},"dust":{"type":"boolean"},"zoom":{"type":"boolean"},"rain":{"type":"boolean"}}}
```

Prompt, first part (always). `<WHERE>` is "the file picture.png in the current folder" for Codex and Claude Code, and "attached" for `question`:

```
You help turn one still picture into a calm looping video. The picture is <WHERE>. It is 1920x1080 pixels.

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
```

Second part, only when `message` is not empty or `current` is not null:

```

The current answer is:
<current as JSON; switched-off spots have "off": true>

The chat so far:
User: <text>
AI: <text>

The user now says: <message>
The user pointed at these places on the picture: Spot 1 at (x, y), Spot 2 at (x, y).
The user added these screenshots: shot-1.png, shot-2.png. Look at them; they show the part they mean or an example.

Change the current answer to do what the user asks and return the whole new answer. Keep everything the user did not ask to change, including parts that are switched off. If they ask for a move that is not in the list, say so in "reply" and use the closest move. Pointed places are pixel positions on the 1920x1080 picture; box the real part around each point.
```

Leave out the chat block when the history is empty, the pointed line when there are no pins, and the screenshots line when there are no shots.

### Render (one builder for preview and loop)

`fn graph(scene: &Scene, preview: bool) -> (String, Vec<&'static str>)` returns the `-filter_complex_script` text and the texture names in input order. Input `0` is `picture.png`; textures are inputs 1, 2, …. Each input is `-loop 1 -framerate 24 -i <path>`. The same texture may appear more than once; every use adds a new input.

Spots with `off: true` are skipped. `w,h,x,y` are the rounded box values. `<E(p)>` is `a='255*min(1,min(min(X,W-X),min(Y,H-Y))/p)'`. Lines end with `;` and are joined with `\n`. This builder was tested on the pinned ffmpeg 6.0: all seven moves plus dust, zoom and rain on `vinyl.png`, 48 frames in 8.1 s, each region moving and a still region unchanged (0.07 average difference).

1. `[0]format=rgba,split=<C+1>[b0][s0]…[s<C-1>];` where `C` = the number of spots with move spin, breathe, sway or ripple. `split=1[b0]` is fine. Each such spot takes the next `[sK]`.
2. For spot number `i` (0-based over the spots in use), make the layer `[l<i>]`, then `[b<i>][l<i>]overlay=x=<ox>:y=<oy>:format=auto[b<i+1>];`. `ox,oy` = `x,y` unless stated.
   - **spin**:
     `[sK]crop=w:h:x:y,scale=w:w,rotate=a='2*PI*33*t/60':c=none,scale=w:h,geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':a='255*clip((1-R)/0.04,0,1)*clip((R-0.1)/0.03,0,1)'[l<i>];`
     where `R` is `hypot((X-W/2)/(W/2),(Y-H/2)/(H/2))`. The centre stays unrotated (the spindle) and the edge fades.
   - **breathe**, with `B` = `(1+0.022*(0.5+0.5*sin(2*PI*T/4)))`:
     `[sK]crop=w:h:x:y,geq=r='r(X,H-(H-Y)/B)':g='g(X,H-(H-Y)/B)':b='b(X,H-(H-Y)/B)':a='255*min(1,min(X,W-X)/25)*min(1,min(Y,H-Y)/18)'[l<i>];`
   - **sway**:
     `[sK]crop=w:h:x:y,geq=r='r(clip(X+6*sin(2*PI*T/3+Y/30),0,W-1),Y)':g='g(clip(X+6*sin(2*PI*T/3+Y/30),0,W-1),Y)':b='b(clip(X+6*sin(2*PI*T/3+Y/30),0,W-1),Y)':<E(30)>[l<i>];`
   - **ripple** (texture `water_raw`, input `n`):
     `[sK]crop=w:h:x:y,format=gbrp[wb<i>];[n]format=gray,scale=w:h,split=2[wx<i>][wy<i>];[wx<i>]scroll=horizontal=0.002083333,lut=c0='clip(128+(val-125)*0.06,0,255)',format=gbrp[xm<i>];[wy<i>]scroll=vertical=0.001388889,lut=c0='clip(128+(val-125)*0.03,0,255)',format=gbrp[ym<i>];[wb<i>][xm<i>][ym<i>]displace=edge=smear,format=rgba,geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':<E(40)>[l<i>];`
   - **glow** and **flicker**:
     `color=black:s=<2R>x<2R>:r=24,format=rgba,geq=r=255:g=212:b=145:a='<A>*pow(max(0,1-hypot(X-<R>,Y-<R>)/<R>),2)*<M>'[l<i>];`
     with `ox = x+w/2-R`, `oy = y+h/2-R`. Negative is fine.
     - glow: `R = max(w,h)`, `A = 110`, `M = (0.75+0.25*sin(2*PI*T/2.5+<2.1*i>))`.
     - flicker: `R = round(0.75*max(w,h))`, `A = 130`, `M = (0.6+0.25*sin(2*PI*T*3)+0.15*sin(2*PI*T*7+1))`.
   - **steam** (textures `steam_tex` = input `a`, `steam_mask` = input `m`):
     `[a]format=gray,scroll=vertical=0.0104166667,crop=120:150:0:0[st<i>];[m]format=gray[sm<i>];[st<i>][sm<i>]blend=all_mode=multiply,lut=c0='val*0.75'[sa<i>];color=white:s=120x150:r=24,format=rgba[sw<i>];[sw<i>][sa<i>]alphamerge,scale=w:h[l<i>];`
3. Zoom.
   - On: `[b<N>]format=yuv420p,scale=3840:2160:flags=lanczos,zoompan=z='1+0.03*(1-cos(2*PI*on/1440))/2':x='iw/2-(iw/zoom/2)':y='ih/2-(ih/zoom/2)':d=1:s=1920x1080:fps=24,format=gbrp[z0];`
   - Off: `[b<N>]format=gbrp[z0];`
4. Dust (`motes_far` = input `f`, `motes_near` = input `n`):
   `[f]scroll=horizontal=-0.000694444:vertical=-0.001388889,format=gbrp,colorchannelmixer=bb=0.75:gg=0.95[mf];[n]scroll=horizontal=-0.001388889:vertical=-0.002777778,format=gbrp,colorchannelmixer=bb=0.7:gg=0.93[mn];[zA][mf]blend=all_mode=screen:all_opacity=0.35[zB];[zB][mn]blend=all_mode=screen:all_opacity=0.4[zC];`
5. Rain (`rain_far`, `rain_near`): the same pattern with
   - `scroll=vertical=-0.020833333,format=gbrp,colorchannelmixer=rr=0.85:gg=0.92` (far)
   - `scroll=vertical=-0.041666667,format=gbrp,colorchannelmixer=rr=0.85:gg=0.92` (near)
   - opacities `0.28` and `0.38`
6. `[z<last>]format=yuv420p[out]`; for a preview: `format=yuv420p,scale=960:540[out]`.

Every period divides 60 s at 24 fps, so the loop has no jump.

Encoder args (`inner.encoder`):

| Use | libx264 | h264_videotoolbox |
|---|---|---|
| Moving loop | `-c:v libx264 -preset slower -tune animation -crf 27 -g 48 -pix_fmt yuv420p` | `-c:v h264_videotoolbox -b:v 2M -g 48 -pix_fmt yuv420p` |
| Still loop | `-c:v libx264 -preset slower -tune stillimage -crf 27 -g 240 -pix_fmt yuv420p` | `-c:v h264_videotoolbox -b:v 1M -g 240 -pix_fmt yuv420p` |
| Preview | `-c:v libx264 -preset veryfast -crf 28 -pix_fmt yuv420p` | `-c:v h264_videotoolbox -b:v 3M -pix_fmt yuv420p` |

Commands:
- **Preview**: `-hide_banner -nostdin` + inputs + `-filter_complex_script <file> -map [out] -frames:v 48` + preview args + `-an -movflags +faststart <out>`.
- **Moving loop**: the same with `-progress pipe:1 -nostats`, `-frames:v 1440` and the moving args.
- **Still loop**: `-loop 1 -framerate 24 -i picture.png -frames:v 1440 -vf format=yuv420p` + still args.

Measured:
- turntable moving loop (spin, steam, glow, dust, zoom): 127 s, 7.4 MB, 991 kbps
- still loop: 17 s, 343 kbps

### Jobs

`PictureTask { pub view: Mutex<PictureJob>, pub control: Control, work, session, kind, scene, songs, encoder, output_dir }`, with `pub fn running()` = phase is `loop` or `join`.

`PictureJob` (serialised camelCase): `id, kind, name, picture, phase, percent, songsTotal, songsDone, folder, files: [{name, seconds, bytes}], error: Option<Failure>`.

`start_picture` checks:
- refuse when `inner.closing`, `inner.confirming`, `!inner.tools.ready` or `crate::updating(&inner)`, like `job::start`
- `kind` is `moving` (needs a scene) or `still` (scene ignored)
- the session is valid
- 1-200 songs, each an absolute file with a song or video extension

Then it builds the task (`work = <cache>/work/<id>`), pushes the worker into `inner.workers` (after `retain(!is_finished)`) and the task into `inner.pictures`, and returns the view. This is the same shape as `job::start`.

Worker:

1. `private_dir(work)`, `create_dir_all(output_dir)`.
2. `folder = crate::job::create_output(&output_dir, &name)`, where `name` comes from `name.txt`. Then `handle.asset_protocol_scope().allow_directory(&folder, false)` and set `view.folder`.
3. Phase `loop`: write the textures, render the loop to `work/loop.mp4`. Progress is `out_time_us / 60e6`.
4. Space check:
   - `bytes_per_second = loop_size / 60 + 24_000`
   - `needed = Σ song seconds × bytes_per_second`
   - if `fs4::available_space(output_dir) < needed`: `Failure::new("no_space", "Not enough free space. These videos need about X GB.")`
5. Phase `join`, for each song `i`:
   - ffprobe `-select_streams a:0 -show_entries stream=codec_name:format=duration -of json`.
   - No audio stream: `Failure::new("no_sound","<file name> has no sound.")`.
   - Target name: the song stem cleaned like `create_output` cleans titles, plus `.mp4`. If it exists, use `<stem> (2).mp4`, `(3)`, and so on. Never overwrite.
   - ffmpeg `-hide_banner -nostdin -progress pipe:1 -nostats -stream_loop -1 -i loop.mp4 -i <song> -map 0:v:0 -map 1:a:0 -c:v copy` + (`-c:a copy` when the codec is `aac`, else `-c:a aac -b:a 192k`) + `-t <duration> -movflags +faststart -f mp4 .make-<name>` in the folder.
   - Then rename the file to `<name>`, push `{name, seconds, bytes}`, and set `songsDone`.
   - `percent = (i + out_time/duration) / n`.
6. Finish like `Task::execute`:
   - remove `work`, and any leftover `.make-*` file
   - phase `stopped` when stopped, `error` with the `Failure` (or `failed()`), else `done` with percent 100

## `web/index.html`

Copy texts and layout from the mock. Do **not** build the mock's fake window chrome (traffic lights, menu bar, Mock pill). Style with the existing CSS variables and controls (`.button`, `.control`, `.meter`, the card look: white, `var(--line)` border, 12 px radius). Use the new class prefixes `mp-`, `pj-` and `guide-` so nothing clashes with `.job`, `.part`, `.play`, `.preview`, `.found` and so on.

### Two edits to existing code (and only these)

1. In `refresh()`:
   - after `render();`, add `window.renderPictures?.();`
   - change the poll delay so it is 500 ms when `jobs.some(working)` **or** any `state.pictures` item is in `loop` or `join`
2. Markup:
   - Move `<header class="card-head">…</header>` (unchanged, but without its `<p class="hint">`) out of the form into a new `<div class="app-top">` before `<main>`. This keeps the update note visible on every tab.
   - Put the `<p class="hint">` back as the first child of the form.
   - Under the header, add the tab row: three tab buttons (Moving Picture, Still Picture, Cut YouTube) and a **Guide** button.
   - `<main>` gets `id="tab-cut"`.
   - Default tab: Moving Picture. Remember the last tab in `localStorage`.

All new script goes in a second `<script>` after the first one. It may call the existing `api`, `toast`, `copyText`, `clock`, `size`, `meter`, `separator`, `refresh` and read `state`. It defines `window.renderPictures`.

### Moving Picture tab

Two columns: the left column scrolls, the chat is on the right. The chat goes below the left column when the window is narrower than 980 px.

- **1 Picture or video**:
  - Drop zone: "Drop your files here" / "A picture and a song. Or a video (MP4) that already has the picture." / **Choose Files…** (`pick_files` media).
  - Once chosen:
    - Stage, 16:9:
      - the `<img>` of `picture`
      - the preview `<video autoplay loop muted playsinline>` on top when there is a clip
      - an SVG overlay (`viewBox 0 0 1920 1080`, `preserveAspectRatio="none"`): with **Show what moves** on, a 55 % black rect masked to leave the on-spots clear (ellipse for spin, glow, flicker; rect for the others), plus outlines and name labels ("Record label · spins")
      - orange numbered pins
      - an "Updating preview…" badge
    - Bar: name, "Picture from the video" when `fromVideo`, the **Show what moves** switch, **Change**.
    - Legend: "Bright: moves / Dark: stays still / Dust and zoom move the whole picture."
- **2 What moves**:
  - one switch row per spot (name, a tag with the move word, one line of description from the mock)
  - then "Whole picture": Floating dust, Very slow zoom, Rain
  - footer line: "Not right? Tell the AI in the chat, or press Ask Again there."
- **3 Music**:
  - the list with time and a remove button
  - **Add Music…** (`pick_files` music)
  - "A video works too; only its sound is used."
  - Files go through `media_info`; files without sound are not added and get a toast "<name> has no sound."
- **Videos**: the picture job list (shared with Still Picture).
  - Each item shows a thumbnail (`convertFileSrc(job.picture)`), the name, "N songs · M moving parts" or "still picture", a status line, a meter while running, and **Stop**.
  - When finished: **Open folder** and **Copy path**, plus a details list of files, each with a **Show in Finder** button (`open_picture` with `file`).
  - Status texts are in the mock's `jobStatus`.
- **Footer**:
  - "Saves to <output folder>/<picture name>" plus **Change** (existing `choose-folder`, then `refresh()`)
  - the hint
  - **Make 1 Video** or **Make N Videos**, disabled with the hint "Add a picture or a video", "Waiting for the AI", "Add a song" or, while `state.update.state` is `downloading` or `installing`, "Updating…"
- **Chat column**:
  - Header "Chat", plus a `<select>`: Codex / Claude Code / Other AI (copy and paste). Tools that `ai_tools` reports missing are disabled with "(not installed)". Default: the first one found, else Other AI. Remember the choice in `localStorage`.
  - Thread bubbles as in the mock: user on the right in blue, AI on the left with the change chips "+ Left knob · blinks" and "− Floating dust".
  - **Ask Again** only on the last AI message. It restores the state from before that reply, removes the reply, and sends the same request again.
  - Suggestions under the first reply while it is the last message: "Make the light flicker like a candle", "Make the plants sway", "No dust, please".
  - Composer:
    - textarea; Enter sends; Shift+Enter makes a new line; nothing is sent while `event.isComposing`
    - paperclip: `pick_files` shots, then `add_shot`
    - paste of an image into the textarea: `paste_shot` with the bytes and the `session` header
    - **Point** (max 3 pins); clicking the stage while pointing adds a pin in 1920x1080 pixels
    - **Send**
    - attachment chips with a remove button
  - Everything is disabled while there is no picture or while waiting for the AI. A "Working on it… usually 15–90 s" bubble shows while it waits.

Flow:
- After `load_picture`, the first look starts by itself: `ask` with an empty message and `current: null`, or the Other AI dialog.
- Apply an answer: keep each spot's on/off by `name|move` (new spots are on), compute the change chips, set dust/zoom/rain, then render.
- `history` = the last 10 `{role, text}`. `current` = all spots, with `off: true` for switched-off ones, plus the three whole flags.
- After any answer or switch change, wait 300 ms, then call `preview` with the on-spots and the flags. Only the newest result is used. If nothing is on, hide the video.
- **Other AI** uses a `<dialog>` like the mock's paste sheet:
  1. **Copy Question** (`question` → `copyText`)
  2. "Open ChatGPT, Gemini or any AI chat. Add the picture (and your screenshots), then paste the question." with **Show Picture in Finder** (`reveal_picture`)
  3. a textarea for the answer, then **Use Answer** (`check_answer`)

  Cancel on the first look removes the picture; cancel on a chat message puts the message back in the composer.

### Still Picture tab

- Same drop zone. Once chosen: the static `<img>`, "Stays still for the whole song", **Change**.
- **2 Music**, the shared **Videos** list, and the same footer.
- **Make** calls `start_picture` with `kind: "still"`.
- Its picture and song list are separate from Moving Picture's.

### Files in

- Listen with `window.__TAURI__.webview.getCurrentWebview().onDragDropEvent`.
  - `enter` / `over`: add the `dragging` class to the body.
  - `leave` / `drop`: remove it.
- On `drop`, find the element at `position` ÷ `devicePixelRatio`:
  - inside the chat, with a ready picture: image paths go to `add_shot`
  - otherwise the files go to the current picture tab; on Cut YouTube, switch to Moving Picture first
- The same routine handles **Choose Files…**:
  - first image → `load_picture`
  - no image, no current picture and a video → `load_picture(video)`
  - every song and video → `media_info` → added to that tab's music (no duplicates by path)
  - nothing usable → toast "Drop a picture, a song or a video."

### Guide

The **Guide** button opens a right-side panel (fixed, max 390 px wide, close button, Esc closes). It holds the mock's content for the active tab:

- "Which tab?": three buttons that switch tabs.
- "What you get": equation cards with `guide.jpg` tiles (JPG, MP4 and moving-MP4 chips, ×3 badges) and a music icon tile.
- The steps, with small pictures.
- "Good to know".

Cut YouTube's guide: link = parts; paste, choose, start.

## Checks (done by the builder, then by Claude)

1. `cargo fmt --check`, `cargo clippy --offline -- -D warnings`, `cargo tauri build --bundles app --config '{"bundle":{"createUpdaterArtifacts":false}}'`, with `CARGO_HOME="$PWD/.cache/cargo" CARGO_NET_OFFLINE=true`.
2. `git diff` of the update functions, `tools.rs`, `release.yml` and the updater config: no changes.
3. Every `<script>` in `web/index.html` parses (`node --check` on each extracted script).
4. Real run of the built app:
   - the window opens
   - the update check still runs at start (`log.txt`)
   - Cut YouTube looks and works as before
   - Moving Picture: `vinyl.png` → Codex marks it → chat "make the knobs blink" → preview → one song → **Make 1 Video**
   - Still Picture: one song

## Facts (sources)

| Fact | Source |
|---|---|
| Codex 0.169.0 answered the first-look prompt with the schema in 11.7 s: label `[290,125,654,433]`, steam `[92,142,1501,132]`, dust and zoom on. | run on `vinyl.png`, 2026-12-13 |
| Claude Code 2.1.322 answered in 13.0 s. The answer is in `structured_output`; the label is `[290,138,655,418]`. It ran on the user's default model (Opus 5.5). | same |
| The real label is about `[292,144,652,416]`. Codex's box was about 17 px too tall, so spin fades its outer 4 % and keeps the centre still. | same, and the builder test |
| `claude` is at `~/.local/bin/claude` (a bash script that runs `/opt/homebrew/bin/claude`); `codex` is a native binary at `/opt/homebrew/bin/codex`. Neither is on a Finder app's `PATH`. | `ls`, `file` |
| The builder graph above renders on ffmpeg 6.0: all moves in 8.1 s for 48 frames, no moves in 1.2 s. | test, 2026-12-13 |
| The turntable moving loop takes 127 s to render, is 7.4 MB and 991 kbps; a 3 h video is about 1.5 GB with AAC 128k. | full 60 s render, 2026-12-13 |
| A picture from the middle of a 3 h MP4 takes 0.41 s. | test, 2026-12-13 |
| `core:event:default` is needed because `capabilities/default.json` grants nothing today and `onDragDropEvent` uses `event.listen`. | `src-tauri/capabilities/default.json`; Tauri v2 permissions |
| Releases only build on `v*` tags, so pushing to `main` publishes nothing. | `.github/workflows/release.yml` |

## KISS / DRY verdict

- KISS:
  - One new Rust file.
  - Picture jobs live next to cut jobs instead of reshaping `Task`.
  - The only edits to shared code are the five small hooks in `main.rs` and the `run_with` split.
- DRY:
  - One graph builder serves both preview and loop.
  - One answer check serves Codex, Claude Code and paste.
  - `create_output`, `Control`, `run`, the encoder choice, the asset grants and the dialog plugin are reused.

## Results (2026-12-13, M1 Pro, built app)

- [x] `cargo fmt --check`, `clippy -D warnings` and the app build pass.
- [x] The update functions, `tools.rs`, `release.yml` and the updater config are unchanged (`git diff`). The built 2.3.0 app answers **Check for updates** with "You have the latest version."
- [x] Both page scripts pass `node --check`. Cut YouTube shows the same card and fields as before.
- [x] Moving Picture on `cafe.png`: Codex marked coffee steam, a sleeping cat (breathe), flowers (sway), a wall lantern (glow) and zoom. The 48-frame preview showed them moving. The chat message "Make the light flicker like a candle" changed the lantern to flicker. **Make 1 Video** with a 20 s MP3 made `~/Downloads/cafe/song.mp4`: 1920x1080, 24 fps, H.264 + AAC, 20.1 s.
- [x] Still Picture with the same files made `~/Downloads/cafe (2)/song.mp4` (2.3 MB) without touching the first folder.
- Codex dropped the trailing `-`: `-i` takes several files, and Codex reads stdin when there is no prompt argument.
- Known limit: a detailed picture with zoom costs more. The cafe loop is about 2.5 Mbps, compared with 991 kbps for the turntable, so a 3 h video would be about 3.4 GB. The free-space check uses the real loop size.
