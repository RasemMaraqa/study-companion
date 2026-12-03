use chrono::NaiveDate;
use eframe::egui::{self, Ui};
use egui_extras::{Column, TableBuilder};

use crate::{
    icons::Icon,
    locale,
    model::{self, Data},
    widgets,
};

use super::{
    average_month, average_week, caption, comparison, date_or_dash, empty, insight_rows, metrics,
    pair, panel,
};
use crate::analytics::{
    ActivityMode, Journey, JourneyKey, aggregation_control, chart, combo,
    insights::{self, Insight},
    month_label, points, range_label,
    stats::{Aggregation, Bucket, Range, year_start},
};

pub struct JourneyTab<'a> {
    pub data: &'a Data,
    pub lifetime: Range,
    pub key: &'a JourneyKey,
    pub journey: &'a Journey,
    pub use_selection: &'a mut bool,
    pub aggregation: &'a mut Aggregation,
    pub month_mode: &'a mut ActivityMode,
    pub filtered: bool,
    pub compare: bool,
}

impl JourneyTab<'_> {
    pub fn show(self, ui: &mut Ui) -> Option<NaiveDate> {
        let journey = self.journey;
        let history = &journey.lifetime;
        let year = Range::new(year_start(self.key.year), year_start(self.key.year + 1))
            .elapsed(self.key.today);
        let lifetime_scope = if self.filtered {
            "Lifetime · selected subjects"
        } else {
            "Lifetime · all subjects"
        };

        pair(
            ui,
            830.0,
            |ui| {
                panel(
                    ui,
                    Icon::History,
                    "Your study journey",
                    lifetime_scope,
                    |ui| {
                        if history.sessions == 0 {
                            caption(
                                ui,
                                "Your study journey starts with the first recorded study session.",
                            );
                            return;
                        }
                        let first = history
                            .seconds_by_day
                            .first_key_value()
                            .map(|(&day, _)| day);
                        ui.label(locale::rich("Studying since").weak());
                        ui.label(
                            locale::rich(date_or_dash(first))
                                .heading()
                                .size(25.0)
                                .strong(),
                        );
                        ui.separator();
                        metrics(
                            ui,
                            &[
                                ("Lifetime study time", model::duration(history.seconds)),
                                ("Lifetime sessions", history.sessions.to_string()),
                                ("Lifetime active days", history.active.to_string()),
                            ],
                        );
                    },
                );
            },
            |ui| {
                panel(ui, Icon::Chart, "Cumulative study time", "", |ui| {
                    locale::row(ui, true, |ui| {
                        widgets::checkbox(ui, self.use_selection, "Show selected date range");
                        aggregation_control(ui, self.aggregation, self.key.range);
                    });
                    if *self.use_selection {
                        caption(
                            ui,
                            &locale::message(
                                "{} · includes study recorded before this range",
                                &[&range_label(self.key.range)],
                            ),
                        );
                    } else {
                        caption(ui, lifetime_scope);
                    }
                    if history.sessions == 0 {
                        empty(ui);
                    } else {
                        let (series, unit) = points(
                            ui,
                            self.data,
                            &journey.chart,
                            self.key.aggregation,
                            ActivityMode::Cumulative,
                            journey.chart_baseline,
                        );
                        chart::plot(ui, &series, unit, true, None, 208.0);
                    }
                });
            },
        );
        ui.add_space(10.0);
        pair(
            ui,
            850.0,
            |ui| {
                panel(
                    ui,
                    Icon::Chart,
                    "Monthly summary",
                    "Months in the selected summary year",
                    |ui| {
                        combo(
                            ui,
                            "Monthly chart mode",
                            self.month_mode,
                            &[
                                ActivityMode::Duration,
                                ActivityMode::Days,
                                ActivityMode::Sessions,
                            ],
                            ActivityMode::label,
                        );
                        if journey.year.active == 0 {
                            empty(ui);
                        } else {
                            let (series, unit) = points(
                                ui,
                                self.data,
                                &journey.months,
                                Aggregation::Month,
                                *self.month_mode,
                                0.0,
                            );
                            chart::plot(ui, &series, unit, false, None, 194.0);
                        }
                    },
                );
            },
            |ui| {
                panel(
                    ui,
                    Icon::Calendar,
                    "Yearly summary",
                    &range_label(year),
                    |ui| {
                        metrics(
                            ui,
                            &[
                                ("Study time", model::duration(journey.year.seconds)),
                                ("Sessions", journey.year.sessions.to_string()),
                                ("Active days", journey.year.active.to_string()),
                                ("Average per month", average_month(&journey.year, year)),
                            ],
                        );
                        if self.compare {
                            ui.separator();
                            comparison(ui, journey.comparison.as_ref());
                        }
                    },
                );
            },
        );
        ui.add_space(10.0);
        pair(
            ui,
            830.0,
            |ui| {
                panel(ui, Icon::Chart, "Long-term trends", lifetime_scope, |ui| {
                    if history.sessions == 0 {
                        empty(ui);
                        return;
                    }
                    let first = history
                        .seconds_by_day
                        .first_key_value()
                        .map_or(self.lifetime.start, |(&first, _)| first);
                    let range = Range::new(first, self.lifetime.end);
                    metrics(
                        ui,
                        &[
                            ("Average per week", average_week(history, range)),
                            ("Average per month", average_month(history, range)),
                        ],
                    );
                    caption(ui, "Monthly study frequency · selected year");
                    let (series, unit) = points(
                        ui,
                        self.data,
                        &journey.months,
                        Aggregation::Month,
                        ActivityMode::Days,
                        0.0,
                    );
                    chart::plot(ui, &series, unit, false, None, 138.0);
                });
            },
            |ui| {
                panel(
                    ui,
                    Icon::Plan,
                    "Historical insights",
                    "Lifetime and matched completed periods",
                    |ui| {
                        let lifetime = (history.active >= 2).then(|| {
                            Insight::new(
                                Icon::History,
                                "Accumulated study time",
                                "{} of study time across {} calendar days with recorded activity.",
                                &[&model::duration(history.seconds), &history.active],
                            )
                        });
                        let monthly = journey
                            .month_comparison
                            .as_ref()
                            .filter(|_| self.compare)
                            .and_then(|matched| {
                                ((matched.now.seconds - matched.before.seconds).abs() >= 60.0).then(
                                    || {
                                        Insight::new(
                                            Icon::Chart,
                                            "Monthly study time",
                                            "{} of study time in {} and {} in {}.",
                                            &[
                                                &model::duration(matched.now.seconds),
                                                &range_label(matched.current),
                                                &model::duration(matched.before.seconds),
                                                &range_label(matched.previous),
                                            ],
                                        )
                                    },
                                )
                            });
                        let yearly = journey.comparison.as_ref().filter(|_| self.compare);
                        insight_rows(
                            ui,
                            [
                                lifetime,
                                monthly,
                                yearly.and_then(insights::frequency),
                                yearly.and_then(insights::session_change),
                            ]
                            .into_iter()
                            .flatten(),
                            "Historical observations appear as your study record grows.",
                        );
                    },
                );
            },
        );
        ui.add_space(10.0);
        archive(ui, &journey.months)
    }
}

