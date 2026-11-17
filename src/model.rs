use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, Days, FixedOffset, Local, NaiveDate, TimeZone, Timelike};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub type Timestamp = DateTime<FixedOffset>;
pub type Id = Uuid;
pub const DATA_VERSION: u8 = 3;

macro_rules! choices {
    ($name:ident, $default:ident; $($value:ident => $label:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        pub enum $name { $($value),+ }
        impl Default for $name { fn default() -> Self { Self::$default } }
        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$value),+];
            pub fn label(self) -> &'static str { match self { $(Self::$value => $label),+ } }
        }
    };
}

choices!(Priority, Normal; Low => "Low", Normal => "Normal", High => "High");
choices!(TaskStatus, ToDo; ToDo => "To do", InProgress => "In progress", Completed => "Completed");
choices!(FocusMode, Stopwatch; Stopwatch => "Count up", Countdown => "Count down", DailyTarget => "Today’s goal");
choices!(Theme, System; System => "System", Light => "Light", Dark => "Dark");
choices!(Density, Comfortable; Comfortable => "Comfortable", Compact => "Compact");
choices!(Language, English; English => "English", Arabic => "العربية");
choices!(TimeFormat, Hours24; Hours24 => "24-hour", Hours12 => "12-hour");
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlertSound {
    #[default]
    #[serde(rename = "System", alias = "Alarm")]
    Alarm,
    Chime,
    Bell,
}

impl AlertSound {
    pub const ALL: &'static [Self] = &[Self::Alarm, Self::Chime, Self::Bell];

    pub fn label(self) -> &'static str {
        match self {
            Self::Alarm => "Pulse alarm",
            Self::Chime => "Soft chime",
            Self::Bell => "Double bell",
        }
    }
}
choices!(AtZero, Ask; Ask => "Show finish and keep studying", Pause => "Pause and show choices", CountUp => "Keep studying and count up");
choices!(HomePage, Dashboard; Dashboard => "Today", Activity => "Study history", Workspace => "Tasks", Roadmap => "Subjects");

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pillar {
    pub id: Id,
    pub name: String,
    pub description: String,
    pub color: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_color: Option<[u8; 3]>,
    pub folder: String,
    pub archived: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudyTask {
    pub id: Id,
    pub pillar_id: Id,
    pub title: String,
    pub description: String,
    pub notes: String,
    pub priority: Priority,
    pub status: TaskStatus,
    pub due: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    #[serde(default)]
    pub language: Language,
    #[serde(default)]
    pub welcome_tour_pending: bool,
    pub theme: Theme,
    #[serde(rename = "palette", default = "default_theme_id")]
    pub theme_id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom_themes: Vec<crate::theme::Definition>,
    pub accent: [u8; 3],
    pub scale_percent: u16,
    pub density: Density,
    pub time_format: TimeFormat,
    pub week_start: u8,
    pub home_page: HomePage,
    pub focus_mode: FocusMode,
    pub presets: [u16; 3],
    #[serde(default = "default_plan_presets")]
    pub plan_presets: [u16; 3],
    pub alert_sound: AlertSound,
    pub at_zero: AtZero,
    pub offer_break: bool,
    pub checkpoint_seconds: u8,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: Language::English,
            welcome_tour_pending: false,
            theme: Theme::System,
            theme_id: default_theme_id(),
            custom_themes: Vec::new(),
            accent: crate::theme::Registry::default_theme().seed,
            scale_percent: 100,
            density: Density::Comfortable,
            time_format: TimeFormat::Hours24,
            week_start: 0,
            home_page: HomePage::Dashboard,
            focus_mode: FocusMode::Stopwatch,
            presets: [15, 25, 50],
            plan_presets: default_plan_presets(),
            alert_sound: AlertSound::default(),
            at_zero: AtZero::Ask,
            offer_break: true,
            checkpoint_seconds: 5,
        }
    }
}

