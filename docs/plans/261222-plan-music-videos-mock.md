# Plan: a clickable mock for making and publishing a batch of music videos

## Goal

The owner's words (2026-12-22, by voice): read the handoff, see whether Video Cutter already does what that session did, and if not, change the mock so it is easy to read and easy to use. The mock is for trying the interaction. All data in it is fake.

This plan covers the mock only. The app does not change until the owner approves the mock.

## Facts

| Fact | Source |
|---|---|
| The session made 9 videos, each one song plus one moving picture, then thumbnails, words, a schedule and uploads. | `~/Downloads/video-cutter-handoff.md` §1 |
| The app has the moves, the loop and the join. It has no swing, slide, snow, BPM, movement check, thumbnail, words, schedule or upload. | handoff §12; `src-tauri/src/picture.rs` |
| Design B2 handles one picture and one song at a time and relies on an AI chat. | `tmp/private/video-cutter-design-b2.html` |
| No AI calls while it runs. The owner marks the moving parts. | handoff, Goal and §5.5 |
| At least 15% of the picture must change over half a second. The camera never moves. Animals never bend. | handoff §2 and §5.6 |
| Uploads start together, as private videos with a publish time. The playlist is made first. Local files are deleted only after YouTube confirms them (and, since Round 8, only if the user ticked it). | handoff §2, §10.2 and §11 |
| YouTube can refuse an upload with `uploadLimitExceeded`. The file is kept and retried later. | handoff §10.3 |

## Design: 4 steps, one batch

Two tabs stay: **Make Music Videos** (replaces Animate a Picture) and **Cut a YouTube Video** (unchanged). Make Music Videos has 4 steps across the top. Each step has one main button at the bottom right. The user can jump between steps at any time. A video with a problem never blocks the others.

1. **Songs & Pictures.** Drop everything at once. Songs and pictures are paired in order, and the user can change a pairing.
2. **Movement.** The picture moves live. The user drags a box around a part and picks how it moves. A meter says whether there is enough movement.
3. **Thumbnail & Words.** The user picks a use and types a scene. The thumbnail, title, description and tags fill in by themselves, with checks.
4. **Publish.** Choose a start time and a gap. One button makes and uploads everything.

## KISS / DRY verdict

- One new standalone HTML file with plain JavaScript. It reuses Design B2's window, colours and type, and none of its backend code.
- The Cut tab does not change, so the mock links to Design B2 for it.
- One list of videos drives all 4 steps.

## Checklist

- [x] `tmp/private/video-cutter-design-c.html` works from `file://` with no network.
- [x] All 4 steps work with fake data, from adding files to every video scheduled.
- [x] The Simulate menu shows the problem cases.
- [x] Checked in a browser at 1728x761 and 1280x720 with no console errors.
- [ ] The owner tries it and decides on the open questions in handoff §13.

## Round 2: Movement again, 3 designs

The owner tried Design C on 2026-12-22. The 4 steps are right. The Movement step is wrong: users don't know which part should move, so they can't be asked to draw boxes and pick moves. The owner wants a chat box with a general AI, to tell it what should move. Choosing among the moving parts is right and stays. The owner wants 3 designs to pick from.

This replaces the "No AI calls" fact above for the Movement step only. Thumbnails, words, schedule and upload still use fixed code.

- The AI looks at every picture by itself first and makes it move. The user never starts from nothing.
- The user changes it in plain words, in English or Chinese, or by clicking a thing in the picture.
- Gone: drawing boxes, the grid of 9 moves, the Amount slider, the percentage meter and the clean picture button.

| Design | Idea |
|---|---|
| 1 | Chat beside the picture, like ChatGPT |
| 2 | Three moving versions to pick from, with a chat box below |
| 3 | The picture fills the window, with labels on the things that move and a chat bar on top of it |

- [x] `tmp/private/video-cutter-design-d.html` has all 3, with a switch between them that keeps the same videos and chat.
- [x] The owner picks one: Design 1.

## Round 3: a shorter flow

The owner's words (2026-12-22, by voice): the whole flow must be smooth, as short as possible, not complicated. KISS. No unit tests and no code comments.

4 steps become 3. From files to upload takes 5 clicks: Choose Files, Add, Next, Next, Upload.

1. **Add.** Choose songs and pictures. They pair up by themselves.
2. **Check.** The AI has already made the movement, thumbnail, title, description and tags. The user looks, and changes anything in one chat box.
3. **Publish.** Pick the start time and the gap, then press Upload. No second confirmation, because the page already shows everything.

