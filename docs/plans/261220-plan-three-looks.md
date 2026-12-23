# Plan: Moving Picture shows 3 looks to pick from

## Goal

The owner's words (2026-12-20, by voice): the user uploads one still picture and one song (MP3, or an MP4 whose sound is used). Moving Picture combines them. The AI suggests which parts move and shows the user 3 options as previews. If the user doesn't like them, they press Try Again. Earlier options stay on screen. When the user is happy they press Generate; otherwise Cancel.

## What changes

1. **One song.** Moving Picture takes one song. Choosing another replaces it.
2. **One AI call gives 3 looks.** The AI's answer becomes a short reply plus a list of 3 different looks. Each look has a title, its moving parts and the dust, zoom and rain flags, in the same form as today's single answer. The Other AI paste path reads the same answer, so it also gets 3 looks.
3. **Looks add up.** The first answer, every Try Again and every chat message each add 3 looks after the earlier ones. Nothing is removed. Try Again asks for 3 looks that differ from the earlier ones. A chat message changes the picked look and returns 3 versions of the change.
4. **Each look has its own preview.** Every look gets its own short moving preview. Previews no longer delete older preview clips.
5. **Pick, then Generate or Cancel.** Clicking a look makes it the current look. The big picture, its marks and the on/off switches work on it as they do today. Generate replaces Make and makes the video from the picked look. Cancel asks once, then clears the picture, the song and all looks.

6. **Plain tab names.** The owner could not tell what the old names meant, and picked new ones on 2026-12-20. Each tab gets a one-line description under the tab row.

| Old | New | Line under the tabs |
|---|---|---|
| Moving Picture | Animate a Picture | Add a picture and a song. The AI makes parts of the picture move. |
| Still Picture | Add Music to a Picture | Add a picture and songs. You get one video per song. The picture stays still. |
| Cut YouTube | Cut a YouTube Video | Paste a YouTube link. You get clips sized for Flova or AI video models. |

   The Guide uses the same names. In Animate a Picture, the looks section is called "Choose a style". Code names such as `moving`, `still` and `picture.rs` stay.

Unchanged: the 60 s loop and the join, Still Picture, Cut YouTube and the backend start command, which already takes a list of songs and gets a list of one.

## Facts

| Fact | Source |
|---|---|
| One AI answer takes about 30-90 s. | `261212-plan-moving-picture.md`, flow step 2 |
| Codex writes `schema.json` and `answer.json` with fixed names in the session folder, so parallel AI calls in one session would overwrite each other. One call that returns 3 looks avoids this. | `src-tauri/src/picture.rs`, `run_ai` |
| A preview deletes all older `preview-*.mp4` files in the session, which would break earlier looks. | `src-tauri/src/picture.rs`, `preview` |
| A preview is 48 frames at 960x540. | `261213-plan-moving-picture-build.md`, Render |
| Startup clears the thumbs folder, so preview clips don't pile up between runs. | `CLAUDE.md`, Where files go |
| `start_picture` takes a list of songs. | `src-tauri/src/picture.rs`, `StartBody` |

## KISS / DRY verdict

- One AI call per batch rather than 3 calls: about a third of the AI cost, no file clashes, and one paste for Other AI.
- Reuse the existing spot checks, scene, preview renderer, switches, chat and start command. New code is the looks list in the answer, the look cards, Try Again, and Generate and Cancel.
- Removing the multi-song list and the old-preview cleanup takes code away.

## Checklist

- [ ] One song only. Choosing again replaces it.
- [ ] The AI answer holds 3 looks. Codex, Claude Code and Other AI all work.
- [ ] Look cards with their own previews. Try Again and chat add 3 more, and earlier looks stay.
- [ ] Picking a look drives the big picture and the switches. Generate makes one video. Cancel clears everything.
- [ ] New tab names and their one-line descriptions, in the app and the Guide.
- [x] Real AI check, 2026-12-20, `vinyl.jpg` at 1920x1080: Codex (medium effort) returned 3 valid looks in 10 s, and Claude Code returned 3 valid looks in 31 s.
- [ ] fmt, clippy and the app build pass. One real run on `vinyl.png` with one MP3 makes the video from the picked look.

## Later: a picture from the song

The owner also asked for a picture made from the song when the user has no picture. This gets its own plan after this one ships. Two facts so far: the Codex CLI lists `image_generation` as stable (`codex features list`, 2026-12-20). The AI can't listen to the song, so it would work from the song's title and tags.
