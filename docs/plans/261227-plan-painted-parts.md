# Plan: Codex paints new things for the animation (one phase)

Status: approved by the owner on 2026-12-27, by voice: let Codex decide itself whether to paint something new or a new pose and then let it move ("由他来决定，因为不能太多 hard code"), delete the two sentences, give it a big picture for the self-check, then commit, push and release a new version.
Planned and reviewed by Claude. Built by Sonnet 5.6 at medium effort.
This file changes `261225-plan-check-real-ai.md` and `261226-plan-check-build.md` only where it says so.

## Problem

The owner made 5 animations. All 5 looked like a child's drawing: a cat of straight lines, flat white birds, paw prints, petals, glowing lines.

| Cause | Proof |
|---|---|
| Codex can only push pixels and add light, so anything new is a flat shape made of formulas | `frame()` in `draw.rs`; the 5 clips |
| Two sentences in `check.txt` lead it there: "Light can also draw things that are not in the picture." and "each clearly different from the others when seen side by side" | `check.txt`; all 5 added a thing that is not in the picture |
| In the self-check each moment is 312 pixels wide, so a bad bird is a white dot | `sheet()` in `check.rs`; the sheet of the birds |

## Goal

Codex decides itself whether to paint. A painted picture becomes a part of the scene and moves with formulas like every other part. Its self-check sees the preview at full size.

## Rules for the builder

- No comments in source. No unit tests. No new crate, feature flag or library. No commit, push, tag or release.
- `tmp/private/check-assets/check-next.txt` becomes `src-tauri/src/check.txt`, word for word. Add no rule about taste, amount, style or camera, in code or prompts.
- Reuse before writing. Shortest code that works. Delete what nothing uses any more.
- `job.rs`, `tools.rs`, `youtube.rs`, `process.rs` and `main.rs` are not changed.
- If something here cannot be done as written, stop and report it.

## Facts

| Fact | Source |
|---|---|
| With the new text, in a read-only, ephemeral `app-server` thread, Codex paints with its own tool, uses the files by name in its SCENE (correct for the bird; the blinks used `max()` with 5 values, which the app did not accept before), moves the part `at` by a few pixels to fit, and hides the bird behind the window frame with `shape` and `show` | Live run, 2026-12-27, Codex 0.177.4, GPT-6.3-Astra, Medium |
| Without being asked, the same run painted nothing at the first look | Same run |
| The events are `item/started` and `item/completed` with `item.type` `imageGeneration`. `item.savedPath` is `<CODEX_HOME>/generated_images/<thread id>/exec-<uuid>.png` | Same run, JSON schema of 0.177.4 |
| One painting takes 31 to 42 s. New thing: 1254x1254 RGBA. This picture changed: 1672x941 RGB, about 2 MB each | Same run, `ffprobe` |
| A changed picture is a little different everywhere (SSIM 0.917). Only the eyes, with a soft edge, show no seam | Compared with the test picture |
| No API key and no extra cost; the week's use stayed at 2 % after 4 paintings | `imagegen/SKILL.md` of Codex; `account/rateLimits/read` |
| Codex sends pictures up to 6000 pixels and 10,000 patches of 32x32 without making them smaller: `unified_image_budget` is on and every model in the list has `supports_image_detail_original`. 1920x1620 is 3060 patches | `codex-rs/utils/image/src/lib.rs`, `core/src/image_preparation.rs` at `rust-v0.177.4`; `codex features list` |
| `format=gbrap,premultiply=inplace=1,scale=W:H` with `-pix_fmt rgba` works with the bundled ffmpeg for RGBA and RGB files. One command can write the rows as PNG and the 6 moments as JPEG (`tile=2x3`, 1920x1620, 0.5 MB). `tile=6x1` with only 3 frames still gives a row | Run with the bundled ffmpeg |
| Codex did not know that the preview is T=1 to T=13 and put the bird at T=16 to 24 | Live run |

