# Plan: Moving picture (one phase)

Status: approved by owner on 2026-12-13. Build details: `261213-plan-moving-picture-build.md` (it replaces the `scene.rs` file and the `ask` job phase below with `picture.rs` and a separate picture job list).
Date: 2026-12-12, updated 2026-12-13
Repo: `video-cutter`
Source idea: `~/Desktop/VC/make_loop_plan.md` and `~/Downloads/pipistudio/scripts/make_loop.py`

## Goal

The goal is a new MP4. The user brings a picture and one or more songs, or a video (MP4) that already has the picture. They get one MP4 per song. There are two tabs for this:

- **Moving Picture**:
  - An AI on the user's computer marks the parts of the picture that can move.
  - The preview shows what moves (bright) and what stays still (dark).
  - The user switches parts on or off, or tells the AI in a chat what to change. They can add a screenshot or point at the picture.
  - The app makes those parts move with ffmpeg. It renders a seamless 60 s loop once and repeats it under each song with a stream copy.
- **Still Picture**: the same steps with no AI and no movement.

A **Guide** panel explains each tab with pictures and very short words.

## Decisions

| # | Decision | Made by |
|---|---|---|
| M1 | The AI only marks parts and picks a move for each. The app moves them with ffmpeg. No AI video model. | Owner ("A: AI finds spots") |
| M2 | Input is a picture plus songs, or a video. A dropped video gives its sound as a song. If there is no picture yet, it also gives its picture (see M13). | Owner ("Picture + music file"; "user may give an MP4 that already has the picture") |
| M3 | One video or many. One job per picture makes one output per song and renders the loop once. **Make 1 Video** and **Make N Videos** follow the song count. Several pictures make several jobs, which already run at once. | Owner ("one, or more than one") |
| M4 | The AI is whatever the user has. The app runs Codex or Claude Code if it finds one, with no API key in the app. Otherwise **Copy Question**: the user asks any AI and pastes the answer back. The first look and every chat message use one question format and one answer format. | Owner ("codex or other ai"); Claude (how) |
| M5 | Preview: **Show what moves** dims the parts that stay still and labels each moving part. The switches below the picture turn each part, and the whole-picture moves, on or off. The moving preview is a 2 s ffmpeg clip, remade after each change. | Owner ("show where it can move and where it can't, let them choose"); Claude (clip) |
| M6 | Moves: **spin**, **glow**, **flicker** (blink), **steam**, **breathe**, **sway** and **ripple**. Whole-picture moves: **dust**, **slow zoom** and **rain**. Glow, steam, breathe, ripple, dust, zoom and rain come from `make_loop.py`. Spin is new for the record label. Flicker and sway are new so the chat can move common things (candles, screens, leaves, curtains). | Claude |
| M7 | The picture is scaled to fill 1920x1080 and centre-cropped (`make_loop.py` stretched it). Loop: 60 s, 24 fps, x264 CRF 27, GOP 48. Output: `<output folder>/<picture name>/<song name>.mp4`. An existing name gets ` 2` added; nothing is overwritten. | Claude |
| M8 | The window has three tabs **on top**: **Moving Picture**, **Still Picture** and **Cut YouTube**. They are not moved to the left. | Owner ("put back on top, don't change") |
| M9 | No AI-made pictures. The user always brings the picture and the music or music video. | Owner ("only user upload image and music/music video") |
| M10 | **Still Picture** tab: picture + songs → MP4 with no movement and no AI. It reuses the Moving Picture steps with every move off: a 60 s still loop with a keyframe every 10 s (GOP 240), then a stream copy under each song. | Owner ("combine image and music and become a video only"); Claude (same steps, GOP) |
| M11 | Any music file ffmpeg can read works. Sound that is already AAC is copied as it is. Any other format (Apple Lossless, MP3, WAV, AIFF, FLAC, Opus, OGG, WMA, CAF) becomes AAC 192k, the same as the app's other outputs. Only the first sound track is used (`-map 1:a:0`), so cover art and extra tracks are skipped. | Owner ("handle most music formats, especially Apple MPEG-4 audio"); Claude (rule) |
| M12 | **Chat** beside the picture (Moving Picture only). The user types what should move, can add up to 4 screenshots (paperclip, paste or drop on the chat) and can **Point** at up to 3 places on the picture. Enter sends. Each AI reply lists what it changed (`+ Left knob · blinks`, `− Floating dust`). The newest reply has **Ask Again**: it undoes that reply and asks the same thing again. The first look is the first chat message, so Ask Again works there too. Simple suggestions appear under the first reply. | Owner ("chat, attach screenshot, enter, ask again"); Claude (Point, suggestions) |
| M13 | Picture from a video: when a video is dropped and no picture is chosen, the app takes the frame at the middle of the video as the picture. The user sees it and can press **Change**. | Owner ("user may give an MP4 that already has the picture"); Claude (middle frame) |
| M14 | **Guide** button at the top right opens a side panel. It shows "Which tab?" and "What you get" (picture + song = video, video = video, picture + 3 songs = 3 videos) with thumbnails. Then it shows the steps, each with a small picture and a few words. Its content follows the open tab. | Owner ("guide with many pictures and very short words, simple, ADHD") |

