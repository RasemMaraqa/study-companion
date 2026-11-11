# Study Companion

Study Companion is an offline Windows desktop app written in Rust. Use it to organize subjects, run focus sessions, and review study time.

## Install on Windows

Download **Study.Companion.Setup.exe** for 64-bit Windows 10 or 11 and run it. Setup installs the app for your Windows account, adds it to the Start menu, and offers a desktop shortcut. Your study profile is stored separately and stays available after uninstall. [GitHub Releases](https://github.com/RasemMaraqa/study-companion/releases/latest)

The same release offers **Study.Companion.Portable.exe**. Both builds run offline and share the local study profile. Close one copy before opening the other.

## Getting started

From the Dashboard, choose **Start focus session** and create your first learning pillar. Use **Workspace** to add tasks and link a folder. Choose **Focus on task** to preselect the task and pillar in the timer. Use **Activity** to review or correct a session.

## Today’s Interests

On the Dashboard, open **Today’s Interests → Choose pillars** and check one or more subjects. Click a selected subject to open Focus with that pillar already selected. Use **Mark as Done** or **Undo done** to track your plan separately from study time.

Each local date has its own selections and completion status. Reopening the app picks up today’s plan, and a new day starts with an empty list.

## Customize the app

- **Appearance** offers six color themes (Forest, Ocean, Plum, Rose, Amber, and Slate), system/light/dark display modes, a custom accent, 80–150% interface size, spacing, a startup page, and 12- or 24-hour time.
- **Focus & alerts** lets you set the default timer mode and lengths, three countdown presets, an alert sound, countdown-end behavior, break prompts, and the recovery checkpoint interval.
- **Study targets** lets you choose the first day of the week and set weekly and daily goals.
- **Roadmap** lets you choose a color for each pillar. The color also appears in Activity.

Choose **Save settings** to apply your preferences.

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| Ctrl+1 through Ctrl+5 | Dashboard, Activity, Workspace, Roadmap, and Settings |
| Ctrl+F | Open the focus timer |
| Tab or Shift+Tab | Move between controls |
| Space or Enter | Activate a focused button |
| Escape | Close a form or detail dialog |

## Local data

The app saves to `%LOCALAPPDATA%\Study Companion\study-data-rust.db`. On first run it migrates the existing `study-data-rust.json` or `study-data.json` into SQLite. It keeps the original JSON file for reference.

The timer checkpoints active study every five seconds by default and when you pause or close the window. When you reopen the app after an interruption, you can resume, save the recovered time as a completed session, or discard it.

Use **Settings → Backup & export → Export database** to create a portable SQLite copy. **Import database** accepts these exports and SQLite files from the earlier Windows version, such as `studycompanion.db`. Import replaces the current profile after you confirm. Export the current profile first if you want a copy of it.

The same Settings tab also supports full JSON backups and CSV history export. Database and JSON backups include daily interests, preferences, folder paths, and any active checkpoint. The linked files stay in their original locations.

Dashboard and Activity use the Windows local date and the first day of the week you select. Timer sessions count active intervals. When a manual entry spans midnight and only an active duration is supplied, the app splits that duration proportionally across the entered interval.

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

With Inno Setup 7's command-line compiler on your path, package that executable as `Release/Study Companion Setup.exe`.

```powershell
ISCC .\installer\StudyCompanion.iss
```

## Architecture and development history

The current app uses Rust, **eframe/egui** for its native desktop interface, **rusqlite** for local storage, and **Inno Setup** for Windows installation. The project began as a C# WPF app and moved to Rust with support for the earlier data formats. The architecture guide explains the source layout, data flow, and development stages. [Architecture and development guide](docs/architecture.md)
