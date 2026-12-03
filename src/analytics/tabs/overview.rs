use std::collections::HashSet;

use chrono::NaiveDate;
use eframe::egui::{self, Ui};

use crate::{
    icons::{self, Icon},
    locale,
    model::{self, Data, Id, add_days},
    widgets,
};

use super::{
    active_days, caption, comparison, days_per_week, empty, insight_rows, last_session, metrics,
    pair, panel, subjects,
};
use crate::analytics::{
    ActivityMode, PAST_GOALS, Report, Tab, WEEKDAY_SHORT, aggregation_control, chart, combo,
    date_label, insights, points, range_label,
    stats::{Aggregation, Index, Range, Summary, ratio},
    volume,
};

pub struct Overview<'a> {
    pub range: Range,
    pub today: NaiveDate,
    pub index: &'a Index,
    pub data: &'a Data,
    pub report: &'a Report,
    pub recent: (Range, &'a Summary),
    pub filtered: bool,
    pub aggregation: &'a mut Aggregation,
    pub mode: &'a mut ActivityMode,
    pub compare: bool,
    pub detail: Option<Id>,
    pub hover: &'a mut Option<(Tab, Id)>,
}

#[derive(Default)]
pub struct OverviewSelection {
    pub subject: Option<Id>,
    pub day: Option<NaiveDate>,
    pub habits: bool,
}

impl Overview<'_> {
    pub fn show(self, ui: &mut Ui) -> OverviewSelection {
        let mut selection = OverviewSelection::default();
        let week_start = self.data.preferences.week_start;
        let week = model::week_start(self.today, week_start);
        let current_week = Range::new(week, add_days(week, 7));
        let weekly = self
            .index
            .total(current_week.elapsed(self.today), &HashSet::new());
        let summary = &self.report.summary;
        pair(
            ui,
            760.0,
            |ui| {
                panel(
                    ui,
                    Icon::Target,
                    "Goals & progress",
                    "Current goals · all subjects",
                    |ui| {
                        draw_goals(ui, self.data, self.index, current_week, self.today, weekly);
                    },
                );
            },
            |ui| {
                panel(ui, Icon::Chart, "Study activity", "", |ui| {
                    ui.label(
                        locale::rich(volume(summary.seconds, summary.sessions, summary.active))
                            .strong(),
                    );
                    locale::row(ui, true, |ui| {
                        combo(
                            ui,
                            "Chart mode",
                            self.mode,
                            &ActivityMode::ALL,
                            ActivityMode::label,
                        );
                        aggregation_control(ui, self.aggregation, self.range);
                    });
                    if self.compare {
                        comparison(ui, self.report.previous.as_ref());
                    }
                    if summary.active == 0 {
                        empty(ui);
                    } else {
                        let aggregation = self.aggregation.effective(self.range);
                        let goal = (!self.filtered
                            && matches!(
                                *self.mode,
                                ActivityMode::Duration | ActivityMode::Stacked
                            ))
                        .then(|| chart_goal(self.data, self.range, current_week, aggregation))
                        .flatten();
                        if let Some(goal) = goal {
                            caption(
                                ui,
                                &locale::message(
                                    "Dashed line · current target {}",
                                    &[&model::duration(goal)],
                                ),
                            );
                        }
                        let (series, unit) = points(
                            ui,
                            self.data,
                            &self.report.buckets,
                            aggregation,
                            *self.mode,
                            0.0,
                        );
                        chart::plot(
                            ui,
                            &series,
                            unit,
                            *self.mode == ActivityMode::Cumulative,
                            goal,
                            224.0,
                        );
                    }
                });
            },
        );
        ui.add_space(10.0);
        pair(
            ui,
            700.0,
            |ui| {
                selection.subject = subjects::distribution(
                    ui,
                    self.data,
                    summary,
                    Tab::Overview,
                    self.detail,
                    self.hover,
                );
            },
            |ui| {
                panel(
                    ui,
                    Icon::Plan,
                    "Study insights",
                    "Selected period and current goals",
                    |ui| {
                        let comparison = self.report.previous.as_ref().filter(|_| self.compare);
                        insight_rows(
                            ui,
                            [
                                insights::weekly_goal(weekly, self.data.settings.weekly_minutes),
                                insights::study_day(summary),
                                insights::day_pattern(summary),
                                insights::allocation(summary, self.data),
                                comparison.and_then(insights::frequency),
                                insights::session_duration(summary),
                            ]
                            .into_iter()
                            .flatten()
                            .take(4),
                            "Insights appear as you record study activity.",
                        );
                    },
                );
            },
        );
        ui.add_space(10.0);
        panel(
            ui,
            Icon::Calendar,
            "Study consistency",
            "Last 16 weeks · subject filter applies",
            |ui| {
                let (range, recent) = self.recent;
                pair(
                    ui,
                    800.0,
                    |ui| {
                        selection.day = chart::activity_heatmap(
                            ui,
                            range,
                            self.today,
                            &recent.seconds_by_day,
                            week_start,
                        );
                    },
                    |ui| {
                        metrics(
                            ui,
                            &[
                                ("Active days", active_days(recent, range)),
                                ("Study days per week", days_per_week(recent, range)),
                                ("Last session in period", last_session(recent)),
                            ],
                        );
                        if summary.sessions > 0 {
                            let avg = model::duration(summary.seconds / summary.sessions as f64);
                            caption(
                                ui,
                                &locale::message("Selected period · {} average session", &[&avg]),
                            );
                        }
                        if let Some((period, share)) =
                            insights::common_period(summary).filter(|_| summary.active >= 3)
                        {
                            caption(
                                ui,
                                &locale::message(
                                    "{} · {} of study time",
                                    &[&locale::translate(period), &format!("{share:.0}%")],
                                ),
                            );
                        }
                        selection.habits =
                            icons::action(ui, Icon::Calendar, "Explore study habits").clicked();
                    },
                );
            },
        );
        selection
    }
}