The 3 designs differ only in how Check looks. Add and Publish are shared.

- [x] Same file, `tmp/private/video-cutter-design-d.html`: 3 steps, 3 designs of Check.
- [x] The owner picks one: Design 1.

## Round 4: one video at a time

The owner's words (2026-12-22, by voice): "Each time I pick only one picture and one song. Don't let the user pick this many, because we do them one by one."

This replaces the batch in the rounds above. No video lists, no pairing, no time between videos, no ordering.

1. **Add.** One picture and one song.
2. **Check.** As in Round 3, for this one video.
3. **Publish.** One publish time, then Upload. Afterwards: Make Another Video.

- [x] Same file, `tmp/private/video-cutter-design-d.html`: the whole flow with one video, in Design 1.
- [x] The owner picked Design 1 (chat beside the picture) on 2026-12-22. Designs 2 and 3 are removed.
## Round 5: one button for the whole picture

The owner's words (2026-12-22, by voice): "Add one more option. Users may not know how to pick which part should move. Picking parts is good. The other option is to press one button and the AI makes the whole picture move again."

- Check gets one button on the picture, **Animate Everything**. The AI turns on every part and adds a slow camera move over the whole picture. Nothing needs to be picked.
- After the first press it reads **Animate Again**.
- Every result is unique. The mock remembers the results made so far while the window is open, for all pictures, and never repeats one. There is no list to look at, because the owner asked for only one button.
- Picking single parts and the chat stay as they are. Asking for it in the chat does the same thing, and Undo works.
- KISS: the whole picture is one more entry in the list of parts, so on, off, More, Less and Undo need no new code.

- [x] Same file, `tmp/private/video-cutter-design-d.html`: the button, the chat words for it, and Undo.

## Round 6: talk to the chat

The owner's words (2026-12-22): "Remember that my chat box can also be used by voice, the way I am talking with you now. Codex desktop and Claude can both do it."

- The chat box gets a microphone button. Press it and a voice conversation starts: the user talks, their words appear in the chat, the AI makes the change and answers aloud, then listens again. **End** stops it.
- Typing stays as it is. Voice and typing share one chat and one set of commands.
- In the mock the listening is fake: it shows a sentence to say, then "hears" that sentence. The answers are spoken with a voice already on the Mac. Nothing is recorded or sent.
- For the real app later: choose how speech becomes text on Mac and Windows, and ask for microphone permission. Not decided.

- [x] Same file: the microphone button and the voice conversation. Also "把整张图变成动态" and similar sentences do the same as Animate Everything.

## Round 7: pictures suggested from the song

The owner's words (2026-12-22): "The user may have a song but feel their picture is not good enough. The AI should suggest pictures based on the music, so it has to read the music first. The user may also give a reference picture, mainly for the style and direction, and then the AI makes a new picture and direction from it."

- The owner simplified it the same day, by voice: "Keep the flow simple. Once the music is added, the left side just gets one more button, Suggest Picture."
- The Picture box always shows two buttons, **Choose…** and **Suggest Picture**. No list, no extra page.
- Corrected after the owner tried it (2026-12-22): Suggest Picture was hidden until a song was in, and the box said "Drop a picture here". "I have no picture, how do I drop one?" Without a song, Suggest Picture now asks for the song and then carries on by itself.
- Press it: the AI listens to the song, draws one picture and puts it straight into the Picture box, with one short line saying why it fits.
- Not happy: press it again (**Suggest Again**). A picture already shown never comes back.
- Reference: a picture the user already put in the box is the reference. The new one follows its style and direction. No separate button.
- Then Next, as always.
- In the mock: 6 new pictures drawn once by Codex, shown for both AIs, one at a time. The listening and the drawing time are fake.
- For the real app later, not decided: how the AI reads the music. Codex and Claude Code cannot listen to a song, so the app must measure it (tempo, loudness, tone) or use another service.
- Decided by the owner (2026-12-22, by voice, replacing "always Codex"): the agent the user connected also draws the pictures. Codex user: Codex draws. Claude user: Claude draws. The request goes straight to that AI.
- Known limit: Claude Code has no picture generator. It can only draw with code (SVG), so its pictures are simple flat drawings, not the cozy painted look. To check with a real sample before building.

- [x] `tmp/private/mock-assets/c/n1.jpg` to `n6.jpg`: 6 new pictures.
- [x] Same file, `tmp/private/video-cutter-design-d.html`: Suggest Picture, Suggest Again and the reference.

- [x] Same file: Suggest Picture is there from the start, and the box no longer says to drop a picture.
### Two ways to suggest

