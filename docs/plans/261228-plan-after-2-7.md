# Plan: nine faults the owner found in 2.7.0 (one phase)

Status: approved by the owner on 2026-12-28 ("plan，然后 assign 给 codex … run test 没问题 … release 这个新版本"). Version 2.8.0.
Planned and reviewed by Claude. Built by Codex at high effort.
Changes the plans of Check, Moving Pictures and Multi Download only where it says so.

## Goal

1. The words under a suggested picture never cover the buttons.
2. The words on the thumbnail are always English.
3. A Speed choice next to Model and Effort.
4. Cut a YouTube Video saves MP4 or MP3. MP4 is the default.
5. The profile shows how much of the Codex plan is left.
6. The number of animations starts at 1 for each new picture. 5 chosen gives 5 made.
7. Voice is a real conversation in both directions.
8. Everything in the picture that should move really moves.
9. Suggested pictures are stronger and do not always hold a cat or a dog.

## Facts

| Fact | Source |
|---|---|
| The caption is `position:absolute` below the picture box; its only room is the 22 px margin of the buttons | `web/index.html:133`, `:136`, owner's screenshot |
| No text names the language of the thumbnail; before the AI answers, `wordsOf` puts the song name there | `check.txt` `=== BASE`, `web/index.html:558` |
| Every model in `~/.codex/models_cache.json` has `service_tiers`: id `priority`, name `Fast`, a description such as "2x speed, increased usage". `turn/start` takes `serviceTier`, "for this turn and subsequent turns"; `default` is the standard speed. Without it Codex follows `service_tier` of `config.toml` | codex-cli 0.177.4, JSON schema and cache |
| YouTube sound alone: `-f 'ba[ext=m4a]/ba/b'`. `libmp3lame` at 192 kbps makes 30 min of MP3 in 9 s | run with the app's own tools, 2026-12-28 |
| `account/rateLimits/read` answers in about 1 s and costs nothing: `rateLimits.primary` and `.secondary`, each with `usedPercent`, `windowDurationMins`, `resetsAt`, or null. The answer also holds an account id | codex-cli 0.177.4 |
| The first animation of a picture is always 1. The page keeps an old 5 for ever. `several` goes on with fewer ideas than asked and drops an animation that fails | `web/index.html:493`, `:2057`, `check.rs:994` |
| A live voice works with the ChatGPT sign-in and no API key: `thread/realtime/start` with `version:"v3"` over WebRTC. It understood Chinese, answered in Chinese and handed a request over. The weekly use stayed at 19 % | five runs, two in headless Chrome, three in the app's own window (WKWebView, `tauri://localhost`), 2026-12-28 |
| It needs `capabilities:{"experimentalApi":true}` in `initialize`. WebSocket needs an API key, `v2` is refused | same |
| A handed over request also starts a turn on the voice thread, even with `clientManagedHandoffs:true`. `turn/interrupt` stops it within 5 ms and does not disturb the voice | same |
| Without `clientManagedHandoffs` the voice said "done" before the work was done. With it and `thread/realtime/appendText` it waited for the app and then told the result | same |
| In the app's window `getUserMedia` and `RTCPeerConnection` exist, and wry grants the page the microphone without a second question. macOS asks once. WebView2 on Windows asks by itself | trial app; wry 0.57.4 `wkwebview` and `webview2` |
| `~/.codex/AGENTS.md` of the user reaches every thread of the app: a Chinese question got an English answer with the owner's rules for code. One line in `developerInstructions` that says they do not apply here gave a Chinese answer | two runs side by side, 2026-12-28 |
| Of the owner's film only 20 % of the picture ever changes; of the two films they liked 34 % and 51 % | frames one second apart, difference over 12 of 255 |
| With today's text Codex wrote "a sleeping ginger cat" for a reading song. With the owner's words: mountains that rise from an open book, a glowing paper boat in the rain | six text-only runs, 2026-12-28 |

## Work

### 1. Caption (`web/index.html`)

The caption, the red error and the limit message of the Picture card take their own room between picture and buttons. A caption of 200 characters is shown whole. At 960x640, 1240x820 and full screen: the caption ends above the buttons, the two cards stay equal, nothing scrolls sideways.

### 2. Prompt text (`check.txt`, `check.rs`, `codex.rs`)

