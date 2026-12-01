# Plan: many downloads at once (one phase)

Status: built by Claude 2026-11-30; fmt, clippy and app build pass; page checked in Chrome with a fake backend at 640 and 400 px; owner ran the real app (3 links at once, look-up, Start, Stop, cutting). Released as v2.1.0 (commit, push, tag) with owner OK ("commit and push to main and git tag it")
Date: 2026-11-30
Repo: `video-cutter`

## Decisions

| # | Decision | Made by |
|---|---|---|
| M1 | Any number of jobs run at the same time. No queue, no cap. Every Start (or paste) adds a job and runs it right away. | Owner ("i need can multiple, no limit") |
| M2 | Paste or Enter only looks links up (new `lookup` command: `yt-dlp -J`, returns title, duration, thumbnail, or an error). Found videos show in a list under the link box with a remove button. Only Start downloads, and it starts every "Ready" video with the current Cut for / Quality / mode. The link box has focus on open. | Owner ("dont directly download once user paste the link, just search") |
| M3 | The form never locks. After a start the link box clears for the next link. The Start button no longer doubles as the progress bar. | Claude |
| M4 | Under the form: a list of job cards, newest first. Each card shows title, target, status, a progress bar, time left, Stop while running, Try again on error, and when parts exist: Open folder, Copy path and a fold-out parts list with the existing preview dialog. "Clear finished" hides finished, stopped and failed cards (page only). | Claude |
| M5 | Speed changes to yt-dlp arguments are suggestions only (see "Speed"), except M6. | Claude |
| M6 | Best downloads at most 1080p: `bv*[vcodec~='^vp0?9'][height<=1080]+ba/bv*[vcodec^=avc1][height<=1080]+ba/b`. Reference clips share this format, so they get the cap too. | Owner ("maximum only 1080p") |
| M8 | Best encodes with the processor: `tools.rs` prefers `libx264` over `h264_videotoolbox`. 30 fps, one-lookup reuse and `-N` pieces are not in this change. | Owner ("Use the processor for Best, this fix only") |
| M9 | Releases publish right away: `release.yml` `releaseDraft: false`; CLAUDE.md and the Tauri plan no longer mention drafts. | Owner ("no need draft for this project") |
| M7 | Every download passes `-S proto` so normal https formats beat HLS ones. Download progress reads yt-dlp's size estimate as a decimal number. | Claude, after the owner saw a card stuck at "Downloading video · 100%" |

## Verified facts (sources)

| Fact | Source |
|---|---|
| One job only: `start` refuses when `inner.running()`; `Inner` holds `job: Option<Arc<Task>>` and one `worker`. | `src-tauri/src/job.rs:172`, `src-tauri/src/main.rs:138-139` |
| Each job already has its own work folder (`cache/work/<id>`), thumbs folder (`cache/thumbs/<id>`), `Control` and output folder; `create_output` uses `create_dir` with ` (n)` so two jobs with the same title never share a folder. | `job.rs:215-223`, `job.rs:535-546` |
| `stop` and `open` act on the one job; `state` returns `job`. | `main.rs:266-365` |
| Quit stops the one job and joins one worker. | `main.rs:431-470` |
| `serde` serializes `Mutex<T>` by locking it, so `state` can return a list of `&Mutex<Job>`. | `main.rs:272` (already does this for one job) |

## Checklist

