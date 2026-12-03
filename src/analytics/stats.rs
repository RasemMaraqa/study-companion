use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{Datelike, Duration, Local, NaiveDate, TimeZone, Timelike};

use crate::model::{self, Data, Id, Timestamp, add_days};

pub const MIN_YEAR: i32 = 1900;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub start: NaiveDate,
    pub end: NaiveDate,
}

impl Range {
    pub fn new(start: NaiveDate, end: NaiveDate) -> Self {
        Self { start, end }
    }

    pub fn days(self) -> i64 {
        (self.end - self.start).num_days().max(0)
    }

    pub fn elapsed(self, today: NaiveDate) -> Self {
        Self::new(self.start, self.end.min(add_days(today, 1)))
    }
}

pub fn year_start(year: i32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, 1, 1).expect("supported year")
}

pub fn month_start(day: NaiveDate) -> NaiveDate {
    day.with_day(1).expect("start of month")
}

pub fn shift_month(day: NaiveDate, offset: i32) -> NaiveDate {
    let month = day.year() * 12 + day.month0() as i32 + offset;
    NaiveDate::from_ymd_opt(month.div_euclid(12), month.rem_euclid(12) as u32 + 1, 1)
        .expect("supported month")
}

pub fn comparison_ranges(current: Range, previous: Range) -> Option<(Range, Range)> {
    let days = current.days().min(previous.days());
    (days > 0).then(|| {
        (
            Range::new(current.start, add_days(current.start, days)),
            Range::new(previous.start, add_days(previous.start, days)),
        )
    })
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Aggregation {
    #[default]
    Auto,
    Day,
    Week,
    Month,
    Year,
}

impl Aggregation {
    pub const ALL: &[Self] = &[Self::Auto, Self::Day, Self::Week, Self::Month, Self::Year];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Automatic",
            Self::Day => "Daily",
            Self::Week => "Weekly",
            Self::Month => "Monthly",
            Self::Year => "Yearly",
        }
    }

    pub fn effective(self, range: Range) -> Self {
        let days = range.days();
        match self {
            Self::Auto if days <= 35 => Self::Day,
            Self::Auto if days <= 112 => Self::Week,
            Self::Auto if days <= 1096 => Self::Month,
            Self::Day if days > 366 => Self::Week.effective(range),
            Self::Week if days > 2557 => Self::Month.effective(range),
            Self::Month if days > 10957 => Self::Year,
            Self::Auto => Self::Year,
            _ => self,
        }
    }

    fn next(self, date: NaiveDate, week_start: u8) -> NaiveDate {
        match self {
            Self::Day => add_days(date, 1),
            Self::Week => add_days(model::week_start(date, week_start), 7),
            Self::Month => shift_month(date, 1),
            Self::Year => year_start(date.year() + 1),
            Self::Auto => unreachable!(),
        }
    }
}

#[derive(Default)]
pub struct Index {
    days: BTreeMap<NaiveDate, Day>,
    sessions: Vec<Id>,
    last_subject: HashMap<Id, NaiveDate>,
}

#[derive(Default)]
pub struct Day {
    sessions: BTreeMap<usize, Slice>,
    pub seconds: f64,
}

struct Slice {
    seconds: f64,
    first: Timestamp,
    last: Timestamp,
    hours: [f64; 24],
}

