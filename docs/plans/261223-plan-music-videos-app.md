# Plan: build the approved mock into the real app (one phase)

Status: approved by the owner on 2026-12-23, by voice: "Create the plan, no comments, no guessing, no unit tests, only KISS/DRY, one phase, readable by an AI. Assign it to Sonnet 5.6 at medium effort. When it is done, review it and make sure there is no risk. This one goes in the real app. I want to release it."
Builds on: `261222-plan-music-videos-mock.md`, `261222-plan-mock-missing-parts.md`
Replaces in the app: `261220-plan-three-looks.md`, `261220-plan-design-b.md`

## Goal

The app looks and works like `tmp/private/video-cutter-design-d.html` (the mock), with real files, real AI, real videos and real YouTube uploads. Version 2.4.0.

## Scope

Change only these files:

| File | Work |
|---|---|
| `web/index.html` | Replaced by the mock's page, connected to the backend |
| `src-tauri/src/ai.rs` | New: find, sign in, ask, draw |
| `src-tauri/src/picture.rs` | Scene, graph, preview and the video job |
| `src-tauri/src/youtube.rs` | New: sign in, sync, upload |
| `src-tauri/src/main.rs` | Commands, state, update without its own dialog |
| `src-tauri/textures/snow_far.png`, `snow_near.png` | Already added by the planner. Use them. |
| `src-tauri/tauri.conf.json`, `src-tauri/Info.plist`, `src-tauri/Entitlements.plist` | Window size, microphone and speech permission |
| `src-tauri/Cargo.toml`, `Cargo.lock` | Version 2.4.0 only. No new crate, no new feature flag. |
| `.github/workflows/release.yml` | Two environment variables |
| `CLAUDE.md` | Short facts for the new parts |

- `job.rs`, `process.rs` and `tools.rs` stay as they are. Cutting must keep working exactly as today.
- No code comments, no unit tests, no new library, no commit, no push, no tag, no release.
- Delete code that nothing uses any more: 3 looks, "Other AI" copy and paste, "Add Music to a Picture", the song list, `question`, `check_answer`, `reveal_picture`, `guide.jpg` if unused.
- If something here cannot be done as written, stop and report it. Do not invent a replacement.

## Facts