fn draw_goals(ui: &mut Ui, data: &Data, index: &Index, week: Range, today: NaiveDate, weekly: f64) {
    let target = f64::from(data.settings.weekly_minutes) * 60.0;
    let daily_goal = f64::from(data.settings.day_minutes[model::day_index(today)]) * 60.0;
    let daily = index.day_total(today);
    let layout = |ui: &mut Ui| {
        chart::goal_ring(ui, weekly, target);
        ui.with_layout(egui::Layout::top_down(locale::align()), |ui| {
            goal_status(ui, weekly, target);
            ui.separator();
            ui.label(locale::rich("Daily goal today").strong());
            ui.label(locale::user_text(if daily_goal > 0.0 {
                locale::message(
                    "{} of {}",
                    &[&model::duration(daily), &model::duration(daily_goal)],
                )
            } else {
                model::duration(daily)
            }));
            if daily_goal > 0.0 {
                widgets::meter(ui, ratio(daily, daily_goal), widgets::accent(ui));
            }
            goal_status(ui, daily, daily_goal);
        });
    };
    if ui.available_width() >= 310.0 {
        locale::row(ui, false, layout);
    } else {
        layout(ui);
    }
    ui.separator();
    caption(
        ui,
        &locale::message(
            "This week against current daily targets · {}",
            &[&range_label(week)],
        ),
    );
    let mut completed = 0;
    let mut eligible = 0;
    locale::row(ui, true, |ui| {
        for offset in 0..7 {
            let day = add_days(week.start, offset);
            let index_day = model::day_index(day);
            let target = f64::from(data.settings.day_minutes[index_day]) * 60.0;
            let duration = index.day_total(day);
            let configured = target > 0.0 && day <= today;
            let met = configured && duration + 0.000_001 >= target;
            completed += usize::from(met);
            eligible += usize::from(configured);
            let status = if target <= 0.0 {
                "No target"
            } else if day > today {
                "Future date"
            } else if met {
                "Target reached"
            } else if day == today {
                "In progress"
            } else {
                "Below current target"
            };
            let theme = widgets::colors(ui);
            let fill = widgets::rgb(theme.field);
            let accent = widgets::rgb(theme.accent);
            let width = if locale::rtl() { 39.0 } else { 36.0 };
            let (tile, response) =
                ui.allocate_exact_size(egui::vec2(width, 32.0), egui::Sense::hover());
            let painter = ui.painter();
            if day <= today {
                painter.rect_filled(
                    tile,
                    5,
                    if met {
                        fill.lerp_to_gamma(accent, 0.19)
                    } else {
                        fill
                    },
                );
            }
            let mark = egui::pos2(tile.center().x, tile.top() + 8.0);
            let stroke = egui::Stroke::new(
                1.3_f32,
                if met || day == today && configured {
                    accent
                } else {
                    widgets::rgb(theme.muted)
                },
            );
            if met {
                painter.add(egui::Shape::line(
                    vec![
                        mark + egui::vec2(-4.0, 0.0),
                        mark + egui::vec2(-1.0, 3.0),
                        mark + egui::vec2(4.0, -3.0),
                    ],
                    stroke,
                ));
            } else if configured {
                painter.circle_stroke(mark, 3.2, stroke);
            } else {
                painter.line_segment(
                    [mark - egui::vec2(3.0, 0.0), mark + egui::vec2(3.0, 0.0)],
                    stroke,
                );
            }
            painter.text(
                egui::pos2(tile.center().x, tile.bottom() - 9.0),
                egui::Align2::CENTER_CENTER,
                locale::text(WEEKDAY_SHORT[index_day]),
                egui::FontId::proportional(11.0),
                if day > today {
                    widgets::rgb(theme.muted)
                } else {
                    widgets::rgb(theme.text)
                },
            );
            response.on_hover_text(locale::user_text(format!(
                "{} · {}\n{} / {}",
                date_label(day),
                locale::translate(status),
                model::duration(duration),
                model::duration(target)
            )));
        }
    });
    if eligible > 0 {
        caption(
            ui,
            &locale::message(
                "{} of {} configured daily targets reached so far",
                &[&completed, &eligible],
            ),
        );
    }
    caption(ui, PAST_GOALS);
}

