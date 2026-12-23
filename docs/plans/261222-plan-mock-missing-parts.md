# Plan: put the 7 missing parts into the mock (one phase)

Status: asked for by the owner on 2026-12-22. "Create the plan with no comments, no guessing, no unit tests, only KISS/DRY and a verdict, only one phase, readable by an AI agent, with a checklist and detail. Codex at medium effort does the work. Review it afterwards. Make sure there is no risk."
Builds on: `261222-plan-music-videos-mock.md`

## Goal

The clickable mock shows everything the app can do today, so the owner can try the whole product before anything is built. 7 parts are missing: Model and Effort, an example video, screenshots in Chat, the save folder, a picture that stays still, Cut after Start, and the Guide.

## Scope

- Change one file: `tmp/private/video-cutter-design-d.html`.
- Do not change any other file. The app (`src-tauri/`, `web/`), the plans, `CLAUDE.md` and `tmp/private/mock-assets/` stay as they are.
- All data is fake. No network, no real AI, no real YouTube, no library, no new asset file.
- No code comments. No tests. No commit.
- Everything not named here keeps its look, words and behaviour. That includes sign-in, Primary and Secondary, voice, Animate Everything, Undo, playlists, the delete box and Update.
- Text in the app is English. Chat answers in the language of the request, English or Chinese, as now.
- If something here cannot be done as written, stop and report it. Do not invent a replacement.

## Facts

| Fact | Source |
|---|---|
| Each AI remembers its own Model and Effort. An empty pick means the AI's own default. | `261213-plan-ai-model-pick.md`; `pickOf`, `pickHTML` in `web/index.html` |
| Codex models that can see pictures: GPT-6.3-Astra, GPT-6.2-Astra, GPT-6.2-Sol, GPT-6.1 Terra, GPT-6.1-Sol, GPT-6-Astra, GPT-6-Sol, GPT-6-Luna, GPT-5.6-Luna. Default: GPT-6.3-Astra at Extra high. | `~/.codex/models_cache.json` and `~/.codex/config.toml` on this Mac, read 2026-12-22 with the filter in `codex_models` |
| Claude models: Fable, Opus, Sonnet, Haiku. Its default is not known to the app. | `claude_models` in `src-tauri/src/picture.rs` |
| Efforts: Low, Medium, High, Extra high, Max. All 13 models above accept all 5. | `EFFORTS` in `picture.rs`, `EFFORT_NAMES` in `web/index.html`, checked against the model list 2026-12-22 |
| Example video: a YouTube link or a video on the computer. The AI gets 8 frames from 4 seconds in the middle. It goes with every request until it is removed. | `261220-plan-example-video.md`; `load_example` and `prompt` in `picture.rs` |
| Screenshots: choose, paste or drop. Up to 4 at a time. A message may have only screenshots and no text. | `addShot`, `pasteShots`, `send` in `web/index.html` |
| One save folder for the whole app. A job keeps the folder it started with. | `settings.output_dir`, used in `job.rs` and `picture.rs`; `choose_folder` in `main.rs` |
| A still picture with music is a finished feature: "Nothing moves." About 0.6 GB for 3 hours. | "Add Music to a Picture" and `guideHTML` in `web/index.html` |
| Cut: a link is looked up after paste or Enter. Only Start starts. Many cuts run at once. | `CLAUDE.md`, Lifecycle; `find`, `launch` in `web/index.html` |
| Part length: 478 s (Flova, Best), 470 s (Flova, Fast), model seconds minus 0.1 (reference). Number of parts: length divided by part length, rounded up. A last Kling 3.0 clip under 3 s is dropped. | `process` and `publish` in `job.rs` |
| Size: 4,200,000 bits a second, so a 478 s part is 251 MB. | the space check in `process`, `job.rs` |
| File names: `part-01.mp4` or `clip-01.mp4`. 3 digits from 100 parts, and for one clip. | `Parts::name` and `cut` in `job.rs` |
| "Rainy Café Ambience" is 3:02:10. That is 23 parts at Best and 24 at Fast. | the mock's own data; calculated from the rows above |
| The Cut form is about 465 px high. Below the tabs there are 633 px at 1728x761 and 592 px at 1280x720, so a list under the form would show about one card. The window is 1240 px wide at both sizes, so a list beside the form fits. | form measured in the mock, 2026-12-22; heights from `--height`, `--trim` and the 46 px tab row in its CSS |
| `showUpdate` removes the first button it finds in `#updates`. A second button there would be deleted by mistake. | `showUpdate` in the mock |

