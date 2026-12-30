# Contributing to Vitral

These rules are for people and for AI agents alike. English or Spanish, both are fine.

## Kinds of change

Every pull request is **one** of these, and its title starts with that word:

| Title starts with | For |
|---|---|
| `Feature:` | Something Vitral could not do before |
| `Style:` | A new look, or a change to how something looks or moves |
| `Fix:` | Something that did not work as it should |
| `Performance:` | The same as before, with less memory, processor, graphics card or waiting |
| `Translation:` | A new language, or better texts in one we have |
| `Docs:` | README, guides, pictures |

Example: `Fix: the clock stays behind a maximised window`. Two kinds of change are two pull requests.

## Issues

1. Search the [open and closed issues](https://github.com/1iFabi/vitral/issues?q=is%3Aissue) first. If yours is there, comment on it.
2. Use the form: **Bug** for something that fails, **Idea** for anything new or better.
3. One problem or idea per issue.
4. For a bug, write the steps that make it happen. Say what you saw, and keep it apart from what you suppose.

From the command line, where the forms do not appear, write the same headings as the form in [`.github/ISSUE_TEMPLATE`](.github/ISSUE_TEMPLATE) and answer each one.

## Pull requests

1. **Start from the `dev` branch and send the pull request to `dev`**, never to `main`. The maintainer passes `dev` to `main` when it is ready, and releases come from there.
2. No issue is needed first. If there is one, name it.
3. Fill in every part of the [template](.github/pull_request_template.md). A check reads the title and the text, and says what is missing.
4. Change only what your subject needs. No reformatting (do not run `cargo fmt`: it would rewrite whole files), no renames on the way, no version bump.
5. **Say what you tested and what you did not.** "Not run on Windows" is a good answer; a test that never happened is not.
6. For anything that can be seen, add a picture or a short video, before and after.
7. It is merged when the maintainer has read it, built it and run its tests.

## Rules of the code

- **Texts:** the English text is the key. Each new one goes in `shell/crates/core/src/es.txt` and `fr.txt` as `English = translation`.
- **New optional features start switched off**, with their switch in Settings on the page where people would look for it. A keyboard shortcut also appears in Shortcuts.
- **It must work for everybody**, not only on your PC: other screens, scales, languages and wallpapers.
- **Light:** nothing keeps moving or working when nobody is looking at it. If it uses more memory, say how much.
- **Private:** no telemetry. A new connection to the internet has to be explained in the pull request.
- **Dependencies:** avoid new ones. If you need one, say why.
- **Tests:** new logic brings a small test. A test that needs a real desktop, a device or an account is marked `#[ignore = "why"]`.
- **Licence:** Vitral is GPL 3.0. Code from elsewhere needs a compatible licence and its credit in `THIRD-PARTY.md`.

## Where things are

Everything is in `shell/crates`:

| Crate | What it has |
|---|---|
| `core` | Logic and texts, without Windows |
| `shapes`, `motion` | Colours, rectangles and springs |
| `compose` | Drawing: glass, text, shadows |
| `platform` | Everything that talks to Windows |
| `shell` | The program: islands, panels, Settings, installer |

## Build and test

With [Rust](https://rustup.rs) and the MSVC tools, on Windows, in PowerShell:

```powershell
cd shell
$env:VITRAL_TEST = "1"
cargo test --locked --workspace --profile fast
cargo build --locked --profile fast
```

The program is left in `shell\target\fast\vitral-shell.exe`.

## If you use an AI agent

It is welcome, and you answer for what it sends:

- Say in the pull request that an AI helped, and with what.
- Read the change yourself before opening it.
- An agent does not open issues or pull requests, or comment on them, unless its person asked for that.
