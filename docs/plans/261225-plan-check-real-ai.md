# Plan: the AI decides, nothing is hard-coded (one phase)

Status: 2026-12-26. The owner chose what stays fixed. The live sample was tried (`261225-plan-check-mock.md`). The owner said yes to the real app on 2026-12-26: built after `261226-plan-check-build.md`, which holds the open checklist.
Builds on: `261223-plan-music-videos-app.md`. Replaces its "The question", `ask`, `preview`, the YouTube text and the Check part of "The page".

## Goal

1. Opening Check gives two choices: **Still** and **Animated**. Still is there at once. Animated is made without pressing anything.
2. Codex looks at the picture and decides everything: what moves, how, how much, how fast, and the YouTube text. The app has no list of movements and no rules of taste.
3. **Animate Again** makes Codex look at the picture again, judge its last animation, and redo it.
4. The user can ask for up to 5 different animations at once, choose one, and point to any of them in Chat.
5. Codex checks its own finished preview and fixes it before the user sees it.
6. Chat answers like Codex normally does. It never says it changed something when it did not.
7. The user sees what is running and for how long, and can cancel it.
8. Rust does the work. The page shows state and sends clicks. Codex is the only AI, with the user's own ChatGPT sign-in and no API key.

## The owner's decision, 2026-12-26

From a list of 19 fixed things, "keep only":

| Kept as it is | Where |
|---|---|
| Thumbnail layout, fonts and colours | `index.html:620` |
| YouTube: Music, English, not for kids, "AI use off" also when AI drew the picture | `youtube.rs:707` |
| Publish time starts 6 to 7 hours from now | `index.html:661` |
| 60 s loop, 12 s preview, cutting sizes, time limits | `picture.rs:992`, `job.rs:21` |

| Removed | Now |
|---|---|
| Random Animate Everything, the list of 7 camera moves | Codex decides |
| The camera swing every 12 s | Codex writes the camera movement, if it wants one |
| Word lists that answer chat messages | Every message goes to Codex |
| Ready-made replies shown as the AI's | Codex's own words. The app's own notes ("Stopped.") are small grey lines, never an answer |
| "Listening to your song…", which was not true | It is true now: see "The song" |
| Camera only when asked, 3 to 7 parts, strength from 100, short replies, always 3 ideas | Gone from the instructions |
| Suggested pictures always warm, cozy, painted, no people | Codex decides from the song |
| Orange light only | Codex picks the colour |
| Template for title, description and tags; 5 uses | Codex writes them |
| 10 movements | Codex writes each movement as a formula |
| More and Less by 25 | Codex decides how much |
| The sample's 3 clips and saved answers | Live Codex |

## Facts

Tests of 2026-12-25 and 26, M1 Pro, Codex 0.177.4, GPT-6.3-Astra, medium effort. Two pictures: the owner's Christmas window and the record player of `web/guide.jpg`.

| Fact | Source |
|---|---|
| Without a list of movements Codex wrote its own: a wagging tail, ear twitches, a kitten waving its paw, a robin that nods, a turning record, curling steam, a slow zoom when asked | 3 live conversations, frames looked at |
| Animate Again judged the last result ("the movements were too faint", "the record's center looked distorted") and changed it | 3 live presses |
| The self-check found real faults: a picture that was too bright (a fault of the test tool), a torn paw, a bent record label | Same |
| ffmpeg `geq` is too slow for free formulas: 78 s for a preview, about 25 min for a 1080p loop | `time` of real scenes |
| A small Rust engine draws the same scenes in 1 to 3.4 s, and a 1080p loop in 35 to 60 s. No new crate. SSIM with the ffmpeg result 0.98; the rest is that brightness fault | `draw.rs`, 96 frames at 1080p in 2.3 to 3.7 s |
| First look 48 to 71 s, self-check 3 to 67 s | Live runs |
| When Codex sends only changed parts, More takes 5 to 7 s instead of 60 s, a self-check fix 7 s, Animate Again 26 s | Live runs, both ways |
| A new conversation that gets the present scene goes on correctly | 2 live runs |
| All 16 scenes close at 60 s. A formula that does not is found by the engine | `draw.rs` |
| Codex lists its own models and efforts (`model/list`), sign-in (`account/read`) and can be interrupted (`turn/interrupt`) | Its JSON schema, one live call |
| **Codex can really hear.** GPT-6.3-Astra takes `localAudio`. It named tempo, notes and direction of a made-up 20 s tune, in 9 s, without tools. Other models take only text and images | One live run, `model/list` |
| With the minute of the owner's song and the picture, the first look took 70 s. Codex named soft piano and strings and used them in the title and description | One live run, `song.mp3` |
| Codex once wrote every box as position, size where size, position was asked. Nothing hardly moved, and only Animate Again found it. The box is now `[left, top, width, height]`: right in 6 first looks after that | Live sample, 2026-12-26 |
| One wrong part must not cost the others: when the good parts were lost, the repair took 51 s; when they are kept, 6 s | Live sample, both ways |
| Whole flow at Medium: first look 72 s, repair 6 s, preview 1.7 s, self-check 21 s. Animate Again 63 s. More 10 s, a change in Chat 13 s, a thank you 8 s | Live sample, timed by the planner |
| Codex added a very slow camera move by itself on some Animate Again presses, over 60 s and back | Live sample, 2 of 3 presses |
| **5 different animations at the same time:** ideas after 16 s, the first one to see 27 s later, all five made and checked in 86 s. One Animate Again alone takes 63 s. One Codex process runs all of them. It took about 1 % of a week's limit | 5 live conversations at once, 2026-12-26 |
| Those five looked almost the same: parts moved only 2 to 8 of 1920 pixels, which is 1 to 3 on the screen | Movement measured from the formulas |
| When Codex is told how big the picture is on the screen and how much each part really moved, it moves things about twice as much by itself: tail 42 to 81 pixels, paw 22 to 42. No rule was added. Its self-check then noticed the window frame bending and made the areas smaller | 2 live runs with the same scene |
| Chat understands all animations: "more snow in this one" with number 4 added changed only number 4; "the kitten of 2 with the light of 4" took 8 parts from number 4 in 5 s; "which one fits the song best?" got a reasoned answer | 1 live conversation, 3 turns. All five scenes together are 45,000 characters, read once |
| A conversation that is not stored cannot be copied (`thread/fork` fails), so each animation gets a new one with the picture and the scene | Live call |
| Codex used `xhigh` from the owner's own settings when no effort was passed: 70 s for the old look | `log.txt`, 2026-12-25 |