## 1. `check.txt`

Replace it with `check-next.txt`. `beginning` also fills `<FOLDER>`: the full path of `art` in the session folder.

## 2. `codex.rs`

- `pub enum Said<'a> { Text(&'a str), Painting, Painted(Option<&'a Path>) }`. `turn(…, mut on: impl FnMut(Said))`: `Text` as today, `Painting` at `item/started` of an `imageGeneration`, `Painted` at its `item/completed`, with `savedPath` when it is there. Only events of this turn.
- The saved paths of the turn are remembered. After the turn, also after an error or Cancel, each of them is deleted, then its folder with `fs::remove_dir` (empty folders only), and only if the folder's name is the thread's id. Errors are ignored. Suggest by AI gets this too: `drawn.png` is a copy.

## 3. `draw.rs`

- `Part` gets `#[serde(flatten)] painted: Option<Painted>`; `Painted { picture: String, at: [f32; 4], show: String }`. Parts that are not painted look in JSON as they do today.
- `Ready` gets the painted picture: pixels, width, height, left, top, `show` as formula.
- `prepare` gets a function `paint(&Painted, width, height) -> Option<Vec<u8>>` that gives premultiplied RGBA of exactly that size: `at` width and height times `k`, rounded, at least 1. `None` is a fault: `part "NAME" picture: the file cannot be opened`. `show` is parsed, and T=0 against T=60 is compared like the others: held to 0 to 1, at most 0.02 apart.
- `frame`: a painted part does not push the picture. For each pixel of the box: `s` = `show` held to 0 to 1, times the shape's mask. The colour comes from the painted picture at (pixel − push × k − left/top × k), between 4 pixels, everything outside the file is transparent. New = old × (1 − alpha × s) + painted × s. Skip the part when `show` is 0 for the whole frame. `light` is then added as today. A result that is not a number (NaN) draws nothing.
- `measure`: for a painted part also ` and visible LOW to HIGH` with one decimal, from `show` at the same points.
- `moments(part) -> [usize; 6]`: preview frame numbers for its row. Not painted: 0, 47, 94, 141, 188, 235. Painted: `show` on 5 by 5 points of the box at the frames 0 to 263 (`T = 1 + frame / 24`); from the frames where the highest point is at least half of the best frame, 6 spread evenly from first to last. Best below 0.05: the normal six.
- Parser: `min` and `max` take 2 or more values, chained as nested calls; every other function keeps its exact number. The blinks of the live run used `max()` with 5 values, which the app did not accept before.

## 4. `picture.rs`

- One function makes raw pixels for both: source, filter, pixel format, size, file to keep. It is today's code of `film` for `still-WIDTH.rgb`, with its temporary name. Painted pictures: `art` next to `picture.png`, filter as in Facts, kept in `dir` as `NAME-WxH.rgba`.
- `film` gives `prepare` the function that uses it. An error is logged and gives `None`.

## 5. `check.rs`

- `ask`: `Painted(Some(path))` copies the file into `art` of the session folder (`private_dir`) under its own name. A failed copy is logged. `State` gets `painting: HashSet<String>` of thread ids: added at `Painting`, removed at `Painted` and always after the turn, emptied in `start`. Workers too. `view` gives `"painting": true` when it is not empty.
- `tidy`: when `picture` is there and not empty, take only the file name of it. It must be a file in `art`, else `there is no painted picture "X"`. `at`: 4 numbers, width and height 1 to 4000, left and top −4000 to 4000, else say what is wrong. `show` empty: `1`. Without `picture`: `painted` is `None`, `at` and `show` are ignored.
- `sheet`: every row takes its own frames from `moments`; the first row the normal six. The same command writes the six whole moments, 2 across and 3 down, not made smaller, to the same name with `.jpg` (`-q:v 2`).
- One small function gives the two pictures of an animation, big one first. Used wherever the sheet is sent today: SEE, AGAIN, IDEAS, NOW. `rows` stays as it is.