| Fact | Source |
|---|---|
| Both AIs answer the new question with valid JSON. Codex 15 s (medium effort), Claude 45 s. Both traced the window around the animals in `shape`. | Live test on `n1.jpg`, 2026-12-23 |
| Codex draws a real 1664x936 painting in 48 s with `-s workspace-write`. | Live test, 2026-12-23 |
| Claude draws a simple flat SVG: 37 s at low effort with a 12,000-character limit. Without the limit it was still not done after 6 minutes. | Live test, 2026-12-23 |
| Neither AI can hear a song. ffmpeg makes a spectrogram of 4 minutes in 1.8 s. | `showspectrumpic` on the pinned ffmpeg 6.0, 2026-12-23 |
| Rain and snow stay inside a traced window when their layer is multiplied by a mask. A 480x270 PGM mask, blurred and scaled up, gives soft edges. The two dust textures look wrong as snow, so there are two new snow textures. | Live renders, 2026-12-23 |
| A glow drawn at a quarter of its size and scaled up looks the same and halves the time: a 12 s preview at 960x540 took 7.5 s instead of 13.9 s. | Live renders, 2026-12-23 |
| 10 s of the final loop (rain, steam, lamp) took 22 s and is 1.85 Mbps, or 2.0 Mbps with a camera move. With 192k sound that is about 0.9 GB an hour. A still picture is about 0.21 GB an hour. | Live renders, 2026-12-23; `261212-plan-moving-picture.md` |
| Real scenes change little of the picture: 1.7% for rain, steam and a lamp. The mock's 15% limit would stop almost every video, so it is not built. | `signalstats` measurement, 2026-12-23 |
| `codex login status` and `claude auth status` end with code 0 when signed in and 1 when not. | Run with empty profiles, 2026-12-23 |
| `claude auth login` works without a terminal: it opens the browser and waits on `localhost`. | Run with an empty profile, 2026-12-23 |
| Limit texts. Codex: "You've hit your usage limit". Claude: "You've hit your … limit", "You're out of extra usage", "Your org is out of usage". The apostrophe can be curly. | Text inside both programs, 2026-12-23 |
| In the Mac's web view `ctx.filter` does not exist. `letterSpacing`, `roundRect`, `popover`, `:has`, `color-mix` and `webkitSpeechRecognition` do. | WKWebView test, macOS 27.3, 2026-12-23 |
| The asset protocol sends `Access-Control-Allow-Origin`, so a picture loaded with `crossOrigin="anonymous"` can be drawn on a canvas and exported. | `tauri-2.12.7/src/protocol/asset.rs` |
| Tauri merges `src-tauri/Info.plist` by itself. The hardened runtime is on by default. | `tauri-utils-2.10.4/src/config.rs` |
| Google sign-in for a desktop app: PKCE, a random port on `127.0.0.1`. The client secret is not confidential in a desktop app. | https://developers.google.com/youtube/v3/guides/auth/installed-apps |
| Resumable upload: chunks are a multiple of 256 KB; an unfinished chunk answers 308 with `Range`; ask for the position with `Content-Range: bytes */SIZE`; retry dropped connections and 500, 502, 503, 504; 404 means start again. | https://developers.google.com/youtube/v3/guides/using_resumable_upload_protocol |
| Uploads from unverified projects are no longer locked to private (2026-11-02). Thumbnails may be up to 50 MB (2026-09-14). | https://developers.google.com/youtube/v3/revision_history |
| Quota per day: 100 video uploads. Playlist, playlist item and thumbnail calls cost 50 of 10,000. Lists cost 1. | https://developers.google.com/youtube/v3/determine_quota_cost |
| An unverified app shows a warning page and can have 100 users. In "Testing" a sign-in ends after 7 days. | https://support.google.com/cloud/answer/7454865; https://developers.google.com/identity/protocols/oauth2#expiration |
| The owner's present Google client is of type "web" with one fixed port, for another program. This app needs its own "Desktop app" client. | `~/Downloads/client_secret*.json`, key names only |
| Do not send `defaultAudioLanguage`. Upload settings: Music (10), not for kids, AI use off, private with `publishAt`. | `~/Downloads/video-cutter-handoff.md` §2 and §10 |

## 1. The scene (`picture.rs`)

```
Scene { parts: Vec<Part>, camera: Camera }
Part  { name, zh, move, box: [w,h,x,y], shape: [[x,y]…], on: bool, amount: int, speed: int }
Camera{ move: none|in|out|left|right|up|down|sway, amount: int }
```

One function `tidy(scene)` is used for AI answers and for everything the page sends: at most 10 parts; names cut to 40 characters; boxes rounded and clipped to 1920x1080, at least 8x8; shape points clamped, at most 60, fewer than 3 become an empty list; amount 30 to 160; speed 25 to 300. A part with an unknown move or an empty name is dropped.

`graph(scene, half)` writes one filter graph for the 60 s loop (1440 frames, 24 fps). `half` is for previews: every pixel size, position and shift is multiplied by 0.5 and the output is 960x540. Nothing else differs, so the preview is the first 12 s (288 frames) of the real loop.

- `k = amount / 100`, `s = speed / 100`, `cycles(base) = 5 * max(1, round(base * s / 5))` per 60 s. For dust and ripple: `max(1, round(base * s))`. Whole cycles keep the loop seamless.
- Only parts with `on` are drawn. Order: normal parts in their order, then snow, rain and dust, then the camera.

| Move | Base cycles in 60 s | Amount changes |
|---|---|---|
| spin | 35 turns | nothing |
| glow | 25 | alpha `110 * k`, at most 255 |
| flicker | 180 and 420 | alpha `130 * k`, at most 255 |
| steam | 15 texture heights | `val * 0.75 * k`, at most 1 |
| breathe | 15 | `0.022 * k` |
| sway | 20 | `6 * k` px |
| ripple | 3 and 2 texture sizes | `0.06 * k` and `0.03 * k` |
| rain | 30 (far) and 60 (near) heights | opacity `0.5 * k` and `0.7 * k`, at most 1 |
| snow | 5 and 10 heights down, 1 and -2 widths across | opacity `0.8 * k` and `0.95 * k`, at most 1 |
| dust | as today: 1 and 2 widths, 2 and 4 heights | opacity `0.35 * k` and `0.4 * k` |

