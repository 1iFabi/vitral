# Vitral for Seelen UI

Vitral is a Windows port of [Lucid](https://github.com/Sn3akyy1/lucid) by Sn3akyy1, made with [Seelen UI](https://github.com/eythaann/seelen-ui): theme, dock, bar, widgets, music player, app search and live glass. *Español más abajo.*

![Desktop](docs/desktop.jpg)

| App search (Windows key) | With a maximised window |
|---|---|
| ![App search](docs/search.jpg) | ![Music, clock and system menu beside the dock, under a maximised window](docs/maximised.jpg) |

The wallpaper is not included.

## Install
1. Install Seelen UI 2.9 or newer from [seelen.io](https://seelen.io) (not the Microsoft Store version) and open it once.
2. Download [`VitralSetup.exe`](https://github.com/1iFabi/vitral/releases/latest/download/VitralSetup.exe), run it and choose **Install**.

The file is not signed, so Windows may warn about an unknown publisher. Everything in it can be built from this repository.

Run it again and choose **Uninstall** to go back: your Seelen UI settings are backed up before the first install.

## Good to know
- **Windows key**: app search. **Right click on a widget**: remove it or add others.
- With a maximised window, music, clock and system menu sit beside the dock: **drag them** along that strip to place them, right click to put them back.
- The colour follows the album cover; it can be changed in Seelen UI > Settings > Themes > Vitral.
- The live glass needs Windows 11. It is a small separate program that reads the screen to bend what is behind the dock; it never saves or sends the picture, and opens with Windows.
- Lyrics are looked up in lrclib.net (it receives the song and the artist). The weather widget is off; if you turn it on it uses open-meteo.com.

## Instalar
1. Instala Seelen UI 2.9 o más nuevo desde [seelen.io](https://seelen.io) (no el de Microsoft Store) y ábrelo una vez.
2. Descarga [`VitralSetup.exe`](https://github.com/1iFabi/vitral/releases/latest/download/VitralSetup.exe), ábrelo y elige **Instalar**. Para volver atrás, ábrelo de nuevo y elige **Desinstalar**.
3. Con una ventana maximizada, la música, la hora y el sistema quedan al lado del dock: **arrástralos** para ordenarlos, y con clic derecho vuelven a su lugar.

El archivo no está firmado: Windows puede avisar que el editor es desconocido.

## Build
Needs Node.js and Rust.
```
npm install
node build.mjs
cd glass && cargo build --release --target-dir target-pub
cd ../setup && cargo build --release
```

## Credits
Design: Lucid by Sn3akyy1 (MIT). Glass: [liquid-glass-react](https://github.com/rdev/liquid-glass-react) by Max Rovensky (MIT). Search layout: [rofi](https://github.com/davatorium/rofi) (MIT). Google Sans Flex (OFL 1.1), Material Symbols (Apache 2.0), Seelen UI library (AGPL 3.0). Full texts in [THIRD-PARTY.md](THIRD-PARTY.md).

Licence: AGPL 3.0.