## What to build

### 1. Model and Effort, in Profile

- Under each connected AI: one line with two selects, Model and Effort. Nothing under an AI that is not connected.
- First choice: "Default (GPT-6.3-Astra)" and "Default (Extra high)" for Codex, "Default" and "Default" for Claude. Then the lists from Facts.
- Each AI keeps its own pick. It stays after Make Primary, Start over, Make Another Video and Update.
- Locked while the AI is working, by the same rule as Make Primary (`aiBusy`).
- `aria-label`: "Codex model", "Codex effort", "Claude model", "Claude effort".
- No text is cut off. The panel may grow from 320 px to at most 370 px wide. With both AIs, both channels and an update waiting it fits without scrolling at 1280x720.

### 2. A "+" in the Chat box

- A round **+** at the left end of the Chat box, the size of the microphone. Label: "Add a screenshot or video".
- It opens a small menu above it with two lines: **Add Screenshot…** and **Copy Motion from a Video…**. Use the native `popover` attribute, so a click outside and Escape close it.
- The + is disabled while the AI looks at the picture and while both AIs are at their limit.

### 3. Screenshots

- **Add Screenshot…** opens the existing photo sheet as "Choose a Screenshot", with "Screenshot 1.png", "Screenshot 2.png" and "Screenshot 3.png" (pictures `n2`, `n3`, `n6`) and the button **Add**.
- Pasting pictures into the Chat box, or dropping them on the Chat side, adds the user's own pictures. They are shown only in this page.
- Added screenshots show as small pictures above the text, each with a × to remove it. A fifth one is refused: "Up to 4 screenshots at a time."
- They are sent with the next typed message or suggestion, and shown in the user's bubble. A voice sentence does not send them.
- Send works with a screenshot and no text. The answer is then "I see your screenshot. What should I change?" or "我看到截图了。想改什么？". With text, the text is answered as now.

### 4. Copy the motion from a video

- **Copy Motion from a Video…** opens a sheet with that title and this line: "The AI looks at 4 seconds from the middle, then moves your picture the same way."
- In it: a field **YouTube link**, then the heading "Or a video on this Mac" with "Rainy Window.mp4" 0:12, "Falling Snow.mp4" 0:20 and "Dusty Sunlight.mp4" 0:15. Choosing a video clears the link. Typing a link clears the choice.
- Buttons: Cancel and **Use This Video**. A wrong link shows "This isn't a YouTube video link." and the sheet stays open.
- Every YouTube link here is "Rainy Café Ambience" and has rain, like the Cut tab.
- After Use This Video:
  1. The user's bubble says "Copy the motion in Rainy Window.mp4" or "照着 Rainy Window.mp4 的动法".
  2. The AI says "Looking at the video…" or "正在看影片…" for 1.5 s, in the same way as "Looking at the whole picture…".
  3. The picture gets that movement: rain, snow or dust. The answer is "I added the rain from this video." or "我照着影片加了雨丝。". If that movement was already on, it gets stronger: "I made the rain stronger, like in this video." or "我照着影片把雨丝调得更明显了。". If it cannot get stronger: "Your picture already moves like this video." or "画面已经和影片一样了。" Undo works.
- A tag "Motion from Rainy Window.mp4" with a × stays above the text. A new video replaces the old one. Removing the tag does not change the picture. A new picture removes the tag.
- While the tag is there, Animate Everything keeps that movement (rain is not swapped for snow).
- It runs through `requestAI`, so the limit and the switch to the Secondary work as for any request.
- Rain and snow must also work on "Sunset Vinyl" (picture 10). It is outdoors, so remove its exception in `namesIn`.

### 5. The save folder

