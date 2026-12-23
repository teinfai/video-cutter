# Plan: Design B, two tabs, a chat with the AI, and a picture made for you

## Goal

The owner's words (2026-12-20, by voice): Video Cutter is for people who don't know technology. They add a picture and a song, or one MP4 that already has both. The AI suggests 3 ways to make the picture move and shows previews. The user can try again, and generates the video when happy. If the user has no picture, the AI can make one that fits the music, helped by an example the user gives. Under Animate a Picture there is a chat box, like ChatGPT, where the AI helps with what the user can't do. Use Design B. "Add Music to a Picture" is the same thing as Animate a Picture, so it goes.

## What changes

1. **Two tabs:** Animate a Picture and Cut a YouTube Video. Add Music to a Picture is removed. A video with nothing moving is still possible: when every move is off, Generate makes a still video with the existing still settings. Making many songs in one batch goes away.
2. **Design B layout**, as in `tmp/private/video-cutter-design-b.html`. The left sidebar holds the inputs, a large preview sits in the middle, the style cards run below it, and Cancel and Generate are at the bottom right. Cut a YouTube Video gets the same look. AI choice, model and effort move into AI Settings.
3. **One MP4 can be both.** When the user adds an MP4 that has a picture and no picture is set yet, its middle frame becomes the picture and its sound becomes the song, in one step. The labels say "MP3, or an MP4 (its picture and sound are used)". An MP4 with no picture is used for its sound only.
4. **Chat box under the preview, like ChatGPT.** It shows a message list (the user on the right, the AI on the left) and a text box with Send, where Enter sends. It replaces the small "Ask for a change" bar. The AI answers in plain words, and every change it makes adds 3 new styles as today. It can also make a picture (item 5) when asked, for example "make me a picture for this song".
5. **Make a picture for me.** When there is no picture, the sidebar offers "Make a Picture for Me". Codex makes one 16:9 picture that fits the song. It works from the song's name and tags, and from the example video's frames if there is one. The new picture goes through the same steps as an uploaded one, so it is scaled to 1920x1080 and the 3 styles follow. Changing it is done in the chat ("make it night", "add a cat"). This needs Codex. With Claude Code or Other AI, the button says that Codex is needed.

Unchanged: the moves, the 60 s loop and join, the example video, Try Again, and Cut a YouTube Video's cutting rules.

## Facts

| Fact | Source |
|---|---|
| The owner's real videos are 9 MP4s, each 3 h with AAC audio, all showing the same still turntable photo. The picture is inside the MP4. | `~/Desktop/VC/make_loop_plan.md` |
| The app already takes a video's middle frame as the picture and accepts a video as the song (sound only). One dropped MP4 already fills both. | `picture.rs` `load_picture`; `web/index.html` `takeFiles` |
| The Codex CLI made a 1664x936 (16:9) picture for a song description in 78 s at high effort, and saved it as `picture.png` in its folder. That run needed `-s workspace-write`. The app's AI calls use `-s read-only`, which cannot save a file. | Live test, `codex exec`, 2026-12-20 |
| Claude Code has no image maker, so making a picture is Codex only. | Claude Code tools (Read is the only tool the app allows) |
| The AI can't hear the song, so it works from the song's name and tags. | `codex exec -i` and Claude's Read take images and text only |
| The still settings (`tune stillimage`, a keyframe every 10 s) make a 3 h video about 0.64 GB. | `261212-plan-moving-picture.md` facts |
| An example video now guides the motion. With the fixed wording, all 3 styles followed a rain example. | `261220-plan-example-video.md` |

## KISS / DRY verdict

- Removing the Add Music tab deletes a whole tab of page code. The backend's still path stays and is reused when nothing moves.
- The chat reuses today's AI question, history and 3-style answer. Only its look changes, and it gains one more thing it can do (make a picture).
- Making a picture is one more AI call, with write access limited to the session folder. Its result goes through the existing picture loader.
- The design comes from the approved mock instead of being invented again.

## Checklist

- [ ] Mock first: revise `video-cutter-design-b.html` to this plan. The owner checks it before the app changes.
- [ ] Two tabs, Design B layout, AI Settings.
- [ ] One MP4 with a picture fills both picture and song.
- [ ] Chat box like ChatGPT. Changes add 3 styles.
- [ ] Make a Picture for Me with Codex. The picture flows into the 3 styles.
- [ ] All moves off makes a still video.
- [ ] fmt, clippy and the app build pass. A real run with one of the VC MP4s makes a moving video with its own music.
