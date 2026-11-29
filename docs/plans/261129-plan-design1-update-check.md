# Plan: new "Single card" page, Downloads default, silent self-update (one phase)

Status: built, reviewed and verified 2026-11-29; released as v1.2.0 with owner OK ("push")
Date: 2026-11-29
Repo: `video-cutter`
Approved mock: `vpnproject/tmp/private/video-cutter-mock.html` (Design 1 · Single card; fake backend in `<script id="flova-mock-backend">`)

## Standing rules

- No code comments. No unit tests, no test files. Go standard library only. No new files except this plan.
- Verification = `scripts/build.sh` plus the manual runs below.
- Owner rule: if it can be automatic, make it automatic; keep the program small and simple.

## Decisions

| # | Decision | Made by |
|---|---|---|
| D1 | Page = mock Design 1 "Single card": one 560px white card on `#F7F7F5`, Inter, near-black Start button that becomes the progress bar (blue fill), quality as two radio cards with the explanation inside, parts as a vertical list under the card. The mock's update line and its "Update available" preset are dropped (D3 needs no UI). | Owner ("design 1 is good") |
| D2 | Default save folder = the Downloads folder itself (`~/Downloads`). Each video still gets its own title folder inside it, so two videos' `part-01.mp4` never clash. A saved choice (Change) is kept as today. | Owner; title folder kept by Claude |
| D3 | Automatic self-update, no restart (what the page shows: D3b). In the background after start, the app asks GitHub for the latest release; if it is newer, it downloads that release's file for this OS, checks its SHA-256 against the `digest` GitHub gives, and saves the program as `video-cutter-<version>` in the tools folder (`cache/bin`, next to yt-dlp and ffmpeg). On every start, before anything else, the app checks that folder and hands over to the newest saved version if it is newer than itself. The new version is used from the next open. The `.app` / `.exe` the user double-clicks is never changed. Offline, rate limit, or any error = silent, try again next start. | Owner ("auto download and replace", "if can automation then automation"); approach by Claude |
| D3b | Visible but quiet: the version (`1.2.0`) sits next to the name with a **Check for updates** text button (hidden while a job runs). Click → `POST /api/check-update` → "Checking…" → "You have the latest version." / "Getting version X…" → "Version X is ready. It starts the next time you open Video Cutter." / "Could not check. Check your internet and try again." The automatic check at open shows only the downloading and ready lines. No restart button. | Owner ("i want check version button") |
| D4 | One version source: `packaging/Info.plist` `CFBundleShortVersionString`. `scripts/build.sh` reads it with `plutil` and passes `-ldflags "-X main.version=<v>"` to every Go build. Go default `version = "dev"`; a `dev` build skips the update check and the hand-over. | Claude (DRY) |
| D5 | Version `1.2.0`. v1.1.0 has no updater, so users download v1.2.0 by hand once; after that updates are automatic. | Claude |

Why the updated program lives in the tools folder instead of replacing the `.app` / `.exe`: it is the same path the app already uses for yt-dlp and ffmpeg, so there is no bundle swap, no "App Management" or read-only (App Translocation) case on Mac, and no "file in use" problem on Windows.

## Verified facts (sources)

| Fact | Source |
|---|---|
| `GET https://api.github.com/repos/teinfai/video-cutter/releases/latest` returns `tag_name` (`v1.1.0`) and per asset `name`, `browser_download_url`, `digest` (`sha256:889dc48a…` for `VideoCutter-mac.zip`, `sha256:5ca90144…` for `VideoCutter.exe`). So no extra checksum file is needed. 60 requests/hour per IP without a token. | `curl` on 2026-11-29 |
| Files the app downloads itself carry only `com.apple.provenance`, no `com.apple.quarantine`, so they run with no Gatekeeper prompt (yt-dlp, ffmpeg, ffprobe, deno in `~/Library/Caches/VideoCutter/bin`). | `xattr` on 2026-11-29 |
| The ad-hoc signed program copied out of `Video Cutter.app/Contents/MacOS/` runs on its own (not killed by macOS). | run on 2026-11-29 (`HOME= ./video-cutter` → normal exit) |
| Download + SHA-256 check + unzip-one-file + atomic rename already exist: `fetch` (`tools.go:86`), `install` (`tools.go:198`), `unpackTool` (`tools.go:241`). `VideoCutter-mac.zip` is made by `ditto` and holds `Video Cutter.app/Contents/MacOS/video-cutter`. | `tools.go`, `scripts/build.sh:28` |
| Start-up order: data/cache dirs, `a.binDir` (`main.go:117-118`), then `reopen` / instance lock (`main.go:122-144`). The hand-over goes right after `a.binDir` is set, before `reopen`. | `main.go:104-160` |
| Default folder is set in one place. | `main.go:158` |
| `plutil -extract CFBundleShortVersionString raw packaging/Info.plist` prints `1.1.0`; `build.sh` already needs macOS (`lipo`, `codesign`). | run on 2026-11-29 |

