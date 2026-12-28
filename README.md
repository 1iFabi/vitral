<div align="center">

<img src="docs/vitral-logo.png" width="104" alt="Vitral app logo">

# Vitral

### A liquid glass desktop for Windows 11, written in Rust.

Floating islands instead of the taskbar, a dock that grows under the pointer,<br>
and panels that open out of the glass. Fast, light, native: no Electron, no browser engine, no account.

<p>
  <a href="#why-rust"><img alt="Written in Rust" src="https://img.shields.io/badge/WRITTEN%20IN-RUST-8AB4FF?style=for-the-badge&logo=rust&logoColor=white&labelColor=0B1B3A"></a>
  <img alt="Windows 11" src="https://img.shields.io/badge/WINDOWS-11-8AB4FF?style=for-the-badge&labelColor=0B1B3A">
  <a href="#memory"><img alt="77 MB in use at rest" src="https://img.shields.io/badge/AT%20REST-77%20MB-8AB4FF?style=for-the-badge&labelColor=0B1B3A"></a>
  <a href="LICENSE"><img alt="Licence GPL 3.0" src="https://img.shields.io/badge/LICENCE-GPL%203.0-8AB4FF?style=for-the-badge&labelColor=0B1B3A"></a>
</p>

**[Why Rust](#why-rust)** &nbsp;·&nbsp;
**[Tour](#tour)** &nbsp;·&nbsp;
**[Install](#install)** &nbsp;·&nbsp;
**[Keys](#keys)** &nbsp;·&nbsp;
**[Memory](#memory)** &nbsp;·&nbsp;
**[Privacy](#privacy)** &nbsp;·&nbsp;
**[Lock screen](#lock-screen)** &nbsp;·&nbsp;
**[Credits](#credits)**

<img src="docs/hero.webp" width="100%" alt="The music island opens, a message arrives, and the search finds an app">

</div>

## Why Rust

A bar is open all day, so what it costs matters as much as how it looks. The whole shell is Rust: the bar, the dock, every panel, the search and the installer.

| | |
|---|---|
| **One file** | About 6 MB, installer included. No runtime to download, nothing else to install. |
| **Light** | [77 MB in use at rest](#memory), against 140 MB for Windows' own taskbar, Start and search. |
| **Fast** | A search through 167,000 files answers in 5 to 20 ms. |
| **Nothing in between** | Rust talks straight to Windows and the graphics card. Many desktop tools carry a whole browser to draw a bar. |

Rust compiles to native code, has no garbage collector to stop for, and catches whole families of memory errors before the program ever runs. That is why [the Linux kernel](https://www.kernel.org/doc/html/latest/rust/index.html) takes it in and [Microsoft](https://msrc.microsoft.com/blog/2019/07/why-rust-for-safe-systems-programming/) argues for it in systems code. A desktop deserves the same.

## Tour

<table>
<tr>
<td width="50%" valign="top"><img src="docs/music.webp" width="100%" alt="Next song, lyrics, mixer and heard songs in the music panel"><br><b>Music</b><br>The queue, the lyrics, a volume for every app and what you have heard, all in one island. Click a heard song and Spotify plays it again.</td>
<td width="50%" valign="top"><img src="docs/search.webp" width="100%" alt="Typing finds an app, another app, and solves a sum"><br><b>Search</b><br>Press <kbd>Win</kbd> and type: apps, files, settings, sums, the web. <a href="#file-search">Your files</a> appear as you type, by any part of their name.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/notes.webp" width="100%" alt="Notifications from Orca, WhatsApp and Discord"><br><b>Notifications</b><br>They arrive in the middle island with the face of who wrote. The bell keeps them until you clear them.</td>
<td width="50%" valign="top"><img src="docs/islands.webp" width="100%" alt="The processor island is dragged beside the clock"><br><b>Movable islands</b><br>Drag any island along the bar. Guides show the free space and the symmetric spot.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/wide.webp" width="100%" alt="A window is maximised and the islands move next to the dock"><br><b>Room for your windows</b><br>Maximise one and it gets the whole screen. Music, clock and system icons shrink and settle beside the dock.</td>
<td width="50%" valign="top"><img src="docs/lock.webp" width="100%" alt="The padlock gives way to the clock, then the four cards open and the colour follows the song"><br><b>Lock screen <sup>optional</sup></b><br>The time and the line being sung. Four icons open music, weather, notifications and power. <a href="#lock-screen">Installed apart</a>.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/dock.webp" width="100%" alt="Previews of open windows, then the icons grow as the pointer passes"><br><b>Dock</b><br>Icons grow under the pointer, and open windows show a live preview.</td>
<td width="50%" valign="top"><img src="docs/desk.webp" width="100%" alt="Submenus open as the pointer passes"><br><b>Right click</b><br>The desktop menu in the same glass, with Task Manager and a terminal. The original is one click away.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/tray.webp" width="100%" alt="An icon is dragged from the panel to the bar"><br><b>Background apps</b><br>They wait behind the arrow. Drag one out to keep it on the bar, right click to take it off.</td>
<td width="50%" valign="top"><img src="docs/settings.webp" width="100%" alt="Pages of the settings, then the window is moved"><br><b>Settings</b><br>Colours, glass, bar and shortcuts, each change visible at once. In English and Spanish.</td>
</tr>
</table>

<sub>The clips show the real program, sped up. The songs and messages in them are examples, and the wallpaper, also on the cover of the installer, is not our work.</sub>

## Install

Download **vitral-shell.exe** from the [latest release](https://github.com/1iFabi/vitral/releases/latest) and open it. It goes step by step, one question at a time: what each piece is, what it changes and whether it is for you. No need to know about computers. In a hurry, go straight to the summary. At the end it shows what to try first, and the tour can be opened again under *Settings > About*.

<img src="docs/setup.webp" width="100%" alt="Two pages of the installer: whether to use Vitral's bar, and which kind of glass, each with pictures and an explanation">

**Nothing is installed until you press Install.** *Try without installing* leaves the bar there until you quit it, and the cross at the top closes everything. No administrator rights needed, and every piece can be switched later in the settings.

**Your taskbar always comes back.** Quit under *Settings > About* and it returns at once. If Vitral ever ends badly, a small guard process restores it. Uninstall it like any other app.

> [!WARNING]
> **Microsoft Defender may block Vitral.** It has flagged builds of it as `Trojan:Win32/Bearfoos.A!ml`, a name given by its automatic detection. We believe it is a mistake: the program is new and not signed, and all its code is here to read.
>
> **Leave Defender on.** If it blocks Vitral, you can allow that one item:
> 1. Check that your file is the one published here: `Get-FileHash .\vitral-shell.exe` in PowerShell must give the SHA-256 of the [release](https://github.com/1iFabi/vitral/releases/latest). If it does not, delete it.
> 2. Open *Windows Security > Virus & threat protection > Protection history*, choose the entry for `vitral-shell.exe`, then *Actions > Allow* (or *Restore*).
> 3. Open Vitral again.
>
> Not sure? Wait for Microsoft's answer, or build it yourself from the source below.

<details>
<summary>Build it yourself</summary>

With [Rust](https://rustup.rs) and the MSVC tools installed:

```powershell
git clone https://github.com/1iFabi/vitral
cd vitral\shell
cargo test --workspace
cargo build --release
.\target\release\vitral-shell.exe --setup
```

</details>

<details>
<summary>Starting with Windows, limits and the older version</summary>

- To have it there after signing in, say so in the installer, or turn on *Start with Windows* under *Settings > General*.
- From a terminal, `--install` installs without asking and `--try` only tries it.
- Tried on one PC with Windows 11 and two screens. It steps aside for full-screen games.
- Vitral draws over Windows instead of changing its files. A Windows update can still change something it relies on.
- The version on Seelen UI (1.0 to 1.3) is a different program: uninstall it before this one. It stays under [Releases](https://github.com/1iFabi/vitral/releases), its source in the [v1.3.0 tag](https://github.com/1iFabi/vitral/tree/v1.3.0).

</details>

## Keys

| Keys | | Keys | |
|---|---|---|---|
| <kbd>Win</kbd> | Search | <kbd>Win</kbd> + <kbd>1</kbd>…<kbd>9</kbd> | That app on the dock |
| <kbd>Win</kbd> + <kbd>A</kbd> | Quick settings | <kbd>Win</kbd> + <kbd>Shift</kbd> + <kbd>1</kbd>…<kbd>9</kbd> | New window of that app |
| <kbd>Win</kbd> + <kbd>B</kbd> | Background apps | <kbd>Alt</kbd> + <kbd>Tab</kbd> | Switch windows, type to filter |
| <kbd>Win</kbd> + <kbd>V</kbd> | What you copied (off until you allow it) | <kbd>Ctrl</kbd> + <kbd>Enter</kbd> | Open a result as administrator |

The Windows ones can be handed back under *Settings > Shortcuts*.

## File search

Vitral keeps its own list of the names on the disks inside your PC, so it also finds files in folders that Windows does not index. Words may be in any order, without accents, and one may be the name of the folder: `vitral readme`.

On one PC with 167,000 files and folders it is ready about 7 seconds after starting, answers in 5 to 20 ms and takes about 6 MB. New files appear within a few seconds.

It looks at names, not at what is written inside. It leaves out Windows, installed programs, hidden folders and those that tools make for themselves, like `node_modules`. The list stays in memory: it is never saved or sent. Switch it off under *Settings > Search*.

If you use [Arke](https://github.com/Koimsurai/Arke) for your folders, Vitral keeps no list of its own and asks Arke instead, whose filters work too: `report ext:pdf`. *Show in folder* opens there as well.

## AI limits

An island shows how much is left of your Claude, Codex and other plans, and when it comes back. Choose where the numbers come from under *Settings > AI limits*: **Orca**, **T3 Code**, Claude Code, Codex, or a file of your own. They are read from what those programs keep on your PC; Vitral never asks for your account.

## Memory

At rest on the same PC, adding up every process of each:

| | In use | Reserved |
|---|---|---|
| **Vitral** | **77 MB** | **177 MB** |
| Windows' own taskbar, Start, search and quick panels | 140 MB | 1032 MB |

This compares what each one needs, not what you save: Windows keeps its own parts loaded, so Vitral comes on top.

<details>
<summary>How this was measured, and what it does not mean</summary>

- **In use** is the private working set, the number Task Manager shows. **Reserved** is private bytes, all that a program has asked for, in RAM or not.
- At rest: nothing open or clicked, about two minutes after starting. Four readings, 26 December 2026. With its panels open and music playing Vitral needs more.
- The Windows row, in use and reserved: `explorer.exe` 89 and 426 MB (it also draws the desktop and the folder windows), `SearchHost` with its WebView2 processes 32 and 328 MB, `StartMenuExperienceHost` 17 and 145 MB, `ShellHost` 2 and 50 MB, `ShellExperienceHost` 0 and 83 MB. They were idle behind Vitral, which favours them.
- **Vitral does not free that memory.** Windows keeps those programs loaded, so Vitral comes on top. The table compares what each one needs, not what you save.
- Measured before the file search was added, which takes about 6 MB more.
- Another PC will give other numbers.

</details>

## Privacy

**Your notifications stay on your PC**, and there is no tracking. The one thing that goes online by default is the artist and title of a song, sent to [lrclib.net](https://lrclib.net) to find its lyrics, and you can switch that off. Weather (open-meteo.com), your public GitHub activity, calendars, Spotify's queue and the check for new versions connect only if you turn them on. The optional lock screen asks for lyrics and weather by itself.

## Lock screen

An optional extra for people who are used to building things. It draws only over the first page: **the PIN screen stays Windows' own, and Vitral never sees what you type there.** Notifications show the app and how many, never what they say. You choose its cards under *Settings > Appearance*.

<details>
<summary>Install or remove it by hand</summary>

It needs [Windhawk](https://windhawk.net), Python, Git Bash and Vitral running. Its texts are only in Spanish.

1. Prepare the fonts, wallpaper, photo and city, in PowerShell from this folder:
   ```
   pip install fonttools brotli pillow
   python lock/make.py wallpaper.jpg photo.jpg "Your name" "Your city" "$env:LOCALAPPDATA\Packages\Microsoft.LockApp_cw5n1h2txyewy\LocalState"
   ```
2. Compile it in Git Bash. `lock/build.sh` expects Windhawk 1.7.3; change the path in it for another version.
   ```
   mkdir -p lock-out && sh lock/build.sh "$(cygpath -m "$PWD")/lock-out"
   ```
3. Put it into Windhawk, from PowerShell as administrator, and restart the PC:
   ```
   powershell -ExecutionPolicy Bypass -File lock\on.ps1 -Dll lock-out\vitral-lock.dll -Source lock\vitral-lock.wh.cpp -Out lock-out\result.txt
   ```

To remove it, disable **Vitral Lock** in Windhawk, delete the `vitral-*` files from that `LocalState` folder and choose your lock screen picture again in Windows' settings.

</details>

## Credits

Built on [**Smooth**](https://github.com/fursonek/smooth) (GPL 3.0), with the design after [**Lucid**](https://github.com/Sn3akyy1/lucid) by Sn3akyy1 (MIT) and the glass from [**puw_notch**](https://github.com/erikpuw/puw_notch) (MIT) and [**liquid-glass-react**](https://github.com/rdev/liquid-glass-react) by Max Rovensky (MIT). Search layout after [rofi](https://github.com/davatorium/rofi) (MIT). Google Sans Flex (OFL 1.1) and Material Symbols (Apache 2.0). Full texts in [THIRD-PARTY.md](THIRD-PARTY.md).

<sub>Vitral is [GPL 3.0](LICENSE). Not connected with Microsoft or with any of the apps shown.</sub>
