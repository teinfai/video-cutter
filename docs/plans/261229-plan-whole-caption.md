# The caption under a suggested picture is shown whole

Status: from the owner's screenshot of 2026-12-29, version 2.8.1; released in 2.9.0. One phase. Released together with `261229-plan-app-language.md`.

## Goal

The sentence under a suggested picture is complete and holds no file name or folder.

## Facts

| Fact | Source |
|---|---|
| The caption read "In [drawn.png](/Users/…/drawn.png), a reader sits by a golden window, where drifting leaves echo the song's gentle, s" | the owner's screenshot |
| The app kept the first 200 characters of the AI's last message | `src-tauri/src/ai.rs`, `draw`, `take(200)` |
| It came from a model that takes no audio (a picture of the sound was sent); GPT-6.3-Astra never wrote a link in eight pictures | the app's `log.txt`, `models_cache.json`, tests of 2.8.0 and 2.8.1 |
| What was shown before is cut to 200 characters where it is sent again, so the caption itself needs no limit | `ai.rs`, `avoid` |

## Work

1. `src-tauri/src/check.txt`, DRAW: the sentence is shown under the picture and names no file or folder.
2. `src-tauri/src/ai.rs`, `draw`: the caption is the whole last message. When a model names the file all the same, the link to it, or its bare name with or without backticks, becomes "the picture".

## Checklist

- [x] In the app, with models that take no audio: a whole sentence, no file name.
- [x] A caption of 400 characters covers nothing at 960, 1240 and 1920 wide.

## Verdict

- KISS: one sentence in the prompt, one limit gone, one small replacement.
- Risk: none known; a longer sentence makes the picture on the card a little smaller.
