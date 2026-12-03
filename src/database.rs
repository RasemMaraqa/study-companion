use std::{fs::File, io, path::Path};

use atomicwrites::{AllowOverwrite, AtomicFile};
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime};
use rusqlite::{Connection, OpenFlags, Row, params};
use serde::{Serialize, de::DeserializeOwned};
use uuid::Uuid;

use crate::{
    model::{
        ActiveSpan, DATA_VERSION, DailyInterest, Data, FocusMode, Id, Pending, Pillar, Priority,
        Session, StudyTask, TaskStatus, Timestamp,
    },
    storage::Result,
};

const APPLICATION_ID: u32 = 0x53544350;
const FORMAT_VERSION: u32 = 1;
const BREAKS_SCHEMA: &str =
    "CREATE TABLE IF NOT EXISTS study_breaks (id TEXT NOT NULL UNIQUE, record TEXT NOT NULL);";
const PLAN_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS daily_plan_minutes (
    local_date TEXT NOT NULL,
    pillar_id TEXT NOT NULL,
    minutes INTEGER NOT NULL CHECK (minutes BETWEEN 1 AND 1440),
    PRIMARY KEY (local_date, pillar_id)
);";
const SCHEMA: &str = "
    CREATE TABLE profile (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        data_version INTEGER NOT NULL,
        settings TEXT NOT NULL,
        preferences TEXT NOT NULL,
        pending TEXT
    );
    CREATE TABLE pillars (id TEXT NOT NULL UNIQUE, record TEXT NOT NULL);
    CREATE TABLE tasks (id TEXT NOT NULL UNIQUE, record TEXT NOT NULL);
    CREATE TABLE sessions (id TEXT NOT NULL UNIQUE, record TEXT NOT NULL);
    CREATE TABLE daily_interests (
        local_date TEXT NOT NULL,
        pillar_id TEXT NOT NULL REFERENCES pillars(id),
        selected INTEGER NOT NULL CHECK (selected IN (0, 1)),
        done INTEGER NOT NULL CHECK (done IN (0, 1)),
        PRIMARY KEY (local_date, pillar_id)
    );";

pub fn open_live(path: &Path) -> Result<Connection> {
    let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    configure(&connection)?;
    Ok(connection)
}

fn configure(connection: &Connection) -> rusqlite::Result<()> {
    connection.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON;")
}

pub fn write_file(path: &Path, data: &Data) -> Result<()> {
    let directory = tempfile::tempdir_in(path.parent().ok_or("Choose a database filename.")?)?;
    let staged = directory.path().join("profile.db");
    {
        let connection = Connection::open(&staged)?;
        configure(&connection)?;
        connection.execute_batch(SCHEMA)?;
        connection.pragma_update(None, "application_id", APPLICATION_ID)?;
        connection.pragma_update(None, "user_version", FORMAT_VERSION)?;
        save(&connection, data)?;
    }
    AtomicFile::new(path, AllowOverwrite)
        .write(|destination| io::copy(&mut File::open(&staged)?, destination).map(|_| ()))?;
    Ok(())
}

pub fn read_file(path: &Path) -> Result<Data> {
    let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    configure(&connection)?;
    let transaction = connection.unchecked_transaction()?;
    let application_id =
        transaction.pragma_query_value(None, "application_id", |row| row.get::<_, u32>(0))?;
    if application_id == APPLICATION_ID {
        read_live(&transaction)
    } else if application_id == 0
        && has_table(&transaction, "Pillars")?
        && has_table(&transaction, "StudySessions")?
    {
        read_legacy(&transaction)
    } else {
        Err(
            "Choose a SQLite database exported by Study Companion or its earlier Windows version."
                .into(),
        )
    }
}

