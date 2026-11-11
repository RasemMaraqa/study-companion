use chrono::{Datelike, Local, NaiveDate, Timelike};
use eframe::egui::{self, Align2, Button, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use egui_extras::DatePickerButton;

use crate::{
    app::{Screen, StudyApp},
    editors::Dialog,
    model::{self, Data, Id, Session, Timestamp},
    widgets,
};

impl StudyApp {
    pub fn activity_ui(&mut self, ui: &mut Ui) {
        widgets::heading(
            ui,
            "HISTORY & REVIEW",
            "Activity",
            "See when you studied and how your week is shaping up.",
        );
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(self.activity_day.year() > 1900, Button::new("← Previous"))
                .clicked()
            {
                self.activity_day = model::add_days(self.activity_day, -1);
            }
            if ui.button("Today").clicked() {
                self.activity_day = model::today();
            }
            if ui
                .add_enabled(self.activity_day.year() < 9998, Button::new("Next →"))
                .clicked()
            {
                self.activity_day = model::add_days(self.activity_day, 1);
            }
            ui.add(
                DatePickerButton::new(&mut self.activity_day)
                    .id_salt("activity-date")
                    .format("%d %b %Y"),
            )
            .on_hover_text("Choose an activity date");
            if widgets::primary(ui, "Log study manually").clicked() {
                if self.data.pillars.is_empty() {
                    self.dialog = Some(Dialog::pillar(None, Screen::Activity, 0));
                } else {
                    self.dialog = Some(Dialog::session(
                        None,
                        self.activity_day,
                        self.activity_filter,
                        &self.data,
                    ));
                }
            }
        });
        if !(1900..=9998).contains(&self.activity_day.year()) {
            self.activity_day = model::today();
        }
        ui.columns(2, |cols| {
            let mut pillars: Vec<_> = self.data.pillars.iter().collect();
            pillars.sort_by_key(|p| p.name.to_lowercase());
            let options: Vec<_> = std::iter::once(None)
                .chain(pillars.iter().map(|p| Some(p.id)))
                .collect();
            widgets::select(
                &mut cols[0],
                "activity-filter",
                "Pillar filter",
                &mut self.activity_filter,
                &options,
                |id| {
                    id.and_then(|id| self.data.pillar(id))
                        .map_or("All pillars".into(), |p| {
                            format!("{}{}", p.name, if p.archived { " (archived)" } else { "" })
                        })
                },
            );
            widgets::text_field(
                &mut cols[1],
                "Search history",
                &mut self.activity_search,
                false,
            )
            .on_hover_text("Search by subject, intention, linked task, or date.");
        });
        ui.add_space(9.0);
        widgets::title(ui, &self.activity_day.format("%A, %d %B %Y").to_string());
        let sessions = visible_sessions(
            &self.data,
            self.activity_day,
            self.activity_filter,
            &self.activity_search,
        );
        let mut from_timeline = None;
        let mut from_history = None;
        widgets::two(
            ui,
            |ui| {
                from_timeline = timeline_ui(ui, &self.data, self.activity_day, &sessions);
            },
            |ui| {
                from_history = history_ui(ui, &self.data, self.activity_day, &sessions);
            },
        );
        if let Some(id) = from_timeline.or(from_history) {
            self.dialog = Some(Dialog::Details(id));
        }
        ui.add_space(9.0);
        weekly_ui(ui, &self.data, self.activity_day);
    }
}

fn visible_sessions<'a>(
    data: &'a Data,
    day: NaiveDate,
    filter: Option<Id>,
    query: &str,
) -> Vec<&'a Session> {
    let (start, end) = model::day_range(day);
    let query = query.to_lowercase();
    let words: Vec<_> = query.split_whitespace().collect();
    let mut found: Vec<_> = data
        .sessions
        .iter()
        .filter(|session| {
            if filter.is_some_and(|id| id != session.pillar_id)
                || session.end <= start
                || session.start >= end
                || session.between(start, end) <= 0.0
            {
                return false;
            }
            if words.is_empty() {
                return true;
            }
            let pillar = data.pillar(session.pillar_id);
            let mut text = format!(
                "{} {} {} {} {} {} {}",
                data.pillar_name(session.pillar_id),
                pillar.map_or("", |p| p.description.as_str()),
                session.intention,
                data.task_name(session),
                session.task_title,
                day,
                day.format("%A %d %B %Y")
            );
            for stamp in [session.start, session.end] {
                let date = stamp.with_timezone(&Local).date_naive();
                text.push_str(&format!(
                    " {} {} {}",
                    date,
                    date.format("%A %d %B %Y"),
                    date.format("%m/%d/%Y")
                ));
            }
            let text = text.to_lowercase();
            words.iter().all(|word| text.contains(word))
        })
        .collect();
    found.sort_by_key(|s| s.start);
    found
}