The owner's words (2026-12-22): "Add suggest by AI, or suggest with reference photo." This replaces Suggest Picture, Suggest Again and the automatic reference above.

- The Picture box always has the same 3 buttons: **Choose…** (Change… once filled), **Suggest by AI**, **Suggest with Reference…**.
- Suggest by AI uses only the song. Press it again for another picture.
- Suggest with Reference… asks for one photo, then draws in its style and direction. The photo used last time, or the user's own picture in the box, is already selected.
- Either one asks for the song if there is none. No picture comes back twice.

- [x] Same file: the 3 buttons and the reference sheet.
- Corrected after the owner tried it (2026-12-22): "I already chose the song, why do I have to choose again?" The reference photos had the same names as the songs and sat in the same kind of list. Photos now show as big pictures, are named after what is in them, and the window names the song that is already chosen.
- [x] Same file: photo windows that cannot be mistaken for the song window.
## Round 8: signing in and publishing, thought through

The owner's words (2026-12-22, by voice):
- "At Publish, do you let me choose upload to YouTube or save to Mac only?" "Not obvious." "Not two big cards. Just don't put the choice under More."
- "What is Keep the file for?" "Let the user choose to delete the file. Only if they tick it, delete the local file. By default it must not delete."
- "Do you let the user connect their YouTube account first? How else do you know which YouTube? Do you let them choose which playlists? Several can be chosen. Where do you upload to?"
- "At the very start, if you detect that the user has not connected YouTube, pop up a dialog that reminds them to connect, and load their channel information then. Later they can pick the playlist." (Read from a voice transcript with one unclear word.)
- "Best to have a profile button at the top right. The user presses it and sees what is in their profile: whether YouTube is connected, and if it is, a Sync button beside it. One YouTube has multiple channels, so one press on Sync syncs everything in all the channels."
- "What if they don't want that function and don't want to log in to YouTube? But they must log in to the AI, and only then can they use the program. And they don't need to log in at all to cut a YouTube video. Think about how it should work."

What was wrong: the mock pretended a channel was already connected, the playlist was a text field, and all of it was hidden under More.

### Who has to sign in to what

| The user wants to | AI | YouTube |
|---|---|---|
| Cut a YouTube video | No | No |
| Make a music video, save it to the Mac | **Yes** | No |
| Make a music video, upload it | **Yes** | **Yes** |

So nothing blocks the whole app. The sign-in belongs to **Make Music Videos** only.

### At the start

- **Cut a YouTube Video** always works at once. No sign-in, no reminder.
- **Make Music Videos** checks first. Not ready: instead of Add, it shows one page, **Get Ready to Make Music Videos**, with two rows:
  1. **AI** · Needed. "It finds what can move, chats with you and draws pictures." **Codex** and **Claude**, each with **Connect**. One is enough.
  2. **YouTube** · Only for uploading. "Loads your channels and playlists, so later you only pick." **Connect…**, and after the first channel **Connect Another Channel…**.
- One green button, **Start**. It works as soon as an AI is connected, with or without YouTube.
- It is a page in that tab, not a dialog over the app, so Cut a YouTube Video stays one click away and nobody needs a Not Now button. It still comes up by itself, as the owner asked.
- An AI already signed in on this computer is found by the app and shows a check mark. That user has nothing to do for it.
- After the first Start the page never comes back while the AI is connected. Someone who skipped YouTube is not asked again; Connect is in Profile and in Publish.
- The app opens on the tab used last.
- Signed out of the AI later: the page comes back with the AI row only. The picture, song and changes are kept, and Start returns to the same step.
- Not in the mock, for the real app: an AI that is not installed says "Not on this computer" with **Get Codex…** or **Get Claude Code…**, which opens its download page. The app notices by itself when it is there.

### Profile, top right

- A round button at the top right of the window, there on every page. It shows the current channel's picture, or a plain person while nothing is connected.
- Pressed, a small panel opens under it with two parts:
  - **AI**: Codex and Claude. The one in use has a check mark; press the other to switch, or **Connect** if it is not signed in. No sign-out here, because it would also sign the user out of Codex or Claude everywhere else on the computer.
  - **YouTube**, not connected: "Only for uploading" and **Connect YouTube…**. Connected: **Sync** beside it, "Synced just now" below, then every connected channel with its picture, name and number of playlists, each with **Disconnect**. Last, **Connect Another Channel…**.