fn archive(ui: &mut Ui, months: &[Bucket]) -> Option<NaiveDate> {
    panel(
        ui,
        Icon::History,
        "Monthly archive",
        "Select a month to explore it in Overview.",
        |ui| {
            if months.is_empty() {
                empty(ui);
                return None;
            }
            let mut headers = ["Month", "Study time", "Sessions", "Active days"];
            if locale::rtl() {
                headers.reverse();
            }
            let mut clicked = None;
            TableBuilder::new(ui)
                .striped(true)
                .vscroll(false)
                .columns(Column::remainder().at_least(75.0), 4)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .header(24.0, |mut row| {
                    for header in headers {
                        row.col(|ui| {
                            ui.label(locale::rich(header).strong());
                        });
                    }
                })
                .body(|body| {
                    body.rows(29.0, months.len(), |mut row| {
                        let month = &months[months.len() - 1 - row.index()];
                        for header in headers {
                            row.col(|ui| {
                                if header == "Month" {
                                    if ui
                                        .button(locale::user_text(month_label(
                                            month.range.start,
                                            true,
                                        )))
                                        .clicked()
                                    {
                                        clicked = Some(month.range.start);
                                    }
                                } else {
                                    let value = match header {
                                        "Study time" => model::duration(month.seconds),
                                        "Sessions" => month.sessions.to_string(),
                                        _ => month.active.to_string(),
                                    };
                                    ui.label(locale::user_text(value));
                                }
                            });
                        }
                    });
                });
            clicked
        },
    )
}