#[derive(Clone, Copy)]
struct Slot {
    session: Id,
    top: f32,
    bottom: f32,
    lane: usize,
}

fn layout(
    sessions: &[&Session],
    start: Timestamp,
    end: Timestamp,
    per_hour: f32,
) -> Vec<Vec<Slot>> {
    let height = (model::seconds_between(start, end) / 3600.0) as f32 * per_hour;
    let minimum = 21.0_f32.min(height);
    let mut result: Vec<Vec<Slot>> = Vec::new();
    let mut lane_ends = Vec::new();
    let mut group_end = -1.0_f32;
    for session in sessions {
        let top = ((model::seconds_between(start, session.start) / 3600.0) as f32 * per_hour)
            .clamp(0.0, height - minimum);
        let bottom = ((model::seconds_between(start, session.end) / 3600.0) as f32 * per_hour)
            .clamp(top + minimum, height);
        if top >= group_end {
            result.push(vec![]);
            lane_ends.clear();
            group_end = -1.0;
        }
        let lane = if let Some(lane) = lane_ends.iter().position(|&at| at <= top) {
            lane_ends[lane] = bottom;
            lane
        } else {
            lane_ends.push(bottom);
            lane_ends.len() - 1
        };
        group_end = group_end.max(bottom);
        result
            .last_mut()
            .expect("each slot belongs to a group")
            .push(Slot {
                session: session.id,
                top,
                bottom,
                lane,
            });
    }
    result
}

fn timeline_ui(ui: &mut Ui, data: &Data, day: NaiveDate, sessions: &[&Session]) -> Option<Id> {
    widgets::card(ui, |ui| {
        widgets::title(ui, "Hourly timeline");
        ui.label(
            RichText::new("Local time · select a block for details")
                .small()
                .weak(),
        );
        let (start, end) = model::day_range(day);
        let per_hour = 43.0;
        let slots = layout(sessions, start, end, per_hour);
        let hours = model::seconds_between(start, end) / 3600.0;
        let key = ui.make_persistent_id(("timeline-offset", day));
        let initial = ui.ctx().data_mut(|memory| {
            let initial = memory.get_temp::<bool>(key).is_none();
            memory.insert_temp(key, true);
            initial
        });
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt(("timeline", day))
            .max_height(306.0)
            .auto_shrink([false, true]);
        if initial {
            let offset = slots
                .first()
                .and_then(|group| group.first())
                .map_or(7.0 * per_hour, |slot| (slot.top - per_hour).max(0.0));
            scroll = scroll.vertical_scroll_offset(offset);
        }
        scroll
            .show(ui, |ui| {
                let width = ui.available_width();
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(width, hours as f32 * per_hour + 10.0),
                    Sense::hover(),
                );
                let ruler = if data.preferences.time_format == model::TimeFormat::Hours12 {
                    65.0
                } else {
                    53.0
                };
                let line = ui.visuals().widgets.noninteractive.bg_stroke.color;
                ui.painter().rect_filled(rect, 5.0, ui.visuals().panel_fill);
                for hour in 0..hours.ceil() as i64 {
                    let y = rect.top() + 5.0 + hour as f32 * per_hour;
                    let stamp = (start + chrono::Duration::hours(hour)).with_timezone(&Local);
                    let pattern = if data.preferences.time_format == model::TimeFormat::Hours12 {
                        "%I:%M %p"
                    } else {
                        "%H:%M"
                    };
                    let label = if stamp.minute() == 0 {
                        stamp.format(pattern).to_string()
                    } else {
                        model::time_label(stamp.fixed_offset(), data.preferences.time_format)
                    };
                    ui.painter().text(
                        Pos2::new(rect.left() + 7.0, y + 3.0),
                        Align2::LEFT_TOP,
                        label,
                        FontId::proportional(11.0),
                        ui.visuals().weak_text_color(),
                    );
                    ui.painter().line_segment(
                        [
                            Pos2::new(rect.left() + ruler, y),
                            Pos2::new(rect.right() - 3.0, y),
                        ],
                        Stroke::new(1.0_f32, line),
                    );
                }
                let mut selected = None;
                for group in slots {
                    let lanes = group.iter().map(|slot| slot.lane).max().unwrap_or(0) + 1;
                    let lane_width = ((width - ruler - 4.0) / lanes as f32).max(1.0);
                    for slot in group {
                        let Some(session) = sessions.iter().find(|s| s.id == slot.session) else {
                            continue;
                        };
                        let Some(pillar) = data.pillar(session.pillar_id) else {
                            continue;
                        };
                        let color = widgets::pillar_color(pillar);
                        let left = rect.left() + ruler + slot.lane as f32 * lane_width;
                        let block = Rect::from_min_size(
                            Pos2::new(left, rect.top() + 5.0 + slot.top),
                            Vec2::new(
                                (lane_width - 2.0).max(1.0),
                                (slot.bottom - slot.top - 1.0).max(1.0),
                            ),
                        );
                        let fill = ui.visuals().widgets.inactive.weak_bg_fill;
                        let button = Button::new(RichText::new(&pillar.name).size(11.0).strong())
                            .fill(fill)
                            .stroke(Stroke::new(1.4_f32, color))
                            .corner_radius(7)
                            .wrap_mode(egui::TextWrapMode::Truncate);
                        let hint = format!(
                            "{} · {}–{}",
                            pillar.name,
                            model::time_label(session.start, data.preferences.time_format),
                            model::time_label(session.end, data.preferences.time_format)
                        );
                        if ui.put(block, button).on_hover_text(hint).clicked() {
                            selected = Some(session.id);
                        }
                    }
                }
                selected
            })
            .inner
    })
}

