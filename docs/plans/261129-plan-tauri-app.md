# Plan: Video Cutter 2.0.0 as a Tauri (Rust) desktop app for Mac and Windows — one phase

Status: built by Codex (+ fix 1), reviewed and verified by Claude 2026-11-29; waiting for owner OK to commit, push, add the secret, tag v2.0.0
reviews and verifies. Commit, push, GitHub secret, tag and release only with a separate owner OK.
Repo: `/Users/chengteinfai/Documents/GitHub/video-cutter` (today: Go v1.2.0 at commit `6254c68`).

## Rules for the agent

- No code comments. No unit tests, no test files. No new crates beyond the list in "Crates". No npm, no bundler.
- No guessing: every Tauri config key, plugin API and crate API used must exist in the sources under
  `.cache/cargo/registry/src/` (the crates are already downloaded there). If something in this plan does not match
  those sources, follow the sources and say so in the report.
- The Go code is the specification. Every behaviour, text, number, format string and error message is ported as is,
  unless a checklist item below changes it.
- Build offline: `export CARGO_HOME="$PWD/.cache/cargo" CARGO_NET_OFFLINE=true` before any `cargo` command.
- Do not run git commands. Do not touch `~/.tauri/`.

## Decisions

| # | Decision | Made by |
|---|---|---|
| T1 | Tauri v2, backend fully in Rust; the Go code is deleted. | Owner ("go for tauri") |
| T2 | The page stays `web/index.html` (approved Design 1, unchanged look). Only its backend calls change (checklist C3). | Owner (Design 1); Claude |
| T3 | Same data folders as v1.2.0 so settings and downloaded tools carry over: config = `dirs::config_dir()/VideoCutter`, cache = `dirs::cache_dir()/VideoCutter` (same as Go `os.UserConfigDir` / `os.UserCacheDir`). | Claude |
| T4 | Updates = official `tauri-plugin-updater`; our Go self-updater (saved `video-cutter-<v>` + hand-over) is dropped. Mac: install right after download; Windows: install when the window closes. | Claude (DRY) |
| T5 | Update signing key pair already created: private `~/.tauri/video-cutter.key` (no password), public key below. Private key goes into GitHub secret only at release time, with owner OK. | Claude; owner keeps a backup |
| T6 | Mac: ad-hoc signed (`signingIdentity` `-`), universal (Apple silicon + Intel), bundles `app` + `dmg`. | Claude |
| T7 | Windows: NSIS installer, per-user install (no admin). | Claude |
| T8 | Releases are built by GitHub Actions (`tauri-apps/tauri-action`) on a `v*` tag, published right away (no draft; changed by owner 2026-12-01). | Claude; owner |
| T9 | Version `2.0.0`, single source = `src-tauri/Cargo.toml` `version` (no `version` key in `tauri.conf.json`). | Claude (DRY) |

Updater public key (T5):
`dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDBCODkwQjA1NDQ3RjU1MzIKUldReVZYOUVCUXVKQzFFdjAxc241S21QQnhIb1phajRabnRESm1nc25yYUpMc1dwMTlndTFvY2kK`

## Verified facts (sources)

| Fact | Source |
|---|---|
| Installed: rustc/cargo 1.100.0, tauri-cli 2.12.6, Rust targets `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`; Google Chrome; Xcode. | run on 2026-11-29 |
| Crates prefetched into `.cache/cargo` and resolved: tauri 2.12.7, tauri-plugin-updater 2.14.1, reqwest 0.13.5, zip 9.9.0, sha2 0.11.2, dirs 7.0.0, fs4 0.13.1, flate2 1.1.11 (same major versions Tauri itself uses, so no duplicates). | `cargo tree` on 2026-11-29 |
| Ad-hoc signing = `bundle > macOS > signingIdentity: "-"`, needed on Apple silicon. | v2.tauri.app/distribute/sign/macos |
| Windows installer closes the running app during an update install; `installMode` `passive` installs with a small progress window. | v2.tauri.app/plugin/updater |
| NSIS cross-build on macOS works "with caveats", "not tested as much"; docs advise CI. | v2.tauri.app/distribute/windows-installer |
| Files the app downloads itself get no `com.apple.quarantine`. | `xattr` on 2026-11-29 |
| Page backend calls go through one helper `api(name, body)` for `state`, `start`, `stop`, `settings`, `choose-folder`, `open`, `check-update`, `ping`, plus `/files/` media URLs. | `web/index.html`; `main.go:294-379` |
| Go functions to port: `main.go` (`launch`, `ServeHTTP` routes, `saveSettings`, `filePath`, `open`, `clockTime`, `writeJSONFile`), `job.go` (all 20 funcs), `tools.go` (`bin`, `ytArgs`, `prepareTools`, `fetch`, `ytRelease`, `installTools`, `install`, `unpackTool`), `targets.go`, `platform_*.go` (`openFolder`, `revealFile`, `freeBytes`, `killTree`, `procAttr`). | `grep -n "^func " *.go` |