- Keep today's formulas for spin, breathe, steam, glow, flicker and ripple apart from the numbers above. Glow and flicker are drawn at a quarter of their size and scaled up.
- **Mask.** For rain, snow, dust, sway and ripple, Rust writes `mask-<n>-<i>.pgm` (P5, 480x270): white inside `shape`, or inside `box` when `shape` is empty (even-odd rule, one test per pixel). In the graph: `format=gray,boxblur=2:2,scale=W:H`. Rain, snow and dust: multiply each texture layer by the mask, then `screen` it on the picture. Sway and ripple: crop the mask to the box and use it with `alphamerge` instead of the old edge formula. This works; it was rendered:

```
[m]format=gray,boxblur=2:2,scale=W:H,format=gbrp,split[m1][m2];
[far]scale=W:H,scroll=vertical=-30/1440,format=gbrp,colorchannelmixer=rr=0.85:gg=0.92[f];
[near]scale=W:H,scroll=vertical=-60/1440,format=gbrp,colorchannelmixer=rr=0.85:gg=0.92[n];
[f][m1]blend=all_mode=multiply[fm];[n][m2]blend=all_mode=multiply[nm];
[b][fm]blend=all_mode=screen:all_opacity=0.5[z];[z][nm]blend=all_mode=screen:all_opacity=0.7
```

- **Camera**, last: `format=yuv420p,scale=2W:2H:flags=lanczos,zoompan=z=…:x=…:y=…:d=1:s=WxH:fps=24`, with `c = 2*PI*5*on/1440` (one move every 12 s), `mx = (iw-iw/zoom)/2`, `my = (ih-ih/zoom)/2`. x and y are `mx` and `my` where not named.

| Move | Zoom | Position |
|---|---|---|
| in | `1+0.15*k*(1-cos(c))/2` | |
| out | `1+0.15*k*(1+cos(c))/2` | |
| left, right | `1+0.1*k` | x = `mx*(1+0.95*cos(c))`, right: `mx*(1-0.95*cos(c))` |
| up, down | `1+0.1*k` | y = `my*(1+0.95*cos(c))`, down: `my*(1-0.95*cos(c))` |
| sway | `1+0.08*k` | x = `mx*(1+0.7*sin(c))`, y = `my*(1+0.3*sin(2*c))` |

- A scene with no part on and no camera is a still picture: today's still path, no graph. `encode` stays.

## 2. The AI (`ai.rs`)

Move `find_ai`, `ai_path`, `codex_models`, `claude_models`, `tool_error` and `run_ai` here. One private function `run(app, dir, ai, model, effort, prompt, schema, images, write, seconds)` serves asking and drawing.

| Command | Body | Answer |
|---|---|---|
| `ai_state` | none | `{codex:{installed,signedIn}, claude:{installed,signedIn}, models}`. Both checks run at the same time, 15 s at most each. |
| `ai_sign_in` | `{name}` | Runs `codex login` or `claude auth login`, 5 minutes at most, then answers like `ai_state`. Not signed in after that: code `sign_in`, "Sign-in didn't finish." |
| `cancel_sign_in` | none | Stops the running sign-in, AI or YouTube |
| `get_ai` | `{name}` | Opens https://learn.chatgpt.com/docs/codex/cli or https://code.claude.com/docs/en/setup |
| `ask` | `{session, ai, model, effort, song, message, history, current, pins, shots, example}` | The answer below, tidied |
| `draw` | `{ai, model, effort, song, reference, avoid}` | `{why, path}` from Codex, `{why, svg, folder}` from Claude |
| `save_drawing` | raw PNG, header `folder` | `{path}` |

