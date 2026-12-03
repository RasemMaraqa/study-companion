use std::collections::HashSet;

use chrono::NaiveDate;
use eframe::egui::{self, Ui};
use egui_extras::{Column, TableBuilder};

use crate::{
    icons::{self, Icon},
    locale,
    model::{self, Data, Id},
    widgets,
};

use super::{caption, comparison, date_or_dash, empty, insight_rows, metrics, pair, panel};
use crate::analytics::{
    ActivityMode, Report, SubjectSort, Tab, aggregation_control,
    chart::{self, Point, Unit, Wedge},
    combo, exact_time,
    insights::{self, Insight},
    points, range_label,
    stats::{Aggregation, Index, Range, Subject, Summary, ratio},
    subject_color, subject_name,
};

pub struct Subjects<'a> {
    pub data: &'a Data,
    pub range: Range,
    pub report: &'a Report,
    pub detail: &'a mut Option<Id>,
    pub sort: &'a mut SubjectSort,
    pub hover: &'a mut Option<(Tab, Id)>,
    pub aggregation: &'a mut Aggregation,
    pub filter: &'a mut HashSet<Id>,
    pub compare: bool,
    pub today: NaiveDate,
    pub index: &'a Index,
}

impl Subjects<'_> {
    pub fn show(self, ui: &mut Ui) {
        let summary = &self.report.summary;
        let mut selected = self
            .detail
            .filter(|id| self.filter.is_empty() || self.filter.contains(id));
        let rows = subject_rows(self.data, summary, self.filter, *self.sort);
        selected = selected.filter(|id| rows.iter().any(|(row, _)| row == id));
        let mut from_distribution = None;
        let mut from_table = None;
        pair(
            ui,
            1040.0,
            |ui| {
                from_distribution =
                    distribution(ui, self.data, summary, Tab::Subjects, selected, self.hover);
            },
            |ui| {
                from_table =
                    comparison_table(ui, self.data, &rows, summary.seconds, selected, self.sort);
            },
        );
        if let Some(id) = from_table.or(from_distribution) {
            selected = Some(id);
            *self.detail = Some(id);
            ui.ctx().request_repaint();
        }
        ui.add_space(10.0);
        panel(ui, Icon::Chart, "Subject activity over time", "", |ui| {
            locale::row(ui, true, |ui| {
                aggregation_control(ui, self.aggregation, self.range);
                if let Some(id) = selected {
                    if self.filter.len() == 1 && self.filter.contains(&id) {
                        if icons::action(ui, Icon::Filter, "Show all subjects").clicked() {
                            self.filter.clear();
                            ui.ctx().request_repaint();
                        }
                    } else if icons::action(ui, Icon::Filter, "Show only selected subject")
                        .clicked()
                    {
                        *self.filter = HashSet::from([id]);
                        ui.ctx().request_repaint();
                    }
                }
            });
            if self.compare {
                comparison(ui, self.report.previous.as_ref());
            }
            if summary.active == 0 {
                empty(ui);
            } else {
                let grouping = self.aggregation.effective(self.range);
                let (series, unit) = points(
                    ui,
                    self.data,
                    &self.report.buckets,
                    grouping,
                    ActivityMode::Stacked,
                    0.0,
                );
                chart::plot(ui, &series, unit, false, None, 209.0);
            }
        });
        ui.add_space(10.0);
        pair(
            ui,
            850.0,
            |ui| {
                self.details(ui, selected);
            },
            |ui| {
                self.insights(ui, &rows);
            },
        );
        if !rows.is_empty() {
            ui.add_space(10.0);
            panel(ui, Icon::Book, "Subject cards", "", |ui| {
                ui.collapsing(locale::text("Show subject cards and trends"), |ui| {
                    let count = (ui.available_width() / 240.0).floor().clamp(1.0, 4.0) as usize;
                    for group in rows.chunks(count) {
                        ui.columns(count, |columns| {
                            for (i, &(id, stats)) in group.iter().enumerate() {
                                let column = if locale::rtl() { count - 1 - i } else { i };
                                widgets::card(&mut columns[column], |ui| {
                                    if subject_button(ui, self.data, id, selected == Some(id))
                                        .clicked()
                                    {
                                        *self.detail = Some(id);
                                        ui.ctx().request_repaint();
                                    }
                                    caption(
                                        ui,
                                        &locale::message(
                                            "{} · {} sessions",
                                            &[&model::duration(stats.seconds), &stats.sessions],
                                        ),
                                    );
                                    caption(
                                        ui,
                                        &locale::message(
                                            "Last recorded study: {}",
                                            &[&date_or_dash(self.index.last_subject(id))],
                                        ),
                                    );
                                    let values: Vec<_> = self
                                        .report
                                        .buckets
                                        .iter()
                                        .map(|bucket| {
                                            bucket.subjects.get(&id).copied().unwrap_or_default()
                                        })
                                        .collect();
                                    chart::sparkline(ui, &values, subject_color(ui, self.data, id));
                                });
                            }
                        });
                    }
                });
            });
        }
    }

    fn details(&self, ui: &mut Ui, selected: Option<Id>) {
        panel(ui, Icon::Book, "Subject details", "", |ui| {
            let Some(id) = selected else {
                caption(ui, "Select a subject in the donut or comparison table.");
                return;
            };
            let summary = &self.report.summary;
            let item = summary.subjects.get(&id).copied().unwrap_or_default();
            ui.label(
                locale::rich(subject_name(self.data, id))
                    .heading()
                    .size(22.0)
                    .color(subject_color(ui, self.data, id)),
            );
            metrics(
                ui,
                &[
                    ("Study time", model::duration(item.seconds)),
                    ("Sessions", item.sessions.to_string()),
                    (
                        "Share of filtered time",
                        percentage(item.seconds, summary.seconds),
                    ),
                    ("Last studied in period", date_or_dash(item.last)),
                ],
            );
            if self.compare {
                if let Some(comparison) = &self.report.previous {
                    let current = comparison
                        .now
                        .subjects
                        .get(&id)
                        .copied()
                        .unwrap_or_default();
                    let prior = comparison
                        .before
                        .subjects
                        .get(&id)
                        .copied()
                        .unwrap_or_default();
                    let change = insights::duration_change(current.seconds, prior.seconds);
                    let share = ratio(current.seconds, comparison.now.seconds)
                        - ratio(prior.seconds, comparison.before.seconds);
                    caption(
                        ui,
                        &locale::message(
                            "Matched period change · {} study time · {} percentage points of the selected total",
                            &[&change, &format!("{:+.1}", share * 100.0)],
                        ),
                    );
                } else {
                    caption(
                        ui,
                        "There are not enough comparable completed days in the recorded history.",
                    );
                }
            }
            if item.seconds <= 0.0 {
                caption(
                    ui,
                    "No study time recorded for this subject in the selected period.",
                );
                return;
            }
            let mut series = Vec::new();
            let color = subject_color(ui, self.data, id);
            for bucket in &self.report.buckets {
                let seconds = bucket.subjects.get(&id).copied().unwrap_or_default();
                let range = range_label(bucket.range);
                let mut point = Point::new(
                    compact_date(bucket.range),
                    format!("{range}\n{}", exact_time(seconds)),
                    seconds,
                );
                point.segments.push((seconds, color));
                series.push(point);
            }
            chart::plot(ui, &series, Unit::Time, false, None, 154.0);
        });
    }

    fn insights(&self, ui: &mut Ui, rows: &[(Id, Subject)]) {
        let summary = &self.report.summary;
        let smallest = rows
            .iter()
            .filter(|(_, item)| item.seconds > 0.0)
            .min_by(|a, b| {
                a.1.seconds
                    .total_cmp(&b.1.seconds)
                    .then_with(|| a.0.cmp(&b.0))
            });
        let changes = self.report.previous.as_ref().filter(|_| self.compare).into_iter().flat_map(|comparison| {
            rows.iter().filter_map(move |&(id, _)| {
            let now = comparison.now.subjects.get(&id).copied().unwrap_or_default();
            let before = comparison.before.subjects.get(&id).copied().unwrap_or_default();
            (now.seconds > 0.0 || before.seconds > 0.0).then(|| Insight::new(
                Icon::Chart, "Subject allocation across periods",
                "{} had {} of study time and {} sessions in {} versus {} and {} sessions in {}.",
                &[&subject_name(self.data, id), &model::duration(now.seconds), &now.sessions, &range_label(comparison.current),
                    &model::duration(before.seconds), &before.sessions, &range_label(comparison.previous)],
            ))
            })
        });
        let inactive = rows.iter().filter_map(|&(id, _)| {
            insights::inactive_subject(self.data, id, self.index.last_subject(id), self.today)
        });
        panel(
            ui,
            Icon::Plan,
            "Subject insights",
            "Selected period · last recorded study uses all history",
            |ui| {
                insight_rows(
                    ui,
                    [
                        insights::allocation(summary, self.data),
                        smallest
                            .filter(|_| summary.subjects.len() >= 2)
                            .map(|(id, item)| {
                                Insight::new(
                                    Icon::Book,
                                    "Smallest recorded share",
                                    "{} accounted for {} of recorded study time.",
                                    &[
                                        &subject_name(self.data, *id),
                                        &percentage(item.seconds, summary.seconds),
                                    ],
                                )
                            }),
                    ]
                    .into_iter()
                    .flatten()
                    .chain(changes)
                    .chain(inactive),
                    "Subject observations appear as you record study activity.",
                );
            },
        );
    }
}

