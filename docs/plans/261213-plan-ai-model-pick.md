# Plan: AI errors in plain sight, and a model and effort picker (one phase)

Status: asked for by the owner on 2026-12-13 ("show the real error from Codex … let me choose the model and effort, like ChatGPT … Codex models for Codex, Claude models for Claude")
Builds on: `261213-plan-moving-picture-build.md`

## Goal

1. When Codex or Claude Code fails, the chat shows that tool's own error, for example "Codex: The 'gpt-6.3-astra' model is not supported when using Codex with a ChatGPT account."
2. The chat header has a **Model** and an **Effort** picker under the AI picker.
   - The choices belong to the chosen AI: Codex lists Codex models, Claude Code lists Claude models.
   - Other AI shows neither picker.
   - Each AI remembers its own pick.

## Do not touch

The update feature, `tools.rs`, `job.rs`, `main.rs`, `process.rs`, configs and the Cut YouTube tab.

## Changes

| File | Change |
|---|---|
| `src-tauri/src/picture.rs` | `ai_tools` also returns `models`. `ask` takes optional `model` and `effort` and passes them on. `run_ai` keeps the tool's error text and turns it into the failure message. |
| `web/index.html` | Model and Effort `<select>`s in the chat header. The pick is saved per AI in `localStorage` (`mp-pick`) and sent with `ask`. |

### Backend

- `ai_tools` returns `{codex, claude, models: {codex: {model, effort, list}, claude: {model, effort, list}}}`. Each `list` item is `{id, name, efforts, effort}`.
- **Codex models:** read `<CODEX_HOME or ~/.codex>/models_cache.json`.
  - Keep models with `visibility == "list"` and `"image"` in `input_modalities`.
  - `efforts` is the model's `supported_reasoning_levels`, kept only if the word is in `EFFORTS`.
  - The defaults come from the top lines of `config.toml` (`model = "…"`, `model_reasoning_effort = "…"`), read before the first `[` section.
  - If a file is missing, the list is empty and only "Default" shows.
- **Claude models:** a fixed list. `fable`, `opus`, `sonnet` and `haiku`, each with every effort in `EFFORTS`.
- `EFFORTS = ["low", "medium", "high", "xhigh", "max"]`.
- **Checking `ask`:**
  - `model` must be empty, or 1-64 characters from letters, digits, `.`, `_` and `-`, and must not start with `-`.
  - `effort` must be empty or one of `EFFORTS`.
  - Anything else is rejected with `failed()`.
- **Arguments:**
  - Codex: `-m <model>`, then `-c model_reasoning_effort="<effort>"`.
  - Claude Code: `--model <model>`, then `--effort <effort>`.
  - An empty pick adds nothing, so the tool's own default is used.
- **Errors:**
  - Codex: the first `ERROR:` (or `error:`) line on either stream. When it starts a JSON body, the following lines are joined until the text parses as JSON, and `error.message` (or `message`) is used.
  - Claude Code: the stdout JSON's `result` when `is_error` is true.
  - The message is "<Codex|Claude Code>: <text>", cut to 300 characters.
  - A timeout gives "<label> took more than 3 minutes, so it was stopped. Press Ask Again."
  - With no text to show, the old message stays.

### Page

- Under the AI `<select>`: `Model [Default (gpt-6.3-astra) ▾]` and `Effort [Default (high) ▾]`, hidden for Other AI.
- A model change rebuilds the Effort list from that model's `efforts`. A saved effort that is not in the list goes back to Default.
- `ask` sends `model` and `effort` from the current AI's pick.

## Checklist

- [x] Plan
- [x] Backend and page changes
- [x] `cargo fmt --check`, `clippy -D warnings`, app build, `node --check` on both scripts
- [x] Real run in the built app (2026-12-13):
  - Codex Default showed "Codex: The 'gpt-6.3-astra' model is not supported when using Codex with a ChatGPT account."
  - Codex `GPT-6.2-Sol` with effort Low answered, with 6 parts marked. The log shows `-m gpt-6.2-sol -c model_reasoning_effort="low"`.
  - Claude Code `Sonnet` with effort Low changed the lantern to flicker. The log shows `--model sonnet --effort low`.
  - Switching AI switches the lists and keeps each pick. Other AI shows no picker.
- [x] `git diff`: only `picture.rs`, `web/index.html` and this plan changed

## Facts (sources)

| Fact | Source |
|---|---|
| Codex CLI 0.169.0 with the default model `gpt-6.3-astra` fails with "The 'gpt-6.3-astra' model is not supported when using Codex with a ChatGPT account." `-m gpt-6.2-sol` answers. | terminal runs, 2026-12-13 |
| `~/.codex/models_cache.json` lists 13 models. Its `visibility`, `supported_reasoning_levels` and `default_reasoning_level` fields are set per model. It was written by Codex 0.177.4. | the file, `fetched_at` 2026-12-13T15:01Z |
| The API accepts reasoning efforts `none, minimal, low, medium, high, xhigh, max`. The cache also lists `ultra` and `persistent`, which CLI 0.169 cannot send. | Codex error for `model_reasoning_effort="nope"`, 2026-12-13 |
| The Codex cask is 0.169.0; 0.175.0 is available. | `brew info --cask codex` |
| Claude Code 2.1.322 has `--model <alias or full name>` (aliases fable, opus, sonnet; haiku also works) and `--effort low…max`. `--model haiku --effort low` answered on `claude-haiku-5-5`. | `claude --help`, test run |
| A wrong Claude model returns stdout JSON with `is_error: true` and `result: "There's an issue with the selected model (no-such-model)…"`, exit 1. | test run |

## KISS / DRY verdict

- KISS:
  - The model lists come from the files the tools already keep, not from a list of our own to maintain, except Claude's four aliases.
  - Two `<select>`s. No new commands.
- DRY:
  - One error collector and one argument step serve both tools.
  - The page reuses the existing chat header and `localStorage` pattern.
