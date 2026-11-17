# Architecture and development history

Study Companion runs as a native Windows desktop application. A single application process owns the interface, focus timer, and active SQLite profile. Study records live on the computer and can be moved between installations using the app’s database export and import.

## Frameworks and libraries

| Tool | Role |
| --- | --- |
| Rust and Cargo | The application, dependency locking, builds, and tests |
| eframe and egui | The native window, immediate-mode interface, keyboard navigation, and accessibility via AccessKit. The Glow backend renders through OpenGL. |
| egui_extras | Date picker controls in the study history and task editors |
| SQLite and rusqlite | Local profile storage, transactions, and portable database files. The build bundles SQLite. |
| Serde, serde_json, and csv | Typed record serialization, compatibility with earlier JSON profiles, and history exports |
| chrono | Local calendar dates, timestamps, week boundaries, and history totals |
| rfd, open, and windows-sys | Native file dialogs, opening linked folders and files, and playback of bundled timer alert sounds |
| winresource and Inno Setup | Windows executable metadata, application icons, installer, shortcuts, and uninstall |
| C# and WPF | The first Windows implementation, retained as source in `StudyCompanion/` |

## Source layout

| Path | Responsibility |
| --- | --- |
| `src/main.rs` and `src/app.rs` | Open the profile, start the desktop window, route screens, handle file dialogs, and coordinate saves |
| `src/dashboard.rs` and `src/activity.rs` | Show the daily plan, study totals by subject, and the interactive calendar for study sessions and breaks |
| `src/workspace.rs` and `src/editors.rs` | Manage pillars, tasks, and linked folders, and edit saved sessions |
| `src/focus.rs` and `src/timer.rs` | Run stopwatch, countdown, and break timers, handle pause and resume, and recover checkpoints |
| `src/settings.rs` and `src/widgets.rs` | Manage preferences and apply resolved colors to the shared widgets |
| `src/theme.rs` and `src/theme_settings.rs` | Validate theme definitions, generate color tokens, and edit and preview custom themes |
| `src/model.rs` | Define records and calculate totals across local dates and weeks |
| `src/storage.rs` and `src/database.rs` | Lock the profile, validate data, persist records, and handle migrations, backups, and exports |
| `assets/`, `build.rs`, and `installer/` | Supply icons, embed Windows metadata, and package the portable executable |
| `StudyCompanion/` | Preserve the original C# WPF implementation for reference |

## How data moves through the app

```mermaid
flowchart LR
    UI["egui screens"] --> App["StudyApp"]
    App --> Model["Study records and preferences"]
    App --> Timer["Focus clock"]
    Timer --> App
    App --> Store["Store"]
    Store --> DB[("Local SQLite profile")]
    Store --> Export["SQLite and JSON backups, CSV history"]
```

On startup, `Store::open` locks the profile directory to prevent two app instances from writing it at the same time. The application loads typed records into memory. When a screen changes a record, the app saves a candidate copy before updating its in-memory state. SQLite groups full-profile writes into a transaction and updates timer checkpoints and individual daily interests with targeted statements.

The database has tables for the profile, pillars, tasks, sessions, breaks, daily interests, and planned study minutes. The profile stores settings, preferences, and any active study checkpoint. Pillars, tasks, sessions, and breaks use typed JSON payloads in SQLite rows. Daily interests and planned minutes are keyed by local date and pillar ID. Older databases gain the new tables on save.

The focus clock measures elapsed time with Rust’s monotonic `Instant`. Saved active intervals also include wall-clock timestamps so Activity can place them on a timeline and calculate totals across midnight. Pausing closes an active interval. Resuming starts a new one. Recovery uses the last checkpoint, so time between an interruption and reopening is excluded from study time.

Database imports open the source file read-only, validate the records, and require confirmation before replacing the active profile. The storage layer recognizes the current database format and the earlier SQLite schema. On first launch, it also checks for the previous JSON profile when there is no active SQLite database.

## Theme definitions

Appearance preferences store the selected theme ID in the existing `palette` key, the accent override in `accent`, and user definitions in `customThemes`. Built-in definitions come from [the bundled presets](../assets/themes/presets.json). The app resolves both display modes from the selected definition, then supplies semantic colors to the sidebar, dashboard, timer, and shared controls. Theme names and IDs stay in the registry and settings. Profiles with a custom theme selected require the refactored app.

To add a theme without building the app, save a definition like this as JSON and choose **Import theme** in Appearance.

```json
{
  "version": 1,
  "id": "library-violet",
  "name": "Library Violet",
  "seed": [124, 86, 192]
}
```

Colors are sRGB triplets of integers from 0 to 255. The optional `tint` and `anchor` colors influence the generated neutral surfaces and feature panels. Optional `light` and `dark` sections each accept a complete set of explicit tokens defined by `ModeColors` in [theme.rs](../src/theme.rs). Import checks the version, ID, name, and contrast in both modes. If the ID already exists, the import gets a new ID. Changing a custom theme's seed regenerates its colors in both modes. A separate accent override changes the primary actions and highlights without regenerating backgrounds.

## How the app was built

1. The original C# WPF build established the five main screens, local study records, focus timer, and recovery workflow. It shipped as a portable Windows executable.
2. The Rust rewrite recreated those workflows with eframe and egui and carried forward the existing JSON data. It expanded settings for display, timers, study targets, and alerts.
3. The live profile moved to SQLite. Database import and export added support for the earlier SQLite format, and Today’s Interests introduced a date-specific study plan with manual completion.
4. The interface gained six color palettes and more rounded controls. Inno Setup packaged the portable build as a per-user installer that uses the same study profile.

The repository starts with a snapshot of the current source. The earlier WPF implementation is included to show the starting point of the rewrite.

## Verification

Run `cargo test --locked` on Windows. The tests exercise timer recovery, legacy JSON and SQLite imports, database export and re-import, and daily interest persistence across dates.

For an isolated manual check, set `STUDY_COMPANION_DATA` to a separate folder before starting the app from PowerShell. Test a focus session, pause and resume, close and reopen, and export and import a database there. Build and install the Windows package to verify the Start menu shortcut and uninstall. The installer puts program files under the Windows account’s local Programs directory, while the study database lives in the app’s separate profile directory.
