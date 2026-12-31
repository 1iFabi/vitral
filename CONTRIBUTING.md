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

**Looking for something to do?** The [open ideas](https://github.com/1iFabi/vitral/issues?q=is%3Aissue%20is%3Aopen%20label%3Afeature%2Cstyle%20no%3Aassignee) are free for anyone, unless somebody has said there that they take it. Say so before you start.

The maintainer puts the labels: one for the kind (`feature`, `style`, `bug`, `performance`, `translation`, `documentation`) and, on ideas, one for how much it is wanted (`priority: high`, `medium` or `low`).

## Your first pull request

**Something small** (a fix, a text, a translation): go straight to the pull request. **Something big, or a new look:** open an Idea first and ask. You do not have to, but it saves you from building something that does not fit Vitral.

You need Windows 11, [Git](https://git-scm.com), [Rust](https://rustup.rs) with the MSVC tools, and the [GitHub CLI](https://cli.github.com), signed in with `gh auth login`. The commands are for PowerShell.

**1. Get your copy**, from the `dev` branch:

```powershell
gh repo fork 1iFabi/vitral --clone
cd vitral
git fetch upstream
git switch -c my-change --no-track upstream/dev
```

Without the GitHub CLI: press *Fork* on the page, untick *Copy the main branch only*, clone your fork and run `git switch -c my-change --no-track origin/dev`.

**2. Make the change.** Only what your subject needs: no reformatting (do not run `cargo fmt`, it would rewrite whole files), no renames on the way, no version bump.

**3. Test and build it:**

```powershell
cd shell
cargo test --locked --workspace --profile fast
cargo build --locked --profile fast
```

**4. Look at it running**, without touching the Vitral you use:

```powershell
.\target\fast\vitral-shell.exe --home "$env:TEMP\vitral-dev" --try
```

It opens beside your taskbar, with settings of its own in that folder. To close it:

```powershell
.\target\fast\vitral-shell.exe --home "$env:TEMP\vitral-dev" --quit
```

- Always write `--home`. Without it, the program may open the installer and close the Vitral you have running.
- `--try` takes no keys and leaves the taskbar alone. To test shortcuts, Alt+Tab or the taskbar, quit your own Vitral and run it with `--home` but without `--try`. Your taskbar comes back when you close it.

**5. Send it to `dev`**, never to `main`:

```powershell
git add <the files you changed>
git commit -m "Fix: the clock stays behind a maximised window"
git push -u origin my-change
gh pr create --repo 1iFabi/vitral --base dev --web
```

The page opens with the [template](.github/pull_request_template.md) in it:

- **Say what you tested and what you did not.** "Not run on Windows" is a good answer; a test that never happened is not.
- If it can be seen, add a picture or a short video, before and after.
- If there is an issue, name it. None is needed.
- Not finished, but you want an opinion? Open it as a draft.

## What happens next

1. The maintainer reads it, builds it and runs its tests.
2. If something has to change, you are told in the pull request. Push to the same branch and it is updated by itself.
3. It may be declined, even when it is well made, if it does not fit Vitral. You are told why.
4. Once in `dev`, it goes out with the next version. Your commits keep your name, and it is added to the contributors in the README.

## Rules of the code

- **Texts:** the English text is the key. Each new one goes in `shell/crates/core/src/es.txt` and `fr.txt` as `English = translation`. If you do not know one of the languages, repeat the English there (`English = English`) and say so in the pull request.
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

## Security

If you find a hole that could harm the people who use Vitral, do not open an issue: [report it in private](https://github.com/1iFabi/vitral/security/advisories/new).

## If you use an AI agent

It is welcome, and you answer for what it sends: read the change yourself before opening it. An agent does not open issues or pull requests, or comment on them, unless its person asked for that.