- One folder for the whole app, "Downloads" at first. **Change** opens the existing file sheet as "Choose Where to Save" with Downloads, Movies, Music Videos and External Drive. The current one is selected.
- **Cut**: "Saves to **Downloads** Change", as now, but it works.
- **Publish, Save to This Mac Only**: "Saves to **Downloads** Change", then "About 11.1 GB."
- **Publish, Upload**, box not ticked: "About 11.1 GB. Stays in **Downloads**. Change". Ticked: "About 11.1 GB. Deleted from this Mac once YouTube has it."
- A video or cut that has started keeps its folder. "Saved in Downloads" and the Finder sheet show that folder.
- One function makes the "Saves to … Change" line for Cut and Publish.

### 6. A picture that stays still

- On the picture in Check, left of Animate Everything: a plain button **Keep Still**, with the tooltip "Nothing moves. Only the music plays." Disabled when nothing moves.
- It turns every part off and answers "The picture stays still. Only the music plays." or "画面不动，只放音乐。", with Undo. It needs no AI request, so it also works at the limit.
- The same words in Chat do the same: "keep it still", "don't move", "stop all movement", "不要动", "全部不要动", "保持静止".
- Nothing moving is a valid choice. Next, Upload and Save work, and "Bring back the …" does not appear. At the bottom of Check: "Ready. The picture stays still." In Publish, one quiet line: "The picture stays still. Only the music plays."
- A little movement (more than 0, less than 15) is still "Too little movement", as now.
- Size of a still video: 0.2 GB an hour instead of 3.7.
- The simulated check error now says "Check failed. The video is not complete.", which is right for both kinds.

### 7. Cut, after Start

**The form**
- Paste or Enter looks the links up, as in the app. Several links at once are fine. The same link twice counts once. Use the link rules of `videoURL` in `web/index.html`, also for part 4.
- A wrong link stays in the field with "This isn't a YouTube video link." below it. Several wrong ones: "These aren't YouTube video links."
- Each found video is a row: picture, title, "Looking up…" for 0.8 s, then "3:02:10 · Ready", and a × to remove it. After 3 rows the list scrolls.
- Titles, in turn: "Rainy Café Ambience" 3:02:10, "Snowy Village Walk" 1:24:36, "Piano by the Fire" 2:10:05.
- **Start**, or **Start 2 Downloads** for several. It works when at least one video is ready.
- For a reference target, Quality is replaced by Reference clips: "Whole video (a clip every 8 s)" and "One clip from" with a time field. A link with `t=` fills the time in and picks One clip. A wrong time: "Enter a start time like 12:30."

**The list**
- No downloads: the form is in the middle, as now. With downloads: the form is at the left and **Downloads** at the right, both the same width. The list scrolls by itself. The form does not.
- Head: "Downloads", "2 running", and **Clear Finished** when something is finished.
- A new download goes on top. Each card shows the title, "Flova upload · Best quality" (or "Kling 3.0 Omni · whole video", or "· one clip"), the state, a progress bar while it runs, and its buttons.

| State | Words | Button |
|---|---|---|
| Reading, 0.8 s | Reading video details… | Stop |
| Downloading, 4 s | Downloading video · 34% · about 2 min left | Stop |
| Cutting, 5 s | Cutting part 3 of 23 · about 1 min left | Stop |
| Done | 23 parts ready · 1080p mp4 · each under 8 min · 5.7 GB | none |
| Stopped | Stopped · 3 files saved, or Stopped before any files were saved. | Try Again |
| Failed | the error | Try Again |

- Reference clips say clip instead of part, and "up to 8 s each". One clip: "1 clip ready · 8 s from 12:30 · 1080p mp4 · 4.1 MB".
- As soon as one file is there: **Open Folder**, **Copy Path** ("Path copied") and a closed list "Show 3 parts so far", then "Show 23 parts". A row in it: picture, "Part 3", "15:56 – 23:54", "7:58 · 251 MB". The rows are made only when the list is opened. A reference target can have 1,384 clips.
- Pressing a row opens a sheet with the large picture, the same facts, the file path, ‹ and › to the other files, **Open Folder** and **Copy Path**.
- Open Folder shows the folder as the existing fake Finder sheet does.
- Cuts go on while the user is on the other tab or in a sheet. An open list stays open, and the keyboard focus stays where it is.
- A start time past the end: "The video is only 3:02:10 long." in the card.
- Simulate gets one line, **YouTube blocks the download**. The next cut, or the next YouTube link in part 4, then fails with "YouTube blocked this download. If a VPN is on, turn it off, then try again." In Chat this is the AI's answer, and the tag goes away.
- Update while something runs asks first: "Updating stops your downloads.", "Updating stops the video you are making." or "Updating stops your downloads and the video you are making." After the update the list is empty. Start over empties it too. Make Another Video does not.

