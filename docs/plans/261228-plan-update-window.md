# Plan: after an update the window comes back, and macOS remembers permissions (one phase)

Status: the owner reported both on 2026-12-27: after Update the app did not pop up again ("你没有帮他再弹回出来那个应用"), and permissions are asked again and again and not remembered ("ask 了过后又 ask 又没有记起来"). They want such things done without asking first.
Finished and checked locally as 2.6.1 on 2026-12-28; released together with `261228-plan-real-movement.md` as 2.7.0. This file changes `261201-plan-update-button.md` and the signing row T6 of `261129-plan-tauri-app.md` only where it says so.

## Facts

| Fact | Source |
|---|---|
| The update to 2.6.0 did reopen the app, in the same second, but behind the other windows | macOS log of 2026-12-27, 10:21:16 |
| Tauri reopens a Mac app with `open -n -g`; `-g` means in the background | `tauri-2.12.7/src/process.rs` |
| The new app then asked to come to the front and macOS refused: "Rejecting the request for pid 4180 due to the activation count being 0" | same log, 10:21:17 |
| `/usr/bin/open <bundle>` run by the app itself brings it to the front | small test app, 2 of 2 runs |
| The test of 2026-12-01 only checked that the new process ran, not that its window was in front | `261201-plan-update-button.md` |
| With ad-hoc signing macOS knows an app only by the hash of that one build, so every new version loses its permissions: "Failed to match existing code requirement" for Microphone, Speech Recognition and Documents | macOS log of 2026-12-27; `codesign -d -r-` shows `cdhash …` |
| With a certificate of our own the rule is `identifier … and certificate leaf = …`; a second, different build passes it, an ad-hoc one fails | `codesign --verify -R`, 2026-12-28 |
| `APPLE_SIGNING_IDENTITY` replaces `signingIdentity` of `tauri.conf.json` | `tauri-cli-2.12.6/src/interface/rust.rs:1455` |
| Tauri's own `APPLE_CERTIFICATE` only accepts certificates named like Apple's | `tauri-macos-sign-2.4.3/src/keychain/identity.rs:86` |
| The Documents question comes from Codex: at `thread/start` it reads every folder in `~/.codex/skills`, and 19 of the owner's are links into Documents. `skip_host_skill_discovery` does not stop it | reads logged by `sandbox-exec`, 2026-12-27 and 28 |

## Checklist

- [x] `main.rs`: when the app starts after an update, on a Mac, it also runs `/usr/bin/open` on its own bundle.
- [x] `release.yml`: on the Mac runner, put the certificate from the secret `MAC_CERTIFICATE` (key and certificate as PEM text) into a keychain of its own and set `APPLE_SIGNING_IDENTITY`. Without the secret the build fails; it never falls back to ad-hoc by itself.
- [x] `release.yml`: the DMG must stay unsigned, as today. Tauri signs it as soon as a certificate is used, and then a new user has to allow the DMG in System Settings as well as the app (tauri issue 12288). After `tauri-action`, on the Mac runner only: `hdiutil convert <built DMG> -format UDZO -o "$RUNNER_TEMP/<name on the release>"` (GitHub turns spaces in names into dots), stop with an error if `codesign -dv` still finds a signature on the result, and replace the file on the release with `gh release upload "$GITHUB_REF_NAME" … --clobber`. Tried on 2026-12-28: `codesign --remove-signature` refuses a DMG; `hdiutil convert` gives a good DMG without a signature.
- [x] Version 2.6.1 in `src-tauri/Cargo.toml` and `Cargo.lock` (only the entry of this package).
- [x] `CLAUDE.md`: this plan in the list; the update line in "Lifecycle and file access" says that the reopened Mac app brings itself to the front with `open`; "Verify a change" and "Release" say that the release is signed with our own certificate from the secret `MAC_CERTIFICATE` and why (macOS keeps the permissions), that the DMG stays unsigned, and that local builds stay ad-hoc.
- [x] fmt, clippy with `-D warnings`, local app build.

## Local checks for 2.6.1

- Formatting, Clippy with warnings treated as errors and the local app build passed. The built app reports 2.6.1 in `Info.plist`.
- The new step converted a small ad-hoc signed DMG to an unsigned copy. The checksum passed and the contents matched byte for byte. A stand-in for `gh` checked the tag, file name `Video.Cutter_2.6.1_universal.dmg` and `--clobber`. Nothing was uploaded.
- The step stopped before upload when the copy was still signed, the signature check failed, or the build folder had zero or two DMGs.

## Tests already done by Claude

| Test | Result |
|---|---|
| Real update from a test 2.6.1 to a test 2.6.2 (own name, own folders, local update server, throwaway certificate), with VS Code in front | 2 of 2: the new window was in front less than a second after the restart |
| The signing step exactly as in `release.yml` | certificate loaded, both apps signed with it, hardened runtime and microphone entitlement kept |
| Same step without the secret | stops with an error |
| New version against the rule of the old one | accepted; ad-hoc is refused |
| `spctl` on a downloaded copy | refused in the same way as today's ad-hoc app: a first install still needs "Open Anyway" once |

## Known limits

- The update to this version asks for the permissions one last time, because the signature changes from ad-hoc to ours.
- Whether Windows brings its window to the front after an update is not tested; there is no Windows computer here.
- Codex still causes the Documents question once for people whose Codex skills are links into Documents.
- An update still does not bring back a picture, song or animation that was open. The app says so before it updates.

## KISS / DRY verdict

- KISS: six lines in `main.rs`, two steps in `release.yml`, one secret, no new crate, no money.
- DRY: reuses the `updated` state, `focus_window` and Tauri's own `APPLE_SIGNING_IDENTITY`.
