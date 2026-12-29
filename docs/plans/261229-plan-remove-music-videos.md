# Remove Make Music Videos, keep Cut a YouTube Video

Status: asked for by the owner on 2026-12-29, who also approved its release the same day. One phase. Version 3.0.0.

## Goal

Video Cutter does one thing again: cut a YouTube video, or save its sound as MP3. Everything that only served Make Music Videos is gone: page, Rust, prompts, permissions, build secrets and texts. Everything Cut does in 2.9.0 works and looks the same.

## Facts

| Fact | Source |
|---|---|
| "Remove the whole Make Music Videos tab, everything, and leave only Cut a YouTube Video." | the owner, 2026-12-29 |
| Cutting never calls the music modules. `job.rs`, `process.rs` and `tools.rs` import only from `main.rs` and `process.rs` | `use` lines, 2026-12-29 |
| Every change to `process.rs` since 2.2.0 served music: `run_with`, `keep_awake`, stdin, redirected output, the `codex` exception | `git diff 914facf HEAD -- src-tauri/src/process.rs` |
| The crates and their features are the same as in 2.2.0, before the first picture feature | `git show 914facf:src-tauri/Cargo.toml` |
| `core:event:default` came with dropping pictures on the window; 2.2.0 had no permissions | `git show 914facf:src-tauri/capabilities/default.json` |
| The microphone entitlement and `Info.plist` exist only for voice | `Entitlements.plist`, `Info.plist` |
| `YOUTUBE_CLIENT_ID` and `YOUTUBE_CLIENT_SECRET` were never set, so no release could upload | `gh secret list`, 2026-12-29 |
| deno stays: yt-dlp needs it for YouTube | `tools.rs`, `yt_args` |
| MP3 (2.8.0), the window after an update (2.8.0) and the language (2.9.0) are part of Cut or of the app and stay | their plans |

## Work

1. **Rust, delete:** `ai.rs`, `check.rs`, `check.txt`, `codex.rs`, `film.rs`, `picture.rs`, `run.js`, `youtube.rs`.
2. **`process.rs`** goes back to its 2.2.0 text (`914facf`).
3. **`main.rs`:** no modules, commands, state fields, `pictures`, `new_sign_in` or `Language::name` of the removed parts. `state` returns version, update, tools, settings, os, jobs and targets. Closing asks only while a download runs. The start still clears `work`, `thumbs` and `textures`, so an update from an old version leaves nothing behind. App Nap stays off and `backgroundThrottling` stays, because long cuts run while the window is covered.
4. **`job.rs`:** `create_output` is private again. Nothing else changes.
5. **Mac permission:** delete `Entitlements.plist` and `Info.plist`, and the `entitlements` line in `tauri.conf.json`. `capabilities/default.json` has an empty permission list.
6. **Release workflow:** the two YouTube secrets go, for Mac and Windows.
7. **Page, top bar:** the two tabs become one centred title, `<h1>`, "Cut a YouTube Video". The round button on the right stays in its place with a gear and the name Settings. Its panel keeps Language, version, Guide and update. The AI and YouTube sections go.
8. **Page, rest:** Add, Check, Publish, steps, footer, sign-in, chat, voice, drag and drop and all their code and CSS go. The guide shows only Cut, without tabs. Update asks only while a download runs: "Updating stops your downloads." The Cut form, Downloads, preview, colours, sizes and window stay as they are.
9. **`web/zh.js`:** only texts that the page or Rust can still show, plus Settings. No kept text loses its Chinese.
10. **`CLAUDE.md`:** drops the Make Music Videos section and every other mention of it, names this plan, and says in one line that the plans 261212 to 261228 about pictures, music videos and Check describe a removed feature. The plan files stay as history.

## Checklist

- [x] No mention of codex, music video, picture task, microphone, channel, playlist or Publish in `src-tauri/src`, `web`, `tauri.conf.json`, `.github` and `CLAUDE.md`, except the lines this plan names.
- [x] `cargo fmt --check`; Clippy for Mac and for `x86_64-pc-windows-msvc` with the stand-in C compiler; Mac app build into `target/release`. `target/universal-apple-darwin` is not touched.
- [x] Every element id, class and function left in the page is used. Every text left has a Chinese one, and every key left in `zh.js` is used.
- [x] Real runs in the built app: a Fast cut, a Best cut, one reference clip, an MP3, Stop, Try Again, preview with paging, Open Folder, Copy Path, Change, Clear Finished, two links at once.
- [x] Settings: language both ways and kept after a restart, version, Check for Updates, Guide. Target and quality are kept. A 2.9.0 `config.json` loads.
- [x] Closing with a running download asks; Yes stops the tools, No keeps them. Closing with none quits at once. A second launch shows the open window.
- [x] Nothing cut off or covered at 960x640, 1240x820 and 1920x1080, in both languages.
- [x] The built app has no microphone text or entitlement.

Checked on macOS with version 2.9.0 and a separate test home. The source scan found only the two history lines and Cut's existing `--no-playlist`, `mpsc::channel()` and local `publish` method. Windows Clippy used stand-ins for the C compiler and resource tools. No Windows app was run.

The Mac app cut “Me at the zoo” in Fast and Best, made a Kling clip from 0:02, made three clips for paging and saved a 192 kbps MP3. The language check caught labels staying Chinese after a restart. Keeping the original text on the element fixed switching back to English.

The page passed 42 layout checks with a test backend. All 30 comparisons below the header matched the old page, with the video player masked during preview. The four page screenshots use the same test backend and the finished cut's real thumbnail and file details.

For 3.0.0, formatting, Mac Clippy and the offline Mac build passed, and the app started in a separate test home, but blocked window access prevented the Fast cut and the version check in Settings.

## Verdict

- KISS: only deletion; two old files come back as they were, and one heading and one icon are new.
- DRY: nothing is kept twice, and nothing is kept for later. Git has the old code.
- Risk: a user who has only made music videos loses that after the update. Their finished videos stay in their folders.
