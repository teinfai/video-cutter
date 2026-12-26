# Plan: live sample of the new Check page (one phase)

Status: closed on 2026-12-26 after two rounds (see the end). First round: a sample with saved answers. The owner: "animate again look weird, it keep swing the picture", "it should let ai decide it … it shouldnt hardcode by u". Planned by Claude, built by Sonnet 5.6, shown in the browser.
Shows: `261225-plan-check-real-ai.md`. Read "The owner's decision", "How a movement is made", "The instructions" and "The screen" first.

## Goal

The owner opens the sample and Codex really works: it looks at the sample picture, decides, animates, checks itself, chats, and does Animate Again. Nothing about Check is saved or invented. The rest (cutting, YouTube, publishing) stays fake data. The real app does not change.

## Files

Only in `tmp/private/` (ignored by git). No comments, no tests, no library.

| File | What |
|---|---|
| `check-assets/draw.rs` | The tested engine. Keep how it works. Add: progress on stderr, clear error text with the part's name, the limits of a formula. Built with `rustc -O`. |
| `check-assets/prompts.txt` | The tested instructions. **Use word for word. Add no rule.** |
| `check-assets/live.py` | New. Python's own library only. Serves the page and holds the whole state of the check, as Rust will later. |
| `check-assets/backend.js` | Remove `VIDEOS`, `parts`, `camera`, `WORDS`, `ANSWERS`, the fake check and its timing. The `check_*` commands and `state().check` go to `live.py`. The rest stays. |
| `check-assets/app.html` | The changes below. |
| `video-cutter-check.html` | Loads from `live.py`. Opened as a file it says how to start the sample. |
| `open-check.command` | Double click: builds the engine if needed, starts `live.py`, opens the browser. If it runs already, only opens the browser. |
| `quiet.mp4`, `stronger.mp4`, `robin.mp4` | Delete. |

`picture.png` (1920x1080), `song.mp3` (one minute from the middle of the owner's song, allowed by the owner on 2026-12-26) and `song.png` are ready.

## `live.py`

- `127.0.0.1` only. POST needs the header `X-Check: 1` and the right `Host`, so that no web page can use the owner's Codex. Serves only `video-cutter-check.html`, `check-assets/` and its own previews.
- One `codex app-server` conversation: `initialize`, `initialized`, `thread/start` (`ephemeral`, `read-only`, `never`), `turn/start` with `model` and `effort`, `item/agentMessage/delta`, `turn/completed`, `turn/interrupt`. `clientInfo` is generic. Models and efforts come from `model/list`, sign-in from `account/read`; only the account type is used, never the e-mail.
- State as in the real plan: `session, phase, step, percent, seconds, messages, parts, clip, animated, canUndo, words, error`. No `camera`.
- `<SOUND>` in BASE is HEAR with `song.mp3` as `localAudio` when the chosen model takes audio, else SPECTRUM with `song.png`.
- Animate: BASE + FIRST with picture and song; preview; SEE with the sheet; a new SCENE is drawn, then ready. Animate Again: AGAIN with the picture and the last sheet; preview; SEE. Chat: the user's words, with the part's name or the spot in pixels, and a sheet only if the scene changed since Codex last saw one. More and Less: PRESS. On and off: only a new preview.
- A SCENE has only changed parts: same name replaces, `remove` takes away, the rest stays in its order. A broken answer goes back with BAD, at most twice.
- The reply shown never has SCENE, WORDS or JSON in it, also while it is written. READY is not shown.
- Stop at any moment, also twice. After Stop, a crash or 10 idle minutes: a new conversation with BASE + BACK.
- Previews go to a temporary folder that is removed at the end. Ctrl+C or closing the window ends Codex and the engine too.

## `app.html`

- Remove `uses`, `phrases`, `generate`, the camera chip and every sentence that pretends to be the AI. Title, description and tags are `words`, then the user's own edits. `{PLAYLIST}` and `{CHANNEL}` are filled in, and a line whose value is missing is left out. Before Codex has written them: the song's name as title and as `top`, the rest empty.
- Thumbnail: same layout, fonts and colours. `label`, `top`, `bottom`, `line` and `side` come from `words`; the length from the song.
- Up to about 25 chips: one row that scrolls sideways. Nothing jumps.
- App notes such as "Stopped." are small grey lines, not answers.
- Step 1 of the first look says "Listening to your song and looking at your picture" when the song was really sent, else "Looking at your picture". Suggest by AI, which is fake here, says "Codex is drawing a picture…"; its tooltip: "Codex draws a picture for your song."
- Progress for Animate Again: "Step 1 of 3 · Looking at your picture again".

Simulate menu: Start Again, Codex Limit Reached, Codex Error, Not Signed In. "Slow Codex" goes, because the time is real now. The menu bar says "Live Codex · other data is sample data".

## Not in the sample

Choosing another picture, Suggest by AI and Copy Motion: the first two give the sample picture, the last says it works only in the app.

## Check before handing over

Headless Chrome with its own profile folder. Each AI step really runs. Independent checks run at the same time.

- [x] Engine: the same scene gives the same picture as before; a bad name, a missing bracket and a formula that does not close give a clear error.
- [x] Add, then Check: Still at once, 3 steps with real percent, then Animated plays by itself.
- [x] Animate Again twice: Codex says what it found, and the result is different.
- [x] More and Less, Turn off and on, a question, a change, a change of the title in Chat, Undo.
- [x] Cancel in each step; Stop in Chat; then going on works.
- [x] Thumbnail, Details and Publish show Codex's own text.
- [x] Every item in the Simulate menu. No console errors. Nothing cut off or jumping at 1440x900 and 1100x720.
- [x] A search for saved answers finds none. No "Claude" in the files.
- [x] No process is left after closing. `git status` shows no change outside `docs/plans/`.
- [x] Reviewed by the planner at real speed, 2026-12-26: first look, self-check, Animate Again, Cancel, More, Turn off, a change and a thank you in Chinese. Two faults found and fixed: the order of the box numbers, and good parts that were lost when one part was wrong.
- [x] The owner tried it and asked for several animations at once, then for the real app.

The third round (several animations at once) was not built here. On 2026-12-26 the owner asked for the real app instead: `261226-plan-check-build.md`.
