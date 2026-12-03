use chrono::{NaiveDate, NaiveTime};
use eframe::egui::{self, Align2, FontId, Rect, Ui, pos2, vec2};

use crate::{
    icons::Icon,
    locale,
    model::{self, Data, TimeFormat},
    widgets,
};

use super::{
    active_days, average_month, average_week, caption, comparison, days_per_week, empty,
    insight_rows, last_session, metrics, pair, panel,
};
use crate::analytics::{
    PAST_GOALS, PERIODS, Report, WEEKDAY_SHORT,
    chart::{self, Point, Unit},
    insights::{self, Insight},
    month_label, range_label,
    stats::{Range, Summary, ratio, shift_month},
};

const SESSION_BINS: [&str; 5] = ["Under 15m", "15–30m", "30–60m", "1–2h", "2h or more"];

pub struct Habits<'a> {
    pub data: &'a Data,
    pub range: Range,
    pub report: &'a Report,
    pub year: Range,
    pub annual: &'a Summary,
    pub today: NaiveDate,
    pub histogram_percent: &'a mut bool,
    pub compare: bool,
}

impl Habits<'_> {
    pub fn show(self, ui: &mut Ui) -> Option<NaiveDate> {
        let summary = &self.report.summary;
        let annual = self.annual;
        let elapsed = self.year.elapsed(self.today);
        let day = panel(
            ui,
            Icon::Calendar,
            "Annual study activity",
            "Selected year · subject filter applies",
            |ui| {
                chart::activity_heatmap(
                    ui,
                    self.year,
                    self.today,
                    &annual.seconds_by_day,
                    self.data.preferences.week_start,
                )
            },
        );
        ui.add_space(10.0);
        pair(
            ui,
            780.0,
            |ui| {
                panel(
                    ui,
                    Icon::Calendar,
                    "Consistency overview",
                    "Selected year through the latest elapsed date",
                    |ui| {
                        metrics(
                            ui,
                            &[
                                ("Active days", active_days(annual, elapsed)),
                                ("Study days per week", days_per_week(annual, elapsed)),
                                ("Last session in period", last_session(annual)),
                            ],
                        );
                        caption(ui, PAST_GOALS);
                    },
                );
            },
            |ui| {
                panel(
                    ui,
                    Icon::Chart,
                    "Monthly study frequency",
                    "Active days by month of the selected year",
                    |ui| {
                        let series = monthly_frequency(elapsed, annual);
                        chart::plot(ui, &series, Unit::Days, false, None, 161.0);
                    },
                );
            },
        );
        ui.add_space(10.0);
        pair(
            ui,
            800.0,
            |ui| {
                panel(
                    ui,
                    Icon::Timer,
                    "Time-of-day patterns",
                    "Selected date range · local time",
                    |ui| time_of_day(ui, summary),
                );
            },
            |ui| {
                panel(
                    ui,
                    Icon::Chart,
                    "Weekday distribution",
                    "Total recorded time by weekday in the selected range",
                    |ui| {
                        if summary.active == 0 {
                            empty(ui);
                            return;
                        }
                        let series: Vec<_> = summary
                            .weekdays
                            .iter()
                            .enumerate()
                            .map(|(i, &value)| {
                                Point::new(
                                    locale::translate(WEEKDAY_SHORT[i]).into(),
                                    format!(
                                        "{} · {}",
                                        locale::translate(model::DAYS[i]),
                                        model::duration(value)
                                    ),
                                    value,
                                )
                            })
                            .collect();
                        chart::plot(ui, &series, Unit::Time, false, None, 176.0);
                    },
                );
            },
        );
        ui.add_space(10.0);
        pair(
            ui,
            840.0,
            |ui| {
                panel(
                    ui,
                    Icon::History,
                    "Session habits",
                    "Selected date range",
                    |ui| {
                        if summary.sessions == 0 {
                            empty(ui);
                            return;
                        }
                        metrics(
                            ui,
                            &[
                                (
                                    "Average session",
                                    model::duration(summary.seconds / summary.sessions as f64),
                                ),
                                ("Median session", model::duration(summary.median_session)),
                                (
                                    "Sessions per active day",
                                    format!("{:.1}", summary.sessions_per_day),
                                ),
                            ],
                        );
                        widgets::checkbox(ui, self.histogram_percent, "Show share of sessions");
                        let series: Vec<_> = summary
                            .histogram
                            .iter()
                            .enumerate()
                            .map(|(i, &count)| {
                                let share = ratio(count as f64, summary.sessions as f64) * 100.0;
                                let title = locale::translate(SESSION_BINS[i]);
                                Point::new(
                                    title.into(),
                                    locale::message(
                                        "{} · {} sessions · {}",
                                        &[&title, &count, &format!("{share:.1}%")],
                                    ),
                                    if *self.histogram_percent {
                                        share
                                    } else {
                                        count as f64
                                    },
                                )
                            })
                            .collect();
                        chart::plot(
                            ui,
                            &series,
                            if *self.histogram_percent {
                                Unit::Percent
                            } else {
                                Unit::Sessions
                            },
                            false,
                            None,
                            174.0,
                        );
                    },
                );
            },
            |ui| {
                panel(
                    ui,
                    Icon::Calendar,
                    "Typical schedule",
                    "Selected date range",
                    |ui| {
                        if let Some((start, end)) = summary.schedule {
                            let format = self.data.preferences.time_format;
                            metrics(
                                ui,
                                &[
                                    ("Typical start", clock(start, format)),
                                    ("Typical end", clock(end, format)),
                                ],
                            );
                        } else {
                            caption(
                                ui,
                                "A typical schedule needs at least three start dates with reasonably consistent times.",
                            );
                        }
                        caption(
                            ui,
                            "Uses the circular average of the first start and last end for sessions starting on each recorded day. End times may fall after midnight.",
                        );
                    },
                );
                ui.add_space(10.0);
                panel(
                    ui,
                    Icon::Chart,
                    "Study volume patterns",
                    "Selected date range",
                    |ui| {
                        if self.range.days() == 0 {
                            empty(ui);
                            return;
                        }
                        metrics(
                            ui,
                            &[
                                (
                                    "Average active day",
                                    if summary.active == 0 {
                                        "—".into()
                                    } else {
                                        model::duration(summary.seconds / summary.active as f64)
                                    },
                                ),
                                ("Median calendar day", model::duration(summary.median_day)),
                                ("Average per week", average_week(summary, self.range)),
                                ("Average per month", average_month(summary, self.range)),
                            ],
                        );
                        caption(
                            ui,
                            "Calendar-day median includes days with zero study time. Weekly and monthly averages use elapsed calendar time.",
                        );
                    },
                );
            },
        );
        ui.add_space(10.0);
        pair(
            ui,
            860.0,
            |ui| {
                panel(
                    ui,
                    Icon::Timer,
                    "Study rhythm",
                    "Average study time by local hour across active days in the selected range",
                    |ui| {
                        if summary.active == 0 {
                            empty(ui);
                            return;
                        }
                        let series: Vec<_> = summary
                            .hours
                            .iter()
                            .enumerate()
                            .map(|(hour, &seconds)| {
                                let avg = seconds / summary.active as f64;
                                let time =
                                    clock(hour as u32 * 60, self.data.preferences.time_format);
                                Point::new(
                                    time.clone(),
                                    format!("{time} · {}", model::duration(avg)),
                                    avg,
                                )
                            })
                            .collect();
                        chart::plot(ui, &series, Unit::Time, true, None, 175.0);
                    },
                );
            },
            |ui| {
                panel(
                    ui,
                    Icon::Plan,
                    "Routine insights",
                    "Selected date range",
                    |ui| {
                        let most = summary
                            .weekdays
                            .iter()
                            .enumerate()
                            .max_by(|a, b| a.1.total_cmp(b.1).then_with(|| b.0.cmp(&a.0)));
                        let weekday = most
                            .filter(|_| self.range.days() >= 14 && summary.active >= 3)
                            .map(|(i, &seconds)| {
                                Insight::new(
                                    Icon::Calendar,
                                    "Weekday pattern",
                                    "{} accounted for {} of total study time.",
                                    &[
                                        &locale::translate(model::DAYS[i]),
                                        &format!("{:.0}%", ratio(seconds, summary.seconds) * 100.0),
                                    ],
                                )
                            });
                        let prior = self.report.previous.as_ref().filter(|_| self.compare);
                        insight_rows(
                            ui,
                            [
                                insights::day_pattern(summary),
                                insights::session_duration(summary),
                                weekday,
                                prior.and_then(insights::frequency),
                                prior.and_then(insights::session_change),
                            ]
                            .into_iter()
                            .flatten(),
                            "Routine observations appear once enough activity is recorded.",
                        );
                        if self.compare {
                            comparison(ui, prior);
                        }
                    },
                );
            },
        );
        day
    }
}