fn history_ui(ui: &mut Ui, data: &Data, day: NaiveDate, sessions: &[&Session]) -> Option<Id> {
    widgets::card(ui, |ui| {
        widgets::title(ui, "Session history");
        ui.label(
            RichText::new(format!(
                "{} session{} shown",
                sessions.len(),
                if sessions.len() == 1 { "" } else { "s" }
            ))
            .small()
            .weak(),
        );
        if sessions.is_empty() {
            ui.label("No sessions match this date and filter.");
        }
        let mut selected = None;
        for session in sessions {
            let Some(pillar) = data.pillar(session.pillar_id) else {
                continue;
            };
            ui.push_id(session.id, |ui| {
                let label = format!(
                    "{} · {} active",
                    pillar.name,
                    model::duration(session.seconds())
                );
                if ui.button(label).clicked() {
                    selected = Some(session.id);
                }
                let start = model::time_label(session.start, data.preferences.time_format);
                let end = model::time_label(session.end, data.preferences.time_format);
                let spans = session.start.with_timezone(&Local).date_naive() != day
                    || session.end.with_timezone(&Local).date_naive() != day;
                ui.label(
                    RichText::new(format!(
                        "{start} – {end}{}",
                        if spans { " · Spans dates" } else { "" }
                    ))
                    .small()
                    .weak(),
                );
                if !session.intention.is_empty() {
                    ui.label(&session.intention);
                }
                ui.separator();
            });
        }
        selected
    })
}

fn weekly_ui(ui: &mut Ui, data: &Data, day: NaiveDate) {
    let first = model::week_start(day, data.preferences.week_start);
    let end = model::add_days(first, 7);
    let start_stamp = model::day_start(first);
    let end_stamp = model::day_start(end);
    let total = data.total(start_stamp, end_stamp);
    widgets::card(ui, |ui| {
        widgets::overline(ui, "WEEK AT A GLANCE");
        widgets::title(ui, "Weekly review");
        ui.label(format!(
            "{} – {}",
            first.format("%d %b %Y"),
            model::add_days(end, -1).format("%d %b %Y")
        ));
        widgets::target(ui, "Weekly target", total, data.settings.weekly_minutes);
        ui.separator();
        widgets::two(
            ui,
            |ui| {
                ui.strong("By day");
                for offset in 0..7 {
                    let day = model::add_days(first, offset);
                    widgets::target(
                        ui,
                        &day.format("%a, %d %b").to_string(),
                        data.day_total(day),
                        data.settings.day_minutes[model::day_index(day)],
                    );
                }
            },
            |ui| {
                ui.strong("By pillar");
                let mut totals: Vec<_> = data
                    .pillars
                    .iter()
                    .filter_map(|pillar| {
                        let seconds: f64 = data
                            .sessions
                            .iter()
                            .filter(|s| s.pillar_id == pillar.id)
                            .map(|s| s.between(start_stamp, end_stamp))
                            .sum();
                        (seconds > 0.0).then_some((pillar, seconds))
                    })
                    .collect();
                totals.sort_by(|a, b| b.1.total_cmp(&a.1));
                if totals.is_empty() {
                    ui.label("No study logged for this week.");
                }
                for (pillar, seconds) in totals {
                    ui.label(format!("{} · {}", pillar.name, model::duration(seconds)));
                    widgets::meter(ui, seconds / total, widgets::pillar_color(pillar));
                }
            },
        );
    });
}
