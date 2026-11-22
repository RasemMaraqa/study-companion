use crate::locale;

use std::cmp::Reverse;

use chrono::NaiveDate;
use eframe::egui::{Frame, Margin, Stroke, Ui, Vec2};

use crate::{
    app::{Screen, StudyApp},
    editors::{Dialog, SubjectPickerFor},
    icons::{self, Icon},
    model::{self, DailyInterest, TaskStatus},
    theme::Feature,
    widgets::{self, FEATURE_RADIUS, rgb},
};

impl StudyApp {
    pub fn dashboard_ui(&mut self, ui: &mut Ui) {
        let today = model::today();
        widgets::heading(ui, "Today", &locale::date(today, "%A, %B %-d"));
        let has_subjects = self.data.pillars.iter().any(|p| !p.archived);
        let show_plan = has_subjects || self.in_welcome_tour();
        self.focus_card(ui, today, has_subjects);
        ui.add_space(10.0);

        if show_plan && ui.available_width() >= 640.0 {
            ui.columns(2, |cols| {
                let plan_column = usize::from(locale::rtl());
                self.plan_ui(&mut cols[plan_column], today);
                let detail = &mut cols[1 - plan_column];
                self.plan_tasks_ui(detail, today);
                detail.add_space(10.0);
                self.progress_ui(detail, today);
            });
        } else {
            if show_plan {
                self.plan_ui(ui, today);
                ui.add_space(10.0);
                self.plan_tasks_ui(ui, today);
                ui.add_space(10.0);
            }
            if has_subjects || !self.data.sessions.is_empty() {
                self.progress_ui(ui, today);
            }
        }
    }

    fn focus_card(&mut self, ui: &mut Ui, today: NaiveDate, has_subjects: bool) {
        let colors = widgets::colors(ui).study;
        let width = ui.available_width();
        let show_art = width >= 465.0;
        let next = if self.clock.is_none() && self.rest.is_none() && self.data.pending.is_none() {
            self.data.daily_interests.get(&today).and_then(|entries| {
                entries
                    .iter()
                    .filter(|(_, entry)| entry.selected && !entry.done)
                    .filter_map(|(&id, entry)| {
                        self.data
                            .pillar(id)
                            .filter(|p| !p.archived)
                            .map(|pillar| (pillar, entry.planned_minutes))
                    })
                    .min_by_key(|(pillar, _)| pillar.name.to_lowercase())
                    .map(|(pillar, minutes)| (pillar.id, pillar.name.clone(), minutes))
            })
        } else {
            None
        };
        let (title, detail, action) = if let Some(clock) = &self.clock {
            (
                if clock.running() {
                    "You’re studying"
                } else {
                    "Session paused"
                },
                locale::message(
                    "{} · {} studied",
                    &[
                        &(self.data.pillar_name(clock.pending.session.pillar_id)),
                        &(model::clock(clock.seconds())),
                    ],
                ),
                "Return to timer",
            )
        } else if self.data.pending.is_some() {
            (
                "Pick up where you left off",
                "Your last session is ready to resume.".into(),
                "Open saved session",
            )
        } else if let Some(rest) = &self.rest {
            (
                if rest.remaining() > 0.0 {
                    "Take a breather"
                } else {
                    "Break complete"
                },
                if rest.remaining() > 0.0 {
                    locale::message("{} remaining", &[&(model::clock(rest.remaining().ceil()))])
                } else {
                    "Return when you’re ready to study again.".into()
                },
                if rest.remaining() > 0.0 {
                    "Return to break"
                } else {
                    "Open Focus"
                },
            )
        } else if let Some((_, subject, minutes)) = &next {
            (
                subject.as_str(),
                if *minutes > 0 {
                    locale::message(
                        "Up next in your study plan · {} planned",
                        &[&(model::duration(f64::from(*minutes) * 60.0))],
                    )
                } else {
                    "Up next in your study plan".into()
                },
                "Open in Focus",
            )
        } else if has_subjects {
            (
                "Ready for a study session?",
                "Pick a subject and start the timer when you’re ready.".into(),
                "Set up a session",
            )
        } else {
            (
                "What are you studying?",
                "Add a class, project, or topic to start planning and tracking your study time."
                    .into(),
                "Add your first subject",
            )
        };
        Frame::new()
            .fill(rgb(colors.surface))
            .corner_radius(FEATURE_RADIUS)
            .inner_margin(Margin::symmetric(24, 20))
            .show(ui, |ui| {
                ui.visuals_mut().window_fill = rgb(colors.surface);
                let width = (width - 48.0).max(0.0);
                ui.set_min_width(width);
                ui.set_min_height(126.0);
                let text_width = if show_art { width - 154.0 } else { width };
                ui.allocate_ui_with_layout(
                    eframe::egui::vec2(text_width, 0.0),
                    eframe::egui::Layout::top_down(locale::align()),
                    |ui| {
                        ui.set_max_width(text_width);
                        ui.label(
                            locale::rich(title)
                                .size(27.0)
                                .color(rgb(colors.text))
                                .strong(),
                        );
                        ui.label(locale::rich(detail).color(rgb(colors.muted)));
                        ui.add_space(6.0);
                        let icon = if has_subjects
                            || self.clock.is_some()
                            || self.rest.is_some()
                            || self.data.pending.is_some()
                        {
                            Icon::Play
                        } else {
                            Icon::Add
                        };
                        if widgets::primary_icon(ui, icon, action).clicked() {
                            if !has_subjects
                                && self.data.pending.is_none()
                                && self.clock.is_none()
                                && self.rest.is_none()
                            {
                                self.dialog = Some(Dialog::pillar(
                                    None,
                                    Screen::Dashboard,
                                    self.data.pillars.len(),
                                ));
                            } else if let Some((id, _, minutes)) = &next {
                                self.focus_plan(*id, *minutes);
                            } else {
                                self.go(Screen::Focus);
                            }
                        }
                    },
                );
                if show_art {
                    let rect = ui.min_rect();
                    let center = if locale::rtl() {
                        rect.left_center() + Vec2::new(68.0, 0.0)
                    } else {
                        rect.right_center() - Vec2::new(68.0, 0.0)
                    };
                    draw_open_book(ui, center, colors);
                }
            });
    }