Mock: `tmp/private/moving-picture-mock.html` (git-ignored). It has the three tabs, the live preview of every move on the real turntable photo, the chat, Point, Ask Again, the copy-and-paste way, the MP4 input and the Guide.

## The AI's answer (one format for the first look and every chat message)

Pixel numbers on the 1920x1080 picture. Boxes are `[w, h, x, y]`. Every answer is the **whole** list, not a change; the app works out what changed.

```json
{
  "reply": "I made the knobs blink like a candle.",
  "spots": [
    {"name": "Record label", "move": "spin", "box": [292, 144, 652, 416]},
    {"name": "Cup", "move": "steam", "box": [140, 200, 1475, 60]},
    {"name": "Wall light", "move": "glow", "box": [260, 240, 630, 0]},
    {"name": "Left knob", "move": "flicker", "box": [90, 70, 1265, 435]}
  ],
  "dust": true,
  "zoom": true,
  "rain": false
}
```

- `move` is one of `spin`, `glow`, `flicker`, `steam`, `breathe`, `sway`, `ripple`.
- `spin` box: the record label, tight. `steam` box: the air above the cup; steam rises from its bottom edge. `ripple` box: the wet floor (rain).
- Rust checks the answer:
  - every box is inside the frame and at least 8 px wide and tall
  - there are at most 12 spots
  - `reply` is at most 600 characters
  - anything else adds a reply "The AI's answer didn't make sense. Ask again."
- A spot keeps its on/off switch when the next answer has the same name and move.

