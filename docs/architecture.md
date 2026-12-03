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
| `src/analytics/` | Derive analytics from recorded study spans, cache period summaries, and render four interactive views |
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

## Analytics calculations

Analytics is a read-only view of the live study profile. It indexes positive active spans by local calendar day and distributes their recorded seconds across each overlapped hour in proportion to elapsed time. This preserves saved study duration across midnight, pauses, and local clock changes. The index and its summaries are cached and invalidated after successful profile changes.

- Study time is the sum of recorded active seconds within the selected dates. Each session counts once in a range where it has any recorded activity. A calendar day is active if it contains positive recorded time. A session crossing midnight can appear in both daily buckets and counts once in the period total.
- Subject shares use the total recorded time for the subjects shown. Time-of-day categories and weekday totals use the local time of each active portion. Session averages, medians, and histogram bins use the portion of each session inside the selected range. Sessions per active day uses the mean of the daily session counts.
- Average active-day duration uses active days. Active-day share and the calendar-day median include inactive elapsed days in the displayed period. Weekly averages divide by elapsed weeks, including fractional weeks, and monthly averages use elapsed calendar months with each partial month weighted by its elapsed share. Averages are shown after one elapsed unit.
- Typical start and end use the circular means of the first start and last end grouped by each session's first active date in range. Overnight ends stay with their start date. Both times require at least three start dates and a mean resultant length of at least 0.5.
- Comparisons match completed calendar days from the start of equivalent periods and exclude the current in-progress day. The earlier period must be covered by the recorded history. Lifetime totals ignore the date filter and respect the subject filter. The cumulative journey includes pre-range activity when zoomed in to a selected period.
- Goals use the current profile settings and are always shown for all subjects. Past targets are unavailable in the stored profile, so Analytics can show this week's recorded time against current targets and marks historical goal completion as unavailable.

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

## Today and Focus workflow (2.8)

Today now groups the daily goal, recorded duration, planned duration and explicit completion in one compact overview. Its plan entries expand to show the existing tasks, task completion, optional duration editing and accessible ordering controls. Deadlines include tasks outside the daily plan. The daily allocation bar and activity timeline derive their values from recorded sessions and breaks; a running session contributes its current snapshot without creating another saved record. Daily history is cached and invalidated on successful writes.

`src/experience.rs` provides the resizable application-wide Focus drawer, sidebar session controller, Focus presentation, completion review, notes, appearance and Pomodoro transitions. All five timer representations use the single `StudyApp.clock` or `StudyApp.rest`; presentation state never owns another elapsed counter. The drawer hides on the dedicated Focus screen and in immersive mode, collapses below the available-width threshold, and remembers its visibility and width. The floating viewport supports minimal, compact and expanded presentations, background opacity, always-on-top, and remembered positioning.

`src/study.rs` contains backward-compatible workflow records. Focus preferences are a defaulted object inside the existing preferences JSON. Plan order, session journals, paused-break recovery and Pomodoro cycle state are kept in a single optional `study_workspace` table, created transactionally on save. Older SQLite and JSON profiles default to an empty workspace. JSON and database backups include journals and workflow state. No existing study spans, tasks, goals or subject colors are rewritten by the migration.

Pomodoro study intervals use the same monotonic FocusClock and are saved once under unique session IDs. Study and break transitions are committed before advancing the UI. Manual continuation is the default; automatic continuation and repeating cycles are explicit preferences. Pausing a break closes its recorded interval and persists the remaining duration; resuming creates a new interval so paused time is excluded. Ending a cycle does not complete its subject or task.

Distraction notes remain linked to the session ID through recovery and completion. Captured notes save immediately, edits save after a short debounce, and open drafts flush before a normal application exit. Reflections are optional. Saved notes and reflections can also be reviewed from Calendar session details. Converting a note opens the existing task editor and requires the normal Save task action.

Focus appearance supports a progress ring, digital display, radial dial and timeless display, plus neutral surfaces, subject glow and custom PNG backgrounds with dimming. Background images are referenced by their original local path rather than embedded in backups; a missing image falls back to the neutral surface. Shortcut customization offers a normal and alternate binding for each Focus action. Shortcuts do not run while typing, editing or using a modal. Calendar retains its own F11 expansion binding.

Run `cargo test --locked` for the timing, migration, recovery, ordering and responsive-render checks. The render tests cover English and Arabic in light and dark modes at compact and wide sizes. `cargo run --locked --example workflow_preview` opens a populated disposable profile for visual and interaction testing; it never opens the user's live study profile. The optional plan-template and copy-yesterday extensions remain outside this implementation.
