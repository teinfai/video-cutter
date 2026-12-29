# Video Cutter

Video Cutter is a Tauri v2 desktop app for macOS and Windows. Its window loads the bundled `web/index.html`. The page calls Rust commands in `src-tauri/src/main.rs`, `job.rs`, `picture.rs`, `check.rs` and `ai.rs`. The backend downloads yt-dlp, ffmpeg, ffprobe and deno on first use.

Approved plans live in `docs/plans/`. Read the relevant plans before changing behaviour.

- `261121-plan-flova-cutter-v1.md` covers cutting, limits and output.
- `261129-plan-video-cutter-rename.md` covers the name and quality help.
- `261129-plan-design1-update-check.md` covers the single card, Downloads and update messages.
- `261129-plan-tauri-app.md` covers the desktop app, packaging and updates.
- `261130-plan-multi-download.md` covers running many jobs at once.
- `261201-plan-update-button.md` covers the Update button, progress and reopen.
- `261212-plan-moving-picture.md` covers the Moving Picture and Still Picture design.
- `261213-plan-moving-picture-build.md` covers how they are built: commands, AI calls and the ffmpeg graph.
- `261213-plan-ai-model-pick.md` covers the AI error text and the model and effort picker.
- `261223-plan-music-videos-app.md` covers Make Music Videos; it replaces the Moving Picture plans where they differ.
- `261225-plan-check-mock.md` covers the mock of the new Check page.
- `261225-plan-check-real-ai.md` covers Check with Codex: what it does, the screen and several animations at once.
- `261226-plan-check-build.md` covers how Check is built; these three replace the older AI and movement plans where they differ.
- `261227-plan-painted-parts.md` covers painted parts; it changes the two Check plans only where it says so.
- `261228-plan-update-window.md` covers bringing the Mac window to the front after an update and keeping permissions across releases.
- `261228-plan-real-movement.md` covers animation programs, working folders and the preview and video renderer. It replaces the earlier rules for movement and painted parts.
- `261228-plan-after-2-7.md` covers MP3, live voice, Codex speed and usage, thumbnail text, picture suggestions and animations.
- `261228-plan-reference-picture.md` covers how Suggest with Reference follows the chosen picture.
- `261229-plan-whole-caption.md` covers showing the whole caption under a suggested picture and keeping the chat in the user's language.
- `261229-plan-live-progress.md` covers one check per animation, live steps, time left, Cancel and the connected account.
- `261229-plan-app-language.md` covers the language setting and Chinese text.
- `261229-plan-reference-and-song.md` covers how Suggest with Reference uses both the picture and the song.

## House rules

- Keep source free of comments. Verify changes with builds and real runs. The repo has no unit tests.
- Use only the approved crates. Build locally with the repo's offline Cargo cache. There is no npm or frontend build.
- New work starts with a one-phase plan in `docs/plans/YYMMDD-plan-<name>.md`. Include a checklist, facts with sources, and a KISS/DRY verdict.
- Pass tools an argument list. Put the YouTube URL after `--`.

## Why the numbers are what they are

Limits live in `src-tauri/src/job.rs`. Their sources are the owner's Flova notes: uploads must stay at 8 min or less (Flova
rejects 9-10 min), references have per-model maximums, and Kling 3.0 Omni needs at least 3 s.

| Path | Rule | Reason |
|---|---|---|
| Flova upload, Best | re-encode, segment 478 s, GOP 2 s, 4 Mbps video + AAC 192k | parts land at exactly 478 s and about 241-254 MB, under 300 MB |
| Flova upload, Fast | stream copy, segment 470 s, then every part checked `<= 480 s` | copy cuts snap to the next keyframe |
| Reference clips | always re-encode, length = model seconds - 0.1 | AAC padding made "30 s" clips 30.018 s; copy cuts would overshoot |
| Kling 3.0 whole video | a last clip under 3 s is dropped | model minimum |
| Best download (Flova Best and all reference clips) | VP9 up to 1080p, else avc1 up to 1080p; scale to at most 1080p | output is 1080p anyway; 2160p was 8.4x the download (7.08 vs 0.84 GB on `MYPVQccHhAQ`). Every download also passes `-S proto`: without it VP9 "Premium" HLS (616) wins, has no size and downloaded ~10x slower (`F3vSEKruRJc`). ffmpeg's native VP9 decoder is in every build; the pinned macOS build documents no AV1 decoder |
| Encoder | `ffmpeg -encoders` at start: `libx264` (`-preset veryfast`), else `h264_videotoolbox` | measured 2026-11-30 on M1 Pro, 1080p60 VP9 source: libx264 6.7x real time, SSIM 0.979; VideoToolbox 1.06x (one chip shared by every job), SSIM 0.947; a full 478 s libx264 part is 254 MB |

