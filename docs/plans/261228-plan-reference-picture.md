# Suggest with Reference follows the reference

Status: built from the owner's report of 2026-12-28, version 2.8.0. One phase.

## Goal

The picture from **Suggest with Reference…** clearly belongs to the picture the user chose.

## Facts

| Fact | Source |
|---|---|
| The reference reached Codex: `reference.png` was made and attached | the app's `log.txt` and `thumbs/draw-*` of that run |
| Reference: a Christmas room with a puppy and a kitten. Result: a book at a round window with cherry blossom and a pond | both files, side by side |
| Codex was told only "The user added a picture that shows what they like. Make a new picture, not a copy." The button says "The AI follows the style and direction of your photo" | `check.txt` REFERENCE, `web/index.html:968` |
| The same message says "Decide from the song what the picture shows and how it looks". The song was named 读书 B | `check.txt` DRAW |
| Since 2.8.0 it also says "Think of several very different pictures first", the owner's words about cats and dogs, and "make something clearly different" from the last 20 pictures | `check.txt` DRAW and SHOWN, `ai.rs` `draw` |

## Work

1. `src-tauri/src/check.txt` becomes `tmp/private/film-assets/check-2.8.1.txt` byte for byte. DRAW has one place, `<LOOK>`, for what decides the picture. The sentences about the song deciding, earlier pictures and very different pictures move to the new section FREE. REFERENCE says that the new picture belongs to the reference.
2. `src-tauri/src/ai.rs`, `draw`: `<LOOK>` is REFERENCE when a reference is given, and FREE with SHOWN (when there is something to avoid) when not. With a reference nothing about earlier pictures is sent.
3. `src-tauri/Cargo.toml` and `Cargo.lock`: 2.8.1.

## Checklist

- [x] Built; `cargo fmt --check`; `cargo clippy --offline -- -D warnings`; Mac app build; Clippy for Windows.
- [x] In the app: the owner's reference with the same song gives a picture of the same world (Christmas room, same puppy and kitten).
- [x] In the app: another reference with another song does too (steam dragon, same girl and grandmother).
- [x] In the app: Suggest by AI without a reference is as before (a glowing jellyfish at an underwater library).

## Verdict

- KISS: one text moved, one text rewritten, one choice in `draw`. No new control.
- DRY: DRAW stays the only drawing request for both buttons.
- Risk: pictures with a reference are alike when pressed several times. That is what the button promises; Suggest by AI is there for something else.