## How a movement is made

A scene is a list of parts. Each part has `name`, `zh`, `box`, `shape`, `on`, and formulas: `dx` and `dy` push the picture, `light` with `color` adds light. That is enough for everything seen in the tests, also snow, steam and camera moves.

`src-tauri/src/draw.rs`, from the tested engine `tmp/private/check-assets/draw.rs`:

- Reads a formula into a tree. It knows numbers, `X`, `Y`, `T`, `PI`, `+ - * / ^` and 34 functions, and nothing else. A formula can only do sums; it can never open a file or run a program.
- Works out everything that depends only on `T` once for each frame, then goes row by row, with one frame on each processor core.
- Parts are drawn in order, each on the result of the ones before, so a zoom moves everything.
- Checks each part at T=0 and T=60. A jump goes back to Codex like any other error.
- Sends raw frames to ffmpeg, which only encodes. Preview: 12 s at half size with the 1 s crossfade, as today. Video: 1440 frames at 1080p.
- Limits against a broken answer: 4000 letters and 100 levels for a formula, and Cancel works at every frame.

## Several at once

Decided by the owner on 2026-12-26: a number next to Animate Again, 1 at first, at most 5, used at every press. They are made at the same time, each with its own idea. Each has a name. Any of them can be added to Chat.

- **1:** the conversation itself makes the new one (AGAIN). It is shown when ready.
- **2 to 5:** the conversation looks again and decides the ideas (IDEAS). Then every idea gets its own conversation at the same time (BASE + BACK + MAKE): scene, preview, self-check. A preview can be watched as soon as it is there, with "Checking…" until its check is done.
- The list keeps the chosen one and the new ones; the others go. Numbers go on counting, so "number 4" always means the same one. Undo brings the old list back.
- The first look when Check opens always makes one.
- One that fails is left out with a note. The others go on. Cancel keeps those that can already be watched.
- Chat gets all of them with TAKES: number, name, scene, and one picture with a row for each. It is sent once, again only after a change from outside. A SCENE changes the chosen one, or the one in `number`; the changed one is then shown. `{"from":4,"name":…}` copies a part.
- The video is made from the chosen one.

## The song

Decided by the owner on 2026-12-26: Codex gets one minute from the middle of the song and really hears it.

- ffmpeg cuts 60 s from the middle: mono, 96 kbps, no tags, about 0.7 MB. It is sent once for each conversation, as `localAudio`, to OpenAI through the user's own Codex.
- A model that takes no audio (`inputModalities` in `model/list`) gets the picture of the sound, as today, and is told that it cannot hear.
- The page says "Listening to your song…" only when the song was really sent.
- Suggest by AI gets the same minute.

## The instructions

The tested text is `tmp/private/check-assets/prompts.txt`; it moves to `src-tauri/src/check.txt`. It holds only facts: what the app can draw, the answer form, YouTube's limits, and where the text goes. No taste, no amounts, no camera rule. **Nobody adds a rule of taste to it.**

- It tells Codex two facts it cannot see: how wide the picture is on the screen, and how much each part moved in the preview. `draw.rs` measures that on 13 by 13 points of each part.
- Answer form: the reply as normal text; then `SCENE` and JSON with only new or changed parts and `remove`; then `WORDS` and JSON when the text changes.
- What the app cannot use goes back to Codex with the reason, at most twice: a formula that cannot be read, a jump at 60 s, a box outside the picture, a shape outside its box. Good parts and WORDS are kept. A corrected part keeps its place in the order. What is still wrong is left out with a note "Left out: NAME". With nothing left: "The AI's answer didn't make sense. Try again."
- For Suggest by AI: the song, 1920x1080, what was shown before, and the user's reference. Nothing about style.