pub fn distribution(
    ui: &mut Ui,
    data: &Data,
    summary: &Summary,
    tab: Tab,
    selected: Option<Id>,
    hover: &mut Option<(Tab, Id)>,
) -> Option<Id> {
    panel(ui, Icon::Chart, "Study time by subject", "", |ui| {
        let all = HashSet::new();
        let mut rows = subject_rows(data, summary, &all, SubjectSort::Time);
        rows.retain(|(_, subject)| subject.seconds > 0.0);
        if rows.is_empty() {
            empty(ui);
            return None;
        }
        caption(
            ui,
            &locale::message("{} subjects with recorded time", &[&rows.len()]),
        );
        let wedges: Vec<_> = rows
            .iter()
            .map(|(id, stats)| Wedge {
                name: subject_name(data, *id).into(),
                seconds: stats.seconds,
                color: subject_color(ui, data, *id),
            })
            .collect();
        let locate = |id| rows.iter().position(|(subject, _)| *subject == id);
        let previous_hover = hover
            .filter(|(owner, _)| *owner == tab)
            .and_then(|(_, id)| locate(id));
        let side_by_side = ui.available_width() > 360.0;
        let content_width = ui.available_width();
        let mut show = |ui: &mut Ui| {
            let (graph_hover, graph_action) =
                chart::donut(ui, &wedges, selected.and_then(locate), previous_hover);
            let mut legend_hover = None;
            let mut legend_action = None;
            ui.with_layout(egui::Layout::top_down(locale::align()), |ui| {
                // Give the legend the remaining width and let every row contribute
                // to the card's height instead of clipping it in an inner scroller.
                let width = if side_by_side {
                    content_width - 166.0 - ui.spacing().item_spacing.x
                } else {
                    content_width
                };
                ui.set_width(width.max(0.0));
                for (i, &(id, stats)) in rows.iter().enumerate() {
                    let name = subject_name(data, id);
                    let label = format!(
                        "{name}\n{} · {}",
                        model::duration(stats.seconds),
                        percentage(stats.seconds, summary.seconds)
                    );
                    let response = subject_label(
                        ui,
                        wedges[i].color,
                        &label,
                        graph_hover == Some(i) || selected == Some(id),
                    )
                    .on_hover_text(locale::user_text(format!(
                        "{name}\n{} · {}",
                        exact_time(stats.seconds),
                        percentage(stats.seconds, summary.seconds)
                    )));
                    if response.hovered() {
                        legend_hover = Some(i);
                    }
                    if response.clicked() {
                        legend_action = Some(i);
                    }
                }
            });
            let next = graph_hover.or(legend_hover).map(|i| (tab, rows[i].0));
            if *hover != next {
                *hover = next;
                ui.ctx().request_repaint();
            }
            graph_action.or(legend_action).map(|i| rows[i].0)
        };
        if side_by_side {
            let layout = if locale::rtl() {
                egui::Layout::right_to_left(egui::Align::Min)
            } else {
                egui::Layout::left_to_right(egui::Align::Min)
            };
            ui.with_layout(layout, show).inner
        } else {
            show(ui)
        }
    })
}