- `song` is `{path, name, seconds, tags}`. `media_info` gains `tags`: title, artist and genre from ffprobe's `format_tags`, joined with ", ".
- Once per session and song: `song.png`, from `-ss max(0, middle-120) -t 240 -i SONG -lavfi showspectrumpic=s=1200x500:legend=1:scale=log:fscale=log -frames:v 1`. If it fails, go on without it.
- Any error text that contains (lower case) "usage limit", "hit your" with "limit", "out of extra usage", "out of usage" or "out of credits" gives code `ai_limit`. All other errors stay as today.
- Never write to the log: the user's messages and answers. The log already writes the arguments; the question goes in by stdin.
- Codex asks with `-s read-only`; only drawing uses `-s workspace-write`, in its own new folder `thumbs/draw-<id>`. Claude keeps `--allowedTools Read`; drawing adds `--effort low` when no effort is picked. Drawing may take 300 s.

### The question

First look, chat and copying a motion use the same text and the same answer form. Facts from the live test: this wording works with both AIs.

```
You help make a long music video from one still picture and one song. The picture loops calmly while the song plays. The picture is <WHERE>. It is 1920x1080 pixels.

The song: "<SONG>", <LENGTH>. Tags: <TAGS>. You cannot hear it. song.png is its spectrogram: time runs left to right, low notes are at the bottom, brighter means louder. Use it and the song's name to judge the pace and the mood. Never say you heard the song.

Mark every part that would move in real life, the clearest one first, 3 to 7 parts. Use only these moves:
- spin: a round thing that turns, like a record label. Box only the turning part, tightly.
- glow: a lamp or light that gets softly brighter and dimmer.
- flicker: a candle, fire, neon sign or screen that blinks softly.
- steam: steam or smoke rising from a cup, pot or chimney. The box is the air above it; steam starts at the box's bottom edge.
- breathe: a sleeping person or animal whose body rises and falls.
- sway: leaves, plants, curtains, hair or flags moving in a breeze. Never an animal.
- ripple: water or a wet floor with small rings.
- snow, rain, dust: falling snow, falling rain, or specks floating in light. Only where it would really be: the sky, the window glass or the beam of light.

Each part has:
- name: 1 to 3 English words, like "Window rain". zh: the same in Chinese.
- box: [width, height, x, y] in pixels of the 1920x1080 picture; x and y are its top-left corner. Inside the picture, tight, whole numbers, at least 8 wide and high.
- shape: for snow, rain, dust, sway and ripple, 4 to 40 points [x, y] that trace the outline of the area where it shows, in order, going around everything that stands in front of it, such as animals, people, plants and window frames. For the other moves an empty list.
- on: true for the parts that suit the song and the picture. false for parts that could move but are better still.
- amount: 100 is normal, 30 is faint, 160 is strong. The movement must be easy to see on a phone, so start at 100 or more. speed: 100 is normal, 50 is half, 200 is double.

camera: "none" unless the user asks for the whole picture to move. in, out, left, right, up, down and sway are slow camera moves. amount as above.

words, for YouTube:
- genre: the kind of music in 1 to 3 English words, like "Cozy Jazz". genreZh: the same in Chinese.
- use: what the song suits best.
- scene: a title for the picture in 2 to 4 English words. sceneZh: the same in Chinese.
- line: one simple English sentence that says what the picture shows. lineZh: the same in Chinese.
- tags: 3 English search words about the picture, separated by commas.
title, description, tags: "" unless the user asked for their own text; then exactly that text.
side: left or right, the side of the picture that is quieter, where the thumbnail text covers no face.

reply: one or two short, simple sentences for the user that say what moves now. Use the user's language, English or Chinese; English when they have not written anything.
ideas: 3 short things the user could ask for next, at most 5 words each, in the same language.
```

With an example video, add today's sentences about `example.jpg`, with "Make the parts copy the motion in the example, even if the picture itself does not show it". With a chat message, add: "This is what you gave before, with the user's own changes:" and `current` as JSON; the last 10 chat lines; "The user now says: …"; pins and screenshots as today; then "Return everything again with the requested change. Keep everything the user did not ask to change, including parts that are off. If they only ask a question, change nothing and answer it in reply. If they ask for something these moves cannot do, say so in reply and suggest the closest move. One video is made at a time." End with "Answer only with JSON in this shape:" and the shape.