impl Slice {
    fn new(first: Timestamp, last: Timestamp) -> Self {
        Self {
            seconds: 0.0,
            first,
            last,
            hours: [0.0; 24],
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Subject {
    pub seconds: f64,
    pub sessions: usize,
    pub last: Option<NaiveDate>,
}

#[derive(Default)]
pub struct Summary {
    pub seconds: f64,
    pub active: usize,
    pub sessions: usize,
    pub sessions_per_day: f64,
    pub median_day: f64,
    pub median_session: f64,
    pub seconds_by_day: BTreeMap<NaiveDate, f64>,
    pub subjects: HashMap<Id, Subject>,
    pub hours: [f64; 24],
    pub weekdays: [f64; 7],
    pub histogram: [usize; 5],
    pub last: Option<(NaiveDate, Timestamp, f64)>,
    pub schedule: Option<(u32, u32)>,
}

impl Summary {
    pub fn parts_of_day(&self) -> [f64; 4] {
        std::array::from_fn(|i| self.hours[i * 6..i * 6 + 6].iter().sum())
    }
}

pub struct Bucket {
    pub range: Range,
    pub seconds: f64,
    pub subjects: HashMap<Id, f64>,
    pub sessions: usize,
    pub active: usize,
}

pub fn ratio(numerator: f64, denominator: f64) -> f64 {
    if denominator > 0.0 {
        numerator / denominator
    } else {
        0.0
    }
}

fn local_hour_starts(day: NaiveDate) -> Vec<Timestamp> {
    let mut boundaries = Vec::with_capacity(26);
    for hour in 0..24 {
        let nominal = day.and_hms_opt(hour, 0, 0).expect("hour on calendar day");
        // Some clock changes skip a boundary, while others repeat one.
        for minute in 0..60 {
            let local = Local.from_local_datetime(&(nominal + Duration::minutes(minute)));
            if let Some(first) = local.earliest() {
                boundaries.push(first.fixed_offset());
                if let Some(last) = local.latest().filter(|last| *last != first) {
                    boundaries.push(last.fixed_offset());
                }
                break;
            }
        }
    }
    boundaries.push(model::day_range(day).1);
    boundaries.sort_unstable();
    boundaries.dedup();
    boundaries
}

impl Index {
    pub fn new(data: &Data) -> Self {
        let mut index = Self {
            sessions: data
                .sessions
                .iter()
                .map(|session| session.pillar_id)
                .collect(),
            ..Self::default()
        };
        let mut hours = HashMap::new();
        for (id, session) in data.sessions.iter().enumerate() {
            for span in &session.spans {
                let elapsed = model::seconds_between(span.start, span.end);
                if !span.seconds.is_finite() || span.seconds <= 0.0 || elapsed <= 0.0 {
                    continue;
                }
                let mut cursor = span.start;
                while cursor < span.end {
                    let date = cursor.with_timezone(&Local).date_naive();
                    let boundaries = hours.entry(date).or_insert_with(|| local_hour_starts(date));
                    let boundary = boundaries.partition_point(|&time| time <= cursor);
                    let end = span.end.min(boundaries[boundary]);
                    let seconds = span.seconds * model::seconds_between(cursor, end) / elapsed;
                    let last = index.last_subject.entry(session.pillar_id).or_insert(date);
                    *last = (*last).max(date);
                    let day = index.days.entry(date).or_default();
                    let slice = day
                        .sessions
                        .entry(id)
                        .or_insert_with(|| Slice::new(cursor, end));
                    slice.first = slice.first.min(cursor);
                    slice.last = slice.last.max(end);
                    slice.seconds += seconds;
                    slice.hours[cursor.with_timezone(&Local).hour() as usize] += seconds;
                    day.seconds += seconds;
                    cursor = end;
                }
            }
        }
        index
    }

    pub fn first(&self) -> Option<NaiveDate> {
        self.days.first_key_value().map(|(&first, _)| first)
    }

    pub fn day_total(&self, date: NaiveDate) -> f64 {
        self.days.get(&date).map_or(0.0, |day| day.seconds)
    }

    pub fn last_subject(&self, id: Id) -> Option<NaiveDate> {
        self.last_subject.get(&id).copied()
    }

    pub fn total(&self, range: Range, filter: &HashSet<Id>) -> f64 {
        if range.days() == 0 {
            return 0.0;
        }
        self.days
            .range(range.start..range.end)
            .map(|(_, day)| {
                if filter.is_empty() {
                    day.seconds
                } else {
                    day.sessions
                        .iter()
                        .filter(|(id, _)| filter.contains(&self.sessions[**id]))
                        .map(|(_, slice)| slice.seconds)
                        .sum()
                }
            })
            .sum()
    }

    pub fn summary(&self, range: Range, filter: &HashSet<Id>) -> Summary {
        let mut out = Summary::default();
        if range.days() == 0 {
            return out;
        }
        let mut selected = HashMap::<usize, (f64, Timestamp, Timestamp)>::new();
        let mut daily_sessions = 0;
        for (&date, day) in self.days.range(range.start..range.end) {
            let mut day_total = 0.0;
            for (&id, slice) in &day.sessions {
                let subject = self.sessions[id];
                if !filter.is_empty() && !filter.contains(&subject) {
                    continue;
                }
                day_total += slice.seconds;
                daily_sessions += 1;
                for (hour, value) in out.hours.iter_mut().zip(slice.hours) {
                    *hour += value;
                }
                let totals = out.subjects.entry(subject).or_default();
                totals.seconds += slice.seconds;
                totals.last = Some(date);
                let session = selected.entry(id).or_insert((0.0, slice.first, slice.last));
                session.0 += slice.seconds;
                session.1 = session.1.min(slice.first);
                session.2 = session.2.max(slice.last);
            }
            if day_total > 0.0 {
                out.seconds_by_day.insert(date, day_total);
                out.seconds += day_total;
                out.weekdays[model::day_index(date)] += day_total;
            }
        }
        out.active = out.seconds_by_day.len();
        out.sessions = selected.len();
        out.sessions_per_day = ratio(daily_sessions as f64, out.active as f64);
        out.median_day = median(
            out.seconds_by_day.values().copied().collect(),
            range.days() as usize - out.active,
        );
        let mut durations = Vec::with_capacity(selected.len());
        let mut schedules = BTreeMap::<NaiveDate, (Timestamp, Timestamp)>::new();
        for (id, (seconds, first, last)) in selected {
            out.subjects
                .get_mut(&self.sessions[id])
                .expect("observed subject")
                .sessions += 1;
            durations.push(seconds);
            let bin = [900.0, 1800.0, 3600.0, 7200.0].partition_point(|&limit| seconds >= limit);
            out.histogram[bin] += 1;
            let date = first.with_timezone(&Local).date_naive();
            let day = schedules.entry(date).or_insert((first, last));
            day.0 = day.0.min(first);
            day.1 = day.1.max(last);
            let last_day = (last - Duration::nanoseconds(1))
                .with_timezone(&Local)
                .date_naive();
            if out
                .last
                .is_none_or(|(_, time, amount)| (last, seconds) > (time, amount))
            {
                out.last = Some((last_day, last, seconds));
            }
        }
        out.median_session = median(durations, 0);
        if schedules.len() >= 3 {
            let starts = circular_time(schedules.values().map(|&(first, _)| first));
            let ends = circular_time(schedules.values().map(|&(_, last)| last));
            out.schedule = starts.zip(ends);
        }
        out
    }

    pub fn buckets(
        &self,
        range: Range,
        filter: &HashSet<Id>,
        aggregation: Aggregation,
        week_start: u8,
    ) -> Vec<Bucket> {
        let mut start = range.start;
        let mut out = Vec::new();
        while start < range.end {
            let end = aggregation.next(start, week_start).min(range.end);
            let mut bucket = Bucket {
                range: Range::new(start, end),
                seconds: 0.0,
                subjects: HashMap::new(),
                sessions: 0,
                active: 0,
            };
            let mut sessions = HashSet::new();
            for (_, day) in self.days.range(start..end) {
                let mut active = false;
                for (&id, slice) in &day.sessions {
                    let subject = self.sessions[id];
                    if filter.is_empty() || filter.contains(&subject) {
                        *bucket.subjects.entry(subject).or_default() += slice.seconds;
                        bucket.seconds += slice.seconds;
                        sessions.insert(id);
                        active = true;
                    }
                }
                bucket.active += usize::from(active);
            }
            bucket.sessions = sessions.len();
            out.push(bucket);
            start = end;
        }
        out
    }
}

fn median(mut values: Vec<f64>, zeroes: usize) -> f64 {
    let count = values.len() + zeroes;
    if count == 0 {
        return 0.0;
    }
    values.sort_unstable_by(f64::total_cmp);
    let at = |index: usize| index.checked_sub(zeroes).map_or(0.0, |index| values[index]);
    (at((count - 1) / 2) + at(count / 2)) / 2.0
}

fn circular_time(times: impl ExactSizeIterator<Item = Timestamp>) -> Option<u32> {
    let count = times.len() as f64;
    let (x, y) = times.fold((0.0, 0.0), |(x, y), time| {
        let phase = f64::from(time.with_timezone(&Local).num_seconds_from_midnight()) / 86400.0
            * std::f64::consts::TAU;
        (x + phase.cos(), y + phase.sin())
    });
    (x.hypot(y) / count >= 0.5).then(|| {
        ((y.atan2(x) / std::f64::consts::TAU * 1440.0).round() as i32).rem_euclid(1440) as u32
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ActiveSpan, Session};

    fn date(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 2, day).unwrap()
    }

    fn stamp(date: NaiveDate, hour: u32, minute: u32) -> Timestamp {
        Local
            .from_local_datetime(&date.and_hms_opt(hour, minute, 0).unwrap())
            .single()
            .unwrap()
            .fixed_offset()
    }

    fn record(subject: Id, parts: &[(Timestamp, Timestamp, f64)]) -> Session {
        Session {
            id: Id::new_v4(),
            pillar_id: subject,
            start: parts[0].0,
            end: parts.last().unwrap().1,
            intention: String::new(),
            task_id: None,
            task_title: String::new(),
            spans: parts
                .iter()
                .map(|&(start, end, seconds)| ActiveSpan {
                    start,
                    end,
                    seconds,
                })
                .collect(),
            source: "Timer".into(),
        }
    }

    #[test]
    fn spans_are_weighted_and_split_across_midnight_and_time_periods() {
        let a = Id::new_v4();
        let b = Id::new_v4();
        let data = Data {
            sessions: vec![
                record(
                    a,
                    &[(stamp(date(2), 23, 30), stamp(date(3), 0, 30), 1800.0)],
                ),
                record(
                    a,
                    &[
                        (stamp(date(3), 5, 45), stamp(date(3), 6, 15), 1800.0),
                        (stamp(date(3), 6, 45), stamp(date(3), 7, 0), 900.0),
                    ],
                ),
                record(
                    b,
                    &[(stamp(date(3), 13, 0), stamp(date(3), 13, 30), 1800.0)],
                ),
            ],
            ..Data::default()
        };
        let index = Index::new(&data);
        let range = Range::new(date(2), date(6));
        let all = index.summary(range, &HashSet::new());
        assert_eq!((all.seconds, all.sessions, all.active), (6300.0, 3, 2));
        assert_eq!(all.parts_of_day(), [1800.0, 1800.0, 1800.0, 900.0]);
        assert_eq!(all.median_day, 450.0);
        assert_eq!(all.median_session, 1800.0);
        assert_eq!(all.histogram, [0, 0, 3, 0, 0]);
        assert_eq!(all.sessions_per_day, 2.0);
        assert_eq!(all.subjects[&a].sessions, 2);
        let selected = HashSet::from([a]);
        let filtered = index.summary(range, &selected);
        let buckets = index.buckets(range, &selected, Aggregation::Day, 0);
        assert_eq!(
            (filtered.seconds, filtered.sessions, filtered.active),
            (4500.0, 2, 2)
        );
        assert_eq!(
            buckets.iter().map(|bucket| bucket.seconds).sum::<f64>(),
            filtered.seconds
        );
        assert_eq!(
            (
                buckets[0].sessions,
                buckets[1].sessions,
                buckets[2].sessions
            ),
            (1, 2, 0)
        );
        let second_day = Range::new(date(3), date(4));
        assert_eq!(
            index.summary(second_day, &selected).seconds,
            data.sessions[0].between(model::day_start(date(3)), model::day_start(date(4)),)
                + data.sessions[1].seconds()
        );
    }

    #[test]
    fn typical_schedule_uses_one_pair_per_start_date_and_wraps_at_midnight() {
        let subject = Id::new_v4();
        let sessions = [2, 4, 7]
            .into_iter()
            .flat_map(|day| {
                [
                    record(
                        subject,
                        &[(stamp(date(day), 22, 30), stamp(date(day), 23, 0), 1800.0)],
                    ),
                    record(
                        subject,
                        &[(
                            stamp(date(day), 23, 30),
                            stamp(date(day + 1), 0, 25),
                            3300.0,
                        )],
                    ),
                ]
            })
            .collect();
        let data = Data {
            sessions,
            ..Data::default()
        };
        let index = Index::new(&data);
        let all = HashSet::new();
        assert_eq!(
            index.summary(Range::new(date(1), date(10)), &all).schedule,
            Some((1350, 25))
        );
        assert_eq!(
            index.summary(Range::new(date(1), date(6)), &all).schedule,
            None
        );
    }

    #[test]
    fn matched_ranges_use_the_same_number_of_calendar_days() {
        let current = Range::new(date(1), date(12));
        let previous = Range::new(year_start(2026), date(1));
        let (now, before) = comparison_ranges(current, previous).unwrap();
        assert_eq!(now, current);
        assert_eq!(before.days(), 11);
        assert_eq!(before.end, NaiveDate::from_ymd_opt(2026, 1, 12).unwrap());
        assert_eq!(
            comparison_ranges(Range::new(date(1), date(1)), previous),
            None
        );
    }
}
