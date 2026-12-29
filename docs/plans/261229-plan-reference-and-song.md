# Suggest with Reference reads the picture and hears the song

Status: built from the owner's report of 2026-12-29, version 2.9.0. One phase. Replaces the instruction of `261228-plan-reference-picture.md`.

## Goal

The AI first listens to the song, then makes a better, new picture. The chosen picture is only a reference. The song is really listened to, whichever model is picked. When that is not possible the app says so and makes no picture. The owner's words: "I only give a reference picture; it has to listen to the music and then give me a better picture" and "if it can't be done, say so, don't force it".

## Facts

| Fact | Source |
|---|---|
| The owner's run used GPT-6.2-Sol. It takes text and pictures, not sound. The app sent the song's name and a picture of its sound | the app's `log.txt`; `~/.codex/models_cache.json`: only `gpt-6.3-astra` lists `audio` |
| The result was the reference again: the same sofa, tree, window, puppy and kitten in other places | `reference.png` and `drawn.png` of that run, side by side |
| The instruction asked for that: "the same kind of place … the same kinds of things and living beings", "another view or moment, with the things in other places", "Where the song and the reference do not fit together, the reference decides" | `check.txt` REFERENCE of 2.8.1 |
| GPT-6.3-Astra at low effort describes one minute of the song in 6 s, with the right instruments, pace and mood | run on the owner's two songs, 2026-12-29 |
| With that description and the new instruction, GPT-6.2-Sol draws new places in the same Christmas night: a reader in a bookshop window, a reader at a misty lake. One picture takes about 60 s, listening included | both runs with the owner's reference |

## Work

1. `src-tauri/src/check.txt` becomes `tmp/private/film-assets/check-2.9.0.txt` byte for byte. REFERENCE: the song decides what is shown, the reference shows what the user likes. New: LISTEN and HEARD. Gone: SPECTRUM.
2. `check::sound`: a model that takes sound gets the minute itself, as before. For any other model, the first listed model that takes sound listens once and its words go into the request. The app keeps the words of the last song, so a song is listened to once. The picture of the sound goes: it made the app look as if it had listened. Pictures and animations both use this function. When listening fails, Suggest shows "Codex couldn't listen to your song. Try again." and draws nothing; an animation goes on, because it moves the user's own picture, with the same sentence in the chat.
3. Command `listen`, called by the page before `draw`, so the page can say what happens now: "Listening to your song…", then the drawing.
4. The unused field `heard` goes. A little more space after the stages in the progress line.
5. When the picked model takes no sound, the page says so at once: "GPT-6.2-Sol can't hear music, so GPT-6.3-Astra listens to your song for it." The names come from Codex's own model list. The line stands under the model in the profile, under the model in the chat and under the Suggest buttons.
6. The default model is the first listed model that takes sound and pictures (today GPT-6.3-Astra), the owner's wish. Without one it stays Codex's own default. A model that the user picked stays picked.

## Checklist

- [x] Built; `cargo fmt --check`; `cargo clippy --offline -- -D warnings`; Mac app build; Clippy for Windows.
- [x] In the app: the owner's reference and song give a new place in the same world; the page says "Listening to your song…" first.
- [x] In the app: choosing another model shows or hides the line at once, in English and Chinese; nothing is cut off at 960, 1240 and 1920.
- [x] In the app: a user who never picked a model gets GPT-6.3-Astra and no line; a saved pick stays.
- [x] In the app: a second picture for the same song does not listen again.
- [x] In the app: with listening made impossible, Suggest shows the message and makes no picture.
- [x] In the app: Suggest by AI without a reference still works.
- [x] In the app: Animate with a model that takes no sound uses the words.

## Verdict

- KISS: one function changes, one small command, two short texts; the sound chart and its ffmpeg call go.
- DRY: pictures and animations share `sound`.
- Cost: one short turn per song from the same ChatGPT plan, no extra money.
