# Plan: rename to Video Cutter + explain Best / Fast (one phase)

Status: approved by owner 2026-11-29 ("go"), ready for Codex
Date: 2026-11-29
Repo: `flova-cutter` (renamed to `video-cutter` at the end of this plan)
Approved mock: `vpnproject/tmp/private/video-cutter-mock.html` (exact copy of `web/index.html` + fake backend)

## Standing rules for this plan

- No code comments anywhere. Reasoning lives in this plan only.
- No unit tests, no test files. Verification = `scripts/build.sh` plus the manual runs below.
- Go standard library only. No new files except this plan.

## Goal

1. The app calls itself **Video Cutter** everywhere: page, app file names, folders, repo.
2. Users understand the Best quality / Fast switch without clicking anything.

## Decisions

| # | Decision | Made by |
|---|---|---|
| D1 | Name = "Video Cutter". "Flova upload" target and any text about Flova the AI tool stay as they are. | Owner |
| D2 | Full rename: repo `teinfai/video-cutter`, Go module `github.com/teinfai/video-cutter`, local folder `~/Documents/GitHub/video-cutter`, `Video Cutter.app`, executable `video-cutter`, bundle id `app.videocutter`, `VideoCutter-mac.zip`, `VideoCutter.exe`, data + cache folders `VideoCutter`, default output `~/Downloads/Video Cutter`. | Owner ("Just rename all") |
| D3 | No migration code. Old `FlovaCutter` settings, cache and output folders stay where they are. First start of the new app downloads the video tools again (about 1 min) and uses default settings. | Claude (YAGNI; owner accepted the trade-off) |
| D4 | Quality help = mock option A: two short lines beside the switch, the selected mode in text colour, the other muted (CSS `:has`, no JS). Replaces `#quality-note`. "Saves to … Change" moves to its own row under it. | Owner (A) |
| D5 | Version `1.1.0`. GitHub Release `v1.1.0` with the new file names; `v1.0.0` stays as it is. | Claude |

## Verified facts (sources)

| Fact | Source |
|---|---|
| The old name appears in: `web/index.html` (title, brand, closed message, Help link), `main.go:117` (data/cache folders), `main.go:158` (default output), `main.go:261` (403 text), `tools.go:50` (tools error), `go.mod:1`, `packaging/Info.plist` (name, id, executable), `scripts/build.sh` (app, binary, zip, exe names), `README.md`, `CLAUDE.md`, `AGENTS.md`. | `grep -rIn -iE 'flova ?cutter\|flovacutter\|flova-cutter'` on 2026-11-29 |
| The module path is not imported anywhere (single `package main`), so only `go.mod` line 1 changes. | repo source |
| `dist/` and `.cache/` are gitignored. | `.gitignore` |
| Renaming a GitHub repo redirects the old web and git URLs to the new one. | GitHub Docs, "Renaming a repository" |

## Checklist (Codex)

- [ ] `web/index.html`: `<title>`, brand text, closed message ("Video Cutter has closed. Open it again from its app icon."), Help link → `https://github.com/teinfai/video-cutter#how-to-use`.
- [ ] `web/index.html`: quality help exactly as in the approved mock (markup, CSS, layout at desktop and ≤ 640 px). Remove `#quality-note` (its `<p>`, CSS rule, and the `updateTarget()` line that sets it). Switch `aria-describedby="quality-beside"`. Copy text:
      - **Best quality** — Sharpest picture. Makes a new 1080p video, so it takes longer.
      - **Fast** — Quick. Uses YouTube's own 1080p file, so the picture is softer.
- [ ] `main.go`: `"FlovaCutter"` → `"VideoCutter"` (data + cache), `"Flova Cutter"` → `"Video Cutter"` (default output), 403 text "Open Video Cutter from its app icon."
- [ ] `tools.go`: "…reopen Video Cutter."
- [ ] `go.mod`: `module github.com/teinfai/video-cutter`.
- [ ] `packaging/Info.plist`: `CFBundleName` "Video Cutter", `CFBundleIdentifier` `app.videocutter`, `CFBundleExecutable` `video-cutter`, `CFBundleShortVersionString` `1.1.0`.
- [ ] `scripts/build.sh`: `dist/Video Cutter.app`, `Contents/MacOS/video-cutter`, `VideoCutter-mac.zip`, `VideoCutter.exe`.
- [ ] `README.md`, `CLAUDE.md`, `AGENTS.md`: new name, file names, folder paths, repo links. README "Quality" section: one line each for Best and Fast in the same words as the page.
- [ ] Leave `docs/plans/261121-plan-flova-cutter-v1.md` unchanged (history).
- [ ] Check: `grep -rIn -iE 'flova ?cutter|flovacutter|flova-cutter' --exclude-dir=.git --exclude-dir=.cache --exclude-dir=dist --exclude-dir=docs .` prints nothing.

## Claude (after review, each step only with owner OK)

1. `scripts/build.sh` and the runs in Verification.
2. Delete old `dist/` build output (`Flova Cutter.app`, `FlovaCutter-mac.zip`, `FlovaCutter.exe`).
3. `gh repo rename video-cutter`, `git remote set-url origin https://github.com/teinfai/video-cutter.git`, move the folder to `~/Documents/GitHub/video-cutter`.
4. Commit + push `main`, tag `v1.1.0`, GitHub Release `v1.1.0` with `VideoCutter-mac.zip` + `VideoCutter.exe`.

## Verification (no unit tests)

1. `scripts/build.sh` passes (gofmt, vet, both macOS builds + `lipo`, codesign check, Windows build).
2. Run `dist/Video Cutter.app/Contents/MacOS/video-cutter`: tab title and brand say Video Cutter; `~/Library/Application Support/VideoCutter/` is created; "Saves to Downloads › Video Cutter".
3. Quality help: click Best / Fast, the dark line follows; at 375 px width the lines sit under the switch, no sideways scroll; pick a reference target, the switch and both lines hide.
4. One real run: Flova upload, Fast, `https://www.youtube.com/watch?v=jNQXAC9IVRw` (19 s) → 1 part in `~/Downloads/Video Cutter/<title>/`.
5. Windows exe is cross-built only (no `platform_windows.go` change).

## KISS / DRY verdict

- KISS: text and name changes plus two static lines and one CSS rule; no JS for the help text; no migration code (D3).
- DRY: the name sits in 3 Go strings and 3 page strings; a shared constant across Go and the embedded HTML would add plumbing for a value that changes once, so none is added.