The schema is the one in the shape: `reply`, `ideas`, `parts`, `camera`, `words` (`genre, genreZh, use, scene, sceneZh, line, lineZh, tags`), `title`, `description`, `tags`, `side`. Every key is required, `additionalProperties` false. `use` is one of Sleep, Work & Study, Cafe, Relaxing, Reading.

### The drawing

```
Draw one new picture for a long, calm music video. The song is "<SONG>", <LENGTH> long. Tags: <TAGS>. You cannot hear it; song.png is its spectrogram (time left to right, low notes at the bottom, brighter is louder). Use it and the name to judge the mood.
The picture: one small, warm story moment, landscape 16:9, painted and cozy, bright enough to read on a phone. Fill the whole picture with the scene, and keep the left or right third calmer, for a title. Include 2 or 3 things that could move gently: a window with weather, a lamp, steam, a candle, water, leaves or a record. No text, no letters, no logo, no watermark, no people.
```

- With a reference: "reference.png shows the style and direction the user likes. Follow its style, light and mood, and any characters in it. Make a new scene, not a copy." Rust makes `reference.png` with ffmpeg, 1280 px wide.
- With `avoid`: "These were shown before. Make something clearly different: …" with the earlier `why` lines.
- Codex: "Make it with your image generation tool, not with code. Save it as drawn.png in the current folder. Then answer with one short sentence of at most 15 words that says what it shows and why it suits the song." `why` comes from `-o said.txt`. No `drawn.png`: "Codex didn't make a picture. Try again."
- Claude: "Draw it as one SVG with viewBox="0 0 1920 1080", at most 12000 characters, using only shapes, paths, gradients and blur filters inside the file: no script, no links, no images, no fonts. Work in layers from back to front with soft light and shadow, so that it looks painted, not flat." and `why` as above; schema `{svg, why}`. The page draws the SVG through an `<img>` with a blob address on a 1920x1080 canvas and sends the PNG with `save_drawing`.
- The result goes through `load_picture` like any picture.

## 3. Preview and video (`picture.rs`)

- `preview {session, scene}`: the half-size graph, 288 frames, preset `veryfast`, CRF 28. Answers the path. A new preview deletes nothing.
- `save_thumbnail`: raw JPEG, header `session`, saved as `thumbnail.jpg` in the session folder.
- `start_video {session, song, name, scene, upload}` replaces `start_picture`. One song. `upload` is null or `{channel, playlists:[id], newPlaylists:[name], publishAt, deleteAfter, title, description, tags:[…]}`.
- The file is `<save folder>/<name>/<name>.mp4`, with today's name cleaning and folder numbering.
- Job in `state.pictures`: `{id, name, phase, percent, folder, file, seconds, bytes, upload, error}`. `upload` is null or `{channelName, lists, publishAt, videoId, deleted, note}`. Phases: `loop`, `join`, `check`, `upload`, `confirm`, `done`, `stopped`, `error`.
- `check`: ffprobe finds one video and one audio stream and a length within 1 s of the song. If not: "Check failed. The video is not complete." and the file is removed.
- `upload_again {id}`: only for a job in `error` that has a finished file and an `upload`. It starts at the upload, never renders again.
- `stop_video {id}`, `open_video {id}` as today's picture commands. Stop during an upload keeps the finished file.

## 4. YouTube (`youtube.rs`)

