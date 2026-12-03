use chrono::NaiveDate;

use crate::{
    icons::Icon,
    locale,
    model::{self, Data, Id},
};

use super::{
    Comparison, PERIODS, date_label, range_label,
    stats::{Summary, ratio},
    subject_name,
};

pub struct Insight {
    pub icon: Icon,
    pub title: &'static str,
    pub detail: String,
}

impl Insight {
    pub fn new(
        icon: Icon,
        title: &'static str,
        key: &str,
        args: &[&dyn std::fmt::Display],
    ) -> Self {
        Self {
            icon,
            title,
            detail: locale::message(key, args),
        }
    }
}

pub fn common_period(summary: &Summary) -> Option<(&'static str, f64)> {
    let [night, morning, afternoon, evening] = summary.parts_of_day();
    [
        (PERIODS[0], night),
        (PERIODS[1], morning),
        (PERIODS[2], afternoon),
        (PERIODS[3], evening),
    ]
    .into_iter()
    .max_by(|a, b| a.1.total_cmp(&b.1))
    .filter(|(_, seconds)| *seconds > 0.0)
    .map(|(period, seconds)| (period, ratio(seconds, summary.seconds) * 100.0))
}

pub fn day_pattern(summary: &Summary) -> Option<Insight> {
    let (period, share) = common_period(summary)?;
    (summary.active >= 3 && share >= 35.0).then(|| {
        Insight::new(
            Icon::Timer,
            "Time of day",
            "{} of recorded study time fell in {}.",
            &[&format!("{share:.0}%"), &locale::translate(period)],
        )
    })
}

pub fn allocation(summary: &Summary, data: &Data) -> Option<Insight> {
    let (&id, subject) = summary.subjects.iter().max_by(|(a_id, a), (b_id, b)| {
        a.seconds.total_cmp(&b.seconds).then_with(|| b_id.cmp(a_id))
    })?;
    let share = ratio(subject.seconds, summary.seconds) * 100.0;
    (summary.subjects.len() >= 2).then(|| {
        Insight::new(
            Icon::Book,
            "Largest share of study time",
            "{} accounted for {} of recorded study time.",
            &[&subject_name(data, id), &format!("{share:.1}%")],
        )
    })
}

pub fn study_day(summary: &Summary) -> Option<Insight> {
    let (&day, &duration) = summary
        .seconds_by_day
        .iter()
        .max_by(|a, b| a.1.total_cmp(b.1).then_with(|| b.0.cmp(a.0)))?;
    (summary.active >= 2).then(|| {
        Insight::new(
            Icon::Calendar,
            "Day with the most recorded time",
            "{} · {}",
            &[&date_label(day), &model::duration(duration)],
        )
    })
}

pub fn weekly_goal(actual: f64, goal: u16) -> Option<Insight> {
    let target = f64::from(goal) * 60.0;
    (target > 0.0 && actual + 0.000_001 >= target).then(|| {
        Insight::new(
            Icon::Target,
            "Weekly goal reached",
            "{} recorded toward your current weekly goal of {}.",
            &[&model::duration(actual), &model::duration(target)],
        )
    })
}

pub fn frequency(comparison: &Comparison) -> Option<Insight> {
    (comparison.now.active != comparison.before.active).then(|| {
        Insight::new(
            Icon::Calendar,
            "Study frequency across periods",
            "{} active days in {} and {} in {}.",
            &[
                &comparison.now.active,
                &range_label(comparison.current),
                &comparison.before.active,
                &range_label(comparison.previous),
            ],
        )
    })
}

pub fn session_duration(summary: &Summary) -> Option<Insight> {
    (summary.sessions >= 3).then(|| {
        Insight::new(
            Icon::Timer,
            "Session duration",
            "The median recorded session lasted {}.",
            &[&model::duration(summary.median_session)],
        )
    })
}

pub fn inactive_subject(
    data: &Data,
    id: Id,
    last: Option<NaiveDate>,
    today: NaiveDate,
) -> Option<Insight> {
    let date = last?;
    let days = (today - date).num_days();
    (days >= 7).then(|| {
        Insight::new(
            Icon::Book,
            "Last recorded study",
            "{} was last studied on {} ({} days ago).",
            &[&subject_name(data, id), &date_label(date), &days],
        )
    })
}

pub fn session_change(comparison: &Comparison) -> Option<Insight> {
    let now = &comparison.now;
    let before = &comparison.before;
    (now.sessions >= 3
        && before.sessions >= 3
        && (now.median_session - before.median_session).abs() >= 60.0)
        .then(|| {
            Insight::new(
                Icon::Timer,
                "Session length across periods",
                "Median session duration was {} in {} and {} in {}.",
                &[
                    &model::duration(now.median_session),
                    &range_label(comparison.current),
                    &model::duration(before.median_session),
                    &range_label(comparison.previous),
                ],
            )
        })
}

pub fn duration_change(current: f64, prior: f64) -> String {
    let delta = current - prior;
    let sign = if delta >= 0.0 { "+" } else { "−" };
    if prior > 0.0 {
        format!(
            "{sign}{} ({:+.1}%)",
            model::duration(delta.abs()),
            delta / prior * 100.0
        )
    } else if current > 0.0 {
        format!("+{}", model::duration(current))
    } else {
        model::duration(0.0)
    }
}
