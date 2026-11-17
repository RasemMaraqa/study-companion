use crate::locale;

use std::collections::HashSet;

use chrono::{Datelike, Local, NaiveDate};
use eframe::egui::{self, Align2, Button, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};

use crate::{
    app::{Screen, StudyApp},
    editors::{Dialog, SubjectPickerFor},
    icons::{self, Icon},
    model::{self, Data, Id, Session, Timestamp},
    widgets,
};

impl StudyApp {
    pub fn activity_ui(&mut self, ui: &mut Ui) {
        widgets::heading(
            ui,
            "Study history",
            "Review your sessions or add study time you tracked elsewhere.",
        );
        locale::row(ui, true, |ui| {
            if icons::tab(ui, Icon::Calendar, "Calendar", !self.activity_totals).clicked() {
                self.activity_totals = false;
            }
            if icons::tab(ui, Icon::History, "Totals", self.activity_totals).clicked() {
                self.activity_totals = true;
            }
        });
        ui.add_space(8.0);
        if self.activity_totals {
            study_totals_ui(ui, &self.data);
            ui.add_space(8.0);
            weekly_ui(ui, &self.data, self.activity_day);
            return;
        }

        let preferred = if self.activity_filter.len() == 1 {
            self.activity_filter.iter().copied().next()
        } else {
            None
        };
        locale::row(ui, true, |ui| {
            if ui
                .add_enabled_ui(self.activity_day.year() > 1900, |ui| {
                    icons::only(
                        ui,
                        if locale::rtl() {
                            Icon::Next
                        } else {
                            Icon::Previous
                        },
                        "Previous day",
                    )
                })
                .inner
                .clicked()
            {
                self.activity_day = model::add_days(self.activity_day, -1);
            }
            if icons::action(ui, Icon::Calendar, "Today").clicked() {
                self.activity_day = model::today();
            }
            if ui
                .add_enabled_ui(self.activity_day.year() < 9998, |ui| {
                    icons::only(
                        ui,
                        if locale::rtl() {
                            Icon::Previous
                        } else {
                            Icon::Next
                        },
                        "Next day",
                    )
                })
                .inner
                .clicked()
            {
                self.activity_day = model::add_days(self.activity_day, 1);
            }
            widgets::date_picker(
                ui,
                &mut self.activity_day,
                "activity-date",
                self.data.preferences.week_start,
            )
            .on_hover_text(locale::text("Choose a calendar date"));
            if widgets::primary_icon(ui, Icon::Add, "Log study time").clicked() {
                self.dialog = Some(if self.data.pillars.is_empty() {
                    Dialog::pillar(None, Screen::Activity, 0)
                } else {
                    Dialog::session(None, self.activity_day, preferred, &self.data)
                });
            }
        });
        if !(1900..=9998).contains(&self.activity_day.year()) {
            self.activity_day = model::today();
        }
        let week = model::week_start(self.activity_day, self.data.preferences.week_start);
        locale::row(ui, true, |ui| {
            for offset in 0..7 {
                let day = model::add_days(week, offset);
                if (1900..=9998).contains(&day.year()) {
                    ui.selectable_value(
                        &mut self.activity_day,
                        day,
                        locale::text(locale::date(day, "%a %-d %b")),
                    );
                }
            }
        });
        let filter_label = match self.activity_filter.len() {
            0 => "Subjects · All".into(),
            1 => locale::message(
                "Subjects · {}",
                &[&(self
                    .data
                    .pillar_name(preferred.expect("one filtered subject")))],
            ),
            count => locale::message("Subjects · {} selected", &[&(count)]),
        };
        locale::row(ui, true, |ui| {
            if icons::action(ui, Icon::Filter, filter_label).clicked() {
                self.dialog = Some(Dialog::subjects(
                    SubjectPickerFor::History,
                    self.activity_filter.clone(),
                ));
            }
            if !self.activity_filter.is_empty()
                && icons::only(ui, Icon::Close, "Clear subject filter").clicked()
            {
                self.activity_filter.clear();
            }
        });
        egui::CollapsingHeader::new(locale::text("Search study history"))
            .default_open(!self.activity_search.is_empty())
            .show(ui, |ui| {
                widgets::search_field(ui, "Search sessions", &mut self.activity_search)
                    .on_hover_text(locale::text(
                        "Search by subject, intention, linked task, or date.",
                    ));
                if !self.activity_search.is_empty()
                    && icons::only(ui, Icon::Close, "Clear search").clicked()
                {
                    self.activity_search.clear();
                }
            });
        ui.add_space(8.0);
        let sessions = visible_sessions(
            &self.data,
            self.activity_day,
            &self.activity_filter,
            &self.activity_search,
        );
        let action = timeline_ui(ui, &self.data, self.activity_day, &sessions);
        ui.add_space(8.0);
        let from_history = history_ui(ui, &self.data, self.activity_day, &sessions);
        let action = action.or(from_history.map(CalendarAction::Study));
        if let Some(action) = action {
            self.dialog = Some(match action {
                CalendarAction::Study(id) => Dialog::Details(id),
                CalendarAction::Break(id) => Dialog::BreakDetails(id),
                CalendarAction::Log(_) if self.data.pillars.is_empty() => {
                    Dialog::pillar(None, Screen::Activity, 0)
                }
                CalendarAction::Log(start) => {
                    Dialog::session_at(start, self.activity_day, preferred, &self.data)
                }
            });
        }
    }
}