- `option_env!("YOUTUBE_CLIENT_ID")` and `option_env!("YOUTUBE_CLIENT_SECRET")`, read when the app is built. Without an ID, `youtube_state.available` is false, and the page shows no YouTube anywhere: no row in the sheet or Profile, no switch in Publish, only Save. In `release.yml`, pass both from the repository secrets of the same names.
- Commands: `youtube_state`, `youtube_connect`, `youtube_sync`, `youtube_disconnect {id}`. All answer `{available, syncedAt, channels:[{id, name, image, expired, playlists:[{id, name, count}]}]}`. Tokens never go to the page or the log.
- Saved in `<config>/VideoCutter/youtube.json` with `TempFile` (0600, atomic): per channel the refresh token, name, image and playlists.
- **Connect.** `TcpListener` on `127.0.0.1:0`. Verifier: two `new_id()` values joined (64 characters). Challenge: SHA-256, base64url without padding (a small function; no crate). `state`: `new_id()`. Open `https://accounts.google.com/o/oauth2/v2/auth` with `client_id`, `redirect_uri=http://127.0.0.1:PORT`, `response_type=code`, `scope=https://www.googleapis.com/auth/youtube`, `access_type=offline`, `prompt=consent select_account`, `state`, `code_challenge`, `code_challenge_method=S256`. Wait 5 minutes at most, check every 100 ms whether it was cancelled. Ignore requests without the right `state`. Answer the browser with one line: "You can close this page and go back to Video Cutter." Then exchange the code at `https://oauth2.googleapis.com/token`, read `channels?part=snippet&mine=true` and the playlists, and save. The same channel again replaces its token. No channel: "This Google account has no YouTube channel."
- **Sync** reloads every channel at once, 50 playlists a page, all pages. The app syncs by itself once after it opens, in the background. `invalid_grant` marks the channel `expired`.
- **Disconnect** forgets the channel on this computer. It does not revoke at Google, because that would sign out the user's other channels of the same account.
- **Upload**, in this order:
  1. Make the new playlists (`playlists.insert`, public) and keep their IDs in the job, so a second try makes none twice. Replace `list=NEW` in the description with the first new ID.
  2. `videos?uploadType=resumable&part=snippet,status`: title, description, tags, `categoryId` "10", `defaultLanguage` "en"; `privacyStatus` "private", `publishAt`, `selfDeclaredMadeForKids` false, `containsSyntheticMedia` false.
  3. Send chunks of 8 MB read from the file. `percent` follows the bytes YouTube has. Each request runs as its own task; every 200 ms look whether Stop was pressed, then abort it. Dropped connection, 500, 502, 503, 504: wait 1, 2, 4, 8, 16 s, ask for the position, go on. 404: start the upload again once. 401: refresh once.
  4. `confirm`: `thumbnails/set` with `thumbnail.jpg`. If YouTube refuses it, go on and put "YouTube did not take the thumbnail. Add it in YouTube Studio." in `note`.
  5. `playlistItems.insert` for every playlist. A failure goes in `note` too.
  6. Read `videos?part=status&id=`. It must be `uploaded` or `processed`. Only then, and only when `deleteAfter` is true, delete the one MP4, and its folder if it is empty.
- Errors: `uploadLimitExceeded`, `quotaExceeded`, `rateLimitExceeded`: code `upload_limit`. `invalid_grant`: code `signed_out`, "YouTube signed you out. Connect again in Profile." Everything else: "The upload failed. The file is kept." plus Google's own message.
- Connection timeout 30 s, request timeout 600 s. Only `https://*.googleapis.com` and the `Location` address YouTube gives on `googleapis.com` ever get a token.

## 5. The page (`web/index.html`)

Start from the mock's CSS, markup and script. Its look, words, order and behaviour are approved. Change only what is listed here.

**Leave out**: the Mac menu bar, the fake window and its three buttons, Simulate, Show Video Cutter, the fake Finder and file sheets, all fake data, the canvas drawing of movement (`paint`, `effect`, `weather`, `rigid`, `camera` and their tables), the fake chat answers (`aliases`, `intent`, `namesIn`, `answerQuestion`, `editInfo`, …), and the "Too little movement" limit. The page fills the window; `--bar` and `--trim` go. Window: 1240x820, at least 960x640.

**Keep from today's page**: `videoURL`, `timestamp`, `api`, `refresh` and its polling, `copyText`, the settings queue, `lookup`, `start`, job cards from `state.jobs`, the preview dialog with a playing video, "Getting video tools ready" with its progress (on Cut, and in the status line of Add), and tool errors.

