mod habits;
mod journey;
mod overview;
mod subjects;

pub(super) use habits::Habits;
pub(super) use journey::JourneyTab;
pub(super) use overview::Overview;
pub(super) use subjects::Subjects;

use chrono::{Datelike, NaiveDate};
use eframe::egui::{self, Ui};

use crate::{icons::Icon, locale, model, widgets};

use super::{
    Comparison, NO_ACTIVITY, date_label,
    insights::{self, Insight},
    range_label,
    stats::{Range, Summary, month_start, ratio, shift_month},
};

fn panel<R>(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    subtitle: &str,
    draw: impl FnOnce(&mut Ui) -> R,
) -> R {
    widgets::card(ui, |ui| {
        locale::row(ui, false, |ui| {
            let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(19.0), egui::Sense::hover());
            icon.paint(ui, rect.center(), 18.0, widgets::accent(ui));
            ui.label(locale::rich(name).heading().size(18.0).strong());
        });
        if !subtitle.is_empty() {
            ui.label(locale::rich(subtitle).small().weak());
        }
        ui.add_space(6.0);
        draw(ui)
    })
}

fn pair(ui: &mut Ui, breakpoint: f32, first: impl FnOnce(&mut Ui), second: impl FnOnce(&mut Ui)) {
    if ui.available_width() < breakpoint {
        first(ui);
        ui.add_space(10.0);
        second(ui);
    } else {
        ui.columns(2, |columns| {
            let start = usize::from(locale::rtl());
            first(&mut columns[start]);
            second(&mut columns[1 - start]);
        });
    }
}

fn caption(ui: &mut Ui, text: &str) {
    ui.label(locale::rich(text).small().weak());
}

fn empty(ui: &mut Ui) {
    ui.add_space(9.0);
    caption(ui, NO_ACTIVITY);
    ui.add_space(9.0);
}

fn insight_rows(ui: &mut Ui, rows: impl IntoIterator<Item = Insight>, empty_label: &str) {
    let mut rows = rows.into_iter().peekable();
    if rows.peek().is_none() {
        caption(ui, empty_label);
        return;
    }
    for row in rows {
        let theme = widgets::colors(ui);
        egui::Frame::new()
            .fill(widgets::rgb(theme.field))
            .stroke(egui::Stroke::new(1.0_f32, widgets::rgb(theme.border)))
            .corner_radius(widgets::CONTROL_RADIUS)
            .inner_margin(egui::Margin::symmetric(11, 7))
            .show(ui, |ui| {
                let width = (ui.available_width() - 1.0).max(0.0);
                ui.set_min_width(width);
                locale::row(ui, false, |ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::Vec2::splat(18.0), egui::Sense::hover());
                    row.icon
                        .paint(ui, rect.center(), 16.0, widgets::rgb(theme.accent));
                    ui.with_layout(egui::Layout::top_down(locale::align()), |ui| {
                        ui.add(egui::Label::new(locale::rich(row.title).strong()).wrap());
                        ui.add(egui::Label::new(locale::rich(&row.detail).small().weak()).wrap());
                    });
                });
            });
        ui.add_space(3.0);
    }
}

fn metrics(ui: &mut Ui, values: &[(&str, String)]) {
    let per_row = (ui.available_width() / 123.0).floor().max(1.0) as usize;
    for group in values.chunks(per_row.min(values.len().max(1))) {
        ui.columns(group.len(), |columns| {
            let len = columns.len();
            for (i, (label, value)) in group.iter().enumerate() {
                let column = &mut columns[if locale::rtl() { len - 1 - i } else { i }];
                column.with_layout(egui::Layout::top_down(locale::align()), |ui| {
                    ui.label(locale::rich(value).heading().size(21.0).strong());
                    caption(ui, label);
                });
            }
        });
        ui.add_space(5.0);
    }
}

fn comparison(ui: &mut Ui, value: Option<&Comparison>) {
    let Some(value) = value else {
        caption(
            ui,
            "There are not enough comparable completed days in the recorded history.",
        );
        return;
    };
    let change = insights::duration_change(value.now.seconds, value.before.seconds);
    ui.label(
        locale::rich(locale::message("Study time difference: {}", &[&change]))
            .small()
            .strong(),
    );
    let current = range_label(value.current);
    let previous = range_label(value.previous);
    let pretty = locale::message(
        "{}: {} and {} active days · {}: {} and {} active days",
        &[
            &current,
            &model::duration(value.now.seconds),
            &value.now.active,
            &previous,
            &model::duration(value.before.seconds),
            &value.before.active,
        ],
    );
    caption(ui, &pretty);
}

fn active_days(summary: &Summary, range: Range) -> String {
    format!(
        "{} / {} ({:.1}%)",
        summary.active,
        range.days(),
        ratio(summary.active as f64, range.days() as f64) * 100.0
    )
}

fn days_per_week(summary: &Summary, range: Range) -> String {
    format!(
        "{:.1}",
        ratio(summary.active as f64 * 7.0, range.days() as f64)
    )
}

fn last_session(summary: &Summary) -> String {
    summary.last.map_or_else(
        || "—".into(),
        |(date, _, duration)| format!("{} · {}", date_label(date), model::duration(duration)),
    )
}

fn average_week(summary: &Summary, range: Range) -> String {
    if range.days() < 7 {
        return "—".into();
    }
    model::duration(ratio(summary.seconds * 7.0, range.days() as f64))
}

fn average_month(summary: &Summary, range: Range) -> String {
    let last = model::add_days(range.end, -1);
    let first = month_start(range.start);
    let next = shift_month(first, 1);
    let final_month = month_start(last);
    let final_end = shift_month(final_month, 1);
    let months = if first == final_month {
        ratio(range.days() as f64, (next - first).num_days() as f64)
    } else {
        let full_months =
            (last.year() - first.year()) * 12 + last.month() as i32 - first.month() as i32 - 1;
        f64::from(full_months)
            + ratio(
                (next - range.start).num_days() as f64,
                (next - first).num_days() as f64,
            )
            + ratio(
                (range.end - final_month).num_days() as f64,
                (final_end - final_month).num_days() as f64,
            )
    };
    if months < 1.0 {
        "—".into()
    } else {
        model::duration(ratio(summary.seconds, months))
    }
}

fn date_or_dash(date: Option<NaiveDate>) -> String {
    date.map_or_else(|| "—".into(), date_label)
}