fn visible_sessions<'a>(
    data: &'a Data,
    day: NaiveDate,
    filter: &HashSet<Id>,
    query: &str,
) -> Vec<&'a Session> {
    let (start, end) = model::day_range(day);
    let query = query.to_lowercase();
    let words: Vec<_> = query.split_whitespace().collect();
    let mut found: Vec<_> = data
        .sessions
        .iter()
        .filter(|session| {
            if (!filter.is_empty() && !filter.contains(&session.pillar_id))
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
                locale::date(day, "%A %d %B %Y")
            );
            for stamp in [session.start, session.end] {
                let date = stamp.with_timezone(&Local).date_naive();
                text.push_str(&format!(
                    " {} {} {}",
                    date,
                    locale::date(date, "%A %d %B %Y"),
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
enum CalendarAction {
    Study(Id),
    Break(Id),
    Log(Timestamp),
}

struct CalendarEvent<'a> {
    action: CalendarAction,
    label: &'a str,
    start: Timestamp,
    end: Timestamp,
    color: egui::Color32,
}

struct Slot {
    event: usize,
    top: f32,
    bottom: f32,
    lane: usize,
}

fn layout(
    events: &[CalendarEvent<'_>],
    start: Timestamp,
    end: Timestamp,
    per_hour: f32,
) -> Vec<Vec<Slot>> {
    let height = (model::seconds_between(start, end) / 3600.0) as f32 * per_hour;
    let minimum = 25.0_f32.min(height);
    let mut result: Vec<Vec<Slot>> = Vec::new();
    let mut lane_ends = Vec::new();
    let mut group_end = -1.0_f32;
    for (event, entry) in events.iter().enumerate() {
        let top = ((model::seconds_between(start, entry.start) / 3600.0) as f32 * per_hour)
            .clamp(0.0, height - minimum);
        let bottom = ((model::seconds_between(start, entry.end) / 3600.0) as f32 * per_hour)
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
                event,
                top,
                bottom,
                lane,
            });
    }
    result
}

fn timeline_ui(
    ui: &mut Ui,
    data: &Data,
    day: NaiveDate,
    sessions: &[&Session],
) -> Option<CalendarAction> {
    widgets::card(ui, |ui| {
        widgets::title(ui, &locale::date(day, "%A, %B %-d, %Y"));
        ui.label(locale::rich("Select a block for details or an hour to log study time.").weak());
        let (start, end) = model::day_range(day);
        let now = model::now();
        let is_today = now >= start && now < end;
        let jump_now = is_today
            && ui
                .horizontal(|ui| icons::action(ui, Icon::Timer, "Jump to current time").clicked())
                .inner;
        let per_hour = 60.0;
        let hours = model::seconds_between(start, end) / 3600.0;
        let breaks_color = ui.visuals().hyperlink_color;
        let mut events = Vec::new();
        for session in sessions {
            let Some(pillar) = data.pillar(session.pillar_id) else {
                continue;
            };
            for span in session
                .spans
                .iter()
                .filter(|span| span.start < end && span.end > start)
            {
                events.push(CalendarEvent {
                    action: CalendarAction::Study(session.id),
                    label: &pillar.name,
                    start: span.start,
                    end: span.end,
                    color: widgets::pillar_color(pillar),
                });
            }
        }
        for entry in data
            .breaks
            .iter()
            .filter(|entry| entry.start < end && entry.end > start)
        {
            events.push(CalendarEvent {
                action: CalendarAction::Break(entry.id),
                label: "Break",
                start: entry.start,
                end: entry.end,
                color: breaks_color,
            });
        }
        events.sort_by_key(|entry| entry.start);
        let slots = layout(&events, start, end, per_hour);
        let key = ui.make_persistent_id(("calendar-visited", day));
        let initial = ui.ctx().data_mut(|memory| {
            let initial = memory.get_temp::<bool>(key).is_none();
            memory.insert_temp(key, true);
            initial
        });
        let height = (ui.ctx().content_rect().height() * 0.70).clamp(240.0, 650.0);
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt(("calendar", day))
            .max_height(height)
            .auto_shrink([false, false]);
        let now_offset = (model::seconds_between(start, now) / 3600.0) as f32 * per_hour;
        if jump_now || initial {
            let anchor = if jump_now || (is_today && events.is_empty()) {
                now_offset
            } else {
                slots
                    .first()
                    .and_then(|group| group.first())
                    .map_or(8.0 * per_hour, |slot| slot.top)
            };
            scroll = scroll.vertical_scroll_offset((anchor - per_hour).max(0.0));
        }
        scroll
            .show(ui, |ui| {
                let width = ui.available_width();
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(width, hours as f32 * per_hour + 10.0),
                    Sense::hover(),
                );
                let ruler = if data.preferences.time_format == model::TimeFormat::Hours12 {
                    76.0
                } else {
                    62.0
                };
                let line = ui.visuals().widgets.noninteractive.bg_stroke.color;
                let painter = ui.painter().clone();
                painter.rect_filled(rect, 6, ui.visuals().panel_fill);
                let mut action = None;
                for hour in 0..hours.ceil() as i64 {
                    let y = rect.top() + 5.0 + hour as f32 * per_hour;
                    let stamp = (start + chrono::Duration::hours(hour))
                        .with_timezone(&Local)
                        .fixed_offset();
                    let label = model::time_label(stamp, data.preferences.time_format);
                    let row = Rect::from_min_max(
                        Pos2::new(rect.left() + ruler, y),
                        Pos2::new(rect.right() - 3.0, (y + per_hour).min(rect.bottom() - 5.0)),
                    );
                    if stamp < now && ui.is_rect_visible(row) {
                        let response =
                            ui.interact(row, ui.id().with(("calendar-hour", hour)), Sense::click());
                        let hint = locale::message("Log study time at {}", &[&(label)]);
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::WidgetType::Button,
                                ui.is_enabled(),
                                &hint,
                            )
                        });
                        if response.has_focus() {
                            painter.rect_stroke(
                                row,
                                4,
                                Stroke::new(2.0_f32, ui.visuals().hyperlink_color),
                                egui::StrokeKind::Inside,
                            );
                        }
                        if response.hovered() {
                            painter.rect_filled(
                                row.shrink(1.0),
                                4,
                                ui.visuals().widgets.hovered.weak_bg_fill,
                            );
                            painter.text(
                                row.right_center() - Vec2::new(10.0, 0.0),
                                Align2::RIGHT_CENTER,
                                locale::text("Log study time"),
                                FontId::proportional(13.0),
                                ui.visuals().text_color(),
                            );
                        }
                        if response
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(locale::text(hint))
                            .clicked()
                        {
                            action = Some(CalendarAction::Log(stamp));
                        }
                    }
                    painter.text(
                        Pos2::new(rect.left() + 8.0, y + 5.0),
                        Align2::LEFT_TOP,
                        locale::user_text(label),
                        FontId::proportional(13.0),
                        ui.visuals().weak_text_color(),
                    );
                    painter.line_segment(
                        [row.left_top(), row.right_top()],
                        Stroke::new(1.0_f32, line),
                    );
                }
                if is_today {
                    let y = rect.top() + 5.0 + now_offset;
                    let left = Pos2::new(rect.left() + ruler, y);
                    painter.line_segment(
                        [left, Pos2::new(rect.right() - 3.0, y)],
                        Stroke::new(1.5_f32, ui.visuals().error_fg_color),
                    );
                    painter.circle_filled(left, 3.0, ui.visuals().error_fg_color);
                }
                for group in slots {
                    let lanes = group.iter().map(|slot| slot.lane).max().unwrap_or(0) + 1;
                    let lane_width = ((width - ruler - 4.0) / lanes as f32).max(1.0);
                    for slot in group {
                        let entry = &events[slot.event];
                        let left = rect.left() + ruler + slot.lane as f32 * lane_width;
                        let block = Rect::from_min_size(
                            Pos2::new(left, rect.top() + 5.0 + slot.top),
                            Vec2::new(
                                (lane_width - 3.0).max(1.0),
                                (slot.bottom - slot.top - 1.0).max(1.0),
                            ),
                        );
                        if !ui.is_rect_visible(block) {
                            continue;
                        }
                        let range = format!(
                            "{} – {}",
                            model::time_label(entry.start, data.preferences.time_format),
                            model::time_label(entry.end, data.preferences.time_format)
                        );
                        ui.push_id(slot.event, |ui| {
                            let button = Button::new(
                                locale::rich(format!("{} · {range}", entry.label)).size(13.0),
                            )
                            .small()
                            .min_size(block.size())
                            .stroke(Stroke::new(1.5_f32, entry.color))
                            .wrap_mode(egui::TextWrapMode::Truncate);
                            let response = ui
                                .put(block, button)
                                .on_hover_text(locale::text(format!("{} · {range}", entry.label)));
                            if response.has_focus() {
                                painter.rect_stroke(
                                    block.shrink(2.0),
                                    4,
                                    Stroke::new(2.0_f32, ui.visuals().text_color()),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            if response.clicked() {
                                action = Some(entry.action);
                            }
                        });
                    }
                }
                action
            })
            .inner
    })
}

