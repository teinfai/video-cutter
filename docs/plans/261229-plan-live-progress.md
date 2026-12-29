# One check, and a live list of what the AI is doing

Status: asked for by the owner on 2026-12-29. Built together with `261229-plan-app-language.md`. One phase. Version 2.9.0.

## Goal

A new animation is checked once. While the AI works, the user sees which step it is at, what it is doing now, what it found wrong, how long it has taken and about how long it still takes. Cancel stops it at once.

## The owner's rules

- One check. It finds everything that is wrong first, lists it, corrects all of it, and then the animation comes out.
- No second check, no question to the user about one, and no switch for it in the profile.
- What is still not right after that, the user says in the chat.
- Nothing is shortened by force: no time limit, no fixed number of steps.

## Facts

| Fact | Source |
|---|---|
| One animation of the owner, GPT-6.2-Sol, High, Fast, 2026-12-29: 17 min 42 s in all. Making 11 min 42 s (14:40:11 to 14:51:53), check 5 min 51 s (to 14:57:44) | Codex's `logs_2.sqlite`; file times in the picture's folder |
| Of the making, 652 s were the AI thinking and writing in 45 steps, 35 s were tools | the same log |
| The program ran for the first time at 14:45:59. The 5 min 38 s until SCENE were a first check inside the making | the same log |
| Two sentences cause the double check: BASE "Look at yours before you answer … and fix what is wrong", and SEE | `src-tauri/src/check.txt` |
| A change asked for in the chat gets no SEE, so there the AI has to look for itself | `check.rs`, `chat` |
| The page shows "Step 2 of 3 · Making the animation · takes 10 to 30 minutes" and the time so far. The numbers 10 and 30 are fixed text | `web/index.html`, `stepName`, `makingTime` |
| The models have no `update_plan` tool, so `turn/plan/updated` never comes | four models, 2026-12-29 |
| Asked for a line STEPS with JSON in their messages, GPT-6.3-Astra, GPT-6.2-Sol, GPT-6.1-Terra and GPT-6-Luna sent a readable list every time, with the faults in it, while they worked | the same test, 23 of 23 messages |
| Lines after a mark like SCENE are already kept out of the chat, and messages already arrive while they are written | `check.rs`, `MARKS`, `visible`, `block` |
| Cancel is noticed within 0.1 s, also while a tool of Codex runs | `codex.rs`, `turn`, `recv_timeout(100 ms)` |
| Cancel during the check of a first animation throws the finished animation away | `check.rs`, `State::stop`, `Kind::Look` |

## Work

1. **One check.** `src-tauri/src/check.txt` becomes `tmp/private/film-assets/check-2.9.0.txt`. The making only makes sure that the program runs and that everything planned is there and moves. SEE is the check. The sentence that the user has chosen to wait 20 minutes goes. A ready command puts 8 enlarged moments into one picture, so that a look is one step.
2. **STEPS.** A new mark next to SCENE, WORDS and IDEAS. Each list that arrives replaces the one before it and belongs to the message being written. A list that cannot be read is ignored.
3. **The list in the chat.** The message the AI is writing shows its list: a tick for done, moving dots for now, grey for next. What it found wrong stands under "Found in the check", with a tick when it is corrected. The list stays in the message afterwards.
4. **The line under the picture.** Three stages, Look and listen, Make, Check, the present one marked; beside them what the AI is doing now, the time so far, and about how long is left. The fixed "10 to 30 minutes" goes.
5. **The time left** comes from this computer: the app keeps how long each stage took the last time with the same model, effort and speed in `<config>/VideoCutter/times.json`. Without an earlier time it shows only the time so far. When it takes longer than last time, it says "Longer than last time".
6. **Several at once.** Each card shows what its own AI is doing now; each has its own message with its own list.
7. **Cancel** ends the work at once everywhere. During the check the animation made before it stays.
8. The voice says the present step from the same list.
9. **The account.** The profile shows under Codex which ChatGPT account is connected: the email address, and the workspace when Codex names one. `account/read` gives `email` and `workspaceName`, and no name of a person; until now the app only asked whether someone is signed in. It is read together with the limits when the profile opens. It is never logged and never sent anywhere.

## Checklist

- [x] The same picture, song, model, effort and speed before and after: whole time, number of steps, number of checks (one). Measured with GPT-6.2-Sol, High, Fast: 17 min 42 s before, 10 min 35 s after (look 17 s, make 4 min 45 s, check 5 min 28 s); six faults listed, then fixed.
- [x] The new film is as good as the old one, looked at closely, 1/8 s apart.
- [x] The list moves while the AI works, in English and in Chinese; faults are listed before the first one is corrected.
- [x] First run: no time left shown. Second run: a time left that goes down.
- [x] Cancel in each stage: stopped within one second, nothing left running; during the check the animation stays.
- [x] The profile shows the email of the connected account; the log holds none.
- [x] Several at once: separate lists, not mixed.
- [x] Nothing cut off or covered at 960, 1240 and 1920 wide.

## Verdict

- KISS: one check less, one more mark, one small file with times.
- DRY: the list uses the way SCENE, WORDS and IDEAS already work.
- Risk: a correction made in the only check is not looked at again. The user can say so in the chat.