- Replace `src-tauri/src/check.txt` by `tmp/private/film-assets/check-2.8.txt`, word for word. It holds the owner's words for 2, 8 and 9 and the texts for the voice.
- In `think`: a letter outside Latin script (alphabetic and above U+024F) in `label`, `top`, `bottom` or `line` counts as a fault of WORDS and goes back through BAD: "the thumbnail text has to be English". Same path as an unreadable WORDS.
- `wordsOf` uses the song name as `top` only when it has no such letter, else an empty `top`.
- `codex::thread` sends `developerInstructions`: "This chat runs inside the app Video Cutter, for a person who makes music videos. The AGENTS.md files on this computer were written for software projects and do not apply here."

### 3. Speed (`ai.rs`, `codex.rs`, `check.rs`, `web/index.html`)

- `codex_models` adds `speeds:[{id,name,about}]` per model from `service_tiers`, and the user's own `service_tier` as `speed`.
- `Pick` gets `speed`: empty, `default`, or 1 to 32 letters, digits, `-`, `_`. `codex::turn` takes the `Pick` in place of the effort and sends `serviceTier` when `speed` is not empty. Drawing a picture uses it too.
- The page shows Speed after Effort, in the chat head and in the profile: Standard, then the speeds of the chosen model by their own names. It starts at what the Codex settings say and falls back to Standard when the model has no such speed. The description of a speed is its tooltip, and one small line in the profile.

### 4. MP4 or MP3 (`job.rs`, `web/index.html`)

- One more entry in `TARGETS`: id `mp3`, label `MP3`, kind `song`, 0 s. The "Cut for" list leaves out kind `song`. `settings` refuses it, so the saved target stays a video target.
- The form gets "Save as" above "Cut for", in the look of Quality: MP4 "Video, cut into parts for the place you choose." MP3 "Only the sound, the whole length in one file." MP4 is chosen at every start of the app. With MP3, Cut for, Quality and Reference clips are hidden and not sent.
- `start` accepts `mp3` only without `mode`, `start` and `quality`.
- `process` for MP3: format `ba[ext=m4a]/ba/b`, no merge container, `length` = `clip` = duration, output size 192 kbps. The same download code, retry, progress, Stop and space check.
- Then one ffmpeg call: `-map 0:a:0 -map_metadata -1 -metadata title=TITLE -c:a libmp3lame -b:a 192k`, written under a hidden name and renamed when finished. The file has the name of its folder plus `.mp3`. `probe_file` may find no video stream; the video paths still fail as today without one.
- The card says "Downloading sound", "Making the MP3", "MP3 ready · length · size". No thumbnail request for MP3; the song icon stands in its place. Preview plays the sound. Open Folder, Copy Path, Stop, Try Again and Clear work as before.
- Guide: step 2 names MP4 or MP3.

### 5. What is left of the plan (`ai.rs`, `web/index.html`)

- New command `ai_usage`: `account/rateLimits/read` through the running `app-server`, returns `[{left, minutes, resetsAt}]` for `primary` and `secondary` where they exist. Nothing else of the answer leaves the function or reaches the log. Any failure gives an empty list.
- Read each time the profile opens. Under the picks of Codex, for each entry: "81% left", a bar, "7-day limit · starts again Mon, Jan 4, 1:46 PM". An empty list shows nothing.

### 6. Number of animations (`check.rs`, `web/index.html`)

- The number belongs to the picture and song in use (`motionFor`), starts at 1 and is no longer kept in `localStorage`. It is used at every press until the user changes it.
- `several`: fewer ideas than asked for go back through BAD with the number that is missing. After the third answer the empty places get the idea "Your own, clearly different from the others", so the asked number is always made.
- An animation that fails for a reason other than the limit, sign-in, a lost Codex or Cancel is made once more from a clean folder and a new thread. Only then the note "Couldn't make …".

### 7. Voice (`codex.rs`, `check.rs`, `main.rs`, `web/index.html`, `Info.plist`)

Working example, tested: `tmp/private/voice-test/` (`page.html` for the page, `rti.py` for the calls).