pub fn read_live(connection: &Connection) -> Result<Data> {
    let id = connection.pragma_query_value(None, "application_id", |row| row.get::<_, u32>(0))?;
    let version =
        connection.pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))?;
    if id != APPLICATION_ID || version != FORMAT_VERSION {
        return Err("This Study Companion database format is unsupported.".into());
    }
    let (version, settings, preferences, pending): (u8, String, String, Option<String>) =
        connection.query_row(
            "SELECT data_version, settings, preferences, pending FROM profile WHERE id = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )?;
    let workspace = if has_table(connection, "study_workspace")? {
        let json: String =
            connection.query_row("SELECT record FROM study_workspace WHERE id=1", [], |r| {
                r.get(0)
            })?;
        serde_json::from_str(&json)?
    } else {
        crate::study::StudyWorkspace::default()
    };
    let mut data = Data {
        workspace,
        version,
        settings: serde_json::from_str(&settings)?,
        preferences: serde_json::from_str(&preferences)?,
        pending: pending.as_deref().map(serde_json::from_str).transpose()?,
        pillars: read_records(connection, "SELECT record FROM pillars ORDER BY rowid")?,
        tasks: read_records(connection, "SELECT record FROM tasks ORDER BY rowid")?,
        sessions: read_records(connection, "SELECT record FROM sessions ORDER BY rowid")?,
        breaks: if has_table(connection, "study_breaks")? {
            read_records(connection, "SELECT record FROM study_breaks ORDER BY rowid")?
        } else {
            Vec::new()
        },
        daily_interests: Default::default(),
    };
    let plan_query = if has_table(connection, "daily_plan_minutes")? {
        "SELECT local_date, pillar_id, selected, done, COALESCE(minutes, 0)
         FROM daily_interests LEFT JOIN daily_plan_minutes USING (local_date, pillar_id)"
    } else {
        "SELECT local_date, pillar_id, selected, done, 0 FROM daily_interests"
    };
    let entries = rows(connection, plan_query, |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, u16>(4)?,
        ))
    })?;
    for (day, pillar, selected, done, planned_minutes) in entries {
        if !matches!(selected, 0 | 1) || !matches!(done, 0 | 1) {
            return Err("The database contains an invalid daily interest.".into());
        }
        data.daily_interests
            .entry(day.parse()?)
            .or_default()
            .insert(
                pillar.parse()?,
                DailyInterest {
                    selected: selected == 1,
                    done: done == 1,
                    planned_minutes,
                },
            );
    }
    Ok(data)
}

pub fn save(connection: &Connection, data: &Data) -> Result<()> {
    let transaction = connection.unchecked_transaction()?;
    transaction.execute_batch("CREATE TABLE IF NOT EXISTS study_workspace (id INTEGER PRIMARY KEY CHECK(id=1), record TEXT NOT NULL);")?;
    transaction.execute("INSERT INTO study_workspace VALUES (1, ?1) ON CONFLICT(id) DO UPDATE SET record=excluded.record", [serde_json::to_string(&data.workspace)?])?;
    transaction.execute_batch(BREAKS_SCHEMA)?;
    transaction.execute_batch(PLAN_SCHEMA)?;
    transaction.execute(
        "INSERT INTO profile (id, data_version, settings, preferences, pending) VALUES (1, ?1, ?2, ?3, ?4)
         ON CONFLICT(id) DO UPDATE SET data_version=excluded.data_version, settings=excluded.settings,
           preferences=excluded.preferences, pending=excluded.pending",
        params![
            DATA_VERSION, serde_json::to_string(&data.settings)?, serde_json::to_string(&data.preferences)?,
            data.pending.as_ref().map(serde_json::to_string).transpose()?,
        ],
    )?;
    transaction.execute_batch("DELETE FROM daily_interests; DELETE FROM daily_plan_minutes; DELETE FROM sessions; DELETE FROM study_breaks; DELETE FROM tasks; DELETE FROM pillars;")?;
    save_records(
        &transaction,
        "INSERT INTO pillars VALUES (?1, ?2)",
        &data.pillars,
        |p| p.id,
    )?;
    save_records(
        &transaction,
        "INSERT INTO tasks VALUES (?1, ?2)",
        &data.tasks,
        |t| t.id,
    )?;
    save_records(
        &transaction,
        "INSERT INTO sessions VALUES (?1, ?2)",
        &data.sessions,
        |s| s.id,
    )?;
    save_records(
        &transaction,
        "INSERT INTO study_breaks VALUES (?1, ?2)",
        &data.breaks,
        |entry| entry.id,
    )?;
    {
        let mut insert =
            transaction.prepare("INSERT INTO daily_interests VALUES (?1, ?2, ?3, ?4)")?;
        let mut plan = transaction.prepare("INSERT INTO daily_plan_minutes VALUES (?1, ?2, ?3)")?;
        for (day, interests) in &data.daily_interests {
            let day = day.to_string();
            for (id, interest) in interests {
                insert.execute(params![
                    day,
                    id.to_string(),
                    interest.selected,
                    interest.done
                ])?;
                if interest.planned_minutes > 0 {
                    plan.execute(params![day, id.to_string(), interest.planned_minutes])?;
                }
            }
        }
    }
    transaction.commit()?;
    Ok(())
}

pub fn save_pending(connection: &Connection, pending: &Pending) -> Result<()> {
    connection.execute(
        "UPDATE profile SET pending=?1 WHERE id=1",
        [serde_json::to_string(pending)?],
    )?;
    Ok(())
}