    fn plan_ui(&mut self, ui: &mut Ui, day: NaiveDate) {
        let mut pillars: Vec<_> = self.data.pillars.iter().filter(|p| !p.archived).collect();
        pillars.sort_by_key(|pillar| pillar.name.to_lowercase());
        let interests = self.data.daily_interests.get(&day);
        let mut selected: Vec<_> = pillars
            .iter()
            .filter_map(|&pillar| {
                interests
                    .and_then(|entries| entries.get(&pillar.id))
                    .filter(|interest| interest.selected)
                    .map(|interest| (pillar, *interest))
            })
            .collect();
        selected.sort_by_key(|(_, entry)| entry.done);

        let mut update = None;
        let mut focus = None;
        let mut plan_time = None;
        let mut choose = false;
        widgets::card(ui, |ui| {
            widgets::title(ui, "Study plan");
            if selected.is_empty() {
                ui.label(locale::rich("What would you like to study today?").weak());
            } else {
                let done = selected.iter().filter(|(_, entry)| entry.done).count();
                let planned: f64 = selected
                    .iter()
                    .map(|(_, entry)| f64::from(entry.planned_minutes) * 60.0)
                    .sum();
                let status = if planned > 0.0 {
                    locale::message(
                        "{} of {} finished · {} planned",
                        &[&(done), &(selected.len()), &(model::duration(planned))],
                    )
                } else {
                    locale::message("{} of {} finished", &[&(done), &(selected.len())])
                };
                ui.label(locale::rich(status).weak());
            }
            for (pillar, entry) in &selected {
                ui.push_id(pillar.id, |ui| {
                    ui.separator();
                    locale::row(ui, true, |ui| {
                        widgets::subject_dot(ui, pillar);
                        if icons::action(ui, Icon::Play, &pillar.name)
                            .on_hover_text(locale::text("Open this subject in Focus"))
                            .clicked()
                        {
                            focus = Some((pillar.id, entry.planned_minutes));
                        }
                        let change_time = if entry.planned_minutes == 0 {
                            icons::action(ui, Icon::Timer, "Set time").on_hover_text(locale::text(
                                locale::message("Set time for {}", &[&pillar.name]),
                            ))
                        } else {
                            icons::action(
                                ui,
                                Icon::Timer,
                                model::duration(f64::from(entry.planned_minutes) * 60.0),
                            )
                            .on_hover_text(locale::text(
                                locale::message("Edit planned time for {}", &[&(pillar.name)]),
                            ))
                        };
                        if change_time.clicked() {
                            plan_time = Some((pillar.id, entry.planned_minutes));
                        }
                        let (icon, label) = if entry.done {
                            (
                                Icon::Undo,
                                locale::message("Undo completion for {}", &[&(pillar.name)]),
                            )
                        } else {
                            (
                                Icon::Done,
                                locale::message("Mark {} done", &[&(pillar.name)]),
                            )
                        };
                        if icons::only(ui, icon, &label).clicked() {
                            update = Some((
                                pillar.id,
                                DailyInterest {
                                    done: !entry.done,
                                    ..*entry
                                },
                            ));
                        }
                        if entry.done {
                            ui.label(locale::rich("Done").small().weak());
                        }
                    });
                });
            }
            choose = icons::action(ui, Icon::Plan, "Choose subjects").clicked();
        });
        if choose {
            let ids = selected.iter().map(|(pillar, _)| pillar.id).collect();
            self.dialog = Some(Dialog::subjects(SubjectPickerFor::Plan(day), ids));
        }
        if let Some((id, interest)) = update {
            self.set_interest(day, id, interest);
        }
        if let Some((id, minutes)) = focus {
            self.focus_plan(id, minutes);
        }
        if let Some((subject, minutes)) = plan_time {
            self.dialog = Some(Dialog::PlanTime {
                day,
                subject,
                minutes,
            });
        }
    }