- One press on **Sync** reloads all channels at once: names, pictures and playlists, new and deleted ones. Ticked playlists stay ticked if they still exist.
- The app also syncs by itself when it opens, so Sync is only for a change made in YouTube a moment ago.

### The page

One column beside the thumbnail, top to bottom. **More is gone.**

1. Title.
2. A full-width switch: **Upload to YouTube** | **Save to This Mac Only**.
3. Below it, only what the choice needs:

| State | What the user sees | Main button |
|---|---|---|
| Save | "Goes to Downloads. About 11.1 GB." No YouTube, no sign-in. | Save |
| Upload, YouTube not connected | One green button **Connect YouTube…** and "Sign in once. The app remembers it." Nothing else yet, because playlists belong to a channel. | Upload, disabled |
| Upload, connected | **Channel**, **Playlists**, **Publish time**, the unticked box **Delete from This Mac After Upload**, one line on the file, one quiet line with the YouTube settings | Upload |

### Which YouTube

- Connect YouTube… opens Google's page in the browser. The user signs in there and picks the channel. The app never sees the password.
- Back in the app, Channel shows the picture and name of that channel, so it is clear where the video goes.
- Google asks for one channel per sign-in, so someone with 3 channels picks each of them once. After that one Sync covers all of them. The Channel menu in Publish lists every connected channel, plus **Connect Another Channel…**. Disconnect is only in Profile.
- Connecting is needed only once. It stays for the next video and the next time the app opens.

### Which playlists

- **Playlists** opens a list of the playlists on that channel, each with a tick box. Any number, or none. The list is already loaded.
- One field at the bottom: type a name to make a new playlist. It is made when the upload starts, before the video, and its ID is used, never its name (handoff §10.2).
- Ticks are remembered per channel, so the next video of the same series needs no clicks. Changing the channel changes the list.
- The description links to the first ticked playlist and names the connected channel. With none, those lines are left out. Text the user edited by hand is not touched.

### The file

- Never deleted by default. Only when ticked, and only after YouTube confirms the video. A failed or stopped upload never deletes. The box starts unticked for every video. This replaces the handoff's automatic delete.

### While it runs and after

- "Uploading 34% to Cozy Paws Jazz", then "Scheduled for Wed 23 Dec, 4:00 AM" and "On Cozy Paws Jazz, in Cozy Jazz and Rainy Nights."
- Then "The file is on this Mac." with Show in Finder, or "11.1 GB freed on this Mac."

### Facts

| Fact | Source |
|---|---|
| Both AIs can tell the app whether the user is signed in, and can open the sign-in page in the browser: `codex login status` and `codex login`, `claude auth status` and `claude auth login`. | Run on this Mac, 2026-12-22: codex-cli 0.177.4, Claude Code 2.1.322 |
| The app already finds out whether each AI is installed. | `find_ai` in `src-tauri/src/picture.rs` |
| Adding a video to a playlist is one `playlistItems.insert` call per playlist, 50 units each. Listing costs 1. The daily default is 10,000 units, so several playlists per video are fine. | https://developers.google.com/youtube/v3/determine_quota_cost |
| Sign-in for a desktop app opens the browser and comes back to `127.0.0.1`. | https://developers.google.com/identity/protocols/oauth2/native-app and handoff §10.1 |
| One sign-in answers for one channel; `mine=true` returns only that one. From a developer forum, not from Google's documentation. Test with a real account that has 2 channels. | https://discuss.google.dev/t/google-oauth-returns-the-wrong-youtube-channel-despite-correct-default-channel-settings/421106 |
| A publish time needs the video to be private and never published before. | https://developers.google.com/youtube/v3/docs/videos |
| Google's revision history says uploads from unverified projects are no longer locked to private (2 November 2026). Other Google pages still say the opposite. Test with one real upload. | https://developers.google.com/youtube/v3/revision_history |

KISS/DRY: the file sheet, buttons, switch and menus already exist and are reused. More, the playlist text field and the "keep" setting are deleted. One new page, seen once. No new step.

- [x] Same file, `tmp/private/video-cutter-design-d.html`: the Get Ready page, Profile and the Publish page above, with fake channels and playlists. Google's page is a fake sheet that says so.

## Round 9: a small connect sheet, not a full page

The owner's words (2026-12-22): "You can't force the user to connect like this. If the user has not connected, make Cut a YouTube Video the active tab. When the user presses Make Music Videos, pop up that these 3 things need connecting, and it does not need to be full screen. Get a UX designer to solve this."

Designed by a separate UX designer agent and checked against the owner's rules. It replaces "At the start" and the channel dialog of Round 8.