## The screen

```
              ( Video | Thumbnail )
 +------------------------------------------+   Chat   [Model v] [Effort v]
 |                 picture                  |   ---------------------------------------
 | ( Still | Animated ) [1] [Animate Again] |   Codex's text appears while it is written
 +------------------------------------------+
  Step 2 of 2 · Making 3 animations · 1 ready   0:34   [Cancel]
  [===============-----------]
  [video] 1 First Snow   [video] 2 Christmas Hello   [video] 3 Candlelight   (Making…)
  [Add to Chat]          [Add to Chat]
  Snow   Candle   Puppy tail   Robin nod …      [ Tell the AI what to change ]
```

- Steps: Looking at your picture, Making the preview, Checking the result. For Animate Again the first is "Looking at your picture again". Real percent while drawing; no invented number while Codex works.
- The row of animations shows only when there are two or more. A click chooses one and shows it large.
- Cancel keeps the last good result. With none, Still stays.
- Turn off and Turn on need no AI. More and Less ask Codex.
- Model and Effort come from Codex's own list. Effort starts at Medium.
- Before Codex has written the text, the title is the song's name and the rest is empty.

## Backend

New `src-tauri/src/check.rs`, on the pattern of `PictureTask`: a `view` in a `Mutex`, a `Control`, a worker thread, shown by `state`.

| Command | Work |
|---|---|
| `check_open` | Finds or makes the check for this picture and song. A new one starts Animate. |
| `check_say` | One chat turn, with the numbers added to the message. A SCENE makes a new preview. |
| `check_again` | `count` 1 to 5. Look, preview, self-check. |
| `check_choose` | Makes one of the animations the current one. |
| `check_copy` | Copy motion from a video; uses `load_example`'s code. |
| `check_part` | on, off: no AI. more, less: one turn. |
| `check_undo`, `check_stop` | One step back. Stop this check's own work. |

- One `codex app-server` process for each check, with one conversation for Chat and one for each animation being made: `ephemeral`, sandbox `read-only`, approval `never`. Stop uses `turn/interrupt`.
- After a crash, a limit or 10 idle minutes the next turn starts a new conversation with the picture, scene, words and last 10 messages.
- `start_video` takes `animated` in place of `scene`. Rust uses its own scene.

## Deleted

- Page: the word lists, `animateEverything`, `cameraMoves`, `keepStill`, `applyAnswer`, `askAI`, `runPreviews`, `adjust`, `revert`, `uses`, `phrases`, `generate`, the suggestion buttons.
- Rust: `graph`, `mask`, `MOVES`, `CAMERA`, `WEATHER`, `tidy_part`, `TEXTURES` and the 9 texture files (428 KB), `ask`, `question`, `SHAPE`, `SCHEMA`, `preview`, `codex_models`, the taste in `DRAWING`.
- Claude, everywhere, as decided on 2026-12-25.

## Not in this plan

| Item | Why |
|---|---|
| New things that need a hidden side, such as a walking bird | One picture has no hidden side. This needs an AI video model. |
| Phone-like live voice | A separate OpenAI service with its own key and charge. |
| A smaller download | A separate small plan. |

## Risks, and what stops them

| Risk | What stops it |
|---|---|
| 5 at once use the user's limit faster | 1 is the default. About 1 % of a week for 5 in the test. |
| Codex writes an ugly movement | Its own check, Animate Again, Undo, Turn off |
| A formula tears an edge | The instructions say it must fade; the self-check sheet shows it enlarged |
| The user dislikes a camera move Codex picks | Animate Again and Chat. No rule is added without the owner. |
| `codex app-server` changes | A failed start shows "Update Codex, then try again." |
| Slow or small computers | The engine uses only the processor. Test on Windows before release. |
| Sign-in rules | Codex's page offers the app-server "inside your own product"; as summarised by the reader, local and open-source apps are allowed. Check again before ever selling the app. https://learn.chatgpt.com/docs/app-server |
| Cutting breaks | `job.rs` and `tools.rs` are not touched |

## KISS / DRY verdict

- **KISS:** one kind of part replaces 10 movements, 7 camera moves and 9 textures. One conversation replaces the question, the word lists and the random animation. No new crate.
- **DRY:** one engine for preview and video. One place for the instructions. Reuses `PictureTask`'s pattern, `Control`, `state`, `spectrogram`, `find_ai`, `over_limit`.
- **Verdict: go.**

## Checklist

- [x] All fixed things listed; the owner chose.
- [x] Free formulas, engine speed, self-check, Animate Again, changed parts only, recovery and loop end tested live.
- [x] Live sample tried by the owner; yes to the app.
- [x] The owner chose: Codex hears one minute of the song. Tested live.
- [x] 5 at once, choosing, mixing and pointing to one in Chat tested live.
- [ ] The build and its checks: `261226-plan-check-build.md`.