| In the mock | In the app |
|---|---|
| Choose… | The system's file window: `pick_files` with `picture` (pictures and videos), `song`, `shots`, `video` |
| Drop a file | Tauri's `onDragDropEvent`, as today. On Add: a picture or a song by its type; a video on Picture gives its middle frame, on Song its sound, and with both boxes empty it fills both. On the Chat side: screenshots. |
| Suggest by AI | `draw`. The line under the picture is `why`. Every earlier `why` is sent in `avoid`, so nothing comes back twice. No "all shown" state. |
| Suggest with Reference… | The system's file window for one photo, then `draw`. No song yet: ask for the song first, then go on. |
| Looking at your picture… | `ask` without a message, when Check opens for a new picture or song. One result per picture and song is kept. |
| The moving picture | The still picture with the preview clip over it (`<video loop muted playsinline>`), "Updating preview…" while a new clip is made. Only the newest wish is rendered; older ones are dropped. |
| Chips, More, Less, Turn on, Turn off, Keep Still, Animate Everything, Undo | In the page, without AI. More and Less: amount ±25. Animate Everything: every part on, the next of the 8 camera moves, new amounts and speeds, never a result used before in this window. |
| Click a thing in the picture | A button over each part's box. For rain, snow and dust a small one in the middle of the shape. A click elsewhere sets the pin. |
| Chat | `ask` with the message, the last 10 lines, the current state, pin, screenshots and example. The answer replaces the state; what the AI left "" is unchanged. One Undo for everything. `ideas` are the suggestions. "Keep it still", "animate everything", "undo" and their Chinese forms are answered in the page. |
| Copy Motion from a Video | The sheet with the link field and **Choose a Video…**, then `load_example`, then `ask` with `example`. |
| An AI error that is not a limit | The error in the chat with **Try Again**. Next stays usable; without an answer the words come from the file names, "Relaxing Music" and "轻音乐". |
| Limit reached | Code `ai_limit`: the same request goes to the other AI, with the mock's words. |
| Voice | `webkitSpeechRecognition` in Chinese or English, with a small button that switches the language and remembers it. The final words are sent like typed ones, the reply is spoken with a local voice, then it listens again. Not allowed: "Allow Microphone and Speech Recognition for Video Cutter in System Settings, Privacy & Security." Missing or any other failure: "Voice isn't available here." and on Windows "Press Windows + H to dictate." |
| Thumbnail | The mock's layout on a 1280x720 canvas without `filter`: the whole picture, a dark gradient on the text side (from `rgba(17,12,8,.88)` to clear at 52% of the width), the same text lines. Text that is too wide gets a smaller size, never squeezed. Pictures load with `crossOrigin`. Before an upload: `toBlob` JPEG 0.92, then `save_thumbnail`. |
| Title, description, tags | The mock's `generate` with `words` from the AI. Length in words: whole or half hours from 1 hour up ("3 Hours", "3小时"), else minutes ("45 Minutes", "45分钟"). The playlist link uses the real ID, or `list=NEW` for a new one. |
| Size | About 0.9 GB an hour moving, 0.21 GB an hour still, at least 0.1 GB. |
| Publish | `start_video`. Words by phase: Making the video, Checking, Uploading N% to …, Confirming, then the mock's results. Show in Finder ("Show in Folder" on Windows) is `open_video`. |
| Limit at YouTube | The mock's words. `upload_again` after one hour while the app is open, or with Try Now. |
| Disk almost full | The backend's own error text. |
| Profile | `ai_state`, `youtube_state`, `state`. An AI that is not installed: "Not on this computer" and **Get Codex…** or **Get Claude Code…**. Checked again when the window gets the focus and an AI is missing. Not signed in any more: it is removed from the order. |
| Update | `check_update` and `install_update`. The page asks first with the mock's three texts, so `install_update` no longer shows its own dialog. |
| Remembered | `localStorage`: AI order, Model and Effort, channel, ticked playlists per channel, upload or save, last tab, voice language |