pub fn set_interest(
    connection: &Connection,
    day: NaiveDate,
    id: Id,
    interest: Option<DailyInterest>,
) -> Result<()> {
    let day = day.to_string();
    let pillar = id.to_string();
    let transaction = connection.unchecked_transaction()?;
    transaction.execute_batch(PLAN_SCHEMA)?;
    if let Some(interest) = interest {
        transaction.execute(
            "INSERT INTO daily_interests VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(local_date, pillar_id) DO UPDATE SET selected=excluded.selected, done=excluded.done",
            params![day, pillar, interest.selected, interest.done],
        )?;
    } else {
        transaction.execute(
            "DELETE FROM daily_interests WHERE local_date=?1 AND pillar_id=?2",
            params![day, pillar],
        )?;
    }
    let minutes = interest.map_or(0, |entry| entry.planned_minutes);
    if minutes > 0 {
        transaction.execute(
            "INSERT INTO daily_plan_minutes VALUES (?1, ?2, ?3)
             ON CONFLICT(local_date, pillar_id) DO UPDATE SET minutes=excluded.minutes",
            params![day, pillar, minutes],
        )?;
    } else {
        transaction.execute(
            "DELETE FROM daily_plan_minutes WHERE local_date=?1 AND pillar_id=?2",
            params![day, pillar],
        )?;
    }
    transaction.commit()?;
    Ok(())
}

fn rows<T>(
    connection: &Connection,
    sql: &str,
    map: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> rusqlite::Result<Vec<T>> {
    connection.prepare(sql)?.query_map([], map)?.collect()
}

fn read_records<T: DeserializeOwned>(connection: &Connection, sql: &str) -> Result<Vec<T>> {
    rows(connection, sql, |row| row.get::<_, String>(0))?
        .into_iter()
        .map(|record| Ok(serde_json::from_str(&record)?))
        .collect()
}

fn save_records<T: Serialize>(
    connection: &Connection,
    sql: &str,
    records: &[T],
    id: impl Fn(&T) -> Id,
) -> Result<()> {
    let mut insert = connection.prepare(sql)?;
    for record in records {
        insert.execute(params![
            id(record).to_string(),
            serde_json::to_string(record)?
        ])?;
    }
    Ok(())
}

fn has_table(connection: &Connection, name: &str) -> rusqlite::Result<bool> {
    connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name=?1 COLLATE NOCASE)",
        [name],
        |row| row.get(0),
    )
}

fn has_column(connection: &Connection, table: &str, column: &str) -> rusqlite::Result<bool> {
    connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name=?2 COLLATE NOCASE)",
        [table, column],
        |row| row.get(0),
    )
}

fn legacy_id(table: &str, id: i64) -> Id {
    Uuid::new_v5(
        &Uuid::NAMESPACE_URL,
        format!("study-companion/legacy/{table}/{id}").as_bytes(),
    )
}

fn legacy_time(text: &str) -> Result<Timestamp> {
    if let Ok(time) = DateTime::parse_from_rfc3339(text) {
        return Ok(time);
    }
    for format in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M:%S%.f"] {
        if let Ok(time) = NaiveDateTime::parse_from_str(text, format) {
            return Ok(time.and_utc().fixed_offset());
        }
    }
    Err("The legacy database contains an invalid study timestamp.".into())
}