## Checklist (Codex)

### C1 Project

- [ ] `src-tauri/` with `Cargo.toml` (package `video-cutter`, `version = "2.0.0"`, edition 2021), `build.rs`
      (`tauri_build::build()`), `src/main.rs` plus as few modules as needed, `tauri.conf.json`,
      `capabilities/default.json`, `icons/`.
- [ ] Crates (exactly): `tauri` (feature `protocol-asset`), `tauri-build` (build), `tauri-plugin-dialog`,
      `tauri-plugin-opener`, `tauri-plugin-single-instance`, `tauri-plugin-updater`, `serde` (derive), `serde_json`,
      `reqwest` 0.13 (`default-features = false`, `stream`), `sha2` 0.11, `zip` 9 (`default-features = false`,
      `deflate`), `flate2`, `dirs` 7, `fs4`.
- [ ] Icons: render the page's app mark (white scissors on `#18181B` rounded square, same SVG as `#i-cut` in
      `web/index.html`) to a 1024×1024 PNG with headless Chrome (`/Applications/Google Chrome.app`), then
      `cargo tauri icon <png>`. Keep only the files `tauri.conf.json` references.
- [ ] `.gitignore`: add `src-tauri/target/`.

### C2 Backend (port of the Go code, same behaviour)

- [ ] Commands, one per old route, same JSON in and out as the Go handlers: `state`, `start`, `stop`, `settings`,
      `choose_folder`, `open`, `check_update`. `state` returns the same object as Go `/api/state` (`version`,
      `update`, `canCheckUpdate`, `tools`, `settings`, `os`, `job`, `targets`); `version` = `package_info().version`.
- [ ] Settings in `config.json`, defaults `flova` / `best` / `~/Downloads`; same validation (`findTarget`,
      `validQuality`, folder must exist).
- [ ] Log every tool command line and stderr of this run to `<config>/VideoCutter/log.txt` (truncated at start).
- [ ] Wipe `<cache>/work` and `<cache>/thumbs` at start, as Go `launch` does.
- [ ] Tools: same pinned URLs and SHA-256s for ffmpeg, ffprobe, deno per OS/arch; yt-dlp from its latest release with
      `SHA2-256SUMS`; download progress into `tools` state; same unpack rules (gz for ffmpeg/ffprobe, zip for deno,
      raw for yt-dlp); `chmod 700` on Mac; atomic rename. Same "Could not get the video tools…" error text.
- [ ] Job: port `start`, `execute`, `process`, `download`, `probeFile`, `encodeArgs`, `cut`, `createOutput`,
      `progress`, `parseStart`, `lineOutput`, `matchStderr` with identical yt-dlp/ffprobe/ffmpeg arguments, formats,
      part naming, numbered folders, time-left math, live parts, thumbnails, error codes and texts.
- [ ] Stop: kill the whole tool process tree (Mac: own process group, `kill -9 -<pgid>` via `std::process::Command`;
      Windows: `taskkill /T /F /PID`, no console window).
- [ ] Free space check with `fs4`, same threshold and `no_space` error as Go.
- [ ] `choose_folder` = dialog plugin folder picker (replaces osascript / PowerShell). `open` = opener plugin: open
      folder, reveal file (replaces `open` / `explorer`).
- [ ] Media: allow the asset protocol for `<cache>/VideoCutter/thumbs` at start and for each job's output folder when
      the job starts (runtime scope), so the page can show thumbnails and play parts.
- [ ] Single instance plugin: a second launch focuses the existing window.
- [ ] Window close while a job runs: ask "Stop the cut and quit?" (dialog plugin); Yes = stop + quit, No = keep open.
      No job: quit. No auto-quit timer.
- [ ] Updates (`update` state same values as Go: `""`, `checking`, `latest`, `downloading`, `ready`, `failed`):
      background check at start and on `check_update` (ignore while checking/downloading); newer → download;
      Mac: install right after download → `ready`; Windows: keep the bytes, `ready`, install on window close with
      `installMode` `passive`. Errors → `failed` + one log line.

### C3 Page `web/index.html`

- [ ] `api(name, body)` calls `window.__TAURI__.core.invoke` with the command name (`choose-folder` →
      `choose_folder`, `check-update` → `check_update`); same returned shapes, same error handling.
- [ ] Media URLs via `window.__TAURI__.core.convertFileSrc(fullPath)` instead of `/files/…?t=`.
- [ ] Remove token, `ping`, and the "Video Cutter has closed" state and its code. Nothing else changes (look, texts,
      states, preview dialog, Copy path, Check for updates lines).

