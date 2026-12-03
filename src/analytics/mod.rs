mod chart;
mod insights;
mod stats;
mod tabs;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

use chrono::{Datelike, NaiveDate};
use eframe::egui::{self, Color32, Ui};

use crate::{
    app::{Screen, StudyApp},
    calendar::CalendarView,
    editors::{Dialog, SubjectPickerFor},
    icons::{self, Icon},
    locale,
    model::{self, Data, Id, add_days},
    widgets,
};

use self::{
    chart::{Point, Unit},
    stats::{
        Aggregation, Bucket, Index, MIN_YEAR, Range, Summary, month_start, shift_month, year_start,
    },
};

const WEEKDAY_SHORT: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const PERIODS: [&str; 4] = ["Night", "Morning", "Afternoon", "Evening"];
const NO_ACTIVITY: &str = "No study time recorded in this period.";
const PAST_GOALS: &str =
    "Historical goal completion is unavailable because past targets were not recorded.";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Overview,
    Subjects,
    Habits,
    Journey,
}

impl Tab {
    const ALL: [Self; 4] = [Self::Overview, Self::Subjects, Self::Habits, Self::Journey];

    fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Subjects => "Subjects",
            Self::Habits => "Habits & consistency",
            Self::Journey => "Study journey",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Overview => Icon::Chart,
            Self::Subjects => Icon::Book,
            Self::Habits => Icon::Calendar,
            Self::Journey => Icon::History,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Period {
    Today,
    #[default]
    Week,
    Month,
    Year,
    Lifetime,
    Custom,
}

impl Period {
    const ALL: [Self; 6] = [
        Self::Today,
        Self::Week,
        Self::Month,
        Self::Year,
        Self::Lifetime,
        Self::Custom,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Today => "Today",
            Self::Week => "This week",
            Self::Month => "This month",
            Self::Year => "This year",
            Self::Lifetime => "All time",
            Self::Custom => "Custom date range",
        }
    }

    fn range(self, anchor: NaiveDate, week_start: u8, lifetime: Range, custom: Range) -> Range {
        match self {
            Self::Today => Range::new(anchor, add_days(anchor, 1)),
            Self::Week => {
                let first = model::week_start(anchor, week_start);
                Range::new(first, add_days(first, 7))
            }
            Self::Month => Range::new(month_start(anchor), shift_month(anchor, 1)),
            Self::Year => Range::new(year_start(anchor.year()), year_start(anchor.year() + 1)),
            Self::Lifetime => lifetime,
            Self::Custom => custom,
        }
    }

    fn shift(self, date: NaiveDate, direction: i32) -> NaiveDate {
        match self {
            Self::Today => add_days(date, i64::from(direction)),
            Self::Week => add_days(date, i64::from(direction) * 7),
            Self::Month => shift_month(date, direction),
            Self::Year => year_start(date.year() + direction),
            _ => date,
        }
    }