fn read_legacy(connection: &Connection) -> Result<Data> {
    let mut data = Data::default();
    let folder = if has_column(connection, "Pillars", "FolderDisplayPath")? {
        "FolderDisplayPath"
    } else {
        "''"
    };
    let pillars = rows(
        connection,
        &format!("SELECT Id, Name, Description, {folder} FROM Pillars ORDER BY Id"),
        |r| Ok((r.get::<_, i64>(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    for (color, (id, name, description, folder)) in pillars.into_iter().enumerate() {
        data.pillars.push(Pillar {
            id: legacy_id("pillar", id),
            name,
            description,
            color,
            custom_color: None,
            folder,
            archived: false,
        });
    }
    if has_table(connection, "StudyTasks")? {
        let notes = if has_column(connection, "StudyTasks", "Notes")? {
            "Notes"
        } else {
            "''"
        };
        let tasks = rows(
            connection,
            &format!(
                "SELECT Id, PillarId, Title, Description, {notes}, Priority, Status, DueUtc FROM StudyTasks ORDER BY Id"
            ),
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get::<_, u8>(5)?,
                    r.get::<_, u8>(6)?,
                    r.get::<_, Option<String>>(7)?,
                ))
            },
        )?;
        for (id, pillar, title, description, notes, priority, status, due) in tasks {
            let due = due
                .as_deref()
                .map(legacy_time)
                .transpose()?
                .map(|time| time.with_timezone(&Local).date_naive());
            data.tasks.push(StudyTask {
                id: legacy_id("task", id),
                pillar_id: legacy_id("pillar", pillar),
                title,
                description,
                notes,
                due,
                priority: *Priority::ALL
                    .get(usize::from(priority))
                    .ok_or("Invalid legacy task priority.")?,
                status: *TaskStatus::ALL
                    .get(usize::from(status))
                    .ok_or("Invalid legacy task status.")?,
            });
        }
    }

    let note = if has_column(connection, "StudySessions", "Note")? {
        "Note"
    } else {
        "''"
    };
    let task = if has_column(connection, "StudySessions", "TaskId")? {
        "TaskId"
    } else {
        "NULL"
    };
    let sessions = rows(
        connection,
        &format!(
            "SELECT Id, PillarId, StartUtc, EndUtc, DurationSeconds, IsCompleted, {note}, {task} FROM StudySessions ORDER BY Id"
        ),
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, bool>(5)?,
                r.get(6)?,
                r.get::<_, Option<i64>>(7)?,
            ))
        },
    )?;
    for (id, pillar, start, end, seconds, completed, intention, task_id) in sessions {
        let start = legacy_time(&start)?;
        let length = chrono::Duration::try_seconds(seconds)
            .filter(|d| *d >= chrono::Duration::zero())
            .ok_or("Invalid legacy study duration.")?;
        let minimum_end = start
            .checked_add_signed(length)
            .ok_or("Invalid legacy session end.")?;
        let end = end
            .as_deref()
            .map(legacy_time)
            .transpose()?
            .unwrap_or(minimum_end)
            .max(minimum_end);
        let pillar_id = legacy_id("pillar", pillar);
        let task_id = task_id.map(|id| legacy_id("task", id));
        let task = data
            .tasks
            .iter()
            .find(|task| Some(task.id) == task_id && task.pillar_id == pillar_id);
        let spans = if seconds == 0 {
            vec![]
        } else {
            vec![ActiveSpan {
                start,
                end,
                seconds: seconds as f64,
            }]
        };
        let session = Session {
            id: legacy_id("session", id),
            pillar_id,
            start,
            end,
            intention,
            task_id: task.map(|t| t.id),
            task_title: task.map_or_else(String::new, |t| t.title.clone()),
            spans,
            source: "Imported".into(),
        };
        if completed && seconds > 0 {
            data.sessions.push(session);
        } else if !completed
            && data
                .pending
                .as_ref()
                .is_none_or(|pending| pending.session.start <= start)
        {
            data.pending = Some(Pending {
                session,
                mode: FocusMode::Stopwatch,
                target_minutes: 0,
                continuing: false,
            });
        }
    }
    read_legacy_settings(connection, &mut data)?;
    Ok(data)
}

fn read_legacy_settings(connection: &Connection, data: &mut Data) -> Result<()> {
    let to_minutes = |hours: f64, max: u16| -> Result<u16> {
        let minutes = (hours * 60.0).round();
        if (0.0..=f64::from(max)).contains(&minutes) {
            Ok(minutes as u16)
        } else {
            Err("The legacy database contains an invalid study target.".into())
        }
    };
    if has_table(connection, "WeeklyGoals")? {
        for hours in rows(
            connection,
            "SELECT WeeklyTargetHours FROM WeeklyGoals WHERE Id=1",
            |r| r.get(0),
        )? {
            data.settings.weekly_minutes = to_minutes(hours, 10080)?;
        }
    }
    if has_table(connection, "DailyGoals")? {
        for (day, hours) in rows(
            connection,
            "SELECT DayOfWeek, TargetHours FROM DailyGoals",
            |r| Ok((r.get::<_, u8>(0)?, r.get(1)?)),
        )? {
            if day > 6 {
                return Err("The legacy database contains an invalid day of the week.".into());
            }
            // The legacy .NET convention starts with Sunday. This app stores Monday first.
            data.settings.day_minutes[(usize::from(day) + 6) % 7] = to_minutes(hours, 1440)?;
        }
    }
    if has_table(connection, "Settings")? {
        let settings = rows(
            connection,
            "SELECT Key, Value FROM Settings WHERE Key IN ('DefaultCountdownMinutes','NotifyOnCountdownFinish')",
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )?;
        for (key, value) in settings {
            if key == "DefaultCountdownMinutes" {
                data.settings.focus_minutes = value.parse()?;
            } else {
                data.settings.alerts = value == "1" || value.eq_ignore_ascii_case("true");
            }
        }
    }
    Ok(())
}
