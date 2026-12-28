# Plan: things in the picture really move (one phase)

Status: the owner reported on 2026-12-28 that the animations of 2.6.0 make no sense: the cat does not walk, and what moves curls up like a spiral ("要动就把那个图片卷起来，都不逻辑的"). They want everything repaired together and one release at the end. After seeing test films they chose "做到最好": a rich picture may take 20 minutes or more.
Planned and reviewed by Claude. Built by Codex at high effort.
Replaces the formulas, the parts and the painted parts of `261225-plan-check-real-ai.md`, `261226-plan-check-build.md` and `261227-plan-painted-parts.md`. The rest of those plans stays.

## Goal

Codex writes the animation as a small drawing program with its own layers and paintings. The app runs that program safely, makes the preview and the video from it, and keeps everything else of Check: parts, More, Less, Chat, 1 to 5 animations, Undo, Cancel, self-check, 60 s loop, 12 s preview.

## Facts

| Fact | Source |
|---|---|
| Today the engine can only push pixels of the still picture. A leg cannot step, and an area that has to fade to 0 at its edge looks like a spiral when it turns | `draw.rs`, `check.txt`, the owner's 5 clips of 2026-12-27 in steps of 1/8 s |
| Codex writes far better films when it may paint, run its own program and look at its own frames: legs that walk, a record that turns in its own plane, rain only behind the glass, drops that bend the view | 5 test films, 2026-12-28, looked at in steps of 1/8 s |
| Three ways for legs were compared on one picture. Joints: 4 paintings, 23 min. Painted poses: 25 paintings, 24 min. Mesh over bones: 7 paintings, 23 min. The three together with the picture took about 5 % of a week's Codex limit. No other cost | reports of the test films, `account/rateLimits/read` |
| A simple picture took 6.5 min, the owner's cat 10 min | same |
| Drawing costs 21 to 105 ms for a 1080p frame on one core | same |
| `run.js` with 6 copies draws 27 frames a second of the slowest kind: 12 s for a preview, 1 min for a video. 4 copies 23, 8 copies 27 but 1.15 GB instead of 0.94 GB. The bytes are the same with 1, 4, 6 or 8 copies | 96 frames of method 1, M1 Pro, 2026-12-28 |
| With only `--allow-read` for its folder and `run.js`, deno refuses network, writing, other folders, other programs, environment and remote imports. Every fault ends with exit code 1, the reason on stderr and nothing on stdout | 11 small programs, deno 2.9.8 |
| Codex marks its progress messages: `agentMessage.phase` is `commentary` or `final_answer`; it can be missing | JSON schema of codex-cli 0.177.4 |
| A work folder is about 350 MB, mostly raw pixels. `fs::copy` on a Mac makes a clone that takes no space until it changes | `du`, Rust `fs::copy` for Apple |
| Codex running commands inside its own protection on Windows has open faults | openai/codex issues 34961, 32855, 32314 |

## How it works

```
thumbs/pic-SESSION/
  picture.png   run.js   clip-ID.mp4
  make/1  make/2 …     Codex works here, one folder for each number
  kept/ID …            finished copies; only the app writes here
```

1. Before every job the app empties `make` and copies the folder of each animation from `kept` into `make/NUMBER`. So Cancel, an error, Undo and choosing another animation always start from what the user sees.
2. Codex gets a thread with `workspace-write`, `cwd` = `make` (for one of several: `make/NUMBER`, so it cannot touch the others). It writes `film.js`, paints, runs it, looks at its frames.
3. It answers with `SCENE {"number":…}`. The app copies `make/NUMBER` to a new folder in `kept` and draws the preview from there.
4. The program does not run or a part is wrong: the reason goes back to Codex (BAD), at most twice.
5. The self-check (SEE) as today, with the path of the preview. Codex looks at it itself.
6. The video is drawn from the same `kept` folder: 1440 frames.

## Files