    fn previous(
        self,
        range: Range,
        anchor: NaiveDate,
        week_start: u8,
        lifetime: Range,
        custom: Range,
    ) -> Option<Range> {
        match self {
            Self::Lifetime => None,
            Self::Custom => Some(Range::new(
                add_days(range.start, -range.days()),
                range.start,
            )),
            _ => Some(self.range(self.shift(anchor, -1), week_start, lifetime, custom)),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
enum ActivityMode {
    #[default]
    Duration,
    Stacked,
    Sessions,
    Days,
    Cumulative,
}

impl ActivityMode {
    const ALL: [Self; 5] = [
        Self::Duration,
        Self::Stacked,
        Self::Sessions,
        Self::Days,
        Self::Cumulative,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Duration => "Duration",
            Self::Stacked => "By subject",
            Self::Sessions => "Session count",
            Self::Days => "Active days",
            Self::Cumulative => "Cumulative",
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
enum SubjectSort {
    #[default]
    Time,
    Name,
    Sessions,
    Recent,
}

impl SubjectSort {
    const ALL: [Self; 4] = [Self::Time, Self::Name, Self::Sessions, Self::Recent];

    fn label(self) -> &'static str {
        match self {
            Self::Time => "Study time",
            Self::Name => "Subject name",
            Self::Sessions => "Sessions",
            Self::Recent => "Last studied",
        }
    }
}

#[derive(Default)]
pub struct AnalyticsState {
    tab: Tab,
    period: Period,
    anchor: Option<NaiveDate>,
    custom: Option<(NaiveDate, NaiveDate)>,
    pub subjects: HashSet<Id>,
    detail: Option<Id>,
    donut_hover: Option<(Tab, Id)>,
    aggregation: Aggregation,
    mode: ActivityMode,
    compare: bool,
    sort: SubjectSort,
    heat_year: Option<i32>,
    journey_year: Option<i32>,
    journey_selected_range: bool,
    journey_month_mode: ActivityMode,
    histogram_percent: bool,
    index: Option<Index>,
    report: Option<(ReportKey, Report)>,
    heatmap: Option<(Range, HashSet<Id>, Summary)>,
    recent: Option<(Range, HashSet<Id>, Summary)>,
    journey: Option<(JourneyKey, Journey)>,
}

#[derive(PartialEq)]
struct ReportKey {
    range: Range,
    through: NaiveDate,
    previous: Option<Range>,
    aggregation: Aggregation,
    week_start: u8,
    subjects: HashSet<Id>,
}

struct Comparison {
    current: Range,
    previous: Range,
    now: Summary,
    before: Summary,
}

impl Comparison {
    fn new(index: &Index, current: Range, previous: Range, filter: &HashSet<Id>) -> Option<Self> {
        let (current, previous) = stats::comparison_ranges(current, previous)?;
        (index.first()? <= previous.start).then(|| Self {
            current,
            previous,
            now: index.summary(current, filter),
            before: index.summary(previous, filter),
        })
    }
}

struct Report {
    summary: Summary,
    buckets: Vec<Bucket>,
    previous: Option<Comparison>,
}

#[derive(PartialEq)]
struct JourneyKey {
    range: Range,
    lifetime: Range,
    year: i32,
    today: NaiveDate,
    aggregation: Aggregation,
    week_start: u8,
    subjects: HashSet<Id>,
}

struct Journey {
    lifetime: Summary,
    chart_baseline: f64,
    chart: Vec<Bucket>,
    year: Summary,
    months: Vec<Bucket>,
    comparison: Option<Comparison>,
    month_comparison: Option<Comparison>,
}

impl AnalyticsState {
    pub fn invalidate(&mut self) {
        self.index = None;
        self.report = None;
        self.heatmap = None;
        self.recent = None;
        self.journey = None;
    }
}

enum Action {
    Filter,
    History(NaiveDate),
}

impl StudyApp {
    pub fn analytics_ui(&mut self, ui: &mut Ui) {
        match self.analytics.show(ui, &self.data) {
            Some(Action::Filter) => {
                self.dialog = Some(Dialog::subjects(
                    SubjectPickerFor::Analytics,
                    self.analytics.subjects.clone(),
                ));
            }
            Some(Action::History(date)) => {
                self.activity_day = date;
                self.activity_filter.clone_from(&self.analytics.subjects);
                self.activity_search.clear();
                self.calendar.search_open = false;
                self.calendar.jump_to_now = false;
                self.calendar.view = CalendarView::Day;
                self.go(Screen::Activity);
            }
            None => {}
        }
    }
}

impl AnalyticsState {
    fn show(&mut self, ui: &mut Ui, data: &Data) -> Option<Action> {
        let today = model::today();
        let week_start = data.preferences.week_start;
        self.subjects.retain(|id| data.pillar(*id).is_some());
        let first = self.index.get_or_insert_with(|| Index::new(data)).first();
        let lifetime = Range::new(first.unwrap_or(today), add_days(today, 1));

        widgets::heading(
            ui,
            "Analytics",
            "Explore your recorded study time, goals, and routines.",
        );
        locale::row(ui, true, |ui| {
            for tab in Tab::ALL {
                if icons::tab(ui, tab.icon(), tab.label(), self.tab == tab).clicked() {
                    self.tab = tab;
                    ui.ctx().request_repaint();
                }
            }
        });
        ui.separator();
        if self.filters(ui, data, today, lifetime) {
            return Some(Action::Filter);
        }
        ui.add_space(9.0);

        let index = self.index.as_ref().expect("analytics index");
        let anchor = self.anchor.unwrap_or(today);
        let custom = self.custom_range(today, week_start);
        let range = self
            .period
            .range(anchor, week_start, lifetime, custom)
            .elapsed(today);
        let previous = self
            .period
            .previous(range, anchor, week_start, lifetime, custom);
        let aggregation = self.aggregation.effective(range);
        let key = ReportKey {
            range,
            through: today,
            previous,
            aggregation,
            week_start,
            subjects: self.subjects.clone(),
        };
        if self
            .report
            .as_ref()
            .is_none_or(|(existing, _)| *existing != key)
        {
            self.report = Some((
                key,
                Report {
                    summary: index.summary(range, &self.subjects),
                    buckets: index.buckets(range, &self.subjects, aggregation, week_start),
                    previous: previous.and_then(|prior| {
                        Comparison::new(
                            index,
                            Range::new(range.start, range.end.min(today)),
                            prior,
                            &self.subjects,
                        )
                    }),
                },
            ));
        }
        let report = &self.report.as_ref().expect("selected analytics period").1;
        if self.tab != Tab::Journey {
            ui.label(
                locale::rich(locale::message(
                    "Recorded through {}",
                    &[&date_label(add_days(range.end, -1))],
                ))
                .small()
                .weak(),
            );
        }
        let action = match self.tab {
            Tab::Overview => {
                let recent = Range::new(add_days(today, -111), add_days(today, 1));
                if self.recent.as_ref().is_none_or(|(range, subjects, _)| {
                    *range != recent || *subjects != self.subjects
                }) {
                    self.recent = Some((
                        recent,
                        self.subjects.clone(),
                        index.summary(recent, &self.subjects),
                    ));
                }
                let selection = tabs::Overview {
                    range,
                    today,
                    index,
                    data,
                    report,
                    recent: (recent, &self.recent.as_ref().expect("recent activity").2),
                    filtered: !self.subjects.is_empty(),
                    aggregation: &mut self.aggregation,
                    mode: &mut self.mode,
                    compare: self.compare,
                    detail: self.detail,
                    hover: &mut self.donut_hover,
                }
                .show(ui);
                if let Some(id) = selection.subject {
                    self.detail = Some(id);
                    self.tab = Tab::Subjects;
                    ui.ctx().request_repaint();
                } else if selection.habits {
                    self.tab = Tab::Habits;
                    ui.ctx().request_repaint();
                }
                selection.day.map(Action::History)
            }
            Tab::Subjects => {
                tabs::Subjects {
                    data,
                    range,
                    report,
                    detail: &mut self.detail,
                    sort: &mut self.sort,
                    hover: &mut self.donut_hover,
                    aggregation: &mut self.aggregation,
                    filter: &mut self.subjects,
                    compare: self.compare,
                    today,
                    index,
                }
                .show(ui);
                None
            }
            Tab::Habits => {
                let year = year_control(ui, "Activity year", &mut self.heat_year, first, today);
                let year = Range::new(year_start(year), year_start(year + 1));
                let elapsed = year.elapsed(today);
                if self.heatmap.as_ref().is_none_or(|(range, subjects, _)| {
                    *range != elapsed || *subjects != self.subjects
                }) {
                    self.heatmap = Some((
                        elapsed,
                        self.subjects.clone(),
                        index.summary(elapsed, &self.subjects),
                    ));
                }
                let annual = &self.heatmap.as_ref().expect("annual activity").2;
                tabs::Habits {
                    data,
                    range,
                    report,
                    year,
                    annual,
                    today,
                    histogram_percent: &mut self.histogram_percent,
                    compare: self.compare,
                }
                .show(ui)
                .map(Action::History)
            }
            Tab::Journey => {
                let year = year_control(ui, "Summary year", &mut self.journey_year, first, today);
                let chart_range = if self.journey_selected_range {
                    range
                } else {
                    lifetime
                };
                let key = JourneyKey {
                    range: chart_range,
                    lifetime,
                    year,
                    today,
                    aggregation: self.aggregation.effective(chart_range),
                    week_start,
                    subjects: self.subjects.clone(),
                };
                if self.journey.as_ref().is_none_or(|(prior, _)| *prior != key) {
                    let this_year =
                        Range::new(year_start(year), year_start(year + 1)).elapsed(today);
                    let previous_year = Range::new(year_start(year - 1), year_start(year));
                    let month = month_start(add_days(this_year.end, -1));
                    let result = Journey {
                        lifetime: index.summary(lifetime, &self.subjects),
                        chart_baseline: index.total(
                            Range::new(lifetime.start, chart_range.start),
                            &self.subjects,
                        ),
                        chart: index.buckets(
                            chart_range,
                            &self.subjects,
                            key.aggregation,
                            week_start,
                        ),
                        year: index.summary(this_year, &self.subjects),
                        months: index.buckets(
                            this_year,
                            &self.subjects,
                            Aggregation::Month,
                            week_start,
                        ),
                        comparison: Comparison::new(
                            index,
                            Range::new(this_year.start, this_year.end.min(today)),
                            previous_year,
                            &self.subjects,
                        ),
                        month_comparison: Comparison::new(
                            index,
                            Range::new(month, this_year.end.min(today)),
                            Range::new(shift_month(month, -1), month),
                            &self.subjects,
                        ),
                    };
                    self.journey = Some((key, result));
                }
                let (key, journey) = self.journey.as_ref().expect("study journey");
                if let Some(date) = (tabs::JourneyTab {
                    data,
                    lifetime,
                    key,
                    journey,
                    use_selection: &mut self.journey_selected_range,
                    aggregation: &mut self.aggregation,
                    month_mode: &mut self.journey_month_mode,
                    filtered: !self.subjects.is_empty(),
                    compare: self.compare,
                })
                .show(ui)
                {
                    self.period = Period::Month;
                    self.anchor = Some(date);
                    self.tab = Tab::Overview;
                    ui.ctx().request_repaint();
                }
                None
            }
        };
        action
    }

    fn custom_range(&self, today: NaiveDate, week_start: u8) -> Range {
        let (start, end) = self
            .custom
            .unwrap_or((model::week_start(today, week_start), today));
        Range::new(start, add_days(end, 1))
    }

    fn filters(&mut self, ui: &mut Ui, data: &Data, today: NaiveDate, lifetime: Range) -> bool {
        let period = self.period;
        let week_start = data.preferences.week_start;
        let mut filter = false;
        locale::row(ui, true, |ui| {
            if combo(
                ui,
                "Date range",
                &mut self.period,
                &Period::ALL,
                Period::label,
            )
            .changed()
                || self.period != period
            {
                self.anchor = None;
            }
            let navigable = !matches!(self.period, Period::Custom | Period::Lifetime);
            if navigable {
                let anchor = self.anchor.unwrap_or(today);
                let earlier = self.period.shift(anchor, -1);
                let later = self.period.shift(anchor, 1);
                let previous = if locale::rtl() {
                    Icon::Next
                } else {
                    Icon::Previous
                };
                let next = if locale::rtl() {
                    Icon::Previous
                } else {
                    Icon::Next
                };
                if ui
                    .add_enabled_ui(earlier.year() >= MIN_YEAR, |ui| {
                        icons::only(ui, previous, "Previous period")
                    })
                    .inner
                    .clicked()
                {
                    self.anchor = Some(earlier);
                }
                if ui
                    .add_enabled_ui(later <= today, |ui| icons::only(ui, next, "Next period"))
                    .inner
                    .clicked()
                {
                    self.anchor = Some(later);
                }
            }
            if self.period != Period::Custom {
                let range = self.period.range(
                    self.anchor.unwrap_or(today),
                    week_start,
                    lifetime,
                    self.custom_range(today, week_start),
                );
                ui.label(locale::user_text(range_label(range)));
            }
            let label = match self.subjects.len() {
                0 => locale::translate("All subjects").to_owned(),
                1 => data
                    .pillar_name(*self.subjects.iter().next().expect("single subject"))
                    .to_owned(),
                count => locale::message("{} subjects selected", &[&count]),
            };
            filter = icons::action(ui, Icon::Filter, label).clicked();
            if (!self.subjects.is_empty() || self.anchor.is_some() || self.period != Period::Week)
                && icons::action(ui, Icon::Undo, "Reset filters").clicked()
            {
                self.subjects.clear();
                self.period = Period::Week;
                self.anchor = None;
                self.custom = None;
            }
            if self.period != Period::Lifetime || self.tab == Tab::Journey {
                widgets::checkbox(ui, &mut self.compare, "Compare periods");
            }
        });
        if self.period == Period::Custom {
            let (mut start, mut end) = self
                .custom
                .unwrap_or((model::week_start(today, week_start), today));
            let min = year_start(MIN_YEAR);
            locale::row(ui, true, |ui| {
                ui.label(locale::text("From"));
                if widgets::date_picker(ui, &mut start, "analytics-from", week_start).changed() {
                    start = start.clamp(min, today);
                    end = end.max(start);
                }
                ui.label(locale::text("Through"));
                if widgets::date_picker(ui, &mut end, "analytics-through", week_start).changed() {
                    end = end.clamp(min, today);
                    start = start.min(end);
                }
            });
            self.custom = Some((start, end));
        }
        filter
    }
}

fn year_control(
    ui: &mut Ui,
    label: &str,
    year: &mut Option<i32>,
    first: Option<NaiveDate>,
    today: NaiveDate,
) -> i32 {
    let latest = today.year();
    let earliest = first.map_or(latest, |date| date.year().max(MIN_YEAR));
    let mut active = year.unwrap_or(latest).clamp(earliest, latest);
    locale::row(ui, true, |ui| {
        ui.label(locale::rich(label).strong());
        let previous = if locale::rtl() {
            Icon::Next
        } else {
            Icon::Previous
        };
        let next = if locale::rtl() {
            Icon::Previous
        } else {
            Icon::Next
        };
        if ui
            .add_enabled_ui(active > earliest, |ui| {
                icons::only(ui, previous, "Previous year")
            })
            .inner
            .clicked()
        {
            active -= 1;
        }
        egui::ComboBox::from_id_salt(label)
            .selected_text(active.to_string())
            .width(63.0)
            .show_ui(ui, |ui| {
                for option in (earliest..=latest).rev() {
                    ui.selectable_value(&mut active, option, option.to_string());
                }
            });
        if ui
            .add_enabled_ui(active < latest, |ui| icons::only(ui, next, "Next year"))
            .inner
            .clicked()
        {
            active += 1;
        }
    });
    *year = (active != latest).then_some(active);
    active
}

fn combo<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: &str,
    value: &mut T,
    options: &[T],
    label: impl Fn(T) -> &'static str,
) -> egui::Response {
    let response = egui::ComboBox::from_id_salt(id)
        .selected_text(locale::text(label(*value)))
        .width(113.0)
        .show_ui(ui, |ui| {
            for &option in options {
                ui.selectable_value(value, option, locale::text(label(option)));
            }
        });
    response.response.on_hover_text(locale::text(id))
}

fn aggregation_control(ui: &mut Ui, aggregation: &mut Aggregation, range: Range) {
    combo(
        ui,
        "Chart aggregation",
        aggregation,
        Aggregation::ALL,
        Aggregation::label,
    );
    let effective = aggregation.effective(range);
    if *aggregation != effective {
        ui.label(
            locale::rich(locale::message(
                "Showing {} buckets",
                &[&locale::translate(effective.label())],
            ))
            .small()
            .weak(),
        );
    }
}

fn date_label(date: NaiveDate) -> String {
    locale::date(date, "%d %b %Y")
}

fn month_label(date: NaiveDate, year: bool) -> String {
    if locale::rtl() {
        let month = locale::month_year(date);
        if year {
            month
        } else {
            month
                .rsplit_once(' ')
                .map_or(month.as_str(), |(month, _)| month)
                .to_owned()
        }
    } else {
        date.format(if year { "%b %y" } else { "%b" }).to_string()
    }
}

fn range_label(range: Range) -> String {
    if range.days() == 0 {
        return locale::translate("No elapsed days").into();
    }
    let end = add_days(range.end, -1);
    if range.start == end {
        date_label(range.start)
    } else {
        let start = if range.start.year() == end.year() {
            locale::date(range.start, "%d %b")
        } else {
            date_label(range.start)
        };
        format!("{start} – {}", date_label(end))
    }
}

fn subject_color(ui: &Ui, data: &Data, id: Id) -> Color32 {
    data.pillar(id).map_or(
        widgets::rgb(widgets::colors(ui).muted),
        widgets::pillar_color,
    )
}

fn subject_name(data: &Data, id: Id) -> &str {
    data.pillar(id).map_or_else(
        || locale::translate("Unknown subject"),
        |subject| &subject.name,
    )
}

fn points(
    ui: &Ui,
    data: &Data,
    buckets: &[Bucket],
    aggregation: Aggregation,
    mode: ActivityMode,
    mut running: f64,
) -> (Vec<Point>, Unit) {
    let unit = match mode {
        ActivityMode::Sessions => Unit::Sessions,
        ActivityMode::Days => Unit::Days,
        _ => Unit::Time,
    };
    let series = buckets
        .iter()
        .map(|bucket| {
            running += bucket.seconds;
            let value = match mode {
                ActivityMode::Cumulative => running,
                ActivityMode::Sessions => bucket.sessions as f64,
                ActivityMode::Days => bucket.active as f64,
                _ => bucket.seconds,
            };
            let date = bucket.range.start;
            let label = match aggregation {
                Aggregation::Day if buckets.len() <= 7 => {
                    locale::translate(WEEKDAY_SHORT[model::day_index(date)]).to_owned()
                }
                Aggregation::Day | Aggregation::Week => locale::date(date, "%d %b"),
                Aggregation::Month => month_label(date, buckets.len() > 12),
                Aggregation::Year | Aggregation::Auto => date.year().to_string(),
            };
            let mut detail = format!(
                "{}\n{}",
                range_label(bucket.range),
                volume(bucket.seconds, bucket.sessions, bucket.active)
            );
            detail.push_str(&format!(
                "\n{}",
                locale::message("Recorded duration · {}", &[&exact_time(bucket.seconds)])
            ));
            if mode == ActivityMode::Cumulative {
                detail.push_str(&format!(
                    "\n{}",
                    locale::message("{} accumulated", &[&exact_time(running)])
                ));
            }
            let mut point = Point::new(label, detail, value);
            if mode == ActivityMode::Stacked {
                let mut parts: Vec<_> = bucket.subjects.iter().collect();
                parts.sort_by(|(a, _), (b, _)| {
                    subject_name(data, **a)
                        .cmp(subject_name(data, **b))
                        .then_with(|| a.cmp(b))
                });
                for (&id, &seconds) in parts {
                    point.segments.push((seconds, subject_color(ui, data, id)));
                    point.detail.push_str(&format!(
                        "\n{} · {}",
                        subject_name(data, id),
                        exact_time(seconds)
                    ));
                }
            }
            point
        })
        .collect();
    (series, unit)
}

fn volume(seconds: f64, sessions: usize, active: usize) -> String {
    locale::message(
        "{} study time · {} sessions · {} active days",
        &[&model::duration(seconds), &sessions, &active],
    )
}

fn exact_time(seconds: f64) -> String {
    model::clock(seconds.round())
}