- Page: microphone with echo cancellation, `RTCPeerConnection`, data channel `oai-events`, offer after ICE gathering (at most 3 s). `voice_start {session, sdp}` returns the answer. The sound of the AI plays from the remote track.
- `codex.rs`: `initialize` with `experimentalApi`. A voice thread through the same `thread()`. `thread/realtime/start`: `outputModality:"audio"`, `version:"v3"`, `transport:{type:"webrtc",sdp}`, `clientManagedHandoffs:true`, `includeStartupContext:false`, `prompt` = VOICE, `initialItems` = one `developer` item, SEEN filled with the song, the animations with their parts, the chosen one and the last 10 messages (the same helper as BACK).
- A listener on that thread: `thread/realtime/sdp` answers the start (20 s at most), every `turn/started` is interrupted at once, `thread/realtime/error` and `closed` end it. One voice at a time.
- `voice_tell {text}` sends `appendText` with role `developer`. `voice_stop` ends the session. Leaving Check, another picture or song, Escape, End, page close and app close all stop it and free the microphone.
- A handed over request (`delegation.created` on the data channel) goes the way of a typed message: `sendRequest`, same chat, same Undo. While the app works, the request waits in line and the voice hears "[From the app] Still working: JOB TEXT, TIME so far. Nothing is finished yet. A new wish is done next." When the work ends, the voice hears "[From the app] Finished. The AI wrote: …" or what went wrong; then the next waiting request starts.
- The mic button works whenever Check is open, also during the first animation. The box shows Connecting, Listening, Speaking or Working, and the last sentence said by either side.
- The old dictation and the voice of the computer go: `webkitSpeechRecognition`, `speechSynthesis`, the language button, `voice-lang`, `NSSpeechRecognitionUsageDescription`.
- Messages: microphone refused: "Allow Microphone for Video Cutter in System Settings, Privacy & Security." On Windows: "Allow the microphone for Video Cutter, then try again." Old Codex: the existing "Update Codex, then try again." Anything else: "Voice didn't start. Try again."

### 8. and 9. Movement and pictures

The text above does the work. The page also keeps the last 20 sentences of shown pictures in `localStorage`, so `SHOWN` still knows them after a restart. No rule for one kind of picture, no fixed effect, no list of subjects.

### Rest

- `CLAUDE.md`: this plan in the list, `voice` and MP3 in the text, the old voice text out. `README.md` if it names any of this.
- Version 2.8.0 in `Cargo.toml` and `Cargo.lock`.

## Rules for the builder

- No comments in source. No unit tests. No new crate or library. No commit, push, tag or release.
- Smallest change that does the work; reuse what is there. Never log a line from Codex or any part of the account answer.
- Leave alone: thumbnail layout and fonts, publish time, loop and preview length, cutting sizes and limits.

## Checklist

- [x] 1 to 9 built, `cargo fmt --check`, `cargo clippy --offline -- -D warnings`, Mac app build.
- [x] Clippy for `x86_64-pc-windows-msvc`.
- [x] Caption at three window sizes with 200 characters. Titles, pictures and buttons of both cards stand on the same lines.
- [x] Song named 读书 B: thumbnail English before and after the AI answers.
- [x] Speed: Standard and Fast reach `turn/start` (`default`, `priority`); a kept choice survives a restart.
- [x] MP3 of a 19 s and a 3:35:23 video; Stop in the middle leaves nothing; MP4 Fast, Best and one clip as before.
- [x] Profile shows the same number as Codex itself.
- [x] New picture shows 1; 5 chosen gives 5 new ones (swans, rain, lanterns, koi, moon), at low effort in 4 minutes.
- [x] Voice in the app's window: ask, be answered, change something, ask while it works, Cancel, End; microphone free after End, Escape, Back and changing to Cut.
- [x] One film on the owner's own picture, looked at in steps of 1/8 s and compared with the old one: 54.7 % of the picture changes in the minute instead of 20.5 %, 10 moving parts instead of 7, 28 minutes at high effort and Standard speed.
- [x] Three suggested pictures for two songs: a reading woman at a round window, a library in a paper boat, a dragon of steam over dumplings. No cat, no dog.
- [x] After Cancel and quit no deno, ffmpeg or codex of the app is left.

## Verdict

- KISS: one phase, no new file, no new crate. Voice uses the same chat as typing, and about 100 lines of dictation go. MP3 is one more target and one ffmpeg call.
- DRY: one `Pick` for model, effort and speed; one path for typed and spoken requests; one download path for MP4 and MP3; all prompt text in `check.txt`.
- Risk: the live voice is marked experimental by OpenAI and can change. Then only the mic button fails, with a message; typing is untouched.