fn monthly_frequency(range: Range, summary: &Summary) -> Vec<Point> {
    (0..12)
        .map_while(|i| {
            let start = shift_month(range.start, i);
            if start >= range.end {
                return None;
            }
            let end = shift_month(range.start, i + 1).min(range.end);
            let span = Range::new(start, end);
            let active = summary.seconds_by_day.range(start..end).count();
            let ratio = ratio(active as f64, span.days() as f64) * 100.0;
            let detail = locale::message(
                "{} · {} of {} days active ({})",
                &[
                    &range_label(span),
                    &active,
                    &span.days(),
                    &format!("{ratio:.1}%"),
                ],
            );
            Some(Point::new(month_label(start, false), detail, active as f64))
        })
        .collect()
}

fn time_of_day(ui: &mut Ui, summary: &Summary) {
    if summary.seconds <= 0.0 {
        empty(ui);
        return;
    }
    let theme = widgets::colors(ui);
    let colors = [
        theme.rest.accent,
        theme.accent,
        theme.study.accent,
        theme.link,
    ]
    .map(widgets::rgb);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 25.0), egui::Sense::hover());
    let durations = summary.parts_of_day();
    let widths = time_segment_widths(durations, rect.width());
    let times = ["00:00–06:00", "06:00–12:00", "12:00–18:00", "18:00–00:00"];
    let order = [1, 2, 3, 0];
    let rtl = locale::rtl();
    let mut progress = 0.0;
    for i in order {
        let share = ratio(durations[i], summary.seconds);
        let offset = widths[i];
        let start = if rtl {
            rect.right() - progress - offset
        } else {
            rect.left() + progress
        };
        if offset > 0.0 {
            let segment = Rect::from_min_size(pos2(start, rect.top()), vec2(offset, rect.height()));
            ui.painter().rect_filled(segment, 3, colors[i]);
            if offset >= 28.0 {
                ui.painter().text(
                    segment.center(),
                    Align2::CENTER_CENTER,
                    format!("{:.0}%", share * 100.0),
                    FontId::proportional(11.0),
                    widgets::contrast(colors[i]),
                );
            }
        }
        progress += offset;
    }
    ui.add_space(5.0);
    for i in order {
        locale::row(ui, true, |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::hover());
            let icon = [Icon::Timer, Icon::Play, Icon::Plan, Icon::Break][i];
            icon.paint(ui, rect.center(), 13.0, colors[i]);
            ui.label(locale::rich(PERIODS[i]).strong());
            caption(
                ui,
                &locale::message(
                    "{} · {} · {}",
                    &[
                        &times[i],
                        &model::duration(durations[i]),
                        &format!("{:.1}%", ratio(durations[i], summary.seconds) * 100.0),
                    ],
                ),
            );
        });
    }
    if let Some((period, share)) = insights::common_period(summary).filter(|_| summary.active >= 3)
    {
        caption(
            ui,
            &locale::message(
                "Largest share: {} ({})",
                &[&locale::translate(period), &format!("{share:.0}%")],
            ),
        );
    }
}