    fn plan_tasks_ui(&self, ui: &mut Ui, day: NaiveDate) {
        let plan = self.data.daily_interests.get(&day);
        let mut tasks: Vec<_> = self
            .data
            .tasks
            .iter()
            .filter(|task| {
                task.status != TaskStatus::Completed
                    && plan
                        .and_then(|entries| entries.get(&task.pillar_id))
                        .is_some_and(|entry| entry.selected)
            })
            .filter_map(|task| {
                self.data
                    .pillar(task.pillar_id)
                    .filter(|subject| !subject.archived)
                    .map(|subject| (task, subject))
            })
            .collect();
        tasks.sort_by_key(|(task, _)| {
            (
                task.due.is_none(),
                task.due,
                Reverse(task.priority as u8),
                task.title.to_lowercase(),
            )
        });

        widgets::card(ui, |ui| {
            widgets::title(ui, "Study plan tasks");
            if tasks.is_empty() {
                ui.label(locale::rich("No open tasks for today’s study plan.").weak());
            }
            for (task, subject) in tasks {
                ui.separator();
                ui.strong(locale::user_text(&task.title));
                locale::row(ui, true, |ui| {
                    widgets::subject_dot(ui, subject);
                    ui.label(locale::rich(&subject.name).small().weak());
                    ui.label(
                        locale::rich(widgets::due_label(task.due, day))
                            .small()
                            .weak(),
                    );
                });
            }
        });
    }

    fn progress_ui(&self, ui: &mut Ui, today: NaiveDate) {
        widgets::card(ui, |ui| {
            widgets::title(ui, "Study time by subject");
            widgets::target(
                ui,
                "Today",
                self.data.day_total(today),
                self.data.settings.day_minutes[model::day_index(today)],
            );
            widgets::subject_totals(
                ui,
                self.data.subject_totals(Some(model::day_range(today))),
                "No study time logged today.",
            );
        });
    }
}

fn draw_open_book(ui: &Ui, center: eframe::egui::Pos2, colors: Feature) {
    let painter = ui.painter();
    let ink = rgb(colors.muted);
    let accent = rgb(colors.accent);
    painter.circle_filled(center, 54.0, rgb(colors.detail_fill));
    painter.circle_stroke(
        center,
        54.0,
        Stroke::new(1.0_f32, rgb(colors.detail_border)),
    );
    Icon::Book.paint(ui, center, 57.0, ink);
    for (x, y, radius) in [(45.0, -32.0, 4.0), (-48.0, 25.0, 3.0)] {
        painter.circle_filled(center + Vec2::new(x, y), radius, accent);
    }
}
