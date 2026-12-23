# Plan: an example video guides how the picture moves

## Goal

The owner's words (2026-12-20, by voice): the user may have an example of the motion they want. They give a YouTube link or choose a video on their computer. The app looks at it and makes the picture move in the same way, then joins the song.

## What changes

1. **Example video (optional)** in Animate a Picture. The user pastes a YouTube link or chooses a video. They can remove it.
2. **The app turns the example into one picture of 8 frames.** It takes 4 seconds from the middle of the video at 2 frames a second and lays the frames out in a 4x2 grid. For a YouTube link it downloads only those 4 seconds at low quality, then deletes the download. The result is `example.jpg` in the picture's session folder, and the page shows it as a small strip.
3. **Every AI question includes the example.** That covers the first ask, Try Again and chat. Codex gets it as an extra image. Claude Code is told the file name and reads it. Other AI is told to attach it. The prompt says the frames are 0.5 s apart from a video the user likes, and asks for looks whose motion matches it, using only the existing moves.
4. **Plain errors.** For example "This isn't a YouTube video link.", "This video can't be opened." and "YouTube blocked this download. If a VPN is on, turn it off, then try again."

Unchanged: the moves, the 3 styles, previews, Generate and the song join.

## Facts

| Fact | Source |
|---|---|
| The AI can only see pictures. It can't watch a video or hear sound, so motion has to be shown as frames over time. | `codex exec -i` and Claude Code's Read tool take images; `run_ai` in `picture.rs` |
| The app already checks YouTube links and downloads a part of a video with `--download-sections`. | `job.rs`, `youtube_link` and `process` |
| The app already reads a video's length with ffprobe and takes one frame with ffmpeg. | `picture.rs`, `load_picture` |
| The app already sends extra images to the AI: chat screenshots, passed as `-i` to Codex and named in the prompt. | `picture.rs`, `run_ai` and `prompt` |
| The first prompt wording let Codex ignore a rain example: none of the 3 looks had rain, because the base prompt allows rain "only when it is raining in the picture". The fixed wording allows rain "in the picture or in the example" and tells every look to copy the example's motion. With it, all 3 looks had rain. Each run took 10 s. | Live test, Codex at medium effort, `vinyl.jpg` with a made-up rain example, 2026-12-20 |
| On this machine's network, YouTube answered "Sign in to confirm you're not a bot", so a live download of an example could not be tested. The app shows the VPN hint for this error. | Live test, 2026-12-20; `process.rs`, `blocked` |
| "Sign in to confirm you're not a bot" means the user is on a VPN, and a download can fail once with 403. | `CLAUDE.md`, YouTube behaviour |

## KISS / DRY verdict

- One image of 8 frames instead of a video: every AI can read it, and it works in a single question.
- Only 4 s are downloaded, at low quality, so it is quick.
- Reuse the link check, the yt-dlp and ffmpeg runners and the image-passing path. New code is one command that makes `example.jpg`, one flag on the AI question, and one row in the page.

## Checklist

- [ ] Example from a YouTube link and from a local video makes `example.jpg`.
- [ ] The first ask, Try Again and chat all send the example. Removing it stops sending it.
- [ ] Plain errors for a bad link, a bad file and a VPN block.
- [ ] fmt, clippy and the app build pass. One real AI run with an example of rain or steam returns 3 styles that use that motion.

## Next: UI design

The owner finds the current layout hard to read and unfriendly. Two new designs will be mocked in `tmp/private/`. The owner picks one, and then the page gets restyled in its own plan.