| File | Work |
|---|---|
| `src-tauri/src/check.txt` | Replace by `tmp/private/film-assets/check.txt`, word for word |
| `src-tauri/src/run.js` | New: `tmp/private/film-assets/run.js`, word for word. `include_str!` |
| `src-tauri/src/film.rs` | New: runs `run.js`, reads the parts, feeds ffmpeg. Takes over `film` from `picture.rs` |
| `src-tauri/src/draw.rs` | Delete |
| `src-tauri/src/check.rs` | Folders in place of formulas, see below |
| `src-tauri/src/codex.rs` | Last message, `cwd`, no `write` switch |
| `src-tauri/src/process.rs` | One program can write straight into another |
| `src-tauri/src/picture.rs` | Video from a folder; `pixels`, `Faults` and `film` go |
| `src-tauri/src/main.rs` | `mod`, and closing asks while an animation is being made |
| `web/index.html` | Step names, unknown percent, default effort |
| `CLAUDE.md`, `Cargo.toml`, `Cargo.lock` | Text, version 2.7.0 |

## Rules for the builder

- No comments in source. No unit tests. No new crate, library or feature flag. No commit, push, tag or release.
- Add no rule of taste, amount, style or camera, and no effect for one kind of picture, in code or prompts.
- Reuse before writing. Delete everything nothing uses any more. Shortest code that works.
- `job.rs`, `tools.rs` and `youtube.rs` stay as they are. Keep the changes that are already in the working tree (`261228-plan-update-window.md`).
- Do not start the app: it clears the owner's work in `~/Library/Caches/VideoCutter/thumbs`.
- If something here cannot be done as written, stop and report it.

## Checklist

### film.rs and process.rs

- [x] `App::run_with` gets one more argument, the place stdout goes to: `Option<Stdio>`. With `Some`, stdout goes there and only stderr is read. `run` passes `None`.
- [x] `film::command(app, run, folder) -> Vec<String>`: the arguments of deno up to and with the path of `film.js`: `run --quiet --no-prompt --no-remote --no-npm --no-config --no-lock --allow-read=FOLDER,RUN RUN FOLDER/film.js`. The prompt uses the same list, each piece in double quotes with the path of deno in front, for `<COMMAND>`; `FOLDER` is then `<FOLDER>/NUMBER`.
- [x] `film::film(app, control, run, folder, off, encoder, out, preview, percent)` returns the parts. deno gets `0 312 6 OFF…` for a preview and `0 1440 6 OFF…` for a video. `COPIES` is one constant, 6.
- [x] deno's stdout goes straight into the stdin of ffmpeg (`Stdio::from(ChildStdin)` inside the `input` closure of the ffmpeg run). Both are in the same `Control`, so Cancel ends both. Set `NO_COLOR=1` for deno.
- [x] ffmpeg: input always rgb24 1920x1080, 24 fps. Preview: today's crossfade filter with `scale=960:540` in front. The encoders stay as they are.
- [x] stderr of deno: the first line that starts with `PARTS ` is the parts; `FRAME N` is the progress; of the other lines keep the last 30 for the fault text. No line for 120 s: end it with the fault "no frame came for 120 seconds".
- [x] Parts: a list; each needs a name and a box of 4 finite numbers. `zh` may be missing: use the name. Cut the box to the picture; less than 2 pixels wide or high after that is a fault. Two parts with the same name are a fault.
- [x] A fault of the program is `Unfinished::Fault(text)`, cut to 2000 letters and with the folder path taken out. Everything else, also a broken pipe because ffmpeg ended, is `Unfinished::Failed`.
- [x] One film is drawn at a time in the whole app: one static `Mutex`, as `TURN` today.
- [x] `film::copy(from, to)`: folders and plain files only; links are skipped.

### codex.rs

- [x] `thread(handle, dir, model)`: always `workspace-write`; `ai.rs` follows.
- [x] `turn`: while it runs, `Said::Text` gives the text of the newest message only. The result has the messages that are not `commentary`; with none, the last one.
- [x] `Said::Painting` and `Said::Painted` carry no path. The originals in `generated_images` are still deleted after the turn.

### check.rs

