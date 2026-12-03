use std::{
    collections::HashSet,
    error::Error,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use atomicwrites::{AllowOverwrite, AtomicFile};
use chrono::{Datelike, Local, NaiveDate};
use rusqlite::Connection;

use crate::{
    database,
    model::{DATA_VERSION, DailyInterest, Data, FocusMode, Id, Pending, Session, seconds_between},
    theme::{self, Definition, Registry},
};

pub type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub struct Store {
    path: PathBuf,
    connection: Connection,
    _lock: File,
}

impl Store {
    pub fn open() -> Result<(Self, Data, bool)> {
        let dir = std::env::var_os("STUDY_COMPANION_DATA")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("LOCALAPPDATA")
                    .map(|root| PathBuf::from(root).join("Study Companion"))
            })
            .ok_or("The Windows local data folder is unavailable.")?;
        Self::open_dir(&dir)
    }

    pub(crate) fn open_dir(dir: &Path) -> Result<(Self, Data, bool)> {
        fs::create_dir_all(dir)?;
        let path = dir.join("study-data-rust.db");
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("study-companion.lock"))?;
        fs2::FileExt::try_lock_exclusive(&lock)
            .map_err(|_| "Study Companion is already open or its data folder is in use.")?;
        let mut migrated = false;
        if !path.try_exists()? {
            let mut data = Data::default();
            for name in ["study-data-rust.json", "study-data.json"] {
                let previous = dir.join(name);
                if previous.try_exists()? {
                    data = Self::read(&previous)?;
                    migrated = true;
                    break;
                }
            }
            data.preferences.welcome_tour_pending = !migrated;
            database::write_file(&path, &data)?;
        }
        let connection = database::open_live(&path)?;
        let data = Self::current_version(database::read_live(&connection)?)?;
        Ok((
            Self {
                path,
                connection,
                _lock: lock,
            },
            data,
            migrated,
        ))
    }

    pub fn read(path: &Path) -> Result<Data> {
        Self::current_version(serde_json::from_reader(File::open(path)?)?)
    }

    pub fn import_database(path: &Path) -> Result<Data> {
        Self::current_version(database::read_file(path)?)
    }

    fn current_version(mut data: Data) -> Result<Data> {
        validate(&data)?;
        let preferences = &mut data.preferences;
        let registry = Registry::new(&preferences.custom_themes);
        if registry.get(&preferences.theme_id).is_none() {
            preferences.theme_id = theme::DEFAULT_ID.to_owned();
        }
        data.version = DATA_VERSION;
        Ok(data)
    }

    pub fn save(&self, data: &Data) -> Result<()> {
        database::save(&self.connection, data)
    }

    pub fn save_pending(&self, pending: &Pending) -> Result<()> {
        database::save_pending(&self.connection, pending)
    }

    pub fn set_interest(
        &self,
        day: NaiveDate,
        id: Id,
        interest: Option<DailyInterest>,
    ) -> Result<()> {
        database::set_interest(&self.connection, day, id, interest)
    }

    pub fn export_database(&self, data: &Data, path: &Path) -> Result<()> {
        self.check_destination(path)?;
        database::write_file(path, data)
    }

    pub fn backup(&self, data: &Data, path: &Path) -> Result<()> {
        self.check_destination(path)?;
        write(path, &serde_json::to_vec_pretty(data)?)
    }

    pub fn read_theme(path: &Path) -> Result<Definition> {
        let mut bytes = Vec::new();
        File::open(path)?
            .take(theme::FILE_LIMIT + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > theme::FILE_LIMIT {
            return Err("Theme files must be 64 KB or smaller.".into());
        }
        let definition: Definition =
            serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))?;
        definition.validate()?;
        Ok(definition)
    }

    pub fn export_theme(&self, definition: &Definition, path: &Path) -> Result<()> {
        definition.validate()?;
        self.check_destination(path)?;
        write(path, &serde_json::to_vec_pretty(definition)?)
    }

    pub fn export(&self, data: &Data, path: &Path) -> Result<()> {
        self.check_destination(path)?;
        let mut csv = csv::WriterBuilder::new()
            .terminator(csv::Terminator::CRLF)
            .from_writer(vec![0xef, 0xbb, 0xbf]);
        csv.write_record([
            "Date",
            "Pillar",
            "Start",
            "End",
            "Active minutes",
            "Intention",
            "Task",
            "Source",
        ])?;
        let mut sessions: Vec<_> = data.sessions.iter().collect();
        sessions.sort_by_key(|session| session.start);
        for session in sessions {
            let start = session.start.with_timezone(&Local);
            csv.write_record([
                start.date_naive().to_string(),
                csv_cell(data.pillar_name(session.pillar_id)),
                start.to_rfc3339(),
                session.end.with_timezone(&Local).to_rfc3339(),
                format!("{:.2}", session.seconds() / 60.0),
                csv_cell(&session.intention),
                csv_cell(data.task_name(session)),
                csv_cell(&session.source),
            ])?;
        }
        write(path, &csv.into_inner()?)
    }

    fn check_destination(&self, path: &Path) -> Result<()> {
        let canonical = |file: &Path| -> io::Result<PathBuf> {
            if file.try_exists()? {
                fs::canonicalize(file)
            } else {
                Ok(
                    fs::canonicalize(file.parent().ok_or(io::ErrorKind::InvalidInput)?)?
                        .join(file.file_name().ok_or(io::ErrorKind::InvalidInput)?),
                )
            }
        };
        let destination = canonical(path)?;
        let live = canonical(&self.path)?;
        let same = |path: &Path| {
            #[cfg(windows)]
            {
                destination
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&path.to_string_lossy())
            }
            #[cfg(not(windows))]
            {
                destination == path
            }
        };
        let reserved = [
            "study-data.json",
            "study-data-rust.json",
            "study-companion.lock",
            "study-data-rust.db-journal",
            "study-data-rust.db-wal",
            "study-data-rust.db-shm",
        ];
        if same(&live) {
            return Err("Choose a location outside the app’s live data files.".into());
        }
        for name in reserved {
            if same(&canonical(&self.path.with_file_name(name))?) {
                return Err("Choose a location outside the app’s live data files.".into());
            }
        }
        Ok(())
    }
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    AtomicFile::new(path, AllowOverwrite).write(|file| file.write_all(bytes))?;
    Ok(())
}

