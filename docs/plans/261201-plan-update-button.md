# Plan: Update button with progress, then reopen (one phase)

Status: built and tested by Claude 2026-12-01 on macOS (real update with a throwaway key and a local server); released as v2.2.0 with owner OK ("release 2.2.0")
Date: 2026-12-01
Repo: `video-cutter`

## Decisions

| # | Decision | Made by |
|---|---|---|
| U1 | The app checks at start and on "Check for updates", but no longer downloads by itself. A new version shows "Version X is available." with an **Update** button. | Owner ("show a button update") |
| U2 | Update downloads with a progress bar and percent ("Downloading version X… 45%"), then "Installing version X…". | Owner ("loader and progress bar") |
| U3 | When the install is done the app stops every job, closes and opens again by itself, with no word "restart" shown. | Owner ("restart whole app"; "user doesnt understand" restart) |
| U4 | The reopened app shows "Updated to version X." | Owner ("show update successful") |
| U5 | If jobs run when Update is pressed, a dialog asks "Updating stops your downloads. Update now?" with **Update now** / **Later**. Start is off while an update downloads or installs. | Claude |
| U6 | A failed download shows "Could not download version X. Check your internet and try again." and the Update button again. | Claude |

## Verified facts (sources)

| Fact | Source |
|---|---|
| `AppHandle::request_restart` exits through `RunEvent::Exit`, runs `cleanup_before_exit`, then `process::restart`. | `tauri-2.12.7/src/app.rs:633-643`, `:1449-1454` |
| On macOS `process::restart` relaunches the bundle with `open -n -g`. | `tauri-2.12.7/src/process.rs:74-125` |
| The single-instance socket is released in `cleanup_before_exit`, before the relaunch, so the new copy does not exit as a second instance. | `tauri-plugin-single-instance-2.5.5/src/lib.rs:55-80`, `src/platform_impl/macos.rs:31-60` |
| Our `ExitRequested` handler only blocks `code: None`; restart uses `RESTART_EXIT_CODE`. | `src-tauri/src/main.rs` `main` |
| `Update::download(on_chunk(usize, Option<u64>), on_finish)` gives progress; `Update` is `Clone`. | `tauri-plugin-updater-2.14.1/src/updater.rs:780-830` |
| Windows: `install` starts the NSIS installer and calls `std::process::exit(0)`; `restart_after_install` defaults to true, which adds `/R`, and the passive installer then runs the app again. | `updater.rs:226`, `:1009-1080`, `config.rs:53-58`; `tauri-bundler-2.10.6/src/bundle/windows/nsis/installer.nsi:788-799` |
| Dialog buttons can have custom text: `MessageDialogButtons::OkCancelCustom`. | `tauri-plugin-dialog-2.8.4/src/models.rs:51-65` |

## Checklist

- [x] `main.rs`: `UpdateState` gets `percent`; states `checking`, `latest`, `failed`, `available`, `retry`, `downloading`, `installing`, `updated`. `fetch_update` only checks and keeps the `Update` in `Inner.available`. Drop `ready_version`.
- [x] New command `install_update`: dialog when jobs run (U5), then download with progress, write `<config>/VideoCutter/updated` with the version, install (Mac) or keep it pending (Windows), then `quit(handle, true)`.
- [x] `quit(handle, restart)`: same stop and join as today; Windows installs a pending update (installer reopens the app); otherwise `request_restart()` or `exit(0)`.
- [x] Start: read and delete the `updated` file; if it matches this version, state `updated`, focus the window and skip the start-up check.
- [x] `job::start` refuses while an update downloads or installs.
- [x] Page: Update button, progress bar, the messages above; Check for updates hidden while an update is offered or running.
- [x] fmt, clippy, app build.
- [x] Real test on this Mac with a throwaway signing key and a local update server: old build 2.1.1 showed "Version 2.1.2 is available." and Update; after AXPress the server logged `GET /new.app.tar.gz`, the old process (27039) ended, a new one (27350) started, `Info.plist` read 2.1.2, the page showed "Updated to version 2.1.2.", the `updated` file was gone and no new `latest.json` request followed. Key, server and test builds deleted; normal 2.1.0 app rebuilt.
- [ ] Not tested: the "Updating stops your downloads" dialog with jobs running; the progress bar on a slow download (seen only in Chrome with a fake backend); Windows (cannot cross-build `ring` here; CI builds it).

## Known limits

- Windows path is untested on a real Windows PC.
- People on 2.1.0 still get the next version the old quiet way; the button appears from the version after this one.

## KISS / DRY verdict

- KISS: one new command, one marker file, no new crate, no new window. The relaunch is Tauri's own `request_restart`.
- DRY: reuses `quit` for stopping jobs, the existing dialog pattern from `request_close`, and the page's existing `.meter` progress bar.
