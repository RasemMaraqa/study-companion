use std::collections::BTreeMap;

use chrono::{Datelike, NaiveDate};
use eframe::egui::{
    self, Align2, Color32, FontId, Mesh, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2,
};

use crate::{locale, model, widgets};

use super::{date_label, exact_time, stats::Range};

pub struct Point {
    pub label: String,
    pub detail: String,
    pub value: f64,
    pub segments: Vec<(f64, Color32)>,
}

impl Point {
    pub fn new(label: String, detail: String, value: f64) -> Self {
        Self {
            label,
            detail,
            value,
            segments: Vec::new(),
        }
    }
}

#[derive(Clone, Copy)]
pub enum Unit {
    Time,
    Sessions,
    Days,
    Percent,
}

impl Unit {
    fn label(self) -> &'static str {
        match self {
            Self::Time => "Study time",
            Self::Sessions => "Sessions",
            Self::Days => "Active days",
            Self::Percent => "Share of sessions",
        }
    }

    fn tick(self, value: f64) -> String {
        match self {
            Self::Time => model::duration(value),
            Self::Percent => format!("{value:.0}%"),
            _ => format!("{value:.0}"),
        }
    }
}

pub fn plot(ui: &mut Ui, points: &[Point], unit: Unit, line: bool, goal: Option<f64>, height: f32) {
    let colors = widgets::colors(ui);
    let ink = widgets::rgb(colors.muted);
    let border = widgets::rgb(colors.border);
    let accent = widgets::rgb(colors.accent);
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let rtl = locale::rtl();
    let axis = rect.shrink2(vec2(8.0, 3.0));
    let chart = Rect::from_min_max(
        axis.min + vec2(if rtl { 0.0 } else { 61.0 }, 24.0),
        axis.max - vec2(if rtl { 61.0 } else { 0.0 }, 28.0),
    );
    if !ui.is_rect_visible(rect)
        || chart.width() < 48.0
        || chart.height() < 25.0
        || points.is_empty()
    {
        return;
    }

    let painter = ui.painter();
    let font = FontId::proportional(11.0);
    let maximum = points
        .iter()
        .map(|point| point.value)
        .fold(goal.unwrap_or(0.0), f64::max);
    let step = tick_step(maximum, unit);
    let ticks = (maximum / step).ceil().max(3.0) as u32;
    let ceiling = f64::from(ticks) * step;
    let y = |value| chart.bottom() - (value / ceiling) as f32 * chart.height();
    let (label_x, label_align) = if rtl {
        (chart.right() + 6.0, Align2::LEFT_CENTER)
    } else {
        (chart.left() - 6.0, Align2::RIGHT_CENTER)
    };
    let (header_x, header_align) = if rtl {
        (chart.right(), Align2::RIGHT_TOP)
    } else {
        (chart.left(), Align2::LEFT_TOP)
    };
    painter.text(
        pos2(header_x, axis.top()),
        header_align,
        locale::text(unit.label()),
        font.clone(),
        ink,
    );
    for tick in 0..=ticks {
        let value = f64::from(tick) * step;
        painter.hline(chart.x_range(), y(value), Stroke::new(1.0_f32, border));
        painter.text(
            pos2(label_x, y(value)),
            label_align,
            locale::user_text(unit.tick(value)),
            font.clone(),
            ink,
        );
    }
    let width = chart.width() / points.len() as f32;
    let x = |index: usize| {
        let offset = (index as f32 + 0.5) * width;
        if rtl {
            chart.right() - offset
        } else {
            chart.left() + offset
        }
    };
    let hovered = response
        .hover_pos()
        .filter(|&pos| chart.contains(pos))
        .map(|pos| {
            let offset = if rtl {
                chart.right() - pos.x
            } else {
                pos.x - chart.left()
            };
            ((offset / width) as usize).min(points.len() - 1)
        });

    if let Some(i) = hovered {
        let band =
            Rect::from_center_size(pos2(x(i), chart.center().y), vec2(width, chart.height()));
        painter.rect_filled(band, 3, widgets::rgb(colors.field));
    }
    if line {
        let vertices: Vec<_> = points
            .iter()
            .enumerate()
            .map(|(i, p)| pos2(x(i), y(p.value)))
            .collect();
        let mut fill = Mesh::default();
        for pair in vertices.windows(2) {
            let base = fill.vertices.len() as u32;
            for pos in pair {
                fill.colored_vertex(*pos, accent.gamma_multiply(0.30));
            }
            for pos in pair {
                fill.colored_vertex(pos2(pos.x, chart.bottom()), accent.gamma_multiply(0.03));
            }
            fill.add_triangle(base, base + 1, base + 2);
            fill.add_triangle(base + 1, base + 3, base + 2);
        }
        painter.add(Shape::mesh(fill));
        if vertices.len() > 1 {
            painter.add(Shape::line(vertices.clone(), Stroke::new(2.25_f32, accent)));
        }
        let marker = vertices[hovered.unwrap_or(vertices.len() - 1)];
        painter.circle_filled(marker, 3.7, accent);
        painter.circle_stroke(marker, 3.7, Stroke::new(1.0_f32, ui.visuals().window_fill));
    } else {
        let bar_width = (width * 0.72).clamp(1.0, 48.0);
        for (i, point) in points.iter().enumerate() {
            let default = [(point.value, accent)];
            let segments = if point.segments.is_empty() {
                &default[..]
            } else {
                &point.segments
            };
            let mut baseline = 0.0;
            for &(value, color) in segments {
                let top = y(baseline + value).min(y(baseline) - 1.0).max(chart.top());
                if value > 0.0 {
                    let bar = Rect::from_min_max(
                        pos2(x(i) - bar_width * 0.5, top),
                        pos2(x(i) + bar_width * 0.5, y(baseline)),
                    );
                    let muted = color.lerp_to_gamma(ui.visuals().window_fill, 0.23);
                    painter.rect_filled(
                        bar,
                        if segments.len() == 1 { 4 } else { 0 },
                        if hovered == Some(i) { color } else { muted },
                    );
                }
                baseline += value;
            }
        }
    }
    if let Some(goal) = goal {
        let line = [pos2(chart.left(), y(goal)), pos2(chart.right(), y(goal))];
        painter.extend(Shape::dashed_line(
            &line,
            Stroke::new(1.0_f32, ink),
            5.0,
            4.0,
        ));
    }

    let every = (66.0 / width).ceil().max(1.0) as usize;
    for (i, point) in points.iter().enumerate() {
        if i % every == 0 {
            let center = x(i).clamp(chart.left() + 24.0, chart.right() - 24.0);
            painter.text(
                pos2(center, chart.bottom() + 9.0),
                Align2::CENTER_TOP,
                locale::user_text(&point.label),
                font.clone(),
                ink,
            );
        }
    }
    if let Some(i) = hovered {
        response.on_hover_ui(|ui| {
            ui.set_max_width(340.0);
            ui.label(locale::user_text(&points[i].detail));
        });
    }
}