fn comparison_table(
    ui: &mut Ui,
    data: &Data,
    rows: &[(Id, Subject)],
    total: f64,
    selected: Option<Id>,
    sort: &mut SubjectSort,
) -> Option<Id> {
    panel(
        ui,
        Icon::Chart,
        "Subject comparison",
        "Sessions and last studied dates are for the selected period.",
        |ui| {
            locale::row(ui, true, |ui| {
                ui.label(locale::text("Sort by"));
                combo(
                    ui,
                    "Subject sort",
                    sort,
                    &SubjectSort::ALL,
                    SubjectSort::label,
                );
            });
            if rows.is_empty() {
                caption(ui, "There are no subjects to compare.");
                return None;
            }
            let width = ui.available_width();
            let wide = width >= 610.0;
            let compact = width < 420.0;
            let mut headers = vec![
                "Subject name",
                "Study time",
                "Share",
                "Sessions",
                "Last studied",
            ];
            if wide {
                headers.push("Avg. session");
            }
            let mut table = TableBuilder::new(ui)
                .striped(true)
                .resizable(true)
                .max_scroll_height(220.0)
                .min_scrolled_height(0.0)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center));
            if locale::rtl() {
                headers.reverse();
            }
            for header in &headers {
                let column = match *header {
                    "Subject name" => Column::remainder()
                        .at_least(if compact { 55.0 } else { 90.0 })
                        .clip(true),
                    "Share" | "Sessions" => Column::initial(if compact { 38.0 } else { 55.0 })
                        .at_least(32.0)
                        .clip(true),
                    "Last studied" => Column::initial(if compact { 76.0 } else { 100.0 })
                        .at_least(62.0)
                        .clip(true),
                    _ => Column::initial(if compact { 59.0 } else { 82.0 })
                        .at_least(48.0)
                        .clip(true),
                };
                table = table.column(column);
            }
            let mut clicked = None;
            table
                .header(25.0, |mut row| {
                    for header in &headers {
                        row.col(|ui| {
                            ui.add(
                                egui::Label::new(locale::rich(header).strong().small()).truncate(),
                            )
                            .on_hover_text(locale::text(header));
                        });
                    }
                })
                .body(|body| {
                    body.rows(27.0, rows.len(), |mut row| {
                        let (id, item) = rows[row.index()];
                        row.set_selected(selected == Some(id));
                        for &header in &headers {
                            row.col(|ui| {
                                if header == "Subject name" {
                                    if subject_button(ui, data, id, selected == Some(id)).clicked()
                                    {
                                        clicked = Some(id);
                                    }
                                } else {
                                    let value = match header {
                                        "Study time" => model::duration(item.seconds),
                                        "Share" => percentage(item.seconds, total),
                                        "Sessions" => item.sessions.to_string(),
                                        "Last studied" => date_or_dash(item.last),
                                        _ if item.sessions > 0 => {
                                            model::duration(item.seconds / item.sessions as f64)
                                        }
                                        _ => "—".into(),
                                    };
                                    ui.add(egui::Label::new(locale::user_text(&value)).truncate())
                                        .on_hover_text(locale::user_text(value));
                                }
                            });
                        }
                    });
                });
            clicked
        },
    )
}