## 6. `web/index.html`

- `jobText`: ` · Painting` at the end while `painting`. In the chat: `Painting…` next to the waiting dots, both where nothing is written yet and behind a message that is being written. Same style as the text around it, nothing moves.

## 7. `CLAUDE.md`

Make Music Videos: Codex can paint parts with its own picture tool and decides that itself; the app keeps them in `art` of the session folder and deletes the originals in `~/.codex/generated_images`; the self-check sees 6 moments at preview size. Add this plan to the list.

## Risks, and what stops them

| Risk | What stops it |
|---|---|
| Codex writes to the user's folders | The thread stays read-only. Only the app copies files |
| The app deletes something of the user | Only files that this thread reported in this turn; the folder only when it is empty and has the thread's id |
| A bad file name | Only the last part of the name, only inside `art` |
| 5 animations with paintings at the same time | File names are unique; `art` is shared, so taking a part from another animation, Undo and a new conversation keep working |
| A dark edge around painted things | Premultiplied before it is made smaller |
| Slower | Codex is told that a painting takes about a minute; the page says Painting; Cancel works as before |
| Memory | A painted picture is loaded once per part, not per frame |

## KISS / DRY verdict

- **KISS:** one more kind of source for the same part, moved by the same formulas. No new command, no new button, no write access.
- **DRY:** one function for raw pixels, one `turn` for Check and Suggest by AI, one explanation of the preview in BASE instead of four.
- **Verdict: go.**

## Checklist

Builder:

- [x] `check.txt`, `codex.rs`, `draw.rs`, `picture.rs`, `check.rs`, `ai.rs` (only the new `turn` argument), `web/index.html`, `CLAUDE.md`.
- [x] No comments, no unused code, no new crate. `job.rs`, `tools.rs`, `youtube.rs`, `process.rs`, `main.rs` unchanged.
- [x] `cargo fmt --check`, `cargo clippy --offline -- -D warnings`, the app build.
- [x] `still-960.rgb` and a scene without painted parts give the same frames as before (compare the bytes of a few frames, old engine against new).
- [x] A scene with the two paintings of the live run, drawn at 960x540 and 1920x1080: the bird passes behind the window frame, the eyes close without a seam, no dark edge.
- [x] The rows and the big picture for that scene: the blink is seen in its rows.

Planner's review:

- [x] Every changed file read. Nothing outside this plan changed.
- [x] In a separate copy of the real app with real Codex: first look, 5 animations, a wish for something new in the chat, take a painted part from another, More, Turn off, Undo, Cancel while painting, a painting asked for after Undo.
- [x] The final video at 1080p with painted parts. No jump at 60 s.
- [x] Suggest by AI still works. `~/.codex/generated_images` holds nothing of ours afterwards.
- [x] Nothing private in `log.txt`. No process left.
- [x] Windows type check (clippy with a stand-in C compiler; the app was not run on Windows). One Fast cut and one Kling 3.0 cut.
- [x] The pictures look good. If not: no release, tell the owner.
- [x] Version 2.6.0, commit, push, tag. Owner's yes: "改完了过后，commit 跟 push 跟发布", 2026-12-27.

## Found in the review and corrected

| Found | Now |
|---|---|
| Codex wrote `max()` with 5 values; the app took only 2 | `min` and `max` take 2 or more |
| An empty cell in the rows was black and could look like a fault | White |
| A reported file was deleted before its folder was checked | Deleted only when the folder has the thread's id |

## Result

Real app, real Codex, the owner's picture, Medium, 2026-12-27: two rounds of 5 animations, 2 to 2.5 minutes each. No flat shapes. Codex painted a butterfly, an egret, a willow leaf and closed eyes; where nothing new was needed it painted nothing. The self-check found by itself that the window ledge bent, and later that a blink looked squeezed. A 150 s video at 1080p took about 50 s.
