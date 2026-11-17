# Study Companion

Study Companion is an offline Windows desktop app written in Rust. Use it to organize subjects, run focus sessions, and review study time.

## Windows downloads

The latest release is **2.3.0** for 64-bit Windows 10 and 11. [Release notes](https://github.com/RasemMaraqa/study-companion/releases/tag/v2.3.0)

- Setup adds Study Companion to your Start menu and offers a desktop shortcut. Your study profile stays available after uninstall. [Download the installer](https://github.com/RasemMaraqa/study-companion/releases/latest/download/Study.Companion.Setup.exe)
- Open the portable executable directly. Both builds work offline and use the same local study profile. Close one copy before opening the other. [Download the portable app](https://github.com/RasemMaraqa/study-companion/releases/latest/download/Study.Companion.Portable.exe)

## What’s new in 2.3.0

- Plan how long you’ll study each subject. Open a subject from Today to load its time into Focus.
- Keep a movable study or break timer above other apps. Pause or resume from the floating window and use Focus view to hide the sidebar.
- Pick a break length after a session, browse logged study and breaks on the calendar, and review daily, weekly, and all-time totals.
- Use searchable subject cards, icon-led controls, clearer form fields, and side-by-side layouts in wide windows.

## Getting started

Open **Today** and add your first subject. Choose **Set up a session** or **Open in Focus** to open the timer. In **Subjects**, select a subject to link or open a folder. Expand **Tasks** there if you use assignments. Choose **Study this task** to open Focus with the task and subject selected.

## Plan your day

On **Today**, use **Choose subjects** to select several subjects for your plan. Select the clock icon next to a subject to plan its time, then select its name to open Focus with that countdown ready. **Up next** highlights the first unfinished subject in the plan. Use the checkmark or undo icon to track the plan as you go. **Study time by subject** shows how much you logged today.

Reopening the app picks up today’s plan. A new day starts with an empty plan.

## Breaks and study history

Choose **Study** or **Break** in Focus to see the timer before starting. Use the expand icon next to the Focus heading to hide the sidebar. Press **Esc** to bring it back. After you finish a focus session, set **Break length** or choose a preset, then select **Start break**. The break appears in **Study history → Calendar**. If you end it early, the block shows the time you took. Breaks are recorded separately from study time.

Choose **Floating timer** in Focus to keep a small clock above other apps. Drag its title bar to move it. You can pause or resume a study session there, and **Open Focus** restores the main window. Closing the floating window leaves the timer running.

Select a day to browse the calendar. Select a study block or break for details, or select a past hour to open a study entry starting at that hour. The **Subjects** filter accepts multiple selections. Open **Totals** for goal progress, session statistics, study time by subject, and the weekly review.

## Customize the app

- **Appearance** offers six color themes (Forest, Ocean, Plum, Rose, Amber, and Slate), system/light/dark display modes, a custom accent, 80–150% interface size, spacing, a startup page, and 12- or 24-hour time.
- **Focus & alerts** lets you set the default timer mode and lengths, three countdown presets, countdown-end behavior, break prompts, and the recovery checkpoint interval. Choose and preview a pulse alarm, soft chime, or double bell for focus and break timers.
- **Study targets** lets you choose the first day of the week and set weekly and daily goals.
- **Subjects** lets you choose a color for each subject. The color also appears in Study history.

Choose **Save settings** to apply your preferences.

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| Ctrl+1, Ctrl+2, Ctrl+4, Ctrl+5 | Today, Study history, Subjects, and Settings |
| Ctrl+3 | Subjects (previously Tasks) |
| Ctrl+F | Open the focus timer |
| Tab or Shift+Tab | Move between controls |
| Space or Enter | Activate a focused button |
| Escape | Close a dialog or exit Focus view |

## Local data

The app saves to `%LOCALAPPDATA%\Study Companion\study-data-rust.db`. On first run it migrates the existing `study-data-rust.json` or `study-data.json` into SQLite. It keeps the original JSON file for reference.

The timer checkpoints active study every five seconds by default and when you pause or close the window. When you reopen the app after an interruption, you can resume, save the recovered time as a completed session, or discard it.

Use **Settings → Backup & export → Export database** to create a portable SQLite copy. **Import database** accepts these exports and SQLite files from the earlier Windows version, such as `studycompanion.db`. Import replaces the current profile after you confirm. Export the current profile first if you want a copy of it.

The same Settings tab also supports full JSON backups and CSV history export. Database and JSON backups include breaks, daily study plans, preferences, folder paths, and any active checkpoint. The linked files stay in their original locations.

Today and Study history use the Windows local date and the first day of the week you select. Timer sessions count active intervals. When a manual entry spans midnight and only an active duration is supplied, the app splits that duration proportionally across the entered interval.

## Build from source

Use stable Rust with the Windows MSVC toolchain, Visual Studio C++ Build Tools, and the Windows SDK. Run these commands from the repository root.

```powershell
cargo run --locked
cargo test --locked
```

To build the portable Windows x64 executable, compile with the static C runtime and copy the executable to the release folder.

```powershell
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
cargo build --release --locked --target x86_64-pc-windows-msvc
New-Item -ItemType Directory -Force Release | Out-Null
Copy-Item 'target/x86_64-pc-windows-msvc/release/study-companion.exe' 'Release/Study Companion.exe'
```

With the Inno Setup command-line compiler on your path, package that executable as `Release/Study Companion Setup.exe`.

```powershell
ISCC .\installer\StudyCompanion.iss
```

## Architecture and development history

The current app uses Rust, **eframe/egui** for its native desktop interface, **rusqlite** for local storage, and **Inno Setup** for Windows installation. The project began as a C# WPF app and moved to Rust with support for the earlier data formats. The architecture guide explains the source layout, data flow, and development stages. [Architecture and development guide](docs/architecture.md)

The interface uses the Lucide icon set. [Lucide license](assets/icons/LUCIDE-LICENSE.txt)