## Tools and pins (`src-tauri/src/tools.rs`)

- ffmpeg/ffprobe come from `eugeneware/ffmpeg-static` `b6.1.1`, deno from `v2.9.8`, each checked against a pinned SHA-256.
  To bump a pin: download the new file, hash it with `shasum -a 256`, update the constant, record it in a plan.
- yt-dlp is always the latest release, verified against that release's `SHA2-256SUMS`, and self-updated with `yt-dlp -U`
  on every start, because YouTube changes break old yt-dlp.
- The updater plugin sets up HTTPS before the tool downloader creates its client. Cached tools can still start if updater setup fails.
- Every yt-dlp call passes `--js-runtimes deno:<path>` and `--ffmpeg-location <bin>`; YouTube needs the JS runtime.

## Lifecycle and file access

- Any number of jobs run at once; each has its own id, work folder, thumbs folder and `Control`. `stop` and `open` take the job `id`. Paste or Enter only calls `lookup` (`yt-dlp -J`); only Start starts jobs.
- Save as starts at MP4 each time. MP3 saves the whole sound in one 192 kbps file named after its folder. The saved video target and quality stay the same.
- A second launch focuses the existing window. Closing it while any job runs asks whether to stop all and quit. On Mac, the Quit menu item and Cmd+Q ask the same question. Quitting from the Dock or logging out stops running tools without asking.
- Media uses Tauri's asset protocol. Rust grants access to the thumbnail cache and each job's output folder. Open and reveal commands accept only a job's folder or one of its listed parts.
- Stop kills that job's running tool process group on Mac or its process tree on Windows. Finished files stay in the output folder.
- On Mac, each animation or video worker runs `caffeinate -i -w <app pid>` to prevent idle sleep until the worker finishes, fails or is cancelled.
- Version comes from `src-tauri/Cargo.toml`. The updater checks at startup and on request and only offers an **Update** button. Update downloads with progress, verifies the signature, writes `<config>/VideoCutter/updated`, stops every job and reopens the app. On Mac, `request_restart` reopens the app, which runs `/usr/bin/open` on its own bundle to bring the window to the front. On Windows the passive installer reopens it with `/R`. The reopened app shows "Updated to version X."
- Profile saves `language` in `config.json`. English (`en`) is the default. Simplified Chinese (`zh`) uses the English keys in `web/zh.js`. Mark user and AI text with `translate="no"`. Chat starts in the app language and then follows the user's last message.

## YouTube behaviour seen in testing

- "Sign in to confirm you're not a bot" appears when the user is on a VPN; the app shows the VPN hint (`blocked`).
- A download can fail once with `HTTP Error 403` and succeed right after; the app retries the download up to 3 times.

## Make Music Videos (`picture.rs`, `check.rs`, `codex.rs`, `film.rs`, `ai.rs`, `youtube.rs`)