- **Opening tab**: the tab used last. The first time, or with no AI connected: Cut a YouTube Video. YouTube never affects this.
- **Pressing Make Music Videos**: with an AI connected, straight in. Without one, a sheet of about 460 x 320 px comes down under the tabs. The tabs stay visible and Cut stays the active tab until **Continue**. **Not Now** or Escape closes it and the user is still on Cut.
- **The sheet**: "Connect an AI to Make Music Videos". Codex and Claude, tagged "One is enough". A line. YouTube, tagged "Optional", "Only for uploading. You can do this later."
- **Green**: the two AI Connect buttons, then only Continue once one AI is connected. It waits for Continue and does not jump ahead, because the user may want YouTube next.
- **Channel**: chosen on Google's page, so the app has no channel dialog. The YouTube row waits, then shows the channel. The same row is used in Profile and Publish.
- **Signed out of the AI in the middle of work**: the same sheet over the current step, "Your picture, song and changes are kept."
- **The Cut tab** in the mock now shows the real form with fake data, because it is the first thing the user sees.

| Person | Clicks before they can work |
|---|---|
| Only cuts videos | 0 |
| First music video, no YouTube | 3 (tab, Connect, Continue) |
| AI already signed in on this computer | 1 (tab) |
| Everything connected, next day | 0 or 1 |

KISS/DRY: the full page, its two flags and the channel dialog are deleted. The sheet and the row already exist.

- [x] Same file: the connect sheet, the opening tab and the Cut form.

## Round 10: both AIs connected

The owner's words (2026-12-22): "If the user connected Codex and Claude, the one they chose first becomes the primary choice. Use that first until its quota is used up, then automatically switch to the next AI. The user can also swap primary and secondary. This must be added."

- The AI connected first is **Primary**, the other is **Secondary**. The app remembers the order.
- Both were already signed in on the computer, so there is no first: Codex is Primary, because it can draw real pictures and Claude Code cannot. The user can swap.
- **Swap**: the Secondary row has one button, **Make Primary**. It is in Profile and in the connect sheet. Allowed at any time except while the AI is working. Nothing the user made is lost.
- **Limit reached**: the app goes on with the Secondary by itself and finishes the same request, so the user does not repeat anything. One line says so: "Codex reached its limit. Claude is continuing." Primary stays Primary.
- **Back to Primary**: tried again with the next video and when the app opens again.
- **Both at their limit**: "Codex and Claude have both reached their limits. Your work is kept." and **Try Again**.
- **Only one connected and at its limit**: "Codex reached its limit. Connect Claude to go on, or try again later." with **Connect Claude** and **Try Again**.
- The Chat title shows which AI is working now. Pressing it opens Profile.
- Only a used-up limit switches by itself. Any other error is shown as it is.

To check before building the real app: what exactly `codex` and `claude` answer when the limit is used up, so that the app switches only then. And the drawing: after a switch to Claude, a suggested picture is a simple code drawing, not a painted one (Round 7).

KISS/DRY: one ordered list replaces the "last connected" rule and the Use button. The same rows are used in the sheet and in Profile.

- [x] Same file: Primary and Secondary, Make Primary, and the automatic switch.

## Round 11: the Update button is back

The owner's words (2026-12-22, by voice): "You keep changing things. Where did my update go? Where is the button to update this version? It disappeared."

- The real app still has it (`web/index.html`, `card-head`; `docs/plans/261201-plan-update-button.md`). Only the mock left it out, because the header went when the tabs moved to the top.
- It gets a fixed place on both tabs: the left end of the tab row, across from Profile.
- **No new version**: the version number and **Check for Updates**.
- **New version**: "Version 2.4.0 is available." and a green **Update** button. Nobody has to look for it.
- **Pressed**: the progress is shown in the same place, then the app reopens and says "Updated to version 2.4.0."
- With a video being made or a picture and song chosen, it asks first, like the real app: Later or Update Now.
- Connected AIs, channels and ticks stay after the update.

KISS/DRY: the same states and words as the real app. No new page.

- [x] Same file: version, Check for Updates and Update at the left end of the tab row.
- Corrected after the owner saw it (2026-12-22, by voice): "No, it's ugly. Move it inside Profile." The left end of the tab row is empty again. Version, Check for Updates, Update and its progress are the last part of the Profile panel. A small green dot on the Profile button says that a new version is waiting.
- [x] Same file: Update inside Profile, with the dot.

The 7 parts still missing are in `261222-plan-mock-missing-parts.md`.

- [ ] The owner tries the final mock and says whether to build it in the app.