What the app sends each time:
- The 1920x1080 picture.
- The screenshots.
- The rules and the move list.
- The current answer (with the user's switches).
- The last 10 chat lines.
- The new message, with each Point as `Spot N at (x, y)`.

Nothing is kept on the AI side between messages.

## Verified facts (sources)

| Fact | Source |
|---|---|
| The pinned ffmpeg is 6.0 and has every filter `make_loop.py` uses: `scroll`, `geq`, `zoompan`, `displace`, `blend`, `alphamerge`, `colorchannelmixer`, `lut`, `unsharp`. | `~/Library/Caches/VideoCutter/bin/ffmpeg -version` and `-filters`, 2026-12-12 |
| ffmpeg 8 is not needed. 6.0 takes the filter with `-filter_complex_script` (or inline). | 48-frame render of `vinyl.png` with the pinned build, 2026-12-12 |
| Speed: dust + zoom, 48 frames in 5.1 s on M1 Pro → a 60 s loop (1440 frames) takes about 2.5 min. | same test |
| `-stream_loop -1 -i loop.mp4 -i music -map 0:v -map 1:a -c copy -t N` works on 6.0. A 10 s request gave 10.08 s, h264 24 fps + AAC. | test with `第01辑` as music, 2026-12-12 |
| Spin only the label, not the whole record. Real vinyl reflections stay still, and the tonearm crosses the record but not the label. 33 turns per 60 s is seamless at 1440 frames. | label test on `vinyl.png`, 2026-12-12 |
| The label test showed a double edge and a smeared pin when the box was 10 px loose. The box must be tight, and the spindle must be pasted back unrotated. | same test |
| On the dark turntable photo the dust specks line up in visible columns. | frame and motion map of the specks test, 2026-12-12 |
| Flicker and sway work on 6.0 with `geq` on a cropped box, soft-edged with an alpha `geq`, then `overlay`. Flicker is brightness × (1 + 0.18 sin(2π·3t) + 0.10 sin(2π·7t)); sway is a row shift of 6 sin(2πt/3 + y/30) px. All periods divide 60 s. Frames 0 and 6 differ by an average of 7.0 levels in the flicker box and 1.39 in the sway box, against 0.03 in an untouched area. Both together on 48 frames took 1.05 s. | test on `vinyl.png` (knobs, cup), 2026-12-13 |
| Picture from a video: `ffmpeg -ss 5400 -i 第01辑.mp4 -frames:v 1 grab.png` took 0.41 s on a 3 h file and gave 1920x1080. | test with the pinned build, 2026-12-13 |
| Textures: 7 PNGs, 376 KB in total. They can be embedded with `include_bytes!`. | `~/Downloads/pipistudio/assets/textures` |
| `make_loop.py` requires `cat`; the turntable has none. Every key must be optional. | `make_loop.py` `sunny()`, `rain()` |
| `water_mask` is a hand-made PNG that an AI cannot return. Ripple uses a box with soft edges instead. | `make_loop.py` `rain()` |
| Codex CLI 0.169.0: `codex exec -i <FILE>...` takes several images; the prompt is read from stdin when it is `-`. Use with `--output-schema <file> -o <file> --skip-git-repo-check -s read-only`. | `codex exec --help` |
| Claude Code 2.1.322: `claude -p --output-format json --json-schema <schema>`; it reads the picture and screenshots by path with `--allowedTools Read`. | `claude --help` |
| Claude models since Opus 4.7 return pixel coordinates 1:1 for images up to 2576 px on the long edge, so a 1920x1080 picture needs no scaling. | claude-api skill, `shared/model-migration.md`, "High-resolution vision" |
| Tauri's `dragDropEnabled` is on by default. Drops arrive as a `DragDropEvent` with file paths and a position, not as HTML5 drops. `withGlobalTauri` is already on, so the page can listen through `window.__TAURI__.webview`. | `tauri-utils-2.10.4/src/config.rs` `drag_drop_enabled`; `src-tauri/tauri.conf.json` |
| `tauri-plugin-dialog` is already a dependency and covers picking files. | `src-tauri/Cargo.toml` |
| A still 60 s loop of `vinyl.png` (x264 `slower`, `tune stillimage`, CRF 27) has a video bitrate that depends on the keyframe interval: GOP 48 = 1546 kbps; GOP 240 = 343 kbps (17 s to encode); GOP 1440 = 100 kbps (28 s). With 128 kbps AAC, a 3 h video at GOP 240 is about 0.64 GB. | still loop tests, 2026-12-13 |
| The old VC videos are h264 at 694 kbps and 30 fps plus 128 kbps AAC, 0.83 Mbps in total (1.12 GB per 3 h). | `ffprobe` on `第01辑` |
| Joining 10 min of still loop with the music by stream copy took 0.37 s. | test, 2026-12-13 |
| With the pinned ffmpeg, all 11 tested formats decode and join after conversion to AAC: .m4a AAC, .m4a Apple Lossless, .m4a with cover art, MP3, WAV, AIFF, FLAC, Opus, OGG Vorbis, WMA, CAF. A plain copy into MP4 fails for WAV, AIFF, CAF and WMA. It "works" for Apple Lossless, FLAC, Opus and Vorbis but gives MP4s that many players and sites don't accept, so those are converted too. | format test, 2026-12-13 |
| Converting while joining runs about 87x real time: 10 min of Apple Lossless took 6.9 s, so a 3 h song takes about 2 min. | same test |
| All 9 VC videos are the same still turntable photo, with no cat, 3 h each. | `make_loop_plan.md` |

## Flow

1. Drop or choose files: a picture and songs, or a video. A video with no picture chosen gives its middle frame as the picture (0.4 s).
2. The app asks the AI (Codex → Claude Code → paste), which takes about 30-90 s. The first reply appears in the chat. Marks appear on the picture, with the still parts dimmed.
3. Switch parts on or off, or chat: "make the knobs blink", a screenshot, or **Point** + "make this glow". Each reply takes about 30-90 s. The 2 s preview clip is remade after each change, in about 5 s. **Ask Again** redoes the newest reply.
4. **Make 1 Video** or **Make N Videos**: the 60 s loop takes about 3 min, then each song gets a stream copy. The finished files show in the existing list with preview, Open and Copy path.

## Checklist

- [x] Mock: three tabs on top, Moving Picture with chat and preview, Still Picture, Guide. In `tmp/private/`.
- [x] Owner OK on the mock and this plan.
- [ ] `src-tauri/src/scene.rs`:
  - The answer struct and its checks.
  - The filter builder ported from `make_loop.py`, with every move optional.
  - Spin with a still spindle, plus flicker and sway.
  - Write the textures from `include_bytes!` to `<cache>/textures` at start.
- [ ] AI runner:
  - Find `codex` or `claude` on `PATH`, then in `/opt/homebrew/bin`, `/usr/local/bin`, `~/.local/bin` and `%APPDATA%\npm`.
  - Run it with an argument list in the job's work folder. The prompt goes on stdin; the picture and screenshots are passed as files.
  - Parse the JSON. The paste sheet is the fallback.
- [ ] Commands:
  - `ask`: first look or chat message → answer.
  - `test_clip`.
  - `save_shot`: pasted screenshot bytes → PNG in the work folder.
  - `frame`: picture from a video.
  - `start` gains `picture` and `still` kinds.
  - Stop kills the AI or ffmpeg process through the existing `Control`.
- [ ] Page:
  - Moving Picture tab with chat (Enter sends; Shift+Enter for a new line; no send while the input method is composing).
  - Point, switches, Show what moves, Ask Again and suggestions.
  - Still Picture tab.
  - Guide panel.
  - Drops come from Tauri's drag-drop event: a drop on the chat adds screenshots; anywhere else adds files.
- [ ] Job: phases `ask`, `loop` and `join`. Outputs go in `files`, so the existing list, preview, Open and Copy path work unchanged. Never overwrite an existing file.
- [ ] Asset access for the picture, screenshots, the test clip and the output folder (existing grant pattern).
- [ ] `cargo fmt --check`, `clippy -D warnings`, app build.
- [ ] Real runs:
  - The 9 VC MP4s dropped alone: the picture comes from the video, then 9 files of 3 h with the loop rendered once.
  - `vinyl.png` + one MP3: **Make 1 Video**.
  - Chat on the turntable: "make the knobs blink"; Point at the cup + "sway"; a screenshot of the knobs; Ask Again.
  - pipistudio `cafe.png`: cat, steam, glows.
  - pipistudio `rainy_courtyard`: rain and ripple.
  - A picture with nothing to move: only dust and zoom.
  - One song in each tested format, including Apple Lossless `.m4a`.
  - Still Picture: `vinyl.png` with the 9 VC videos. Expect 9 files of 3 h, about 0.64 GB each.
  - Motion check on each.
  - Stop during the AI, the loop and a join.
- [x] Update `CLAUDE.md`: textures, the AI tools, the loop numbers.

## Known limits / to check

- Mac apps opened from Finder do not get the shell `PATH`, so the app looks in fixed folders. The Windows lookup is untested.
- The AI's boxes may be a few pixels off. The preview shows it. The fix is chat, Point or **Ask Again**. Drag-to-fix boxes can come later if that is not enough.
- Chat replies take 30-90 s each, because every message starts a new Codex or Claude Code run.
- The moves are a fixed list (M6). If the user asks for something else, the AI says so and offers the closest move.
- Pasting a screenshot into the Tauri webview (WKWebView, WebView2) is untested; the paperclip button is the fallback.
- With **Other AI**, the user adds the picture and screenshots to their AI by hand.
- Old iTunes `.m4p` files with copy protection cannot be read; the app shows "This file is protected and can't be used."
- Output is 24 fps even when the music came from a 30 fps video. That is fine for a still picture.
- Size depends on the moves. `make_loop.py` measured 3.2-4.7 Mbps (4.6-7.6 GB per 3 h), so 9 × 3 h could reach about 40 GB. Measure the turntable run.
- Codex and Claude Code run on the user's own plan. The app never stores a key.

## KISS / DRY verdict

- KISS:
  - No new crate, no AI SDK and no key storage.
  - The chat has no AI session: each message sends the whole state and gets the whole answer back.
  - One loop per picture, and a stream copy per song.
- DRY:
  - One answer format and one checker for the first look, every chat message and the paste way.
  - Still Picture is Moving Picture with every move off.
  - It reuses `Job`, `Control`, `App::run`, the encoder check, the dialog plugin and the file list, preview, Open and Copy path.
  - The filter logic is ported once from `make_loop.py`.