fn time_segment_widths(durations: [f64; 4], width: f32) -> [f32; 4] {
    // Reserve label space for small shares, then distribute the rest proportionally.
    let mut widths = [0.0; 4];
    let mut pending = durations.map(|seconds| seconds > 0.0);
    let count = pending.iter().filter(|&&active| active).count();
    if count == 0 || width <= 0.0 {
        return widths;
    }
    let minimum = 42.0_f32.min(width / count as f32);
    let mut remaining = width;
    loop {
        let total: f64 = durations
            .iter()
            .enumerate()
            .filter(|(i, _)| pending[*i])
            .map(|(_, seconds)| seconds)
            .sum();
        if total <= 0.0 {
            break;
        }
        let mut constrained = false;
        for i in 0..4 {
            if pending[i] && (durations[i] / total) as f32 * remaining < minimum {
                widths[i] = minimum;
                pending[i] = false;
                constrained = true;
            }
        }
        if !constrained {
            for i in 0..4 {
                if pending[i] {
                    widths[i] = (durations[i] / total) as f32 * remaining;
                }
            }
            break;
        }
        remaining = width - widths.iter().sum::<f32>();
    }
    widths
}

#[cfg(test)]
mod tests {
    use super::time_segment_widths;

    #[test]
    fn small_time_shares_stay_readable_without_overflowing_the_bar() {
        for width in [240.0, 575.0, 1200.0] {
            let widths = time_segment_widths([1.0, 7.5, 36.6, 54.8], width);
            assert!(widths.iter().all(|&segment| segment >= 42.0));
            assert!((widths.iter().sum::<f32>() - width).abs() < 0.001);
            assert!(widths[3] > widths[2]);
        }
        assert_eq!(time_segment_widths([0.0; 4], 575.0), [0.0; 4]);
        assert_eq!(
            time_segment_widths([0.0, 0.0, 1.0, 0.0], 575.0),
            [0.0, 0.0, 575.0, 0.0]
        );
        let narrow = time_segment_widths([1.0, 7.5, 36.6, 54.8], 80.0);
        assert!(narrow.iter().all(|&segment| segment >= 0.0));
        assert!((narrow.iter().sum::<f32>() - 80.0).abs() < 0.001);
    }
}

fn clock(minutes: u32, format: TimeFormat) -> String {
    let clock =
        NaiveTime::from_num_seconds_from_midnight_opt(minutes * 60, 0).expect("clock minutes");
    let time = clock
        .format(match format {
            TimeFormat::Hours24 => "%H:%M",
            TimeFormat::Hours12 => "%I:%M %p",
        })
        .to_string();
    if locale::rtl() && format == TimeFormat::Hours12 {
        time.replace("AM", "ص").replace("PM", "م")
    } else {
        time
    }
}