fn tick_step(max: f64, unit: Unit) -> f64 {
    if matches!(unit, Unit::Time) {
        for step in [
            1.0, 5.0, 15.0, 30.0, 60.0, 300.0, 900.0, 1800.0, 3600.0, 7200.0, 18000.0, 36000.0,
        ] {
            if max / 4.0 <= step {
                return step;
            }
        }
        return nice_step(max / 14400.0) * 3600.0;
    }
    nice_step(max / 4.0)
}

fn nice_step(raw: f64) -> f64 {
    let power = 10.0_f64.powf(raw.max(1.0).log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .find(|factor| *factor * power >= raw)
        .unwrap_or(10.0)
        * power
}

pub fn arc(center: Pos2, radius: f32, start: f32, sweep: f32) -> Vec<Pos2> {
    let steps = (sweep.abs() * 20.0).ceil().max(2.0) as usize;
    (0..=steps)
        .map(|i| {
            let angle = start + sweep * i as f32 / steps as f32;
            center + radius * vec2(angle.cos(), angle.sin())
        })
        .collect()
}

pub fn goal_ring(ui: &mut Ui, actual: f64, goal: f64) {
    let size = ui.available_width().clamp(115.0, 160.0);
    let (rect, _) = ui.allocate_exact_size(vec2(size, size - 10.0), Sense::hover());
    let center = rect.center() + vec2(0.0, 7.0);
    let radius = size * 0.43;
    let colors = widgets::colors(ui);
    let start = std::f32::consts::PI * 0.74;
    let sweep = std::f32::consts::TAU * 0.76;
    ui.painter().add(Shape::line(
        arc(center, radius, start, sweep),
        Stroke::new(10.0_f32, widgets::rgb(colors.field_border)),
    ));
    let progress = super::stats::ratio(actual, goal).clamp(0.0, 1.0) as f32;
    if progress > 0.0 {
        ui.painter().add(Shape::line(
            arc(center, radius, start, sweep * progress),
            Stroke::new(10.0_f32, widgets::rgb(colors.accent)),
        ));
    }
    let text = |offset, label: String, font, color| {
        ui.painter().text(
            center + vec2(0.0, offset),
            Align2::CENTER_CENTER,
            locale::user_text(label),
            FontId::proportional(font),
            color,
        );
    };
    text(
        -28.0,
        locale::translate("Weekly goal").into(),
        12.0,
        widgets::rgb(colors.muted),
    );
    text(
        -5.0,
        model::duration(actual),
        23.0,
        widgets::rgb(colors.text),
    );
    let target = if goal > 0.0 {
        model::duration(goal)
    } else {
        "—".into()
    };
    text(17.0, target, 12.0, widgets::rgb(colors.muted));
}

pub struct Wedge {
    pub name: String,
    pub seconds: f64,
    pub color: Color32,
}

pub fn donut(
    ui: &mut Ui,
    wedges: &[Wedge],
    selected: Option<usize>,
    hovered: Option<usize>,
) -> (Option<usize>, Option<usize>) {
    let size = ui.available_width().clamp(112.0, 166.0);
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let center = rect.center();
    let radius = size * 0.41;
    let stroke = (size * 0.12).min(20.0);
    let total = wedges.iter().map(|wedge| wedge.seconds).sum::<f64>();
    let mut start = -std::f32::consts::FRAC_PI_2;
    let hit = response
        .hover_pos()
        .filter(|&pos| ((pos - center).length() - radius).abs() <= stroke / 2.0 + 2.0)
        .map(|pos| ((pos - center).angle() - start).rem_euclid(std::f32::consts::TAU));
    let mut active = None;
    let colors = widgets::colors(ui);
    if total <= 0.0 {
        ui.painter().circle_stroke(
            center,
            radius,
            Stroke::new(stroke, widgets::rgb(colors.field)),
        );
    }
    for (i, wedge) in wedges.iter().enumerate() {
        let sweep = (wedge.seconds / total) as f32 * std::f32::consts::TAU;
        let under_pointer = hit
            .is_some_and(|hit| hit < start + std::f32::consts::FRAC_PI_2 + sweep)
            && active.is_none();
        if under_pointer {
            active = Some(i);
        }
        let gap = if wedges.len() > 1 {
            0.035_f32.min(sweep * 0.21)
        } else {
            0.0
        };
        let emphasized =
            hovered == Some(i) || under_pointer || (hovered.is_none() && selected == Some(i));
        ui.painter().add(Shape::line(
            arc(center, radius, start + gap, sweep - 2.0 * gap),
            Stroke::new(stroke + if emphasized { 4.0 } else { 0.0 }, wedge.color),
        ));
        start += sweep;
    }
    ui.painter().text(
        center - vec2(0.0, 6.0),
        Align2::CENTER_CENTER,
        locale::user_text(model::duration(total)),
        FontId::proportional(if size < 135.0 { 14.0 } else { 18.0 }),
        widgets::rgb(colors.text),
    );
    ui.painter().text(
        center + vec2(0.0, 13.0),
        Align2::CENTER_CENTER,
        locale::text("Study time"),
        FontId::proportional(11.0),
        widgets::rgb(colors.muted),
    );
    let clicked = active.filter(|_| response.clicked());
    if let Some(i) = active {
        let wedge = &wedges[i];
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(locale::user_text(format!(
                "{} · {} · {:.1}%",
                wedge.name,
                exact_time(wedge.seconds),
                wedge.seconds / total * 100.0
            )));
    }
    (active, clicked)
}

pub fn sparkline(ui: &mut Ui, values: &[f64], color: Color32) {
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width().clamp(40.0, 132.0), 26.0),
        Sense::hover(),
    );
    if values.is_empty() {
        return;
    }
    let maximum = values.iter().copied().fold(1.0, f64::max);
    let points: Vec<_> = values
        .iter()
        .enumerate()
        .map(|(i, value)| {
            let step = rect.width() / values.len().max(2).saturating_sub(1) as f32;
            let x = if locale::rtl() {
                rect.right() - i as f32 * step
            } else {
                rect.left() + i as f32 * step
            };
            pos2(
                x,
                rect.bottom() - (value / maximum) as f32 * (rect.height() - 3.0),
            )
        })
        .collect();
    if points.len() == 1 {
        ui.painter()
            .circle_filled(pos2(rect.center().x, points[0].y), 2.0, color);
    } else {
        ui.painter()
            .add(Shape::line(points, Stroke::new(1.6_f32, color)));
    }
}