fn history_ui(ui: &mut Ui, data: &Data, day: NaiveDate, sessions: &[&Session]) -> Option<Id> {
    let (start_of_day, end_of_day) = model::day_range(day);
    widgets::card(ui, |ui| {
        widgets::title(ui, "Session history");
        ui.label(
            locale::rich(if locale::rtl() {
                locale::message("{} sessions shown", &[&sessions.len()])
            } else {
                format!(
                    "{} session{} shown",
                    sessions.len(),
                    if sessions.len() == 1 { "" } else { "s" }
                )
            })
            .small()
            .weak(),
        );
        if sessions.is_empty() {
            ui.label(locale::text("No sessions match this date and filter."));
        }
        let mut selected = None;
        for session in sessions {
            let Some(pillar) = data.pillar(session.pillar_id) else {
                continue;
            };
            ui.push_id(session.id, |ui| {
                let label = locale::message(
                    "{} · {} active",
                    &[
                        &(pillar.name),
                        &(model::duration(session.between(start_of_day, end_of_day))),
                    ],
                );
                if ui.button(locale::text(label)).clicked() {
                    selected = Some(session.id);
                }
                let start = model::time_label(session.start, data.preferences.time_format);
                let end = model::time_label(session.end, data.preferences.time_format);
                let spans = session.start.with_timezone(&Local).date_naive() != day
                    || session.end.with_timezone(&Local).date_naive() != day;
                ui.label(
                    locale::rich(format!(
                        "{start} – {end}{}",
                        if spans {
                            locale::translate(" · Spans dates")
                        } else {
                            ""
                        }
                    ))
                    .small()
                    .weak(),
                );
                if !session.intention.is_empty() {
                    ui.label(locale::user_text(&session.intention));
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
        ui.label(locale::user_text(format!(
            "{} – {}",
            locale::date(first, "%d %b %Y"),
            locale::date(model::add_days(end, -1), "%d %b %Y")
        )));
        widgets::target(ui, "Weekly target", total, data.settings.weekly_minutes);
        ui.separator();
        widgets::two(
            ui,
            |ui| {
                ui.strong(locale::text("By day"));
                for offset in 0..7 {
                    let day = model::add_days(first, offset);
                    widgets::target(
                        ui,
                        &locale::date(day, "%a, %d %b"),
                        data.day_total(day),
                        data.settings.day_minutes[model::day_index(day)],
                    );
                }
            },
            |ui| {
                ui.strong(locale::text("By subject"));
                widgets::subject_totals(
                    ui,
                    data.subject_totals(Some((start_stamp, end_stamp))),
                    "No study logged for this week.",
                );
            },
        );
    });
}

fn study_totals_ui(ui: &mut Ui, data: &Data) {
    let today = model::today();
    let daily = data.day_total(today);
    let week = model::week_start(today, data.preferences.week_start);
    let weekly = data.total(
        model::day_start(week),
        model::day_start(model::add_days(week, 7)),
    );
    let lifetime: f64 = data.sessions.iter().map(|s| s.seconds()).sum();

    let totals = [
        (
            "Today",
            daily,
            Some(data.settings.day_minutes[model::day_index(today)]),
        ),
        ("This week", weekly, Some(data.settings.weekly_minutes)),
        ("All time", lifetime, None),
    ];
    let draw = |ui: &mut Ui, (label, seconds, target): (&str, f64, Option<u16>)| {
        widgets::card(ui, |ui| {
            ui.set_min_height(109.0);
            ui.label(locale::rich(label).weak());
            ui.label(locale::rich(model::duration(seconds)).heading().size(30.0));
            if let Some(minutes) = target.filter(|&minutes| minutes > 0) {
                let goal = f64::from(minutes) * 60.0;
                ui.label(
                    locale::rich(if seconds >= goal {
                        locale::message("Goal reached · {}", &[&(model::duration(goal))])
                    } else {
                        locale::message("Goal · {}", &[&(model::duration(goal))])
                    })
                    .small()
                    .weak(),
                );
                widgets::meter(ui, seconds / goal, widgets::accent(ui));
            }
        });
    };
    if ui.available_width() >= 640.0 {
        ui.columns(3, |cols| {
            for (col, metric) in cols.iter_mut().zip(totals) {
                draw(col, metric);
            }
        });
    } else {
        for metric in totals {
            draw(ui, metric);
        }
    }
    ui.add_space(8.0);

    let count = data.sessions.len();
    let longest = data
        .sessions
        .iter()
        .map(|s| s.seconds())
        .fold(0.0, f64::max);
    widgets::two(
        ui,
        |ui| {
            widgets::card(ui, |ui| {
                widgets::title(ui, "Study record");
                let average = if count == 0 {
                    0.0
                } else {
                    lifetime / count as f64
                };
                let metrics = [
                    ("Days studied", data.days_studied().to_string()),
                    ("Sessions logged", count.to_string()),
                    ("Average session", model::duration(average)),
                    ("Longest session", model::duration(longest)),
                ];
                for row in metrics.chunks(2) {
                    ui.columns(2, |cols| {
                        for (col, (label, value)) in cols.iter_mut().zip(row) {
                            col.label(locale::rich(value).heading().size(22.0));
                            col.label(locale::rich(*label).small().weak());
                        }
                    });
                }
            })
        },
        |ui| {
            widgets::card(ui, |ui| {
                widgets::title(ui, "All-time study by subject");
                let totals = data.subject_totals(None);
                if totals.is_empty() {
                    ui.label(
                        locale::rich("Your subjects show up here after you log study time.").weak(),
                    );
                }
                for (pillar, seconds) in totals {
                    ui.label(locale::user_text(format!(
                        "{} · {}",
                        pillar.name,
                        model::duration(seconds)
                    )));
                    widgets::meter(ui, seconds / lifetime, widgets::pillar_color(pillar));
                }
            })
        },
    );
}