fn default_plan_presets() -> [u16; 3] {
    [25, 50, 60]
}

fn default_theme_id() -> String {
    crate::theme::DEFAULT_ID.to_owned()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub focus_minutes: u16,
    pub break_minutes: u16,
    pub alerts: bool,
    pub weekly_minutes: u16,
    pub day_minutes: [u16; 7],
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            focus_minutes: 25,
            break_minutes: 5,
            alerts: true,
            weekly_minutes: 420,
            day_minutes: [60; 7],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActiveSpan {
    pub start: Timestamp,
    pub end: Timestamp,
    pub seconds: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: Id,
    pub pillar_id: Id,
    pub start: Timestamp,
    pub end: Timestamp,
    pub intention: String,
    pub task_id: Option<Id>,
    pub task_title: String,
    pub spans: Vec<ActiveSpan>,
    pub source: String,
}

impl Session {
    pub fn seconds(&self) -> f64 {
        self.spans.iter().map(|span| span.seconds).sum()
    }

    pub fn between(&self, start: Timestamp, end: Timestamp) -> f64 {
        self.spans
            .iter()
            .map(|span| {
                let lower = start.max(span.start);
                let upper = end.min(span.end);
                if lower >= upper {
                    0.0
                } else {
                    span.seconds * seconds_between(lower, upper)
                        / seconds_between(span.start, span.end)
                }
            })
            .sum()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pending {
    pub session: Session,
    pub mode: FocusMode,
    pub target_minutes: u16,
    pub continuing: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudyBreak {
    pub id: Id,
    pub start: Timestamp,
    pub end: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyInterest {
    pub selected: bool,
    pub done: bool,
    #[serde(default)]
    pub planned_minutes: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Data {
    pub version: u8,
    pub pillars: Vec<Pillar>,
    pub tasks: Vec<StudyTask>,
    pub sessions: Vec<Session>,
    #[serde(default)]
    pub breaks: Vec<StudyBreak>,
    pub settings: Settings,
    pub pending: Option<Pending>,
    #[serde(default)]
    pub preferences: Preferences,
    #[serde(default)]
    pub daily_interests: BTreeMap<NaiveDate, BTreeMap<Id, DailyInterest>>,
}

impl Default for Data {
    fn default() -> Self {
        Self {
            version: DATA_VERSION,
            pillars: vec![],
            tasks: vec![],
            sessions: vec![],
            breaks: vec![],
            settings: Settings::default(),
            pending: None,
            preferences: Preferences::default(),
            daily_interests: BTreeMap::new(),
        }
    }
}

impl Data {
    pub fn pillar(&self, id: Id) -> Option<&Pillar> {
        self.pillars.iter().find(|pillar| pillar.id == id)
    }

    pub fn pillar_name(&self, id: Id) -> &str {
        self.pillar(id)
            .map_or("Unknown subject", |pillar| pillar.name.as_str())
    }

    pub fn task_name<'a>(&'a self, session: &'a Session) -> &'a str {
        self.tasks
            .iter()
            .find(|task| Some(task.id) == session.task_id && task.pillar_id == session.pillar_id)
            .map_or(&session.task_title, |task| task.title.as_str())
    }

    pub fn total(&self, start: Timestamp, end: Timestamp) -> f64 {
        self.sessions
            .iter()
            .map(|session| session.between(start, end))
            .sum()
    }

    pub fn day_total(&self, day: NaiveDate) -> f64 {
        let (start, end) = day_range(day);
        self.total(start, end)
    }

    pub fn subject_totals(&self, range: Option<(Timestamp, Timestamp)>) -> Vec<(&Pillar, f64)> {
        let mut totals = std::collections::HashMap::<Id, f64>::new();
        for session in &self.sessions {
            let seconds = range.map_or_else(
                || session.seconds(),
                |(start, end)| session.between(start, end),
            );
            if seconds > 0.0 {
                *totals.entry(session.pillar_id).or_default() += seconds;
            }
        }
        let mut totals: Vec<_> = self
            .pillars
            .iter()
            .filter_map(|pillar| totals.get(&pillar.id).map(|&seconds| (pillar, seconds)))
            .collect();
        totals.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.name.cmp(&b.0.name)));
        totals
    }

    pub fn daily_remaining(&self) -> u16 {
        let day = today();
        (f64::from(self.settings.day_minutes[day_index(day)]) - self.day_total(day) / 60.0)
            .ceil()
            .max(0.0) as u16
    }

    pub fn days_studied(&self) -> usize {
        let mut days = std::collections::HashSet::new();
        for span in self.sessions.iter().flat_map(|session| &session.spans) {
            let mut day = span.start.with_timezone(&Local).date_naive();
            let last = (span.end - chrono::Duration::nanoseconds(1))
                .with_timezone(&Local)
                .date_naive();
            while day <= last {
                days.insert(day);
                day = add_days(day, 1);
            }
        }
        days.len()
    }
}

pub const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}
pub fn now() -> Timestamp {
    Local::now().fixed_offset()
}
pub fn day_index(day: NaiveDate) -> usize {
    day.weekday().num_days_from_monday() as usize
}

pub fn add_days(date: NaiveDate, days: i64) -> NaiveDate {
    if days >= 0 {
        date + Days::new(days as u64)
    } else {
        date - Days::new(days.unsigned_abs())
    }
}

pub fn week_start(day: NaiveDate, first_day: u8) -> NaiveDate {
    add_days(
        day,
        -((day_index(day) as i64 - i64::from(first_day)).rem_euclid(7)),
    )
}

pub fn day_start(day: NaiveDate) -> Timestamp {
    let midnight = day.and_hms_opt(0, 0, 0).expect("midnight");
    // Some time zones skip midnight during a clock change.
    for minutes in 0..(24 * 60) {
        let local = midnight + chrono::Duration::minutes(minutes);
        if let Some(stamp) = Local.from_local_datetime(&local).earliest() {
            return stamp.fixed_offset();
        }
    }
    day_start(add_days(day, 1))
}

pub fn day_range(day: NaiveDate) -> (Timestamp, Timestamp) {
    (day_start(day), day_start(add_days(day, 1)))
}

pub fn seconds_between(start: Timestamp, end: Timestamp) -> f64 {
    (end - start).as_seconds_f64()
}

pub fn duration(seconds: f64) -> String {
    let seconds = seconds as u64;
    if crate::locale::rtl() {
        return match seconds {
            0 => "0 د".into(),
            1..=59 => format!("{seconds} ث"),
            60..=3599 => format!("{} د", seconds / 60),
            _ if seconds % 3600 < 60 => format!("{} س", seconds / 3600),
            _ => format!("{} س {} د", seconds / 3600, seconds / 60 % 60),
        };
    }
    match seconds {
        0 => "0m".into(),
        1..=59 => format!("{seconds}s"),
        60..=3599 => format!("{}m", seconds / 60),
        _ => format!("{}h {:02}m", seconds / 3600, seconds / 60 % 60),
    }
}

pub fn clock(seconds: f64) -> String {
    let seconds = seconds as u64;
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

pub fn time_label(stamp: Timestamp, format: TimeFormat) -> String {
    let stamp = stamp.with_timezone(&Local);
    let pattern = match (format, stamp.second() == 0) {
        (TimeFormat::Hours24, true) => "%H:%M",
        (TimeFormat::Hours24, false) => "%H:%M:%S",
        (TimeFormat::Hours12, true) => "%I:%M %p",
        (TimeFormat::Hours12, false) => "%I:%M:%S %p",
    };
    let time = stamp.format(pattern).to_string();
    if crate::locale::rtl() && format == TimeFormat::Hours12 {
        time.replace("AM", "ص").replace("PM", "م")
    } else {
        time
    }
}