## Checklist (Codex)

- [ ] Mock first: in `tmp/private/video-cutter-mock.html` delete the update line (markup, CSS, JS) and the "Update available (1.2.0)" preset. Then `web/index.html` = that mock with the mock-backend `<script>` block removed (byte-equal after removing that block). Real behaviours stay: paste-to-start, Enter, inline errors, target/mode/time, Change, setup progress, Stop/Try again, live parts, preview dialog, Open folder/Copy path, ping every 5 s, `X-Token`.
- [ ] `main.go`: `var version = "dev"`; default output dir = `filepath.Join(home, "Downloads")`; right after `a.binDir` is set and only when `version != "dev"` and env `VIDEO_CUTTER_HANDOFF` is empty: find the newest `video-cutter-<v>` (`.exe` on Windows) in `a.binDir`; if `<v>` is newer than `version`, start it with `VIDEO_CUTTER_HANDOFF=1` set and the same args (`syscall.Exec` on Mac; start + exit on Windows, in the platform files), and return.
- [ ] Self-update in the background after start (only when `version != "dev"`): `fetch` releases/latest, strip a leading `v`, compare numbers part by part (one compare function shared with the hand-over); if newer and not already saved, take the asset `VideoCutter-mac.zip` (Mac) or `VideoCutter.exe` (Windows), its `digest`, and reuse `install` / `unpackTool` to save `video-cutter-<v>` (Mac: pull `video-cutter` out of the zip; Windows: the exe as is). Then delete older `video-cutter-*` files, ignoring errors. Never touch the running file or the `.app` / `.exe`. Every error = log one line, nothing else.
- [ ] `scripts/build.sh`: `v=$(plutil -extract CFBundleShortVersionString raw packaging/Info.plist)` and `-X main.version=$v` in the darwin and windows `-ldflags`.
- [ ] `packaging/Info.plist`: `1.2.0`.
- [ ] `README.md`: "Where files go" → Downloads → `<title>`; add one line "The app updates itself: a new version downloads in the background and is used the next time you open the app." `CLAUDE.md`: output default path + "version comes from Info.plist via build.sh ldflags; self-update saves `video-cutter-<v>` in cache/bin and start-up hands over to the newest".

## Claude (after review; push/release only with owner OK)

1. `scripts/build.sh`; run `dist/Video Cutter.app`: works as before, log shows no update (1.2.0 is newer than latest 1.1.0).
2. Update test (not shipped): build with `-X main.version=1.0.0`, open it → within a few seconds `~/Library/Caches/VideoCutter/bin/video-cutter-1.1.0` appears; quit, open again → `ps` shows the running program is `cache/bin/video-cutter-1.1.0` and the page works. Delete that test file after.
3. Real Fast run on `https://www.youtube.com/watch?v=jNQXAC9IVRw` → `~/Downloads/Me at the zoo/part-01.mp4`.
4. Chrome check of the real page at 1440 and 375 px: states, preview dialog, no sideways scroll.
5. With OK: commit + push `main`, tag `v1.2.0`, Release v1.2.0 (`VideoCutter-mac.zip`, `VideoCutter.exe`).

## Known limits

- Windows hand-over and update are untested on a real Windows PC.
- If a released version cannot start, it cannot update itself; every release is run (step 1-3) before publishing. Manual fix: delete `video-cutter-*` from the tools folder.
- The OS may clear the cache folder; then the app runs its own version and downloads the update again.

## KISS / DRY verdict

- KISS: one quiet update line and one text button, no restart, no bundle swap, no checksum file; one API call per start and ~50 lines of Go, most of the download work reused from the tools code. Update size = one release file (~6.5 MB Mac, ~8 MB Windows), once per release.
- DRY: version lives only in `Info.plist`; one compare function; the app updates itself with the same `install` path as yt-dlp and ffmpeg.