fn goal_status(ui: &mut Ui, actual: f64, target: f64) {
    if target <= 0.0 {
        caption(ui, "No target configured");
        return;
    }
    let delta = actual - target;
    let pending = delta < -0.000_001;
    let status = if pending {
        "In progress"
    } else {
        "Target reached"
    };
    let percentage = (ratio(actual, target) * 100.0).round();
    let percentage = if pending {
        percentage.min(99.0)
    } else {
        percentage
    };
    ui.label(
        locale::rich(locale::message(
            "{} · {}",
            &[&format!("{percentage:.0}%"), &locale::translate(status)],
        ))
        .strong(),
    );
    if delta.abs() >= 1.0 {
        let duration = if pending { delta.abs().ceil() } else { delta };
        caption(
            ui,
            &locale::message(
                if pending {
                    "{} remaining"
                } else {
                    "{} over target"
                },
                &[&model::duration(duration)],
            ),
        );
    }
}

fn chart_goal(data: &Data, range: Range, week: Range, aggregation: Aggregation) -> Option<f64> {
    if range.start < week.start || range.end > week.end {
        return None;
    }
    let goal = match aggregation {
        Aggregation::Week if range.start == week.start => data.settings.weekly_minutes,
        Aggregation::Day => {
            let target = data.settings.day_minutes[model::day_index(range.start)];
            if !(0..range.days()).all(|offset| {
                data.settings.day_minutes[model::day_index(add_days(range.start, offset))] == target
            }) {
                return None;
            }
            target
        }
        _ => return None,
    };
    (goal > 0).then_some(f64::from(goal) * 60.0)
}