### C4 Config `src-tauri/tauri.conf.json` (every key checked against the tauri-utils / plugin sources)

- [ ] `productName` "Video Cutter", `identifier` `app.videocutter`, `build.frontendDist` `../web`,
      `app.withGlobalTauri` true, one window: title "Video Cutter", 640×860, min 400×600, centered.
- [ ] `app.security.assetProtocol.enable` true (scope set at runtime, C2).
- [ ] `bundle`: `active` true, targets `app`, `dmg`, `nsis`; `createUpdaterArtifacts` true; macOS
      `signingIdentity` `-`; Windows NSIS per-user install mode.
- [ ] `plugins.updater`: `pubkey` = the key above; `endpoints` =
      `["https://github.com/teinfai/video-cutter/releases/latest/download/latest.json"]`; Windows `installMode`
      `passive`.
- [ ] `capabilities/default.json`: only the permissions the commands and plugins above need.

### C5 Release workflow `.github/workflows/release.yml`

- [ ] On push of tags `v*`: matrix `macos-latest` (`--target universal-apple-darwin`, rustup targets
      `aarch64-apple-darwin,x86_64-apple-darwin`) and `windows-latest`; `tauri-apps/tauri-action` creates a published
      release named after the tag with updater JSON; env `TAURI_SIGNING_PRIVATE_KEY` and
      `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` from secrets; `GITHUB_TOKEN` with `contents: write`. Pin action versions to
      a released tag.

### C6 Remove Go, update docs

- [ ] Delete `*.go`, `go.mod`, `scripts/build.sh`, `packaging/`.
- [ ] `README.md`: install for Mac (dmg → drag to Applications → Open Anyway once) and Windows (setup.exe → More info →
      Run anyway once), updates (automatic + Check for updates), where files go; keep the rest.
- [ ] `CLAUDE.md`: rewrite the architecture, lifecycle, packaging and "Verify a change" parts for Tauri; add this plan
      to the plan list. `AGENTS.md` unchanged.

### C7 Codex checks before reporting

- [ ] `cd src-tauri && cargo fmt --check && cargo clippy --offline -- -D warnings`.
- [ ] Do NOT try to compile for Windows on this Mac: `ring` (pulled in by rustls) needs a Windows C toolchain
      (`cargo check --target x86_64-pc-windows-msvc` fails in `ring`'s build script, checked 2026-11-29). Windows code
      is compiled by the CI build (C5); keep `#[cfg(windows)]` code small and use only `std` there.
- [ ] `cargo tauri build --bundles app` (Mac app builds). If the sandbox blocks a step, say which and why.
- [ ] `grep -rn "api/\|/files/\|ping\|token" web/index.html` shows no leftovers of the HTTP backend.
- [ ] Report in at most 12 lines: files, check results, anything not done or changed from this plan.

## Claude verification (after Codex; fix rounds go back to Codex)

1. Read the full diff: every Go behaviour in the "Go functions to port" row has a Rust counterpart with the same
   arguments and texts; no `unwrap()` that can crash on user input or tool output; no new crates; config keys exist.
2. Build universal: `cargo tauri build --target universal-apple-darwin` with the offline env; open the app.
3. Real runs: tools reused from the existing cache; then move `bin/` aside once to test the first-run download and
   restore it; Fast run `https://www.youtube.com/watch?v=jNQXAC9IVRw` → `~/Downloads/Me at the zoo…/part-01.mp4`;
   one Best run; Stop mid-run (no leftover yt-dlp/ffmpeg processes); preview plays; Change folder; Open folder;
   Copy path; window at 400 px wide; close during a job asks; second launch focuses the window.
4. Update test, local only: build 2.0.0 and 2.0.1 with
   `--config '{"plugins":{"updater":{"endpoints":["http://127.0.0.1:8765/latest.json"],"dangerousInsecureTransportProtocol":true}}}'`
   (key name verified in the plugin source first), sign with `~/.tauri/video-cutter.key`, serve `latest.json` +
   `.app.tar.gz` + `.sig` with `python3 -m http.server 8765`; 2.0.0 in `/Applications` → "Version 2.0.1 is ready" →
   reopen → 2.0.1, no "damaged" message, Dock name and icon correct. Delete the test builds after.
5. Tell the owner it is ready, with the results. Commit/push, GitHub secret, tag and release wait for their OK.
6. After the first CI release: check the assets and `latest.json`; owner or a teammate tests the Windows
   installer on a real Windows PC.

## KISS / DRY verdict

- KISS: one language, one page, official Tauri plugins replace our HTTP server, token, ping, auto-quit, osascript /
  PowerShell folder pickers and the custom updater; no npm, no bundler, crate list fixed.
- DRY: version only in `src-tauri/Cargo.toml`; the page keeps one `api()` helper; the Go code is the single spec and
  is deleted after the port, so there is one implementation.
