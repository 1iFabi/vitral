<div align="center">

# Vitral

### A liquid glass desktop for Windows 11.

Floating islands instead of the taskbar, a dock that grows under the pointer,<br>
and panels that open out of the glass. One native program, no browser engine, no account.

<p>
  <img alt="Windows 11" src="https://img.shields.io/badge/WINDOWS-11-8AB4FF?style=for-the-badge&labelColor=0B1B3A">
  <img alt="Written in Rust" src="https://img.shields.io/badge/WRITTEN%20IN-RUST-8AB4FF?style=for-the-badge&labelColor=0B1B3A">
  <a href="#memory"><img alt="77 MB in use at rest" src="https://img.shields.io/badge/AT%20REST-77%20MB-8AB4FF?style=for-the-badge&labelColor=0B1B3A"></a>
  <a href="LICENSE"><img alt="Licence GPL 3.0" src="https://img.shields.io/badge/LICENCE-GPL%203.0-8AB4FF?style=for-the-badge&labelColor=0B1B3A"></a>
</p>

**[Tour](#tour)** &nbsp;·&nbsp;
**[Install](#install)** &nbsp;·&nbsp;
**[Keys](#keys)** &nbsp;·&nbsp;
**[Memory](#memory)** &nbsp;·&nbsp;
**[Privacy](#privacy)** &nbsp;·&nbsp;
**[Lock screen](#lock-screen)** &nbsp;·&nbsp;
**[Credits](#credits)**

<img src="docs/hero.webp" width="100%" alt="The music island opens, a message arrives, and the search finds an app">

</div>

## Tour

<table>
<tr>
<td width="50%" valign="top"><img src="docs/music.webp" width="100%" alt="Next song, lyrics, mixer and heard songs in the music panel"><br><b>Music</b><br>The queue, the lyrics, a volume for every app and what you have heard, all in one island. Click a heard song and Spotify plays it again.</td>
<td width="50%" valign="top"><img src="docs/search.webp" width="100%" alt="Typing finds an app, another app, and solves a sum"><br><b>Search</b><br>Press <kbd>Win</kbd> and type: apps, files, settings, sums, the web. An app that is already open comes to the front instead of starting twice.</td>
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

<sub>Recorded in Vitral and played about twice as fast, with made-up songs, messages and windows. The wallpaper is not included.</sub>

## Install

Download **vitral-shell.exe** from the [latest release](https://github.com/1iFabi/vitral/releases/latest), open a terminal in its folder and run:

```powershell
.\vitral-shell.exe --install
```

It copies itself to your programs and starts, without administrator rights. **Just looking?** Run it with `--try` instead: it opens beside the Windows taskbar and changes nothing.

**Your taskbar always comes back.** Quit under *Settings > About* and it returns at once. If Vitral ever ends badly, a small guard process restores it. Uninstall it like any other app.

<details>
<summary>Windows or your antivirus warns you?</summary>

The program is not signed, so Windows may say it does not know it. Microsoft Defender has also taken an earlier version of Vitral (1.3) for malware by mistake. If yours complains, do not force it: compare the file with the SHA-256 in the release, or build it yourself.

</details>

<details>
<summary>Build it yourself</summary>

With [Rust](https://rustup.rs) and the MSVC tools installed:

```powershell
git clone https://github.com/1iFabi/vitral
cd vitral\shell
cargo test --workspace
cargo build --release
.\target\release\vitral-shell.exe --install
```

</details>

<details>
<summary>Starting with Windows, limits and the older version</summary>

- To have it there after signing in, turn on *Settings > General > Start with Windows*.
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