fn subject_rows(
    data: &Data,
    summary: &Summary,
    filter: &HashSet<Id>,
    order: SubjectSort,
) -> Vec<(Id, Subject)> {
    let mut rows: Vec<_> = data
        .pillars
        .iter()
        .filter(|pillar| filter.is_empty() || filter.contains(&pillar.id))
        .map(|pillar| {
            (
                pillar.id,
                summary
                    .subjects
                    .get(&pillar.id)
                    .copied()
                    .unwrap_or_default(),
            )
        })
        .chain(
            summary
                .subjects
                .iter()
                .filter(|(id, _)| data.pillar(**id).is_none())
                .map(|(&id, &stats)| (id, stats)),
        )
        .collect();
    rows.sort_by(|(a_id, a), (b_id, b)| {
        let by = match order {
            SubjectSort::Time => b.seconds.total_cmp(&a.seconds),
            SubjectSort::Name => std::cmp::Ordering::Equal,
            SubjectSort::Sessions => b.sessions.cmp(&a.sessions),
            SubjectSort::Recent => b.last.cmp(&a.last),
        };
        by.then_with(|| {
            subject_name(data, *a_id)
                .to_lowercase()
                .cmp(&subject_name(data, *b_id).to_lowercase())
        })
        .then_with(|| a_id.cmp(b_id))
    });
    rows
}