fn csv_cell(value: &str) -> String {
    if value.starts_with(['\t', '\r', '\n']) || value.trim_start().starts_with(['=', '+', '-', '@'])
    {
        format!("'{value}")
    } else {
        value.into()
    }
}

fn unique(ids: impl IntoIterator<Item = Id>) -> bool {
    let mut seen = HashSet::new();
    ids.into_iter().all(|id| !id.is_nil() && seen.insert(id))
}

fn validate(data: &Data) -> Result<()> {
    let settings = &data.settings;
    let prefs = &data.preferences;
    Registry::new(&prefs.custom_themes).validate()?;
    let focus = &prefs.focus;
    if focus.appearance > 3
        || focus.backdrop > 3
        || focus.floating_style > 2
        || !focus.drawer_width.is_finite()
        || !(290.0..=480.0).contains(&focus.drawer_width)
        || !focus.dim.is_finite()
        || !(0.25..=0.9).contains(&focus.dim)
        || !focus.floating_opacity.is_finite()
        || !(0.35..=1.0).contains(&focus.floating_opacity)
        || !(1..=180).contains(&focus.study_minutes)
        || !(1..=60).contains(&focus.short_break)
        || !(1..=120).contains(&focus.long_break)
        || !(1..=12).contains(&focus.intervals)
        || data
            .workspace
            .cycle
            .as_ref()
            .is_some_and(|c| data.pillar(c.subject).is_none())
        || data.workspace.paused_break.as_ref().is_some_and(|p| {
            !p.remaining.is_finite()
                || !p.total.is_finite()
                || p.remaining < 0.0
                || p.total < p.remaining
                || p.total > 86400.0
        })
    {
        return Err("The file contains invalid Focus preferences or recovery state.".into());
    }

    if !matches!(data.version, 1..=DATA_VERSION)
        || !(1..=1440).contains(&settings.focus_minutes)
        || !(1..=1440).contains(&settings.break_minutes)
        || settings.weekly_minutes > 10080
        || settings.day_minutes.iter().any(|&m| m > 1440)
        || !(80..=150).contains(&prefs.scale_percent)
        || prefs.week_start > 6
        || prefs.presets.iter().any(|&m| !(1..=1440).contains(&m))
        || prefs.plan_presets.iter().any(|&m| !(1..=1440).contains(&m))
        || !(2..=30).contains(&prefs.checkpoint_seconds)
    {
        return Err("This file has an unsupported version or invalid settings.".into());
    }
    if !unique(data.pillars.iter().map(|item| item.id))
        || !unique(data.tasks.iter().map(|item| item.id))
        || !unique(data.sessions.iter().map(|item| item.id))
        || data.pillars.iter().any(|p| p.name.trim().is_empty())
        || data
            .tasks
            .iter()
            .any(|t| t.title.trim().is_empty() || data.pillar(t.pillar_id).is_none())
    {
        return Err("The file contains invalid pillars or tasks.".into());
    }
    if data.daily_interests.iter().any(|(day, interests)| {
        !(1900..=9998).contains(&day.year())
            || interests
                .iter()
                .any(|(&id, entry)| data.pillar(id).is_none() || entry.planned_minutes > 1440)
    }) {
        return Err("The file contains an invalid daily interest.".into());
    }
    if !unique(data.breaks.iter().map(|entry| entry.id))
        || data.breaks.iter().any(|entry| {
            entry.start.year() < 1900
                || entry.end.year() > 9998
                || entry.end <= entry.start
                || entry.end - entry.start > chrono::Duration::days(1)
        })
    {
        return Err("The file contains an invalid break.".into());
    }
    let valid = |session: &Session| {
        !session.id.is_nil()
            && data.pillar(session.pillar_id).is_some()
            && session.start.year() >= 1900
            && session.end.year() <= 9998
            && session.end >= session.start
            && !session.source.trim().is_empty()
            && session.spans.iter().all(|span| {
                span.start >= session.start
                    && span.end <= session.end
                    && span.end > span.start
                    && span.seconds > 0.0
                    && span.seconds <= seconds_between(span.start, span.end) + 0.001
            })
            && session
                .spans
                .windows(2)
                .all(|pair| pair[0].end <= pair[1].start)
    };
    if data
        .sessions
        .iter()
        .any(|session| !valid(session) || session.spans.is_empty())
        || data.pending.as_ref().is_some_and(|pending| {
            !valid(&pending.session)
                || pending.target_minutes > 1440
                || (pending.mode != FocusMode::Stopwatch && pending.target_minutes == 0)
                || data
                    .sessions
                    .iter()
                    .any(|session| session.id == pending.session.id)
        })
    {
        return Err(
            "The file contains invalid study history or an invalid timer checkpoint.".into(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Density, Theme};

    #[test]
    fn theme_settings_migrate_and_custom_definitions_round_trip() {
        let profile = tempfile::tempdir().unwrap();
        let path = profile.path().join("study-data-rust.db");
        database::write_file(&path, &Data::default()).unwrap();
        let connection = database::open_live(&path).unwrap();
        connection.execute(
            "UPDATE profile SET preferences = json_set(preferences, '$.palette', 'Rose', '$.accent', json('[17,48,69]'))",
            [],
        ).unwrap();
        drop(connection);

        let (store, mut data, _) = Store::open_dir(profile.path()).unwrap();
        assert_eq!(data.preferences.theme_id, "Rose");
        assert_eq!(data.preferences.accent, [17, 48, 69]);
        assert!(data.preferences.custom_themes.is_empty());

        let definition = Definition::new("Study violet".into(), [171, 90, 200]);
        let theme_file = profile.path().join("study-violet.json");
        store.export_theme(&definition, &theme_file).unwrap();
        let imported = Store::read_theme(&theme_file).unwrap();
        assert_eq!(imported, definition);
        assert!(store.export_theme(&definition, &path).is_err());

        data.preferences.theme_id.clone_from(&imported.id);
        data.preferences.accent = imported.seed;
        data.preferences.custom_themes.push(imported);
        store.save(&data).unwrap();
        let backup = profile.path().join("backup.json");
        store.backup(&data, &backup).unwrap();
        assert_eq!(Store::read(&backup).unwrap().preferences, data.preferences);
        drop(store);
        let (_, reopened, _) = Store::open_dir(profile.path()).unwrap();
        assert_eq!(reopened.preferences, data.preferences);
    }

    #[test]
    fn welcome_tour_is_only_pending_on_a_new_profile() {
        let existing = tempfile::tempdir().unwrap();
        let database_path = existing.path().join("study-data-rust.db");
        database::write_file(&database_path, &Data::default()).unwrap();
        let connection = database::open_live(&database_path).unwrap();
        connection
            .execute(
                "UPDATE profile SET preferences = json_remove(preferences, '$.welcomeTourPending')",
                [],
            )
            .unwrap();
        drop(connection);
        let (_, existing_data, _) = Store::open_dir(existing.path()).unwrap();
        assert!(!existing_data.preferences.welcome_tour_pending);

        let fresh = tempfile::tempdir().unwrap();
        let (store, data, _) = Store::open_dir(fresh.path()).unwrap();
        assert!(data.preferences.welcome_tour_pending);
        drop(store);
        let (store, mut data, _) = Store::open_dir(fresh.path()).unwrap();
        assert!(data.preferences.welcome_tour_pending);
        data.preferences.welcome_tour_pending = false;
        store.save(&data).unwrap();
        drop(store);
        let (_, data, _) = Store::open_dir(fresh.path()).unwrap();
        assert!(!data.preferences.welcome_tour_pending);
    }

    #[test]
    fn legacy_data_is_imported_and_customized_backups_restore() {
        let profile = tempfile::tempdir().unwrap();
        let legacy = profile.path().join("study-data.json");
        let old = br#"{
            "version":1,
            "pillars":[{"id":"00000000-0000-0000-0000-000000000001","name":"Systems","description":"Memory","color":0,"folder":"","archived":false}],
            "tasks":[{"id":"00000000-0000-0000-0000-000000000002","pillarId":"00000000-0000-0000-0000-000000000001","title":"Read chapter","description":"","notes":"","priority":"High","status":"InProgress","due":"2025-02-02"}],
            "resources":[],
            "sessions":[{"id":"00000000-0000-0000-0000-000000000003","pillarId":"00000000-0000-0000-0000-000000000001","start":"2025-02-01T09:30:00.1234567+02:00","end":"2025-02-01T09:35:00.1234567+02:00","intention":"","taskId":"00000000-0000-0000-0000-000000000002","taskTitle":"Read chapter","resourceId":null,"resourceTitle":"","spans":[{"start":"2025-02-01T09:30:00.1234567+02:00","end":"2025-02-01T09:35:00.1234567+02:00","seconds":300}],"source":"Timer"}],
            "settings":{"focusMinutes":30,"breakMinutes":8,"alerts":false,"weeklyMinutes":420,"dayMinutes":[60,60,60,60,60,60,60]},
            "pending":null
        }"#;
        fs::write(&legacy, old).unwrap();
        let (store, mut data, migrated) = Store::open_dir(profile.path()).unwrap();
        assert!(migrated);
        assert!(!data.preferences.welcome_tour_pending);
        assert_eq!(data.version, DATA_VERSION);
        assert_eq!(data.task_name(&data.sessions[0]), "Read chapter");
        assert_eq!(data.sessions[0].seconds(), 300.0);
        assert_eq!(data.settings.focus_minutes, 30);
        assert_eq!(data.preferences.theme_id, theme::DEFAULT_ID);
        assert_eq!(fs::read(&legacy).unwrap(), old);
        assert!(Store::open_dir(profile.path()).is_err());

        data.preferences.theme = Theme::Dark;
        data.preferences.theme_id = "Ocean".into();
        data.preferences.density = Density::Compact;
        data.preferences.presets = [5, 15, 40];
        data.preferences.plan_presets = [20, 40, 80];
        let backup = profile.path().join("backup.json");
        store.backup(&data, &backup).unwrap();
        assert!(store.backup(&data, &legacy).is_err());
        let restored = Store::read(&backup).unwrap();
        assert!(!fs::read_to_string(&backup).unwrap().contains("resource"));
        assert_eq!(restored.preferences, data.preferences);
        store.save(&restored).unwrap();
        let export = profile.path().join("history.csv");
        store.export(&restored, &export).unwrap();
        let contents = fs::read_to_string(export).unwrap();
        assert!(contents.contains(",5.00,,Read chapter,Timer"));
        drop(store);
        let (_, reopened, migrated) = Store::open_dir(profile.path()).unwrap();
        assert!(!migrated);
        assert_eq!(reopened.preferences, data.preferences);
    }

    #[test]
    fn dated_interests_survive_reopen_and_database_round_trip() {
        let profile = tempfile::tempdir().unwrap();
        let (store, mut data, _) = Store::open_dir(profile.path()).unwrap();
        let id = Id::new_v4();
        data.pillars.push(crate::model::Pillar {
            id,
            name: "Systems".into(),
            description: String::new(),
            color: 0,
            custom_color: None,
            folder: String::new(),
            archived: false,
        });
        store.save(&data).unwrap();
        let first: NaiveDate = "2026-11-09".parse().unwrap();
        let second = first.succ_opt().unwrap();
        let third = second.succ_opt().unwrap();
        store
            .connection
            .execute_batch("DROP TABLE daily_plan_minutes;")
            .unwrap();
        store
            .connection
            .execute(
                "INSERT INTO daily_interests VALUES (?1, ?2, 1, 0)",
                rusqlite::params![first.to_string(), id.to_string()],
            )
            .unwrap();
        let old = Store::import_database(&store.path).unwrap();
        assert_eq!(old.daily_interests[&first][&id].planned_minutes, 0);
        let done = DailyInterest {
            selected: true,
            done: true,
            planned_minutes: 60,
        };
        let pending = DailyInterest {
            selected: true,
            done: false,
            planned_minutes: 25,
        };
        store.set_interest(first, id, Some(done)).unwrap();
        store.set_interest(second, id, Some(pending)).unwrap();
        store.set_interest(second, id, None).unwrap();
        store.set_interest(second, id, Some(pending)).unwrap();
        assert!(store.export_database(&data, &store.path).is_err());
        drop(store);

        let (store, reopened, _) = Store::open_dir(profile.path()).unwrap();
        assert_eq!(reopened.daily_interests[&first][&id], done);
        assert_eq!(reopened.daily_interests[&second][&id], pending);
        assert!(!reopened.daily_interests.contains_key(&third));
        let path = profile.path().join("export.db");
        store.export_database(&reopened, &path).unwrap();
        assert!(fs::read(&path).unwrap().starts_with(b"SQLite format 3\0"));
        let imported = Store::import_database(&path).unwrap();
        assert_eq!(imported.daily_interests, reopened.daily_interests);
        let backup = profile.path().join("timed-plan.json");
        store.backup(&reopened, &backup).unwrap();
        assert_eq!(
            Store::read(&backup).unwrap().daily_interests,
            reopened.daily_interests
        );
        assert_eq!(imported.pillars[0].id, id);
    }

    #[test]
    fn breaks_round_trip_from_an_older_profile_without_counting_as_study() {
        let profile = tempfile::tempdir().unwrap();
        let (store, _, _) = Store::open_dir(profile.path()).unwrap();
        store
            .connection
            .execute_batch("DROP TABLE study_breaks;")
            .unwrap();
        assert!(
            Store::import_database(&store.path)
                .unwrap()
                .breaks
                .is_empty()
        );
        drop(store);

        let (store, mut data, _) = Store::open_dir(profile.path()).unwrap();
        let start = crate::model::now();
        let entry = crate::model::StudyBreak {
            id: Id::new_v4(),
            start,
            end: start + chrono::Duration::minutes(6),
        };
        data.breaks.push(entry.clone());
        store.save(&data).unwrap();
        drop(store);

        let (store, reopened, _) = Store::open_dir(profile.path()).unwrap();
        assert_eq!(reopened.breaks, [entry.clone()]);
        assert_eq!(reopened.total(start, entry.end), 0.0);
        let export = profile.path().join("breaks.db");
        store.export_database(&reopened, &export).unwrap();
        assert_eq!(
            Store::import_database(&export).unwrap().breaks,
            reopened.breaks
        );
        let backup = profile.path().join("breaks.json");
        store.backup(&reopened, &backup).unwrap();
        assert_eq!(Store::read(&backup).unwrap().breaks, reopened.breaks);
    }

    #[test]
    fn imports_legacy_sqlite_records_and_ignores_obsolete_tables() {
        let profile = tempfile::tempdir().unwrap();
        let path = profile.path().join("legacy.db");
        let connection = Connection::open(&path).unwrap();
        connection.execute_batch("
            CREATE TABLE Pillars (Id INTEGER, Name TEXT, Description TEXT, FolderDisplayPath TEXT);
            INSERT INTO Pillars VALUES (3, 'Systems', 'Memory', 'C:\\Study');
            CREATE TABLE StudyTasks (Id INTEGER, PillarId INTEGER, Title TEXT, Description TEXT, Notes TEXT, Priority INTEGER, Status INTEGER, DueUtc TEXT);
            INSERT INTO StudyTasks VALUES (6, 3, 'Review chapter', '', 'Read again', 1, 2, NULL);
            CREATE TABLE StudySessions (Id INTEGER, PillarId INTEGER, StartUtc TEXT, EndUtc TEXT, DurationSeconds INTEGER, IsCompleted INTEGER, Note TEXT, TaskId INTEGER);
            INSERT INTO StudySessions VALUES (10, 3, '2025-02-01T09:30:00.1234567+02:00', '2025-02-01T09:40:00.1234567+02:00', 300, 1, 'Chapter 1', 6);
            CREATE TABLE DailyGoals (DayOfWeek INTEGER, TargetHours REAL);
            INSERT INTO DailyGoals VALUES (0, 2), (1, 1);
            CREATE TABLE WeeklyGoals (Id INTEGER, WeeklyTargetHours REAL);
            INSERT INTO WeeklyGoals VALUES (1, 12);
            CREATE TABLE Settings (Key TEXT, Value TEXT);
            INSERT INTO Settings VALUES ('DefaultCountdownMinutes', '35'), ('NotifyOnCountdownFinish', '0');
        ").unwrap();
        drop(connection);
        let data = Store::import_database(&path).unwrap();
        assert_eq!(data.pillars[0].folder, "C:\\Study");
        assert_eq!(data.tasks[0].status, crate::model::TaskStatus::Completed);
        assert_eq!(data.task_name(&data.sessions[0]), "Review chapter");
        assert_eq!(data.sessions[0].seconds(), 300.0);
        assert_eq!(data.settings.day_minutes[6], 120);
        assert_eq!(data.settings.day_minutes[0], 60);
        assert_eq!(data.settings.weekly_minutes, 720);
        assert_eq!(data.settings.focus_minutes, 35);
        assert!(!data.settings.alerts);
    }
}