- [x] `main.rs`: `Inner.jobs: Vec<Arc<Task>>`, `Inner.workers: Vec<JoinHandle<()>>`; `running()` = any job running; `state` returns `jobs`; `stop` and `open` take `{id}` and find that job; quit stops every job and joins every worker; close dialog text "Stop all cuts and quit?".
- [x] `job.rs` `start`: drop the `running()` check; push the task and its worker.
- [x] `Job.id` is `pub` so `Inner::find` can look a job up.
- [x] `web/index.html`: job list (M4), multi-link paste (M2), form never locks (M3), preview dialog bound to the clicked job, `start_past_end` shown in the job card.
- [x] `cargo fmt --check`, `cargo clippy --offline -- -D warnings`, `cargo tauri build --bundles app`.
- [x] Page in Chrome with a fake `__TAURI__` backend: one paste with 3 links + 1 bad word (3 jobs, bad word kept with error), live parts, Stop, Try again, error card, preview paging and Show in folder with the right job id, 400 px width with no sideways scroll.
- [x] M6: Best format capped at 1080p in `job.rs`; CLAUDE.md table row updated.
- [x] M7: on `F3vSEKruRJc` the app picked 616 (`m3u8_native`, no size; top-level estimate 0.71 GB = audio only). yt-dlp prints `total_bytes_estimate` for HLS as `10759744.0`, which `parse::<u64>` rejected, so progress fell back to 0.71 GB and showed 100% at 982 MB. With `-S proto` yt-dlp picks 248+251 (`https`, 8.9 GB).
- [x] M2 look-up: page in Chrome with a fake backend (paste 3 links: 2 Ready, 1 "isn't available"; Start began only the 2 Ready ones). Real app: typed the 3 owner links + Enter, log shows 3 `-J` calls and no download.
- [x] M8: 20 s sample of a 1080p60 VP9 source while 2 app cuts ran: VideoToolbox 1.06x, SSIM 0.947, 3.5 Mbps; libx264 veryfast 6.7x, SSIM 0.979, 4.05 Mbps (30 fps would give 10.1x; not built). Full 478 s libx264 part with AAC: 254 MB, 478.0 s. Rebuild while the app ran: bundler deletes and recreates the `.app` (`tauri-bundler-2.10.6/src/bundle/macos/app.rs:68`); the running app kept going.
- [ ] Owner: real app, paste 3 links, Fast + Best + Kling at once; Stop one; close with jobs running; second launch.

## Speed (suggestions, measured; not built)

Measured 2026-11-30 on the owner's Mac with the cached yt-dlp 2026.11.23, link `MYPVQccHhAQ` (3:35:22), Fast format, 60 s per run, nothing else downloading.

| Run | Time to first byte | Speed | Verdict |
|---|---|---|---|
| Today: second yt-dlp call with the URL | 11.1 s (extracts again + "Sleeping 5.00 seconds as required by the site") | 34.5 MB/s | baseline |
| `--load-info-json` with the probe's JSON | 3.5 s | 30.3 MB/s | saves ~7.6 s per job; suggest |
| `-N 8 --extractor-args youtube:formats=dashy` | 5.9 s | 3.1 MB/s (picks HLS format 312) | 10x slower; reject |

Format sizes from `yt-dlp -J` for the same link: VP9 2160p (315) 7.08 GB, VP9 1440p (308) 1.83 GB, VP9 1080p (303) 0.84 GB. Best picks up to 2160p, so it downloads 8.4x more than 1080p, then decodes 4K VP9 in software only to scale it to 1080p at 4 Mbps. A real Best job on the owner's Mac had 32.4 GB in its `.part` file after 27 min.

Suggestions, each needs owner OK and a CLAUDE.md table update:

1. Built as M6: Best capped at 1080p. 8.4x less to download, and a lighter decode in the cut.
2. Download from the probe's JSON (`--load-info-json`) on the first try; keep the URL for the 403 retries.
3. Not worth it: `-N` with dashy (measured above); aria2c (one connection already reaches ~35 MB/s, and it adds a tool to pin).

## Known limits

- Free-space check runs per job, so many big jobs started together can still fill the disk.
- Many parallel yt-dlp runs from one IP can trigger YouTube's "Sign in to confirm you're not a bot" (`blocked`) or `HTTP Error 403` sooner.
- Many Best jobs share one hardware encoder (VideoToolbox) or all CPU cores (libx264): each job gets slower, total time stays about the same.
- Jobs stay in memory until the app quits; "Clear finished" only hides them.

## KISS / DRY verdict

- KISS: no queue, no worker pool, no new crate, no new command. `Option` becomes `Vec`, two commands take an `id`.
- DRY: the job pipeline (`Task::execute`) is unchanged; the page reuses the existing preview dialog, part rows and copy/open helpers per job.
