use chrono::{Datelike, Local, NaiveDate};
use eframe::egui::{self, Ui};

use crate::{
    app::{Screen, StudyApp},
    calendar::{self, CalendarAction, CalendarView},
    editors::{Dialog, SubjectPickerFor},
    icons::{self, Icon},
    locale,
    model::{self, Data, Id, Session},
    widgets,
};

impl StudyApp {
    pub fn activity_ui(&mut self, ui: &mut Ui) {
        widgets::heading(
            ui,
            "Calendar",
            "Review your sessions or add study time you tracked elsewhere.",
        );
        self.activity_calendar(ui);
    }

    pub fn activity_calendar(&mut self, ui: &mut Ui) {
        let today = model::today();
        let preferred = (self.activity_filter.len() == 1)
            .then(|| self.activity_filter.iter().copied().next())
            .flatten();
        let expanded = self.calendar.expanded;
        let mut log = false;
        let mut toggle_fullscreen = false;
        let mut draw = |ui: &mut Ui| {
            let compact = ui.available_width() < 580.0;
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), ui.spacing().interact_size.y),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    let toggle = if expanded {
                        icons::action(ui, Icon::Minimize, "Exit fullscreen")
                            .on_hover_text(locale::text("Exit fullscreen (Esc)"))
                    } else {
                        icons::only(ui, Icon::Maximize, "Expand calendar (F11)")
                    };
                    if toggle.clicked() {
                        toggle_fullscreen = true;
                    }
                    ui.with_layout(egui::Layout::top_down(locale::align()), |ui| {
                        widgets::title(ui, "Calendar");
                        ui.label(
                            locale::rich(
                                self.calendar.view.period_label(
                                    self.activity_day,
                                    self.data.preferences.week_start,
                                ),
                            )
                            .weak(),
                        );
                    });
                },
            );
            ui.add_space(3.0);
            locale::row(ui, true, |ui| {
                for view in CalendarView::ALL {
                    ui.selectable_value(&mut self.calendar.view, view, locale::text(view.label()));
                }
            });
            let view = self.calendar.view;
            let rtl = locale::rtl();
            locale::row(ui, true, |ui| {
                for step in [-1, 1] {
                    let next = view.shift(self.activity_day, step);
                    let (icon, key) = if (step < 0) != rtl {
                        (Icon::Previous, egui::Key::ArrowLeft)
                    } else {
                        (Icon::Next, egui::Key::ArrowRight)
                    };
                    let response = ui
                        .add_enabled_ui(next.is_some(), |ui| {
                            icons::only(ui, icon, view.navigation_label(step))
                        })
                        .inner;
                    let shortcut = ui.is_enabled()
                        && !egui::Popup::is_any_open(ui.ctx())
                        && ui.input_mut(|input| input.consume_key(egui::Modifiers::ALT, key));
                    if (response.clicked() || shortcut)
                        && let Some(next) = next
                    {
                        self.activity_day = next;
                    }
                    if step == -1
                        && icons::tab(ui, Icon::Calendar, "Today", self.activity_day == today)
                            .clicked()
                    {
                        self.activity_day = today;
                        self.calendar.jump_to_now = view != CalendarView::Month;
                    }
                }
                widgets::date_picker(
                    ui,
                    &mut self.activity_day,
                    "activity-date",
                    self.data.preferences.week_start,
                )
                .on_hover_text(locale::text("Choose a calendar date"));
                let log_button = if compact {
                    icons::only(ui, Icon::Add, "Log study time")
                } else {
                    icons::action(ui, Icon::Add, "Log study time")
                };
                if log_button.clicked() {
                    log = true;
                }
            });
            if !(1900..=9998).contains(&self.activity_day.year()) {
                self.activity_day = today;
            }

            let filter_label = match self.activity_filter.len() {
                0 => "Subjects · All".into(),
                1 => locale::message(
                    "Subjects · {}",
                    &[&self
                        .data
                        .pillar_name(preferred.expect("one filtered subject"))],
                ),
                count => locale::message("Subjects · {} selected", &[&count]),
            };
            locale::row(ui, true, |ui| {
                let filter = if compact {
                    icons::only(ui, Icon::Filter, "Filter by subject")
                        .on_hover_text(locale::text(&filter_label))
                } else {
                    icons::action(ui, Icon::Filter, filter_label)
                };
                if filter.clicked() {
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
                if view == CalendarView::Day && self.activity_day == today
                    || view == CalendarView::Week
                        && view
                            .dates(self.activity_day, self.data.preferences.week_start)
                            .contains(&today)
                {
                    let now = if compact {
                        icons::only(ui, Icon::Timer, "Jump to current time")
                    } else {
                        icons::action(ui, Icon::Timer, "Jump to current time")
                    };
                    if now.clicked() {
                        self.calendar.jump_to_now = true;
                        self.activity_day = today;
                    }
                }
                if icons::tab(ui, Icon::Search, "Search", self.calendar.search_open).clicked() {
                    self.calendar.search_open = !self.calendar.search_open;
                }
                if !self.activity_search.is_empty()
                    && icons::only(ui, Icon::Close, "Clear search").clicked()
                {
                    self.activity_search.clear();
                }
                if icons::tab(ui, Icon::Break, "Breaks", self.calendar.show_breaks).clicked() {
                    self.calendar.show_breaks = !self.calendar.show_breaks;
                }
            });
            if self.calendar.search_open {
                widgets::search_field(ui, "Search calendar events", &mut self.activity_search)
                    .on_hover_text(locale::text(
                        "Search by subject, intention, linked task, or date.",
                    ));
            } else if !self.activity_search.is_empty() {
                ui.label(
                    locale::rich(locale::message(
                        "Search applied · {}",
                        &[&self.activity_search],
                    ))
                    .small()
                    .weak(),
                );
            }

            ui.add_space(6.0);
            let days = calendar::events(
                &self.data,
                view.dates(self.activity_day, self.data.preferences.week_start),
                &self.activity_filter,
                &self.activity_search,
                self.calendar.show_breaks,
            );
            let action = calendar::show(
                ui,
                &mut self.calendar,
                &mut self.activity_day,
                &days,
                self.data.preferences.time_format,
            );
            if expanded {
                return action;
            }
            if view == CalendarView::Month {
                return action;
            }
            let sessions = days
                .iter()
                .find(|day| day.date == self.activity_day)
                .map_or(&[][..], |day| day.sessions.as_slice());
            ui.add_space(8.0);
            let history = history_ui(ui, &self.data, self.activity_day, sessions);
            action.or(history.map(CalendarAction::Study))
        };
        let action = if expanded {
            draw(ui)
        } else {
            widgets::card(ui, draw)
        };
        if toggle_fullscreen {
            self.calendar.expanded = !expanded;
            ui.ctx().request_repaint();
        }
        if log || action.is_some() {
            self.dialog = Some(match action {
                Some(CalendarAction::Study(id)) => Dialog::Details(id),
                Some(CalendarAction::Break(id)) => Dialog::BreakDetails(id),
                _ if self.data.pillars.is_empty() => Dialog::pillar(None, Screen::Activity, 0),
                Some(CalendarAction::Log(start)) => {
                    Dialog::session_at(start, self.activity_day, preferred, &self.data)
                }
                None => Dialog::session(None, self.activity_day, preferred, &self.data),
            });
        }
    }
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