fn subject_button(ui: &mut Ui, data: &Data, id: Id, selected: bool) -> egui::Response {
    let name = subject_name(data, id);
    subject_label(ui, subject_color(ui, data, id), name, selected)
        .on_hover_text(locale::user_text(name))
}

fn subject_label(ui: &mut Ui, color: egui::Color32, label: &str, selected: bool) -> egui::Response {
    let id = egui::Id::new("subject-dot");
    let slot = egui::Atom::custom(id, egui::Vec2::splat(10.0));
    let text = egui::RichText::new(locale::user_text(label)).size(12.0);
    let content = if locale::rtl() {
        egui::Button::new((text, slot))
    } else {
        egui::Button::new((slot, text))
    };
    let wrap = if label.contains('\n') {
        egui::TextWrapMode::Wrap
    } else {
        egui::TextWrapMode::Truncate
    };
    let button = content
        .selected(selected)
        .frame(selected)
        .wrap_mode(wrap)
        .atom_ui(ui);
    if let Some(rect) = button.rect(id) {
        ui.painter().circle_filled(rect.center(), 4.0, color);
    }
    button.response
}

fn percentage(seconds: f64, total: f64) -> String {
    if total <= 0.0 {
        "—".into()
    } else {
        format!("{:.1}%", ratio(seconds, total) * 100.0)
    }
}

