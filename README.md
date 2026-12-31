<div align="center">

<img src="docs/vitral-logo.png" width="104" alt="Vitral app logo">

# Vitral

### Your wallpapers, in a fan across the whole screen.

Press <kbd>Win</kbd> + <kbd>Shift</kbd> + <kbd>F</kbd>, turn the mouse wheel and press <kbd>Enter</kbd>.<br>
The one you choose fills the screen, and the rest of the desktop takes its colours.

<p>
  <a href="#why-rust"><img alt="Written in Rust" src="https://img.shields.io/badge/WRITTEN%20IN-RUST-8AB4FF?style=for-the-badge&logo=rust&logoColor=white&labelColor=0B1B3A"></a>
  <img alt="Windows 11" src="https://img.shields.io/badge/WINDOWS-11-8AB4FF?style=for-the-badge&labelColor=0B1B3A">
  <a href="#memory"><img alt="25 MB in use at rest" src="https://img.shields.io/badge/AT%20REST-25%20MB-8AB4FF?style=for-the-badge&labelColor=0B1B3A"></a>
  <a href="LICENSE"><img alt="Licence GPL 3.0" src="https://img.shields.io/badge/LICENCE-GPL%203.0-8AB4FF?style=for-the-badge&labelColor=0B1B3A"></a>
</p>

