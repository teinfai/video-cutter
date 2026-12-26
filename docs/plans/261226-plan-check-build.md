# Plan: build the new Check into the real app (one phase)

Status: approved by the owner on 2026-12-26: "你就直接改真的 code … create the plan with no comment, no guessing/assume, no unit test, only kiss dry/verdict, only one phase, ai agent readable with checklist and detail. assign to latest sonnet medium effort to work on it, full review afterward, make sure no risk and tell me when its ready."
Planned and reviewed by Claude. Built by Sonnet 5.6 at medium effort.
What and why: `261225-plan-check-real-ai.md` (the owner's decisions, tests, screen). This file says how. Where they differ, this file wins.

## Goal

The real app does what the live sample does, plus 1 to 5 animations at once. Rust does the work, Codex decides, the page shows it.

## Rules for the builder

- No comments in source. No unit tests. No new crate, feature flag or library. No commit, push, tag or release.
- Add no rule about taste, amount, style, camera or number of parts, in code or prompts. `check.txt` is used word for word.
- Reuse before writing. Delete what nothing uses any more. Shortest code that works.
- `job.rs`, `tools.rs` and `youtube.rs` are not changed. Cutting and uploading must stay as they are.
- If something here cannot be done as written, stop and report it. Do not invent a replacement.

## Files

| File | Work |
|---|---|
| `src-tauri/src/codex.rs` | New. The Codex process: start, call, turn, stop. |
| `src-tauri/src/draw.rs` | New. The formula engine, from `tmp/private/check-assets/draw.rs`. |
| `src-tauri/src/check.rs` | New. Everything of the Check step, ported from `tmp/private/check-assets/live.py`. |
| `src-tauri/src/check.txt` | New. `tmp/private/check-assets/prompts-next.txt` plus the sections DRAW, REFERENCE, SHOWN, EXAMPLE below. `include_str!`. |
| `src-tauri/src/ai.rs` | Codex only: find, sign in, models, Suggest by AI. |
| `src-tauri/src/picture.rs` | The video is drawn by `draw.rs`. The old scene and graph go. |
| `src-tauri/src/process.rs` | `run_with`: `input` becomes a function that gets the open stdin. |
| `src-tauri/src/main.rs` | Modules, commands, state, quit. |
| `src-tauri/textures/` | Deleted. |
| `web/index.html` | From `tmp/private/check-assets/app.html`, plus several animations. |
| `CLAUDE.md` | The facts that changed. |

## Facts

Besides the table in `261225-plan-check-real-ai.md`:

| Fact | Source |
|---|---|
| `codex app-server` answers `initialize` after 0.14 s and `thread/start` after 1.7 s, uses 122 MB, and ends 0.55 s after its stdin closes, with code 0 and nothing on stderr | Live run, 2026-12-26, Codex 0.177.4 |
| `thread/start` answers with the `model` it uses. `~/.codex/models_cache.json` has the same models as `model/list`, with `input_modalities` (`audio` only for GPT-6.3-Astra) | Same run, the file |
| Without `effort` the user's own setting is used, here `xhigh` | Same run |
| Suggest by AI works in the same process: sandbox `workspace-write`, its own folder, the song as `localAudio`. 49 s, `drawn.png` 1920x1080. Codex wrote two messages; the last one is the sentence for the user | Live run with the DRAW text below |
| A limit is `codexErrorInfo` `usageLimitExceeded`, `rateLimitExceeded` or `sessionBudgetExceeded`; a lost sign-in is `unauthorized`; the readable text is `turn.error.message` | JSON schema of 0.177.4 |
| Chat with five animations: a change by `number`, parts by `from`, a question. 45,000 to 50,000 tokens in, 5 to 26 s | Live run, 3 turns |
| The bundled ffmpeg has `libmp3lame` on this Mac and on Windows | `ffmpeg -encoders`; `win32-x64.README` of the pinned release |
| Real errors must be shown: "Codex: …" | The owner, `261213-plan-ai-model-pick.md` |
| One frame at 1080p needs about 50 MB while it is drawn (two float copies) | 1920 x 1080 x 3 x 4 bytes x 2 |

## 1. `process.rs`

`run_with(…, input: Option<Box<dyn FnOnce(ChildStdin) + Send + '_>>, …)`. The function runs in a scoped thread as today. Nothing else changes. All callers that need no input pass `None`.

## 2. `codex.rs`

`pub struct Codex { control: Control, pipe: Mutex<Option<ChildStdin>>, inbox: Mutex<Inbox> }`. `Inbox { open: bool, answers: HashMap<u64, Sender<Value>>, turns: HashMap<String, Sender<Value>>, used: Instant }`. `App` gets `codex: Mutex<Option<Arc<Codex>>>`.

- **Start** (`codex(app) -> Reply<Arc<Codex>>`): the running one if `open`, else a new one. A thread, pushed to `inner.workers`, calls `run_with(control, thumbs folder, ai_command(tool, ["app-server"]), "codex", Some(store the stdin in pipe), event)`. No waiting on a channel inside that function: it would keep the process thread alive for ever.
- **Lines:** with `method` and `id`: answer error -32601. With `method`: to the turn of `params.threadId`. With `id`: to the waiting call. Anything else is ignored. Never log a line of stdout: it holds the user's words.
- **Tick:** no turn is running and nothing was used for 10 minutes: take the pipe. The process then ends by itself.
- **End of the process:** `open = false` and both maps are cleared under one lock, so every waiting receiver gets "disconnected". A call after that starts a new process.
- `call(method, params)`: 60 s at most. An `error` answer or no answer: code `ai_error`, "Update Codex, then try again."
- `initialize` with `clientInfo {name: "video-cutter", title: "Video Cutter", version}`, then `initialized`.
- `thread(app, dir, write) -> Thread { codex, id, model }`: `ephemeral: true`, `approvalPolicy: "never"`, `sandbox` `read-only` or `workspace-write`, `cwd` the folder, `model` when picked.
- `turn(app, control, thread, input, pick, limit: Option<Duration>, on_text) -> Reply<Vec<String>>`: the texts of the agent messages in order. `effort` is always sent: the picked one or `medium`. Every 100 ms: `control.stopped()` sends `turn/interrupt` and returns the stopped failure.
- Errors: limit: `ai_limit`, "Codex reached its limit. Your work is kept." Sign-in: `ai_failed`, "Sign in to Codex first." and the process is dropped. Process gone: `ai_error`, "Codex stopped. Try again." Everything else: `ai_error`, "Codex: " and the message, 300 letters at most. `over_limit(text)` is also used, for older Codex versions.
- `close(app)`: take the pipe and forget it. Used after a finished sign-in, so that the new account counts.

## 3. `draw.rs`

The engine as it is, without `main`, files and `process::exit`.

- `Part { id, name, zh, box: [f32;4], shape: Vec<[f32;2]>, on, dx, dy, light: String, color: [f32;3] }`. JSON for Codex is without `id`.
- `prepare(parts, width, height) -> Result<Vec<Ready>, Vec<(String, String)>>`: parses, checks T=0 against T=60 (1 pixel, 4 of light) and gives every fault as part name and text.
- `measure(parts) -> String`: `Puppy tail: moves 42; Snow: light changes 105; Lamp: moves 3 and light changes 60`. For each part that is on: 13 by 13 points of the box that are inside the shape, T from 1 to 13 in steps of 0.25. Movement: the diagonal of the largest range of dx and dy. Light: largest range, held to 0 to 255. Rounded.
- `frames(still, width, height, ready, count, out: impl Write) -> io::Result<()>`: at most 8 frames at the same time, because of the memory. A closed pipe ends it.
- No `unwrap` on anything that comes from Codex, a file or a thread.

## 4. `picture.rs`

Deleted: `MOVES`, `WEATHER`, `CAMERA`, `MASK`, `TEXTURES`, `textures`, `Part`, `Camera`, `Scene`, `number`, `span`, `tidy_part`, `tidy`, `mask`, `graph`, `render_args`, `PreviewBody`, `preview`, `PREVIEWS`, and `load_example` as a command.

- `film(app, control, picture, dir, parts, encoder, out, preview: bool, percent: impl FnMut(u32)) -> Result<()>` makes the preview and the loop:
  1. ffmpeg writes the picture as raw `rgb24`, 960x540 or 1920x1080, to a file in `dir`. For previews it is kept and used again.
  2. `prepare`. Faults are returned as a value that names the parts, not as a user error.
  3. ffmpeg with `-f rawvideo -pix_fmt rgb24 -s WxH -r 24 -i -`, `-progress pipe:1`, `run_with` with a function that calls `frames`. Preview: 312 frames and the filter of `live.py` (trim 24 to 312, 1 s crossfade at 11). Loop: 1440 frames, `format=yuv420p`. `encode` as today; the preview's CRF becomes 20, as tested in the sample.
- `PictureTask.scene` becomes `parts: Vec<Part>`, empty for a still picture. `StartBody.scene` becomes `animated: bool`. `start_video` takes the parts of the chosen animation when the session is the same, else `failed()`, and stops a running check.
- `load_example` becomes `example(app, control, session, source) -> Reply<PathBuf>`, a normal function for `check_copy`, with the job's own `control`.

## 5. `check.rs`

`App` gets `check: Mutex<Option<Arc<Check>>>`. One check at a time; another picture or song replaces it and stops its work.

```
Check { session, dir, song, state: Mutex<State> }
State { phase, step, steps, percent, since, messages, takes, chosen, next, words, history, error, thread, control }
Take  { n, name, zh, parts, clip, sheet, measured, phase }      phase: making | checking | ready
view  { session, phase, step, steps, percent, seconds, messages, takes:[{n,name,zh,clip,phase}], chosen, parts, clip, canUndo, words, heard, error }
```

`parts` and `clip` in the view are those of the chosen animation, so the page needs little change. `phase`: `look`, `preview`, `qc`, `make`, `chat`, `ready`, `stopped`, `error`.

| Command | Body | Work |
|---|---|---|
| `check_open` | `{session, song, pick}` | New: first look with one animation. Same picture and song: nothing, unless the last error was `ai_failed`. |
| `check_again` | `{pick, count}` | `count` 1 to 5. |
| `check_say` | `{text, part, pin, shots, takes, pick}` | One chat turn. `takes`: numbers added to the message. |
| `check_part` | `{part, act, pick}` | `on`, `off`: no AI. `more`, `less`: PRESS. |
| `check_choose` | `{n}` | Also while others are being made. Only with a clip. |
| `check_copy` | `{source, pick}` | `example`, then EXAMPLE with `example.jpg`. |
| `check_undo`, `check_stop` | none | |

`pick` is `{model, effort, wide}`, checked by `valid_pick`; `wide` is held to 300 to 1920. Every body has `deny_unknown_fields`. Shots are checked as `ask` does today.

Ported from `live.py`, with the same behaviour: `beginning`, `visible`, `read_json`, `tidy`, `merge`, `think` (two corrections, good parts kept, "Left out: NAME"), `leave_out`, `make_sheet`, `commit`, `animate`, `chat`, `say`, `change_part`, `undo`, `stop`, `settle`. Changes:

- **Order:** a corrected part keeps the place it had in the answer.
- **SCENE** may have `title`, `zh`, `number` and parts with `from`. `from` is resolved before `tidy`: that animation's part with this name, then the other given fields over it. An unknown number or name is a fault like any other. `number` picks the animation that is changed; it becomes the chosen one.
- **Sound:** `song.mp3`, 60 s from the middle, `-vn -map_metadata -1 -ac 1 -b:a 96k`, made once for each song in the session folder. If the model takes audio and the file was made: HEAR and `localAudio`. Else SPECTRUM and `song.png` from `spectrogram`. `heard` is true only for the first.
- **`<PARTS>`** is `measure`, `none` without parts. `<WIDE>` and `<TEN>` (`wide * 10 / 1920`, rounded) come from `pick.wide`.
- **Count 1:** AGAIN in the main conversation, on a copy of the chosen animation; preview; SEE; then it joins the list as the next number and is chosen. The list is then the old one and the new one.
- **Count 2 to 5:** IDEAS in the main conversation (step 1 of 2). The list becomes the chosen one and the new ones, `making`. Then step 2 of 2, one thread for each idea at the same time (`thread::scope`): a new Codex thread with BASE (empty `<SOUND>`) + BACK + the picture + MAKE; `think`; preview, now it can be watched, `checking`; SEE; `ready`. The choice stays with the old one until the user clicks. More ideas than asked: the first ones. None readable: BAD, at most twice.
- `think`, the turn and the preview must work for the check itself and for one of several animations. They write to the place they are given, not to fixed fields. No second copy of any of them.
- **What the conversation knows** is not sent again. Two or more animations and it has not seen their present scenes: TAKES with one picture, the first row of every sheet (1872x176) one above the other. Only the choice changed: CHOSEN. One animation it has not seen: NOW with its sheet. Its own changes count as seen.
- **TAG** for numbers added to a message.
- **Names:** `title` and `zh` from the SCENE, `name` and `zh` from IDEAS, else `Animation N`. Numbers go on counting.
- **Undo** brings back the whole list, the choice and the words. One press of Animate Again is one step.
- **One of several fails:** it leaves the list, with a note "Couldn't make NAME." A limit or a lost process: those with a clip stay, one error.
- **Stop:** every turn is interrupted and every tool ends. Animations with a clip stay and count as ready. If no new one has a clip, everything is as before.
- **Words:** the nine texts, held to 100 (title), 5000 (description), 500 (tags) and 200 (others).

## 6. `ai.rs`

- Claude goes: `claude_models`, `label`, `WITH_CLAUDE`, `DRAW_SCHEMA`, `save_drawing`, the names in `ai_state`, `ai_sign_in` and `get_ai`. The bodies keep `name`; only `codex` is valid.
- `ask` and everything only it uses goes: `SCHEMA`, `QUESTION`, `SHAPE`, `question`, `answer`, `Turn`, `AskBody`, `Run`, `run`, `braces`, `error_text`.
- `codex_models` adds `audio` to each model.
- `draw {pick, song, reference, avoid}`: a `workspace-write` thread in `thumbs/draw-<id>`, DRAW with the song as in Check, 300 s at most. `why` is the last message, 200 letters. No `drawn.png`: "Codex didn't make a picture. Try again."

Added to `check.txt`:

```
=== DRAW
Draw one new picture for a long music video. The song: "<SONG>", <LENGTH>. Tags: <TAGS>. <SOUND>

Decide from the song what the picture shows and how it looks. The app uses it as a 1920x1080 picture, makes things in it move, and writes the words of the thumbnail over its left or right side itself.
<REFERENCE><SHOWN>
Make it with your image generation tool, not with code. Save it as drawn.png in the current folder. Then answer with one short sentence for the user that says what it shows and why it suits the song.

=== REFERENCE
The user added a picture that shows what they like. Make a new picture, not a copy.

=== SHOWN
These were shown before; make something clearly different: <WHYS>

=== EXAMPLE
The user likes the movement in this video. The image shows 8 moments of it, half a second apart. Make this picture move the same way.
```

## 7. `main.rs`

- `state` adds `check`. `quit` stops the check's control and the Codex control like the others.
- `load` also removes the old `textures` folder of the cache.
- A running check does not count for "Stop everything and quit?", as asking the AI does not today.

## 8. The page

`web/index.html` = `app.html` without `<script src="backend.js"></script>`, then:

- `pickOf()` is sent as `pick`, with `wide` = the width of the picture on the screen. `retry` keeps working.
- The start tab stays as today: signed in to Codex last time opens Make Music Videos, else Cut. Keep the key `ai-order` (`["codex"]` or `[]`).
- **Number field** left of Animate Again: 1 to 5, 1 at first, title "How many different animations to make". Larger becomes 5, empty or smaller becomes 1. Remembered in `localStorage` and used at every press.
- **Row of animations** between the picture and the parts, only with two or more: a small playing video with `3 · Candlelight` and **Add to Chat** on it, the Chinese name in the tooltip. The chosen one has the accent frame. A click chooses it. While it is made: its name and "Making…"; then the video with "Checking…". The row scrolls sideways when it does not fit.
- **Add to Chat** puts a tag `3 · Candlelight ×` above the text field, several are possible, and puts the cursor there. The sent message shows them.
- **Progress:** "Step 1 of 2 · Looking at your picture again", then "Step 2 of 2 · Making 5 animations · 2 ready", bar = finished of all. Each finished one puts Codex's sentence into the chat, with its number and name.
- All sizes from 960x640 (the smallest window) up: nothing cut off, nothing jumps, the bar over the picture does not overlap.
- Everything from Codex goes through `esc` or `textContent`. No word "Claude" is left.

## 9. `CLAUDE.md`

Update "Make Music Videos" and the list of plans: new files, Codex only through `app-server`, one minute of the song is sent, formulas and `draw.rs`, 1 to 5 animations, no rule of taste in `check.txt`. Remove what is no longer true (textures, `displace`, the lists of moves, Claude, AI SVG).

## Risks, and what stops them

| Risk | What stops it |
|---|---|
| Cutting or uploading breaks | `job.rs`, `tools.rs`, `youtube.rs` untouched; `run_with` changes only the type of one argument; one real cut in the review |
| A process stays behind | One `Control` for each job and one for Codex, stopped at quit; checked with `ps` after Stop, close and update |
| The app hangs at quit | No thread waits without a time limit; the stdin function returns at once |
| Private things reach the log or the page | No stdout of Codex in the log; no e-mail is read; sandbox read-only; the song without tags |
| A broken or hostile answer | Formulas can only do sums; 4000 letters, 100 levels; box and shape checked; `esc` in the page |
| Too much memory | 8 frames at most at the same time |
| The user's limit | 1 is the default, 5 the most; what is known is not sent again |
| Older Codex | "Update Codex, then try again." |
| Lost work | Undo; a failed or stopped run keeps what was there |

## KISS / DRY verdict

- **KISS:** one kind of part instead of 10 movements, 7 camera moves and 9 textures. One Codex process for looking, chat, several animations and drawing. The page is the tested sample.
- **DRY:** one `film` for preview and video, one `think` for one and for several, one `turn` for Check and Suggest by AI, one file for all texts.
- **Verdict: go.**

## Checklist

Builder:

- [x] `process.rs`, `codex.rs`, `draw.rs`, `check.txt`, `check.rs`, `picture.rs`, `ai.rs`, `main.rs`. Textures deleted.
- [x] Page with the number field, the row, Add to Chat, tags, progress.
- [x] `CLAUDE.md`.
- [x] No comments, no unused code, no new crate, no "Claude" in `web/` and `src-tauri/src/`. `job.rs`, `tools.rs`, `youtube.rs` unchanged.
- [x] `cargo fmt --check`, `cargo clippy --offline -- -D warnings`, the app build.
- [x] Page with a stand-in backend at 1240x820 and 960x640: one, two and six animations, while making, chat with tags, error, limit, not signed in, thumbnail. No console errors.
- [x] In a review copy of the real app with real Codex (Low effort, few runs): open, Animate Again with 1 and 2, choose, Add to Chat, a change, a question, More, Turn off, Undo, Cancel in each step.
- [x] A 90 s video from Animated and one from Still.

Planner's review:

- [x] Every changed file read. Nothing outside this plan changed.
- [x] 5 animations at Medium in the real app; pick one; take a part from another; the video is the chosen one.
- [x] The song is really heard. Suggest by AI, with and without a reference. Copy Motion from a local video. A screenshot. A spot on the picture.
- [x] Limit, signed out, a broken answer, one of several failing: by the builder, with real Codex and a stand-in model server. Codex killed in the middle: in the real app. Not tested: a computer without Codex.
- [x] Change the picture while it works. Start a video while it works. Close while it works. No process left, nothing private in `log.txt`.
- [x] No jump at 60 s: the frames around 60 s and 120 s differ like at every other keyframe. 4 different pictures (1 of the owner, 3 drawn by Suggest by AI).
- [x] One Fast cut, one Best cut, one reference clip.
- [x] Windows type check (clippy for `x86_64-pc-windows-msvc`, stand-in C compiler). The app was not run on Windows.
- [x] The owner says yes to the version number and the release: "commit push and tag", 2026-12-26, as 2.5.0.

## Found in the review and corrected

| Found | Now |
|---|---|
| Every `thread/start` started the user's own MCP servers and plugins, about 125 MB each time, until Codex ended (17 extra processes after 6 threads) | Plugins, apps and MCP servers are off for our threads: 0 of them |
| `words.file` ends with `.mp4`, so the video was `Name.mp4/Name.mp4.mp4` | `clean_name` takes one `.mp4` off |
| No sign of work during Copy Motion, More and Less | Waiting dots in the chat |
| 3 of 6 animations visible at the default window size | All six; the Chinese name is in the tooltip |
| Every change drew the whole row again, so all videos reloaded | One element for each animation |
| "Update Codex" also when Codex did not answer | "Codex didn't answer. If a message asks for access to a folder, answer it, then try again." |
| Frames are now drawn inside the app, and macOS App Nap slowed it when the window was covered or the screen was off: a loop took 3 to 5 min | `main()` writes the user default `NSAppSleepDisabled` before the window opens (Info.plist keys do nothing): 31 s for the whole 150 s video |
| Raw JSON in Codex errors | The text inside it |
| SPECTRUM said "second image" when it was the only one | "The last image" |

Facts from the review, 2026-12-26, M1 Pro: first look about 1 min 35 s at Low; 5 animations at Medium 1 min 55 s; a 150 s video with 16 parts 31 s. A Mac that slept in the middle of a turn went on by itself after Codex's own 5 min time-out. macOS may ask once for the Documents folder when `~/.codex/skills` has links into it; `thread/start` reads them and no setting stops that.
