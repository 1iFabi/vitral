# Task Manager from WinRust

`tasks/` and `common/` come from https://github.com/HuhDept/WinRust, commit 366da6873832355178cf9651252a0869ba967053
(`plugins/rtaskmgr-win32` and `common`), MIT or Apache-2.0: `LICENSE-MIT`, `LICENSE-APACHE`. Used here under MIT.

Changed for Vitral:
- `tasks` is a library; `vitral-shell.exe --tasks` runs it in a process of its own.
- Without the "Speed" page (`boost/`): it changed Windows itself, through another program of WinRust.
- It does not replace `taskmgr.exe` in the registry, has no scheduled task to run as administrator, and no entry of its own to start with Windows.
- Its files are in `tasks` in the data folder of Vitral. Closing the window ends it; staying in the tray is a setting.
- The file dialog is the one of Windows.
- It looks like Vitral's settings: Vitral's palette and typeface (`ui/mod.rs`; Vitral leaves its colour in `tasks/look.txt`),
  pages with names in groups, tables and figures on cards, no title bar of Windows (`app/frame.rs`), soft edges with GDI+
  (`ui/canvas.rs`). No theme setting of its own: it follows Vitral's.
- Columns fill the table; those that do not fit are left out from the right (`fit_columns`).
- In its own list it has a name and a row apart from the rest of Vitral (`model/rows.rs`).
- It checks the signature only of programs in odd places (`suspect::worth_checking`): for that Windows reads the whole file.
- `common` has only the modules this needs.

The rules it keeps: `tasks/RULES.md`.