fn compact_date(range: Range) -> String {
    if range.days() <= 7 {
        locale::date(range.start, "%d %b")
    } else {
        crate::analytics::month_label(range.start, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analytics::{Comparison, tests::fixture};
    use crate::model::{Language, add_days};

    fn render(width: f32, draw: impl FnMut(&mut Ui)) -> egui::FullOutput {
        let context = egui::Context::default();
        widgets::set_typefaces(&context);
        let mut draw = draw;
        context.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 2400.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| draw(ui));
            },
        )
    }

    #[test]
    fn seven_subject_legend_grows_to_show_every_entry_in_both_directions() {
        let mut data = fixture();
        let template = data.pillars[0].clone();
        data.pillars = (0..7)
            .map(|i| {
                let mut pillar = template.clone();
                pillar.id = Id::new_v4();
                pillar.name = format!("Subject {i} with a long descriptive name");
                pillar
            })
            .collect();
        let mut summary = Summary::default();
        for (i, pillar) in data.pillars.iter().enumerate() {
            let seconds = (7 - i) as f64 * 600.0;
            summary.seconds += seconds;
            summary.subjects.insert(
                pillar.id,
                Subject {
                    seconds,
                    ..Default::default()
                },
            );
        }
        for language in [Language::English, Language::Arabic] {
            locale::set(language);
            for width in [360.0, 425.0, 795.0] {
                let mut height = 0.0;
                let mut panel_bounds = egui::Rect::NOTHING;
                let output = render(width, |ui| {
                    let start = ui.cursor().top();
                    let left = ui.max_rect().left();
                    let right = ui.max_rect().right();
                    distribution(ui, &data, &summary, Tab::Subjects, None, &mut None);
                    height = ui.cursor().top() - start;
                    panel_bounds = egui::Rect::from_min_max(
                        egui::pos2(left, start),
                        egui::pos2(right, ui.cursor().top()),
                    );
                });
                assert!(height > 260.0, "legend must expand the panel");
                for pillar in &data.pillars {
                    let shape = output
                        .shapes
                        .iter()
                        .find_map(|primitive| match &primitive.shape {
                            egui::Shape::Text(text)
                                if text.galley.job.text.starts_with(&pillar.name) =>
                            {
                                Some((primitive.clip_rect, text))
                            }
                            _ => None,
                        })
                        .expect("every legend entry is rendered");
                    let bounds = shape.1.galley.rect.translate(shape.1.pos.to_vec2());
                    assert!(
                        shape.0.contains_rect(bounds),
                        "legend entry is clipped: {}",
                        pillar.name
                    );
                    assert!(
                        panel_bounds.contains_rect(bounds),
                        "legend entry must fit inside its card: {}",
                        pillar.name
                    );
                }
            }
        }
        locale::set(Language::English);
    }

    #[test]
    fn all_subject_comparisons_and_inactivity_are_visible_for_every_selection() {
        locale::set(Language::English);
        let data = fixture();
        let index = Index::new(&data);
        let today = model::today();
        let range = Range::new(add_days(today, -30), today);
        let prior = Range::new(add_days(today, -60), range.start);
        let filter = HashSet::new();
        let report = Report {
            summary: index.summary(range, &filter),
            buckets: Vec::new(),
            previous: Some(Comparison {
                current: range,
                previous: prior,
                now: index.summary(range, &filter),
                before: index.summary(prior, &filter),
            }),
        };
        let rows = subject_rows(&data, &report.summary, &filter, SubjectSort::Time);
        let expected_inactive = rows
            .iter()
            .filter(|(id, _)| {
                insights::inactive_subject(&data, *id, index.last_subject(*id), today).is_some()
            })
            .count();
        assert!(expected_inactive > 0);
        for selected in std::iter::once(None).chain(rows.iter().map(|(id, _)| Some(*id))) {
            let mut detail = selected;
            let mut hover = None;
            let mut aggregation = Aggregation::Day;
            let mut filter = HashSet::new();
            let mut sort = SubjectSort::Time;
            let output = render(1200.0, |ui| {
                // Render the entire tab so subject detail height and the paired
                // layout cannot hide observations when the selection changes.
                Subjects {
                    data: &data,
                    range,
                    report: &report,
                    detail: &mut detail,
                    sort: &mut sort,
                    hover: &mut hover,
                    aggregation: &mut aggregation,
                    filter: &mut filter,
                    compare: true,
                    today,
                    index: &index,
                }
                .show(ui);
            });
            let count_title = |title: &str| {
                output.shapes.iter().filter(|primitive| {
                matches!(&primitive.shape, egui::Shape::Text(text) if text.galley.job.text == title)
            }).count()
            };
            assert_eq!(count_title("Subject allocation across periods"), rows.len());
            assert_eq!(count_title("Last recorded study"), expected_inactive);
            assert_eq!(count_title("Largest share of study time"), 1);
            assert_eq!(count_title("Smallest recorded share"), 1);
        }
    }
}