pub fn activity_heatmap(
    ui: &mut Ui,
    range: Range,
    today: NaiveDate,
    days: &BTreeMap<NaiveDate, f64>,
    week_start: u8,
) -> Option<NaiveDate> {
    let start = model::week_start(range.start, week_start);
    let columns = ((range.end - start).num_days() + 6) / 7;
    let rtl = locale::rtl();
    let label_width = 38.0;
    let step = ((ui.available_width() - label_width - 5.0) / columns as f32).clamp(4.0, 19.0);
    let row_step = step.clamp(10.0, 16.0);
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), 25.0 + 7.0 * row_step),
        Sense::hover(),
    );
    let colors = widgets::colors(ui);
    let ink = widgets::rgb(colors.muted);
    let x = |column| {
        let offset = label_width + column as f32 * step;
        if rtl {
            rect.right() - offset - step
        } else {
            rect.left() + offset
        }
    };
    let font = FontId::proportional(10.0);
    let mut chosen = None;
    let mut last_month_x = -1000.0_f32;
    let painter = ui.painter().clone();
    for row in 0..7 {
        if row % 2 == 0 || row_step >= 13.0 {
            let index = (row + usize::from(week_start)) % 7;
            painter.text(
                pos2(
                    if rtl { rect.right() } else { rect.left() },
                    rect.top() + 25.0 + row as f32 * row_step,
                ),
                if rtl {
                    Align2::RIGHT_TOP
                } else {
                    Align2::LEFT_TOP
                },
                locale::text(super::WEEKDAY_SHORT[index]),
                font.clone(),
                ink,
            );
        }
    }
    for offset in 0..7 * columns {
        let date = model::add_days(start, offset);
        if date < range.start || date >= range.end {
            continue;
        }
        let x = x(offset / 7);
        let y = rect.top() + 24.0 + (offset % 7) as f32 * row_step;
        if (date.day() == 1 || date == range.start) && (x - last_month_x).abs() >= 43.0 {
            painter.text(
                pos2(if rtl { x + step } else { x }, rect.top() + 4.0),
                if rtl {
                    Align2::RIGHT_TOP
                } else {
                    Align2::LEFT_TOP
                },
                locale::user_text(super::month_label(date, false)),
                font.clone(),
                ink,
            );
            last_month_x = x;
        }
        let cell = Rect::from_min_size(pos2(x, y), vec2((step - 2.0).max(2.5), row_step - 2.0));
        let seconds = days.get(&date).copied().unwrap_or_default();
        let future = date > today;
        let response = ui.interact(
            cell,
            ui.id().with(date),
            if future {
                Sense::hover()
            } else {
                Sense::click()
            },
        );
        if future {
            painter.rect_stroke(
                cell,
                2,
                Stroke::new(1.0_f32, widgets::rgb(colors.border)),
                egui::StrokeKind::Inside,
            );
        } else {
            painter.rect_filled(cell, 2, heat_color(ui, seconds));
        }
        if response.hovered() || response.has_focus() {
            painter.rect_stroke(
                cell,
                2,
                Stroke::new(1.2_f32, widgets::rgb(colors.focus)),
                egui::StrokeKind::Inside,
            );
        }
        if response.clicked() {
            chosen = Some(date);
        }
        let detail = if future {
            locale::translate("Future date").into()
        } else {
            exact_time(seconds)
        };
        if !future {
            response.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Button,
                    true,
                    format!("{} · {detail}", date_label(date)),
                )
            });
        }
        response.on_hover_text(locale::user_text(format!(
            "{} · {detail}",
            date_label(date)
        )));
    }
    locale::row(ui, true, |ui| {
        ui.label(locale::rich("No activity").small().weak());
        for (seconds, text) in [
            (0.0, "No activity"),
            (1.0, "Under 1 hour"),
            (3600.0, "1–2 hours"),
            (7200.0, "2–3 hours"),
            (10800.0, "3 hours or more"),
        ] {
            let (cell, response) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
            ui.painter().rect_filled(cell, 2, heat_color(ui, seconds));
            response.on_hover_text(locale::text(text));
        }
        ui.label(locale::rich("More study time").small().weak());
        if range.end > model::add_days(today, 1) {
            let (cell, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
            ui.painter().rect_stroke(
                cell,
                2,
                Stroke::new(1.0_f32, widgets::rgb(colors.border)),
                egui::StrokeKind::Inside,
            );
            ui.label(locale::rich("Future date").small().weak());
        }
    });
    ui.label(locale::rich("Select a day to open Calendar").small().weak());
    chosen
}

fn heat_color(ui: &Ui, seconds: f64) -> Color32 {
    let colors = widgets::colors(ui);
    let floor = widgets::rgb(colors.field);
    let ceiling = widgets::rgb(colors.accent);
    let blend = match seconds {
        s if s <= 0.0 => 0.0,
        s if s < 3600.0 => 0.31,
        s if s < 7200.0 => 0.52,
        s if s < 10800.0 => 0.74,
        _ => 1.0,
    };
    floor.lerp_to_gamma(ceiling, blend)
}