**[Tour](#tour)** &nbsp;·&nbsp;
**[Why Rust](#why-rust)** &nbsp;·&nbsp;
**[Everything it does](#everything-it-does)** &nbsp;·&nbsp;
**[Install](#install)** &nbsp;·&nbsp;
**[Keys](#keys)** &nbsp;·&nbsp;
**[Memory](#memory)** &nbsp;·&nbsp;
**[Discord and Spotify](#discord-and-spotify)** &nbsp;·&nbsp;
**[Privacy](#privacy)** &nbsp;·&nbsp;
**[Lock screen](#lock-screen)** &nbsp;·&nbsp;
**[Credits](#credits)**

<img src="docs/fan.webp" width="100%" alt="The fan of wallpapers opens from the bottom, the top, the left and the right of the screen; a search for japan night brings new ones, and the bar takes the colour of each">

It opens from the edge nearest to your pointer. Type to search <a href="https://wallhaven.cc">Wallhaven</a>, or go through your Wallpaper Engine.

</div>

https://github.com/user-attachments/assets/8df60b62-e02e-469c-b862-caf2ab09d0fa

<details>
<summary>Whose wallpapers are in the video</summary>

None of them is our work. From the Steam Workshop: [nier automata](https://steamcommunity.com/sharedfiles/filedetails/?id=1738325332) by LOYCE, [Nier Automata - Lunar Tears](https://steamcommunity.com/sharedfiles/filedetails/?id=1449171022) by Reese, [hollow knights tealish](https://steamcommunity.com/sharedfiles/filedetails/?id=3731515418) by s, [Hollow Knight Silksong](https://steamcommunity.com/sharedfiles/filedetails/?id=1659751657) by Jowdarkangel, [Clair Obscur Expedition 33 Verso Manor](https://steamcommunity.com/sharedfiles/filedetails/?id=3648019182) by \[Ed\] Franco and [Farewell](https://steamcommunity.com/sharedfiles/filedetails/?id=2933705772) by Blvk-Knxght. The other pictures of Clair Obscur: Expedition 33 are by Sandfall Interactive, found on Wallhaven ([1](https://wallhaven.cc/w/lyq1j2), [2](https://wallhaven.cc/w/6lqr1x), [3](https://wallhaven.cc/w/og9jv9), [4](https://wallhaven.cc/w/zpxmpo)). The games and characters belong to their owners, who have nothing to do with Vitral.

</details>

## The desktop that goes with it

Floating islands instead of the Windows taskbar, a dock, a search and panels. One native program for Windows 11, written in Rust: no Electron, no browser engine, no account.

<img src="docs/hero.webp" width="100%" alt="The music island opens with its lyrics, a message arrives, Alt+Tab turns the windows into stained glass, the search finds an app and the dock grows under the pointer">

## Tour

<img src="docs/alttab.webp" width="100%" alt="The four kinds of Alt+Tab one after the other: side by side, the real window, in groups and as stained glass">

**Four kinds of Alt+Tab**<br>
Side by side, the real window in its place, in groups you can rename and rearrange, or the whole screen broken into panes of stained glass. Pick yours under *Settings > Tools*, and type to filter.

<table>
<tr>
<td width="50%" valign="top"><img src="docs/call.webp" width="100%" alt="The Discord island opens, one person is turned down and the microphone is muted and opened again"><br><b>Your Discord call in an island <sup>new</sup></b><br>Who is in it, who is speaking and who is muted. Mute yourself, leave, or turn one person down, without going to Discord. <a href="#discord-and-spotify">Connect it once</a>.</td>
<td width="50%" valign="top"><img src="docs/keys.webp" width="100%" alt="The Windows key, Shift and S light up above the dock as they are pressed"><br><b>Your keys light up <sup>new</sup></b><br>What you press together with <kbd>Win</kbd> appears above the dock, on the desktop or everywhere. Good for recording or teaching. Off until you turn it on under <i>Settings > Tools</i>.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/player.webp" width="100%" alt="The words of the song fill with light as they are sung, the volume opens and the song changes"><br><b>A new player on the desktop</b><br>The title fills as the song goes on, and each line of the lyrics fills as it is sung. The classic player is still there.</td>
<td width="50%" valign="top"><img src="docs/walls.webp" width="100%" alt="The fan with the wallpapers of Wallpaper Engine, turned from one to the next until one is chosen"><br><b>Your Wallpaper Engine too</b><br><kbd>Tab</kbd> in the fan goes to the ones you have downloaded, the moving ones as well. Turn, press <kbd>Enter</kbd>, and it is on your desktop.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/islands.webp" width="100%" alt="The music island and the clock are carried from the top of the screen to the bottom, beside the dock"><br><b>Islands above or below</b><br>Drag each one to the top or the bottom of the screen. Guides show the free space and the symmetric spot.</td>
<td width="50%" valign="top"><img src="docs/quick.webp" width="100%" alt="Quick settings open as separate pieces of glass; sound, light and connection unfold"><br><b>Quick settings in pieces</b><br>Sound, light, connection, power and quiet, each in its own piece of glass that unfolds. Every app has its own volume.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/music.webp" width="100%" alt="Next song, lyrics, mixer and heard songs in the music panel"><br><b>Music</b><br>The queue, the lyrics, a volume for every app and what you have heard, all in one island. Click a heard song and Spotify plays it again.</td>
<td width="50%" valign="top"><img src="docs/glass.webp" width="100%" alt="A capsule of liquid glass over the edge between a window and the wallpaper"><br><b>Four kinds of glass</b><br>Liquid, which bends what is behind it at the edges, blurred, your wallpaper or one plain colour. Take the one you like.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/search.webp" width="100%" alt="Typing three letters finds an app, then another, then another"><br><b>Search</b><br>Press <kbd>Win</kbd> and type: apps, the web, or <i>uninstall</i> and <i>resolution</i> for the right page of Windows' settings. <a href="#file-search">Your files</a> appear as you type, by any part of their name.</td>
<td width="50%" valign="top"><img src="docs/pin.webp" width="100%" alt="Paint is found in the search, dragged to the dock and stays there"><br><b>From the search to the dock</b><br>Found something you use every day? Drag it out of the search and drop it on the dock. It stays there.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/dock.webp" width="100%" alt="Previews of open windows, then the icons grow as the pointer passes"><br><b>Dock</b><br>Icons grow under the pointer, and open windows show a live preview. Drag to reorder, right click to change an icon.</td>
<td width="50%" valign="top"><img src="docs/desk.webp" width="100%" alt="The menu of the desktop, then the menu of a folder with Orca and T3 Code"><br><b>Right click</b><br>A clean menu on the desktop and in your folders. It opens a folder in a terminal, Orca or T3 Code. The original is one click away.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/day.webp" width="100%" alt="The calendar opens and a dinner is added by typing it"><br><b>Calendar</b><br>Click the clock. Type <i>dinner 20:30</i> and it is on your day. It can also show the calendars you already have.</td>
<td width="50%" valign="top"><img src="docs/notes.webp" width="100%" alt="Notifications from Orca, WhatsApp and Discord"><br><b>Notifications</b><br>They arrive in the middle island with the face of who wrote. The bell keeps them until you clear them.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/peek.webp" width="100%" alt="A picture shown large over the desktop"><br><b>A look at a file</b><br>Click a file and press <kbd>Space</kbd>: pictures, videos, songs, PDFs and text, without opening a program. Press it again and it closes.</td>
<td width="50%" valign="top"><img src="docs/tasks.webp" width="100%" alt="The list of processes, with what each one uses"><br><b>Task Manager</b><br><kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>Esc</kbd>. What the PC is busy with, and a page that says in plain words what makes it slow.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/wide.webp" width="100%" alt="A window is maximised and the islands move next to the dock"><br><b>Room for your windows</b><br>Maximise one and it gets the whole screen. Music, clock and system icons shrink and settle beside the dock.</td>
<td width="50%" valign="top"><img src="docs/settings.webp" width="100%" alt="Several pages of the settings, then a search in them"><br><b>Settings</b><br>A picture of your own desktop on top: click the part you want to change. Each island has its own gear, every change shows at once, and there is a search.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/tray.webp" width="100%" alt="An icon is dragged from the panel to the bar"><br><b>Background apps</b><br>They wait behind the arrow. Drag one out to keep it on the bar, right click to take it off.</td>
<td width="50%" valign="top"><img src="docs/lock.webp" width="100%" alt="The padlock gives way to the clock, then the four cards open and the colour follows the song"><br><b>Lock screen <sup>optional</sup></b><br>The time and the line being sung. Four icons open music, weather, notifications and power. <a href="#lock-screen">Installed apart</a>.</td>
</tr>
</table>

<sub>The clips show the real program, some of them sped up. The songs, messages and names in them are examples, and the wallpapers with characters or drawn scenes are not our work: that goes for the ones in the fan and for the one on the cover of the installer and in the logo.</sub>

## Why Rust

A bar is open all day, so what it costs matters as much as how it looks. The whole shell is Rust: the bar, the dock, every panel, the search and the installer.

| | |
|---|---|
| **One file** | About 11.5 MB, installer included. No runtime to download, nothing else to install. |
| **Light** | [25 MB in use at rest](#memory), against 140 MB for Windows' own taskbar, Start and search. |
| **Fast** | A search through 167,000 files answers in 5 to 20 ms. |
| **Nothing in between** | Rust talks straight to Windows and the graphics card. Many desktop tools carry a whole browser to draw a bar. |

Rust compiles to native code, has no garbage collector to stop for, and catches whole families of memory errors before the program ever runs. That is why [the Linux kernel](https://www.kernel.org/doc/html/latest/rust/index.html) takes it in and [Microsoft](https://msrc.microsoft.com/blog/2019/07/why-rust-for-safe-systems-programming/) argues for it in systems code. A desktop deserves the same.

## Everything it does

Take all of it or only a few pieces: each one has its own switch.

| | |
|---|---|
| **On the bar** | Clock, music, processor and graphics card, memory, disks, network speed, [AI limits](#ai-limits), GitHub activity, [your Discord call](#discord-and-spotify), screen time, battery, background apps. |
| **In the middle island** | Music, notifications, volume, a timer, a login code that just arrived, a screenshot ready to drag. |
| **In its panel** | Timer and focus time, to-do list, calendar, notifications, and a stash where what you copied waits for you. |
| **Music** | Spotify and any player Windows knows. Lyrics with the line being sung, also on the bar, a cover on the desktop, and the volume of each app. |
| **Search** | Apps, files, settings and the web with Google, Bing, Brave or DuckDuckGo. `timer 10` starts a timer; `yt`, `gh`, `wiki` or `maps` and some words search there. |
| **Clipboard** | What you copied, texts, files and pictures, under <kbd>Win</kbd> + <kbd>V</kbd>. Pin what you use often. Off until you allow it. |
| **Windows** | Its own <kbd>Alt</kbd> + <kbd>Tab</kbd> in four kinds, where you type to filter, and it steps aside for full-screen games. |
| **Look** | Four kinds of glass, from thick liquid to one plain colour. Dark, light or automatic, colours from your wallpaper, from a wheel or by their code, four sizes of letters. The islands go at the top, at the bottom or some in each place. |
| **Several screens** | A bar on each one, with all your apps or only those open there. |
| **For developers** | Folders open in Orca or T3 Code, a new Orca workspace from the right click, and a word when an agent needs you. |
| **Languages** | English, Spanish and French, the last one thanks to [Redmask1974](https://github.com/Redmask1974). |

**Only want the tools?** The installer can leave the Windows taskbar as it is and add just the ones you choose: the search, the look at a file, the fan of wallpapers, the Task Manager and more.

After an update Vitral shows what is new once, with pictures. It stays under *Settings > Vitral and you*.

## Install

Download **vitral-shell-*version*.exe** from the [latest release](https://github.com/1iFabi/vitral/releases/latest) and open it. It goes step by step, one question at a time: what each piece is, what it changes and whether it is for you. No need to know about computers. In a hurry, go straight to the summary. At the end it shows what to try first, and the tour can be opened again under *Settings > Vitral and you*.

<img src="docs/setup.webp" width="100%" alt="Two pages of the installer: where the islands go and which Alt+Tab to use, each with pictures and an explanation">

**Nothing is installed until you press Install.** *Try without installing* leaves the bar there until you quit it, and the cross at the top closes everything. No administrator rights needed, and every piece can be switched later in the settings.

**Your taskbar always comes back.** Quit under *Settings > Vitral and you* and it returns at once. If Vitral ever ends badly, a small guard process restores it. Uninstall it like any other app.

> [!WARNING]
> **Microsoft Defender may block Vitral.** It has flagged builds of it as `Trojan:Win32/Bearfoos.A!ml`, a name given by its automatic detection. We believe it is a mistake: the program is new and not signed, and all its code is here to read.
>
> **Leave Defender on.** If it blocks Vitral, you can allow that one item:
> 1. Check that your file is the one published here: `Get-FileHash .\vitral-shell-*.exe` in PowerShell must give the SHA-256 of the [release](https://github.com/1iFabi/vitral/releases/latest). If it does not, delete it.
> 2. Open *Windows Security > Virus & threat protection > Protection history*, choose the entry for the file, then *Actions > Allow* (or *Restore*).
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

- To have it there after signing in, say so in the installer, or turn on *Start with Windows* under *Settings > Vitral and you*.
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
| <kbd>Win</kbd> + <kbd>Shift</kbd> + <kbd>F</kbd> | Choose a wallpaper | <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>Esc</kbd> | Task Manager |
| <kbd>Space</kbd> | Look at the chosen file | | |

The Windows ones can be handed back under *Settings > Shortcuts*.

## File search

Vitral keeps its own list of the names on the disks inside your PC, so it also finds files in folders that Windows does not index. Words may be in any order, without accents, and one may be the name of the folder: `vitral readme`.

On one PC with 167,000 files and folders it is ready about 7 seconds after starting, answers in 5 to 20 ms and takes about 6 MB. New files appear within a few seconds.

It looks at names, not at what is written inside. It leaves out Windows, installed programs, hidden folders and those that tools make for themselves, like `node_modules`. The list stays in memory: it is never saved or sent. Switch it off under *Settings > Search*.

If you use [Arke](https://github.com/Koimsurai/Arke) for your folders, Vitral keeps no list of its own and asks Arke instead, whose filters work too: `report ext:pdf`. *Show in folder* opens there as well.

## Discord and Spotify

*Settings > Connections* takes you there step by step, and closes the steps once it works. Each one is optional and can be disconnected at any time.

<img src="docs/connections.webp" width="100%" alt="The page Connections with the first steps for Discord, each with a sketch of what to press">

- **Discord** shows your call in an island. You register a free app of your own on Discord's page, once, and say yes in Discord. Vitral then talks to the Discord that is open on your PC. The Client Secret is never needed: do not share it with anybody.
- **Spotify** shows the songs that come next. It also asks for an app of your own, and needs Premium.

## AI limits

An island shows how much is left of your Claude, Codex and other plans, and when it comes back. Choose where the numbers come from under *Settings > Connections*: **Orca**, **T3 Code**, Claude Code, Codex, or a file of your own. They are read from what those programs keep on your PC; Vitral never asks for your account.

## Memory

At rest on the same PC, adding up every process of each:

| | In use | Reserved |
|---|---|---|
| **Vitral** | **25 MB** | **177 MB** |
| Windows' own taskbar, Start, search and quick panels | 140 MB | 1032 MB |

This compares what each one needs, not what you save: Windows keeps its own parts loaded, so Vitral comes on top.

<details>
<summary>How this was measured, and what it does not mean</summary>

- **In use** is the private working set, the number Task Manager shows. **Reserved** is private bytes, all that a program has asked for, in RAM or not.
- At rest: nothing open or clicked, about two minutes after starting. Windows was read four times on 26 December 2026. Vitral was read on 29 December in a copy started for the test: 21 to 25 MB. The installed one, on two screens and after hours of use, showed 37 to 46 MB in use and 220 to 295 MB reserved. Once nothing has been open for 15 seconds it hands back what it no longer needs; before that it holds about 80 MB. With its panels open and music playing Vitral needs more.
- The Windows row, in use and reserved: `explorer.exe` 89 and 426 MB (it also draws the desktop and the folder windows), `SearchHost` with its WebView2 processes 32 and 328 MB, `StartMenuExperienceHost` 17 and 145 MB, `ShellHost` 2 and 50 MB, `ShellExperienceHost` 0 and 83 MB. They were idle behind Vitral, which favours them.
- **Vitral does not free that memory.** Windows keeps those programs loaded, so Vitral comes on top. The table compares what each one needs, not what you save.
- The file search is included.
- Another PC will give other numbers.

</details>

## Privacy

**Your notifications stay on your PC**, and there is no tracking. The one thing that goes online by default is the artist and title of a song, sent to [lrclib.net](https://lrclib.net) to find its lyrics, and you can switch that off. The fan of wallpapers asks [wallhaven.cc](https://wallhaven.cc) only when you open it. Weather (open-meteo.com), your public GitHub activity, calendars, Spotify's queue, Discord and the check for new versions connect only if you turn them on. With Discord, your permission is confirmed with discord.com and the pictures of who is in your call are downloaded; your voice and your messages never pass through Vitral. The optional lock screen asks for lyrics and weather by itself.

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

## Contributors

Thank you to everyone who has helped make Vitral better:

[**Redmask1974**](https://github.com/Redmask1974) · [**Xikooooo**](https://github.com/Xikooooo)

Want to see your name here? Fixes, translations and ideas are welcome: open a [pull request](https://github.com/1iFabi/vitral/pulls), or an [issue](https://github.com/1iFabi/vitral/issues) if you want to talk about it first. The rules, for people and for AI agents, are in [CONTRIBUTING.md](CONTRIBUTING.md).

## Credits

Built on [**Smooth**](https://github.com/fursonek/smooth) (GPL 3.0), with the design after [**Lucid**](https://github.com/Sn3akyy1/lucid) by Sn3akyy1 (MIT) and the glass from [**puw_notch**](https://github.com/erikpuw/puw_notch) (MIT) and [**liquid-glass-react**](https://github.com/rdev/liquid-glass-react) by Max Rovensky (MIT). The Task Manager is adapted from [WinRust](https://github.com/HuhDept/WinRust) (MIT) and the fan of wallpapers from [Mandara](https://github.com/theHamdiz/mandara) by Ahmad Hamdi (GPL 3.0); wallpapers come from [Wallhaven](https://wallhaven.cc). Search layout after [rofi](https://github.com/davatorium/rofi) (MIT). Google Sans Flex (OFL 1.1) and Material Symbols (Apache 2.0). Full texts in [THIRD-PARTY.md](THIRD-PARTY.md).

<sub>Vitral is [GPL 3.0](LICENSE). Not connected with Microsoft or with any of the apps shown.</sub>