### 8. The Guide

- A button **Guide** in the last part of Profile, in the line with "Video Cutter 2.3.1". It is there in every update state, and `showUpdate` must not remove it. **Help** in the menu bar opens the same guide.
- One sheet, "Guide", with the existing two-way switch: Make Music Videos | Cut a YouTube Video. It opens on the tab the user is on.
- **Make Music Videos**
  - What you get: Picture + Song = Music video, as 3 small pictures.
  - 1 **Add** a picture and a song. No picture? Press Suggest by AI.
  - 2 **Check** the movement. Tell the AI in Chat what to change.
  - 3 **Publish** to YouTube, or save it to this Mac.
- **Cut a YouTube Video**
  - What you get: Link = 23 parts. "Long videos become short parts."
  - 1 **Paste** the YouTube link.
  - 2 **Choose** what the parts are for.
  - 3 **Start.** The parts go to Downloads. (The current folder.)
- It fits without scrolling at 1280x720.

## Risks, and what stops them

| Risk | What stops it |
|---|---|
| The mock is not in git, so a bad change cannot be undone with git. | A full copy was made before the work. |
| Something else gets changed. | The fingerprints of 49 other files are compared before and after. |
| Something that worked breaks. | The reviewer runs the old flows again: sign-in, Suggest, chat, voice, Undo, Publish, limits, Update. |
| Guide disappears after an update check. | Named in Facts and in part 8. |
| 1,384 rows make the page slow. | Rows are made only when the list is opened. |
| A pasted picture leaves the computer. | The page has no network calls. It only uses `URL.createObjectURL`. |

## KISS / DRY verdict

**Pass.** One file, one phase, no new page, no new library.

- Reused: `sheet()`, `files()`, `btn()`, `requestAI()`, `runPlans()`, Undo, the "Looking at…" message, the switch, the list rows and the fake Finder sheet.
- Shared: one link check for Cut and the example video, one folder for everything, one "Saves to" line, one sentence for a still picture.
- Deleted: the two notices "Cutting works in the real app." and "Changing the folder works in the real app.", and the block on a still picture.
- Left out on purpose: many songs at once, 3 styles to choose from and copy-paste to another AI. The owner dropped these earlier.
- No new controls in the top row. The owner called that ugly.

## Checklist

- [x] 1. Model and Effort in Profile, one pick for each AI.
- [x] 2. The + menu in the Chat box.
- [x] 3. Screenshots: choose, paste, drop, remove, at most 4, send with and without text.
- [x] 4. Copy the motion from a file and from a link. Wrong link, blocked link, Undo, remove, limit.
- [x] 5. The save folder in Cut and Publish.
- [x] 6. Keep Still, by button and in Chat, through to Save and Upload.
- [x] 7. Cut: links, targets, Start, progress, Stop, Try Again, files, preview, Clear Finished, several at once.
- [x] 8. The Guide from Profile and from Help, in every update state.
- [x] Old flows still work: sign-in, Suggest, chat, voice, Undo, Publish, limits, Update.
- [x] Checked in a browser at 1728x761 and 1280x720. No console errors. Nothing cut off or overlapping.
- [x] No other file changed. No code comments. No network calls.
- [x] Reviewed by Claude in the browser.
- [ ] The owner tries it.

## Review (2026-12-22)

- Codex, medium effort, two runs: the 8 parts, then 9 layout fixes found in the review.
- Claude ran every part and the old flows in the browser at 1728x761 and the new screens at 1280x720. No console errors.
- Of the 49 other files, only `261222-plan-music-videos-mock.md` differs: Claude added the link to this plan. The app files are the same as before.
- Not checked by hand: dropping a picture from Finder on the Chat, and a real paste with Cmd+V. Both were tested with simulated events only (paste) or read in the code (drop).