- Everything that comes from a file, the AI, YouTube or a link goes through `esc` or `textContent`. SVG is only ever shown through `<img>`.
- A late answer for an old picture, song or request is thrown away.
- `request_close` says "Stop everything and quit?".
- Windows: no "Mac" and "Finder" in the words; use "This Computer" and "folder" when `state.os` is `windows`.

## 6. Permissions

- `Info.plist`: `NSMicrophoneUsageDescription` "Video Cutter listens when you talk to the AI." and `NSSpeechRecognitionUsageDescription` "Video Cutter turns what you say into text for the AI."
- `Entitlements.plist`: `com.apple.security.device.audio-input` true. In `tauri.conf.json`: `bundle.macOS.entitlements`.

## Risks, and what stops them

| Risk | What stops it |
|---|---|
| Cutting breaks | `job.rs`, `process.rs`, `tools.rs` untouched; the page keeps the same commands; one real Fast cut and one reference clip in the review |
| A video is lost | Never deleted unless ticked and confirmed by YouTube; Stop, errors and limits keep the file |
| A video is uploaded twice | The position is asked before going on; `upload_again` works only after an error |
| A sign-in leaks | Tokens stay in Rust, file mode 0600, never in the log or the page; no secret in the repository |
| The page runs foreign code | `esc`, `textContent`, SVG only in `<img>` |
| The AI changes files | Codex reads only, and writes only in its own empty drawing folder; Claude may only read |
| The loop jumps | Whole cycles in 60 s; the review compares the last and first frame |
| Old settings are lost | `config.json` keeps its form |
| Uncommitted earlier work is lost | Copies in the planner's scratch folder `before-app` |

## KISS / DRY verdict

- **KISS:** one scene form for the AI, the page, the preview and the video. One question for looking, chat and copying. One AI runner for asking and drawing. One video job; an upload is only three more phases. The page is the approved mock, not a third design. No BPM maths, no cut-outs, no speech program, no new crate.
- **DRY:** `load_picture`, `load_example`, `media_info`, `run_with`, `TempFile`, `create_output`, `encode` and the whole cutting part are reused.
- **Verdict: go.** Not possible with today's moves, and not promised: a tail, a bell or a boat that swings or glides. That needs cut-outs and a repainted background.

## Checklist

- [x] Scene, `tidy`, masks, graph, camera, preview, still path.
- [x] Snow, rain and dust stay inside their shape. The loop has no jump.
- [x] `ai.rs`: state, sign in, cancel, get, ask, draw, limits.
- [x] Video job with check, upload phases, `upload_again`, stop, open.
- [x] `youtube.rs`: connect, sync, disconnect, upload, errors. Hidden without a client ID.
- [x] Page: Add, Check, Publish, Profile, connect sheet, Guide, Cut, Downloads, Update, voice.
- [x] Permissions, window size, version 2.4.0, `release.yml`, `CLAUDE.md`.
- [x] No comments in source. No unused code. No new crate.
- [x] `cargo fmt --check`, `cargo clippy --offline -- -D warnings` and the app build pass.
- [x] Page checked at 1240x820 and 960x640 with a stand-in for the backend: every state, no console errors.
- [x] Review by the planner in the real app, 2026-12-23: picture and song with real Codex and Claude to a finished moving video (90 s, both streams, no jump at 60 s) and a still video; one drawing by each AI; chat in Chinese; Keep Still, Undo, Animate Everything; copy motion from a local video; stop while making and while uploading; odd file names; second launch; Windows type check.
- [x] `youtube.rs` against a stand-in Google server: PKCE, sync, 401, dropped line, half chunk, lost last answer, daily limit, lost sign-in, failed status, delete after upload. The bytes arrived unchanged and only once.
- [ ] Not tested: a real YouTube upload, voice with a real microphone, the Windows app itself.
- [ ] One Fast cut and one reference clip: YouTube refuses this network while the VPN is on. The cutting code is unchanged since 2.3.1.
- [ ] The owner makes a "Desktop app" client in Google Cloud and adds the two secrets, then connects a channel and uploads one video.
- [ ] The owner says yes to the release.