- [x] `Take` keeps `n, name, zh, folder, off: Vec<String>, parts, clip, phase`. `Part` is `name, zh, box`, from `film.rs`.
- [x] Gone: `scene`, `plain`, `numbers`, `painted`, `tidy`, `slots`, `present`, `borrowed`, `merge`, `sheet`, `pictures`, `rows`, `Seen`, `catch_up`, `leave_out`, `keep_painting`, `art`, `measured` and what only they used.
- [x] `check_open` writes `run.js` into the session folder.
- [x] `lay_out`: at the start of every job empty `make` (keep the folder itself) and copy each take's folder to `make/N`.
- [x] `beginning`: fills `<PICTURE> <FOLDER> <COPIES> <COMMAND> <FFMPEG> <WIDE> <TEN>`. `<COPIES>` is 6, for one of several 2. BACK holds only the chat.
- [x] NOW is sent before every message of the main conversation except FIRST and START: one line for each animation: `Number 2, "First Snow" 初雪, preview PATH. Chosen. Switched off by the user: Snow.` With none yet: `None. The first one is number N; its folder is empty.` and `make/N` is made.
- [x] `think`: reads WORDS and SCENE. `number` in SCENE counts only in Chat and must be one of the list; otherwise the wanted number is used. A fault or an unreadable answer goes back with BAD, 3 tries in all. Words are kept when the animation fails.
- [x] First look, 3 steps: 1 `look`: FIRST, only when there are no words yet; the words are kept at once, so title and thumbnail are there early. 2 `make`: START. 3 `qc`: SEE. No WORDS in the answer to FIRST is no error.
- [x] Animate Again with 1: 2 steps: 1 `make`: `make/NEW` is a copy of the chosen one; NOW, AGAIN and the picture. 2 `qc`. The new one takes over `off`.
- [x] Animate Again with 2 to 5: IDEAS as today, then `make/NEW` for each idea is a copy of the chosen one, a thread of its own with BASE, BACK, MAKE, then SEE.
- [x] While one of several is made, its newest message is shown in the chat with its label as the tag, and its answer takes that place. One that fails leaves no message of its own.
- [x] Chat: NOW and the message. A SCENE for number N replaces the folder, parts and clip of N, keeps the names in `off` that still exist, and chooses N.
- [x] A part switched on or off draws the preview again from the same folder with the new `off`. No AI.
- [x] Undo and switching a part keep the conversation, because NOW tells the state. Cancel and errors end it, as today.
- [x] `percent` is `null` when it is not known: only the preview and "several" have a number.
- [x] `view`: parts with `id` (`p0`, `p1` …), `name`, `zh`, `box`, `on`.
- [x] `check::chosen` returns the folder and `off` of the chosen animation; `check::working` says whether a job runs.

### picture.rs, main.rs

- [x] `PictureTask` keeps `Option<(folder, off)>`; `None` is the still picture. A fault while drawing the video: "The animation couldn't be drawn. Try again."
- [x] Closing the window while an animation is being made asks "Stop everything and quit?" as for other jobs. Ask `check::working` before locking `inner`.

### web/index.html

- [x] Step names by phase: `look` "Listening to your song and looking at your picture" or "Looking at your picture", `make` "Making the animation · takes 10 to 25 minutes", `preview` "Making the preview", `qc` "Checking the result". Several: as today, with "takes 10 to 25 minutes" while none is ready.
- [x] The bar has a value only when `percent` is not null.
- [x] Default effort `high` in place of `medium`; a choice the user made stays.
- [x] Nothing else on the page changes.

### Text and version

- [x] `CLAUDE.md`: this plan in the list; "Make Music Videos" says how it works now: Codex writes `film.js`, `run.js` runs it in deno with read access to its folder only, 6 frames at once, `make` and `kept`; `check.txt` holds facts and the owner's own words about movement, and still no rule of taste, amount, style or camera, and no effect for one kind of picture. The formula, `draw.rs`, 8 frames and "6 moments" sentences go.
- [x] Version 2.7.0 in `Cargo.toml` and in the entry of this package in `Cargo.lock`.
- [x] `cargo fmt --check`, `cargo clippy --offline -- -D warnings` for Apple chip and Intel, `cargo tauri build --bundles app` as in `CLAUDE.md`.
- [x] `film.rs` tried for real without the app, for example with a throwaway program in `target`: preview and video from a `film.js`, a part switched off, a program with a fault, one that never ends, Cancel in the middle with no deno or ffmpeg left. Delete it after that.

### Last round, after the films and the trial of the app

