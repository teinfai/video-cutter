# English or Chinese, chosen by the user

Status: asked for by the owner on 2026-12-29. Built and released in one go with `261229-plan-live-progress.md` and `261229-plan-whole-caption.md`. One phase. Version 2.9.0.

## Goal

The app starts in English. When the user chooses 中文 in the profile, every word of the app is Chinese, and it stays so after a restart. The chat answers in the language the user writes or speaks; until they have written something, it uses the language of the app.

## Facts

| Fact | Source |
|---|---|
| "The app is English by default; only when the user switches to Chinese do we show Chinese. Whatever language they speak to the chat, the chat answers in it." | the owner, 2026-12-29 |
| The app has no language setting. The page is fixed to English | `web/index.html:2`, `Settings` in `src-tauri/src/main.rs` |
| One button changes by itself: Undo becomes 撤销 when the message above it holds a Chinese character | `check.rs`, `m.zh`; `web/index.html`, `chatLog` |
| The AI is only told to talk "in their language". Before the user writes, it has English instructions and a Chinese song title, and guesses | `check.txt`, BASE |
| With the old text and the song 读书 B, GPT-6.3-Astra and GPT-6.1-Sol begin in Chinese and GPT-6-Luna in English; Astra also answers an English question in Chinese. With a text that names the language all three are right in 15 of 15 answers | five turns with each model and text, 2026-12-29 |
| Every part and every animation already has a Chinese name, `zh`, that the page hardly shows | `film.rs`, `check.rs`, `showTakes` |
| Errors and notes come from Rust as English sentences, some with a name or a number in them | `Failure::new`, `note` |

## Work

1. **Setting.** `Settings` gets `language`, `"en"` or `"zh"`, `"en"` when `config.json` has none. The `settings` command takes it with target and quality. The profile panel gets a section Language with two buttons in the look of `.seg`: English and 中文. A press changes everything at once, without losing the picture, the song, the chat or a running job.
2. **Words.** `web/zh.js` holds one table: the English text as the key, the Chinese text as the value. `{}` in a key stands for anything, and `{}` in the value takes it over, itself looked up in the table when it is there. A text that is not found whole is tried again piece by piece between ` · `. The page keeps its English texts where they are.
3. **Turning the page.** With 中文, a `MutationObserver` on the document turns text and the attributes `title`, `aria-label`, `placeholder` and `alt` into Chinese before they are painted. It remembers the English original, so that English comes back when the user switches back. `<html lang>` follows. What the user or the AI wrote is never touched: it sits in elements with `translate="no"`: chat text, captions, titles, descriptions and tags, file, folder and video names, paths, channel and playlist names, names of parts and animations, the voice transcript.
4. **Texts that are compared.** Where the page compares `textContent` with the English text before it writes it, it compares with the English text it wrote last.
5. **Dates** follow the language. The text on the thumbnail stays English, always.
6. **Names.** With 中文 the user sees the Chinese name of parts and animations everywhere, also in notes and tags. Undo follows the app, and `m.zh` goes.
7. **Rust.** The folder window, the question before quitting with its buttons, and the names of the file types follow the language.
8. **AI.** `src-tauri/src/check.txt` becomes `tmp/private/film-assets/check-2.9.0.txt` byte for byte. `<LANGUAGE>` in BASE, NOW, DRAW and VOICE becomes "English" or "Simplified Chinese". A message with only a screenshot is sent as "[The user sent this without words]", because it would otherwise count as English words of the user.
9. Version 2.9.0. `CLAUDE.md` names the setting, `zh.js` and the two plans.

## Added after testing

After switching to 中文 in the middle of a picture, one of two workers still wrote English: the rule stood only at the beginning, and the earlier messages were English. Measured with GPT-6.2-Sol, Low: 5 of 6 threads right, and a longer sentence in the beginning did not help. So the app, which knows whether the user has written, ends each of its own requests with one line: SPEAK (nothing written yet, the app's language) or ANSWER (the language of the user's last message, which is quoted). Measured the same way: 36 of 36 replies right.

## Checklist

- [x] Built; `cargo fmt --check`; Clippy for Mac and Windows; Mac app build.
- [x] A fresh start is English. No Chinese in the page except the button 中文.
- [x] 中文: no English sentence left on Add, Check, Publish, Cut, Guide, profile, sheets, notes and errors; nothing cut off or covered at 960, 1240 and 1920 wide.
- [x] Switching back and forth in the middle of a chat keeps everything and leaves nothing behind.
- [x] After a restart the language is the same. An old `config.json` still loads.
- [x] Chat: first message in the app's language; a Chinese message gets Chinese, an English one English, also after Animate Again.
- [x] The caption of a suggested picture is in the app's language.
- [x] A user's own text that equals a word of the app stays as it is.

## Verdict

- KISS: one setting, one table, one observer; the page's own code stays English.
- DRY: errors from Rust use the same table.
- Not done: the Mac menu bar stays English.
- Risk: a new English text without a Chinese one shows in English. The check for this is a walk through the page in 中文.
