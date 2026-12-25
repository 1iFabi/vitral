# Vitral for Seelen UI

Vitral is a Windows port of [Lucid](https://github.com/Sn3akyy1/lucid) by Sn3akyy1, made with [Seelen UI](https://github.com/eythaann/seelen-ui): theme, dock, bar, widgets, music player, app search, live glass and lock screen.

![Desktop](docs/desktop.jpg)

The wallpaper is not included. The lock screen pictures use sample data.

## What it has

### Bar and dock
![Bar with CPU and GPU use and the music playing](docs/bar.jpg)
![Dock with the app under the mouse larger and its name above](docs/dock.jpg)

- CPU and GPU use, music, clock and system menu in the bar.
- The app under the mouse grows out of the dock and shows its name. Icons keep their own colours, and a faint rainbow goes round the dock's edge.
- The palette follows the album cover, or stays on the colour you choose.
- With a maximised window, music, clock and system menu move beside the dock:

![Music, clock and system menu beside the dock, under a maximised window](docs/maximised.jpg)

### App search and power
| Windows key | Before it sleeps, restarts or shuts down |
|---|---|
| ![App search with lock, sleep, restart and shut down below the list](docs/search.jpg) | ![Question over the whole screen](docs/power.jpg) |

- **New in 1.3:** lock, sleep, restart and shut down, below the list or by typing them. All but the lock ask first, over the whole screen, and Cancel is the marked button.
- **New in 1.3:** right click on an app to run it as administrator, open its folder or pin it to the dock.

### Lock screen (optional, by hand)
| Locked | Opened |
|---|---|
| ![Padlock over the wallpaper](docs/lock.jpg) | ![Panel with weather, week, music, clock, photo, lyrics and notifications](docs/lock-panel.jpg) |

- A glass padlock opens into a panel with the time, your photo, weather, week, music with its lyrics, waiting notifications, battery and power buttons, which also ask first.
- It uses the desktop's wallpaper and colour, and follows them when they change.
- At sign-in and at unlock a padlock covers the screen while Seelen UI loads, so the desktop appears complete.
- It only draws over the first page of the lock screen. The PIN screen stays Windows' own: Vitral never sees what you type there.

## Install
1. Install Seelen UI 2.9 or newer from [seelen.io](https://seelen.io) (not the Microsoft Store version) and open it once.
2. Download [`VitralSetup.exe`](https://github.com/1iFabi/vitral/releases/latest/download/VitralSetup.exe), run it and choose **Install**.

The file is not signed, so Windows may warn about an unknown publisher. Everything in it can be built from this repository.

**The published installer is still 1.2.** What is marked as new in 1.3 needs [a build of your own](#build) until 1.3 is published, and the lock screen and its padlock are [added by hand](#lock-screen-by-hand).

Run it again and choose **Uninstall** to go back: your Seelen UI settings are backed up before the first install.

## Good to know
- **Windows key**: app search. **Right click on a widget**: remove it or add others.
- With a maximised window, **drag** the music, clock and system menu along the strip beside the dock to place them, right click to put them back.
- Colours are in Seelen UI > Settings > Themes > Vitral.
- The live glass needs Windows 11. It is a small separate program that reads the screen to bend what is behind the dock; it never saves or sends that picture, and opens with Windows. With the lock screen installed it also saves a copy of your wallpaper on this PC, for the lock screen.
- Lyrics are looked up in lrclib.net (it receives the song and the artist). The weather uses open-meteo.com: the lock screen sends it the coordinates of your city; the desktop widget is off until you turn it on.

## Build
Needs Node.js and Rust. This makes `setup/target/release/vitral-setup.exe`:
```
npm install
node build.mjs
cd glass && cargo build --release --target-dir target-pub
cd ../setup && cargo build --release
```

### Lock screen, by hand
For people who are used to building things: it has only been tried on one PC with Windows 11, and its texts are only in Spanish. It needs [Windhawk](https://windhawk.net), Python and Git Bash, this repository on your PC, and Vitral 1.3 or newer installed.

1. Prepare the fonts, wallpaper, photo and city. In PowerShell:
   ```
   pip install fonttools brotli pillow
   python lock/make.py wallpaper.jpg photo.jpg "Your name" "Your city" "$env:LOCALAPPDATA\Packages\Microsoft.LockApp_cw5n1h2txyewy\LocalState"
   ```
2. Compile it in Git Bash. `lock/build.sh` expects Windhawk 1.7.3; change the path in it for another version.
   ```
   mkdir -p lock-out && sh lock/build.sh "$(cygpath -m "$PWD")/lock-out"
   ```
3. Put it into Windhawk, from PowerShell as administrator:
   ```
   powershell -ExecutionPolicy Bypass -File lock\on.ps1 -Dll lock-out\vitral-lock.dll -Source lock\vitral-lock.wh.cpp -Out lock-out\result.txt
   ```
4. Restart the PC.

To remove it, disable **Vitral Lock** in Windhawk, delete the `vitral-*` files from that `LocalState` folder, delete the `Vitral Glass` task in Task Scheduler and choose your lock screen picture again in Windows' settings. The installer does not remove it.

## Credits
Design: Lucid by Sn3akyy1 (MIT). Glass: [liquid-glass-react](https://github.com/rdev/liquid-glass-react) by Max Rovensky (MIT). Search layout: [rofi](https://github.com/davatorium/rofi) (MIT). Google Sans Flex (OFL 1.1), Material Symbols (Apache 2.0), Seelen UI library (AGPL 3.0). Full texts in [THIRD-PARTY.md](THIRD-PARTY.md).

Licence: AGPL 3.0.