Facts: in three films made by the app the painted grass was greener than the picture, and a dog's red-brown fur turned yellow-brown when it sat down. Told of it, Codex measured both and the faults were gone. With the fact in the text, a record room came out right at the first try in 9 minutes. The owner's Mac sleeps on battery about a minute after the display (`pmset -g custom`: `sleep 1` on battery, `sleep 0` on power); App Nap off does not stop that. Two films made by the app measured 0.73 and 1.31 GB for an hour.

- [x] `src-tauri/src/check.txt` is again byte for byte `tmp/private/film-assets/check.txt`; the only new thing is the fact about colours.
- [x] The Mac stays awake while the app works: a small guard that starts `/usr/bin/caffeinate -i -w <pid of the app>` and ends it when it is dropped, without a new crate. It lives in the worker thread of an animation (`check.rs`) and of a video (`picture.rs`) for as long as the work lasts, also when the work fails or is cancelled. Mac only; when it cannot be started the work goes on. Nothing on Windows.
- [x] `film::command` without the unused `app`; the page says 1.3 GB for an hour of animated video instead of 0.9.
- [x] `CLAUDE.md`: one line on staying awake, in "Lifecycle and file access".
- [x] `cargo fmt --check`, `cargo clippy --offline -- -D warnings`, `cargo tauri build --bundles app` as in `CLAUDE.md`.

### Quit with Cmd+Q

Facts, tried in the built app on 2026-12-28 while an animation was being made: the close button asks "Stop everything and quit?", No goes on working, Yes ends everything within a second. A quit from the app menu, Cmd+Q or the Dock closes the app at once and asks nothing, so 20 minutes of work can be lost. Tauri's default Mac menu sends `terminate:` (`muda-0.20.0/src/platform_impl/macos/mod.rs:944`); `tao-0.37.3` has only `applicationWillTerminate`, so `RunEvent::ExitRequested` never comes and only `RunEvent::Exit` does. Nothing stops the running tools on that way out.

- [x] Mac: the Quit item of the default menu is replaced by our own with the same words, place and Cmd+Q, and it calls `request_close`. The rest of the default menu stays.
- [x] `RunEvent::Exit` stops every running tool, for the Dock and for logging out, where no question can be asked without new native code. The part of `quit` that stops everything becomes one function used by both; nothing is written twice.
- [x] `CLAUDE.md`: the line about closing also names Cmd+Q and the Dock.
- [x] `cargo fmt --check`, clippy and the build as above.

## Tests by Claude

- [x] The instructions alone, with the owner's cat picture: medium took 10 min, the cat walks, a faint round seam on the thigh; high took 16 min, the cat walks, turns round, looks at the leaves, blinks and goes behind the curtain, no seam found. High stays the default.
- [x] The built app with its own HOME: first look (20 min), two at once (10 min), More (1.5 min), part off (3 s), Chat (under 40 s), Undo, Cancel in the middle, close while it works, video of a 95 s song.
- [x] Another picture than the cat (dog, cat, bird, record, boat, lamp), made by the app itself in 20 min and looked at in steps of 1/8 s and where the loop joins: legs step, paws stand, the record turns alone, the loop joins. Small fault: the painted grass is a little greener than the picture.
- [x] After Cancel and quit no deno, ffmpeg, caffeinate or codex of the app is left: close button with No and Yes, the Quit item with No, and a quit as from the Dock while ffmpeg was running.
- [x] For Windows: clippy for `x86_64-pc-windows-msvc` on the Mac with a stand-in C compiler. The first real Windows build is the one of the release.

## Known limits

- Not tested on Windows. Codex has to run commands there inside its own protection, and that has open faults at OpenAI. The error is then shown in the chat, and the still picture works as before.
- A change in Chat can take minutes when Codex has to paint. A small one ("wag the tail more") took under 40 s in the test, and only one number of the program changed.
- The preview shows 12 of 60 seconds.

## KISS / DRY verdict

- KISS: the formula engine, the parts JSON with its checks, the measuring, the contact sheets and the "what has Codex seen" bookkeeping go. In their place: one 60-line runner and folders that are copied. No new crate: deno and ffmpeg are already there.
- DRY: Codex tests with exactly the command the app uses. Preview and video use the same function. One state text (NOW) replaces TAKES, CHOSEN and the measured lists.