- One picture plus one song (or a video, sound only) makes one MP4. The page has Add, Check and Publish.
- One 60 s, 24 fps loop is rendered at 1920x1080 and joined with the song. The preview is 12 s at half size.
- Codex writes `film.js` in `make/NUMBER` and paints layers when needed. The app deletes the original paintings from `~/.codex/generated_images` after the turn.
- Each job starts with fresh working copies in `make`. The app saves each new version in `kept` and uses that copy for both the preview and the video. Codex checks each new animation once, lists faults, then fixes them. Cancel during that check keeps the version made before it. Codex checks chat changes in the same turn.
- Chat, animation cards and voice use the live STEPS list. Time left uses the last completed stages for the same model, effort and speed in `<config>/VideoCutter/times.json`.
- `run.js` runs the program in Deno with read access only to the animation folder and the runner itself. Six frames are drawn at once and sent straight to ffmpeg. Only one film is drawn at a time. `main()` turns App Nap off.
- AI is Codex only, signed in by its own command and used only through `codex app-server` (`codex.rs`). A reached limit returns `ai_limit`. No line from Codex is logged. Its threads start without the user's own plugins, apps and MCP servers.
- One minute from the middle of the song is sent to a model that takes audio. For other models, the first model that takes audio listens once per song and its words are used. When no model can listen, Suggest says so and makes no picture.
- Model, Effort and Speed apply to drawing and animation. The default model is the first listed model that takes audio. The profile shows the connected email, workspace and remaining Codex limits when available. Account details stay out of the log.
- Live voice uses Codex realtime v3 over WebRTC in Check. A separate listener interrupts turns on the voice thread. Requests wait for the current job and use the same chat and Undo as typing. Leaving Check releases the microphone.
- Animate Again makes 1 to 5 animations. The count starts at 1 for each picture and song. The video is made from the chosen one.
- `src-tauri/src/check.txt` holds facts and the owner's own words about movement. Do not add rules of taste, amount, style or camera, or effects for one kind of picture, to the prompts or code.
- YouTube needs `YOUTUBE_CLIENT_ID` and `YOUTUBE_CLIENT_SECRET` at build time. Without them the page hides YouTube. Channels are kept in `<config>/VideoCutter/youtube.json`.

## Where files go

- `dirs::config_dir()/VideoCutter` holds `config.json` and `log.txt`. The log starts fresh on each run and includes tool arguments and stderr.
- `dirs::cache_dir()/VideoCutter` holds downloaded tools in `bin`. Startup clears `work` and `thumbs`; picture sessions live in `thumbs/pic-<id>`.
- Output defaults to `~/Downloads/<title>/`. Settings and cached tools carry over from v1.2.0.

## Verify a change

From the repo root, run the following commands.

```sh
export CARGO_HOME="$PWD/.cache/cargo" CARGO_NET_OFFLINE=true
cd src-tauri
cargo fmt --check
cargo clippy --offline -- -D warnings
cargo tauri build --bundles app --config '{"bundle":{"createUpdaterArtifacts":false}}'
```

This local build uses ad-hoc signing and skips the separate updater archive. Releases use our own certificate from the `MAC_CERTIFICATE` secret so macOS remembers permissions between versions. The release DMG stays unsigned. CI signs updater archives with the release key.

Open the built app under `src-tauri/target/release/bundle/macos/`. Check a Fast cut, a Best cut, live previews, Stop, Change folder, Open folder, Copy path, close confirmation and second launch. Use the Tauri plan for the full manual checks.

Reference results from the Go app on an M1 Pro Mac follow.

| Run | Link | Expected |
|---|---|---|
| Flova upload, Fast | `https://www.youtube.com/watch?v=MYPVQccHhAQ` (3:35:22) | 28 parts, longest <= 480 s, about 1.5 min |
| Seedance 2.5, one clip | same link + `&t=750` | one clip, 29.9 s, starts at 12:30, 1080p |
| Kling 3.0, whole video | `https://www.youtube.com/watch?v=jNQXAC9IVRw` (19 s) | clips of about 7.95 s plus one of about 3.1 s |

## Release

The release workflow signs the universal Mac app with our own certificate from the `MAC_CERTIFICATE` secret so macOS keeps permissions across updates. Local builds stay ad-hoc. After Tauri publishes the release, the workflow replaces the DMG with an unsigned copy. The app inside stays signed.

The workflow also builds a per-user Windows NSIS installer and signed updater artifacts. A `v*` tag publishes the GitHub release right away. The updater sees it as soon as `latest.json` is uploaded. Updating signing secrets and tagging require separate owner approval.

The release workflow automatically checks Apple silicon and Intel Macs in separate runs and uses the first kind that passes. The Windows build starts after the Mac files are published.
